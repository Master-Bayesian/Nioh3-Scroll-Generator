//! PC 3 item identities are shared across physical banks. Allocation ceilings
//! and key formats remain specific to the writer.
use super::*;
use crate::character::ItemContainer;
use crate::SaveReadError;

pub(super) const BANKS: [(u32, usize, usize); 6] = [
    (0x938a61dd, 2500, 240),
    (0xfe422a50, 4000, 232),
    (0xd73a7c7f, 400, 232),
    (0xe255e585, 1500, 232),
    (0x7e3d5d38, 400, 232),
    (0xbbfb81a6, cores::PREPARED_COUNT, cores::STRIDE_PREPARED),
];

pub(crate) fn serial(row: &[u8]) -> u64 {
    u64::from(u(row, 0x28)) | (u64::from(u(row, 0x2c)) << 32)
}

#[derive(Default)]
pub(crate) struct Occupied {
    serials: BTreeMap<u64, usize>,
    equipment_keys: BTreeSet<u32>,
}

impl Occupied {
    pub(crate) fn read(plain: &[u8]) -> std::result::Result<Self, SaveReadError> {
        let layout = UserLayout::detect(plain)?;
        let mut ids = Self::default();
        if layout == UserLayout::Legacy {
            return Ok(ids);
        }
        // The inventory reader validates four arrays independently of optional
        // storehouse and Prepared coverage. An unrelated missing group must
        // never hide a known identity or block the entire inventory.
        let ranges =
            selected_ranges(plain, |tag| tag == 0xbbfb81a6 || tag == 0xfe422a50).map_err(|_| {
                SaveReadError::AllocationValue {
                    field: "identity bank layout",
                }
            })?;
        for (tag, rows, stride) in BANKS {
            let start = match tag {
                0x938a61dd => layout.equipment_start(),
                0xd73a7c7f => layout.scroll_start(),
                0xe255e585 => layout.item_start(ItemContainer::Held),
                0x7e3d5d38 => layout.item_start(ItemContainer::Storage),
                _ if !ranges.contains_key(&tag) => continue,
                _ => {
                    group_range(&ranges, plain, tag, rows * stride, 1)
                        .map_err(|_| SaveReadError::AllocationValue {
                            field: "identity bank layout",
                        })?
                        .start
                }
            };
            let end = start + rows * stride;
            let bank = plain
                .get(start..end)
                .ok_or(SaveReadError::InventoryRegionTruncated {
                    needed: end,
                    actual: plain.len(),
                })?;
            for row in bank.chunks_exact(stride).filter(|r| s(r, 0) != 0) {
                *ids.serials.entry(serial(row)).or_default() += 1;
                if matches!(tag, 0x938a61dd | 0xfe422a50) {
                    ids.equipment_keys.insert(u(row, 0x1c));
                }
            }
        }
        Ok(ids)
    }

    pub(crate) fn contains(&self, id: u64) -> bool {
        self.serials.contains_key(&id)
    }

    pub(crate) fn has_equipment_key(&self, key: u32) -> bool {
        self.equipment_keys.contains(&key)
    }

    /// Only the new identities must have exactly one physical owner. Existing
    /// duplicates stay visible in review and are never renumbered here.
    pub(crate) fn verify(
        plain: &[u8],
        added: impl IntoIterator<Item = u64>,
    ) -> std::result::Result<(), SaveReadError> {
        if UserLayout::detect(plain)? == UserLayout::Legacy {
            return Ok(());
        }
        let after = Self::read(plain)?;
        for id in added {
            if id == 0 || after.serials.get(&id) != Some(&1) {
                return Err(SaveReadError::AllocationValue {
                    field: "generation serial",
                });
            }
        }
        Ok(())
    }
}
