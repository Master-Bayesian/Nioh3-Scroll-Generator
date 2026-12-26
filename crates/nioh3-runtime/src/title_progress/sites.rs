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

// Supplemental miss and rehash windows. In particular, the original
// 64-byte link helper stays part of the ordinary writer's identity.
type DefeatPin = (u64, usize, &'static str);
#[rustfmt::skip]
const PC30002_ABSENT: &[DefeatPin; 21] = &[
    (0x862fb4, 48, "ba4fdf4074eb31ca3f7e99b5c8cb51441733031c6f0ec31bef4670d74cbd15a9"), // D01
    (0x23c665c, 38, "4ea1700f4d65accba71df4a5f69fa7ad8cb217604207929acf045839e44127a7"), // D02
    (0x23c1a60, 29, "de7b632d9aea9981d83352a8d5ae7359d4bc97661c42e46d4b9695e54c9a0935"), // D03
    (0x23e51d4, 54, "dec45ca7ae4402a0c627b1301b5eccf9cf4c6b74c9f951a86bec14f97ad957f0"), // D04
    (0xa48ca4, 21, "01e2602fa1ae5017ec02dab7199f22936ae0b8a53d6b437e0ee0ef44dddfb9f8"), // D05
    (0x23c72cc, 96, "c50637fb8e7b900914fd49ef7a03f9bee924ad6ed5b4f27c45ad549b1f6df28c"), // D06
    (0x23d280c, 79, "549613ad96d82cf8469c1499e541925a483f0b80c5cffaa45c34d20846c4bbad"), // D07
    (0x23d61a4, 37, "ab26ad1b332ad375b2009eee0c37ffab8b34a6765eeba1ecc93713c076a2726d"), // V01
    (0x23c88d0, 68, "50da0edb2b058923e26995113a2e24ecec7c90821f5f540a80926c205c988302"), // V02
    (0x23d4384, 99, "6c3f8a8c9ed73abecbdcc95695fa3ee6971a5b5e4fa8413e06fc826ff81bc7b7"), // V03
    (0x1abef44, 135, "cb016a352cdcc0e669cda5996dbf6ee7c35dca6af5c8a7561c9d16a3302448a9"), // V04
    (0x23cb958, 355, "9567944c2b924f591ad97473516bcd384cf0f765d5801f2e10b80c641c7e8f24"), // V05
    (0x23c29ec, 137, "260b11b18f01992b634456304b311d3ed6e01fa4b3e9e5a73b4a378ff7cbba79"), // V06
    (0x23e61e0, 65, "4b4526edcdef73630007538b2dccee86f256cb529516ef35722668a2c8a431c4"), // V07
    (0x23f2828, 32, "c9764a694f27c0090faba0f3c55a2abcbc01b2d386c8b7dc50518c5b816069bf"), // V08
    (0x23a9c84, 18, "b855923e59101fb94688dcc5bdcfd435bf38027c100783f15b733edf9cc5e5ea"), // V09
    (0x23a2ba8, 110, "ef84861a8186eabd33fecb7a38191fd2ad9e40b144f5d0746d16536dfc620948"), // V10
    (0x862f4c, 78, "d7610cc477774fe8077507957b139a35ab6f182e0f2529f4abf3bb5b8e82613e"), // V11
    (0x1c0cd84, 13, "404811dd5309c16f8ab971224fc87de033e357b87878669a42e0adad8403cf3f"), // V12
    (0x3ef617c, 4, "e00e5eb9444182f352323374ef4e08ebcb784725fdd4fd612d7730540b3e0c8c"), // V13
    (0x3ef6708, 4, "b894454077582b5d5aad1f58872264afc2ddb8d95683fb8c005e3f98c2aa26f8"), // V14
];
#[rustfmt::skip]
const PC30101_ABSENT: &[DefeatPin; 21] = &[
    (0x864c94, 48, "ba4fdf4074eb31ca3f7e99b5c8cb51441733031c6f0ec31bef4670d74cbd15a9"), // D01
    (0x23ca230, 38, "823e2d18c59b544a808aab5d59947297f551d6f6f4f0e080b4175ae2c87961ce"), // D02
    (0x23c5634, 29, "22f65a086263d566ecd82ee663638fd0f4266ed145fdb22e7884c88541087448"), // D03
    (0x23e8dd0, 54, "d48807a318785b522d5a1cb90879960580d3baab3fd1d1612e3a07278b0bca52"), // D04
    (0xa4a9a4, 21, "1df4277816520267dd22f55f66551799e9d63ee308223779b1e9af01d190d0a2"), // D05
    (0x23caea0, 96, "c50637fb8e7b900914fd49ef7a03f9bee924ad6ed5b4f27c45ad549b1f6df28c"), // D06
    (0x23d63e0, 79, "549613ad96d82cf8469c1499e541925a483f0b80c5cffaa45c34d20846c4bbad"), // D07
    (0x23d9d78, 37, "ab26ad1b332ad375b2009eee0c37ffab8b34a6765eeba1ecc93713c076a2726d"), // V01
    (0x23cc4a4, 68, "50da0edb2b058923e26995113a2e24ecec7c90821f5f540a80926c205c988302"), // V02
    (0x23d7f58, 99, "2e9a904aedfea5c4808515fe2a198e010b3abb114fbd352c0165100e25f8928b"), // V03
    (0x1ac3204, 135, "d888f067635c9b1f5ee33fc0c61e4a7dc21afed37be992f7f663396dcf9c19a6"), // V04
    (0x23cf52c, 355, "292d055651fe818527151390dd447e564ff7fcfc2c070dfd8fe457cf5cecc89c"), // V05
    (0x23c65c0, 137, "6b4582409af5c059ab17b3ca875adaf34748ab7fb329870406a10909c6ab6f0f"), // V06
    (0x23e9ddc, 65, "8fa13d05d65475469a96d06f49e0afd5f6c08945c5d3e5a11a0c3911d8d5cd1a"), // V07
    (0x23f6428, 32, "3419762ea848383b49dec9ea076f7ed9ffcb433977d7d41a2746bc09526dade7"), // V08
    (0x23ad848, 18, "b855923e59101fb94688dcc5bdcfd435bf38027c100783f15b733edf9cc5e5ea"), // V09
    (0x23a676c, 110, "ef84861a8186eabd33fecb7a38191fd2ad9e40b144f5d0746d16536dfc620948"), // V10
    (0x864c2c, 78, "f8dad8bc6da1c33df479873e3d8e6ee783af94d89b3d58e6f1d0da23881435c7"), // V11
    (0x1c11204, 13, "4b47d33760eb0d688c1f97465b6fb9a941400a2be14107ad7fcda3c47f16db95"), // V12
    (0x3efb19c, 4, "e00e5eb9444182f352323374ef4e08ebcb784725fdd4fd612d7730540b3e0c8c"), // V13
    (0x3efb728, 4, "b894454077582b5d5aad1f58872264afc2ddb8d95683fb8c005e3f98c2aa26f8"), // V14
];

fn absent_pins(build: PlayerBuild) -> Result<&'static [DefeatPin; 21], RuntimeError> {
    match build {
        PlayerBuild::Pc30002 => Ok(PC30002_ABSENT),
        PlayerBuild::Pc30101 => Ok(PC30101_ABSENT),
        PlayerBuild::Pc202 => Err(invalid("Unsupported defeat insertion build")),
    }
}

pub(super) fn verify_absent_defeat_sites(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<(), RuntimeError> {
    let base = checked_pointer(m.module_base())?;
    for &(rva, len, expected) in absent_pins(build)? {
        let bytes = read_bytes(m, checked_add(base, rva, "defeat site")?, len)?;
        if format!("{:x}", Sha256::digest(bytes)) != expected {
            return Err(invalid("Defeat insertion signature mismatch"));
        }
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

    #[test]
    fn insertion_pins_cover_link_tail_and_constants_without_expanding_ordinary_routes() {
        assert!(absent_pins(PlayerBuild::Pc202).is_err());
        for (build, version, data_start) in [
            (PlayerBuild::Pc30002, "3.0.2.0", 0x3bf0000),
            (PlayerBuild::Pc30101, "3.1.1.0", 0x3bf5000),
        ] {
            let pins = absent_pins(build).unwrap();
            assert_eq!(pins[..7].iter().map(|p| p.1).sum::<usize>(), 365);
            assert_eq!(pins[7..].iter().map(|p| p.1).sum::<usize>(), 1155);
            assert_eq!(pins[6].1, 79);
            assert!(pins[19..].iter().all(|p| p.0 >= data_start && p.1 == 4));
            let mut fixture = Fixture {
                blocks: BTreeMap::new(),
                flip: None,
            };
            assert!(verify_absent_defeat_sites(&fixture, build).is_err());
            let Some(dir) = std::env::var_os("NIOH3_TITLE_SECTIONS") else {
                continue;
            };
            let path = std::path::PathBuf::from(dir);
            let file = |name: &str| path.join(format!("Nioh3_v{version}.{name}.bin"));
            if !file("text").is_file() || !file("rdata").is_file() {
                continue;
            }
            let text = std::fs::read(file("text")).unwrap();
            let data = std::fs::read(file("rdata")).unwrap();
            let basic = pins_for(build).unwrap();
            let profile = catalog_for_build(build).unwrap();
            for (rva, len) in pins
                .iter()
                .map(|&(a, n, _)| (a, n))
                .chain(basic.windows.iter().map(|&(a, s)| (a, s.len() / 2)))
                .chain(
                    basic
                        .helpers
                        .iter()
                        .map(|&(a, n)| (u64::from(a), n as usize)),
                )
                .chain(profile.sites.iter().map(|s| (s.rva, s.length)))
            {
                let (section, start) = if rva >= data_start {
                    (&data, data_start)
                } else {
                    (&text, 4096)
                };
                let i = (rva - start) as usize;
                let entry = fixture.blocks.entry(rva).or_default();
                if entry.len() < len {
                    *entry = section[i..i + len].to_vec();
                }
            }
            verify_absent_defeat_sites(&fixture, build).unwrap();
            for &(at, n, _) in pins {
                for byte in 0..n {
                    fixture.flip = Some(at + byte as u64);
                    assert!(
                        verify_absent_defeat_sites(&fixture, build).is_err(),
                        "{version} {at:x}+{byte}"
                    );
                    if at == pins[6].0 && byte >= 64 {
                        verify(&fixture, build).unwrap();
                        verify_profile(&fixture, profile).unwrap();
                    }
                }
            }
        }
    }
}
