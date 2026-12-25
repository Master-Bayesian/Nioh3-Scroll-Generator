//! Framed startup and installed query acceptance without a live game.
#![allow(clippy::unwrap_used)]
use nioh3_protected::Contract;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};

fn worker(role: &str, version: &str) -> Command {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nioh3-protected-worker"));
    child
        .env_remove("NIOH3_PC30001_EXECUTABLE")
        .env_remove("NIOH3_RUST_PROTECTED_WORKER")
        .args([
            "--role",
            role,
            "--game-file-version",
            version,
            "--data-root",
        ])
        .arg(repo.join("data"))
        .arg("--contract-dir")
        .arg(repo.join("packages/contracts"))
        .arg("--state-root")
        .arg(std::env::temp_dir().join(format!("pc30001-framing-{}", std::process::id())));
    child
}

#[test]
fn missing_and_mismatched_images_never_negotiate() {
    for version in ["3.0.1.0", "3.0.2.0", "3.1.1.0"] {
        let output = worker("save", version).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("PC30001_SOURCE_MISSING"));
        let output = worker("save", version)
            .arg("--pc30001-executable")
            .arg(env!("CARGO_BIN_EXE_nioh3-protected-worker"))
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn installed_roles_validate_handshake_and_queries() {
    let Some(ref path) = crate::pc30001_test_input::game() else {
        return;
    };
    let contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))
            .unwrap();
    let mut selections = vec![("save", "3.0.1.0"), ("runtime", "3.0.1.0")];
    let installed = nioh3_runtime::file_version(path.to_str().unwrap()).unwrap();
    if installed.tuple() == (3, 0, 2, 0) {
        selections.push(("save", "3.0.2.0"));
    } else if installed.tuple() == (3, 1, 1, 0) {
        selections.push(("save", "3.1.1.0"));
    }
    for (role, version) in selections {
        let mut command = worker(role, version);
        if role == "save" {
            command.arg("--pc30001-executable").arg(path);
        } else {
            command.env("NIOH3_PC30001_EXECUTABLE", path);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut exchange = |method: &str, params: Value| {
            let frame = serde_json::to_vec(
                &json!({"id":"test","protocol":1,"method":method,"params":params}),
            )
            .unwrap();
            let input = child.stdin.as_mut().unwrap();
            input
                .write_all(&(frame.len() as u32).to_le_bytes())
                .unwrap();
            input.write_all(&frame).unwrap();
            input.flush().unwrap();
            let output = child.stdout.as_mut().unwrap();
            let mut size = [0; 4];
            output.read_exact(&mut size).unwrap();
            let mut body = vec![0; u32::from_le_bytes(size) as usize];
            output.read_exact(&mut body).unwrap();
            let result: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(result["ok"], true, "{result}");
            result["result"].clone()
        };
        let hello = exchange("handshake", json!({}));
        assert_eq!(hello["contract_digest"], contract.digest());
        if role == "save" {
            assert_eq!(hello["context"]["game_file_version"], version);
        }
        let facts = exchange(
            &format!("{role}.equipment_rules"),
            json!({"item_id":0x8d5b,"rarity":5,"level":200,"mode_mask":4}),
        );
        assert_eq!(facts["installed_rules"]["value_level"], 210);
        exchange("shutdown", json!({}));
        assert!(child.wait().unwrap().success());
    }
}

#[cfg(test)]
#[path = "../../../tools/pc30001_test_input.rs"]
mod pc30001_test_input;
