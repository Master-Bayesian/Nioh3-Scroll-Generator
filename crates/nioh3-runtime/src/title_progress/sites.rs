//! PC 3.0.2.0 and PC 3.1.1.0 writer-only pins, independent of the legacy viewer.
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
    (0x735afc, "4883EC28B800020000663BD0731B488B01488B0D74541C04440FB7CA45888401301C0000E8070000004883C428C3"),
];
const PC30101_WINDOWS: &[(u64, &str)] = &[
    (0x1394e40, "4053574883EC380F29742420488BF90F"),
    (0x26004f, "488B0D1A21C6040F28CEE8E24D1301"),
    (0x5819a0, "4883EC28E86300000084C07510E81200"),
    (0x581178, "48895C2408488974241048897C241841"),
    (0x5814bc, "48895C2408574883EC20E89903000048"),
    (0xae79e0, "4883EC28E863A8A9FF8B0883F9FF7304FFC189084883C428C3"),
    (0xa7fcd4, "85D2742A48895C2408574883EC20E845"),
    (0x3ef938, "C64114014883C4305BC3CCCC4883EC28"),
    (0x3f0b50, "488BC448895808488968104889701848"),
    (0x3c9a900, "BD0000000E000000BE0000000F000000C100000011000000260000001700000044000000180000007A00000019000000C4000000220000008400000024000000"),
    (0x73659c, "4883EC28B800020000663BD0731B488B01488B0DF4991C04440FB7CA45888401301C0000E8070000004883C428C3"),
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
    (0x58787c, 129),
    (0x587900, 31),
    (0x735b2c, 42),
    (0x735b58, 46),
    (0x735bcc, 53),
    (0x735c1c, 76),
    (0xafd804, 34),
    (0x1be5980, 23),
    // Claim miss, allocation, load check, list splice, cold rehash path,
    // growth helpers and the lookup repeated after rebuilding the buckets.
    (0xad5748, 225),
    (0xad5950, 29),
    (0xa48620, 54),
    (0xad58a4, 96),
    (0xad584c, 87),
    (0x1afaafc, 47),
    (0x23d6a64, 37),
    (0x23c97b0, 68),
    (0x23d087c, 355),
    (0x581750, 84),
    (0x5817a4, 48),
];
const DIGEST: &str = "BAA2DB42484E04704EA64DBA5EA3ABF2847A5A7A3FF0B53DA906C55C4B3E9EC8";
const PC30101_HELPERS: &[(u32, u32)] = &[
    (0x261908, 184),
    (0x261eb0, 183),
    (0x261fc8, 152),
    (0xe9d49c, 31),
    (0x58132c, 65),
    (0x581370, 52),
    (0x5813c0, 144),
    (0x581450, 31),
    (0x581484, 51),
    (0x5815e8, 48),
    (0x581638, 136),
    (0x5816c0, 31),
    (0x581864, 42),
    (0x5818d4, 55),
    (0x581924, 76),
    (0x5819c4, 64),
    (0x581a0c, 33),
    (0x1ba7e92, 121),
    (0x5878b8, 64),
    (0x5fcb0, 17),
    (0x5fcd8, 27),
    (0x5fcf4, 44),
    (0x5fd20, 17),
    (0xa3074, 17),
    (0xa7fd2c, 43),
    (0xa7fd98, 67),
    (0x864b90, 156),
    (0x1af8e38, 120),
    (0x2378c14, 74),
    (0x2379ba4, 28),
    (0x23d63e0, 64),
    (0x3ef898, 172),
    (0x3efa7c, 136),
    (0x3efb04, 50),
    (0x3efc20, 96),
    (0x3efc80, 31),
    (0x1b7a9ee, 49),
    (0x3efe14, 153),
    (0x3efeb0, 200),
    (0x3f0b50, 273),
    (0x1b7ab1e, 24),
    (0x3f0d44, 64),
    (0x3effd0, 64),
    (0x58790c, 129),
    (0x587990, 31),
    (0x7365cc, 42),
    (0x7365f8, 46),
    (0x73666c, 53),
    (0x7366bc, 76),
    (0xafd9e4, 34),
    (0x1be9caa, 23),
    // Claim miss, allocation, load check, list splice, cold rehash path,
    // growth helpers and the lookup repeated after rebuilding the buckets.
    (0xad5898, 225),
    (0xad5aa0, 29),
    (0xa4a320, 54),
    (0xad59f4, 96),
    (0xad599c, 87),
    (0x1afee0e, 47),
    (0x23da638, 37),
    (0x23cd384, 68),
    (0x23d4450, 355),
    (0x5817e0, 84),
    (0x581834, 48),
];
const PC30101_DIGEST: &str = "3AE649F47B4A5B92FAB3FF2BB11DDC1732F3D16637C97A559E2F3DBD1AB30A96";

struct SitePins {
    windows: &'static [(u64, &'static str)],
    helpers: &'static [(u32, u32)],
    digest: &'static str,
}

fn pins_for(build: PlayerBuild) -> Result<SitePins, RuntimeError> {
    match build {
        PlayerBuild::Pc30002 => Ok(SitePins {
            windows: WINDOWS,
            helpers: HELPERS,
            digest: DIGEST,
        }),
        PlayerBuild::Pc30101 => Ok(SitePins {
            windows: PC30101_WINDOWS,
            helpers: PC30101_HELPERS,
            digest: PC30101_DIGEST,
        }),
        PlayerBuild::Pc202 => Err(invalid("Title writer requires PC 3.0.2.0 or 3.1.1.0")),
    }
}

fn verify_windows(m: &dyn InventoryMemory, build: PlayerBuild) -> Result<(), RuntimeError> {
    let pins = pins_for(build)?;
    let base = checked_pointer(m.module_base())?;
    for &(rva, hex) in pins.windows {
        let bytes = read_bytes(m, base + rva, hex.len() / 2)?;
        if !crate::mutation::native_abi::hex(&bytes).eq_ignore_ascii_case(hex) {
            return Err(invalid("Title writer signature mismatch"));
        }
    }
    Ok(())
}
pub(super) fn verify(m: &dyn InventoryMemory, build: PlayerBuild) -> Result<(), RuntimeError> {
    let pins = pins_for(build)?;
    verify_windows(m, build)?;
    let base = checked_pointer(m.module_base())?;
    let mut hash = Sha256::new();
    for &(rva, len) in pins.helpers {
        hash.update(rva.to_le_bytes());
        hash.update(len.to_le_bytes());
        hash.update(read_bytes(m, base + u64::from(rva), len as usize)?);
    }
    if format!("{:X}", hash.finalize()) != pins.digest {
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
        assert_eq!(WINDOWS.len(), 11);
        assert_eq!(HELPERS.len(), 62);
        let mut ranges = WINDOWS
            .iter()
            .map(|&(rv, s)| (rv, s.len() / 2))
            .collect::<Vec<_>>();
        if let Some(dir) = std::env::var_os("NIOH3_TITLE_SECTIONS") {
            let path = std::path::PathBuf::from(dir);
            let text_path = path.join("Nioh3_v3.0.2.0.text.bin");
            let data_path = path.join("Nioh3_v3.0.2.0.rdata.bin");
            if text_path.is_file() && data_path.is_file() {
                let text = std::fs::read(text_path).unwrap();
                let data = std::fs::read(data_path).unwrap();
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
                verify(&fixture, PlayerBuild::Pc30002).unwrap();
                verify_profile(&fixture, catalog_30002().unwrap()).unwrap();
            } else {
                verify_windows(&fixture, PlayerBuild::Pc30002).unwrap();
            }
        } else {
            // Without private sections still exercise each exact byte comparison.
            verify_windows(&fixture, PlayerBuild::Pc30002).unwrap();
        }
        for (rv, n) in ranges {
            for i in 0..n {
                fixture.flip = Some(rv + i as u64);
                let result = if WINDOWS.iter().any(|(at, s)| *at == rv && i < s.len() / 2) {
                    verify_windows(&fixture, PlayerBuild::Pc30002)
                } else if HELPERS.iter().any(|(at, _)| u64::from(*at) == rv) {
                    verify(&fixture, PlayerBuild::Pc30002)
                } else {
                    verify_profile(&fixture, catalog_30002().unwrap())
                };
                assert!(result.is_err(), "{rv:x}+{i}");
            }
        }
    }

    #[test]
    fn title_dispatch_writer_sites_30101_reject_every_byte_flip() {
        let mut fixture = Fixture {
            blocks: BTreeMap::new(),
            flip: None,
        };
        for &(rva, text) in PC30101_WINDOWS {
            fixture
                .blocks
                .insert(rva, crate::mutation::native_abi::hex_decode(text).unwrap());
        }
        assert_eq!(PC30101_WINDOWS.len(), 11);
        assert_eq!(PC30101_HELPERS.len(), 62);
        let mut ranges = PC30101_WINDOWS
            .iter()
            .map(|&(rv, s)| (rv, s.len() / 2))
            .collect::<Vec<_>>();
        if let Some(dir) = std::env::var_os("NIOH3_TITLE_SECTIONS") {
            let path = std::path::PathBuf::from(dir);
            let text_path = path.join("Nioh3_v3.1.1.0.text.bin");
            let data_path = path.join("Nioh3_v3.1.1.0.rdata.bin");
            if text_path.is_file() && data_path.is_file() {
                let text = std::fs::read(text_path).unwrap();
                let data = std::fs::read(data_path).unwrap();
                for &(rv, len) in PC30101_HELPERS {
                    ranges.push((u64::from(rv), len as usize))
                }
                for site in &catalog_30101().unwrap().sites {
                    ranges.push((site.rva, site.length))
                }
                for &(rv, n) in &ranges {
                    let (bytes, start) = if rv >= 0x3bf5000 {
                        (&data, 0x3bf5000)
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
                verify(&fixture, PlayerBuild::Pc30101).unwrap();
                verify_profile(&fixture, catalog_30101().unwrap()).unwrap();
            } else {
                verify_windows(&fixture, PlayerBuild::Pc30101).unwrap();
            }
        } else {
            verify_windows(&fixture, PlayerBuild::Pc30101).unwrap();
        }
        for (rv, n) in ranges {
            for i in 0..n {
                fixture.flip = Some(rv + i as u64);
                let result = if PC30101_WINDOWS
                    .iter()
                    .any(|(at, s)| *at == rv && i < s.len() / 2)
                {
                    verify_windows(&fixture, PlayerBuild::Pc30101)
                } else if PC30101_HELPERS.iter().any(|(at, _)| u64::from(*at) == rv) {
                    verify(&fixture, PlayerBuild::Pc30101)
                } else {
                    verify_profile(&fixture, catalog_30101().unwrap())
                };
                assert!(result.is_err(), "{rv:x}+{i}");
            }
        }
    }
}
