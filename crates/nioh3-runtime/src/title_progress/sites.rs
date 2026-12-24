//! PC 3.0.2.0 writer-only pins, independent of the legacy viewer.
use super::*;
const WINDOWS: &[(u64, &str)] = &[
    (0x1390b80, "4053574883EC380F29742420488BF90F"),
    (0x25ffee, "488B0D6BD1C5040F28CEE8830B1301"),
    (0x581910, "4883EC28E86300000084C07510E81200"),
    (0x5810e8, "48895C2408488974241048897C241841"),
    (0x58142c, "48895C2408574883EC20E89903000048"),
    (0xae78e0, "4883EC28E8D3A8A9FF8B0883F9FF7304FFC189084883C428C3"),
    (0xa7f834, "85D2742A48895C2408574883EC20E845"),
    (0x3ef8a8, "C64114014883C4305BC3CCCC4883EC28"),
    (0x3f0ac0, "488BC448895808488968104889701848"),
    (0x3c95900, "BD0000000E000000BE0000000F000000C100000011000000260000001700000044000000180000007A00000019000000C4000000220000008400000024000000"),
];
const HELPERS: &[(u32, u32)] = &[
    (0x2618a4, 184),
    (0x261e4c, 183),
    (0x261f64, 152),
    (0xe9d2bc, 31),
    (0x58129c, 65),
    (0x5812e0, 52),
    (0x581330, 144),
    (0x5813c0, 31),
    (0x5813f4, 51),
    (0x581558, 48),
    (0x5815a8, 136),
    (0x581630, 31),
    (0x5817d4, 42),
    (0x581844, 55),
    (0x581894, 76),
    (0x581934, 64),
    (0x58197c, 33),
    (0x1ba3bd2, 121),
    (0x587828, 64),
    (0x5fcb0, 17),
    (0x5fcd8, 27),
    (0x5fcf4, 44),
    (0x5fd20, 17),
    (0xa3074, 17),
    (0xa7f88c, 43),
    (0xa7f8f8, 67),
    (0x862eb0, 156),
    (0x1af4b26, 120),
    (0x2375050, 74),
    (0x2375fe0, 28),
    (0x23d280c, 64),
    (0x3ef808, 172),
    (0x3ef9ec, 136),
    (0x3efa74, 50),
    (0x3efb90, 96),
    (0x3efbf0, 31),
    (0x1b766dc, 49),
    (0x3efd84, 153),
    (0x3efe20, 200),
    (0x3f0ac0, 273),
    (0x1b7680c, 24),
    (0x3f0cb4, 64),
    (0x3eff40, 64),
];
const DIGEST: &str = "C58891B2170708C1A9B67BAEBF1C58F39993B7CA74973911F6111FC628499054";
fn verify_windows(m: &dyn InventoryMemory) -> Result<(), RuntimeError> {
    let base = checked_pointer(m.module_base())?;
    for &(rva, hex) in WINDOWS {
        let bytes = read_bytes(m, base + rva, hex.len() / 2)?;
        if !crate::mutation::native_abi::hex(&bytes).eq_ignore_ascii_case(hex) {
            return Err(invalid("Title writer signature mismatch"));
        }
    }
    Ok(())
}
pub(super) fn verify(m: &dyn InventoryMemory) -> Result<(), RuntimeError> {
    verify_windows(m)?;
    let base = checked_pointer(m.module_base())?;
    let mut hash = Sha256::new();
    for &(rva, len) in HELPERS {
        hash.update(rva.to_le_bytes());
        hash.update(len.to_le_bytes());
        hash.update(read_bytes(m, base + u64::from(rva), len as usize)?);
    }
    if format!("{:X}", hash.finalize()) != DIGEST {
        return Err(invalid("Title helper signature mismatch"));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::inventory::InventoryProcess;
    struct Fixture {
        blocks: BTreeMap<u64, Vec<u8>>,
        flip: Option<u64>,
    }
    impl InventoryMemory for Fixture {
        fn module_base(&self) -> u64 {
            0x140000000
        }
        fn process(&self) -> InventoryProcess {
            InventoryProcess {
                pid: 42,
                creation_filetime: 77,
            }
        }
        fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
            Ok(77)
        }
        fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let rva = address - self.module_base();
            let mut bytes = self
                .blocks
                .get(&rva)
                .ok_or_else(|| invalid("Unknown site"))?
                .get(..size)
                .ok_or_else(|| invalid("Short site"))?
                .to_vec();
            if let Some(i) = self.flip.and_then(|a| a.checked_sub(rva)) {
                if let Some(b) = bytes.get_mut(i as usize) {
                    *b ^= 1
                }
            }
            Ok(bytes)
        }
    }
    #[test]
    fn title_dispatch_writer_sites_reject_every_byte_flip() {
        let mut fixture = Fixture {
            blocks: BTreeMap::new(),
            flip: None,
        };
        for &(rva, text) in WINDOWS {
            fixture
                .blocks
                .insert(rva, crate::mutation::native_abi::hex_decode(text).unwrap());
        }
        assert_eq!(WINDOWS.len(), 10);
        assert_eq!(HELPERS.len(), 43);
        let mut ranges = WINDOWS
            .iter()
            .map(|&(rv, s)| (rv, s.len() / 2))
            .collect::<Vec<_>>();
        if let Some(dir) = std::env::var_os("NIOH3_TITLE_SECTIONS") {
            let path = std::path::PathBuf::from(dir);
            let text = std::fs::read(path.join("Nioh3_v3.0.2.0.text.bin")).unwrap();
            let data = std::fs::read(path.join("Nioh3_v3.0.2.0.rdata.bin")).unwrap();
            for &(rv, len) in HELPERS {
                ranges.push((u64::from(rv), len as usize))
            }
            for site in &catalog_30002().unwrap().sites {
                ranges.push((site.rva, site.length))
            }
            for &(rv, n) in &ranges {
                let (bytes, start) = if rv >= 0x3bf0000 {
                    (&data, 0x3bf0000)
                } else {
                    (&text, 4096)
                };
                let i = (rv - start) as usize;
                let entry = fixture.blocks.entry(rv).or_default();
                if entry.len() < n {
                    *entry = bytes[i..i + n].to_vec()
                }
                assert_eq!(&entry[..n], &bytes[i..i + n]);
            }
            verify(&fixture).unwrap();
            verify_profile(&fixture, catalog_30002().unwrap()).unwrap();
        } else {
            // Without private sections still exercise each exact byte comparison.
            verify_windows(&fixture).unwrap();
        }
        for (rv, n) in ranges {
            for i in 0..n {
                fixture.flip = Some(rv + i as u64);
                let result = if WINDOWS.iter().any(|(at, s)| *at == rv && i < s.len() / 2) {
                    verify_windows(&fixture)
                } else if HELPERS.iter().any(|(at, _)| u64::from(*at) == rv) {
                    verify(&fixture)
                } else {
                    verify_profile(&fixture, catalog_30002().unwrap())
                };
                assert!(result.is_err(), "{rv:x}+{i}");
            }
        }
    }
}
