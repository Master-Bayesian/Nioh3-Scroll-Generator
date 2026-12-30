//! Framed worker acceptance with a disposable synthetic save.
#![allow(clippy::unwrap_used)]

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use nioh3_save::{
    encrypt_container,
    layout::{USER_SAVE_BYTES, USER_SAVE_MAGIC},
    sha256_hex,
};
use serde_json::{json, Value};

const DIGEST: &str = "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7";

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn skill_capacity_reads_a_registered_save_through_the_real_rust_worker() {
    let build_root = std::env::var_os("NIOH3_BUILD_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Nioh3_v080_deliverables"));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture = Fixture(
        build_root
            .join("temp")
            .join(format!("skill-capacity-{}-{stamp}", std::process::id())),
    );
    let directory = fixture.0.join("123456/SAVEDATA00");
    std::fs::create_dir_all(&directory).unwrap();
    let save = directory.join("SAVEDATA.BIN");
    let mut plain = vec![0; USER_SAVE_BYTES];
    plain[..USER_SAVE_MAGIC.len()].copy_from_slice(USER_SAVE_MAGIC);
    plain[8..12].copy_from_slice(&0x0202_0000_u32.to_le_bytes());
    plain[0x15c..0x160].copy_from_slice(&0x0202_0000_u32.to_le_bytes());
    let mut position = 0x190;
    let mut tlv = |tag: u32, payload: &[u8]| {
        plain[position..position + 4].copy_from_slice(&tag.to_le_bytes());
        plain[position + 4..position + 8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        plain[position + 8..position + 8 + payload.len()].copy_from_slice(payload);
        position += 8 + payload.len();
    };
    let mut capacity = 3_u32.to_le_bytes().to_vec();
    for added in [2, 0, 0] {
        for word in [0x4404_FE9A_u32, 4, 10, 0x68BA_C844, 4, added] {
            capacity.extend(word.to_le_bytes());
        }
    }
    tlv(0x6EEA_1A44, &capacity);
    for tag in [
        0xE255_E585,
        0x42FF_28A9,
        0xFAC3_C42A,
        0x1A71_30B5,
        0x5E2C_51C8,
        0xE5C7_0128,
    ] {
        tlv(tag, &[0; 4]);
    }
    let encrypted = encrypt_container(&plain).unwrap();
    std::fs::write(&save, &encrypted).unwrap();

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let state = fixture.0.join("state");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nioh3-protected-worker"))
        .env("NIOH3_STATE_ROOT", &state)
        .env_remove("NIOH3_PC30001_EXECUTABLE")
        .env_remove("NIOH3_RUST_PROTECTED_WORKER")
        .env_remove("NIOH3_SEED_ACCELERATOR")
        .args(["--role", "save", "--legacy-test-context", "--data-root"])
        .arg(repo.join("data"))
        .arg("--contract-dir")
        .arg(repo.join("packages/contracts"))
        .arg("--state-root")
        .arg(&state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let mut seq = 0;
    let mut exchange = |method, params| {
        seq += 1;
        let body = serde_json::to_vec(
            &json!({"protocol":1,"id":format!("request-{seq}"),"method":method,"params":params}),
        )
        .unwrap();
        input.write_all(&(body.len() as u32).to_le_bytes()).unwrap();
        input.write_all(&body).unwrap();
        input.flush().unwrap();
        let mut length = [0; 4];
        output.read_exact(&mut length).unwrap();
        let mut reply = vec![0; u32::from_le_bytes(length) as usize];
        output.read_exact(&mut reply).unwrap();
        let reply: Value = serde_json::from_slice(&reply).unwrap();
        assert_eq!(reply["id"], format!("request-{seq}"));
        reply
    };
    let handshake = exchange("handshake", json!({}));
    assert_eq!(
        handshake["result"]["contract_digest"], DIGEST,
        "{handshake}"
    );
    let blocked = exchange("save.skill_capacity", json!({"save_id":"a".repeat(32)}));
    assert_eq!(blocked["ok"], false);
    let started = exchange("save.register", json!({"path":save}));
    let job = started["result"]["job_id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let registered = loop {
        let reply = exchange("job.snapshot", json!({"job_id":job}));
        if reply["result"]["state"] == "completed" {
            break reply["result"]["result"].clone();
        }
        assert!(
            matches!(
                reply["result"]["state"].as_str(),
                Some("running" | "queued")
            ),
            "{reply}"
        );
        assert!(
            Instant::now() < deadline,
            "Save registration timed out: {reply}"
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let result = exchange(
        "save.skill_capacity",
        json!({"save_id":registered["save_id"]}),
    );
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(
        result["result"]["skill_capacity"]["summary"][0]["gap_notes"],
        8
    );
    assert_eq!(
        result["result"]["source_sha256"],
        sha256_hex(&encrypted).to_uppercase()
    );
    assert_eq!(result["result"]["skill_capacity"]["dlc2"], false);
    assert_eq!(
        result["result"]["skill_capacity"]["regions"]
            .as_array()
            .map(Vec::len),
        Some(34)
    );
    // The synthetic save has no collection tables, so nothing may be claimed.
    assert_eq!(result["result"]["collections"], Value::Null);
    let shops = result["result"]["skill_capacity"]["shops"]
        .as_array()
        .unwrap();
    assert_eq!(shops.len(), 33);
    let bug_shop = shops.iter().find(|shop| shop["shop_key"] == 26154).unwrap();
    assert_eq!(bug_shop["era"], "江户");
    assert_eq!(bug_shop["region"], "本乡汤岛");
    assert_eq!(bug_shop["unpurchasable_bug"], true);
    assert_eq!(
        result["result"]["map_calibration"]["regions"]
            .as_array()
            .map(Vec::len),
        Some(42)
    );
    assert_eq!(exchange("shutdown", json!({}))["ok"], true);
    assert!(child.wait().unwrap().success());
    assert_eq!(
        sha256_hex(&std::fs::read(&save).unwrap()),
        sha256_hex(&encrypted)
    );
    assert!(!state.join("backups").exists());
    assert!(!state.join("v2-operations").exists());
}

#[test]
fn real_catalog_gates_shimabara_shops_to_3x_and_annotates_sudama_regions() {
    let catalog = include_str!("../data/skill_capacity_catalog_v302.json");
    let build_save = |revision: u32| {
        let mut plain = vec![0; USER_SAVE_BYTES];
        plain[..USER_SAVE_MAGIC.len()].copy_from_slice(USER_SAVE_MAGIC);
        plain[8..12].copy_from_slice(&revision.to_le_bytes());
        plain[0x15c..0x160].copy_from_slice(&revision.to_le_bytes());
        let mut position = 0x190;
        let mut tlv = |tag: u32, payload: &[u8]| {
            plain[position..position + 4].copy_from_slice(&tag.to_le_bytes());
            plain[position + 4..position + 8]
                .copy_from_slice(&(payload.len() as u32).to_le_bytes());
            plain[position + 8..position + 8 + payload.len()].copy_from_slice(payload);
            position += 8 + payload.len();
        };
        let mut capacity = 3_u32.to_le_bytes().to_vec();
        for _ in 0..3 {
            for word in [0x4404_FE9A_u32, 4, 10, 0x68BA_C844, 4, 0] {
                capacity.extend(word.to_le_bytes());
            }
        }
        tlv(0x6EEA_1A44, &capacity);
        for tag in [
            0xE255_E585,
            0x42FF_28A9,
            0xFAC3_C42A,
            0x1A71_30B5,
            0x5E2C_51C8,
            0xE5C7_0128,
        ] {
            tlv(tag, &[0; 4]);
        }
        if revision != 0x0202_0000 {
            let put = |buf: &mut [u8], at: usize, value: u32| {
                buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
            };
            for (offset, value) in [
                (0x14, 0x0110_0001),
                (0x18, 0x158),
                (0x1c, 0x90_0058),
                (0x36e4be, 0xad86_91ab),
                (0x36e4c2, 4),
                (0x36e4c6, 201),
                (0x36e4ca, 0x7bf6_f8b4),
                (0x36e4ce, 8),
                (0x36e4d2, 9999),
            ] {
                put(&mut plain, offset, value);
            }
            for (off, tag, len) in [
                (0x176f6e, 0xd73a_7c7f, 92800),
                (0x270306, 0x938a_61dd, 600000),
                (0x302ad2, 0xe255_e585, 348000),
                (0x357a3e, 0x7e3d_5d38, 92800),
            ] {
                put(&mut plain, off - 12, tag);
                put(&mut plain, off - 8, len + 4);
                put(&mut plain, off - 4, len);
            }
            nioh3_save::patch_user_checksum(&mut plain).unwrap();
        }
        nioh3_save::DecryptedSave::new(plain).unwrap()
    };

    let pc202 = nioh3_save::skill_capacity::analyze(&build_save(0x0202_0000), catalog).unwrap();
    assert_eq!(pc202["shops"].as_array().map(Vec::len), Some(33));
    assert!(pc202["shops"]
        .as_array()
        .unwrap()
        .iter()
        .all(|shop| shop["group"] != 2));

    for revision in [0x0300_0001_u32, 0x0301_0001_u32] {
        let report = nioh3_save::skill_capacity::analyze(&build_save(revision), catalog).unwrap();
        let shops = report["shops"].as_array().unwrap();
        assert_eq!(shops.len(), 45);
        assert_eq!(shops.iter().filter(|shop| shop["group"] == 2).count(), 12);
        let bug = shops.iter().find(|shop| shop["shop_key"] == 26154).unwrap();
        assert_eq!(bug["era"], "江户");
        assert_eq!(bug["region"], "本乡汤岛");
        assert_eq!(bug["unpurchasable_bug"], true);
        let shimabara = shops.iter().find(|shop| shop["shop_key"] == 8945).unwrap();
        assert_eq!(shimabara["era"], "岛原 (DLC2)");
        assert_eq!(shimabara["region"], "德川军营 / 冲田缀");
        assert_eq!(shimabara["unpurchasable_bug"], false);
    }
}
