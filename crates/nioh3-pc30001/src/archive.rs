//! Bounded reader for the exact installed archive pairs. No disk extraction.
//! Format and controls follow the existing offline parameter acquisition study.
//! Only predeclared archive numbers and pinned, zero-based ordinals are used.
use crate::{check, Result};
use flate2::{Decompress, FlushDecompress, Status};
use nioh3_save::sha256_hex;
use std::{fs::File, io::Read, path::Path};

pub const EXE_SHA256: &str = "c1ff753823564c55eff9c5615737488ec62873b7beea64414e8e4a89508e2890";
const CATALOG: [(u64, &str); 3] = [
    (
        8413184,
        "9bf51c6b28914491a029cf5660e9f17edd9ef33c5df68c7dcd0f60a8f1d51800",
    ),
    (
        121234,
        "ddbeaeda1b566d751a3745bad1a25ce82d339ab8b8469b43300f22fe05a0731c",
    ),
    (
        18412,
        "69cde8ee240bec3b0e98d610f0822818de65765ed2186ce06116447e75141cf8",
    ),
];
const MESSAGES: [(u64, &str); 3] = [
    (
        22982656,
        "d873b7a229bf602e7f2cc03d67f6f463c1ec131341eef66c6853efe708504a5f",
    ),
    (
        72728,
        "a37305a14de2b507d271310788f509d545b0cc87d62100d50de30c3796bf0252",
    ),
    (
        11044,
        "54ec1d26eaceba5cea9aebe2bcf6ac6d20e3548ba0135eeb4faf818ce603871d",
    ),
];

fn bounded_read(path: &Path, max_bytes: u64) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|e| format!("PC30001_FILE: {e}"))?;
    let m = file.metadata().map_err(|e| e.to_string())?;
    check(
        m.is_file() && m.len() > 0 && m.len() <= max_bytes,
        "unexpected source size",
    )?;
    let size = m.len();
    let mut data = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    check(data.len() as u64 == size, "unexpected source size")?;
    Ok(data)
}

pub fn is_exact_pinned_executable(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if !name.eq_ignore_ascii_case("Nioh3.exe") {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() != 81_244_128 {
        return false;
    }
    let mut data = Vec::with_capacity(81_244_128);
    if file.take(81_244_129).read_to_end(&mut data).is_err() {
        return false;
    }
    data.len() == 81_244_128 && sha256_hex(&data) == EXE_SHA256
}

fn required_archive_files(exe: &Path) -> Result<[(std::path::PathBuf, u64); 6]> {
    let root = exe
        .parent()
        .ok_or_else(|| "PC30001_FILE: no parent directory".to_owned())?
        .join("archive");
    Ok([
        (root.join("archive_03.bin"), 64 * 1024 * 1024),
        (root.join("lfm_order_03.bin"), 4 * 1024 * 1024),
        (root.join("load_inf_03.bin"), 4 * 1024 * 1024),
        (root.join("archive_17.bin"), 64 * 1024 * 1024),
        (root.join("lfm_order_17.bin"), 4 * 1024 * 1024),
        (root.join("load_inf_17.bin"), 4 * 1024 * 1024),
    ])
}

pub fn verify_executable(path: &Path) -> Result<()> {
    check(
        path.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("Nioh3.exe")),
        "expected game executable",
    )?;
    let mut file = File::open(path).map_err(|e| format!("PC30001_FILE: {e}"))?;
    let m = file.metadata().map_err(|e| e.to_string())?;
    check(m.is_file() && m.len() >= 4096, "unexpected source size")?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|e| format!("PC30001_FILE: {e}"))?;
    check(&magic == b"MZ", "expected PE executable")?;
    for (archive_path, _) in required_archive_files(path)? {
        if !archive_path.is_file() {
            return Err(format!(
                "PC30001_FILE: missing archive {}",
                archive_path.display()
            ));
        }
    }
    Ok(())
}

pub(crate) fn read32(bytes: &[u8], n: usize) -> Result<u32> {
    let four = bytes
        .get(n..)
        .and_then(|d| d.first_chunk::<4>())
        .ok_or("short u32")?;
    Ok(u32::from_le_bytes(*four))
}
fn offset(bytes: &[u8], n: usize) -> Result<usize> {
    let eight = bytes
        .get(n..)
        .and_then(|d| d.first_chunk::<8>())
        .ok_or("short u64")?;
    usize::try_from(u64::from_le_bytes(*eight)).map_err(|_| "unsupported offset".to_owned())
}

pub(crate) enum Source {
    Parameters,
    Messages,
    AttackMotions,
}
pub(crate) struct Archive {
    data: Vec<u8>,
    entries: usize,
    pub(crate) digest: String,
}
impl Archive {
    pub fn read(exe: &Path, src: Source) -> Result<Self> {
        let root = exe.parent().ok_or("no parent")?.join("archive");
        let (number, entries, max_archive_bytes) = match src {
            Source::Parameters => (3, 1534, 64 * 1024 * 1024),
            Source::Messages => (17, 920, 64 * 1024 * 1024),
            Source::AttackMotions => (1, 570, 16 * 1024 * 1024),
        };
        let read = |prefix: &str, max_bytes| {
            bounded_read(&root.join(format!("{prefix}_{number:02}.bin")), max_bytes)
        };
        let data = read("archive", max_archive_bytes)?;
        let names = read("lfm_order", 4 * 1024 * 1024)?;
        let sizes = read("load_inf", 4 * 1024 * 1024)?;
        check(
            data.starts_with(b"LFMB")
                && read32(&data, 4)? == 0
                && offset(&data, 8)? == entries
                && offset(&data, 16)? == data.len()
                && offset(&data, 24)? == 4096,
            "archive header",
        )?;
        check(
            names.starts_with(b"LFMO")
                && read32(&names, 4)? == 1
                && read32(&names, 8)? as usize == entries
                && read32(&names, 16)? == 40
                && read32(&names, 20)? as usize == 40 + entries * 12
                && read32(&sizes, 0)? as usize == entries
                && sizes.len() == 4 + entries * 12,
            "archive companions",
        )?;
        let mut last = 32 + entries * 32;
        for i in 0..entries {
            let at = 32 + i * 32;
            let start = offset(&data, at)?;
            let len = offset(&data, at + 8)?;
            let stored = offset(&data, at + 16)?;
            let codec = offset(&data, at + 24)?;
            check(
                start >= last
                    && start % 4096 == 0
                    && start <= data.len()
                    && stored <= data.len() - start
                    && len <= 4 * 1024 * 1024
                    && (codec == 1 || (codec == 0 && len == stored)),
                "record extent",
            )?;
            last = start + stored;
            check(
                read32(&names, 44 + i * 12)? as usize == i
                    && read32(&sizes, 4 + i * 12)? as usize == i
                    && read32(&sizes, 8 + i * 12)? as usize == len
                    && read32(&sizes, 12 + i * 12)? as usize == codec,
                "companion record mismatch",
            )?;
        }
        let digest = sha256_hex(
            format!(
                "{}{}{}",
                sha256_hex(&data),
                sha256_hex(&names),
                sha256_hex(&sizes)
            )
            .as_bytes(),
        );
        Ok(Self {
            data,
            entries,
            digest,
        })
    }

    pub fn bytes(&self, i: usize) -> Result<Vec<u8>> {
        check(i < self.entries, "archive ordinal")?;
        let at = 32 + i * 32;
        let start = offset(&self.data, at)?;
        let len = offset(&self.data, at + 8)?;
        let stored = offset(&self.data, at + 16)?;
        let src = &self.data[start..start + stored];
        if offset(&self.data, at + 24)? == 0 {
            return Ok(src.to_vec());
        }
        decode(src, len).map_err(|cause| format!("archive member {i} stage=decode: {cause}"))
    }
}

fn decode(src: &[u8], expected: usize) -> Result<Vec<u8>> {
    check(expected <= 4 * 1024 * 1024, "output cap")?;
    let mut out = Vec::with_capacity(expected);
    let mut at = 0;
    while out.len() < expected {
        let descriptor = read32(src, at)?;
        let n = (descriptor & 0x7fff) as usize;
        check(descriptor <= 0xffff && n > 0, "chunk header")?;
        let end = at + 4 + n;
        let input = src.get(at + 4..end).ok_or("short chunk")?;
        let limit = (expected - out.len()).min(16384);
        if descriptor & 0x8000 != 0 {
            let mut decoder = Decompress::new(true);
            let mut dst = [0; 16385];
            let status = decoder
                .decompress(input, &mut dst[..=limit], FlushDecompress::Finish)
                .map_err(|e| e.to_string())?;
            let count = decoder.total_out() as usize;
            check(
                status == Status::StreamEnd
                    && decoder.total_in() == n as u64
                    && (1..=limit).contains(&count),
                "compressed chunk size",
            )?;
            out.extend_from_slice(&dst[..count]);
        } else {
            check(n <= limit, "literal chunk size")?;
            out.extend_from_slice(input);
        }
        at = (end + 15) & !15;
        check(
            src[end..at.min(src.len())].iter().all(|&b| b == 0),
            "nonzero alignment bytes",
        )?;
    }
    check(
        at >= src.len() || (src.len() - at <= 15 && src[at..].iter().all(|&b| b == 0)),
        "trailing bytes",
    )?;
    Ok(out)
}

pub fn archive_digest(exe: &Path) -> Result<String> {
    let mut input = String::new();
    for (path, max_bytes) in required_archive_files(exe)? {
        let bytes = bounded_read(&path, max_bytes)?;
        input.push_str(&sha256_hex(&bytes));
    }
    Ok(sha256_hex(input.as_bytes()))
}

pub(crate) fn source_digest() -> String {
    let mut input = String::from(EXE_SHA256);
    for (_, digest) in CATALOG.into_iter().chain(MESSAGES) {
        input.push_str(digest);
    }
    sha256_hex(input.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn member_decode_errors_include_stage_and_ordinal() {
        let mut data = vec![0; 96];
        data[64..72].copy_from_slice(&96u64.to_le_bytes());
        data[72] = 1;
        data[88] = 1;
        let archive = Archive {
            data,
            entries: 2,
            digest: String::new(),
        };
        assert_eq!(
            archive.bytes(1).as_deref(),
            Err(&"archive member 1 stage=decode: short u32".to_owned())
        );
    }
    #[test]
    fn literal_padding_and_limits() {
        let mut raw = vec![2, 0, 0, 0, 1, 2, 0];
        assert_eq!(decode(&raw, 2).ok(), Some(vec![1, 2]));
        raw[6] = 1;
        assert!(decode(&raw, 2).is_err());
        assert!(decode(&raw, 1).is_err());
        assert!(decode(&raw[..5], 2).is_err());
        assert!(decode(&[1, 0, 1, 0, 1], 1).is_err());
        assert!(decode(&[0; 4], 4).is_err());
        assert!(decode(&[], usize::MAX).is_err());
    }

    #[test]
    fn verify_executable_enforces_pe_and_archive_presence() -> Result<()> {
        let dir =
            std::env::temp_dir().join(format!("nioh3-pc30001-archive-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let err = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(dir.join("archive")).map_err(err)?;
        let wrong_name = dir.join("Other.exe");
        std::fs::write(&wrong_name, b"MZ").map_err(err)?;
        assert!(verify_executable(&wrong_name).is_err());

        let exe = dir.join("Nioh3.exe");
        std::fs::write(&exe, vec![0x41; 4096]).map_err(err)?;
        assert!(verify_executable(&exe).is_err());

        let mut pe = vec![0u8; 4096];
        pe[0] = b'M';
        pe[1] = b'Z';
        std::fs::write(&exe, pe).map_err(err)?;
        assert!(verify_executable(&exe).is_err());

        for name in [
            "archive_03.bin",
            "lfm_order_03.bin",
            "load_inf_03.bin",
            "archive_17.bin",
            "lfm_order_17.bin",
            "load_inf_17.bin",
        ] {
            std::fs::write(dir.join("archive").join(name), [1, 2, 3, 4]).map_err(err)?;
        }
        verify_executable(&exe)?;
        assert!(!is_exact_pinned_executable(&exe));
        assert!(archive_digest(&exe).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
