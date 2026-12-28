//! Join by typed native identifiers. Do not rely on row order or copy data
//! from an older version when the game supplied an empty string.
use crate::archive::{read32, Archive, Source};
use crate::{check, verify_executable, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Locale {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en-US")]
    English,
    #[serde(rename = "ja-JP")]
    Japanese,
}
impl Locale {
    fn bundles(self) -> [usize; 11] {
        match self {
            Self::Chinese => [571, 866, 504, 611, 25, 256, 177, 297, 644, 861, 441],
            Self::English => [70, 882, 757, 893, 677, 736, 30, 723, 218, 439, 144],
            Self::Japanese => [395, 321, 678, 158, 546, 839, 198, 220, 712, 856, 55],
        }
    }
}

pub(crate) fn word(r: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([r[i], r[i + 1]])
}
pub(crate) fn long(r: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]])
}

fn decode_text(raw: &[u8], out: &mut BTreeMap<u32, String>) -> Result<()> {
    let mut pos = 0;
    while pos < raw.len() {
        let key = read32(raw, pos)?;
        let count = read32(raw, pos + 4)? as usize;
        check((1..=32768).contains(&count), "message length")?;
        let end = pos + 8 + 2 * count;
        let data = raw.get(pos + 8..end).ok_or("truncated message")?;
        check(data.ends_with(&[0, 0]), "message terminator")?;
        let units = data[..data.len() - 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| word(b, 0))
            .collect::<Vec<_>>();
        let label = String::from_utf16(&units).map_err(|e| e.to_string())?;
        check(out.insert(key, label).is_none(), "duplicate message")?;
        pos = end;
    }
    Ok(())
}
fn label(texts: &BTreeMap<u32, String>, id: u32) -> Result<String> {
    if id == 0 {
        return Ok(String::new());
    }
    texts
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("unknown text {id:#x}"))
}
pub(crate) fn rows(
    archive: &Archive,
    ordinal: usize,
    count: usize,
    width: usize,
    tail: usize,
) -> Result<Vec<u8>> {
    let bytes = archive.bytes(ordinal)?;
    let end = 8 + count * width;
    check(
        bytes.len() == end + count * tail
            && bytes.starts_with(&[0, 0x22, 4, 0x20])
            && read32(&bytes, 4)? as usize == count,
        "table layout",
    )?;
    if tail == 3 {
        check(
            bytes[end..]
                .as_chunks::<3>()
                .0
                .iter()
                .all(|x| *x == [0x1b, 0x5a, 0]),
            "enemy trailer",
        )?;
    }
    Ok(bytes[8..end].to_vec())
}

fn lookup(raw: &[u8], width: usize, offset: usize) -> Result<BTreeMap<u16, &[u8]>> {
    check(
        width > 0 && offset + 2 <= width && raw.len().is_multiple_of(width),
        "invalid key field",
    )?;
    let mut out = BTreeMap::new();
    for row in raw.chunks_exact(width) {
        check(
            out.insert(word(row, offset), row).is_none(),
            "ambiguous key",
        )?;
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub id: u16,
    pub name: String,
    pub mode: u8,
    pub category: u8,
    pub weight_slot: u16,
    pub core: bool,
    pub subtype: u32,
    pub accessory: bool,
    pub familiarity_caps: [u32; 6],
    pub school: u32,
    pub set_id: u16,
    pub text_id: u32,
    pub placeholder: bool,
    pub class: Option<u32>,
}
pub const EFFECT_SCOPE_MELEE: u8 = 1 << 0;
pub const EFFECT_SCOPE_RANGED: u8 = 1 << 1;
pub const EFFECT_SCOPE_ARMOR: u8 = 1 << 2;
pub const EFFECT_SCOPE_ACCESSORY: u8 = 1 << 3;
pub const EFFECT_SCOPE_SOUL_CORE: u8 = 1 << 4;
pub const EFFECT_SCOPE_SCROLL: u8 = 1 << 5;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct EffectValueParams {
    pub scale: u16,
    pub base: i16,
    pub lo: i16,
    pub hi: i16,
    pub fam_scale: u16,
    pub fam_base: i16,
    pub fam_hi: i16,
    pub acc_scale: u16,
    pub acc_base: i16,
    pub acc_lo: i16,
    pub acc_hi: i16,
    pub upper20: bool,
}

impl EffectValueParams {
    pub(crate) fn from_effect_row(r: &[u8; 216]) -> Self {
        Self {
            scale: word(r, 6),
            base: word(r, 8) as i16,
            lo: word(r, 10) as i16,
            hi: word(r, 12) as i16,
            fam_scale: word(r, 14),
            fam_base: word(r, 16) as i16,
            fam_hi: word(r, 18) as i16,
            acc_scale: word(r, 20),
            acc_base: word(r, 22) as i16,
            acc_lo: word(r, 24) as i16,
            acc_hi: word(r, 26) as i16,
            upper20: r[32] & 16 != 0,
        }
    }
}

pub fn effect_scope_mask(r: &[u8; 216], column_scopes: &[u8; 64]) -> u8 {
    let mut scope = 0u8;
    for (col, &col_scope) in column_scopes.iter().enumerate() {
        if col_scope != 0 && word(r, 88 + 2 * col) != 0 {
            scope |= col_scope;
        }
    }
    if (59..=62).any(|col| word(r, 88 + 2 * col) != 0) {
        scope |= EFFECT_SCOPE_SCROLL;
    }
    scope
}

#[derive(Debug, Serialize)]
pub struct Effect {
    pub id: u16,
    pub name: String,
    pub argument: Option<String>,
    pub group: u16,
    pub category: u16,
    pub conflict_lo: u32,
    pub conflict_hi: u32,
    pub scroll_weights: [u16; 4],
    pub mode_word: u16,
    pub star: bool,
    pub hell: bool,
    pub grace: bool,
    pub raw_rarity_tier: u32,
    pub journey_start: Option<u8>,
    pub scroll_special: bool,
    pub scope: u8,
    pub payload_group: Option<u16>,
    pub value_params: EffectValueParams,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectSubject {
    Skill(u16),
    Item(u16),
    WeaponFamily(u32),
}

impl EffectSubject {
    fn from_group(group: &[u8]) -> Option<Self> {
        match long(group, 0x2c) {
            0x0342_085B | 0x035F_FF6A | 0x0363_FEE6 | 0x0364_F19A | 0x0366_0CCF => {
                Some(Self::Skill(word(group, 0x14)))
            }
            0x0363_79A0 => Some(Self::Item(word(group, 0x18))),
            0x0376_DC37 => Some(Self::WeaponFamily(long(group, 0x20))),
            _ => None,
        }
    }

    fn resolve<'a>(
        self,
        texts: &'a BTreeMap<u32, String>,
        skills: &'a BTreeMap<u16, String>,
        items: &BTreeMap<u16, &[u8]>,
    ) -> Option<&'a String> {
        match self {
            Self::Skill(id) => skills.get(&id),
            Self::Item(id) => texts.get(&long(items.get(&id)?, 0x68)),
            Self::WeaponFamily(subtype) => {
                // The keys are ord 282 melee subtypes (+0x58). The values
                // identify their locale-specific archive 17 menu messages.
                let message = match subtype {
                    0x1909 => 0x03DC_556A, // Sword
                    0x6E73 => 0x03D9_32E3, // Dual Swords
                    0x5095 => 0x03C1_F90A, // Spear
                    0x1C17 => 0x03F5_B195, // Axe
                    0x72B1 => 0x03FC_66F1, // Odachi
                    0x2D3F => 0x03D6_1EA5, // Kusarigama
                    0x5E1B => 0x03E4_BDC3, // Tonfa
                    0x027C => 0x03E0_CB67, // Hatchets
                    0x0D2F => 0x03FE_A9DB, // Switchglaive
                    0x17D6 => 0x03E0_E17C, // Splitstaff
                    0x04E6 => 0x03C0_B81F, // Cestus
                    _ => return None,
                };
                texts.get(&message)
            }
        }
        .filter(|text| !text.is_empty())
    }
}

fn effect_argument(
    group: &[u8],
    texts: &BTreeMap<u32, String>,
    skills: &BTreeMap<u16, String>,
    items: &BTreeMap<u16, &[u8]>,
) -> Option<String> {
    texts
        .get(&long(group, 0x38))
        .filter(|text| !text.is_empty())
        .or_else(|| EffectSubject::from_group(group)?.resolve(texts, skills, items))
        .cloned()
}

struct SkillMessages {
    id: u16,
    direct_name: u32,
    modifier: u32,
    description: u32,
}

impl SkillMessages {
    fn read(row: &[u8; 148]) -> Self {
        Self {
            id: word(row, 0),
            direct_name: long(row, 0x0c),
            modifier: long(row, 0x28),
            description: long(row, 0x2c),
        }
    }

    fn customized_name(
        &self,
        base_skill: u16,
        direct_names: &BTreeMap<u16, String>,
        texts: &BTreeMap<u32, String>,
        locale: Locale,
    ) -> Option<String> {
        let base = direct_names.get(&base_skill)?;
        let modifier = texts.get(&self.modifier).filter(|text| !text.is_empty())?;
        // The unnamed customization has its own localized move description.
        texts
            .get(&self.description)
            .filter(|text| !text.is_empty())?;
        Some(match locale {
            Locale::English => format!("{base} ({modifier})"),
            Locale::Chinese | Locale::Japanese => format!("{base}（{modifier}）"),
        })
    }
}

fn skill_names(
    params: &Archive,
    texts: &BTreeMap<u32, String>,
    locale: Locale,
) -> Result<BTreeMap<u16, String>> {
    let bytes = params.bytes(1094)?;
    check(
        bytes.len() >= 8 && bytes.starts_with(&[0, 0x22, 4, 0x20]),
        "skill table header",
    )?;
    let count = read32(&bytes, 4)? as usize;
    check(bytes.len() == 8 + count * 148, "skill table length")?;
    let messages: Vec<_> = bytes[8..]
        .as_chunks::<148>()
        .0
        .iter()
        .map(SkillMessages::read)
        .collect();

    let mut names = BTreeMap::new();
    for skill in &messages {
        if let Some(name) = texts
            .get(&skill.direct_name)
            .filter(|text| !text.is_empty())
        {
            names.entry(skill.id).or_insert_with(|| name.clone());
        }
    }

    // Ord 351 links the customization ID at +0x18 to its named base at +0x24.
    let relations = rows(params, 351, 1191, 196, 0)?;
    let skill_relations = lookup(&relations, 196, 0x18)?;
    let customized: Vec<_> = messages
        .iter()
        .filter(|skill| skill.direct_name == 0 && !names.contains_key(&skill.id))
        .filter_map(|skill| {
            let base = word(skill_relations.get(&skill.id)?, 0x24);
            let name = skill.customized_name(base, &names, texts, locale)?;
            Some((skill.id, name))
        })
        .collect();
    for (id, name) in customized {
        names.entry(id).or_insert(name);
    }
    Ok(names)
}

#[derive(Debug, Serialize)]
pub struct Rule {
    pub id: u16,
    pub name: String,
    pub qualifier: String,
    pub group: u16,
    pub expanded: bool,
    pub weights: [u16; 5],
    pub flags: u8,
    pub raw_value: f32,
    pub raw_percent: f32,
    pub presentation: RulePresentation,
    pub suffix: String,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum RulePresentation {
    Percent(f32),
    Seconds(f32),
    Grade(&'static str),
    None,
}

impl RulePresentation {
    pub fn suffix(self, locale: Locale) -> String {
        match self {
            Self::Percent(value) if locale == Locale::Japanese => format!("＋{value}%"),
            Self::Percent(value) => format!("+{value}%"),
            Self::Seconds(value) if locale == Locale::English => format!("{value} sec."),
            Self::Seconds(value) => format!("{value}秒"),
            Self::Grade(grade) => grade.into(),
            Self::None => String::new(),
        }
    }

    pub fn source_offset(self, detail: &[u8; 36]) -> Option<usize> {
        match self {
            Self::None => None,
            Self::Percent(_) if long(detail, 4) != 0 => Some(20),
            Self::Percent(_) | Self::Seconds(_) | Self::Grade(_) => Some(16),
        }
    }
}

/// PC 3.0.1.0 scroll detail dispatcher, RVAs 0x2170096–0x217043B.
/// The installed three-row grade family has the fixed order C, B, A by magnitude.
pub fn rule_presentation(group: u16, detail: &[u8; 36]) -> Result<RulePresentation> {
    use RulePresentation::{Grade, None, Percent, Seconds};
    let raw = f32::from_bits(long(detail, 16));
    let secondary = f32::from_bits(long(detail, 20));
    check(
        raw.is_finite() && secondary.is_finite(),
        "invalid rule magnitude",
    )?;
    Ok(if group == 0x2fc9 {
        Grade(match word(detail, 24) {
            0x2bfd => "C",
            0x8318 => "B",
            0x62c0 => "A",
            _ => return Err("unknown rule grade".into()),
        })
    } else if long(detail, 4) != 0 {
        Percent(secondary / 10.0)
    } else if word(detail, 26) != 0 {
        Seconds(raw / 60.0)
    } else if long(detail, 0) != 0 {
        None
    } else if word(detail, 28) != 0 || raw != 0.0 {
        Percent(raw / 10.0)
    } else {
        None
    })
}
#[derive(Debug, Serialize)]
pub struct Enemy {
    pub id: u32,
    pub name: String,
    pub candidate: u16,
    pub pool_only: bool,
    pub raw_type: u32,
}
#[derive(Debug, Serialize)]
pub struct Catalog {
    pub locale: Locale,
    #[serde(skip)]
    pub scrolls: crate::ScrollMath,
    pub items: BTreeMap<u16, Item>,
    pub effects: BTreeMap<u16, Effect>,
    pub rules: Vec<Rule>,
    pub enemies: Vec<Enemy>,
    /// Complete localized lookup-key index over original (ord 879) union expanded (ord 1383).
    pub enemy_names: BTreeMap<u32, String>,
    /// Named actors outside both scroll pools. Only the temporary encounter picker consumes these.
    pub encounter_extras: BTreeMap<u32, String>,
    pub encounter_roles: BTreeMap<u32, u8>,
    pub skills: BTreeMap<u16, String>,
    pub terrain_effect_names: BTreeMap<u16, String>,
    pub grade_roll_windows: Vec<[u32; 2]>,
    pub level_curve: Vec<[u16; 5]>,
}

/// Missing localized messages stay absent, even when two other IDs share a label.
pub struct LoadoutNames {
    pub guardians: BTreeMap<u32, String>,
    pub bonuses: BTreeMap<u16, String>,
}
impl Catalog {
    pub fn loadout_names(&self, exe: &Path) -> Result<LoadoutNames> {
        verify_executable(exe)?;
        let a = Archive::read(exe, Source::Parameters)?;
        let strings = Archive::read(exe, Source::Messages)?;
        let mut texts = BTreeMap::new();
        for i in self.locale.bundles() {
            decode_text(&strings.bytes(i)?, &mut texts)?;
        }
        let spirits = a.bytes(574)?;
        check(
            spirits.len() == 22183
                && long(&spirits, 4) == 58
                && nioh3_save::sha256_hex(&spirits)
                    == "c90e9ee26974a47062425d7c24128cc9cbc039783f43ad8524e3eb504507d71e",
            "guardian table",
        )?;
        let mut guardians = BTreeMap::new();
        for r in spirits[8..8 + 58 * 256].as_chunks::<256>().0 {
            if let Some(name) = texts.get(&long(r, 44)).filter(|s| !s.is_empty()) {
                check(
                    guardians.insert(long(r, 36), name.clone()).is_none(),
                    "duplicate guardian",
                )?;
            }
        }
        let groups = rows(&a, 329, 1260, 112, 0)?;
        let index = lookup(&groups, 112, 12)?;
        let mut bonuses = BTreeMap::new();
        for r in crate::resources::bonus_rows(&a)?.rows() {
            if let Some(effect) = index
                .get(&word(r, 0x88))
                .and_then(|g| texts.get(&long(g, 44)))
                .filter(|v| !v.is_empty())
            {
                check(
                    bonuses.insert(word(r, 0x80), effect.clone()).is_none(),
                    "duplicate bonus",
                )?;
            }
        }
        Ok(LoadoutNames { guardians, bonuses })
    }

    pub fn load(exe: &Path, locale: Locale) -> Result<Self> {
        verify_executable(exe)?;
        let params = Archive::read(exe, Source::Parameters)?;
        let strings = Archive::read(exe, Source::Messages)?;
        let mut texts = BTreeMap::new();
        for ordinal in locale.bundles() {
            decode_text(&strings.bytes(ordinal)?, &mut texts)?;
        }
        let skills = skill_names(&params, &texts, locale)?;
        let item_rows = rows(&params, 282, 3785, 416, 0)?;
        let item_index = lookup(&item_rows, 416, 0x152)?;
        let terrain_table = params.bytes(1275)?;
        let terrain_count = read32(&terrain_table, 4)? as usize;
        let terrain_rows = rows(&params, 1275, terrain_count, 28, 0)?;
        let terrain_labels = lookup(&terrain_rows, 28, 20)?;
        let mut terrain_text = BTreeMap::new();
        let terrain_bundle = match locale {
            Locale::Chinese => 376,
            Locale::English => 170,
            Locale::Japanese => 14,
        };
        decode_text(&strings.bytes(terrain_bundle)?, &mut terrain_text)?;
        let mut terrain_effect_names = BTreeMap::new();
        for key in [0x24, 0x39, 0x58, 0x39f] {
            let row = terrain_labels
                .get(&key)
                .ok_or("missing terrain display key")?;
            let message = long(row, 0);
            let name = terrain_text
                .get(&message)
                .or_else(|| texts.get(&message))
                .filter(|name| !name.is_empty())
                .ok_or("missing terrain display name")?;
            terrain_effect_names.insert(key, name.clone());
        }
        let mut column_scopes = [0u8; 64];
        for r in item_rows.as_chunks::<416>().0.iter() {
            let mode = r[0x182];
            let subtype = match mode {
                1 => long(r, 0x58),
                2 => long(r, 0x5c),
                3 => long(r, 0x60),
                _ => 0,
            };
            let bit = match mode {
                1 => EFFECT_SCOPE_MELEE,
                2 => EFFECT_SCOPE_RANGED,
                3 if subtype == 0x2d32 => EFFECT_SCOPE_ACCESSORY,
                3 => EFFECT_SCOPE_ARMOR,
                9 => EFFECT_SCOPE_SOUL_CORE,
                _ => 0,
            };
            let col = long(r, 0x15c);
            if bit != 0 && col < 64 {
                column_scopes[col as usize] |= bit;
            }
        }
        let effect_bytes = rows(&params, 901, 3997, 216, 0)?;
        let mut payload_members: BTreeMap<&[u8], Vec<u16>> = BTreeMap::new();
        for r in effect_bytes.as_chunks::<216>().0.iter() {
            payload_members
                .entry(&r[2..216])
                .or_default()
                .push(word(r, 0));
        }
        let mut dup_groups: Vec<Vec<u16>> = payload_members
            .into_values()
            .filter(|ids| ids.len() >= 2)
            .map(|mut ids| {
                ids.sort_unstable();
                ids
            })
            .collect();
        dup_groups.sort_by_key(|ids| ids[0]);
        let mut payload_group_by_id = BTreeMap::new();
        for (idx, ids) in dup_groups.into_iter().enumerate() {
            let gid = (idx + 1) as u16;
            for id in ids {
                payload_group_by_id.insert(id, gid);
            }
        }
        let grade_roll_windows = rows(&params, 66, 6, 248, 0)?
            .as_chunks::<248>()
            .0
            .iter()
            .map(|row| [long(row, 28), long(row, 32)])
            .collect();
        let level_curve_bytes = rows(&params, 918, 501, 10, 0)?;
        let level_curve: Vec<[u16; 5]> = level_curve_bytes
            .as_chunks::<10>()
            .0
            .iter()
            .take(211)
            .map(|row| std::array::from_fn(|i| word(row, 2 * i)))
            .collect();
        let groups = rows(&params, 329, 1260, 112, 0)?;
        let group_index = lookup(&groups, 112, 12)?;
        let mut effects = BTreeMap::new();
        for r in effect_bytes.as_chunks::<216>().0.iter() {
            let id = word(r, 0);
            let group = word(r, 2);
            let desc = group_index.get(&group).ok_or("missing effect group")?;
            let name = label(&texts, long(desc, 44))?;
            let flags = long(r, 28);
            let effect = Effect {
                id,
                group,
                name,
                argument: effect_argument(desc, &texts, &skills, &item_index),
                category: word(desc, 36),
                conflict_lo: long(desc, 84),
                conflict_hi: long(desc, 88),
                mode_word: word(r, 80),
                star: long(r, 32) & 8 != 0,
                hell: flags & 0x10 != 0,
                grace: flags & 2 != 0,
                raw_rarity_tier: long(r, 36),
                scroll_special: flags & 0x0400 != 0,
                journey_start: [(1, 68), (3, 72), (4, 76)]
                    .into_iter()
                    .find_map(|(ng, offset)| (f32::from_bits(long(r, offset)) > 0.0).then_some(ng)),
                scroll_weights: std::array::from_fn(|i| word(r, 88 + 2 * (59 + i))),
                scope: effect_scope_mask(r, &column_scopes),
                payload_group: payload_group_by_id.get(&id).copied(),
                value_params: EffectValueParams::from_effect_row(r),
            };
            check(effects.insert(id, effect).is_none(), "duplicate effect")?;
        }
        let yokai = rows(&params, 216, 96, 84, 0)?;
        let core_index = lookup(&yokai, 84, 12)?;
        let mut talismans = BTreeMap::new();
        for y in core_index.values() {
            let k = long(y, 24);
            if k != 0 {
                let id = u16::try_from(k).map_err(|_| "talisman key width")?;
                check(
                    talismans.insert(id, label(&texts, long(y, 16))?).is_none(),
                    "ambiguous talisman",
                )?;
            }
        }
        check(talismans.len() == 95, "talisman references")?;
        let mut items = BTreeMap::new();
        let mut core_ids = BTreeSet::new();
        for r in item_rows.as_chunks::<416>().0.iter() {
            let id = word(r, 0x152);
            let mode = r[0x182];
            let yokai = word(r, 0x180);
            let mut name = label(&texts, long(r, 0x68))?;
            // A group of older placeholder records shares the default yokai key.
            let core = mode == 9 && yokai != 0 && (yokai != 0x46da || id == DEFAULT_CORE_ITEM);
            if core {
                let y = core_index.get(&yokai).ok_or("missing yokai")?;
                name = label(&texts, long(y, 16))?;
                check(
                    core_ids.insert(yokai) && !name.is_empty(),
                    "ambiguous yokai",
                )?;
            }
            let text_id = long(r, 0x68);
            let category = r[0x183];
            if mode == 7 && category == 30 {
                let named = talismans
                    .remove(&id)
                    .ok_or("talisman is missing a yokai reference")?;
                name = name.replace("{}", &named);
            }
            let placeholder = matches!(text_id, 0x0110475F | 0x0116C671 | 0x02D20671)
                || (mode == 9 && !core)
                || name.is_empty();
            let subtype = match mode {
                1 => long(r, 0x58),
                2 => long(r, 0x5c),
                3 => long(r, 0x60),
                _ => 0,
            };
            let raw_class = long(r, 0x15c);
            let item = Item {
                id,
                name,
                mode,
                core,
                category,
                weight_slot: word(r, 0x15c),
                text_id,
                placeholder,
                class: (raw_class <= 64).then_some(raw_class),
                subtype,
                accessory: crate::equipment_rules::secondary(r),
                familiarity_caps: std::array::from_fn(|grade| {
                    crate::equipment_rules::familiarity_cap(r, grade as u8)
                }),
                school: long(r, 0xb0) & 0x1800,
                set_id: word(r, 0x154),
            };
            check(items.insert(id, item).is_none(), "duplicate item")?;
        }
        check(
            core_ids.len() == 96 && talismans.is_empty(),
            "unresolved core or talisman roster",
        )?;
        let mut db = BTreeMap::new();
        for r in rows(&params, 1155, 1163, 924, 3)?
            .as_chunks::<924>()
            .0
            .iter()
        {
            let id = long(r, 100);
            check(
                db.insert(id, (label(&texts, long(r, 160))?, long(r, 128)))
                    .is_none(),
                "duplicate enemy",
            )?;
        }
        let old_pool = rows(&params, 879, 487, 24, 0)?;
        let old_enemies = lookup(&old_pool, 24, 12)?;
        let mut enemy_names = BTreeMap::new();
        let mut encounter_roles = BTreeMap::new();
        let mut roles_consistent = true;
        for r in old_pool.as_chunks::<24>().0.iter() {
            let id = long(r, 4);
            let (name, _) = db.get(&id).ok_or("missing original enemy")?;
            check(!name.is_empty(), "incomplete original enemy")?;
            enemy_names.insert(id, name.clone());
            roles_consistent &= encounter_roles
                .insert(id, r[21])
                .is_none_or(|old| old == r[21]);
        }
        let mut enemies = Vec::new();
        let mut unique = BTreeSet::new();
        for r in rows(&params, 1383, 550, 24, 0)?.as_chunks::<24>().0.iter() {
            let id = long(r, 4);
            let candidate = word(r, 12);
            let (name, raw) = db.get(&id).ok_or("missing enemy")?;
            check(
                !name.is_empty() && unique.insert(candidate),
                "incomplete enemy",
            )?;
            enemy_names.insert(id, name.clone());
            roles_consistent &= encounter_roles
                .insert(id, r[21])
                .is_none_or(|old| old == r[21]);
            enemies.push(Enemy {
                id,
                name: name.clone(),
                candidate,
                pool_only: !old_enemies.contains_key(&candidate),
                raw_type: *raw,
            });
        }
        if !roles_consistent {
            // An ambiguous role disables custom encounters only. Older catalogs
            // still supply their normal search and edit projections.
            encounter_roles.clear();
        }
        let base = rows(&params, 1330, 301, 28, 0)?;
        let base_index = lookup(&base, 28, 8)?;
        let detail = rows(&params, 466, 367, 36, 0)?;
        let details = lookup(&detail, 36, 24)?;
        let selection = rows(&params, 220, 367, 28, 0)?;
        let full = lookup(&selection, 28, 8)?;
        check(
            full.keys().eq(details.keys())
                && base_index
                    .iter()
                    .all(|(k, v)| full.get(k).is_some_and(|row| row[4..] == v[4..])),
            "rule pools",
        )?;
        let mut rules = Vec::new();
        for r in selection.as_chunks::<28>().0.iter() {
            let id = word(r, 8);
            let d = details.get(&id).ok_or("missing rule")?;
            let qualifier = if long(d, 4) != 0 {
                label(&texts, long(d, 4))?
            } else if word(d, 26) != 0 {
                items
                    .get(&word(d, 26))
                    .ok_or("missing rule item")?
                    .name
                    .clone()
            } else if long(d, 0) != 0 {
                db.get(&long(d, 0)).ok_or("missing rule enemy")?.0.clone()
            } else if word(d, 28) != 0 {
                effects
                    .get(&word(d, 28))
                    .ok_or("missing rule effect")?
                    .name
                    .clone()
            } else {
                String::new()
            };
            let raw_value = f32::from_bits(long(d, 16));
            let raw_percent = f32::from_bits(long(d, 20));
            let group = word(r, 20);
            let presentation =
                rule_presentation(group, (*d).try_into().map_err(|_| "rule detail width")?)?;
            rules.push(Rule {
                id,
                name: label(&texts, long(d, 8))?,
                qualifier,
                group,
                presentation,
                suffix: presentation.suffix(locale),
                expanded: !base_index.contains_key(&id),
                weights: std::array::from_fn(|i| word(r, 10 + 2 * i)),
                flags: r[24],
                raw_value,
                raw_percent,
            });
        }
        Ok(Self {
            locale,
            items,
            effects,
            rules,
            enemies,
            encounter_roles,
            encounter_extras: db
                .into_iter()
                .filter_map(|(id, (name, _))| {
                    (id != 0 && !enemy_names.contains_key(&id) && !name.trim().is_empty())
                        .then_some((id, name))
                })
                .collect(),
            enemy_names,
            skills,
            terrain_effect_names,
            grade_roll_windows,
            level_curve,
            scrolls: crate::ScrollMath::load(&params)?,
        })
    }
}

const DEFAULT_CORE_ITEM: u16 = 0x8443;

#[cfg(test)]
pub(crate) fn visible_message(raw: &str) -> String {
    // Ignore the native font and ruby controls stripped by the desktop catalog.
    let mut parts = raw.split('~');
    let mut plain = String::new();
    while let Some(part) = parts.next() {
        if let Some((name, _control)) = part.rsplit_once('^') {
            plain.push_str(name);
            parts.next();
        } else {
            plain.push_str(part);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_rule_suffixes_and_terrain_names() -> Result<()> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        // Native dispatcher arguments transcribed by ID from the Wave B rule audit.
        let expected: BTreeMap<_, _> = include_str!("scroll_rule_suffixes.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .collect();
        assert_eq!(expected.len(), 367);
        for (locale, terrain) in [
            (Locale::Chinese, ["地狱", "火", "恶臭", "瘴血"]),
            (
                Locale::English,
                ["The Crucible", "Scorched", "Stench", "Foulblooded"],
            ),
            (Locale::Japanese, ["地獄", "火", "悪臭", "瘴血"]),
        ] {
            let catalog = Catalog::load(&exe, locale)?;
            assert_eq!(catalog.rules.len(), expected.len());
            for rule in catalog.rules {
                let id = format!("{:04X}", rule.id);
                let value = expected[id.as_str()];
                let display = match (locale, value.strip_suffix(" s")) {
                    (Locale::English, Some(seconds)) => format!("{seconds} sec."),
                    (Locale::Chinese | Locale::Japanese, Some(seconds)) => format!("{seconds}秒"),
                    (_, None) if value == "-" => String::new(),
                    (Locale::Japanese, None) if value.starts_with('+') => {
                        value.replacen('+', "＋", 1)
                    }
                    (_, None) => value.to_string(),
                };
                assert_eq!(rule.suffix, display, "{locale:?}, {id}");
            }
            assert_eq!(
                [0x24, 0x39, 0x58, 0x39f].map(|key| catalog.terrain_effect_names[&key].as_str()),
                terrain
            );
        }
        Ok(())
    }

    #[test]
    fn rule_dispatch_uses_ordered_qualifiers() -> Result<()> {
        let mut row = [0; 36];
        assert_eq!(rule_presentation(0, &row)?, RulePresentation::None);
        row[16..20].copy_from_slice(&1800f32.to_le_bytes());
        row[20..24].copy_from_slice(&500f32.to_le_bytes());
        assert_eq!(
            rule_presentation(0, &row)?,
            RulePresentation::Percent(180.0)
        );
        row[28] = 1;
        assert_eq!(
            rule_presentation(0, &row)?,
            RulePresentation::Percent(180.0)
        );
        row[0] = 1;
        assert_eq!(rule_presentation(0, &row)?, RulePresentation::None);
        row[26] = 1;
        assert_eq!(rule_presentation(0, &row)?, RulePresentation::Seconds(30.0));
        row[4] = 1;
        assert_eq!(rule_presentation(0, &row)?, RulePresentation::Percent(50.0));
        row[24..26].copy_from_slice(&0x8318u16.to_le_bytes());
        assert_eq!(
            rule_presentation(0x2fc9, &row)?,
            RulePresentation::Grade("B")
        );
        Ok(())
    }

    #[test]
    fn explicit_status_and_typed_subject_dispatch() {
        let skill = 0xA098_u16;
        let mut group = [0_u8; 112];
        let mut item = [0_u8; 416];
        let texts = BTreeMap::from([(1_u32, "Item".into()), (2, "Status".into())]);
        let skills = BTreeMap::from([(skill, "Groundfire".into())]);
        item[0x68..0x6c].copy_from_slice(&1_u32.to_le_bytes());
        let items = BTreeMap::from([(skill, item.as_slice())]);
        group[0x14..0x16].copy_from_slice(&skill.to_le_bytes());
        group[0x18..0x1a].copy_from_slice(&skill.to_le_bytes());
        group[0x2c..0x30].copy_from_slice(&0x035F_FF6A_u32.to_le_bytes());
        assert_eq!(
            EffectSubject::from_group(&group),
            Some(EffectSubject::Skill(skill))
        );
        assert_eq!(
            effect_argument(&group, &texts, &skills, &items).as_deref(),
            Some("Groundfire")
        );
        group[0x2c..0x30].copy_from_slice(&0x0363_79A0_u32.to_le_bytes());
        assert_eq!(
            EffectSubject::from_group(&group),
            Some(EffectSubject::Item(skill))
        );
        assert_eq!(
            effect_argument(&group, &texts, &skills, &items).as_deref(),
            Some("Item")
        );
        group[0x38..0x3c].copy_from_slice(&2_u32.to_le_bytes());
        assert_eq!(
            effect_argument(&group, &texts, &skills, &items).as_deref(),
            Some("Status")
        );
    }

    #[test]
    fn missing_or_empty_effect_subject_text_never_uses_an_unrelated_label() {
        let id = 0xA098_u16;
        let item_message = 1_u32;
        let family_message = 0x03DC_556A_u32;
        let mut group = [0_u8; 112];
        let mut item = [0_u8; 416];
        item[0x68..0x6c].copy_from_slice(&item_message.to_le_bytes());
        let items = BTreeMap::from([(id, item.as_slice())]);
        group[0x14..0x16].copy_from_slice(&id.to_le_bytes());
        group[0x18..0x1a].copy_from_slice(&id.to_le_bytes());
        group[0x20..0x24].copy_from_slice(&0x1909_u32.to_le_bytes());

        for (key, subject) in [
            (0x035F_FF6A_u32, EffectSubject::Skill(id)),
            (0x0363_79A0, EffectSubject::Item(id)),
            (0x0376_DC37, EffectSubject::WeaponFamily(0x1909)),
        ] {
            group[0x2c..0x30].copy_from_slice(&key.to_le_bytes());
            assert_eq!(EffectSubject::from_group(&group), Some(subject));
            let mut texts = BTreeMap::from([
                (item_message, "Item".to_string()),
                (family_message, "Sword".to_string()),
            ]);
            let mut skills = BTreeMap::from([(id, "Skill".to_string())]);
            assert!(effect_argument(&group, &texts, &skills, &items).is_some());

            let label = match subject {
                EffectSubject::Skill(_) => skills.remove(&id),
                EffectSubject::Item(_) => texts.remove(&item_message),
                EffectSubject::WeaponFamily(_) => texts.remove(&family_message),
            };
            assert!(label.is_some());
            assert_eq!(effect_argument(&group, &texts, &skills, &items), None);

            match subject {
                EffectSubject::Skill(_) => skills.insert(id, String::new()),
                EffectSubject::Item(_) => texts.insert(item_message, String::new()),
                EffectSubject::WeaponFamily(_) => texts.insert(family_message, String::new()),
            };
            assert_eq!(effect_argument(&group, &texts, &skills, &items), None);
        }
    }

    #[test]
    fn installed_bare_affix_arguments() -> Result<()> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let expected: BTreeSet<u16> = include_str!("../tests/fixtures/bare-affix-ids.txt")
            .split_whitespace()
            .map(|hex| u16::from_str_radix(hex, 16).map_err(|error| error.to_string()))
            .collect::<Result<_>>()?;
        assert_eq!(expected.len(), 223);
        let exact = [
            (0x35E8, ["埋火", "Groundfire", "埋火"]),
            (0x7436, ["火药弹", "Gunpowder Bomb", "火薬玉"]),
            (0xFCFB, ["御神水", "Sacred Water", "御神水"]),
            (0x9DA5, ["御神水", "Sacred Water", "御神水"]),
            (0xB6BA, ["手斧", "Hatchets", "手斧"]),
            (0x77CE, ["锁镰", "Kusarigama", "鎖鎌"]),
            (0x223A, ["旋棍", "Tonfa", "旋棍"]),
            (0x864A, ["机关棍", "Splitstaves", "仕込棍"]),
            (0x8444, ["薙刀镰", "Switchglaives", "薙刀鎌"]),
            (0x8129, ["手甲", "Cestuses", "手甲"]),
            (0xC8BE, ["双刀", "Dual Swords", "二刀"]),
            (0x56C8, ["大太刀", "Odachi", "大太刀"]),
            (0x2DE1, ["斧", "Axes", "斧"]),
            (0x079A, ["刀", "SWORD", "刀"]),
            (0x4003, ["枪", "Spears", "槍"]),
        ];
        for (language, locale) in [Locale::Chinese, Locale::English, Locale::Japanese]
            .into_iter()
            .enumerate()
        {
            let catalog = Catalog::load(&exe, locale)?;
            for id in &expected {
                let effect = &catalog.effects[id];
                assert!(effect.name.contains("{}"), "{locale:?} effect {id:#06X}");
                let argument = effect.argument.as_deref().unwrap_or_default();
                assert!(
                    !argument.trim().is_empty()
                        && !argument.contains("{}")
                        && !argument.to_ascii_lowercase().contains("0x"),
                    "{locale:?} effect {id:#06X}: {argument:?}"
                );
            }
            for (id, names) in exact {
                let argument = catalog.effects[&id].argument.as_deref().unwrap_or_default();
                assert_eq!(
                    visible_message(argument),
                    names[language],
                    "{locale:?} effect {id:#06X}"
                );
            }
            assert_eq!(
                catalog.skills[&0xA098],
                catalog.effects[&0x35E8]
                    .argument
                    .as_deref()
                    .unwrap_or_default()
            );
            assert_ne!(catalog.items[&0xA098].name, catalog.skills[&0xA098]);
        }
        Ok(())
    }

    #[test]
    fn installed_enemy_names_cover_original_only_roster_keys() -> Result<()> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let missing_from_expanded = [0x3EC8A_u32, 0x6F167, 0x594DC, 0x91A67];
        for (locale, expected) in [
            (Locale::Chinese, "见越入道"),
            (Locale::English, "Mikoshi Nyudo"),
            (Locale::Japanese, "見越し入道"),
        ] {
            let catalog = Catalog::load(&exe, locale)?;
            assert_eq!(catalog.enemies.len(), 550);
            assert_eq!(catalog.enemy_names.len(), 554);
            assert!(catalog
                .encounter_extras
                .keys()
                .all(|id| !catalog.enemy_names.contains_key(id)));
            assert_eq!(catalog.encounter_roles.len(), 554);
            assert_eq!(catalog.encounter_extras.len(), 541);
            assert_eq!(catalog.encounter_roles.get(&0xb68fa), Some(&5));
            assert_eq!(catalog.encounter_roles.get(&0x41a50), Some(&5));
            for (pooled, extra) in [(0x41a50, 0x1046e), (0xb68fa, 0x65c66)] {
                assert_eq!(
                    catalog.enemy_names.get(&pooled),
                    catalog.encounter_extras.get(&extra)
                );
                assert!(catalog.encounter_extras.contains_key(&extra));
            }
            for key in missing_from_expanded {
                assert!(
                    !catalog.enemies.iter().any(|enemy| enemy.id == key),
                    "{locale:?} {key:#X} should stay outside the 550 expanded candidates"
                );
                let name = catalog
                    .enemy_names
                    .get(&key)
                    .ok_or_else(|| format!("missing enemy_names[{key:#X}]"))?;
                assert_eq!(visible_message(name), expected, "{locale:?} {key:#X}");
            }
            assert!(catalog
                .enemy_names
                .values()
                .all(|name| !visible_message(name).trim().is_empty()));
        }
        Ok(())
    }

    #[test]
    fn installed_effect_metadata_and_duplicate_groups_match_report_18() -> Result<()> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let catalog = Catalog::load(&exe, Locale::Chinese)?;
        assert_eq!(catalog.effects.len(), 3997);
        assert_eq!(catalog.level_curve.len(), 211);
        assert_eq!(catalog.grade_roll_windows[5], [90, 100]);

        let mut tier_counts = [0usize; 6];
        let mut by_payload_group: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
        for effect in catalog.effects.values() {
            let tier = effect.raw_rarity_tier as usize;
            assert!(tier < 6, "unexpected tier {tier} for {:#x}", effect.id);
            tier_counts[tier] += 1;
            if let Some(gid) = effect.payload_group {
                by_payload_group.entry(gid).or_default().push(effect.id);
            }
        }
        assert_eq!(tier_counts, [1048, 1060, 379, 639, 808, 63]);
        assert_eq!(by_payload_group.len(), 20);
        let dup_row_count: usize = by_payload_group.values().map(Vec::len).sum();
        assert_eq!(dup_row_count, 46);

        let auto_life_ids: BTreeSet<u16> = [
            0x2493, 0xC965, 0xE7E5, 0x8D11, 0x400F, 0xE0C6, 0xED4A, 0x84E9, 0xBFD3, 0x23A7, 0xF8AD,
            0xAA67, 0x6B5B,
        ]
        .into_iter()
        .collect();
        let dmg_inc_ids: BTreeSet<u16> = [
            0xDA6E, 0xFF1E, 0xFDBB, 0x3CD7, 0x886C, 0x7640, 0x38AE, 0x5D27, 0xC5EA, 0x4C13,
        ]
        .into_iter()
        .collect();
        let actual_auto_life: BTreeSet<u16> = catalog
            .effects
            .values()
            .filter(|e| e.group == 0x431C)
            .map(|e| e.id)
            .collect();
        let actual_dmg_inc: BTreeSet<u16> = catalog
            .effects
            .values()
            .filter(|e| e.group == 0x2F79)
            .map(|e| e.id)
            .collect();
        assert_eq!(actual_auto_life, auto_life_ids);
        assert_eq!(actual_dmg_inc, dmg_inc_ids);

        // Verify scope flags distinguish the melee/ranged/accessory/soul_core rows.
        assert_eq!(catalog.effects[&0x400F].scope, EFFECT_SCOPE_MELEE);
        assert_eq!(catalog.effects[&0xE0C6].scope, EFFECT_SCOPE_RANGED);
        assert_eq!(catalog.effects[&0xED4A].scope, EFFECT_SCOPE_ACCESSORY);
        assert_eq!(catalog.effects[&0x84E9].scope, EFFECT_SCOPE_SOUL_CORE);
        assert_eq!(catalog.effects[&0x2493].scope, 0);

        // Verify level_curve matches Resources::scale across 0..=210.
        let r = crate::Resources::load(&exe)?;
        for level in 0u16..=210 {
            for col in 0u16..5 {
                assert_eq!(
                    catalog.level_curve[usize::from(level)][usize::from(col)],
                    r.scale(col, level)
                );
            }
        }

        // Verify all 20 exact duplicate groups match report 18 IDs.
        let expected_groups: BTreeSet<Vec<u16>> = [
            vec![0x4E5F, 0xBFA0, 0xD5B4],
            vec![0x8962, 0x9DF6, 0xE632],
            vec![0x21C4, 0x4941, 0xFA32],
            vec![0x0E4B, 0xA6A5, 0xE06A],
            vec![0x655C, 0x8D8E, 0x9403],
            vec![0x17C6, 0xC978, 0xDF70],
            vec![0xD614, 0xEDCF],
            vec![0x598F, 0xEE8B],
            vec![0x5D89, 0x66BA],
            vec![0xEB42, 0xF5A1],
            vec![0x0E5C, 0xDA0A],
            vec![0xBAF7, 0xE5F0],
            vec![0x514D, 0xE5AE],
            vec![0x2ADD, 0xB946],
            vec![0x9833, 0x9A12],
            vec![0x000F, 0x021C],
            vec![0x0ADB, 0x5E46],
            vec![0x5FFB, 0xD7AC],
            vec![0x0416, 0x090F],
            vec![0x410D, 0x9913],
        ]
        .into_iter()
        .collect();
        let actual_groups: BTreeSet<Vec<u16>> = by_payload_group.into_values().collect();
        assert_eq!(actual_groups, expected_groups);
        Ok(())
    }

    #[test]
    fn boundaries() {
        let entry = [1, 0, 0, 0, 2, 0, 0, 0, 65, 0, 0, 0];
        let mut strings = BTreeMap::new();
        assert!(decode_text(&entry, &mut strings).is_ok());
        assert_eq!(strings.get(&1).map(String::as_str), Some("A"));
        assert!(decode_text(&entry, &mut strings).is_err());
        assert!(decode_text(&entry[..11], &mut strings).is_err());
        assert!(lookup(&[1, 0, 1, 0], 2, 0).is_err());
        assert!(lookup(&[1, 0, 2, 0], 2, 0).is_ok());
    }
}
