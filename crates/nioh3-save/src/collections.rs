//! Collection progress that the game records without showing a total: defeated
//! Crucible Wraiths, skill books and smithing texts. Read-only.

use serde::{Deserialize, Serialize};

use crate::{
    character::{equipment_drop_unlocks, learned_recipes, learned_skill_keys, soul_group_history},
    user_layout::PC30101_REVISION,
    SaveReadError,
};

#[derive(Deserialize)]
struct Catalog {
    wraiths: Vec<Wraith>,
    books: Vec<Book>,
    texts: Vec<Text>,
}

#[derive(Deserialize)]
struct Wraith {
    key: u16,
}

#[derive(Deserialize)]
struct Book {
    key: u16,
    skills: Vec<u16>,
}

#[derive(Deserialize)]
struct Text {
    key: u16,
    recipe: u32,
}

#[derive(Serialize)]
pub struct WraithProgress {
    pub key: u16,
    pub defeated: bool,
    /// Defeats in playthroughs one through four.
    pub counts: [u8; 4],
}

/// A learned skill always wins: several skills are also granted without a book.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BookState {
    Learned,
    Unread,
    Missing,
}

#[derive(Serialize)]
pub struct BookProgress {
    pub key: u16,
    pub state: BookState,
}

#[derive(Serialize)]
pub struct TextProgress {
    pub key: u16,
    pub unlocked: bool,
}

#[derive(Serialize)]
pub struct Collections {
    /// The catalog follows PC 3.1.1.0, so an older save lacks later additions.
    pub older_save: bool,
    pub wraiths: Vec<WraithProgress>,
    pub books: Vec<BookProgress>,
    pub texts: Vec<TextProgress>,
}

/// `None` when any of the four save tables is missing or malformed. A partial
/// reading must never be shown as missing progress.
pub fn analyze(plain: &[u8], catalog: &str) -> Result<Option<Collections>, SaveReadError> {
    let catalog: Catalog =
        serde_json::from_str(catalog).map_err(|error| SaveReadError::InvalidTransform {
            message: format!("COLLECTIONS_CATALOG_INVALID: {error}"),
        })?;
    Ok(read(plain, &catalog))
}

fn read(plain: &[u8], catalog: &Catalog) -> Option<Collections> {
    let revision = u32::from_le_bytes(plain.get(8..12)?.try_into().ok()?);
    let groups = soul_group_history(plain)?;
    let skills = learned_skill_keys(plain)?;
    let items = equipment_drop_unlocks(plain)?;
    let recipes = learned_recipes(plain)?;
    Some(Collections {
        older_save: revision < PC30101_REVISION,
        wraiths: catalog
            .wraiths
            .iter()
            .map(|wraith| {
                let group = groups.get(&wraith.key);
                WraithProgress {
                    key: wraith.key,
                    defeated: group.is_some_and(|group| group.wraith_defeated),
                    counts: group.map(|group| group.counts).unwrap_or_default(),
                }
            })
            .collect(),
        books: catalog
            .books
            .iter()
            .map(|book| BookProgress {
                key: book.key,
                state: book_state(
                    book.skills.iter().all(|skill| skills.contains(skill)),
                    items.item_flags(book.key)[1],
                ),
            })
            .collect(),
        texts: catalog
            .texts
            .iter()
            .map(|text| TextProgress {
                key: text.key,
                unlocked: recipes.contains(&text.recipe),
            })
            .collect(),
    })
}

fn book_state(learned: bool, acquired: bool) -> BookState {
    match (learned, acquired) {
        (true, _) => BookState::Learned,
        (false, true) => BookState::Unread,
        (false, false) => BookState::Missing,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{"wraiths":[{"key":17937},{"key":57241}],
        "books":[{"key":11,"skills":[21]},{"key":12,"skills":[22,23]},{"key":13,"skills":[24]}],
        "texts":[{"key":31,"recipe":41},{"key":32,"recipe":42}]}"#;

    fn field(row: &mut Vec<u8>, tag: u32, value: &[u8]) {
        row.extend(tag.to_le_bytes());
        row.extend((value.len() as u32).to_le_bytes());
        row.extend(value);
    }

    fn table(save: &mut Vec<u8>, tag: u32, count: usize, stride: usize, rows: Vec<Vec<u8>>) {
        for word in [tag, (4 + count * stride) as u32, count as u32] {
            save.extend(word.to_le_bytes());
        }
        for row in rows {
            assert_eq!(row.len(), stride);
            save.extend(row);
        }
    }

    fn sample() -> Vec<u8> {
        let mut save = vec![0; 0x190];
        save[8..12].copy_from_slice(&PC30101_REVISION.to_le_bytes());
        let group = |index: usize| {
            let (key, defeated, counts) = match index {
                0 => (17937_u16, 1_u8, [2_u8, 0, 1, 0]),
                // The kind is known, but no wraith of it has been defeated.
                1 => (57241, 0, [0; 4]),
                _ => (0, 0, [0; 4]),
            };
            let mut row = Vec::new();
            field(&mut row, 0x8D6A_93F7, &key.to_le_bytes());
            field(&mut row, 0x1196_9EEB, &[defeated]);
            for (tag, count) in [0xBF1B_89DC, 0x59BC_4C5D, 0xF45D_0EDE, 0x8EFD_D15F]
                .into_iter()
                .zip(counts)
            {
                field(&mut row, tag, &[count]);
            }
            field(&mut row, 0xB3B2_C7DE, &[0]);
            field(&mut row, 0xAA49_90C1, &[0; 2]);
            field(&mut row, 0x5629_771C, &[0; 2]);
            row
        };
        table(
            &mut save,
            0x5368_AEC5,
            256,
            84,
            (0..256).map(group).collect(),
        );
        let skill = |index: usize| {
            let key = [21_u16, 22].get(index).copied().unwrap_or_default();
            let mut row = Vec::new();
            field(&mut row, 0xE6A3_A9B0, &key.to_le_bytes());
            field(&mut row, 0xCC03_F7B1, &[u8::from(key != 0)]);
            field(&mut row, 0x5E29_6F9C, &[0]);
            field(&mut row, 0xC573_E184, &[0; 2]);
            field(&mut row, 0x5EA8_3962, &[0; 2]);
            field(&mut row, 0x0474_B37D, &[0; 8]);
            row
        };
        table(
            &mut save,
            0x9BB2_31A2,
            2000,
            64,
            (0..2000).map(skill).collect(),
        );
        let item = |index: usize| {
            let key = if index == 0 { 12_u16 } else { 0 };
            let held = u8::from(key != 0);
            let mut row = Vec::new();
            field(&mut row, 0x08F3_C003, &key.to_le_bytes());
            for (tag, value) in [
                (0xD2E0_9428, held),
                (0xACAC_991F, held),
                (0xE765_F774, 0),
                (0x30DE_B57F, 0),
                (0x6294_717A, 0),
                (0x386E_76A3, 0x40),
            ] {
                field(&mut row, tag, &[value]);
            }
            row
        };
        table(
            &mut save,
            0xB480_1375,
            4096,
            64,
            (0..4096).map(item).collect(),
        );
        let recipe = |index: usize| {
            let key = if index == 0 { 41_u32 } else { 0 };
            let mut row = Vec::new();
            field(&mut row, 0xBCD7_2D03, &key.to_le_bytes());
            field(&mut row, 0x4CE8_906D, &[u8::from(key != 0)]);
            for tag in [0x0B2F_24AB, 0x0F33_9BDA, 0x86FA_E6EA] {
                field(&mut row, tag, &[0]);
            }
            row
        };
        table(
            &mut save,
            0x82D5_47D1,
            2000,
            48,
            (0..2000).map(recipe).collect(),
        );
        save.extend(0x122C_2F69_u32.to_le_bytes());
        save
    }

    #[test]
    fn reads_every_collection_and_its_states() {
        let result = analyze(&sample(), CATALOG).unwrap().unwrap();
        assert!(!result.older_save);
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "older_save": false,
                "wraiths": [{"key":17937,"defeated":true,"counts":[2,0,1,0]},
                    {"key":57241,"defeated":false,"counts":[0,0,0,0]}],
                // The second book teaches two skills and only one is known.
                "books": [{"key":11,"state":"learned"},{"key":12,"state":"unread"},
                    {"key":13,"state":"missing"}],
                "texts": [{"key":31,"unlocked":true},{"key":32,"unlocked":false}],
            })
        );
    }

    #[test]
    fn an_unreadable_table_is_not_missing_progress() {
        for tag in [0x5368_AEC5_u32, 0x9BB2_31A2, 0xB480_1375, 0x82D5_47D1] {
            let mut save = sample();
            let at = save
                .windows(4)
                .position(|window| window == tag.to_le_bytes())
                .unwrap();
            // Break the first field tag of the first row.
            save[at + 12] ^= 1;
            assert!(analyze(&save, CATALOG).unwrap().is_none(), "{tag:#x}");
        }
    }

    #[test]
    fn an_earlier_save_is_marked() {
        let mut save = sample();
        save[8..12].copy_from_slice(&0x0202_0000_u32.to_le_bytes());
        assert!(analyze(&save, CATALOG).unwrap().unwrap().older_save);
    }
}
