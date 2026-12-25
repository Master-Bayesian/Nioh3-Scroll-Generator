//! User-save inventory addressing. Executable version and on-disk revision are
//! independent. A running update can have an old main file and a new backup.
use crate::character::{
    ItemContainer, EQUIPMENT_GROUP_OFFSET, EQUIPMENT_RECORD_BYTES, EQUIPMENT_SLOT_COUNT,
    ITEM_RECORD_BYTES, NEXT_GENERATION_SERIAL_OFFSET, NEXT_INVENTORY_KEY_OFFSET,
};
use crate::error::SaveReadError;
use crate::layout::{
    SCROLL_GROUP_OFFSET, SCROLL_RECORD_BYTES, SCROLL_SLOT_COUNT, STOREHOUSE_EQUIPMENT_SLOTS,
    STOREHOUSE_EQUIPMENT_STRIDE, STOREHOUSE_EQUIPMENT_TAG, USER_SAVE_BYTES, USER_SAVE_MAGIC,
};

/// Two validated inventory layouts. This does not authorize a generation engine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserLayout {
    Legacy,
    Pc30001,
}

pub const PC30001_REVISION: u32 = 0x0300_0001;
pub const PC30101_REVISION: u32 = 0x0301_0001;

fn invalid(message: &str) -> SaveReadError {
    SaveReadError::InvalidTransform {
        message: format!("SAVE_LAYOUT_UNSUPPORTED: {message}"),
    }
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)?
        .try_into()
        .ok()
        .map(u32::from_le_bytes)
}

fn has_array(bytes: &[u8], start: usize, tag: u32, size: usize) -> bool {
    word(bytes, start - 12) == Some(tag)
        && word(bytes, start - 8) == Some((size + 4) as u32)
        && word(bytes, start - 4) == Some(size as u32)
        && bytes.get(start..start + size).is_some()
}

impl UserLayout {
    /// Select from the two independent version words before decoding an
    /// inventory. Old zero-initialized model buffers use legacy geometry.
    pub fn detect(bytes: &[u8]) -> Result<Self, SaveReadError> {
        let header = word(bytes, 8).unwrap_or_default();
        let body = word(bytes, 0x15c).unwrap_or_default();
        if header != body {
            return Err(invalid("revision words disagree"));
        }
        let layout = match header {
            0 | 0x0200_0002 | 0x0201_0000 | 0x0202_0000 => Self::Legacy,
            PC30001_REVISION | PC30101_REVISION => Self::Pc30001,
            _ => return Err(invalid("unknown user save revision")),
        };
        if layout == Self::Legacy {
            if word(bytes, Self::Pc30001.scroll_start() - 12) == Some(0xD73A_7C7F)
                && word(bytes, Self::Pc30001.equipment_start() - 12) == Some(0x938A_61DD)
            {
                return Err(invalid("new inventory with legacy revision"));
            }
            return Ok(layout);
        }
        if bytes.len() != USER_SAVE_BYTES
            || !bytes.starts_with(USER_SAVE_MAGIC)
            || word(bytes, 0x14) != Some(0x0110_0001)
            || word(bytes, 0x18) != Some(0x158)
            || word(bytes, 0x1c) != Some(0x0090_0058)
        {
            return Err(invalid("invalid PC 3.00.01 header"));
        }
        let key = layout.inventory_key();
        let serial = layout.generation_serial();
        if !has_array(
            bytes,
            layout.scroll_start(),
            0xD73A_7C7F,
            SCROLL_SLOT_COUNT * SCROLL_RECORD_BYTES,
        ) || !has_array(
            bytes,
            layout.equipment_start(),
            0x938A_61DD,
            EQUIPMENT_SLOT_COUNT * EQUIPMENT_RECORD_BYTES,
        ) || !has_array(
            bytes,
            layout.item_start(ItemContainer::Held),
            0xE255_E585,
            ItemContainer::Held.slots() * ITEM_RECORD_BYTES,
        ) || !has_array(
            bytes,
            layout.item_start(ItemContainer::Storage),
            0x7E3D_5D38,
            ItemContainer::Storage.slots() * ITEM_RECORD_BYTES,
        ) || word(bytes, key - 8) != Some(0xAD86_91AB)
            || word(bytes, key - 4) != Some(4)
            || word(bytes, serial - 8) != Some(0x7BF6_F8B4)
            || word(bytes, serial - 4) != Some(8)
        {
            return Err(invalid("inventory tags or lengths do not match PC 3.00.01"));
        }
        Ok(layout)
    }

    pub const fn scroll_start(self) -> usize {
        match self {
            Self::Legacy => SCROLL_GROUP_OFFSET,
            Self::Pc30001 => 0x17_6F6E,
        }
    }
    pub const fn equipment_start(self) -> usize {
        match self {
            Self::Legacy => EQUIPMENT_GROUP_OFFSET,
            Self::Pc30001 => 0x27_0306,
        }
    }
    /// Storehouse is optional even on recognized save revisions. Expose a range
    /// only when the complete array framing matches the detected layout.
    pub fn storehouse_equipment(self, bytes: &[u8]) -> Option<std::ops::Range<usize>> {
        let start = match self {
            Self::Legacy => 0x18_D75A,
            Self::Pc30001 => 0x18_D9FA,
        };
        let size = STOREHOUSE_EQUIPMENT_SLOTS * STOREHOUSE_EQUIPMENT_STRIDE;
        has_array(bytes, start, STOREHOUSE_EQUIPMENT_TAG, size).then_some(start..start + size)
    }

    pub const fn item_start(self, c: ItemContainer) -> usize {
        match (self, c) {
            (Self::Legacy, container) => container.save_offset(),
            (Self::Pc30001, ItemContainer::Held) => 0x30_2AD2,
            (Self::Pc30001, ItemContainer::Storage) => 0x35_7A3E,
        }
    }
    pub const fn inventory_key(self) -> usize {
        match self {
            Self::Legacy => NEXT_INVENTORY_KEY_OFFSET,
            Self::Pc30001 => 0x36_E4C6,
        }
    }
    pub const fn generation_serial(self) -> usize {
        match self {
            Self::Legacy => NEXT_GENERATION_SERIAL_OFFSET,
            Self::Pc30001 => 0x36_E4D2,
        }
    }
    pub const fn scroll(self, slot: usize) -> Option<usize> {
        if slot < SCROLL_SLOT_COUNT {
            Some(self.scroll_start() + slot * SCROLL_RECORD_BYTES)
        } else {
            None
        }
    }
    pub const fn equipment(self, slot: usize) -> Option<usize> {
        if slot < EQUIPMENT_SLOT_COUNT {
            Some(self.equipment_start() + slot * EQUIPMENT_RECORD_BYTES)
        } else {
            None
        }
    }
    /// The record kind remains distinct even where two kinds use the same
    /// difficulty input. The verified consumers only accept known kinds here.
    pub fn difficulty(self, record_type: u16) -> Option<u8> {
        match (self, record_type) {
            (Self::Pc30001, 0xDD82 | 0xD523) => Some(4),
            _ => crate::transform::playthrough_of(record_type),
        }
    }
}
