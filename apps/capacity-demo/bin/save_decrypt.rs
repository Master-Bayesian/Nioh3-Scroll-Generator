// Minimal read-only RNNUSR save decryptor CLI built directly from crates/nioh3-save.
// Build from repo root:
//   rustc -O apps/capacity-demo/bin/save_decrypt.rs -o apps/capacity-demo/bin/save_decrypt.exe

#[path = "../../../crates/nioh3-save/src/error.rs"]
mod error;
#[path = "../../../crates/nioh3-save/src/layout.rs"]
mod layout;
#[path = "../../../crates/nioh3-save/src/crypto.rs"]
mod crypto;
#[path = "../../../crates/nioh3-save/src/nioh_cipher.rs"]
mod nioh_cipher;

extern crate self as nioh3_domain;
pub mod record {
    pub type RecordError = String;
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: save_decrypt <SAVEDATA.BIN>");
    let raw = std::fs::read(&path).expect("failed to read save file");
    let decrypted = crypto::decrypt_container(&raw).expect("failed to decrypt save container");
    assert_eq!(decrypted.len(), layout::USER_SAVE_BYTES);
    std::io::Write::write_all(&mut std::io::stdout(), &decrypted)
        .expect("failed to write decrypted bytes");
}
