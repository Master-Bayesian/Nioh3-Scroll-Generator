#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Protected-host acceptance for `save.character` and
//! `save.prepare_character_edit` through the ordinary `save.commit`.
//!
//! Failure scenarios checked before the happy path is trusted:
//! - a plan naming a stale source digest is refused and writes nothing;
//! - an edit of an empty equipment slot is refused;
//! - only the requested currency value and equipment bytes change, the user
//!   checksum is refreshed, and the commit leaves a backup of the original.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use nioh3_domain::record::ScrollRecordBytes;
use nioh3_protected::{serve, Contract, RoleApplication, RuntimeApplication, SaveApplication};
use nioh3_save::character::{
    equipment_counters, equipment_fields, equipment_offset, equipment_record, read_currency,
    Currency, EQUIPMENT_RECORD_BYTES, NEXT_GENERATION_SERIAL_OFFSET, NEXT_INVENTORY_KEY_OFFSET,
};
use nioh3_save::{
    decrypt_container, encrypt_container,
    layout::{SCROLL_GROUP_OFFSET, SCROLL_RECORD_BYTES, USER_SAVE_BYTES},
};
use nioh3_worker::{ContextSelection, Engine, GameFileVersion};

const ACCOUNT_ID: u64 = 76561198000000123;
const SLOT: usize = 1316;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn build_root() -> PathBuf {
    std::env::var_os("NIOH3_BUILD_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Nioh3_v080_deliverables"))
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn frame(value: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(value).expect("serialises");
    let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(&body);
    bytes
}

fn response_frames(bytes: &[u8]) -> Vec<Value> {
    let mut offset = 0usize;
    let mut output = Vec::new();
    while offset + 4 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let end = offset + 4 + size;
        if end > bytes.len() {
            break;
        }
        output.push(serde_json::from_slice(&bytes[offset + 4..end]).expect("valid response"));
        offset = end;
    }
    output
}

struct ChannelReader {
    receiver: mpsc::Receiver<Vec<u8>>,
    buffer: Vec<u8>,
}

impl Read for ChannelReader {
    fn read(&mut self, target: &mut [u8]) -> std::io::Result<usize> {
        if self.buffer.is_empty() {
            self.buffer = self
                .receiver
                .recv()
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "closed"))?;
        }
        let count = target.len().min(self.buffer.len());
        target[..count].copy_from_slice(&self.buffer[..count]);
        self.buffer.drain(..count);
        Ok(count)
    }
}

struct SharedSink(Arc<Mutex<Vec<u8>>>);

#[test]
fn live_accessory_grace_seed_search_uses_the_reported_save_progress() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let evidence_base = std::env::var_os("NIOH3_CI_TASK_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| build_root().join("test-evidence"));
    let root = evidence_base.join(format!("live-accessory-grace-{nonce}"));
    std::fs::create_dir_all(&root).unwrap();
    let data = repo_root().join("data");
    let engine = Engine::load(
        &data,
        &repo_root().join("packages/contracts"),
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let mut runtime = AcceptanceHost::new(Box::new(
        RuntimeApplication::new(root.join("runtime-state"), &data, engine.context().clone())
            .unwrap(),
    ));
    assert_eq!(runtime.exchange("handshake", json!({}))["ok"], true);
    let rules = runtime.exchange(
        "runtime.equipment_rules",
        json!({"item_id": 41054, "rarity": 4, "level": 180, "hell": false}),
    );
    assert_eq!(
        rules["result"]["affix_context"]["skill_state_required"],
        true
    );
    assert!(rules["result"]["graces"]
        .as_array()
        .unwrap()
        .contains(&json!(47805)));

    let request = json!({"item_id": 41054, "rarity": 4, "difficulty": 3,
        "progress": [6510, 7710, 0, 7710], "grace_id": 47805, "limit": 40});
    let found = runtime.exchange("runtime.equipment_grace_seeds", request.clone());
    assert_eq!(found["ok"], true, "{found}");
    let result = &found["result"];
    assert_eq!(result["kind"], "live_grace_seeds");
    assert_eq!(result["grace_id"], 47805);
    assert_eq!(result["seeds"], 65536);
    assert!(result["matches"].as_u64().unwrap() > 40);
    let seeds = result["candidate_seeds"].as_array().unwrap();
    assert_eq!(seeds.len(), 40);
    assert!(seeds
        .windows(2)
        .all(|pair| pair[0].as_u64() < pair[1].as_u64()));
    assert!(result.get("outcomes").is_none());

    let mut non_grace = request.clone();
    non_grace["grace_id"] = json!(44634);
    let empty = runtime.exchange("runtime.equipment_grace_seeds", non_grace);
    assert_eq!(empty["result"]["matches"], 0);
    assert_eq!(empty["result"]["candidate_seeds"], json!([]));
    let exact = runtime.exchange(
        "runtime.equipment_seeds",
        json!({"item_id": 41054,
        "rarity": 4, "level": 180, "plus": 30, "difficulty": 3,
        "progress": [6510, 7710, 0, 7710], "want": [[47805]], "limit": 40}),
    );
    assert_eq!(exact["error"]["code"], "OPERATION_REJECTED", "{exact}");
    assert!(exact["error"]["message"]
        .as_str()
        .unwrap()
        .contains("skill state"));

    // With save-derived admitted_skills supplied, full seven-slot seed search succeeds.
    let full = runtime.exchange(
        "runtime.equipment_seeds",
        json!({
            "item_id": 41054,
            "rarity": 4,
            "level": 180,
            "plus": 30,
            "difficulty": 3,
            "progress": [6510, 7710, 0, 7710],
            "want": [[47805]],
            "admitted_skills": [0x1A53, 0x805C, 0x9B3B, 0xB84C, 0xFA50],
            "limit": 10,
        }),
    );
    assert_eq!(full["ok"], true, "{full}");
    assert!(full["result"]["matches"].as_u64().unwrap() > 0, "{full}");
    let first = &full["result"]["outcomes"][0];
    assert_eq!(first["effects"].as_array().unwrap().len(), 5, "{first}");
    assert!(first["effects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["effect_id"] == 47805));
    assert_eq!(first["candidate_digest"].as_str().unwrap().len(), 64);

    // Negative control: empty admitted_skills wipes all seven slots in native generation.
    let empty_skills = runtime.exchange(
        "runtime.equipment_seeds",
        json!({
            "item_id": 41054,
            "rarity": 4,
            "level": 180,
            "plus": 30,
            "difficulty": 3,
            "progress": [6510, 7710, 0, 7710],
            "want": [[47805]],
            "admitted_skills": [],
            "limit": 10,
        }),
    );
    assert_eq!(empty_skills["ok"], true, "{empty_skills}");
    assert_eq!(empty_skills["result"]["matches"], 0, "{empty_skills}");
    assert_eq!(empty_skills["result"]["empty"], 65536, "{empty_skills}");

    std::fs::write(
        root.join("framed-search.json"),
        serde_json::to_vec_pretty(&json!({"request": request, "search": found,
            "non_grace": empty, "full_record_control": exact,
            "full_admitted_search": full, "empty_skills_control": empty_skills}))
        .unwrap(),
    )
    .unwrap();
}

impl std::io::Write for SharedSink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("sink lock").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The forged 甲斐国江 captured live on PC v2.02.
fn forged_record() -> Vec<u8> {
    let hex = [
        "5b8d5b8d0100af00af00000000000040000000000000000082010000d7c70000",
        "0100c3dc0000000017802600000000000300000046548c3f66a100000f000000",
        "4092003f0000803f00000000b6a70000e302000002000000551900be00000000",
        "000000008a520000763500003a0000004e0300d10000000000000000a64f0000",
        "24d5000000000000004c0154000000000000000000000000ffffffff00000000",
        "00000054000000000000000000000000ffffffff00000000000000ba00000000",
        "0000000000000000ffffffff000000000000002d000000000000000000000000",
        "0000000000000000ffffffff03000000",
    ]
    .concat();
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// Rebuild the tagged collection from the two matching pre-drop captures.
fn historical_drop_history() -> Vec<u8> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_drop_sources_v202.json"
    ))
    .unwrap();
    let entries = fixture["history_entries"].as_array().unwrap();
    let mut empty = decode_hex(entries[0].as_str().unwrap());
    empty[8..10].fill(0);
    for i in 0..5 {
        empty[18 + i * 9] = 0;
    }
    empty[63] = 0x40;
    let mut data = [0xB480_1375u32, 0x40004, 4096]
        .map(u32::to_le_bytes)
        .concat();
    for entry in entries {
        data.extend(decode_hex(entry.as_str().unwrap()));
    }
    for _ in entries.len()..4096 {
        data.extend_from_slice(&empty);
    }
    data
}

fn captured_soul_group_directory() -> Vec<u8> {
    let source: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/soul_core_offers_v202.json"
    ))
    .unwrap();
    let groups = source["unlocked_groups"].as_array().unwrap();
    let mut table = [0x1798_DF25u32, 56004, 2000].map(u32::to_le_bytes).concat();
    for i in 0..2000 {
        let id = groups.get(i).and_then(Value::as_u64).unwrap_or(0) as u16;
        table.extend(0xED43_7257u32.to_le_bytes());
        table.extend(2u32.to_le_bytes());
        table.extend(id.to_le_bytes());
        for (tag, flag) in [(0x7B34_5BC8u32, 0u8), (0x664B_1257, u8::from(id != 0))] {
            table.extend(tag.to_le_bytes());
            table.extend(1u32.to_le_bytes());
            table.push(flag);
        }
    }
    table
}

fn active_third_cycle_stone() -> Vec<u8> {
    let mut body = 1u32.to_le_bytes().to_vec();
    let fields: [(u32, &[u8]); 4] = [
        (0xE88136AC, &[1]),
        (0x59BE5208, &[3]),
        (0x8EDF983F, &7u32.to_le_bytes()),
        (0x0973C954, &602770u32.to_le_bytes()),
    ];
    for (tag, raw) in fields {
        body.extend(tag.to_le_bytes());
        body.extend((raw.len() as u32).to_le_bytes());
        body.extend(raw);
    }
    let rest = 545 - body.len() - 8;
    body.extend(0u32.to_le_bytes());
    body.extend((rest as u32).to_le_bytes());
    body.resize(545, 0);
    let mut object = [0x6812BF0Eu32, 545].map(u32::to_le_bytes).concat();
    object.extend(body);
    object
}

fn historical_content_grants() -> Vec<u8> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_drop_sources_v202.json"
    ))
    .unwrap();
    let mut tlv = [0xAD02_9E66u32, 68, 64].map(u32::to_le_bytes).concat();
    tlv.extend(decode_hex(
        fixture["historical_content_grants"].as_str().unwrap(),
    ));
    tlv.extend(0x710F_8D76u32.to_le_bytes());
    tlv
}

#[test]
fn discovery_map_rejects_missing_or_ambiguous_snapshots() {
    use nioh3_save::character::equipment_drop_unlocks;
    use nioh3_save::character::EquipmentDropHistory;
    let grants = historical_content_grants();
    assert!(EquipmentDropHistory::from_plain(&grants).previously_granted(8));
    assert!(!EquipmentDropHistory::from_plain(&grants).previously_granted(9));
    assert!(!EquipmentDropHistory::from_plain(&grants[..grants.len() - 1]).previously_granted(8));
    let mut invalid = grants.clone();
    invalid[12 + 8] = 2;
    assert!(!EquipmentDropHistory::from_plain(&invalid).previously_granted(8));
    assert!(
        !EquipmentDropHistory::from_plain(&[grants.clone(), grants].concat()).previously_granted(8)
    );
    let valid = historical_drop_history();
    let parsed = equipment_drop_unlocks(&valid).unwrap();
    assert_eq!(parsed.item_flags(0xC928), [true, true]);
    assert_eq!(parsed.item_flags(0xA36B), [true, true]);
    assert_eq!(parsed.item_flags(0xFFFF), [false, false]);
    assert!(equipment_drop_unlocks(&valid[..valid.len() - 1]).is_none());
    let mut duplicate = valid.clone();
    duplicate.copy_within(12..76, 76);
    assert!(equipment_drop_unlocks(&duplicate).is_none());
    let mut wrong_field = valid.clone();
    wrong_field[12 + 14] ^= 1;
    assert!(equipment_drop_unlocks(&wrong_field).is_none());
    let mut invalid_flags = valid.clone();
    invalid_flags[12 + 27] = 2;
    assert!(equipment_drop_unlocks(&invalid_flags).is_none());
    let mut wrong_empty = valid.clone();
    *wrong_empty.last_mut().unwrap() = 0;
    assert!(equipment_drop_unlocks(&wrong_empty).is_none());
    assert!(equipment_drop_unlocks(&[valid.clone(), valid].concat()).is_none());
}

fn fixture_save(root: &Path) -> PathBuf {
    let mut clear = vec![0u8; USER_SAVE_BYTES];
    clear[..6].copy_from_slice(b"RNNUSR");
    let mut template = ScrollRecordBytes::zeroed();
    template.write_u16(0x00, 0xE604).unwrap();
    template.write_u8(0x30, 3).unwrap();
    template.write_u8(0x31, 3).unwrap();
    let mut owned = *template.as_bytes();
    owned[0x02..0x04].copy_from_slice(&((ACCOUNT_ID >> 48) as u16).to_le_bytes());
    owned[0x04..0x06].copy_from_slice(&((ACCOUNT_ID >> 32) as u16).to_le_bytes());
    owned[0x14..0x18].copy_from_slice(&(ACCOUNT_ID as u32).to_le_bytes());
    clear[SCROLL_GROUP_OFFSET..SCROLL_GROUP_OFFSET + SCROLL_RECORD_BYTES].copy_from_slice(&owned);

    let mut at = 0x3D_DBBD;
    for (currency, value) in [(Currency::Amrita, 0u64), (Currency::Gold, 19_072_714)] {
        clear[at..at + 4].copy_from_slice(&currency.key().to_le_bytes());
        clear[at + 4..at + 8].copy_from_slice(&8u32.to_le_bytes());
        clear[at + 8..at + 16].copy_from_slice(&value.to_le_bytes());
        at += 16;
    }
    let slot = equipment_offset(SLOT).unwrap();
    clear[slot..slot + EQUIPMENT_RECORD_BYTES].copy_from_slice(&forged_record());
    // The save-wide counters a new item takes its key and serial from.
    clear[NEXT_INVENTORY_KEY_OFFSET..NEXT_INVENTORY_KEY_OFFSET + 4]
        .copy_from_slice(&0xC86Fu32.to_le_bytes());
    clear[NEXT_GENERATION_SERIAL_OFFSET..NEXT_GENERATION_SERIAL_OFFSET + 4]
        .copy_from_slice(&0x26_B007u32.to_le_bytes());
    // The generator's player state as the owner's save serializes it:
    // difficulty 3, progress 6510 / 7710 on difficulties 1..3.
    let mut at = 0x73_D515;
    clear[at..at + 9].copy_from_slice(&[0x59, 0xD3, 0xC2, 0xA6, 1, 0, 0, 0, 3]);
    at += 9;
    for (tag, value) in [
        ([0xF8, 0xEE, 0x5E, 0xD3], 6510u32),
        ([0x21, 0xFD, 0xE5, 0xCE], 7710),
        ([0x80, 0xD3, 0x87, 0xB6], 0),
    ] {
        clear[at..at + 4].copy_from_slice(&tag);
        clear[at + 4..at + 8].copy_from_slice(&0x24u32.to_le_bytes());
        clear[at + 8..at + 12].copy_from_slice(&8u32.to_le_bytes());
        for index in 1..=3 {
            let slot = at + 12 + 4 * index;
            clear[slot..slot + 4].copy_from_slice(&value.to_le_bytes());
        }
        at += 44;
    }
    nioh3_save::patch_user_checksum(&mut clear).unwrap();

    let save_path = root
        .join(ACCOUNT_ID.to_string())
        .join("SAVEDATA00")
        .join("SAVEDATA.BIN");
    std::fs::create_dir_all(save_path.parent().unwrap()).unwrap();
    std::fs::write(&save_path, encrypt_container(&clear).unwrap()).unwrap();
    save_path
}

fn host_character_audit(exchange: &mut impl FnMut(&str, Value) -> Value, save_id: &str) -> Value {
    let character = job(exchange, "save.character", json!({"save_id": save_id}));
    assert_eq!(character["state"], "completed", "{character}");
    character["result"]["equipment"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["slot_index"] == SLOT)
        .unwrap()["audit"]
        .clone()
}

fn wait_response(sink: &Arc<Mutex<Vec<u8>>>, count: usize) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let values = response_frames(&sink.lock().expect("sink lock"));
        if values.len() >= count {
            return values;
        }
        assert!(Instant::now() < deadline, "protected host response timeout");
        thread::sleep(Duration::from_millis(5));
    }
}

fn job(exchange: &mut impl FnMut(&str, Value) -> Value, method: &str, params: Value) -> Value {
    let started = exchange(method, params);
    assert_eq!(started["ok"], true, "{method}: {started}");
    let job_id = started["result"]["job_id"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let snapshot = exchange("job.snapshot", json!({"job_id": job_id}));
        if snapshot["result"]["state"] != "running" {
            return snapshot["result"].clone();
        }
        assert!(
            Instant::now() < deadline,
            "character-edit job exceeded its bounded deadline"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

enum AcceptanceHostLifecycle {
    Running {
        sender: mpsc::Sender<Vec<u8>>,
        thread: thread::JoinHandle<()>,
    },
    Closed,
}

/// The existing real framed host, with retained request/response evidence.
struct AcceptanceHost {
    lifecycle: AcceptanceHostLifecycle,
    sink: Arc<Mutex<Vec<u8>>>,
    count: usize,
    transcript: Vec<Value>,
}

impl AcceptanceHost {
    fn new(application: Box<dyn RoleApplication>) -> Self {
        let contract = Contract::load(&repo_root().join("packages/contracts")).unwrap();
        let (sender, receiver) = mpsc::channel();
        let sink = Arc::new(Mutex::new(Vec::new()));
        let host_sink = Arc::clone(&sink);
        let host_thread = thread::spawn(move || {
            let _ = serve(
                application,
                &contract,
                &mut ChannelReader {
                    receiver,
                    buffer: Vec::new(),
                },
                &mut SharedSink(host_sink),
            );
        });
        Self {
            lifecycle: AcceptanceHostLifecycle::Running {
                sender,
                thread: host_thread,
            },
            sink,
            count: 0,
            transcript: Vec::new(),
        }
    }

    fn exchange(&mut self, method: &str, params: Value) -> Value {
        self.count += 1;
        let request =
            json!({"protocol":1,"id":self.count.to_string(),"method":method,"params":params});
        match &self.lifecycle {
            AcceptanceHostLifecycle::Running { sender, .. } => {
                sender.send(frame(&request)).unwrap()
            }
            AcceptanceHostLifecycle::Closed => panic!("acceptance host is closed"),
        }
        let response = wait_response(&self.sink, self.count)[self.count - 1].clone();
        self.transcript
            .push(json!({"request":request,"response":response}));
        response
    }

    fn job(&mut self, method: &str, params: Value) -> Value {
        job(
            &mut |method, params| self.exchange(method, params),
            method,
            params,
        )
    }

    fn close(&mut self) {
        assert_eq!(
            self.exchange("shutdown", json!({}))["result"]["safe_to_shutdown"],
            true
        );
        self.release();
    }

    fn release(&mut self) {
        match std::mem::replace(&mut self.lifecycle, AcceptanceHostLifecycle::Closed) {
            AcceptanceHostLifecycle::Running { sender, thread } => {
                drop(sender);
                thread.join().unwrap();
            }
            AcceptanceHostLifecycle::Closed => {}
        }
    }
}

impl Drop for AcceptanceHost {
    fn drop(&mut self) {
        self.release();
    }
}

fn effect_semantics(record: &[u8]) -> Vec<(u16, u32, i32, u8, u8, u8)> {
    (0..7)
        .filter_map(|index| {
            let entry = &record[0x34 + index * 0x18..0x4C + index * 0x18];
            let id = u32::from_le_bytes(entry[4..8].try_into().unwrap());
            (id != u32::MAX).then(|| {
                (
                    u16::from_le_bytes(entry[0..2].try_into().unwrap()),
                    id,
                    i32::from_le_bytes(entry[8..12].try_into().unwrap()),
                    entry[0x0C],
                    entry[0x0D] & 0x3F,
                    entry[0x0E] & 7,
                )
            })
        })
        .collect()
}

#[test]
fn hell_seed_search_review_commit_and_reload_preserve_the_native_candidate() {
    let evidence_base = std::env::var_os("NIOH3_HELL_E2E_EVIDENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            build_root().join("deliverables/hell-weapon-seed-search-20261116/host-e2e")
        });
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = evidence_base.join(format!("run-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&evidence_base).unwrap();
    std::fs::create_dir(&root).unwrap();
    let save_path = fixture_save(&root);
    // The owner's long-running save reached this native u32 key range. A
    // synthetic low-key-only fixture would miss the old save-path u16 guard.
    let mut high_key_source = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    high_key_source[NEXT_INVENTORY_KEY_OFFSET..NEXT_INVENTORY_KEY_OFFSET + 4]
        .copy_from_slice(&255_761u32.to_le_bytes());
    high_key_source[NEXT_GENERATION_SERIAL_OFFSET..NEXT_GENERATION_SERIAL_OFFSET + 4]
        .copy_from_slice(&11_349_840u32.to_le_bytes());
    nioh3_save::patch_user_checksum(&mut high_key_source).unwrap();
    std::fs::write(&save_path, encrypt_container(&high_key_source).unwrap()).unwrap();
    let original = std::fs::read(&save_path).unwrap();
    let data = repo_root().join("data");
    let engine = Engine::load(
        &data,
        &repo_root().join("packages/contracts"),
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let mut runtime = AcceptanceHost::new(Box::new(
        RuntimeApplication::new(root.join("runtime-state"), &data, engine.context().clone())
            .unwrap(),
    ));
    let mut save = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("save-state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(runtime.exchange("handshake", json!({}))["ok"], true);
    assert_eq!(save.exchange("handshake", json!({}))["ok"], true);
    let registered = save.job("save.register", json!({"path":save_path}));
    let save_id = registered["result"]["save_id"]
        .as_str()
        .unwrap()
        .to_string();
    let character = save.job("save.character", json!({"save_id":save_id}));
    let source = character["result"]["source_sha256"].clone();
    let request = json!({"item_id":0x4BF7,"rarity":4,"level":170,"plus":22,"difficulty":1,
        "progress":[6510,7710,0,7710],"hell":true,"limit":200,
        "want":[0x8641,0x511C,0x9982,0xD7EF,0x590C]});
    let found = runtime.exchange("runtime.equipment_seeds", request.clone());
    assert_eq!(found["ok"], true, "{found}");
    let results = &found["result"];
    assert_eq!(results["generation_context"], "hell_conversion_zero_flags");
    let outcomes = results["outcomes"].as_array().unwrap();
    assert!(!outcomes.is_empty());
    for outcome in outcomes {
        for wanted in request["want"].as_array().unwrap() {
            assert!(outcome["effects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|effect| effect["effect_id"] == *wanted));
        }
    }
    let selected = outcomes
        .iter()
        .find(|outcome| outcome["seed"] == 0x698C)
        .expect("known native conversion seed");
    let addition = json!({"item_id":results["item_id"],"rarity":results["rarity"],"level":results["level"],
        "plus":results["plus"],"difficulty":results["difficulty"],"hell":true,"hell_skill":0x3435,
        "seed":selected["seed"],"generation_context":results["generation_context"],
        "generation_progress":results["progress"],"generation_level":results["generation_level"],
        "candidate_digest":selected["candidate_digest"]});
    let mut checks = Vec::new();
    for (name, field, replacement) in [
        ("wrong-digest", "candidate_digest", json!("0".repeat(64))),
        ("wrong-progress", "generation_progress", json!([0, 0, 0, 0])),
        (
            "wrong-context",
            "generation_context",
            json!("reward_zero_flags"),
        ),
        ("changed-seed", "seed", json!(0x698D)),
        ("changed-level", "level", json!(171)),
        ("changed-generation-level", "generation_level", json!(171)),
        ("changed-plus", "plus", json!(23)),
        ("wrong-skill", "hell_skill", json!(0x8D12)),
        (
            "renderer-effects-override",
            "effects",
            json!([{"effect_id":0xFFFE,"value":1}]),
        ),
    ] {
        let mut changed = addition.clone();
        changed[field] = replacement;
        let rejected = save.job(
            "save.prepare_character_edit",
            json!({"save_id":save_id,"source_sha256":source,"add":[changed]}),
        );
        assert_eq!(rejected["state"], "failed", "{name}: {rejected}");
        assert_eq!(std::fs::read(&save_path).unwrap(), original);
        checks.push(json!({"name":name,"rejected_before_write":true,"response":rejected}));
    }
    let mut unbound = addition.clone();
    for field in [
        "candidate_digest",
        "generation_context",
        "generation_progress",
        "generation_level",
    ] {
        unbound.as_object_mut().unwrap().remove(field);
    }
    let rejected = save.job(
        "save.prepare_character_edit",
        json!({"save_id":save_id,"source_sha256":source,"add":[unbound]}),
    );
    assert_eq!(rejected["state"], "failed", "{rejected}");
    assert_eq!(std::fs::read(&save_path).unwrap(), original);
    checks.push(json!({"name":"unbound-hell","rejected_before_write":true,"response":rejected}));
    let mut impossible = request.clone();
    impossible["want"] = json!([0xFFFE]);
    let empty = runtime.exchange("runtime.equipment_seeds", impossible);
    assert_eq!(empty["ok"], true, "{empty}");
    assert_eq!(empty["result"]["matches"], 0);
    assert_eq!(empty["result"]["outcomes"], json!([]));
    let plan = save.job(
        "save.prepare_character_edit",
        json!({"save_id":save_id,"source_sha256":source,"add":[addition]}),
    );
    assert_eq!(plan["state"], "completed", "{plan}");
    let preview = &plan["result"]["preview"]["added"][0];
    assert_eq!(preview["after"]["hell"], true, "{preview}");
    assert_eq!(preview["after"]["hell_skill"], 0x3435, "{preview}");
    let slot = preview["slot_index"].as_u64().unwrap() as usize;
    let committed = save.job("save.commit", json!({"plan_id":plan["result"]["plan_id"]}));
    assert_eq!(
        committed["result"]["commit_status"], "committed",
        "{committed}"
    );
    let encrypted = std::fs::read(&save_path).unwrap();
    let clear = decrypt_container(&encrypted).unwrap();
    let record = equipment_record(&clear, slot).unwrap();
    let native_document: Value = serde_json::from_slice(
        &std::fs::read(
            repo_root().join("crates/nioh3-data/tests/fixtures/equipment_natural_v202.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let native_hex = native_document["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["source"] == "inserted-hell")
        .unwrap()["record"]
        .as_str()
        .unwrap();
    let native: Vec<u8> = (0..native_hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&native_hex[at..at + 2], 16).unwrap())
        .collect();
    assert_eq!(effect_semantics(record), effect_semantics(&native));
    assert_eq!(&record[0x10..0x12], &native[0x10..0x12]);
    assert_eq!(record[0x1A] & 0x10, 0x10);
    assert_eq!(equipment_counters(&clear).unwrap(), (255_762, 11_349_841));
    assert_eq!(equipment_fields(record).unwrap().inventory_key, 255_761);
    save.close();
    let mut reload_host = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("save-state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(reload_host.exchange("handshake", json!({}))["ok"], true);
    let registered_again = reload_host.job("save.register", json!({"path":save_path}));
    let reload_id = registered_again["result"]["save_id"].clone();
    let reloaded = reload_host.job("save.character", json!({"save_id":reload_id}));
    let row = reloaded["result"]["equipment"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["slot_index"] == slot)
        .unwrap();
    assert_eq!(row["hell"], true);
    assert_eq!(row["hell_skill"], 0x3435);
    runtime.close();
    reload_host.close();
    std::fs::write(
        root.join("reload-transcript.json"),
        serde_json::to_vec_pretty(&reload_host.transcript).unwrap(),
    )
    .unwrap();
    std::fs::write(
        root.join("runtime-transcript.json"),
        serde_json::to_vec_pretty(&runtime.transcript).unwrap(),
    )
    .unwrap();
    std::fs::write(
        root.join("save-transcript.json"),
        serde_json::to_vec_pretty(&save.transcript).unwrap(),
    )
    .unwrap();
    std::fs::write(root.join("stored-record.bin"), record).unwrap();
    let sources: Vec<Value> = ["crates/nioh3-domain/src/equipment_generation.rs",
        "crates/nioh3-protected/src/equipment_seeds.rs", "crates/nioh3-protected/tests/host_character_edit.rs",
        "crates/nioh3-save/src/character.rs",
        "packages/contracts/protected-request.schema.json", "packages/contracts/protected-response.schema.json",
        "crates/nioh3-data/tests/fixtures/equipment_natural_v202.json"].into_iter().map(|relative| {
            json!({"path":relative,"sha256":digest(&std::fs::read(repo_root().join(relative)).unwrap())})
        }).collect();
    std::fs::write(root.join("acceptance.json"),serde_json::to_vec_pretty(&json!({
        "pass":true,"scope":"real framed runtime search and encrypted owned-copy save transaction; no live game",
        "request":request,"selected":selected,"addition":addition,"plan":plan,"commit":committed,
        "reloaded":row,"rejections":checks,"source_sha256":digest(&original),
        "saved_sha256":digest(&encrypted),"record_sha256":digest(record),
        "native_fixture_semantics_equal":true,"game_or_real_save_accessed":false,
        "sources":sources,"generation_context_digest":engine.context().digest(),
        "repeat_command":["cargo","test","--locked","--offline","--manifest-path",
            "crates/nioh3-protected/Cargo.toml","--test","host_character_edit",
            "hell_seed_search_review_commit_and_reload_preserve_the_native_candidate","--","--nocapture"],
    })).unwrap()).unwrap();
    println!("Hell equipment E2E artifact: {}", root.display());
}

#[test]
fn character_edits_commit_through_the_save_transaction() {
    let root = build_root()
        .join("tmp")
        .join(format!("nioh3-character-edit-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let save_path = fixture_save(&root);
    let original = std::fs::read(&save_path).unwrap();
    let data = repo_root().join("data");
    let contracts = repo_root().join("packages").join("contracts");
    let engine = Engine::load(
        &data,
        &contracts,
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let application: Box<dyn RoleApplication> = Box::new(
        SaveApplication::new(root.join("state"), &data, engine.context().clone()).unwrap(),
    );
    let contract = Contract::load(&contracts).unwrap();
    let (sender, receiver) = mpsc::channel();
    let sink = Arc::new(Mutex::new(Vec::new()));
    let host_sink = Arc::clone(&sink);
    let host = thread::spawn(move || {
        serve(
            application,
            &contract,
            &mut ChannelReader {
                receiver,
                buffer: Vec::new(),
            },
            &mut SharedSink(host_sink),
        )
        .unwrap();
    });
    let mut count = 0usize;
    let mut exchange = |method: &str, params: Value| -> Value {
        count += 1;
        let request =
            json!({"protocol": 1, "id": count.to_string(), "method": method, "params": params});
        sender.send(frame(&request)).unwrap();
        wait_response(&sink, count)[count - 1].clone()
    };
    assert_eq!(exchange("handshake", json!({}))["ok"], true);
    let registered = job(&mut exchange, "save.register", json!({"path": save_path}));
    let save_id = registered["result"]["save_id"]
        .as_str()
        .unwrap()
        .to_string();
    let inventory = job(&mut exchange, "save.inventory", json!({"save_id": save_id}));
    assert_eq!(inventory["state"], "completed", "{inventory}");

    // A live count or scroll edit follows its scroll into a save the game has
    // written since the inventory was read, rather than refusing every edit
    // after an autosave.
    let snapshot_id = inventory["result"]["snapshot_id"].clone();
    let source_of = |exchange: &mut dyn FnMut(&str, Value) -> Value| {
        let mut call = |method: &str, params: Value| exchange(method, params);
        job(
            &mut call,
            "save.count_edit_source",
            json!({"save_id": save_id, "snapshot_id": snapshot_id, "slot_index": 0}),
        )
    };
    let before_autosave = source_of(&mut exchange);
    assert_eq!(before_autosave["state"], "completed", "{before_autosave}");
    let mut autosaved = decrypt_container(&original).unwrap();
    let gold = 0x3D_DBBD + 16 + 8;
    autosaved[gold..gold + 8].copy_from_slice(&19_072_000u64.to_le_bytes());
    nioh3_save::patch_user_checksum(&mut autosaved).unwrap();
    let autosaved = encrypt_container(&autosaved).unwrap();
    std::fs::write(&save_path, &autosaved).unwrap();
    let after_autosave = source_of(&mut exchange);
    assert_eq!(after_autosave["state"], "completed", "{after_autosave}");
    let (old, new) = (
        &before_autosave["result"]["count_source"],
        &after_autosave["result"]["count_source"],
    );
    assert_eq!(old["record_hex"], new["record_hex"]);
    assert!(new["source_sha256"]
        .as_str()
        .unwrap()
        .eq_ignore_ascii_case(&digest(&autosaved)));
    std::fs::write(&save_path, &original).unwrap();

    let character = job(&mut exchange, "save.character", json!({"save_id": save_id}));
    assert_eq!(character["state"], "completed", "{character}");
    let character = &character["result"];
    assert_eq!(character["currencies"]["gold"], 19_072_714);
    assert_eq!(character["currencies"]["amrita"], 0);
    let rows = character["equipment"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["slot_index"], SLOT);
    assert_eq!(rows[0]["item_id"], 0x8D5B);
    assert_eq!(rows[0]["effects"][0]["effect_id"], 0xA166);
    let source = character["source_sha256"].as_str().unwrap().to_string();
    assert!(source.eq_ignore_ascii_case(&digest(&original)));

    let stale = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": "0".repeat(64), "currencies": {"gold": 1}}),
    );
    assert_eq!(stale["state"], "failed", "{stale}");
    let empty = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source,
               "equipment": [{"slot_index": 0, "patch": {"plus": 5}}]}),
    );
    assert_eq!(empty["state"], "failed", "{empty}");
    assert_eq!(std::fs::read(&save_path).unwrap(), original);

    let plan = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({
            "save_id": save_id,
            "source_sha256": source,
            "currencies": {"gold": 19_072_715, "amrita": 0},
            "equipment": [{"slot_index": SLOT, "patch": {
                "plus": 20,
                "effects": [{"index": 0, "effect_id": 0x8D2B, "value": 4}],
            }}],
        }),
    );
    assert_eq!(plan["state"], "completed", "{plan}");
    let plan = &plan["result"];
    assert_eq!(plan["kind"], "edit");
    assert_eq!(plan["preview"]["modded"], true);
    assert_eq!(
        plan["preview"]["equipment"][0]["after"]["audit"]["verdict"],
        "natural"
    );
    assert_eq!(plan["preview"]["currencies"].as_array().unwrap().len(), 1);
    assert_eq!(std::fs::read(&save_path).unwrap(), original);

    // Real framed-host refusal: the game-like encrypted save changes after the
    // reviewed plan, before write intent. No phantom operation is created.
    let mut changed_plain = decrypt_container(&original).unwrap();
    let changed_slot = equipment_offset(SLOT).unwrap();
    changed_plain[changed_slot + 0x0A..changed_slot + 0x0C].copy_from_slice(&6u16.to_le_bytes());
    nioh3_save::patch_user_checksum(&mut changed_plain).unwrap();
    let changed_save = encrypt_container(&changed_plain).unwrap();
    std::fs::write(&save_path, &changed_save).unwrap();
    let refused = job(
        &mut exchange,
        "save.commit",
        json!({"plan_id":plan["plan_id"]}),
    );
    assert_eq!(refused["state"], "failed", "{refused}");
    assert_eq!(
        refused["error"]["message"],
        "Save changed after preparation; no write attempted"
    );
    assert_eq!(std::fs::read(&save_path).unwrap(), changed_save);
    let history = job(&mut exchange, "save.operations", json!({"save_id":save_id}));
    assert!(history["result"]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["operation_id"] != plan["plan_id"]));
    let evidence = build_root().join("deliverables/codex-v083-install-selection-20260930/backend");
    std::fs::create_dir_all(&evidence).unwrap();
    std::fs::write(evidence.join("stale-plan-host.json"),serde_json::to_vec_pretty(&json!({"pass":true,
        "boundary":"real framed host, isolated synthetic encrypted save; no game/real save","refusal":refused,"history":history,"changedSaveUntouched":true})).unwrap()).unwrap();
    std::fs::write(&save_path, &original).unwrap();

    // The core refuses a commit after the outer intent exists: the intent closes
    // as not committed instead of reading as a claimed write.
    let refused_plan = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({
            "save_id":save_id,"source_sha256":source,"currencies":{"gold":19_072_716,"amrita":0},
        }),
    );
    assert_eq!(refused_plan["state"], "completed", "{refused_plan}");
    let refused_id = refused_plan["result"]["plan_id"].as_str().unwrap();
    let foreign = root
        .join("state")
        .join("protected-internal")
        .join("v2-operations");
    std::fs::create_dir_all(&foreign).unwrap();
    let foreign = foreign.join(format!("{}.json", "9".repeat(32)));
    std::fs::write(
        &foreign,
        json!({"operation_id":"9".repeat(32),"kind":"edit","outcome":"pending",
               "installed_sha256":null,"backup_id":null,"message":null})
        .to_string(),
    )
    .unwrap();
    let refused = job(&mut exchange, "save.commit", json!({"plan_id":refused_id}));
    assert_eq!(refused["state"], "failed", "{refused}");
    std::fs::remove_file(&foreign).unwrap();
    let closed = job(
        &mut exchange,
        "save.operation",
        json!({"plan_id":refused_id}),
    );
    assert_eq!(
        closed["result"]["commit_status"], "not_committed",
        "{closed}"
    );
    assert_eq!(std::fs::read(&save_path).unwrap(), original);

    // Restoring bytes does not restore the prepared file fingerprint. A fresh
    // review is required even after the synthetic source has its old hash.
    let fresh = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({
            "save_id":save_id,"source_sha256":source,"currencies":{"gold":19_072_715,"amrita":0},
            "equipment":[{"slot_index":SLOT,"patch":{"plus":20,"effects":[{"index":0,"effect_id":0x8D2B,"value":4}]}}]
        }),
    );
    assert_eq!(fresh["state"], "completed", "{fresh}");
    let plan = &fresh["result"];

    let receipt = job(
        &mut exchange,
        "save.commit",
        json!({"plan_id": plan["plan_id"].as_str().unwrap()}),
    );
    assert_eq!(receipt["state"], "completed", "{receipt}");
    assert_eq!(receipt["result"]["commit_status"], "committed", "{receipt}");

    let after = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let before = decrypt_container(&original).unwrap();
    assert_eq!(read_currency(&after, Currency::Gold).unwrap(), 19_072_715);
    let slot = equipment_offset(SLOT).unwrap();
    let fields = equipment_fields(&after[slot..slot + EQUIPMENT_RECORD_BYTES]).unwrap();
    assert_eq!(fields.plus, 20);
    assert_eq!(fields.effects[0], (0x8D2B, 4));
    let checksum = nioh3_save::codec::USER_CHECKSUM_VALUE_OFFSET;
    let changed: Vec<usize> = (0..before.len())
        .filter(|index| before[*index] != after[*index])
        .collect();
    let gold_value = 0x3D_DBBD + 16 + 8;
    let unexpected: Vec<usize> = changed
        .iter()
        .copied()
        .filter(|offset| {
            !((gold_value..gold_value + 8).contains(offset)
                || (slot..slot + EQUIPMENT_RECORD_BYTES).contains(offset)
                || (checksum..checksum + 4).contains(offset))
        })
        .collect();
    assert!(
        unexpected.is_empty(),
        "unexpected changes at {unexpected:x?}"
    );
    let backups = job(&mut exchange, "save.backups", json!({"save_id": save_id}));
    assert_eq!(backups["state"], "completed", "{backups}");

    // A save-file removal also takes a worn item out of its sets: the forged
    // record is worn (set word +0xEC = 3), which the live path refuses.
    assert!(fields.worn);
    let character = job(&mut exchange, "save.character", json!({"save_id": save_id}));
    let source = character["result"]["source_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let both = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source,
               "equipment": [{"slot_index": SLOT, "patch": {"plus": 5}}],
               "remove": [{"slot_index": SLOT}]}),
    );
    assert_eq!(both["state"], "failed", "{both}");
    let removal = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source, "remove": [{"slot_index": SLOT}]}),
    );
    assert_eq!(removal["state"], "completed", "{removal}");
    let removed = removal["result"]["preview"]["removed"].as_array().unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0]["before"]["item_id"], 0x8D5B);
    assert_eq!(removal["result"]["preview"]["modded"], false);
    let edited = std::fs::read(&save_path).unwrap();
    let receipt = job(
        &mut exchange,
        "save.commit",
        json!({"plan_id": removal["result"]["plan_id"].as_str().unwrap()}),
    );
    assert_eq!(receipt["result"]["commit_status"], "committed", "{receipt}");
    let before = decrypt_container(&edited).unwrap();
    let after = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let freed = &after[slot..slot + EQUIPMENT_RECORD_BYTES];
    assert!(nioh3_save::character::equipment_slot_is_empty(freed));
    assert!(!nioh3_save::character::equipment_is_worn(freed));
    let unexpected: Vec<usize> = (0..before.len())
        .filter(|index| before[*index] != after[*index])
        .filter(|offset| {
            !((slot..slot + EQUIPMENT_RECORD_BYTES).contains(offset)
                || (checksum..checksum + 4).contains(offset))
        })
        .collect();
    assert!(unexpected.is_empty(), "removal changed {unexpected:x?}");

    // Adding equipment writes a new record into the first free slot after the
    // occupied tail and advances the key and serial counters, as a purchase does.
    let character = job(&mut exchange, "save.character", json!({"save_id": save_id}));
    let source = character["result"]["source_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let unknown = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source,
               "add": [{"item_id": 1, "level": 175, "rarity": 3, "effects": []}]}),
    );
    assert_eq!(unknown["state"], "failed", "{unknown}");
    let wooden_sword = json!({"item_id": 0x27BF, "level": 175, "rarity": 3, "effects": [
        {"effect_id": 0x68F1, "value": 42},
        {"effect_id": 0x1589, "value": 80},
        {"effect_id": 0x16E5, "value": 11},
    ]});
    let addition = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source, "add": [wooden_sword]}),
    );
    assert_eq!(addition["state"], "completed", "{addition}");
    let added = addition["result"]["preview"]["added"].as_array().unwrap();
    assert_eq!(added.len(), 1);
    let new_slot = added[0]["slot_index"].as_u64().unwrap() as usize;
    assert_eq!(added[0]["after"]["item_id"], 0x27BF);
    assert!(added[0]["audit"].is_object(), "{addition}");
    let before = std::fs::read(&save_path).unwrap();
    let receipt = job(
        &mut exchange,
        "save.commit",
        json!({"plan_id": addition["result"]["plan_id"].as_str().unwrap()}),
    );
    assert_eq!(receipt["result"]["commit_status"], "committed", "{receipt}");
    let before = decrypt_container(&before).unwrap();
    let after = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let record = equipment_record(&after, new_slot).unwrap();
    let fields = equipment_fields(record).unwrap();
    assert_eq!(
        (
            fields.item_id,
            fields.level,
            fields.rarity,
            fields.inventory_key
        ),
        (0x27BF, 175, 3, 0xC86F)
    );
    assert_eq!(
        fields
            .effects
            .iter()
            .filter(|(id, _)| *id != u32::MAX)
            .count(),
        3
    );
    assert!(!fields.worn);
    assert_eq!(equipment_counters(&after).unwrap(), (0xC870, 0x26_B008));
    let new_at = equipment_offset(new_slot).unwrap();
    let unexpected: Vec<usize> = (0..before.len())
        .filter(|index| before[*index] != after[*index])
        .filter(|offset| {
            !((new_at..new_at + EQUIPMENT_RECORD_BYTES).contains(offset)
                || (NEXT_INVENTORY_KEY_OFFSET..NEXT_INVENTORY_KEY_OFFSET + 4).contains(offset)
                || (NEXT_GENERATION_SERIAL_OFFSET..NEXT_GENERATION_SERIAL_OFFSET + 4)
                    .contains(offset)
                || (checksum..checksum + 4).contains(offset))
        })
        .collect();
    assert!(unexpected.is_empty(), "addition changed {unexpected:x?}");

    // A legal add names a seed: the plan writes the record the game's
    // generator builds from it, with the difficulty and progress re-read
    // from the save.
    let character = job(&mut exchange, "save.character", json!({"save_id": save_id}));
    let generation = &character["result"]["generation"];
    assert_eq!(generation["difficulty"], 3, "{character}");
    assert_eq!(
        generation["difficulties"][2],
        json!({"difficulty": 3, "progress": [6510, 7710, 0, 7710]})
    );
    let source = character["result"]["source_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let unplayed = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source,
               "add": [{"item_id": 0x27BF, "level": 170, "rarity": 4, "seed": 0x3A5C, "difficulty": 5}]}),
    );
    assert_eq!(unplayed["state"], "failed", "{unplayed}");
    let seeded = json!({"item_id": 0x27BF, "level": 170, "plus": 2, "rarity": 4, "seed": 0x3A5C, "difficulty": 3});
    let addition = job(
        &mut exchange,
        "save.prepare_character_edit",
        json!({"save_id": save_id, "source_sha256": source, "add": [seeded]}),
    );
    assert_eq!(addition["state"], "completed", "{addition}");
    let added = &addition["result"]["preview"]["added"][0];
    assert_eq!(added["seeded"], true);
    // A chosen seed reproduces the lottery; this empty test character has no
    // public source for the supplied level and reinforcement.
    assert_eq!(added["audit"]["verdict"], "unverified", "{addition}");
    assert_eq!(added["audit"]["affixes_replayed"], true, "{addition}");
    let seeded_slot = added["slot_index"].as_u64().unwrap() as usize;
    let before = std::fs::read(&save_path).unwrap();
    let receipt = job(
        &mut exchange,
        "save.commit",
        json!({"plan_id": addition["result"]["plan_id"].as_str().unwrap()}),
    );
    assert_eq!(receipt["result"]["commit_status"], "committed", "{receipt}");
    let before = decrypt_container(&before).unwrap();
    let after = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let state = nioh3_domain::equipment_generation::PlayerState {
        type_class: 3,
        progress: [6510, 7710, 0, 7710],
    };
    let generated = nioh3_protected::equipment_seeds::generated_record(
        &repo_root().join("data"),
        &seeded,
        state,
    )
    .unwrap();
    let expected = nioh3_save::character::build_generated_equipment_record(
        equipment_record(&before, seeded_slot).unwrap(),
        &generated,
        0xC870,
        0x26_B008,
    )
    .unwrap();
    assert_eq!(
        equipment_record(&after, seeded_slot).unwrap(),
        expected.as_slice()
    );
    assert_eq!(equipment_counters(&after).unwrap(), (0xC871, 0x26_B009));

    let shutdown = exchange("shutdown", json!({}));
    assert_eq!(shutdown["result"]["safe_to_shutdown"], true, "{shutdown}");
    drop(sender);
    host.join().unwrap();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn seeded_replay_audit_distinguishes_native_sources_and_group_conflicts() {
    let root = build_root()
        .join("tmp")
        .join(format!("nioh3-seed-group-audit-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let save_path = fixture_save(&root);
    let data = repo_root().join("data");
    let contracts = repo_root().join("packages").join("contracts");

    // Construct the same generated inventory record the production add path stores.
    let request = json!({
        "item_id": 0x27BF, "level": 170, "plus": 2, "rarity": 4,
        "seed": 0x3A5C, "difficulty": 3,
    });
    let state = nioh3_domain::equipment_generation::PlayerState {
        type_class: 3,
        progress: [6510, 7710, 0, 7710],
    };
    let generated =
        nioh3_protected::equipment_seeds::generated_record(&data, &request, state).unwrap();
    let natural_record = nioh3_save::character::build_generated_equipment_record(
        &vec![0; EQUIPMENT_RECORD_BYTES],
        &generated,
        0xC86F,
        0x26_B007,
    )
    .unwrap();
    let group_offset = (0..7)
        .map(|index| 0x34 + index * 0x18)
        .find(|offset| {
            u32::from_le_bytes(natural_record[offset + 4..offset + 8].try_into().unwrap())
                != u32::MAX
        })
        .expect("the seeded record has an occupied effect");
    let original_group = u16::from_le_bytes(
        natural_record[group_offset..group_offset + 2]
            .try_into()
            .unwrap(),
    );
    let mutated_group = original_group ^ 1;
    assert_ne!(original_group, mutated_group);
    let mut mutated_record = natural_record.clone();
    mutated_record[group_offset..group_offset + 2].copy_from_slice(&mutated_group.to_le_bytes());
    for (index, (before, after)) in natural_record.iter().zip(&mutated_record).enumerate() {
        if !(group_offset..group_offset + 2).contains(&index) {
            assert_eq!(before, after, "unexpected record mutation at {index:#x}");
        }
    }

    // Install the natural record in the synthetic save, retaining a valid save checksum.
    let encrypted = std::fs::read(&save_path).unwrap();
    let mut plain = decrypt_container(&encrypted).unwrap();
    let record_offset = equipment_offset(SLOT).unwrap();
    plain[record_offset..record_offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(&natural_record);
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    std::fs::write(&save_path, encrypt_container(&plain).unwrap()).unwrap();

    let engine = Engine::load(
        &data,
        &contracts,
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let application: Box<dyn RoleApplication> = Box::new(
        SaveApplication::new(root.join("state"), &data, engine.context().clone()).unwrap(),
    );
    let contract = Contract::load(&contracts).unwrap();
    let (sender, receiver) = mpsc::channel();
    let sink = Arc::new(Mutex::new(Vec::new()));
    let host_sink = Arc::clone(&sink);
    let host = thread::spawn(move || {
        serve(
            application,
            &contract,
            &mut ChannelReader {
                receiver,
                buffer: Vec::new(),
            },
            &mut SharedSink(host_sink),
        )
        .unwrap();
    });
    let mut count = 0usize;
    let mut exchange = |method: &str, params: Value| -> Value {
        count += 1;
        let request =
            json!({"protocol": 1, "id": count.to_string(), "method": method, "params": params});
        sender.send(frame(&request)).unwrap();
        wait_response(&sink, count)[count - 1].clone()
    };
    assert_eq!(exchange("handshake", json!({}))["ok"], true);
    let registered = job(&mut exchange, "save.register", json!({"path": save_path}));
    let save_id = registered["result"]["save_id"]
        .as_str()
        .unwrap()
        .to_string();

    let replay_audit = |plain: &[u8], slot: usize| {
        let offset = equipment_offset(slot).unwrap();
        let progress = nioh3_save::character::generation_progress(plain);
        let history = nioh3_save::character::EquipmentDropHistory::from_plain(plain);
        nioh3_protected::equipment_rules::audit_with_seed_replay(
            &data,
            &plain[offset..offset + EQUIPMENT_RECORD_BYTES],
            progress.as_ref(),
            Some(&history),
        )
    };
    let replay_rows = |plain: &[u8], response: &Value| {
        response["result"]["equipment"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let slot = row["slot_index"].as_u64().unwrap() as usize;
                json!({"slot_index": slot, "audit": replay_audit(plain, slot)})
            })
            .collect::<Vec<_>>()
    };
    let natural_audit = host_character_audit(&mut exchange, &save_id);
    assert_eq!(natural_audit["verdict"], "natural", "{natural_audit}");
    let source = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let original_replay = replay_audit(&source, SLOT);

    // The exact audit and the ordinary affix checker answer separate questions.
    let mut changed_seed = natural_record.clone();
    changed_seed[0x23] ^= 0x40;
    let mut plain = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    plain[record_offset..record_offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(&changed_seed);
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let pending_save = encrypt_container(&plain).unwrap();
    std::fs::write(&save_path, &pending_save).unwrap();
    let pending_audit = host_character_audit(&mut exchange, &save_id);
    assert_eq!(std::fs::read(&save_path).unwrap(), pending_save);
    assert_eq!(pending_audit, natural_audit);
    let pending_replay = replay_audit(&plain, SLOT);
    assert_eq!(pending_replay["verdict"], "unverified", "{pending_replay}");
    assert_eq!(pending_replay["unverified"][0]["code"], "unverified_route");

    // Change only one occupied entry's two-byte group key, then rewrite the
    // synthetic encrypted save through its normal checksum/encryption format.
    let mut plain = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    plain[record_offset..record_offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(&natural_record);
    plain[record_offset + group_offset..record_offset + group_offset + 2]
        .copy_from_slice(&mutated_group.to_le_bytes());
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    std::fs::write(&save_path, encrypt_container(&plain).unwrap()).unwrap();

    let mutated_audit = host_character_audit(&mut exchange, &save_id);

    // Re-read all eighteen retained drops together through the production job.
    let captured: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_natural_v202.json"
    ))
    .unwrap();
    let sources: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_drop_sources_v202.json"
    ))
    .unwrap();
    let cases = sources["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 18);
    let history = historical_drop_history();
    let history_at = 0x36_E376;
    plain[history_at..history_at + history.len()].copy_from_slice(&history);
    let mut items = Vec::new();
    let records: Vec<_> = captured["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| decode_hex(entry["record"].as_str().unwrap()))
        .collect();
    for (i, case) in cases.iter().enumerate() {
        let word = |field: &str| {
            u16::from_str_radix(case[field].as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
        };
        let (item, seed) = (word("item"), word("seed"));
        let raw = records
            .iter()
            .find(|r| r[..2] == item.to_le_bytes() && r[0x22..0x24] == seed.to_le_bytes())
            .unwrap();
        let at = equipment_offset(SLOT + i).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(raw);
        items.push(item);
    }
    let writers: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_post_writers_v202.json"
    ))
    .unwrap();
    let cores = writers["soul"].as_array().unwrap();
    for (index, row) in cores.iter().enumerate() {
        let at = equipment_offset(SLOT + items.len() + index).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES]
            .copy_from_slice(&decode_hex(row["record"].as_str().unwrap()));
    }
    let smith_start = SLOT + items.len() + cores.len();
    for (i, key) in ["smith", "smith_grace"].into_iter().enumerate() {
        let at = equipment_offset(smith_start + i).unwrap();
        let raw = decode_hex(writers[key]["after"].as_str().unwrap());
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&raw);
        let missing_progress =
            nioh3_protected::equipment_rules::audit_json_replayed(&data, &raw, None);
        assert_eq!(
            missing_progress["verdict"], "unverified",
            "{key}: {missing_progress}"
        );
    }
    let sequence_start = smith_start + 2;
    let sequences = writers["soul_sequences"].as_array().unwrap();
    assert_eq!(sequences.len(), 30);
    for (i, row) in sequences.iter().enumerate() {
        let at = equipment_offset(sequence_start + i).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES]
            .copy_from_slice(&decode_hex(row["record"].as_str().unwrap()));
    }
    let stone_cases: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_penance_v202.json"
    ))
    .unwrap();
    let stone_cases = stone_cases["cases"].as_array().unwrap();
    let stone_start = sequence_start + sequences.len();
    for (i, case) in stone_cases.iter().enumerate() {
        let at = equipment_offset(stone_start + i).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES]
            .copy_from_slice(&decode_hex(case["after"].as_str().unwrap()));
    }
    let rejected_start = stone_start + stone_cases.len();
    let mut rejected = 0;
    for raw in records.iter().filter(|r| {
        matches!(
            u16::from_le_bytes([r[0], r[1]]),
            0xC928 | 0xE696 | 0xA36B | 0xDC25 | 0x9BB6
        ) && r[48] == 4
    }) {
        for (offset, value) in [(8, 65535u16), (10, 65535), (32, 2)] {
            let mut changed = raw.clone();
            changed[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            let at = equipment_offset(rejected_start + rejected).unwrap();
            plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&changed);
            rejected += 1;
        }
    }
    assert!(rejected >= 15);
    let stone_at = 0x47_6AF7;
    let stone = active_third_cycle_stone();
    let groups = captured_soul_group_directory();
    let group_at = 0x44_4892;
    let grant_at = 0x3D_DA66;
    let grants = historical_content_grants();
    for (with_history, with_grants) in [(true, true), (true, false), (false, true)] {
        if with_history {
            plain[group_at..group_at + groups.len()].copy_from_slice(&groups);
            plain[stone_at..stone_at + stone.len()].copy_from_slice(&stone);
        } else {
            plain[group_at..group_at + groups.len()].fill(0);
            plain[stone_at..stone_at + stone.len()].fill(0);
        }
        plain[grant_at..grant_at + grants.len()].copy_from_slice(&grants);
        if !with_grants {
            plain[grant_at + 12 + 8] = 0;
            for i in 0..sequences.len() {
                let at = equipment_offset(sequence_start + i).unwrap();
                plain[at..at + EQUIPMENT_RECORD_BYTES].fill(0);
            }
        }
        if !with_history {
            plain[history_at..history_at + history.len()].fill(0);
        }
        nioh3_save::patch_user_checksum(&mut plain).unwrap();
        let saved = encrypt_container(&plain).unwrap();
        std::fs::write(&save_path, &saved).unwrap();
        let character = job(&mut exchange, "save.character", json!({"save_id": save_id}));
        assert_eq!(character["state"], "completed", "{character}");
        let rows = replay_rows(&plain, &character);
        for (i, &item) in items.iter().enumerate() {
            let audit = &rows.iter().find(|r| r["slot_index"] == SLOT + i).unwrap()["audit"];
            let missing_unlock = !with_history && matches!(item, 0xA36B | 0xC928 | 0xDC25);
            if (item == 0xC928 && !with_grants) || missing_unlock {
                assert_eq!(audit["verdict"], "unverified", "{item:04x}: {audit}");
                let code = if item == 0xC928 && with_history {
                    "reward_requires_dlc"
                } else {
                    "unverified_route"
                };
                assert!(
                    audit["unverified"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["code"] == code),
                    "{item:04x}: {audit}"
                );
            } else {
                assert_eq!(audit["verdict"], "unverified", "{item:04x}: {audit}");
                assert_eq!(audit["affixes_replayed"], true, "{audit}");
                assert_eq!(
                    audit["unverified"][0]["code"], "unverified_acquisition",
                    "{audit}"
                );
            }
        }
        for i in 0..rejected {
            let audit = &rows
                .iter()
                .find(|r| r["slot_index"] == rejected_start + i)
                .unwrap()["audit"];
            assert_ne!(audit["verdict"], "natural", "header mutation {i}: {audit}");
        }
        for (i, case) in stone_cases.iter().enumerate() {
            let audit = &rows
                .iter()
                .find(|r| r["slot_index"] == stone_start + i)
                .unwrap()["audit"];
            if with_history {
                assert_eq!(
                    audit["native_operation"], "penance_return",
                    "stone {}: {audit}",
                    case["item"]
                );
            } else {
                assert_eq!(
                    audit["verdict"], "unverified",
                    "stone {}: {audit}",
                    case["item"]
                );
            }
        }
        for slot in smith_start..smith_start + 2 {
            let audit = &rows.iter().find(|r| r["slot_index"] == slot).unwrap()["audit"];
            assert_eq!(audit["native_operation"], "blacksmith_commit", "{audit}");
        }
        if with_history && with_grants {
            for i in 0..sequences.len() {
                let audit = &rows
                    .iter()
                    .find(|r| r["slot_index"] == sequence_start + i)
                    .unwrap()["audit"];
                assert_eq!(
                    audit["native_operation"], "soul_core_commit",
                    "sequence {i}: {audit}"
                );
            }
        }
        for (i, core) in cores.iter().enumerate() {
            let audit = &rows
                .iter()
                .find(|r| r["slot_index"] == SLOT + items.len() + i)
                .unwrap()["audit"];
            if core["name"].as_str().unwrap().starts_with("native-commit") {
                if with_history {
                    assert_eq!(
                        audit["native_operation"], "soul_core_commit",
                        "{core} {audit}"
                    );
                } else {
                    assert_eq!(audit["verdict"], "unverified", "{core} {audit}");
                }
            } else {
                assert_eq!(audit["verdict"], "unverified", "{core} {audit}");
                assert_eq!(audit["affixes_replayed"], true, "{audit}");
            }
        }
        assert_eq!(std::fs::read(&save_path).unwrap(), saved);
    }

    // The active stone is absent after return. Only the independent completion
    // map and world progression remain in this disposable fourth-cycle save.
    for slot in SLOT..rejected_start + rejected {
        let at = equipment_offset(slot).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].fill(0);
    }
    let completed_at = stone_at + 1024;
    let completed = [0xFF63_8AE9u32, 28, 6, 2, 7, 0, 0, 0, 0]
        .map(u32::to_le_bytes)
        .concat();
    plain[completed_at..completed_at + completed.len()].copy_from_slice(&completed);
    let tag = [0xA6C2_D359u32, 1].map(u32::to_le_bytes).concat();
    let current = plain.windows(tag.len()).position(|v| v == tag).unwrap() + tag.len();
    plain[current] = 4;
    let repeat: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_penance_v202.json"
    ))
    .unwrap();
    let mut installed = 0;
    for chain in repeat["repeat_chains"].as_array().unwrap() {
        for stored in chain["stored"].as_array().unwrap() {
            let at = equipment_offset(SLOT + installed).unwrap();
            plain[at..at + EQUIPMENT_RECORD_BYTES]
                .copy_from_slice(&decode_hex(stored.as_str().unwrap()));
            installed += 1;
        }
    }
    assert_eq!(installed, 27);
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let saved = encrypt_container(&plain).unwrap();
    std::fs::write(&save_path, &saved).unwrap();
    let character = job(&mut exchange, "save.character", json!({"save_id":save_id}));
    assert_eq!(character["state"], "completed", "{character}");
    let rows = replay_rows(&plain, &character);
    for i in 0..installed {
        let audit = &rows.iter().find(|r| r["slot_index"] == SLOT + i).unwrap()["audit"];
        assert_eq!(
            audit["native_operation"], "penance_return",
            "returned {i}: {audit}"
        );
    }
    assert_eq!(std::fs::read(&save_path).unwrap(), saved);

    // A real cleared donor and the native ordinary-world scroll acquisition
    // open a separate mission. None of the six equipment seeds index that route.
    for index in 0..installed {
        let at = equipment_offset(SLOT + index).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].fill(0);
    }
    plain[current] = 3;
    plain[history_at..history_at + history.len()].copy_from_slice(&history);
    plain[grant_at..grant_at + grants.len()].copy_from_slice(&grants);
    let donor: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_drop_donor_v202.json"
    ))
    .unwrap();
    let donor = decode_hex(donor["donor"].as_str().unwrap());
    let donor_at = SCROLL_GROUP_OFFSET + SCROLL_RECORD_BYTES;
    plain[donor_at..donor_at + SCROLL_RECORD_BYTES].copy_from_slice(&donor);
    let witnesses = [
        (0xC928u16, 0xE93Bu16),
        (0xE696, 0x2855),
        (0xA36B, 0xD4CF),
        (0xDC25, 0x74FF),
        (0x9BB6, 0x682F),
        (0x069B, 0x6B52),
        (0x8EC8, 0x4A20),
    ];
    for (index, (item, seed)) in witnesses.into_iter().enumerate() {
        let raw = records
            .iter()
            .find(|r| r[..2] == item.to_le_bytes() && r[0x22..0x24] == seed.to_le_bytes())
            .unwrap();
        let at = equipment_offset(SLOT + index).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(raw);
    }
    // Current-world and alternate mode page, serialized by the genuine
    // 0x217 entry guard and the independent 0x7F rarity setting.
    let mission_fixture: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_mission_journal_v202.json"
    ))
    .unwrap();
    let journal_at = 0x67_EE59;
    let mut journal = [0x5E2C_51C8u32, 4 + 1048 * 385, 1048]
        .map(u32::to_le_bytes)
        .concat();
    let empty = decode_hex(mission_fixture["0"].as_str().unwrap());
    for id in ["6634", "52"] {
        journal.extend(decode_hex(mission_fixture[id].as_str().unwrap()));
    }
    for _ in 2..1048 {
        journal.extend_from_slice(&empty);
    }
    plain[journal_at..journal_at + journal.len()].copy_from_slice(&journal);
    let world_at = 0x48_0000;
    let mut world = [0x2785_33CBu32, 8292, 8].map(u32::to_le_bytes).concat();
    for _ in 0..8 {
        world.extend([0xD198_5692u32, 1028, 1024].map(u32::to_le_bytes).concat());
        let at = world.len();
        world.resize(at + 1024, 0xff);
        world[at + 126] = 1;
        world[at + 534] = 1;
    }
    plain[world_at..world_at + world.len()].copy_from_slice(&world);
    let high_water = 0x73_D503;
    plain[high_water..high_water + 8]
        .copy_from_slice(&[0x382D_9CE4u32, 1].map(u32::to_le_bytes).concat());
    plain[high_water + 8] = 3;
    let stats = 0x12_8F29;
    plain[stats..stats + 12]
        .copy_from_slice(&[0x36F6_C11Eu32, 7204, 900].map(u32::to_le_bytes).concat());
    let db = stats + 12 + 8 * 0xDB;
    plain[db..db + 8].copy_from_slice(&28u64.to_le_bytes());
    let rank_at = 0x40_B3DF;
    let maxima = [0x122C_2F69u32, 4, 565, 0x2F08_129C, 4, 565]
        .map(u32::to_le_bytes)
        .concat();
    plain[rank_at..rank_at + maxima.len()].copy_from_slice(&maxima);
    for (has_donor, has_dlc, source_level, settled, world_open) in [
        (true, true, 565u32, true, true),
        (true, false, 565, true, true),
        (false, true, 565, true, true),
        (true, true, 530, true, true),
        (true, true, 565, false, true),
        (true, true, 565, true, false),
    ] {
        // The September 9 ordinary solo world has page 3 enabled and the
        // alternate-mode page at its default. Native 0x284944 reads page 3.
        plain[world_at + 24 + 534] = 0xff;
        plain[world_at + 24 + 3 * 1036 + 534] = u8::from(world_open);
        plain[journal_at + 12 + 69 + 3] = u8::from(settled);
        plain[rank_at + 8..rank_at + 12].copy_from_slice(&source_level.to_le_bytes());
        plain[donor_at + 0x1b] = if has_donor {
            donor[0x1b]
        } else {
            donor[0x1b] & !1
        };
        plain[grant_at + 12 + 8] = u8::from(has_dlc);
        nioh3_save::patch_user_checksum(&mut plain).unwrap();
        let saved = encrypt_container(&plain).unwrap();
        std::fs::write(&save_path, &saved).unwrap();
        let result = job(&mut exchange, "save.character", json!({"save_id":save_id}));
        let rows = replay_rows(&plain, &result);
        for (index, (item, _)) in witnesses.iter().enumerate() {
            let audit = &rows
                .iter()
                .find(|row| row["slot_index"] == SLOT + index)
                .unwrap()["audit"];
            let expected = if settled && world_open && source_level + 30 >= 561 && has_dlc {
                "natural"
            } else {
                "unverified"
            };
            assert_eq!(
                audit["verdict"], expected,
                "donor={has_donor} DLC={has_dlc} item={item:04X} {audit}"
            );
            if expected == "natural" {
                assert_eq!(audit["replayed"], true, "{audit}");
            }
        }
        assert_eq!(std::fs::read(&save_path).unwrap(), saved);
    }

    // Replay the four actual smith outputs through a fresh set of inventory
    // slots. Exercise both storage banks and the admission result on reload.
    use nioh3_save::character::{ItemContainer, ITEM_RECORD_BYTES};
    let forge: Vec<Value> = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_forge_issuance_v202.json"
    ))
    .unwrap();
    let recipe_at = 0x3F_3CD3;
    let mut recipe_map = [0x82D5_47D1u32, 96004, 2000].map(u32::to_le_bytes).concat();
    for index in 0..2000 {
        recipe_map.extend(
            [0xBCD7_2D03u32, 4, if index == 0 { 0xD716 } else { 0 }]
                .map(u32::to_le_bytes)
                .concat(),
        );
        for (tag, value) in [
            (0x4CE8_906Du32, u8::from(index == 0)),
            (0x0B2F_24AB, 0),
            (0x0F33_9BDA, 0),
            (0x86FA_E6EA, 0x40),
        ] {
            recipe_map.extend([tag, 1].map(u32::to_le_bytes).concat());
            recipe_map.push(value);
        }
    }
    assert_eq!(recipe_at + recipe_map.len(), rank_at);
    plain[recipe_at..rank_at].copy_from_slice(&recipe_map);
    plain[rank_at + 8..rank_at + 12].copy_from_slice(&565u32.to_le_bytes());
    for stock in ItemContainer::ALL {
        let at = stock.save_offset();
        let payload = (stock.slots() * ITEM_RECORD_BYTES) as u32;
        plain[at - 8..at].copy_from_slice(&[payload + 4, payload].map(u32::to_le_bytes).concat());
        for (i, id) in [0x3EF1u16, 0xAE9D, 0x175E, 0xB38B].into_iter().enumerate() {
            let start = at + i * ITEM_RECORD_BYTES;
            plain[start..start + 2].copy_from_slice(&id.to_le_bytes());
            plain[start + 4..start + 6].copy_from_slice(&125u16.to_le_bytes());
        }
    }
    for index in 0..witnesses.len() {
        let at = equipment_offset(SLOT + index).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].fill(0);
    }
    for (i, sample) in forge.iter().enumerate() {
        let at = equipment_offset(SLOT + i).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES]
            .copy_from_slice(&decode_hex(sample["record"].as_str().unwrap()));
    }
    let gold_at = nioh3_save::character::currency_offset(&plain, Currency::Gold).unwrap();
    for (funds, learned, have_material) in [
        (1_000_000u64, true, true),
        (102211, true, true),
        (1_000_000, false, true),
        (1_000_000, true, false),
    ] {
        plain[gold_at..gold_at + 8].copy_from_slice(&funds.to_le_bytes());
        plain[recipe_at + 12 + 20] = u8::from(learned);
        for stock in ItemContainer::ALL {
            let at = stock.save_offset() + 4;
            plain[at..at + 2]
                .copy_from_slice(&(if have_material { 125u16 } else { 0 }).to_le_bytes());
        }
        nioh3_save::patch_user_checksum(&mut plain).unwrap();
        let saved = encrypt_container(&plain).unwrap();
        std::fs::write(&save_path, &saved).unwrap();
        let result = job(&mut exchange, "save.character", json!({"save_id":save_id}));
        let rows = replay_rows(&plain, &result);
        for (i, sample) in forge.iter().enumerate() {
            let audit = &rows
                .iter()
                .find(|row| row["slot_index"] == SLOT + i)
                .unwrap()["audit"];
            let available = have_material
                && funds >= sample["fee"].as_u64().unwrap()
                && (sample["recipe"] != 0xD716 || learned);
            assert_eq!(audit["natural"], available, "forge {sample} {audit}");
            assert_eq!(
                audit["verdict"],
                if available { "natural" } else { "unverified" }
            );
        }
        assert_eq!(std::fs::read(&save_path).unwrap(), saved);
    }
    let shutdown = exchange("shutdown", json!({}));
    assert_eq!(shutdown["result"]["safe_to_shutdown"], true, "{shutdown}");
    drop(sender);
    host.join().unwrap();
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(
        original_replay["verdict"], "unverified",
        "{original_replay}"
    );
    assert_eq!(
        original_replay["affixes_replayed"], true,
        "{original_replay}"
    );
    assert_eq!(
        mutated_audit["natural"], false,
        "changing only a generated entry's group key must invalidate replay: {mutated_audit}"
    );
    assert!(
        mutated_audit["findings"]
            .as_array()
            .is_some_and(|findings| findings
                .iter()
                .any(|finding| finding["code"] == "replaced_effect")),
        "the structural group mismatch finding must remain visible: {mutated_audit}"
    );
    assert_ne!(mutated_audit["replayed"], true, "{mutated_audit}");
}

/// Exercise the binary's production and explicit development launch shapes
/// against encrypted synthetic saves. The injected OS lock is owned by this test.
#[cfg(windows)]
#[test]
fn packaged_fault_environment_is_inert_and_cached_warning_releases_the_fence() {
    use std::io::{BufReader, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::{Command, Stdio};

    let parent = build_root().join("deliverables/product-maintenance-20261118/save-fault-recovery");
    let root = parent.join(format!("run-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut summaries = Vec::new();
    for development in [false, true] {
        let mode = if development {
            "development"
        } else {
            "production"
        };
        let state = root.join(mode).join("state");
        let path = fixture_save(&root.join(mode));
        let mut command = Command::new(env!("CARGO_BIN_EXE_nioh3-protected-worker"));
        command.args(["--role", "save", "--game-file-version", "2.0.2.0"]);
        command.arg("--state-root").arg(&state);
        command.arg("--data-root").arg(repo_root().join("data"));
        command
            .arg("--contract-dir")
            .arg(repo_root().join("packages/contracts"));
        command.env_remove("NIOH3_RUST_PROTECTED_WORKER");
        command.env("NIOH3_SAVE_LEDGER_FAULT", "rename");
        if development {
            command.arg("--dev-protected-only");
            command.env_remove("NIOH3_SAVE_HOST_FAULT");
        } else {
            command.env("NIOH3_SAVE_HOST_FAULT", "after-checkpoint");
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut request = child.stdin.take().unwrap();
        let mut response = BufReader::new(child.stdout.take().unwrap());
        let mut sequence = 0;
        let mut exchange = |method: &str, params: Value| {
            sequence += 1;
            let value =
                json!({"protocol":1,"id":sequence.to_string(),"method":method,"params":params});
            request.write_all(&frame(&value)).unwrap();
            request.flush().unwrap();
            let mut size = [0; 4];
            response.read_exact(&mut size).unwrap();
            let mut bytes = vec![0; u32::from_le_bytes(size) as usize];
            response.read_exact(&mut bytes).unwrap();
            serde_json::from_slice::<Value>(&bytes).unwrap()
        };
        assert_eq!(exchange("handshake", json!({}))["ok"], true);
        let registered = job(&mut exchange, "save.register", json!({"path":path}));
        let save_id = registered["result"]["save_id"].clone();
        let character = job(&mut exchange, "save.character", json!({"save_id":save_id}));
        let plan = job(
            &mut exchange,
            "save.prepare_character_edit",
            json!({
                "save_id": save_id,
                "source_sha256": character["result"]["source_sha256"],
                "currencies": { "gold": 18452 }
            }),
        );
        assert_eq!(plan["state"], "completed", "{plan}");
        let plan_id = plan["result"]["plan_id"].as_str().unwrap();
        let commit = job(&mut exchange, "save.commit", json!({"plan_id":plan_id}));
        assert_eq!(commit["state"], "completed", "{commit}");
        let installed = std::fs::read(&path).unwrap();
        assert_eq!(
            read_currency(&decrypt_container(&installed).unwrap(), Currency::Gold).unwrap(),
            18452
        );

        let mut summary = json!({"mode":mode,"commit_status":commit["result"]["commit_status"]});
        if development {
            assert_eq!(
                commit["result"]["commit_status"], "committed_with_warning",
                "{commit}"
            );
            let filename = format!("{plan_id}.json");
            let outer = state.join("v2-operations").join(&filename);
            let core = state
                .join("protected-internal/v2-operations")
                .join(filename);
            let read =
                |p: &Path| serde_json::from_slice::<Value>(&std::fs::read(p).unwrap()).unwrap();
            assert_eq!(read(&outer)["commit_status"], "executing");
            // Simulate a second independent terminal-record failure. Preserve
            // the real operation identity, verified output digest and backup.
            let mut pending = read(&core);
            pending["outcome"] = json!("pending");
            std::fs::write(&core, serde_json::to_vec(&pending).unwrap()).unwrap();
            let lock = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&outer)
                .unwrap();
            let get_receipt = |exchange: &mut _| {
                job(
                    exchange,
                    "save.operation",
                    json!({"plan_id":plan_id,"acknowledge":false}),
                )
            };
            let fenced = get_receipt(&mut exchange);
            assert_eq!(
                fenced["result"]["commit_status"], "committed_with_warning",
                "{fenced}"
            );
            assert_eq!(read(&outer)["commit_status"], "executing");
            assert_eq!(read(&core)["outcome"], "pending");
            drop(lock);
            let recovered = get_receipt(&mut exchange);
            assert_eq!(
                recovered["result"]["commit_status"], "committed_with_warning",
                "{recovered}"
            );
            assert_eq!(read(&outer)["commit_status"], "committed_with_warning");
            assert_eq!(read(&core)["outcome"], "committed");
            assert_eq!(std::fs::read(&path).unwrap(), installed);
            summary["core_pending_with_locked_outer_ledger"] = json!(true);
            summary["same_process_retry_settled_without_save_replay"] = json!(true);
        } else {
            assert_eq!(commit["result"]["commit_status"], "committed", "{commit}");
        }
        assert_eq!(
            exchange("shutdown", json!({}))["result"]["safe_to_shutdown"],
            true
        );
        assert!(child.wait().unwrap().success());
        summaries.push(summary);
    }
    std::fs::write(
        root.join("save-fault-recovery.json"),
        serde_json::to_vec_pretty(&summaries).unwrap(),
    )
    .unwrap();
    println!("Recovery evidence: {}", root.display());
}

/// Retain per-item evidence under the account's captured source conditions.
/// Only an encrypted, disposable copy receives the 110 captured equipment records.
#[test]
#[ignore = "requires the archived PC202 research inputs"]
fn archived_equipment_corpus_replays_through_the_save_job() {
    use nioh3_save::character::{EQUIPMENT_GROUP_OFFSET, EQUIPMENT_REGION_END};
    let archive = PathBuf::from(std::env::var_os("NIOH3_ARCHIVED_EQUIPMENT_CHARACTER").unwrap());
    let source = std::fs::read(&archive).unwrap();
    let source_hash = digest(&source);
    assert!(matches!(
        source_hash.as_str(),
        "f3e27f9fee804ba7fa5dfc361208a71aba7bf00a6829487838f7a86932c3bde9"
            | "099d05e6ffda9143ee2a6b9eec195f25dd3a57b8444e740fafb7071eafcaa148"
    ));
    let evidence = std::env::var_os("NIOH3_EQUIPMENT_ROUTE_EVIDENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| build_root().join("deliverables/accessory-legality-57"));
    let temp = build_root().join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = temp.join(format!("equipment-corpus-{}-{now}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = fixture_save(&root);
    let corpus: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_natural_v202.json"
    ))
    .unwrap();
    let records = corpus["records"].as_array().unwrap();
    assert_eq!(records.len(), 110);
    let mut plain = source.clone();
    plain[EQUIPMENT_GROUP_OFFSET..EQUIPMENT_REGION_END].fill(0);
    for (slot, input) in records.iter().enumerate() {
        let at = equipment_offset(slot).unwrap();
        let raw = decode_hex(input["record"].as_str().unwrap());
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&raw);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let encrypted = encrypt_container(&plain).unwrap();
    std::fs::write(&path, &encrypted).unwrap();
    let data = repo_root().join("data");
    let engine = Engine::load(
        &data,
        &repo_root().join("packages/contracts"),
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let mut host = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(host.exchange("handshake", json!({}))["ok"], true);
    let registered = host.job("save.register", json!({"path":path}));
    let save_id = registered["result"]["save_id"].as_str().unwrap();
    let response = host.job("save.character", json!({"save_id":save_id}));
    let rows = response["result"]["equipment"].as_array().unwrap();
    assert_eq!(rows.len(), records.len());
    let report:Vec<_>=rows.iter().map(|r|json!({"index":r["slot_index"],"item":r["item_id"],"seed":r["seed"],"audit":r["audit"]})).collect();
    assert_eq!(digest(&std::fs::read(&archive).unwrap()), source_hash);
    assert_eq!(std::fs::read(&path).unwrap(), encrypted);
    let original_menu: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_post_writers_v202.json"
    ))
    .unwrap();
    let menu = original_menu["soul"].as_array().unwrap();
    let mut menu_plain = source.clone();
    menu_plain[EQUIPMENT_GROUP_OFFSET..EQUIPMENT_REGION_END].fill(0);
    for (slot, input) in menu.iter().enumerate() {
        let at = equipment_offset(slot).unwrap();
        menu_plain[at..at + EQUIPMENT_RECORD_BYTES]
            .copy_from_slice(&decode_hex(input["record"].as_str().unwrap()));
    }
    use nioh3_save::character::tagged_value_offset;
    let allowed = captured_soul_group_directory();
    let groups = tagged_value_offset(&menu_plain, 0x1798_DF25, 56004).unwrap() - 8;
    menu_plain[groups..groups + allowed.len()].copy_from_slice(&allowed);
    let money = tagged_value_offset(&menu_plain, 0x571E_4459, 4).unwrap();
    let mut menu_checks = Vec::new();
    // The earlier character contributes the saved campaign and collection history.
    // The offered groups come from the separately observed November shrine menu.
    let cost = 37440u32 + 70 * 15000 + 24252;
    for funds in [cost, cost - 1, 37440 + 70 * 15000 - 1] {
        menu_plain[money..money + 4].copy_from_slice(&funds.to_le_bytes());
        nioh3_save::patch_user_checksum(&mut menu_plain).unwrap();
        let bytes = encrypt_container(&menu_plain).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let out = host.job("save.character", json!({"save_id":save_id}));
        let items = out["result"]["equipment"].as_array().unwrap();
        assert_eq!(items.len(), menu.len());
        for (i, entry) in menu.iter().enumerate() {
            let name = entry["name"].as_str().unwrap();
            let paid = if name.starts_with("native-commit") {
                cost
            } else if name == "successful-refresh" {
                37440 + 71 * 15000
            } else {
                37440 + 70 * 15000
            };
            let inventory_audit = &items.iter().find(|r| r["slot_index"] == i).unwrap()["audit"];
            let at = equipment_offset(i).unwrap();
            let progress = nioh3_save::character::generation_progress(&menu_plain);
            let history = nioh3_save::character::EquipmentDropHistory::from_plain(&menu_plain);
            let audit = nioh3_protected::equipment_rules::audit_with_seed_replay(
                &data,
                &menu_plain[at..at + EQUIPMENT_RECORD_BYTES],
                progress.as_ref(),
                Some(&history),
            );
            assert_eq!(
                audit["natural"],
                funds >= paid,
                "core {name} funds {funds}: {audit}"
            );
            menu_checks.push(json!({
                "name": name, "funds": funds, "required": paid,
                "transaction_replay": audit, "inventory_audit": inventory_audit,
            }));
        }
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    assert_eq!(digest(&std::fs::read(&archive).unwrap()), source_hash);
    host.close();
    std::fs::create_dir_all(&evidence).unwrap();
    let artifact = evidence.join(format!("inventory-110-{}.json", &source_hash[..12]));
    std::fs::write(
        &artifact,
        serde_json::to_vec_pretty(&json!({
        "game_version":"PC 2.0.2.0","source_character_sha256":source_hash,
        "disposable_encrypted_sha256":digest(&encrypted),"source_unchanged":true,
        "read_only_job":"save.character","records":report,
        "core_menu_with_captured_permissions":menu_checks}))
        .unwrap(),
    )
    .unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn accessory_category_limit_is_reported_after_edit_and_reload() {
    use nioh3_domain::equipment_generation::{EquipmentGenerator, PlayerState};

    const ITEM: u16 = 0x8E02; // Yatate
    const DURATION: u16 = 0xAAA9; // Innate Effect Duration
    const WATER_DAMAGE: u16 = 0xE6FD;
    const LEVEL: u16 = 170;
    const RARITY: u8 = 4;

    let root = build_root().join(format!(
        "tmp/accessory-category-limit-{}",
        std::process::id()
    ));
    let save_path = fixture_save(&root);
    let data = repo_root().join("data");
    let contracts = repo_root().join("packages/contracts");
    let engine = Engine::load(
        &data,
        &contracts,
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let resource = nioh3_data::load_effect_resource_for_file_version(&data, (2, 0, 2, 0)).unwrap();
    let index = nioh3_domain::effect::EffectTableIndex::from_resource(&resource).unwrap();
    assert!(index
        .is_compatible(WATER_DAMAGE, &[u32::from(DURATION)], None)
        .unwrap());
    let generator = EquipmentGenerator::new(&resource, &index);
    let prepared = generator
        .prepare(
            ITEM,
            RARITY,
            PlayerState {
                type_class: 3,
                progress: [6510, 7710, 0, 7710],
            },
        )
        .unwrap();
    let seed = 0;
    let generated = prepared
        .build_record(&prepared.generate(seed), seed, LEVEL, 0)
        .unwrap();
    let record = nioh3_save::character::build_generated_equipment_record(
        &[0; EQUIPMENT_RECORD_BYTES],
        &generated,
        0xC7D7,
        0x26_8017,
    )
    .unwrap();
    let mut plain = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let offset = equipment_offset(SLOT).unwrap();
    plain[offset..offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(&record);
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let original = encrypt_container(&plain).unwrap();
    std::fs::write(&save_path, &original).unwrap();

    let mut runtime = AcceptanceHost::new(Box::new(
        RuntimeApplication::new(root.join("runtime-state"), &data, engine.context().clone())
            .unwrap(),
    ));
    assert_eq!(runtime.exchange("handshake", json!({}))["ok"], true);
    let rules = runtime.exchange(
        "runtime.equipment_rules",
        json!({"item_id":ITEM,"rarity":RARITY,"level":LEVEL}),
    );
    assert_eq!(rules["ok"], true, "{rules}");
    let context = &rules["result"]["affix_context"];
    assert_eq!(context["skill_state_required"], false);
    assert_eq!(
        context["environment_by_effect"][WATER_DAMAGE.to_string()],
        1
    );
    let limits = &rules["result"]["category_limits"];
    assert_eq!(limits["effects"][DURATION.to_string()], 0x1F);
    assert_eq!(limits["effects"][WATER_DAMAGE.to_string()], 0x1F);
    assert_eq!(limits["limits"]["31"], 1);
    assert_eq!(
        limits["fixed_keys"][DURATION.to_string()],
        json!([0x766B, 0, 0])
    );
    let values = runtime.exchange(
        "runtime.effect_values",
        json!({"item_id":ITEM,"effect_id":WATER_DAMAGE,"rarity":RARITY,"level":LEVEL}),
    );
    assert_eq!(values["ok"], true, "{values}");
    let best = values["result"]["values"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(best["roll_max"], 100);
    let value = best["value"].clone();
    runtime.close();

    let mut host = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(host.exchange("handshake", json!({}))["ok"], true);
    let registered = host.job("save.register", json!({"path":save_path}));
    let save_id = registered["result"]["save_id"].as_str().unwrap();
    let character = host.job("save.character", json!({"save_id":save_id}));
    assert_eq!(character["state"], "completed", "{character}");
    let row = &character["result"]["equipment"][0];
    assert_eq!(row["item_id"], ITEM);
    assert_eq!(row["effects"][0]["effect_id"], DURATION);
    let before = &row["audit"];
    assert_eq!(before["verdict"], "natural", "{before}");
    assert_eq!(before["affixes_replayed"], Value::Null, "{before}");

    let mut different_seed = record.clone();
    different_seed[0x20..0x24].copy_from_slice(&0x9fedcb12u32.to_le_bytes());
    assert_eq!(
        nioh3_protected::equipment_rules::audit_json(&data, &different_seed),
        *before
    );

    let item_rules = nioh3_protected::equipment_rules::rules(&data).unwrap();
    let item = item_rules.item(ITEM).unwrap();
    let mismatch_slot = 1;
    let at = 0x34 + mismatch_slot * 24;
    let mismatched_value = item_rules
        .random_pool(item, RARITY)
        .into_iter()
        .filter(|candidate| !candidate.star)
        .find_map(|candidate| {
            let values = item_rules
                .legal_values_for_item(Some(item), candidate.effect_id, RARITY, LEVEL)
                .ok()?;
            let [first, second, ..] = values.as_slice() else {
                return None;
            };
            let (group, category) = item_rules.effect_marker(candidate.effect_id)?;
            let mut sample = different_seed.clone();
            sample[at..at + 2].copy_from_slice(&group.to_le_bytes());
            sample[at + 4..at + 8].copy_from_slice(&u32::from(candidate.effect_id).to_le_bytes());
            sample[at + 8..at + 12].copy_from_slice(&first.value.to_le_bytes());
            sample[at + 12] = first.roll_min;
            sample[at + 13] = category;
            sample[at + 14] = 0;
            if !item_rules.audit(&sample).natural() {
                return None;
            }
            sample[at + 8..at + 12].copy_from_slice(&second.value.to_le_bytes());
            Some(sample)
        })
        .expect("an eligible slot with at least two distinct allowed values");
    let numerical = nioh3_protected::equipment_rules::audit_json(&data, &mismatched_value);
    assert_eq!(numerical["verdict"], "unnatural", "{numerical}");
    assert!(numerical["findings"]
        .as_array()
        .unwrap()
        .contains(&json!({"code": "value_not_natural", "slot": mismatch_slot})));

    let native_authored = decode_hex(concat!(
        "028e028e0100a000a000050000000040000000000000000082004000050000000100127800000000060000000000000004000000",
        "6b760000a9aa000019000000645f00190000000000000000ec9b00006e49000050000000000c041900000000000000003574000033b2000005000000001900190000000000000000233a0000c69800000f000000000a00000000000000000000f71000004fb2000000000000000c0000000000000000000000000000ffffffff0000000000000000000000000000000000000000ffffffff000000000000000000000000000000000000000000000000000000000000000000000000"
    ));
    assert_eq!(native_authored.len(), EQUIPMENT_RECORD_BYTES);
    let authored = nioh3_protected::equipment_rules::audit_json(&data, &native_authored);
    assert_ne!(authored["verdict"], "unnatural", "{authored}");

    let mut authored_conflict = native_authored;
    let at = 0x34 + 24;
    let (group, category) = item_rules.effect_marker(WATER_DAMAGE).unwrap();
    authored_conflict[at..at + 2].copy_from_slice(&group.to_le_bytes());
    authored_conflict[at + 4..at + 8].copy_from_slice(&u32::from(WATER_DAMAGE).to_le_bytes());
    authored_conflict[at + 8..at + 12].copy_from_slice(
        &item_rules
            .legal_values_for_item(item_rules.item(ITEM), WATER_DAMAGE, 4, 160)
            .unwrap()
            .last()
            .unwrap()
            .value
            .to_le_bytes(),
    );
    authored_conflict[at + 12] = 100;
    authored_conflict[at + 13] = category;
    authored_conflict[at + 14] = 0;
    for flags in [0x82u32, 0x0002_0082, 0x0040_0082] {
        authored_conflict[0x18..0x1C].copy_from_slice(&flags.to_le_bytes());
        let audit = nioh3_protected::equipment_rules::audit_json(&data, &authored_conflict);
        assert_eq!(audit["verdict"], "unnatural", "{flags:#x} {audit}");
        assert!(audit["findings"]
            .as_array()
            .unwrap()
            .contains(&json!({"code": "category_capacity", "slot": 1, "other": 0, "expected": 1})));
    }

    let plan = host.job(
        "save.prepare_character_edit",
        json!({
            "save_id": save_id,
            "source_sha256": character["result"]["source_sha256"],
            "equipment": [{
                "slot_index": SLOT,
                "patch": {
                    "effects": [{"index":1,"effect_id":WATER_DAMAGE,"value":value,"roll":100,"star":false}],
                },
            }],
        }),
    );
    assert_eq!(plan["state"], "completed", "{plan}");
    let preview = &plan["result"]["preview"]["equipment"][0]["after"]["audit"];
    assert_eq!(preview["verdict"], "unnatural", "{preview}");
    assert_eq!(std::fs::read(&save_path).unwrap(), original);
    let commit = host.job("save.commit", json!({"plan_id":plan["result"]["plan_id"]}));
    assert_eq!(commit["state"], "completed", "{commit}");
    let after = host_character_audit(&mut |method, params| host.exchange(method, params), save_id);
    assert_eq!(after["verdict"], "unnatural", "{after}");
    assert_eq!(
        after["findings"],
        json!([{"code":"category_capacity","slot":1,"other":0,"expected":1}]),
        "{after}",
    );
    host.close();

    let evidence = std::env::var_os("NIOH3_EQUIPMENT_ROUTE_EVIDENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| build_root().join("deliverables/accessory-legality-57"));
    std::fs::create_dir_all(&evidence).unwrap();
    std::fs::write(
        evidence.join("save-edit-reload.json"),
        serde_json::to_vec_pretty(&json!({
            "issue":57,"game_version":"2.0.2.0","synthetic_save":true,
            "item_id":ITEM,"seed":seed,"effect_ids":[DURATION,WATER_DAMAGE],
            "passes_group_mask_only":true,"category":31,"category_capacity":limits["limits"]["31"],
            "affix_context":context,
            "before":before,"after":after,"original_sha256":digest(&original),
            "authored_control":authored,"mismatched_roll_and_value":numerical,
            "rejected_flags":[0x82,0x0002_0082,0x0040_0082],
            "repeat":"cargo test --locked --offline --manifest-path crates/nioh3-protected/Cargo.toml --test host_character_edit accessory_category_limit_is_reported_after_edit_and_reload",
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn mixed_skill_slots_and_star_maximum_survive_saved_edits() {
    const WATER_DAMAGE: u16 = 0xE6FD;
    const STAR_EFFECT: u16 = 0xCDCC;
    let data = repo_root().join("data");
    let rules = nioh3_protected::equipment_rules::rules(&data).unwrap();
    let capture: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_mixed_skill_slots_v202.json"
    ))
    .unwrap();
    let archived = capture["records"].as_array().unwrap();
    let natural: Value = serde_json::from_str(include_str!(
        "../../nioh3-data/tests/fixtures/equipment_natural_v202.json"
    ))
    .unwrap();
    let star_base = natural["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| decode_hex(row["record"].as_str().unwrap()))
        .find(|raw| {
            equipment_fields(raw).is_ok_and(|fields| {
                fields.item_id == 0xF5CA
                    && fields.level == 170
                    && fields.rarity == 4
                    && fields.effects[1].0 == 0x7803
                    && raw[0x58] == 96
            })
        })
        .expect("the original Archer Waistguard");
    let star_slot = archived.len();
    let mixed_slot = archived
        .iter()
        .position(|row| row["item"] == 0xA05E && row["seed"] == 0x579B)
        .unwrap();
    let mixed_raw = decode_hex(archived[mixed_slot]["record"].as_str().unwrap());
    let mixed_fields = equipment_fields(&mixed_raw).unwrap();
    let restricted = archived[mixed_slot]["skill_slot"].as_u64().unwrap() as usize;
    let water_slot = mixed_fields
        .effects
        .iter()
        .position(|entry| entry.0 == u32::from(WATER_DAMAGE))
        .unwrap();
    assert_ne!(water_slot, restricted);
    let water_best = rules
        .legal_values_for_item(
            rules.item(mixed_fields.item_id),
            WATER_DAMAGE,
            mixed_fields.rarity,
            mixed_fields.level,
        )
        .unwrap()
        .last()
        .copied()
        .unwrap();
    let star_best = rules
        .legal_values_for_item(rules.item(0xF5CA), STAR_EFFECT, 4, 170)
        .unwrap()
        .last()
        .copied()
        .unwrap();
    assert_eq!((star_best.value, star_best.roll_max), (240, 100));

    let root = build_root().join(format!("tmp/skill-slot-and-star-{}", std::process::id()));
    let path = fixture_save(&root);
    let mut plain = decrypt_container(&std::fs::read(&path).unwrap()).unwrap();
    use nioh3_save::character::{EQUIPMENT_GROUP_OFFSET, EQUIPMENT_REGION_END};
    plain[EQUIPMENT_GROUP_OFFSET..EQUIPMENT_REGION_END].fill(0);
    for (slot, raw) in archived
        .iter()
        .map(|row| decode_hex(row["record"].as_str().unwrap()))
        .chain(std::iter::once(star_base))
        .enumerate()
    {
        let at = equipment_offset(slot).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&raw);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let original = encrypt_container(&plain).unwrap();
    std::fs::write(&path, &original).unwrap();
    let engine = Engine::load(
        &data,
        &repo_root().join("packages/contracts"),
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let mut runtime = AcceptanceHost::new(Box::new(
        RuntimeApplication::new(root.join("runtime-state"), &data, engine.context().clone())
            .unwrap(),
    ));
    assert_eq!(runtime.exchange("handshake", json!({}))["ok"], true);
    let projected = runtime.exchange(
        "runtime.equipment_rules",
        json!({"item_id":0xA05E,"rarity":4,"level":170}),
    );
    let projected = &projected["result"];
    let contains = |pool: &str, id: u16| {
        projected[pool]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["effect_id"] == id)
    };
    assert!(contains("random_pool", WATER_DAMAGE));
    assert!(contains("random_pool", 0x64AA) && contains("random_pool", 0x9CCF));
    assert!(!contains("skill_pool", WATER_DAMAGE));
    assert!(contains("skill_pool", 0x3DA6));
    assert!(!contains("random_pool", 0x3DA6));
    assert!(!contains("skill_pool", 0x3DF6));
    assert_eq!(projected["category_limits"]["limits"]["26"], 1);
    let star_rules = runtime.exchange(
        "runtime.equipment_rules",
        json!({"item_id":0xF5CA,"rarity":4,"level":170}),
    );
    let candidate = star_rules["result"]["random_pool"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["effect_id"] == STAR_EFFECT)
        .unwrap();
    assert_eq!(candidate["best"], json!({"value":240,"roll":100}));
    runtime.close();

    let mut host = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(host.exchange("handshake", json!({}))["ok"], true);
    let registered = host.job("save.register", json!({"path":path}));
    let save_id = registered["result"]["save_id"].as_str().unwrap();
    let before = host.job("save.character", json!({"save_id":save_id}));
    let rows = before["result"]["equipment"].as_array().unwrap();
    assert_eq!(rows.len(), archived.len() + 1);
    for (index, input) in archived.iter().enumerate() {
        let row = &rows[index];
        assert_eq!(row["item_id"], input["item"]);
        assert_eq!(
            row["effects"][input["skill_slot"].as_u64().unwrap() as usize]["skill_slot"],
            true
        );
        if input["seed"] == 0x04B0 {
            // This separate archival control already contains inconsistent markers.
            assert_eq!(row["audit"]["verdict"], "unnatural", "{row}");
            assert!(row["audit"]["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["code"] == "replaced_effect"));
            continue;
        }
        assert_eq!(row["audit"]["findings"], json!([]), "{row}");
        assert_eq!(row["audit"]["unverified"], json!([]), "{row}");
        assert_eq!(row["audit"]["verdict"], "natural", "{row}");
    }
    assert_eq!(rows[star_slot]["audit"]["verdict"], "natural");
    let unpaired = host.job(
        "save.prepare_character_edit",
        json!({
            "save_id":save_id,"source_sha256":before["result"]["source_sha256"],
            "equipment":[{"slot_index":star_slot,"patch":{"effects":[
                {"index":1,"effect_id":STAR_EFFECT,"value":star_best.value,"star":true}
            ]}}],
        }),
    );
    assert_eq!(unpaired["state"], "completed", "{unpaired}");
    let unpaired_verdict = &unpaired["result"]["preview"]["equipment"][0]["after"]["audit"];
    assert_eq!(
        unpaired_verdict["verdict"], "unnatural",
        "{unpaired_verdict}"
    );
    assert!(unpaired_verdict["findings"]
        .as_array()
        .unwrap()
        .contains(&json!({"code":"value_not_natural","slot":1})));
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let _ = host.job(
        "save.discard",
        json!({"plan_id":unpaired["result"]["plan_id"]}),
    );

    let plan = host.job("save.prepare_character_edit", json!({
        "save_id":save_id,"source_sha256":before["result"]["source_sha256"],
        "equipment":[
            {"slot_index":mixed_slot,"patch":{"effects":[
                {"index":water_slot,"effect_id":WATER_DAMAGE,"value":water_best.value,"roll":water_best.roll_max}
            ]}},
            {"slot_index":star_slot,"patch":{"effects":[
                {"index":1,"effect_id":STAR_EFFECT,"value":star_best.value,"roll":star_best.roll_max,"star":true}
            ]}},
        ],
    }));
    assert_eq!(plan["state"], "completed", "{plan}");
    let previews = plan["result"]["preview"]["equipment"].as_array().unwrap();
    assert_eq!(previews[0]["after"]["audit"], rows[mixed_slot]["audit"]);
    assert_eq!(
        previews[1]["after"]["audit"]["verdict"], "natural",
        "{plan}"
    );
    let commit = host.job("save.commit", json!({"plan_id":plan["result"]["plan_id"]}));
    assert_eq!(commit["state"], "completed", "{commit}");
    let after = host.job("save.character", json!({"save_id":save_id}));
    let refreshed = &after["result"]["equipment"];
    assert_eq!(refreshed[mixed_slot]["audit"], rows[mixed_slot]["audit"]);
    assert_eq!(refreshed[star_slot]["audit"]["verdict"], "natural");
    let decrypted = decrypt_container(&std::fs::read(&path).unwrap()).unwrap();
    let mixed_after = equipment_record(&decrypted, mixed_slot).unwrap();
    let skill_entry = 0x34 + restricted * 24;
    assert_eq!(
        &mixed_after[skill_entry..skill_entry + 24],
        &mixed_raw[skill_entry..skill_entry + 24]
    );
    let star_after = equipment_record(&decrypted, star_slot).unwrap();
    assert_eq!(star_after[0x58], 100);
    assert_eq!(
        equipment_fields(star_after).unwrap().effects[1],
        (u32::from(STAR_EFFECT), 240)
    );
    host.close();

    let report = json!({
        "game_version":"2.0.2.0","native_input_archive_sha256":capture["source_sha256"],
        "native_records":rows[..archived.len()].iter().map(|row| json!({
            "item":row["item_id"],"seed":row["seed"],"audit":row["audit"]
        })).collect::<Vec<_>>(),
        "retained_skill_entry_unchanged":true,"unpaired_star":unpaired_verdict,
        "paired_star_preview":previews[1]["after"]["audit"],
        "paired_star_reloaded":refreshed[star_slot]["audit"],"paired_value":240,"paired_roll":100
    });
    if let Some(evidence) = std::env::var_os("NIOH3_EQUIPMENT_ROUTE_EVIDENCE") {
        let evidence = PathBuf::from(evidence);
        std::fs::create_dir_all(&evidence).unwrap();
        std::fs::write(
            evidence.join("mixed-skill-and-star-save-roundtrip.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn manual_yasakani_addition_commits_and_reloads_without_seed_search() {
    const YASAKANI: u16 = 0xA05E;
    const TSUKUYOMI: u32 = 0xBABD;
    let root = build_root().join(format!("tmp/manual-yasakani-add-{}", std::process::id()));
    let path = fixture_save(&root);
    let original = std::fs::read(&path).unwrap();
    let data = repo_root().join("data");
    let engine = Engine::load(
        &data,
        &repo_root().join("packages/contracts"),
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let mut host = AcceptanceHost::new(Box::new(
        SaveApplication::new(root.join("save-state"), &data, engine.context().clone()).unwrap(),
    ));
    assert_eq!(host.exchange("handshake", json!({}))["ok"], true);
    let registered = host.job("save.register", json!({"path":path}));
    assert_eq!(registered["state"], "completed", "{registered}");
    let save_id = &registered["result"]["save_id"];
    let before = host.job("save.character", json!({"save_id":save_id}));
    assert_eq!(before["state"], "completed", "{before}");
    let addition = json!({
        "item_id":YASAKANI,"level":180,"plus":30,"rarity":4,
        "effects":[{"index":0,"effect_id":0x53D4,"value":1},{"index":4,"effect_id":TSUKUYOMI,"value":0}]
    });
    let plan = host.job(
        "save.prepare_character_edit",
        json!({"save_id":save_id,"source_sha256":before["result"]["source_sha256"],"add":[addition]}),
    );
    assert_eq!(plan["state"], "completed", "{plan}");
    let preview = &plan["result"]["preview"]["added"][0];
    assert_eq!(preview["seeded"], false, "{preview}");
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let commit = host.job("save.commit", json!({"plan_id":plan["result"]["plan_id"]}));
    assert_eq!(commit["state"], "completed", "{commit}");
    assert_eq!(commit["result"]["commit_status"], "committed", "{commit}");
    let after = host.job("save.character", json!({"save_id":save_id}));
    assert_eq!(after["state"], "completed", "{after}");
    let added = after["result"]["equipment"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["slot_index"] == preview["slot_index"])
        .unwrap();
    assert_eq!(added["item_id"], YASAKANI);
    assert_eq!(added["level"], 180);
    assert_eq!(added["plus"], 30);
    assert_eq!(added["rarity"], 4);
    assert_eq!(added["effects"][1]["effect_id"], u32::MAX);
    assert_eq!(added["effects"][4]["effect_id"], TSUKUYOMI);
    let updated = std::fs::read(&path).unwrap();
    let clear = decrypt_container(&updated).unwrap();
    let slot = preview["slot_index"].as_u64().unwrap() as usize;
    let record = equipment_record(&clear, slot).unwrap();
    let grace_marker = record[0x34 + 4 * 24 + 0x0E];
    assert_eq!(grace_marker & 0x02, 0x02);
    host.close();

    if let Some(evidence) = std::env::var_os("NIOH3_EQUIPMENT_ROUTE_EVIDENCE") {
        let evidence = PathBuf::from(evidence);
        std::fs::create_dir_all(&evidence).unwrap();
        let report = json!({
            "synthetic_save": true, "game_version": "2.0.2.0",
            "input":addition,"review":preview,"commit_status":commit["result"]["commit_status"],
            "reloaded_equipment":added, "original_sha256":digest(&original),
            "committed_sha256":digest(&std::fs::read(&path).unwrap()),
        });
        std::fs::write(
            evidence.join("manual-yasakani-save-roundtrip.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn equipment_unlock_uses_verified_backup_and_recoverable_save_commit() {
    let temp = build_root().join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    let temp = temp.canonicalize().unwrap();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = temp.join(format!("wave3-test-equipment-unlock-{nonce}"));
    std::fs::create_dir(&root).unwrap();
    let save_path = fixture_save(&root);
    let mut clear = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    let bag = equipment_offset(SLOT).unwrap();
    let worn = equipment_offset(SLOT + 1).unwrap();
    let storehouse = 0x18_D75A;
    for (offset, value) in [
        (storehouse - 12, 0xFE42_2A50u32),
        (storehouse - 8, 0xE2904),
        (storehouse - 4, 0xE2900),
    ] {
        clear[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for offset in [bag, worn, storehouse] {
        clear[offset..offset + 2].copy_from_slice(&42u16.to_le_bytes());
        clear[offset + 0x18..offset + 0x1C].copy_from_slice(&[0x85, 0x42, 0x02, 0x10]);
    }
    clear[bag + 0xE8..bag + 0xF0].copy_from_slice(&[0x11, 0, 0, 0, 0x11, 0, 0, 0]);
    nioh3_save::patch_user_checksum(&mut clear).unwrap();
    let original = encrypt_container(&clear).unwrap();
    std::fs::write(&save_path, &original).unwrap();

    let data = repo_root().join("data");
    let contracts = repo_root().join("packages/contracts");
    let engine = Engine::load(
        &data,
        &contracts,
        None,
        ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
    )
    .unwrap();
    let state = root.join("state");
    let start = || {
        AcceptanceHost::new(Box::new(
            SaveApplication::new(state.clone(), &data, engine.context().clone()).unwrap(),
        ))
    };
    let mut host = start();
    let hello = host.exchange("handshake", json!({}));
    assert_eq!(
        hello["result"]["contract_digest"],
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let id = host.job("save.register", json!({"path":save_path}))["result"]["save_id"].clone();
    let preview_job = host.job("save.equipment_unlock_preview", json!({"save_id":id}));
    let preview = &preview_job["result"]["equipment_unlock_preview"];
    assert_eq!(preview["bag_unequipped_locked"], 1);
    assert_eq!(preview["equipped_locked"], 1);
    assert_eq!(preview["storehouse_locked"], 1);
    assert_eq!(preview["storehouse_status"], "verified");
    assert_eq!(
        preview["source_sha256"],
        digest(&original).to_ascii_uppercase()
    );
    assert_eq!(std::fs::read(&save_path).unwrap(), original);

    let mut params = json!({
        "save_id":id, "source_sha256":"a".repeat(64),
        "options":{"include_bag":true, "include_storehouse":true},
    });
    let stale = host.job("save.prepare_equipment_unlock_all", params.clone());
    assert_eq!(stale["state"], "failed", "{stale}");
    assert_eq!(std::fs::read(&save_path).unwrap(), original);
    params["source_sha256"] = preview["source_sha256"].clone();
    let planned = host.job("save.prepare_equipment_unlock_all", params);
    let after = &planned["result"]["preview"]["equipment_unlock"]["after"];
    assert_eq!(after["bag_unequipped_locked"], 0, "{planned}");
    assert_eq!(after["equipped_locked"], 1);
    assert_eq!(after["storehouse_locked"], 0);
    assert_eq!(after["storehouse_favorite"], 1);
    assert_eq!(std::fs::read(&save_path).unwrap(), original);
    let plan_id = &planned["result"]["plan_id"];
    let committed = host.job("save.commit", json!({"plan_id":plan_id}));
    assert_eq!(
        committed["result"]["commit_status"], "committed",
        "{committed}"
    );
    let backup_id = committed["result"]["details"]["backup_id"]
        .as_str()
        .unwrap();
    let backup = nioh3_save::backups_root(&state)
        .join(backup_id)
        .join("SAVEDATA.BIN");
    assert_eq!(std::fs::read(backup).unwrap(), original);

    let updated = decrypt_container(&std::fs::read(&save_path).unwrap()).unwrap();
    nioh3_save::codec::verify_user_checksum(&updated).unwrap();
    for offset in [bag, storehouse] {
        assert_eq!(
            &updated[offset + 0x18..offset + 0x1C],
            &[0x81, 0x42, 0x02, 0x10]
        );
    }
    assert_eq!(
        &updated[worn..worn + EQUIPMENT_RECORD_BYTES],
        &clear[worn..worn + EQUIPMENT_RECORD_BYTES]
    );
    host.close();

    let mut reopened = start();
    assert_eq!(reopened.exchange("handshake", json!({}))["ok"], true);
    let recovered = reopened.job("save.operation", json!({"plan_id":plan_id}));
    assert_eq!(
        recovered["result"]["commit_status"], "committed",
        "{recovered}"
    );
    reopened.close();
    let resolved = root.canonicalize().unwrap();
    assert_eq!(resolved.parent(), Some(temp.as_path()));
    std::fs::remove_dir_all(resolved).unwrap();
}
