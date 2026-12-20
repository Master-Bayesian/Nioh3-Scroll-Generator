//! Protection and favourite marks shared by save and live equipment review.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::{
    equipment_is_worn, equipment_slot_is_empty, EQUIPMENT_RECORD_BYTES, EQUIPMENT_SLOT_COUNT,
};
use crate::layout::{
    record_marks, set_record_marks, STOREHOUSE_EQUIPMENT_STRIDE, USER_SAVE_BYTES, USER_SAVE_MAGIC,
};
use crate::{patch_user_checksum, SaveReadError, UserLayout};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlockOptions {
    pub include_bag: bool,
    pub include_storehouse: bool,
    #[serde(default = "exclude_equipped_by_default")]
    pub exclude_equipped: bool,
    #[serde(default)]
    pub also_remove_favorite: bool,
}

const fn exclude_equipped_by_default() -> bool {
    true
}

impl UnlockOptions {
    /// Only protected, occupied equipment is eligible. Storehouse records do
    /// not have the two equipment-set words carried by Bag records.
    pub fn targets(self, record: &[u8], storehouse: bool) -> bool {
        let selected = if storehouse {
            self.include_storehouse
        } else {
            self.include_bag && (!self.exclude_equipped || !equipment_is_worn(record))
        };
        selected
            && !equipment_slot_is_empty(record)
            && record_marks(record).is_some_and(|m| m.locked)
    }

    pub fn clear_marks(self, record: &mut [u8]) {
        set_record_marks(
            record,
            Some(false),
            self.also_remove_favorite.then_some(false),
        );
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct UnlockCounts {
    pub bag_unequipped_locked: usize,
    pub bag_unequipped_favorite: usize,
    pub equipped_locked: usize,
    pub equipped_favorite: usize,
    pub storehouse_locked: usize,
    pub storehouse_favorite: usize,
    pub storehouse_verified: bool,
}

pub fn scan_records(bag: &[u8], storehouse: Option<&[u8]>) -> UnlockCounts {
    let mut counts = UnlockCounts {
        storehouse_verified: storehouse.is_some(),
        ..UnlockCounts::default()
    };
    for record in bag.as_chunks::<EQUIPMENT_RECORD_BYTES>().0 {
        let Some(marks) = record_marks(record).filter(|_| !equipment_slot_is_empty(record)) else {
            continue;
        };
        if equipment_is_worn(record) {
            counts.equipped_locked += usize::from(marks.locked);
            counts.equipped_favorite += usize::from(marks.favorite);
        } else {
            counts.bag_unequipped_locked += usize::from(marks.locked);
            counts.bag_unequipped_favorite += usize::from(marks.favorite);
        }
    }
    for record in storehouse
        .unwrap_or_default()
        .as_chunks::<STOREHOUSE_EQUIPMENT_STRIDE>()
        .0
    {
        if let Some(marks) = record_marks(record).filter(|_| !equipment_slot_is_empty(record)) {
            counts.storehouse_locked += usize::from(marks.locked);
            counts.storehouse_favorite += usize::from(marks.favorite);
        }
    }
    counts
}

pub(super) fn regions(plain: &[u8]) -> Result<(Range<usize>, Option<Range<usize>>), SaveReadError> {
    if plain.len() != USER_SAVE_BYTES || !plain.starts_with(USER_SAVE_MAGIC) {
        return Err(SaveReadError::InvalidTransform {
            message: "Equipment unlock requires a complete USER save".into(),
        });
    }
    let layout = UserLayout::detect(plain)?;
    let bag = layout.equipment_start();
    Ok((
        bag..bag + EQUIPMENT_SLOT_COUNT * EQUIPMENT_RECORD_BYTES,
        layout.storehouse_equipment(plain),
    ))
}

pub fn preview(plain: &[u8]) -> Result<UnlockCounts, SaveReadError> {
    let (bag, storehouse) = regions(plain)?;
    Ok(scan_records(
        &plain[bag],
        storehouse.map(|range| &plain[range]),
    ))
}

/// Apply selected protection changes and repair the USER checksum once.
pub fn clear(plain: &mut [u8], options: UnlockOptions) -> Result<(u32, u32), SaveReadError> {
    let (bag, storehouse) = regions(plain)?;
    if options.include_storehouse && storehouse.is_none() {
        return Err(SaveReadError::InvalidTransform {
            message: "Storehouse equipment layout is unverified".into(),
        });
    }

    for (range, stride, is_storehouse) in [
        (Some(bag), EQUIPMENT_RECORD_BYTES, false),
        (storehouse, STOREHOUSE_EQUIPMENT_STRIDE, true),
    ] {
        if let Some(range) = range {
            for record in plain[range].chunks_exact_mut(stride) {
                if options.targets(record, is_storehouse) {
                    options.clear_marks(record);
                }
            }
        }
    }
    patch_user_checksum(plain)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::codec::{verify_user_checksum, USER_CHECKSUM_VALUE_OFFSET};
    use crate::layout::{STOREHOUSE_EQUIPMENT_SLOTS, STOREHOUSE_EQUIPMENT_TAG};

    pub(in crate::character) fn fixture(
        layout: UserLayout,
    ) -> Result<(Vec<u8>, usize), SaveReadError> {
        let mut plain = vec![0; USER_SAVE_BYTES];
        plain[..6].copy_from_slice(USER_SAVE_MAGIC);
        let storehouse = match layout {
            UserLayout::Legacy => 0x18_D75A,
            UserLayout::Pc30001 => {
                for (offset, value) in [
                    (8, 0x0300_0001u32),
                    (0x15c, 0x0300_0001),
                    (0x14, 0x0110_0001),
                    (0x18, 0x158),
                    (0x1c, 0x0090_0058),
                    (layout.inventory_key() - 8, 0xAD86_91AB),
                    (layout.inventory_key() - 4, 4),
                    (layout.generation_serial() - 8, 0x7BF6_F8B4),
                    (layout.generation_serial() - 4, 8),
                ] {
                    plain[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                }
                for (offset, tag, size) in [
                    (layout.scroll_start(), 0xD73A_7C7F, 0x16A80),
                    (layout.equipment_start(), 0x938A_61DD, 0x927C0),
                    (
                        layout.item_start(super::super::ItemContainer::Held),
                        0xE255_E585,
                        0x54F60,
                    ),
                    (
                        layout.item_start(super::super::ItemContainer::Storage),
                        0x7E3D_5D38,
                        0x16A80,
                    ),
                ] {
                    frame(&mut plain, offset, tag, size);
                }
                0x18_D9FA
            }
        };
        frame(
            &mut plain,
            storehouse,
            STOREHOUSE_EQUIPMENT_TAG,
            (STOREHOUSE_EQUIPMENT_SLOTS * STOREHOUSE_EQUIPMENT_STRIDE) as u32,
        );
        let bag = layout.equipment_start();
        for offset in [bag, bag + EQUIPMENT_RECORD_BYTES, storehouse] {
            plain[offset] = 42;
            plain[offset + 0x18] = 0x85;
            plain[offset + 0x19] = 0xAB;
            plain[offset + 0x1A] = 0x32;
            plain[offset + 0x1B] = 0x40;
            plain[offset + 0x12] = 0x34;
            plain[offset + 0x44] = 0x56;
        }
        for offset in super::super::EQUIPMENT_SET_OFFSETS {
            plain[bag + offset] = 0x11;
        }
        plain[storehouse + STOREHOUSE_EQUIPMENT_STRIDE + 0x18] = 0x04;
        patch_user_checksum(&mut plain)?;
        Ok((plain, storehouse))
    }

    fn frame(plain: &mut [u8], offset: usize, tag: u32, size: u32) {
        for (at, value) in [
            (offset - 12, tag),
            (offset - 8, size + 4),
            (offset - 4, size),
        ] {
            plain[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    #[test]
    fn equipment_unlock_round_trip_preserves_payload_and_checksum() -> Result<(), SaveReadError> {
        for layout in [UserLayout::Legacy, UserLayout::Pc30001] {
            let (original, storehouse) = fixture(layout)?;
            let bag = layout.equipment_start();
            assert_eq!(
                preview(&original)?,
                UnlockCounts {
                    bag_unequipped_locked: 1,
                    bag_unequipped_favorite: 1,
                    equipped_locked: 1,
                    equipped_favorite: 1,
                    storehouse_locked: 1,
                    storehouse_favorite: 1,
                    storehouse_verified: true,
                }
            );
            for also_remove_favorite in [false, true] {
                let mut edited = original.clone();
                clear(
                    &mut edited,
                    UnlockOptions {
                        include_bag: true,
                        include_storehouse: true,
                        exclude_equipped: !also_remove_favorite,
                        also_remove_favorite,
                    },
                )?;
                verify_user_checksum(&edited)?;
                let counts = preview(&edited)?;
                assert_eq!(counts.bag_unequipped_locked, 0);
                assert_eq!(counts.storehouse_locked, 0);
                assert_eq!(counts.equipped_locked, usize::from(!also_remove_favorite));
                assert_eq!(
                    counts.bag_unequipped_favorite,
                    usize::from(!also_remove_favorite)
                );
                assert_eq!(
                    counts.storehouse_favorite,
                    usize::from(!also_remove_favorite)
                );
                let checksum = USER_CHECKSUM_VALUE_OFFSET..USER_CHECKSUM_VALUE_OFFSET + 4;
                let mut expected = original.clone();
                for base in [
                    Some(bag),
                    Some(storehouse),
                    also_remove_favorite.then_some(bag + EQUIPMENT_RECORD_BYTES),
                ]
                .into_iter()
                .flatten()
                {
                    expected[base + 0x18] &= !0x04;
                    if also_remove_favorite {
                        expected[base + 0x1A] &= !0x02;
                    }
                }
                expected[checksum.clone()].copy_from_slice(&edited[checksum]);
                assert!(
                    expected == edited,
                    "only reviewed marks and checksum can change"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn equipment_unlock_invalid_tag_or_lengths_only_disables_storehouse(
    ) -> Result<(), SaveReadError> {
        for layout in [UserLayout::Legacy, UserLayout::Pc30001] {
            let (original, storehouse) = fixture(layout)?;
            for offset in [storehouse - 12, storehouse - 8, storehouse - 4] {
                let mut edited = original.clone();
                edited[offset] ^= 1;
                let counts = preview(&edited)?;
                assert!(!counts.storehouse_verified);
                assert_eq!(counts.bag_unequipped_locked, 1);
                let options = UnlockOptions {
                    include_bag: true,
                    include_storehouse: true,
                    exclude_equipped: true,
                    also_remove_favorite: false,
                };
                let invalid = edited.clone();
                assert!(clear(&mut edited, options).is_err());
                assert!(edited == invalid);
                clear(
                    &mut edited,
                    UnlockOptions {
                        include_storehouse: false,
                        ..options
                    },
                )?;
                verify_user_checksum(&edited)?;
                assert_eq!(preview(&edited)?.bag_unequipped_locked, 0);
                assert!(
                    edited[storehouse..storehouse + STOREHOUSE_EQUIPMENT_STRIDE]
                        == original[storehouse..storehouse + STOREHOUSE_EQUIPMENT_STRIDE]
                );
            }
        }
        Ok(())
    }
}
