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
    pub school: u32,
    pub set_id: u16,
    pub text_id: u32,
    pub placeholder: bool,
    pub class: Option<u32>,
}
#[derive(Debug, Serialize)]
pub struct Effect {
    pub id: u16,
    pub name: String,
    pub argument: Option<String>,
    pub group: u16,
    pub category: u16,
    pub scroll_weights: [u16; 4],
    pub mode_word: u16,
    pub star: bool,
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
    pub skills: BTreeMap<u16, String>,
}

impl Catalog {
    pub fn load(exe: &Path, locale: Locale) -> Result<Self> {
        verify_executable(exe)?;
        let params = Archive::read(exe, Source::Parameters)?;
        let strings = Archive::read(exe, Source::Messages)?;
        let mut texts = BTreeMap::new();
        for ordinal in locale.bundles() {
            decode_text(&strings.bytes(ordinal)?, &mut texts)?;
        }
        let groups = rows(&params, 329, 1260, 112, 0)?;
        let group_index = lookup(&groups, 112, 12)?;
        let mut effects = BTreeMap::new();
        for r in rows(&params, 901, 3997, 216, 0)?
            .as_chunks::<216>()
            .0
            .iter()
        {
            let id = word(r, 0);
            let group = word(r, 2);
            let desc = group_index.get(&group).ok_or("missing effect group")?;
            let name = label(&texts, long(desc, 44))?;
            let effect = Effect {
                id,
                group,
                name,
                argument: texts
                    .get(&long(desc, 56))
                    .cloned()
                    .filter(|s| !s.is_empty()),
                category: word(desc, 36),
                mode_word: word(r, 80),
                star: long(r, 32) & 8 != 0,
                scroll_weights: std::array::from_fn(|i| word(r, 88 + 2 * (59 + i))),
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
        for r in rows(&params, 282, 3785, 416, 0)?
            .as_chunks::<416>()
            .0
            .iter()
        {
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
            enemies.push(Enemy {
                id,
                name: name.clone(),
                candidate,
                pool_only: !old_enemies.contains_key(&candidate),
                raw_type: *raw,
            });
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
            check(
                raw_value.is_finite() && raw_percent.is_finite(),
                "invalid rule magnitude",
            )?;
            rules.push(Rule {
                id,
                name: label(&texts, long(d, 8))?,
                qualifier,
                group: word(r, 20),
                expanded: !base_index.contains_key(&id),
                weights: std::array::from_fn(|i| word(r, 10 + 2 * i)),
                flags: r[24],
                raw_value,
                raw_percent,
            });
        }
        let skill_bytes = params.bytes(1094)?;
        check(
            skill_bytes.len() >= 8 && skill_bytes.starts_with(&[0, 0x22, 4, 0x20]),
            "skill table header",
        )?;
        let skill_count = read32(&skill_bytes, 4)? as usize;
        check(
            skill_bytes.len() == 8 + skill_count * 148,
            "skill table length",
        )?;
        let mut skills = BTreeMap::new();
        for r in skill_bytes[8..].as_chunks::<148>().0.iter() {
            let id = word(r, 0);
            let msg_id = long(r, 12);
            if msg_id == 0 {
                continue;
            }
            if let Some(name) = texts.get(&msg_id).filter(|s| !s.is_empty()) {
                skills.entry(id).or_insert_with(|| name.clone());
            }
        }
        Ok(Self {
            locale,
            items,
            effects,
            rules,
            enemies,
            skills,
            scrolls: crate::ScrollMath::load(&params)?,
        })
    }
}

const DEFAULT_CORE_ITEM: u16 = 0x8443;

#[cfg(test)]
mod tests {
    use super::*;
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
