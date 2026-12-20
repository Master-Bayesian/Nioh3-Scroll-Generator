//! Private acceptance fixture for the native character import dialog.
//! Inputs are two PC 3.00.01 copies from one account. Neither input is written.
//! The fixture sets simulated identities independently from the re-sign code.
//! Outputs still contain private player data and must never be published.
use nioh3_save::{encrypt_container, patch_user_checksum, sha256_hex, DecryptedSave, UserLayout};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const DONOR: u64 = 0x0110_0001_0000_0031;
const RECIPIENT: u64 = 0x0110_0001_0000_0042;
const OTHER: u64 = 0x0110_0001_0000_0053;
const START: usize = 0x176f6e;
const STRIDE: usize = 232;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn owner(view: &[u8]) -> u64 {
    let mut id = [0; 8];
    id[..4].copy_from_slice(&view[20..24]);
    id[4..6].copy_from_slice(&view[4..6]);
    id[6..].copy_from_slice(&view[2..4]);
    u64::from_le_bytes(id)
}

fn snapshot(path: &Path, recipient: u64, include_shared: bool) -> Result<(Vec<u8>, usize)> {
    let save = DecryptedSave::from_container(&fs::read(path)?)?;
    if save.layout() != UserLayout::Pc30001 {
        return Err("A converted PC 3.00.01 save is required".into());
    }
    let mut data = save.as_bytes().to_vec();
    let source = u64::from_le_bytes(data[16..24].try_into()?);
    data[16..24].copy_from_slice(&recipient.to_le_bytes());
    let mut rebound = 0;
    let mut shared = false;
    for row in data[START..START + 400 * STRIDE]
        .as_chunks_mut::<STRIDE>()
        .0
    {
        if row[..2] == [0, 0] || owner(row) != source {
            continue;
        }
        let id = if include_shared && !shared {
            shared = true;
            OTHER
        } else {
            rebound += 1;
            recipient
        }
        .to_le_bytes();
        row[20..24].copy_from_slice(&id[..4]);
        row[4..6].copy_from_slice(&id[4..6]);
        row[2..4].copy_from_slice(&id[6..]);
    }
    if rebound == 0 || (include_shared && !shared) {
        return Err("Need two owned scrolls".into());
    }
    patch_user_checksum(&mut data)?;
    let encrypted = encrypt_container(&data)?;
    if DecryptedSave::from_container(&encrypted)?.as_bytes() != data {
        return Err("Round trip changed".into());
    }
    Ok((encrypted, rebound))
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [donor, target, folder] = args.as_slice() else {
        return Err("Expected donor, destination and a new fixture directory".into());
    };
    let (source, count) = snapshot(donor, DONOR, true)?;
    let (dest, _) = snapshot(target, RECIPIENT, false)?;
    let (expected, updated) = snapshot(donor, RECIPIENT, true)?;
    if count != updated || dest == expected || source == expected {
        return Err("Need two distinguishable saves".into());
    }
    let receipt = serde_json::json!({
        "schema":"nioh3-test-resign/v1","source":DONOR.to_string(),"target":RECIPIENT.to_string(),
        "shared":OTHER.to_string(),"count":count,"sourceHash":sha256_hex(&source),
        "targetHash":sha256_hex(&dest),"expectedHash":sha256_hex(&expected)
    });
    fs::create_dir(folder)?;
    fs::write(folder.join("DONOR.BIN"), source)?;
    fs::write(folder.join("TARGET.BIN"), dest)?;
    fs::write(
        folder.join("fixture.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    println!("PC3_RESIGN_FIXTURE_OK owned={count} shared_control=1");
    Ok(())
}
