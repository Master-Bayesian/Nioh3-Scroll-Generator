//! Item type classes from the shipped PC v2.02 item table.
//!
//! Row `+0x152` is the item id and `+0x15C` its type class: one value per
//! weapon type, per armour slot and weight, accessories and soul cores. A few
//! rows store another value there, so only small classes are kept; the rest
//! stay unknown rather than guessed.

use nioh3_save::character::{ItemContainer, ItemQuantityBounds};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// Largest value treated as a type class.
const MAX_TYPE_CLASS: u32 = 64;

#[derive(Clone, Copy)]
struct ItemMetadata {
    type_class: Option<u32>,
    carry_cap: u32,
}

static ITEM_METADATA: OnceLock<BTreeMap<u16, ItemMetadata>> = OnceLock::new();

fn load(data_root: &Path) -> BTreeMap<u16, ItemMetadata> {
    let mut kinds = BTreeMap::new();
    let Ok(resource) = nioh3_data::load_effect_resource_for_file_version(data_root, (2, 0, 2, 0))
    else {
        return kinds;
    };
    for index in 0..resource.item.row_count() {
        let Some(row) = resource.item.row(index) else {
            continue;
        };
        if row.len() < 0x160 {
            continue;
        }
        let id = u16::from_le_bytes([row[0x152], row[0x153]]);
        if id != 0 {
            kinds.insert(id, metadata(row));
        }
    }
    kinds
}

fn metadata(row: &[u8]) -> ItemMetadata {
    let class = crate::pc30001::long(row, 0x15c);
    ItemMetadata {
        type_class: (class <= MAX_TYPE_CLASS).then_some(class),
        // The little-endian u32 at +0x100 is the held stack cap in both
        // the shipped PC 2.x table and installed PC 3.x archive 03 member 282.
        carry_cap: crate::pc30001::long(row, 0x100),
    }
}

fn shipped_metadata(data_root: &Path, item_id: u16) -> Option<ItemMetadata> {
    ITEM_METADATA
        .get_or_init(|| load(data_root))
        .get(&item_id)
        .copied()
}

/// The type class of `item_id`, when the shipped table names one.
pub fn type_class(data_root: &Path, item_id: u16) -> Option<u32> {
    shipped_metadata(data_root, item_id)?.type_class
}

pub(crate) fn installed_class(e: &crate::pc30001::Equipment, item_id: u16) -> Option<u32> {
    if item_id == 0 {
        return None;
    }
    metadata(e.r.item(item_id).ok()?).type_class
}

pub(crate) fn quantity_bounds(
    data_root: &Path,
    installed: Option<&crate::pc30001::Equipment>,
    container: ItemContainer,
    record: &[u8],
) -> ItemQuantityBounds {
    match container {
        ItemContainer::Held => {
            let item_id = crate::pc30001::word(record, 0);
            let entry = match installed {
                Some(e) => e.r.item(item_id).ok().map(|row| metadata(row)),
                None => shipped_metadata(data_root, item_id),
            };
            ItemQuantityBounds::Held {
                carry_cap: entry.map(|item| item.carry_cap),
            }
        }
        ItemContainer::Storage => ItemQuantityBounds::Storage,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const MATERIALS: [u16; 7] = [5982, 16113, 39143, 44701, 44715, 45963, 52758];

    #[test]
    #[allow(clippy::unwrap_used)]
    fn item_count_edits_respect_the_shipped_carry_cap_and_storage_width() {
        use nioh3_save::character::{
            item_quantity, patch_item_quantity, ITEM_RECORD_BYTES, ITEM_WIDE_COUNT_FLAG,
        };

        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut record = [0; ITEM_RECORD_BYTES];
        record[..2].copy_from_slice(&1434u16.to_le_bytes());
        record[4..8].copy_from_slice(&5u32.to_le_bytes());
        record[0x18..0x1c].copy_from_slice(&ITEM_WIDE_COUNT_FLAG.to_le_bytes());
        let held = quantity_bounds(&data, None, ItemContainer::Held, &record);
        assert_eq!(
            crate::save_app::item_json(ItemContainer::Held, 53, &record, &data, None)["limit"],
            5
        );
        for count in 0..=5 {
            assert_eq!(
                item_quantity(&patch_item_quantity(&record, count, held).unwrap()),
                Some(count)
            );
        }
        assert!(patch_item_quantity(&record, 6, held)
            .unwrap_err()
            .to_string()
            .contains("limit of 5"));
        let storage = quantity_bounds(&data, None, ItemContainer::Storage, &record);
        assert_eq!(
            crate::save_app::item_json(ItemContainer::Storage, 7, &record, &data, None)["limit"],
            u32::MAX
        );
        assert_eq!(
            item_quantity(&patch_item_quantity(&record, 9_328, storage).unwrap()),
            Some(9_328)
        );

        for id in MATERIALS {
            record[..2].copy_from_slice(&id.to_le_bytes());
            let held = quantity_bounds(&data, None, ItemContainer::Held, &record);
            assert_eq!(
                held,
                ItemQuantityBounds::Held {
                    carry_cap: Some(99_999_999)
                }
            );
            for bounds in [held, storage] {
                let replacement = patch_item_quantity(&record, 95_000_000, bounds).unwrap();
                assert_eq!(item_quantity(&replacement), Some(95_000_000));
            }
            assert!(patch_item_quantity(&record, 100_000_000, held).is_err());
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn installed_item_table_has_the_same_caps() {
        let Some(path) = crate::pc30001_test_input::game() else {
            return;
        };
        let resources = nioh3_pc30001::Resources::load(&path).unwrap();
        assert_eq!(metadata(resources.item(1434).unwrap()).carry_cap, 5);
        for id in MATERIALS {
            assert_eq!(metadata(resources.item(id).unwrap()).carry_cap, 99_999_999);
        }
    }

    #[test]
    fn shipped_items_name_their_type_class() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        // 甲斐国江 (a katana), a Bloodedge Demon soul core, White Camellia Hairpin.
        assert_eq!(type_class(&data, 0x8D5B), Some(0));
        assert_eq!(type_class(&data, 0x6D36), Some(54));
        assert_eq!(type_class(&data, 0xAF66), Some(40));
        assert_eq!(type_class(&data, 0x0000), None);
    }
}
