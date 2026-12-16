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

fn checked_read(path: &Path, (size, digest): (u64, &str)) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|e| format!("PC30001_FILE: {e}"))?;
    let m = file.metadata().map_err(|e| e.to_string())?;
    check(m.is_file() && m.len() == size, "unexpected source size")?;
    let mut data = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    check(
        data.len() as u64 == size && sha256_hex(&data) == digest,
        "source hash changed",
    )?;
    Ok(data)
}

pub fn verify_executable(path: &Path) -> Result<()> {
    check(
        path.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("Nioh3.exe")),
        "expected game executable",
    )?;
    checked_read(path, (81244128, EXE_SHA256)).map(drop)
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
}
pub(crate) struct Archive {
    data: Vec<u8>,
    entries: usize,
}
impl Archive {
    pub fn read(exe: &Path, src: Source) -> Result<Self> {
        let root = exe.parent().ok_or("no parent")?.join("archive");
        let (number, entries, pins) = match src {
            Source::Parameters => (3, 1534, CATALOG),
            Source::Messages => (17, 920, MESSAGES),
        };
        let read =
            |prefix: &str, pin| checked_read(&root.join(format!("{prefix}_{number:02}.bin")), pin);
        let data = read("archive", pins[0])?;
        let names = read("lfm_order", pins[1])?;
        let sizes = read("load_inf", pins[2])?;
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
        Ok(Self { data, entries })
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
        decode(src, len)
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
}
