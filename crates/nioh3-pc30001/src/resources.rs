//! Verified, in-memory views of PC 3.00.01. All ordinals are zero based.
//! Raw slices omit the eight-byte header and any trailing string pool.
//! The old 88-byte bonus and 48-byte special-context layouts are incompatible.
use crate::{
    archive::{Archive, Source},
    catalog::{long, word},
    check, verify_executable, Catalog, Locale, Result, Revision, ScrollMath,
};
pub use nioh3_save::loadout::VerifiedCoreTables;
use nioh3_save::sha256_hex;
use std::{collections::BTreeMap, path::Path};

/// Verify the exact growth data used by the optional 32-bit combat path.
/// This is independent of ordinary catalog, generation and save admission.
pub fn combat_growth(exe: &Path) -> Result<Table<64>> {
    verify_executable(exe)?;
    let archive = Archive::read(exe, Source::Parameters)?;
    let (table, matched) = Table::<64>::read_checked(
        &archive,
        294,
        3534,
        0,
        "78dcfaf0a0b83ddfdd2b4103746898a55be71e53b4bd1801516a69fd46673dfc",
    )?;
    check(matched, "unverified enemy growth data")?;
    Ok(table)
}

pub(crate) fn float(r: &[u8], i: usize) -> f32 {
    f32::from_bits(long(r, i))
}

fn read_count(data: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize)
}

pub struct Table<const W: usize> {
    records: Vec<[u8; W]>,
    suffix: Vec<u8>,
}
impl<const W: usize> Table<W> {
    pub(crate) fn read_checked(
        a: &Archive,
        ordinal: usize,
        count: usize,
        tail: usize,
        sha: &str,
    ) -> Result<(Self, bool)> {
        Self::parse_checked(&a.bytes(ordinal)?, ordinal, count, tail, sha)
    }
    fn read_checked_versioned(
        a: &Archive,
        ordinal: usize,
        count: usize,
        tail: usize,
        shas: &[&str],
    ) -> Result<(Self, Option<usize>)> {
        Self::parse_checked_versioned(&a.bytes(ordinal)?, ordinal, count, tail, shas)
    }
    fn parse_checked(
        data: &[u8],
        ordinal: usize,
        count: usize,
        tail: usize,
        sha: &str,
    ) -> Result<(Self, bool)> {
        let (table, matched) = Self::parse_checked_versioned(data, ordinal, count, tail, &[sha])?;
        Ok((table, matched.is_some()))
    }
    fn parse_checked_versioned(
        data: &[u8],
        ordinal: usize,
        count: usize,
        tail: usize,
        shas: &[&str],
    ) -> Result<(Self, Option<usize>)> {
        const MAGIC: [u8; 4] = [0, 34, 4, 32];
        let end = 8 + count * W;
        let expected = end + tail;
        let observed = read_count(data);
        let digest = sha256_hex(data);
        let expected_sha256 = shas
            .iter()
            .map(|candidate| &candidate[..candidate.len().min(12)])
            .collect::<Vec<_>>()
            .join("|");
        let reasons = [
            (data.len() != expected, "length"),
            (!data.starts_with(&MAGIC), "magic"),
            (observed != Some(count), "count"),
        ]
        .into_iter()
        .filter_map(|(bad, reason)| bad.then_some(reason))
        .collect::<Vec<_>>();
        if !reasons.is_empty() {
            let header = data.iter().take(8).fold(String::new(), |mut s, b| {
                use std::fmt::Write;
                let _ = write!(s, "{b:02x}");
                s
            });
            let implied = observed.filter(|&n| n != 0).and_then(|n| {
                let payload = data.len().checked_sub(8 + tail)?;
                payload.is_multiple_of(n).then_some(payload / n)
            });
            let show =
                |n: Option<usize>| n.map_or_else(|| "unavailable".to_owned(), |v| v.to_string());
            return Err(format!("PC30001_INVALID_DATA: archive 03 member {ordinal} reasons={} expected_length={expected} observed_length={} header_bytes={} header_hex={header} expected_magic=00220420 observed_count={} expected_rows={count} stride={W} tail={tail} implied_stride={} expected_sha256={expected_sha256} actual_sha256={digest:.12}",reasons.join(","),data.len(),data.len().min(8),show(observed),show(implied)));
        }
        let matched = shas.iter().position(|candidate| *candidate == digest);
        Ok((
            Self {
                records: data[8..end].as_chunks::<W>().0.to_vec(),
                suffix: data[end..].to_vec(),
            },
            matched,
        ))
    }
    fn read(
        a: &Archive,
        ordinal: usize,
        count: usize,
        tail: usize,
        sha: &str,
        exact_all: &mut bool,
    ) -> Result<Self> {
        let (table, exact) = Self::read_checked(a, ordinal, count, tail, sha)?;
        *exact_all &= exact;
        Ok(table)
    }
    pub fn rows(&self) -> &[[u8; W]] {
        &self.records
    }
    pub fn raw(&self) -> &[u8] {
        self.records.as_flattened()
    }
    pub fn suffix(&self) -> &[u8] {
        &self.suffix
    }
    pub fn row(&self, index: usize) -> Result<&[u8; W]> {
        self.records
            .get(index)
            .ok_or_else(|| format!("invalid row index {index}"))
    }
    fn index(&self, pos: usize) -> Result<BTreeMap<u16, usize>> {
        let keys: BTreeMap<_, _> = self
            .rows()
            .iter()
            .enumerate()
            .map(|(i, r)| (word(r, pos), i))
            .collect();
        check(keys.len() == self.rows().len(), "duplicate table key")?;
        Ok(keys)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EnemyDatabase {
    Base,
    Alternate,
}
impl EnemyDatabase {
    pub fn from_manager(bd2: u8) -> Result<Self> {
        match bd2 {
            0 => Ok(Self::Base),
            1 => Ok(Self::Alternate),
            _ => Err("unknown enemy database switch".into()),
        }
    }
    pub fn offset(self) -> usize {
        match self {
            Self::Base => 0x38,
            Self::Alternate => 0x40,
        }
    }
}

pub(crate) fn bonus_rows(a: &Archive) -> Result<Table<272>> {
    let (rows, exact) = Table::read_checked(
        a,
        782,
        36,
        0,
        "7ddf61f533393a22f74abcc2ab2239640d3f6394b033f84fbf838ec59f12d4ee",
    )?;
    check(exact, "prestige bonus digest")?;
    Ok(rows)
}
pub struct LoadoutTables {
    skills: BTreeMap<u16, [u8; 196]>,
    bonuses: BTreeMap<u16, [u8; 272]>,
    skill_order: Vec<u16>,
    prestige_order: Vec<u16>,
}
impl LoadoutTables {
    pub fn load(exe: &Path) -> Result<Self> {
        verify_executable(exe)?;
        let a = Archive::read(exe, Source::Parameters)?;
        let (skills, exact) = Table::<196>::read_checked(
            &a,
            351,
            1191,
            0,
            "945eca33a27290b8ad60f937d5092f32a2779603c43dd55137e1c297b8411a10",
        )?;
        check(exact, "skill digest")?;
        let bonuses = bonus_rows(&a)?;
        skills.index(0x18)?;
        bonuses.index(0x80)?;
        let skill_order = skills.records.iter().map(|r| word(r, 0x18)).collect();
        let prestige_order = bonuses.records.iter().map(|r| word(r, 0x80)).collect();
        Ok(Self {
            skills: skills
                .records
                .into_iter()
                .map(|r| (word(&r, 0x18), r))
                .collect(),
            bonuses: bonuses
                .records
                .into_iter()
                .map(|r| (word(&r, 0x80), r))
                .collect(),
            skill_order,
            prestige_order,
        })
    }
    /// Pinned `archive_03.bin` ord `351` (`[P+0x130]`) traversal order for learned skills.
    pub fn skill_order(&self) -> &[u16] {
        &self.skill_order
    }
    /// Pinned `archive_03.bin` ord `782` (`[P+0x7E0]`) traversal order for prestige bonuses.
    pub fn prestige_order(&self) -> &[u16] {
        &self.prestige_order
    }
    /// Conditional reproduction only. Live configuration switches are unavailable.
    pub fn default_skill_count(&self, rows: &[[u16; 3]]) -> Option<u32> {
        rows.iter().try_fold(0, |n, r| {
            let v = self.skills.get(&r[0])?;
            Some(n + u32::from(v[0xb9] & 0xfd == 0 && v[0xad] == 0))
        })
    }
    pub fn prestige_cost(&self, rows: &[[u16; 2]]) -> Option<u32> {
        rows.iter().try_fold(0u32, |n, &[key, level]| {
            let r = self.bonuses.get(&key)?;
            if u32::from(level) > long(r, 0x8c) || level > 30 {
                return None;
            }
            (0..=level).try_fold(n, |sum, i| {
                sum.checked_add(long(r, 0x94 + 4 * usize::from(i)))
            })
        })
    }
}

#[test]
fn loadout_three_locales_and_costs() -> Result<()> {
    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let t = LoadoutTables::load(&exe)?;
    assert_eq!(t.prestige_cost(&[[41768, u16::MAX]]), None);
    for locale in [Locale::Chinese, Locale::English, Locale::Japanese] {
        let c = Catalog::load(&exe, locale)?;
        let names = c.loadout_names(&exe)?;
        assert!(names.guardians.contains_key(&37) && names.guardians.contains_key(&380));
        assert!(c.items[&48491].core && !c.items[&23694].name.is_empty());
        assert!(!names.bonuses.is_empty() && !c.skills.is_empty());
        if locale == Locale::Chinese {
            assert_eq!(names.guardians[&37], "凰");
            assert_eq!(names.bonuses.len(), 36);
        }
    }
    Ok(())
}

pub struct Resources {
    pub item: Table<416>,
    pub authored_rewards: Vec<crate::equipment_rules::AuthoredRewardDescriptor>,
    pub effect: Table<216>,
    pub effect_group: Table<112>,
    pub category: Table<108>,
    pub category_count_multiplier: Table<32>,
    pub level_curve: Table<10>,
    pub rarity_roll: Table<248>,
    pub bonus_curve: Table<84>,
    pub roster_original: Table<24>,
    pub roster_expanded: Table<24>,
    pub enemy_db: Table<924>,
    pub subtype: Table<84>,
    pub aux: Table<8>,
    pub selector_headers: Table<20>,
    pub selector_rows: Table<36>,
    pub positions_original: Table<6>,
    pub positions_expanded: Table<6>,
    pub mission: Table<408>,
    pub hell_skills: Table<32>,
    pub hell_context_630: Table<200>,
    pub stone_table_130: Table<196>,
    pub skill_commands: Table<20>,
    pub tree_directory: Table<36>,
    pub tree_0113: Table<24>,
    pub tree_23a1: Table<24>,
    pub prices: Table<148>,
    pub forge_recipes: Table<96>,
    pub campaign_bonuses: Table<216>,
    pub rarity_weights: Table<32>,
    pub equipment_category: Table<128>,
    pub rank_curve: Table<144>,
    pub conflicts: Table<24>,
    pub terrain_original: Table<12>,
    pub terrain_expanded: Table<12>,
    pub modes_original: Table<32>,
    pub modes_expanded: Table<32>,
    pub rules_original: Table<28>,
    pub rules_expanded: Table<28>,
    pub external_b10: Table<28>,
    pub auxiliary_ad8: Table<44>,
    pub temper_control: Table<36>,
    pub forge_control: Table<48>,
    pub reward_table: Table<108>,
    pub encounter_control: Table<432>,
    pub drop_control: Table<64>,
    pub challenge_control: Table<32>,
    pub reward_control: Table<64>,
    pub elite_control: Table<312>,
    pub optional_index: Table<4>,
    pub optional_multiplier: Table<32>,
    pub prestige_bonuses: Table<272>,
    pub system_params: Table<12>,
    core_tables: Option<VerifiedCoreTables>,
    pub scroll_math: ScrollMath,
    pub exact_tables_match: bool,
    parameter_digest: String,
    item_keys: BTreeMap<u16, usize>,
    effect_keys: BTreeMap<u16, usize>,
    group_keys: BTreeMap<u16, usize>,
    optional_keys: BTreeMap<u32, usize>,
    enemy_keys: BTreeMap<u32, usize>,
    runtime_positions: [Vec<[u8; 6]>; 2],
}

impl Resources {
    /// Scope 2 alone needs rank effects (1094). A missing or unrecognized
    /// member keeps this capability unavailable without disabling Scope 1.
    pub fn verified_core_tables(&self) -> Option<&VerifiedCoreTables> {
        self.core_tables.as_ref()
    }

    /// Identity of the exact parameter archive and companions read for this snapshot.
    pub fn parameter_digest(&self) -> &str {
        &self.parameter_digest
    }

    pub fn load(exe: &Path) -> Result<Self> {
        verify_executable(exe)?;
        let a = Archive::read(exe, Source::Parameters)?;
        Self::materialize(&a)
    }
    /// Include localized archive 17 text and its item/effect joins.
    pub fn localized(exe: &Path, locale: Locale) -> Result<(Self, Catalog)> {
        let catalog = Catalog::load(exe, locale)?;
        let a = Archive::read(exe, Source::Parameters)?;
        Ok((Self::materialize(&a)?, catalog))
    }
    pub(crate) fn read_options(a: &Archive) -> Result<Table<32>> {
        Self::read_options_checked(a).map(|(table, _)| table)
    }
    fn read_options_checked(a: &Archive) -> Result<(Table<32>, bool)> {
        let mut records = Vec::with_capacity(3120);
        let mut exact = true;
        for (ordinal, count, digest) in [
            (
                1449,
                1754,
                "807b553ca702043b6d3650ccab5afe1476431d941d3704e52c6e287c468964f5",
            ),
            (
                616,
                153,
                "831d57a37dd25f43d6553df78070f7c83d7bf01af61a64d0bc21c03baa32f0d3",
            ),
            (
                1336,
                185,
                "d1322cc41fb420b8ef966201280766890dc74e46154ceecefb3d797fab5a1370",
            ),
            (
                934,
                9,
                "04a77637d94a8b8f70f03a96abbcd6d456d09ee88e96d41e9337d6665d97627b",
            ),
            (
                1484,
                27,
                "b60ed886ee6fff233f67d21553ccaec6bffe8551d01a4d59fe1f37277576654d",
            ),
            (
                1022,
                208,
                "25b0cc879a180d52777567c745ed249d67c61b39d7233b236b74e27a3c9e7f8c",
            ),
            (
                1079,
                41,
                "6374486dbb4f8b6a4d0d9194c4722520ccbef46709d13c220583ba46ea042c67",
            ),
            (
                958,
                7,
                "9a05a9a90d01b5835fa9571c510f29ecde51755235a1d10235d7053bf4ba4979",
            ),
            (
                1473,
                736,
                "38658f6f077cf6369c73e5ec360171696bfe8ca47d8c69ed801c65c9aaf4bf33",
            ),
        ] {
            records.extend(Table::<32>::read(a, ordinal, count, 0, digest, &mut exact)?.records);
        }
        let optional_multiplier = Table {
            records,
            suffix: vec![],
        };
        let mut joined = vec![0, 34, 4, 32];
        joined.extend(3120u32.to_le_bytes());
        joined.extend(optional_multiplier.raw());
        exact &= sha256_hex(&joined)
            == "47bc6f8103e9b9dd372602a1de1f916e45a2d73cc942242c745b37c6c5a79338";
        Ok((optional_multiplier, exact))
    }
    fn materialize(a: &Archive) -> Result<Self> {
        let mut exact_tables_match = true;
        // Archive 03 members 282, 901, and 1241 changed data rows (with identical schema)
        // between PC 3.0.1.0/3.0.2.0 (index 0) and PC 3.1.1.0 (index 1).
        // Require all three to match a single pinned release digest set.
        let (item, item_set) = Table::<416>::read_checked_versioned(
            a,
            282,
            3785,
            0,
            &[
                "b2ec71979b9df3bc4914a58d323b29d8b4a4ac0cecf04e5cf54111c3e940d6db",
                "fe0769e66fe9d669a926b3d74d786dacfd4db8fe63610eeec4b46069bdc14be2",
            ],
        )?;
        let authored_rewards = Table::<92>::read(
            a,
            483,
            1107,
            0,
            "30068da04e066a241260ba25f5c290dc08d7a200259ded7926a69761a3574c69",
            &mut exact_tables_match,
        )?
        .rows()
        .iter()
        .map(crate::equipment_rules::AuthoredRewardDescriptor::parse)
        .collect();
        let (effect, effect_set) = Table::<216>::read_checked_versioned(
            a,
            901,
            3997,
            0,
            &[
                "cabf8044667c82aceecb9a6517b2450e1a92077ba97461c592561b518b61661d",
                "544765f51adf92dc2dca0bda2fed4bc6070571301f1cb79e6762c5f1ca9f74ae",
            ],
        )?;
        let effect_group = Table::<112>::read(
            a,
            329,
            1260,
            0,
            "fd453582ac937d6d8adeef85aa334235913a412c9bdd5a19f86c3bdb990035b0",
            &mut exact_tables_match,
        )?;
        let category = Table::<108>::read(
            a,
            307,
            17,
            0,
            "d241b12ad80d134eefd79e497da888b547ca5d1c3913b6230d67eb652bf433d7",
            &mut exact_tables_match,
        )?;
        let category_count_multiplier = Table::<32>::read(
            a,
            1355,
            6,
            0,
            "b2e7fd2aceae4b499cfd4c86c851daa1ef784801ebea108c63619527f95e7ca2",
            &mut exact_tables_match,
        )?;
        let level_curve = Table::<10>::read(
            a,
            918,
            501,
            0,
            "e5e098e176c1f299c8a53b7388c02cf26d02edffaabf1ca366783e13ddac9921",
            &mut exact_tables_match,
        )?;
        let rarity_roll = Table::<248>::read(
            a,
            66,
            6,
            0,
            "30ba98fea0346f11dbc4e10b7cb6f2099b8d940bb5ff2f20665d5365720219b4",
            &mut exact_tables_match,
        )?;
        let bonus_curve = Table::<84>::read(
            a,
            1333,
            682,
            0,
            "daaabef646a30354015981231db473d262e3d14f9ba7de97796479c0f1df994b",
            &mut exact_tables_match,
        )?;
        let roster_original = Table::<24>::read(
            a,
            879,
            487,
            0,
            "68e207253b29c1d4cf458774eaaf6f75cccdbf11e1e24175f539b88aa68d4695",
            &mut exact_tables_match,
        )?;
        let roster_expanded = Table::<24>::read(
            a,
            1383,
            550,
            0,
            "f25a6f6a69f52ee704fe80ac8001480e838c35f535778b6c2d5afac57817f556",
            &mut exact_tables_match,
        )?;
        let enemy_db = Table::<924>::read(
            a,
            1155,
            1163,
            3489,
            "a699888d639c6647c1d1c9d763530e7e001b9ae05e8923a6b06ad32c2a77d918",
            &mut exact_tables_match,
        )?;
        let subtype = Table::<84>::read(
            a,
            216,
            96,
            0,
            "dea0c687e5e3947ce4b636f48bdb2e4bf3a91d372309197ce38e7049f199a4d3",
            &mut exact_tables_match,
        )?;
        let aux = Table::<8>::read(
            a,
            710,
            552,
            0,
            "265f5b5e0fea8f24fe9562a9e75b3506791aaa8410b4af9435945ff02cfc2128",
            &mut exact_tables_match,
        )?;
        let selector_headers = Table::<20>::read(
            a,
            353,
            7,
            0,
            "8b6b5f5bef91426fe62642cd8d1fc10ec279f2ddf85d7474e794b4a83dc46b8b",
            &mut exact_tables_match,
        )?;
        let selector_rows = Table::<36>::read(
            a,
            466,
            367,
            0,
            "9c1d577d504657590efab3094a58dad309d8bac8dc8a81fc6ef62281298f6dd0",
            &mut exact_tables_match,
        )?;
        let positions_original = Table::<6>::read(
            a,
            159,
            160,
            0,
            "b5ffc1fa61a878ecd0c757a7435d5b129548f208fa09afe356d29ebf0e50b11e",
            &mut exact_tables_match,
        )?;
        let positions_expanded = Table::<6>::read(
            a,
            855,
            192,
            0,
            "f3162691f836f5a333d56220842876a8aa104ba143cb464006be9bb71e98a5ac",
            &mut exact_tables_match,
        )?;
        let mission = Table::<408>::read(
            a,
            478,
            161,
            0,
            "5286e46e514cc1bb6658c4500c9a9dba5c290588fa8d189a76819d034a8a31b6",
            &mut exact_tables_match,
        )?;
        let hell_skills = Table::<32>::read(
            a,
            827,
            43,
            0,
            "cffd5d55c65baf7f3e17a1ce25513a66814749c00b6c4e6c9511cc0aa267f382",
            &mut exact_tables_match,
        )?;
        let stone_table_130 = Table::<196>::read(
            a,
            351,
            1191,
            0,
            "945eca33a27290b8ad60f937d5092f32a2779603c43dd55137e1c297b8411a10",
            &mut exact_tables_match,
        )?;
        let skill_commands = Table::<20>::read(
            a,
            1329,
            78,
            0,
            "4f4fcede424f01cd67eb3667fa22da2f78df2ec4fc11d2a2e6bca895085bddaa",
            &mut exact_tables_match,
        )?;
        let tree_directory = Table::<36>::read(
            a,
            565,
            20,
            0,
            "c4e369835b09284614942a7515d12d6544e0c079fd607a89784c143315f85f0c",
            &mut exact_tables_match,
        )?;
        let tree_0113 = Table::<24>::read(
            a,
            418,
            61,
            208,
            "d162b3ba6819b5397cdda0dec76001866fc708e04472094c8b0b9d004c1f6455",
            &mut exact_tables_match,
        )?;
        let tree_23a1 = Table::<24>::read(
            a,
            1076,
            38,
            116,
            "b9164643741ac7332d461f2bcd29dcbaa3bb781b8a3f81efcd5f1e89d7bdc8b0",
            &mut exact_tables_match,
        )?;
        let prices = Table::<148>::read(
            a,
            1359,
            502,
            0,
            "b7ebf538956bfd7cc95e09ee178eea17a24905d352469e22eb470290a9506ed4",
            &mut exact_tables_match,
        )?;
        let (forge_recipes, forge_set) = Table::<96>::read_checked_versioned(
            a,
            1241,
            1063,
            0,
            &[
                "a8b870c5be014fe1db1486dcdd8e333ad40f781d597bce88fe156898ae13d518",
                "87e1ffbdde3337be7ac38612faf60c8f7dde777953849fb183bb0b62295dd5f7",
            ],
        )?;
        exact_tables_match &= matches!((item_set, effect_set, forge_set), (Some(a), Some(b), Some(c)) if a == b && b == c);
        let campaign_bonuses = Table::<216>::read(
            a,
            720,
            42,
            0,
            "bfbb5221063889001c82893d1902eefeb8dda1823fac2e18fab4ad093530e8b5",
            &mut exact_tables_match,
        )?;
        let rarity_weights = Table::<32>::read(
            a,
            939,
            16,
            0,
            "8c3013ed1e004dee518f3863b68c3437519a00396d254fe6f724151b8d185af1",
            &mut exact_tables_match,
        )?;
        let equipment_category = Table::<128>::read(
            a,
            1178,
            23,
            177,
            "9ba81176ad131c03cfe441bad8ed72943e0620843ba0e1f918cef6a69568014a",
            &mut exact_tables_match,
        )?;
        let rank_curve = Table::<144>::read(
            a,
            1346,
            43,
            0,
            "bbaa9d4401666adac679aeaae2202d84382749e76682892165943cb67f8b2b1b",
            &mut exact_tables_match,
        )?;
        let conflicts = Table::<24>::read(
            a,
            692,
            36,
            0,
            "3731bd848f08023795cb3823daa90e51899a9454303ec3016aee7a130768c276",
            &mut exact_tables_match,
        )?;
        let terrain_original = Table::<12>::read(
            a,
            652,
            20,
            0,
            "d8c2bfe251923e21a7d38efcbfc07f81df15571aaaa9c520e5fcff6081cfa5cc",
            &mut exact_tables_match,
        )?;
        let terrain_expanded = Table::<12>::read(
            a,
            1180,
            24,
            0,
            "ad24da40b718500b1a7ade4c3e20d5241159781039cd7f777adc077a808c13aa",
            &mut exact_tables_match,
        )?;
        let modes_original = Table::<32>::read(
            a,
            942,
            7,
            0,
            "faf214f05f819d0bd0c3b481a3ed38cf98b956f43f4235ba7e46b12c9ff1408e",
            &mut exact_tables_match,
        )?;
        let modes_expanded = Table::<32>::read(
            a,
            888,
            7,
            0,
            "faf214f05f819d0bd0c3b481a3ed38cf98b956f43f4235ba7e46b12c9ff1408e",
            &mut exact_tables_match,
        )?;
        let rules_original = Table::<28>::read(
            a,
            1330,
            301,
            0,
            "4035cec40e5949bb4e2408fd585e30e8a78f43a12132f198169986482e7cf3de",
            &mut exact_tables_match,
        )?;
        let rules_expanded = Table::<28>::read(
            a,
            220,
            367,
            0,
            "b3a78f5b413adfad182608f6e54d4e78777802dfaeac225500f487aeafc7048d",
            &mut exact_tables_match,
        )?;
        let external_b10 = Table::<28>::read(
            a,
            1028,
            551,
            0,
            "545781932af625577b8dd289c312d9601a4e527ae334072e9114ca491cae0b1e",
            &mut exact_tables_match,
        )?;
        let auxiliary_ad8 = Table::<44>::read(
            a,
            271,
            24,
            0,
            "e4007baed609d64332fa26e5d01882986d32bfb2d0841bb46cc2d1d563db83e3",
            &mut exact_tables_match,
        )?;
        let temper_control = Table::<36>::read(
            a,
            818,
            7,
            0,
            "e663a2317e1701d1b7e538a71d45b44666b289bcbcf44f0e63bba7c1ed8e857f",
            &mut exact_tables_match,
        )?;
        let forge_control = Table::<48>::read(
            a,
            457,
            100,
            0,
            "23d485836ad6f5502817d239dd9f79760e663a553550e1f216eb8bdfef6fdf7c",
            &mut exact_tables_match,
        )?;
        let reward_table = Table::<108>::read(
            a,
            1347,
            1757,
            0,
            "6514b350f9fb1df81b3cb96c4938d9b4237b2392e685417f5404df39ebdb5dbe",
            &mut exact_tables_match,
        )?;
        let encounter_control = Table::<432>::read(
            a,
            211,
            592,
            0,
            "557ca5461881d539bf6e21e1b1e177937fe43d499cfb8f16ddba5dfaf15c0478",
            &mut exact_tables_match,
        )?;
        let drop_control = Table::<64>::read(
            a,
            442,
            475,
            0,
            "ceba4edc5b93c485dc12ef8c64adb70f0a00026b537001c87b9c8ecdb2e51dd3",
            &mut exact_tables_match,
        )?;
        let challenge_control = Table::<32>::read(
            a,
            455,
            1000,
            0,
            "7ed48801a3c32580802c244b2a530783a9cb91d676de03882aacaacf005ce643",
            &mut exact_tables_match,
        )?;
        let reward_control = Table::<64>::read(
            a,
            294,
            3534,
            0,
            "78dcfaf0a0b83ddfdd2b4103746898a55be71e53b4bd1801516a69fd46673dfc",
            &mut exact_tables_match,
        )?;
        let elite_control = Table::<312>::read(
            a,
            1204,
            150,
            4560,
            "66c6284731086f9c2e5c0b82af381144dfc07eb6c515230b17de4ec24b392e94",
            &mut exact_tables_match,
        )?;
        let optional_index = Table::<4>::read(
            a,
            13,
            9,
            0,
            "80ea67be4f75839b649c43cce2690d05dd2e367368b24141e11f85e9d636aa2f",
            &mut exact_tables_match,
        )?;
        let (optional_multiplier, exact_options) = Self::read_options_checked(a)?;
        exact_tables_match &= exact_options;
        let prestige_bonuses = Table::<272>::read(
            a,
            782,
            36,
            0,
            "7ddf61f533393a22f74abcc2ab2239640d3f6394b033f84fbf838ec59f12d4ee",
            &mut exact_tables_match,
        )?;
        prestige_bonuses.index(0x80)?;
        let system_params = Table::<12>::read(
            a,
            228,
            570,
            0,
            "110b33f9a13298b4d7f8c64efc18b4fc1894633bef3d086232904bb41cadf6b4",
            &mut exact_tables_match,
        )?;
        let mut bonus_curve = bonus_curve;
        bonus_curve
            .records
            .sort_by_key(|r| (word(r, 80), long(r, 4) as i32));
        exact_tables_match &= sha256_hex(bonus_curve.raw())
            == "57fefb955ee54b34ed073c1ce1bbb5b6fefff08a2b386180b80a51771183a917";
        let optional_keys: BTreeMap<_, _> = optional_multiplier
            .rows()
            .iter()
            .enumerate()
            .map(|(i, r)| (long(r, 20), i))
            .collect();
        let enemy_keys: BTreeMap<_, _> = enemy_db
            .rows()
            .iter()
            .enumerate()
            .map(|(i, r)| (long(r, 100), i))
            .collect();
        check(
            optional_keys.len() == 3120 && enemy_keys.len() == 1163,
            "duplicate parameter key",
        )?;
        let mut runtime_positions = [
            positions_original.records.clone(),
            positions_expanded.records.clone(),
        ];
        for v in &mut runtime_positions {
            v.sort_by_key(|r| (r[2], r[3]));
        }
        let scroll_math = ScrollMath::from_options(a, &optional_multiplier)?;
        let core_tables = Table::<148>::read_checked(
            a,
            1094,
            1191,
            0,
            "04873f8c9e1fa0b50b8af08fae7b8231f5e1e27e92a65e1309739435ff780baa",
        )
        .ok()
        .filter(|(_, exact)| *exact)
        .and_then(|(ranks, _)| {
            VerifiedCoreTables::from_installed_rows(
                item.rows(),
                subtype.rows(),
                system_params.rows(),
                rarity_roll.rows(),
                stone_table_130.rows(),
                ranks.rows(),
            )
            .ok()
        });
        let out = Self {
            core_tables,
            authored_rewards,
            item_keys: item.index(338)?,
            effect_keys: effect.index(0)?,
            group_keys: effect_group.index(12)?,
            enemy_keys,
            optional_keys,
            runtime_positions,
            optional_multiplier,
            prestige_bonuses,
            system_params,
            scroll_math,
            item,
            effect,
            effect_group,
            category,
            category_count_multiplier,
            level_curve,
            rarity_roll,
            bonus_curve,
            roster_original,
            roster_expanded,
            enemy_db,
            subtype,
            aux,
            selector_headers,
            selector_rows,
            positions_original,
            positions_expanded,
            mission,
            hell_skills,
            hell_context_630: Table::read(
                a,
                1119,
                67,
                0,
                "9c4171a3458df73ee847b5c2b27d9ad74869d9dfa3a2e04d6ae9a075af3c50f7",
                &mut exact_tables_match,
            )?,
            exact_tables_match,
            parameter_digest: a.digest.clone(),
            stone_table_130,
            skill_commands,
            tree_directory,
            tree_0113,
            tree_23a1,
            prices,
            forge_recipes,
            campaign_bonuses,
            rarity_weights,
            equipment_category,
            rank_curve,
            conflicts,
            terrain_original,
            terrain_expanded,
            modes_original,
            modes_expanded,
            rules_original,
            rules_expanded,
            external_b10,
            auxiliary_ad8,
            temper_control,
            forge_control,
            reward_table,
            encounter_control,
            drop_control,
            challenge_control,
            reward_control,
            elite_control,
            optional_index,
        };
        check(
            out.temper_items().count() == 1721 && out.core_items().count() == 96,
            "equipment populations",
        )?;
        check(
            out.param(0x98fe)? == 10.0 && out.restricted_skills()?.len() == 50,
            "equipment bindings",
        )?;
        for (g, cap) in crate::equipment_rules::FAMILIARITY_CAPS.iter().enumerate() {
            check(
                out.bonus_value(0x6c67, 0, g as u16)? as u32 * 100 == *cap,
                "familiarity cap",
            )?;
        }
        check(
            out.mission
                .rows()
                .iter()
                .enumerate()
                .all(|(i, r)| (long(r, 64) & 0x0400_0000 != 0) == (147..=157).contains(&i)),
            "mission flags",
        )?;
        check(
            (0..8)
                .map(|slot| out.soul_core_magic_threshold(slot))
                .collect::<Vec<_>>()
                == vec![
                    Some(0),
                    Some(0),
                    Some(5),
                    Some(7),
                    Some(10),
                    Some(15),
                    Some(25),
                    Some(40),
                ],
            "soul core magic thresholds",
        )?;
        Ok(out)
    }
    /// Pinned `archive_03.bin` ord `351` (`[P+0x130]`) traversal order for learned skills.
    pub fn skill_key_order(&self) -> Vec<u16> {
        self.stone_table_130
            .rows()
            .iter()
            .map(|r| word(r, 0x18))
            .collect()
    }
    /// Exact mirror of PC 3.0.2.0 / 3.1.1.0 `0x2415E50 -> 0x31AAF8`: computes the
    /// deterministic `0xBAD30588` (`5888 x u16`) slot indices bound for each skill
    /// in `ord 351` (`[P+0x130]`) using `ord 1329` (`[P+0x5A0]`).
    pub fn hell_skill_binding_map(&self) -> BTreeMap<u16, Vec<u16>> {
        let mut cmd_all_stances: BTreeMap<u16, bool> = BTreeMap::new();
        for row in self.skill_commands.rows() {
            let cmd_id = long(row, 0x10);
            if let Ok(key) = u16::try_from(cmd_id) {
                cmd_all_stances.insert(key, row[0x0c] & 1 != 0);
            }
        }
        let mut out: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
        for row in self.stone_table_130.rows() {
            let skill_id = word(row, 0x18);
            let cmd_id = word(row, 0x2c);
            let weapon_type = row[0xac] as i8;
            if skill_id == 0 || cmd_id == 0 || cmd_id >= 0x40 || !(0..=0x16).contains(&weapon_type)
            {
                continue;
            }
            let Some(&all_stances) = cmd_all_stances.get(&cmd_id) else {
                continue;
            };
            let stances: Vec<u16> = (0..4u16)
                .filter(|&s| row[0xba + usize::from(s)] != 0)
                .collect();
            if stances.is_empty() {
                continue;
            }
            let base = (((weapon_type as u16) << 6) + cmd_id) * 4;
            let indices: Vec<u16> = if all_stances {
                (0..4u16).map(|s| base + s).collect()
            } else {
                stances.into_iter().map(|s| base + s).collect()
            };
            out.insert(skill_id, indices);
        }
        out
    }
    /// Pinned `archive_03.bin` ord `782` (`[P+0x7E0]`) traversal order for prestige bonuses.
    pub fn prestige_key_order(&self) -> Vec<u16> {
        self.prestige_bonuses
            .rows()
            .iter()
            .map(|r| word(r, 0x80))
            .collect()
    }
    /// Exact mirror of PC 3.0.2.0 `0x720E04`: Yang slots `0..=1` require Magic `0`,
    /// Yin slots `2..=7` read const param `0xA865` from `[P+0x720]` (`archive_03` ord `228`).
    pub fn soul_core_magic_threshold(&self, core_slot: usize) -> Option<u32> {
        match core_slot {
            0 | 1 => Some(0),
            2..=7 => {
                let target = core_slot as u32;
                let row = self
                    .system_params
                    .rows()
                    .iter()
                    .find(|r| long(*r, 8) == 0xa865 && long(*r, 0) == target)?;
                let value = float(row, 4);
                (value.is_finite() && value >= 0.0).then_some(value as u32)
            }
            _ => None,
        }
    }
    /// Exact mirror of PC 3.0.2.0 `0x316B1C`: checks that `item_id` is a valid
    /// Soul Core item linked to the Soul Core subtype table (`ord 216`).
    pub fn valid_soul_core(&self, item_id: u16) -> bool {
        let Some(row) = self.core_items().find(|r| word(*r, 338) == item_id) else {
            return false;
        };
        let yokai = word(row, 384);
        self.subtype.rows().iter().any(|sub| word(sub, 12) == yokai)
    }
    /// Exact mirror of PC 3.0.2.0 `0x346A18` + `0x346A88` + `0x6B34C0` + `0x316B1C`
    /// for all 30 loadout positions (`0..11` Samurai, `11..22` Ninja, `22..30` Soul Cores).
    pub fn item_fits_slot_and_style(&self, item_id: u16, position: usize) -> bool {
        if position >= 30 {
            return false;
        }
        if matches!(position, 10 | 21) {
            return self.item(item_id).is_ok_and(|row| row[0x182] == 0x12)
                && nioh3_save::UserLayout::Pc30001
                    .difficulty(item_id)
                    .is_some();
        }
        if position >= 22 {
            return self.valid_soul_core(item_id);
        }
        let Ok(item) = self.item(item_id) else {
            return false;
        };
        // 0x6B34C0: style 0 (Samurai) requires bit 11 (0x800), style 1 (Ninja) requires bit 12 (0x1000).
        let style_bit = if position < 11 { 0x800u32 } else { 0x1000u32 };
        if long(item, 0xb0) & style_bit == 0 {
            return false;
        }
        // 0x346A18 + 0x346A88 slot type mapping.
        match position % 11 {
            0 | 1 => item[0x182] == 1 && long(item, 0x58) != 0,
            2 => item[0x182] == 2 && long(item, 0x5c) != 0,
            3 => item[0x182] == 3 && long(item, 0x60) == 0xdf9,
            4 => item[0x182] == 3 && long(item, 0x60) == 0x2b2f,
            5 => item[0x182] == 3 && long(item, 0x60) == 0x7b7,
            6 => item[0x182] == 3 && long(item, 0x60) == 0x403b,
            7 => item[0x182] == 3 && long(item, 0x60) == 0x9a9,
            8 | 9 => item[0x182] == 3 && long(item, 0x60) == 0x2d32,
            _ => false,
        }
    }
    pub fn item(&self, id: u16) -> Result<&[u8; 416]> {
        self.item
            .row(*self.item_keys.get(&id).ok_or("missing item")?)
    }
    pub fn effect(&self, id: u16) -> Result<&[u8; 216]> {
        self.effect.row(self.effect_index(id)?)
    }
    pub fn effect_index(&self, id: u16) -> Result<usize> {
        self.effect_keys
            .get(&id)
            .copied()
            .ok_or("missing effect".into())
    }
    pub fn group(&self, id: u16) -> Result<&[u8; 112]> {
        self.effect_group
            .row(*self.group_keys.get(&id).ok_or("missing group")?)
    }
    pub fn option_index(&self, key: u32) -> Result<usize> {
        self.optional_keys
            .get(&key)
            .copied()
            .ok_or("missing option".into())
    }
    pub fn param(&self, key: u32) -> Result<f32> {
        let r = self.optional_multiplier.row(self.option_index(key)?)?;
        Ok((long(r, 16) as i32) as f32 * float(r, 24))
    }
    pub fn rarity(&self, grade: u8) -> Result<&[u8; 248]> {
        self.rarity_roll.row(grade.into())
    }
    pub fn roster(&self, rev: Revision) -> &[[u8; 24]] {
        match rev {
            Revision::Original => self.roster_original.rows(),
            Revision::Expanded => self.roster_expanded.rows(),
        }
    }
    pub fn positions(&self, rev: Revision) -> &[[u8; 6]] {
        match rev {
            Revision::Original => &self.runtime_positions[0],
            Revision::Expanded => &self.runtime_positions[1],
        }
    }
    /// Both registrations resolve to ordinal 1155 on this exact build.
    pub fn enemies(&self, db: EnemyDatabase) -> &Table<924> {
        match db {
            EnemyDatabase::Base | EnemyDatabase::Alternate => &self.enemy_db,
        }
    }
    pub fn enemy(&self, db: EnemyDatabase, id: u32) -> Option<&[u8; 924]> {
        self.enemies(db).rows().get(*self.enemy_keys.get(&id)?)
    }
    pub fn temper_items(&self) -> impl Iterator<Item = &[u8; 416]> {
        self.item.rows().iter().filter(|r| matches!(r[386], 1..=3))
    }
    pub fn core_items(&self) -> impl Iterator<Item = &[u8; 416]> {
        self.item.rows().iter().filter(|r| {
            let key = word(*r, 384);
            r[386] == 9 && key != 0 && (key != 0x46da || word(*r, 338) == 0x8443)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_installation_when_available() -> Result<()> {
        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let r = Resources::load(exe)?;
        assert!(r.exact_tables_match);
        assert_eq!(r.equipment_mask(None, 255)?, 1);
        assert_eq!(r.equipment_mask(Some(147), 20)?, 2);
        assert_eq!(r.equipment_mask(Some(157), 21)?, 4);
        assert!(r.equipment_mask(Some(161), 0).is_err());
        assert_eq!(r.soul_cores()?.len(), 96);
        assert_eq!(r.recipes().count(), 1063);
        assert_eq!(r.positions(Revision::Expanded).len(), 192);
        assert_eq!(r.scale(5, 200), 0);
        assert_eq!(r.scale(0, 501), 0);
        assert!(r
            .scroll_math
            .select(Revision::Original, 5, 11, &[])
            .is_err());
        assert_eq!(
            r.scroll_math
                .native_select(Revision::Original, 5, 11, &[])?
                .keys,
            [0; 3]
        );
        assert_eq!(
            r.enemies(EnemyDatabase::from_manager(1)?).raw(),
            r.enemies(EnemyDatabase::Base).raw()
        );
        for (g, capacity) in [(3, 4), (4, 6), (5, 7)] {
            assert!(r.painting_eligible(g, capacity - 1));
            assert!(!r.painting_eligible(g, capacity));
        }
        assert!(!r.painting_eligible(6, 0));
        assert_eq!(r.skill_key_order().len(), 1191);
        assert_eq!(r.prestige_key_order().len(), 36);
        assert!(r.valid_soul_core(48491));
        assert!(!r.valid_soul_core(0xe604));
        assert!(r.item_fits_slot_and_style(48491, 22));
        assert!(r.item_fits_slot_and_style(0xe604, 10));
        assert!(r.item_fits_slot_and_style(0xe604, 21));
        assert!(!r.item_fits_slot_and_style(0xe604, 0));
        // Verify style bit enforcement (0x800 Samurai vs 0x1000 Ninja).
        let samurai_only = r
            .item
            .rows()
            .iter()
            .find(|row| {
                row[0x182] == 1 && long(*row, 0x58) != 0 && long(*row, 0xb0) & 0x1800 == 0x800
            })
            .map(|row| word(row, 338))
            .ok_or("samurai weapon")?;
        let ninja_only = r
            .item
            .rows()
            .iter()
            .find(|row| {
                row[0x182] == 1 && long(*row, 0x58) != 0 && long(*row, 0xb0) & 0x1800 == 0x1000
            })
            .map(|row| word(row, 338))
            .ok_or("ninja weapon")?;
        assert!(r.item_fits_slot_and_style(samurai_only, 0));
        assert!(!r.item_fits_slot_and_style(samurai_only, 11));
        assert!(r.item_fits_slot_and_style(ninja_only, 11));
        assert!(!r.item_fits_slot_and_style(ninja_only, 0));
        Ok(())
    }
    #[test]
    fn checked_table_reports_only_bounded_header_and_preserves_body_drift() -> Result<()> {
        let reference = [0, 34, 4, 32, 2, 0, 0, 0, 1, 2, 3, 4, 0xab];
        let sha = sha256_hex(&reference);
        let parse = |data: &[u8]| Table::<2>::parse_checked(data, 351, 2, 1, &sha);
        let failure = |data: &[u8], reason: &str| -> Result<String> {
            let err = parse(data).err().ok_or("expected structural rejection")?;
            assert!(
                err.starts_with(&format!(
                    "PC30001_INVALID_DATA: archive 03 member 351 reasons={reason} "
                )),
                "{err}"
            );
            assert!(err.contains(&format!("header_bytes={} ", data.len().min(8))));
            assert!(err.contains(&format!("expected_sha256={} ", &sha[..12])));
            assert!(err.ends_with(&sha256_hex(data)[..12]));
            assert!(err.len() < 350);
            Ok(err)
        };
        for len in 0..8 {
            let error = failure(
                &reference[..len],
                if len < 4 {
                    "length,magic,count"
                } else {
                    "length,count"
                },
            )?;
            assert!(error.contains("observed_count=unavailable"));
        }
        assert!(parse(&reference)?.1);
        let mut body = reference;
        body[8] ^= 1;
        assert!(!parse(&body)?.1);
        failure(&reference[..12], "length")?;
        let mut long = reference.to_vec();
        long.push(0);
        assert!(failure(&long, "length")?.contains("implied_stride=unavailable"));
        let mut bad = reference;
        bad[0] = 1;
        assert!(failure(&bad, "magic")?.contains("implied_stride=2"));
        for count in [0u32, 1, u32::MAX] {
            bad = reference;
            bad[4..8].copy_from_slice(&count.to_le_bytes());
            failure(&bad, "count")?;
            bad[0] = 1;
            failure(&bad[..12], "length,magic,count")?;
        }
        let alt_sha = "1111111111112222222222223333333333334444444444445555555555556666";
        let multi_err =
            Table::<2>::parse_checked_versioned(&reference[..12], 282, 2, 1, &[&sha, alt_sha])
                .err()
                .ok_or("expected multi-version structural rejection")?;
        assert!(
            multi_err.contains(&format!(
                "expected_sha256={}|{} ",
                &sha[..12],
                &alt_sha[..12]
            )),
            "{multi_err}"
        );
        Ok(())
    }

    #[test]
    fn invalid_switch_and_ambiguous_keys() {
        assert!(EnemyDatabase::from_manager(2).is_err());
        let table = Table {
            records: vec![[1, 0], [1, 0]],
            suffix: vec![],
        };
        assert!(table.index(0).is_err());
        assert!(table.row(2).is_err());
    }
}
