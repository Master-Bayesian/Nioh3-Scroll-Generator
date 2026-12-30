//! Character currencies and owned equipment in a decrypted user save.
//!
//! The PC v2.02 character block is a tagged stream of `key u32 | width u32 |
//! value[width]` entries, so a currency is located by its key rather than by a
//! fixed offset; the key must occur exactly once with the expected width, or the
//! read fails closed. Owned equipment is a fixed array of `0xF0`-byte records
//! that is byte-identical to the live game's equipment container
//! (`docs/knowledge/V082_LIVE_CHARACTER_EQUIPMENT_RESEARCH_20260926.md`).

use crate::error::SaveReadError;

pub mod equipment_batch;
pub mod equipment_unlock;
use serde::{Deserialize, Serialize};

/// First byte of the owned-equipment array.
pub const EQUIPMENT_GROUP_OFFSET: usize = 0x27_0066;
/// One equipment record.
pub const EQUIPMENT_RECORD_BYTES: usize = 0xF0;
/// Slots in the owned-equipment array.
pub const EQUIPMENT_SLOT_COUNT: usize = 2500;
/// End of the owned-equipment array.
pub const EQUIPMENT_REGION_END: usize =
    EQUIPMENT_GROUP_OFFSET + EQUIPMENT_SLOT_COUNT * EQUIPMENT_RECORD_BYTES;

/// A character currency stored as a tagged 64-bit value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Currency {
    /// 精华 (Amrita).
    Amrita,
    /// 持有金钱.
    Gold,
}

impl Currency {
    pub const ALL: [Self; 2] = [Self::Amrita, Self::Gold];

    /// The tagged-stream key.
    pub const fn key(self) -> u32 {
        match self {
            Self::Amrita => 0x13B4_3052,
            Self::Gold => 0x75AD_54DF,
        }
    }

    /// Stable wire name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Amrita => "amrita",
            Self::Gold => "gold",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.label() == label)
    }
}

/// Width of a currency value in the tagged stream.
pub const CURRENCY_WIDTH: usize = 8;

/// Offset of the value bytes of the only `key` entry with `width` bytes.
pub fn tagged_value_offset(plain: &[u8], key: u32, width: usize) -> Result<usize, SaveReadError> {
    let mut needle = [0u8; 8];
    needle[..4].copy_from_slice(&key.to_le_bytes());
    needle[4..].copy_from_slice(&(width as u32).to_le_bytes());
    let mut found = None;
    let mut start = 0;
    while let Some(position) = find(&plain[start..], &needle) {
        let entry = start + position;
        if found.is_some() {
            return Err(SaveReadError::InvalidTransform {
                message: format!("tagged key {key:#010x} occurs more than once"),
            });
        }
        found = Some(entry);
        start = entry + 1;
    }
    let entry = found.ok_or_else(|| SaveReadError::InvalidTransform {
        message: format!("tagged key {key:#010x} with width {width} is not present"),
    })?;
    let value = entry + needle.len();
    if value + width > plain.len() {
        return Err(SaveReadError::FieldOutOfRange {
            offset: value,
            width,
        });
    }
    Ok(value)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Offset of one currency value.
pub fn currency_offset(plain: &[u8], currency: Currency) -> Result<usize, SaveReadError> {
    tagged_value_offset(plain, currency.key(), CURRENCY_WIDTH)
}

/// The stored value of one currency.
pub fn read_currency(plain: &[u8], currency: Currency) -> Result<u64, SaveReadError> {
    let offset = currency_offset(plain, currency)?;
    let mut value = [0u8; CURRENCY_WIDTH];
    value.copy_from_slice(&plain[offset..offset + CURRENCY_WIDTH]);
    Ok(u64::from_le_bytes(value))
}

/// First byte of one equipment slot.
pub const fn equipment_offset(slot_index: usize) -> Option<usize> {
    if slot_index < EQUIPMENT_SLOT_COUNT {
        Some(EQUIPMENT_GROUP_OFFSET + slot_index * EQUIPMENT_RECORD_BYTES)
    } else {
        None
    }
}

/// One equipment record.
pub fn equipment_record(plain: &[u8], slot_index: usize) -> Result<&[u8], SaveReadError> {
    let offset = crate::UserLayout::detect(plain)?
        .equipment(slot_index)
        .ok_or(SaveReadError::SlotIndex { index: slot_index })?;
    plain.get(offset..offset + EQUIPMENT_RECORD_BYTES).ok_or(
        SaveReadError::InventoryRegionTruncated {
            needed: offset + EQUIPMENT_RECORD_BYTES,
            actual: plain.len(),
        },
    )
}

/// A free equipment slot keeps its template tail but has item id zero.
pub fn equipment_slot_is_empty(record: &[u8]) -> bool {
    record.len() < 2 || u16::from_le_bytes([record[0], record[1]]) == 0
}

/// Record `+0xE8` and `+0xEC` (u32): the item's position in each of the two
/// equipment sets, or this value when that set does not wear it (PC v2.02,
/// live: swapping one helmet per set changed only these words).
pub const EQUIPMENT_NOT_WORN: u32 = 0x11;
/// The two equipment-set position words.
pub const EQUIPMENT_SET_OFFSETS: [usize; 2] = [0xE8, 0xEC];

/// Whether either equipment set wears this record.
pub fn equipment_is_worn(record: &[u8]) -> bool {
    record.len() >= EQUIPMENT_RECORD_BYTES
        && EQUIPMENT_SET_OFFSETS
            .iter()
            .any(|offset| u32_at(record, *offset) != EQUIPMENT_NOT_WORN)
}

/// Bytes of each effect entry a free slot keeps from its last item; the game
/// never clears them (1,094 free slots of a live PC v2.02 inventory differ
/// only there).
const FREE_SLOT_KEPT_ENTRY_BYTES: [usize; 6] = [0x2, 0x3, 0xE, 0xF, 0x12, 0x13];

/// The record as the game leaves a slot it frees: item id zero, every field
/// cleared to the free-slot values, each effect entry emptied and both
/// equipment-set words set to "not worn". A worn or already free record is
/// refused; the running game still shows a worn item in its equipment sets.
pub fn free_equipment_slot(record: &[u8]) -> Result<Vec<u8>, SaveReadError> {
    equipment_fields(record)?;
    if equipment_is_worn(record) {
        return Err(SaveReadError::InvalidTransform {
            message: "an equipped item cannot be removed".to_string(),
        });
    }
    free_equipment_slot_unequipping(record)
}

/// [`free_equipment_slot`] for a save file, where a worn item may go too.
///
/// This helper clears both inverse set words. Tagged saves also need the
/// forward-reference repair in `ActiveBank::Held` before commit.
pub fn free_equipment_slot_unequipping(record: &[u8]) -> Result<Vec<u8>, SaveReadError> {
    equipment_fields(record)?;
    if equipment_slot_is_empty(record) {
        return Err(SaveReadError::RecordTypeZero);
    }
    let mut freed = vec![0u8; EQUIPMENT_RECORD_BYTES];
    freed[0x0F] = 0x40;
    freed[0x18] = 0x02;
    freed[0x28..=0x30].fill(0xFF);
    for index in 0..EQUIPMENT_EFFECT_COUNT {
        let entry = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE;
        freed[entry + 4..entry + 8].fill(0xFF);
        for kept in FREE_SLOT_KEPT_ENTRY_BYTES {
            freed[entry + kept] = record[entry + kept];
        }
    }
    for offset in EQUIPMENT_SET_OFFSETS {
        freed[offset..offset + 4].copy_from_slice(&EQUIPMENT_NOT_WORN.to_le_bytes());
    }
    Ok(freed)
}

/// The save-wide u32 counter of the next equipment inventory key (`+0x1C`).
/// Native 0x54C380 and long-running PC v2.02 saves use values above u16;
/// the separate scroll inventory-key limit must not restrict equipment.
pub const NEXT_INVENTORY_KEY_OFFSET: usize = 0x36_E226;
/// The save-wide counter of the next generation serial (`+0x28`); opening a
/// shop advances it past its whole stock.
pub const NEXT_GENERATION_SERIAL_OFFSET: usize = 0x36_E232;

/// The counters the game takes a new equipment record's key and serial from.
pub fn equipment_counters(plain: &[u8]) -> Result<(u32, u32), SaveReadError> {
    let read = |offset: usize| {
        plain
            .get(offset..offset + 4)
            .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            .ok_or(SaveReadError::InventoryRegionTruncated {
                needed: offset + 4,
                actual: plain.len(),
            })
    };
    let layout = crate::UserLayout::detect(plain)?;
    Ok((
        read(layout.inventory_key())?,
        read(layout.generation_serial())?,
    ))
}

/// Reserve the complete ordered batch from one immutable snapshot.
/// The native equipment writer emits a zero upper word. Never wrap that
/// writer or silently truncate an observed 64-bit counter.
pub fn equipment_reservations(
    plain: &[u8],
    count: usize,
) -> Result<Vec<(u32, u32)>, SaveReadError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if count > EQUIPMENT_SLOT_COUNT {
        return Err(SaveReadError::AllocationExhausted {
            kind: "equipment slot",
        });
    }
    let layout = crate::UserLayout::detect(plain)?;
    let (mut key, mut serial) = equipment_counters(plain)?;
    if layout == crate::UserLayout::Pc30001
        && (serial == 0
            || plain[layout.generation_serial() + 4..layout.generation_serial() + 8] != [0; 4])
    {
        return Err(SaveReadError::AllocationValue {
            field: "generation serial",
        });
    }
    let occupied = crate::loadout::identity::Occupied::read(plain)?;
    let mut reservations = Vec::with_capacity(count);
    let successor = |n: u32| {
        n.checked_add(1).ok_or(SaveReadError::AllocationExhausted {
            kind: "generation serial",
        })
    };
    for _ in 0..count {
        while key != 0 && key != u32::MAX && occupied.has_equipment_key(key) {
            key += 1;
        }
        if key == 0 || key == u32::MAX {
            return Err(SaveReadError::AllocationExhausted {
                kind: "inventory key",
            });
        }
        while occupied.contains(u64::from(serial)) {
            serial = successor(serial)?;
        }
        reservations.push((key, serial));
        key += 1;
        serial = successor(serial)?;
    }
    Ok(reservations)
}

/// Where the game puts a new item: the first free slot after the occupied
/// tail (live purchase, PC v2.02), else the first free slot at all. Slots in
/// `taken` are treated as occupied.
pub fn next_free_equipment_slot(plain: &[u8], taken: &[usize]) -> Option<usize> {
    next_equipment_destination(plain, taken).ok().flatten()
}

pub fn next_equipment_destination(
    plain: &[u8],
    taken: &[usize],
) -> Result<Option<usize>, SaveReadError> {
    let referenced = crate::loadout::ActiveBank::Held.referenced(plain)?;
    let free = |slot: usize| {
        !taken.contains(&slot) && equipment_record(plain, slot).is_ok_and(equipment_slot_is_empty)
    };
    let tail = (0..EQUIPMENT_SLOT_COUNT).rev().find(|slot| !free(*slot));
    let after = tail.map_or(0, |slot| slot + 1);
    let next = (after..EQUIPMENT_SLOT_COUNT)
        .chain(0..after)
        .find(|slot| free(*slot) && !referenced.contains(slot));
    if next.is_none() && referenced.iter().any(|slot| free(*slot)) {
        return Err(SaveReadError::ActiveReference);
    }
    Ok(next)
}

/// The role an entry of a new record plays, which fixes its marker bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewEntryRole {
    Innate,
    Hell,
    Random,
    /// Entry `+0x0E` bit `0x02`; never carries a forge-material marker.
    Grace,
    /// Entry `+0x0E` bit `0x01` and the `+0x0D` marker `0x40`, as on every set
    /// entry of the owner's equipment.
    Set,
}

/// One effect entry of a new equipment record, markers already resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEquipmentEffect {
    pub role: NewEntryRole,
    pub effect_id: u32,
    pub value: u32,
    pub roll: u8,
    pub star: bool,
    pub skill_slot: bool,
    pub group: u16,
    pub category: u8,
}

pub use nioh3_domain::equipment_generation::SET_BONUS_PLUS_FLAG;

/// Everything a new equipment record is built from besides its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEquipment {
    pub item_id: u16,
    pub level: u16,
    pub plus: u16,
    pub rarity: u8,
    pub hell: bool,
    pub hell_skill: u16,
    pub enhanced_skill: Option<u16>,
    pub set_bonus_plus: bool,
    /// Record `+0x0C` (u16): Soul Core reroll counter (`word(record, 0x0C)`).
    /// Internal host-computed field; never exposed on frozen wire schemas.
    pub reroll_count: u16,
    pub effects: [Option<NewEquipmentEffect>; EQUIPMENT_EFFECT_COUNT],
}

/// Build a new equipment record over the free slot it will occupy.
///
/// The layout follows a record the game wrote for a purchase: item and
/// appearance, count 1, level and pre-forge level, `+0x18` flags with the new
/// marker (`0x82`, as on a fresh drop; `+0x1A` bit `0x10` for a hell weapon),
/// key, `+0x20 = 1`, a seed, the serial, rarity, the entries and both set
/// words `0x11`. Unused entries carry the empty id. Bytes the game leaves
/// undefined (entry `+0x0F`, for example) keep what the free slot holds.
pub fn build_equipment_record(
    free: &[u8],
    new: &NewEquipment,
    key: u32,
    serial: u32,
) -> Result<Vec<u8>, SaveReadError> {
    if free.len() != EQUIPMENT_RECORD_BYTES {
        return Err(SaveReadError::RecordLength {
            expected: EQUIPMENT_RECORD_BYTES,
            actual: free.len(),
        });
    }
    if !equipment_slot_is_empty(free) {
        return Err(SaveReadError::InvalidTransform {
            message: "a new item needs a free equipment slot".to_string(),
        });
    }
    if new.item_id == 0 {
        return Err(SaveReadError::InvalidTransform {
            message: "a new item needs an item id".to_string(),
        });
    }
    let mut record = free.to_vec();
    let put16 = |record: &mut Vec<u8>, offset: usize, value: u16| {
        record[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    };
    let put32 = |record: &mut Vec<u8>, offset: usize, value: u32| {
        record[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    };
    put16(&mut record, 0x00, new.item_id);
    put16(&mut record, 0x02, new.item_id);
    put16(&mut record, 0x04, 1);
    put16(&mut record, 0x06, new.level);
    put16(&mut record, 0x08, new.level);
    put16(&mut record, 0x0A, new.plus);
    put16(&mut record, 0x0C, new.reroll_count);
    record[0x0E] = 0;
    record[0x0F] = 0x40;
    put16(&mut record, 0x10, if new.hell { new.hell_skill } else { 0 });
    put16(
        &mut record,
        0x12,
        if new.hell {
            0
        } else {
            new.enhanced_skill.unwrap_or(0)
        },
    );
    put32(&mut record, 0x14, 0);
    put32(
        &mut record,
        0x18,
        0x82 | if new.hell { 0x10_0000 } else { 0 }
            | if new.set_bonus_plus {
                SET_BONUS_PLUS_FLAG
            } else {
                0
            },
    );
    put32(&mut record, 0x1C, key);
    put16(&mut record, 0x20, 1);
    // Any value is natural; derive it from the serial so a plan is repeatable.
    put16(
        &mut record,
        0x22,
        (serial.wrapping_mul(0x9E37_79B1) >> 16) as u16,
    );
    put32(&mut record, 0x24, 0);
    put32(&mut record, 0x28, serial);
    put32(&mut record, 0x2C, 0);
    record[0x30] = new.rarity;
    record[0x31..0x34].fill(0);
    for (index, effect) in new.effects.iter().enumerate() {
        let entry = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE;
        put32(&mut record, entry, 0);
        put32(&mut record, entry + 4, EMPTY_EFFECT_ID);
        put32(&mut record, entry + 8, 0);
        record[entry + 0x0C..entry + 0x0F].fill(0);
        record[entry + 0x10..entry + EQUIPMENT_EFFECT_STRIDE].fill(0);
        let Some(effect) = effect else {
            continue;
        };
        put16(&mut record, entry, effect.group);
        put32(&mut record, entry + 4, effect.effect_id);
        put32(&mut record, entry + 8, effect.value);
        record[entry + 0x0C] = effect.roll;
        let marker = if effect.role == NewEntryRole::Set {
            0x40
        } else {
            0
        };
        record[entry + 0x0D] = (effect.category & 0x3F) | marker;
        record[entry + 0x0E] = match effect.role {
            NewEntryRole::Set => 0x01,
            NewEntryRole::Grace => 0x02,
            NewEntryRole::Innate | NewEntryRole::Hell | NewEntryRole::Random => 0,
        } | if effect.star { 0x04 } else { 0 }
            | if effect.skill_slot { 0x40 } else { 0 };
    }
    for offset in EQUIPMENT_SET_OFFSETS {
        put32(&mut record, offset, EQUIPMENT_NOT_WORN);
    }
    equipment_fields(&record)?;
    Ok(record)
}

/// Turn a record the game's generator builds in memory (no serial) into the
/// record the inventory stores, over the free slot it will occupy.
///
/// The inventory adds what a drop gets on the way in: the new marker
/// (`+0x18` bit `0x80`), the key, the u32 serial (the in-memory `-1` above it
/// becomes zero) and both set words. Entry byte `+0x0F`, which the game leaves
/// undefined, keeps what the free slot holds.
pub fn build_generated_equipment_record(
    free: &[u8],
    generated: &[u8],
    key: u32,
    serial: u32,
) -> Result<Vec<u8>, SaveReadError> {
    for bytes in [free, generated] {
        if bytes.len() != EQUIPMENT_RECORD_BYTES {
            return Err(SaveReadError::RecordLength {
                expected: EQUIPMENT_RECORD_BYTES,
                actual: bytes.len(),
            });
        }
    }
    if !equipment_slot_is_empty(free) {
        return Err(SaveReadError::InvalidTransform {
            message: "a new item needs a free equipment slot".to_string(),
        });
    }
    let mut record = generated.to_vec();
    record[0x18] |= 0x80;
    record[0x1C..0x20].copy_from_slice(&key.to_le_bytes());
    record[0x28..0x2C].copy_from_slice(&serial.to_le_bytes());
    record[0x2C..0x30].fill(0);
    for index in 0..EQUIPMENT_EFFECT_COUNT {
        let undefined = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE + 0x0F;
        record[undefined] = free[undefined];
    }
    for offset in EQUIPMENT_SET_OFFSETS {
        record[offset..offset + 4].copy_from_slice(&EQUIPMENT_NOT_WORN.to_le_bytes());
    }
    equipment_fields(&record)?;
    Ok(record)
}

/// The difficulty the character is on and each difficulty's progress, which
/// the game's equipment generator reads (context `+0x20` / `+0x24`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationProgress {
    /// The current difficulty, 1..=5.
    pub difficulty: u8,
    /// Per difficulty (index 0 unused): the three progress counters.
    pub counters: [[u32; 8]; 3],
}

impl GenerationProgress {
    /// The generator's progress vector on one difficulty: the three counters
    /// and their maximum (+0x5592A4).
    pub fn progress(&self, difficulty: u8) -> [u32; 4] {
        let index = usize::from(difficulty).min(7);
        let [a, b, c] = self.counters.map(|counter| counter[index]);
        [a, b, c, a.max(b).max(c)]
    }

    /// Highest observed journey, including a current journey with no counters.
    pub fn highest_played(&self) -> u8 {
        self.difficulties()
            .into_iter()
            .max()
            .unwrap_or(self.difficulty)
    }

    /// Difficulties an item could have dropped on: the current one and every
    /// one with progress.
    pub fn difficulties(&self) -> Vec<u8> {
        (1..=5)
            .filter(|difficulty| {
                *difficulty == self.difficulty || self.progress(*difficulty)[3] > 0
            })
            .collect()
    }
}

/// Serialized field tags (name hash, payload size) of the progress object.
const DIFFICULTY_TAG: [u8; 8] = [0x59, 0xD3, 0xC2, 0xA6, 0x01, 0x00, 0x00, 0x00];
const COUNTER_TAGS: [[u8; 12]; 3] = [
    [0xF8, 0xEE, 0x5E, 0xD3, 0x24, 0, 0, 0, 0x08, 0, 0, 0],
    [0x21, 0xFD, 0xE5, 0xCE, 0x24, 0, 0, 0, 0x08, 0, 0, 0],
    [0x80, 0xD3, 0x87, 0xB6, 0x24, 0, 0, 0, 0x08, 0, 0, 0],
];

fn find_unique(plain: &[u8], tag: &[u8]) -> Option<usize> {
    let mut found = plain
        .windows(tag.len())
        .enumerate()
        .filter(|(_, window)| *window == tag);
    let (at, _) = found.next()?;
    found.next().is_none().then_some(at + tag.len())
}

/// Current learned skills from the PC 2.02 character save. The original
/// loader copies the record's first flag into the map read by the skill lottery.
pub fn learned_skill_keys(plain: &[u8]) -> Option<std::collections::BTreeSet<u16>> {
    const COUNT: usize = 2000;
    const STRIDE: usize = 64;
    const FIELDS: [(u32, usize); 6] = [
        (0xE6A3_A9B0, 2),
        (0xCC03_F7B1, 1),
        (0x5E29_6F9C, 1),
        (0xC573_E184, 2),
        (0x5EA8_3962, 2),
        (0x0474_B37D, 8),
    ];
    let header = [0x9BB2_31A2, (4 + COUNT * STRIDE) as u32, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &header)?;
    let mut learned = std::collections::BTreeSet::new();
    for row in plain.get(at..at + COUNT * STRIDE)?.as_chunks::<STRIDE>().0 {
        let mut field = 0;
        for (key, width) in FIELDS {
            if row[field..field + 4] != key.to_le_bytes()
                || row[field + 4..field + 8] != (width as u32).to_le_bytes()
            {
                return None;
            }
            field += 8 + width;
        }
        let key = u16::from_le_bytes(row[8..10].try_into().ok()?);
        // The native loader skips key zero and replaces an existing node's value.
        match (key, row[18]) {
            (0, _) => {}
            (_, 0) => {
                learned.remove(&key);
            }
            (_, _) => {
                learned.insert(key);
            }
        }
    }
    Some(learned)
}

/// Mission journal flags (`0x5E2C_51C8` -> `0xE2B8_A671`) consulted by native
/// `0x622B58` (`0x5556E0`) when checking unlearned skill prerequisites.
pub fn mission_journal_keys(plain: &[u8]) -> Option<std::collections::BTreeSet<u32>> {
    const COUNT: usize = 1048;
    const STRIDE: usize = 0x181;
    let tag = [0x5E2C_51C8u32, (4 + COUNT * STRIDE) as u32, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &tag)?;
    let mut keys = std::collections::BTreeSet::new();
    for row in plain.get(at..at + COUNT * STRIDE)?.as_chunks::<STRIDE>().0 {
        if row[0..4] != 0x1F49_B27Au32.to_le_bytes()
            || row[4..8] != 4u32.to_le_bytes()
            || row[12..16] != 0xE2B8_A671u32.to_le_bytes()
            || row[16..20] != 1u32.to_le_bytes()
        {
            return None;
        }
        let key = u32::from_le_bytes(row[8..12].try_into().ok()?);
        if key != 0 && row[20] != 0 {
            keys.insert(key);
        }
    }
    Some(keys)
}

/// Exact PC v2.02 admitted kind-2 skill keys for the marked slot of skill-restricted
/// accessories (`0x5531F0` / `0x5549E8` / `0x5545AC`), reconstructed from the save's
/// learned skills, mission journal flags, and historical DLC grant 8.
pub fn admitted_accessory_skills(plain: &[u8]) -> Option<std::collections::BTreeSet<u16>> {
    let learned = learned_skill_keys(plain)?;
    let missions = mission_journal_keys(plain).unwrap_or_default();
    let has_dlc8 = historical_content_grants(plain).is_some_and(|grants| grants[8] != 0);
    Some(
        nioh3_domain::equipment_generation::admitted_accessory_skills(
            &learned, &missions, has_dlc8,
        ),
    )
}

/// Independent character-local inputs consulted by equipment source witnesses.
pub struct EquipmentDropHistory {
    items: Option<EquipmentDropUnlocks>,
    grants: Option<[u8; 64]>,
    soul_groups: Option<Vec<u16>>,
    core_history: std::collections::BTreeMap<u16, SoulGroupHistory>,
    equipment_stats: Option<EquipmentStatistics>,
    soul_funds: Option<u32>,
    smith_manuals: Option<Vec<u16>>,
    active_stone: Option<(u8, u8)>,
    completed_stones: Option<[u32; 6]>,
    drop_settings: Option<[[bool; 3]; 8]>,
    reinforcement_rank: Option<u8>,
    world_seeds: Option<[u32; 8]>,
    completed_missions: std::collections::BTreeMap<u16, [bool; 8]>,
    maximum_challenge: Option<u16>,
    forge: Option<ForgeInventory>,
    admitted_skills: Option<std::collections::BTreeSet<u16>>,
}

/// Shrine tempering only consults discovery permissions, not the full drop history.
pub fn shrine_unlocked_groups(plain: &[u8]) -> Option<Vec<u16>> {
    group_permissions::<28, 2>(
        plain,
        0x1798_DF25,
        0xED43_7257,
        [0x7B34_5BC8, 0x664B_1257],
        1,
    )
}

impl EquipmentDropHistory {
    pub fn from_plain(plain: &[u8]) -> Self {
        Self {
            active_stone: active_stone_stage(plain),
            completed_stones: completed_stone_stages(plain),
            drop_settings: world_drop_settings(plain),
            world_seeds: saved_world_seeds(plain),
            reinforcement_rank: tagged_value_offset(plain, 0x382D_9CE4, 1)
                .ok()
                .and_then(|at| plain.get(at).copied())
                .filter(|rank| (1..=5).contains(rank)),
            completed_missions: completed_missions(plain).unwrap_or_default(),
            maximum_challenge: saved_maximum_challenge(plain),
            forge: ForgeInventory::from_plain(plain),
            admitted_skills: admitted_accessory_skills(plain),
            core_history: soul_group_history(plain).unwrap_or_default(),
            equipment_stats: EquipmentStatistics::from_plain(plain),
            soul_funds: tagged_value_offset(plain, 0x571E_4459, 4)
                .ok()
                .and_then(|at| plain.get(at..at + 4)?.try_into().ok())
                .map(u32::from_le_bytes)
                .filter(|value| *value <= 999_999_999),
            items: equipment_drop_unlocks(plain),
            grants: historical_content_grants(plain),
            soul_groups: shrine_unlocked_groups(plain),
            smith_manuals: group_permissions::<37, 3>(
                plain,
                0x341E_223E,
                0x96AC_D7CC,
                [0xEE2C_C422, 0x8589_DF24, 0x0933_6595],
                0,
            ),
        }
    }
    /// Class-three ordinary R4 drops consult the installed world's setting 0x7F.
    pub fn divine_drops(&self, class: u8) -> bool {
        self.drop_settings
            .and_then(|v| v.get(usize::from(class)).map(|page| page[0]))
            == Some(true)
    }

    pub fn completed_mission(&self, mission: u16, class: u8) -> bool {
        self.completed_missions
            .get(&mission)
            .and_then(|page| page.get(usize::from(class)))
            .copied()
            == Some(true)
    }

    /// Both normal missions can be replayed, and 19EA can supply its own
    /// independent 561 donor even after the character consumes an older one.
    pub fn can_reach_reward_mission(&self, class: u8) -> bool {
        class == 3
            && self.completed_mission(0x19EA, class)
            && self.previously_granted(8)
            && self
                .drop_settings
                .is_some_and(|pages| pages[usize::from(class)][1])
            && self
                .maximum_challenge
                .is_some_and(|level| level.saturating_add(30) >= 561)
    }

    pub fn mission_world_seed(&self, class: u8) -> Option<u32> {
        self.world_seeds?.get(usize::from(class)).copied()
    }

    pub fn reinforcement_rank(&self) -> Option<u8> {
        self.reinforcement_rank
    }

    pub fn core_drop_enabled(&self, class: u8) -> bool {
        self.drop_settings
            .and_then(|pages| pages.get(usize::from(class)).map(|p| p[2]))
            == Some(true)
    }

    pub fn equipment_stats(&self) -> Option<EquipmentStatistics> {
        self.equipment_stats
    }

    pub fn soul_group_history(&self, group: u16) -> Option<SoulGroupHistory> {
        self.core_history.get(&group).copied()
    }

    pub fn soul_funds(&self) -> Option<u32> {
        self.soul_funds
    }

    pub fn forge_inventory(&self) -> Option<&ForgeInventory> {
        self.forge.as_ref()
    }

    pub fn admitted_accessory_skills(&self) -> Option<&std::collections::BTreeSet<u16>> {
        self.admitted_skills.as_ref()
    }

    /// The stone cycle and stage the player has actually been allowed to select.
    pub fn stone_stages(&self, access: u8) -> Vec<(u8, u8)> {
        let mut stages = Vec::new();
        for cycle in 2..=access.min(5) {
            let cleared = self
                .completed_stones
                .as_ref()
                .map(|saved| saved[usize::from(cycle - 2)] as u8);
            let active = self
                .active_stone
                .filter(|&(c, _)| c == cycle)
                .map(|(_, s)| s);
            if let Some(max) = active.into_iter().chain(cleared).max() {
                stages.push((cycle, 0));
                if max > 0 {
                    stages.push((cycle, max));
                }
            }
        }
        stages
    }

    /// Current replacement permissions. Pickup can both set and clear these bits.
    pub fn soul_groups(&self) -> Option<&[u16]> {
        self.soul_groups.as_deref()
    }

    pub fn smith_manuals(&self) -> &[u16] {
        self.smith_manuals.as_deref().unwrap_or_default()
    }

    pub fn acquired(&self, id: u16) -> bool {
        self.items
            .as_ref()
            .is_some_and(|items| items.item_flags(id)[1])
    }
    /// Original setters can activate this character bit only after the native
    /// platform entitlement and installation check succeeds for the same ID.
    pub fn previously_granted(&self, id: u8) -> bool {
        self.grants.as_ref().and_then(|g| g.get(usize::from(id))) == Some(&1)
    }
}

/// Original stat array readers 0x606260 and 0x9EBDD7. A missing or malformed
/// table cannot authorize progression-dependent equipment generation.
#[derive(Clone, Copy, Debug)]
pub struct EquipmentStatistics {
    pub core_level: u16,
    pub equipment_plus: u16,
    pub core_plus: u16,
}

impl EquipmentStatistics {
    fn from_plain(plain: &[u8]) -> Option<Self> {
        const COUNT: usize = 900;
        let header = [0x36F6_C11Eu32, 4 + 8 * COUNT as u32, COUNT as u32]
            .map(u32::to_le_bytes)
            .concat();
        let at = find_unique(plain, &header)?;
        let values = plain.get(at..at + 8 * COUNT)?.as_chunks::<8>().0;
        let value = |index: usize| u16::try_from(u64::from_le_bytes(values[index])).ok();
        Some(Self {
            core_level: value(0xDA)?,
            equipment_plus: value(0xDB)?,
            core_plus: value(0xDC)?,
        })
    }
}

/// The native soul core group record is independent of replacement permissions.
#[derive(Clone, Copy, Debug)]
pub struct SoulGroupHistory {
    /// PC 3.1.1.0 sets this only when a Crucible Wraith of the kind is defeated.
    pub wraith_defeated: bool,
    pub rarity: u8,
    pub counts: [u8; 4],
    pub level: u16,
    pub plus: u16,
}

pub fn soul_group_history(
    plain: &[u8],
) -> Option<std::collections::BTreeMap<u16, SoulGroupHistory>> {
    const COUNT: usize = 256;
    const STRIDE: usize = 84;
    const FIELDS: [(u32, usize); 9] = [
        (0x8D6A_93F7, 2),
        (0x1196_9EEB, 1),
        (0xBF1B_89DC, 1),
        (0x59BC_4C5D, 1),
        (0xF45D_0EDE, 1),
        (0x8EFD_D15F, 1),
        (0xB3B2_C7DE, 1),
        (0xAA49_90C1, 2),
        (0x5629_771C, 2),
    ];
    let header = [0x5368_AEC5u32, (4 + COUNT * STRIDE) as u32, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &header)?;
    let mut groups = std::collections::BTreeMap::new();
    for row in plain.get(at..at + COUNT * STRIDE)?.as_chunks::<STRIDE>().0 {
        let mut values = [0u16; 9];
        let mut offset = 0;
        for (i, (tag, width)) in FIELDS.into_iter().enumerate() {
            if row[offset..offset + 4] != tag.to_le_bytes()
                || row[offset + 4..offset + 8] != (width as u32).to_le_bytes()
            {
                return None;
            }
            let data = &row[offset + 8..offset + 8 + width];
            values[i] = if width == 1 {
                u16::from(data[0])
            } else {
                u16::from_le_bytes(data.try_into().ok()?)
            };
            offset += 8 + width;
        }
        if values[0] == 0 {
            continue;
        }
        let group = SoulGroupHistory {
            wraith_defeated: values[1] != 0,
            rarity: u8::try_from(values[6]).ok()?,
            counts: [
                values[2] as u8,
                values[3] as u8,
                values[4] as u8,
                values[5] as u8,
            ],
            level: values[7],
            plus: values[8],
        };
        if groups.insert(values[0], group).is_some() {
            return None;
        }
    }
    Some(groups)
}

/// Forge recipes the character has unlocked. Any malformed row voids the table.
pub fn learned_recipes(plain: &[u8]) -> Option<std::collections::BTreeSet<u32>> {
    let header = [0x82D5_47D1u32, 96004, 2000].map(u32::to_le_bytes).concat();
    let start = find_unique(plain, &header)?;
    let end = start.checked_add(96000)?;
    if plain.get(end..end + 4)? != 0x122C_2F69u32.to_le_bytes() {
        return None;
    }
    let mut recipes = std::collections::BTreeSet::new();
    let mut keys = std::collections::BTreeSet::new();
    for row in plain.get(start..end)?.as_chunks::<48>().0 {
        for (offset, tag, width) in [
            (0, 0xBCD7_2D03u32, 4u32),
            (12, 0x4CE8_906D, 1),
            (21, 0x0B2F_24AB, 1),
            (30, 0x0F33_9BDA, 1),
            (39, 0x86FA_E6EA, 1),
        ] {
            if row[offset..offset + 4] != tag.to_le_bytes()
                || row[offset + 4..offset + 8] != width.to_le_bytes()
            {
                return None;
            }
        }
        let id = u32::from_le_bytes(row[8..12].try_into().ok()?);
        if row[20] > 1 || (id != 0 && !keys.insert(id)) {
            return None;
        }
        if id != 0 && row[20] == 1 {
            recipes.insert(id);
        }
    }
    Some(recipes)
}

/// Inputs read by the original forge admission and price functions.
#[derive(Debug, Clone)]
pub struct ForgeInventory {
    pub maximum_challenge: u16,
    pub gold: u64,
    recipes: std::collections::BTreeSet<u32>,
    campaign_counts: Option<std::collections::BTreeMap<u16, u32>>,
    materials: std::collections::BTreeMap<u16, u32>,
}

impl ForgeInventory {
    fn from_plain(plain: &[u8]) -> Option<Self> {
        let maximum_challenge = saved_maximum_challenge(plain)?;
        let gold = read_currency(plain, Currency::Gold).ok()?;
        let recipes = learned_recipes(plain)?;
        let mut materials = std::collections::BTreeMap::<u16, u32>::new();
        for container in ItemContainer::ALL {
            for record in item_region(plain, container)
                .ok()?
                .as_chunks::<ITEM_RECORD_BYTES>()
                .0
            {
                let id = u16::from_le_bytes([record[0], record[1]]);
                if id == 0 {
                    continue;
                }
                let total = materials.entry(id).or_default();
                *total = total.saturating_add(item_quantity(record).unwrap_or(1));
            }
        }
        Some(Self {
            maximum_challenge,
            gold,
            recipes,
            campaign_counts: forge_campaign_counts(plain),
            materials,
        })
    }

    pub fn learned(&self, recipe: u32) -> bool {
        self.recipes.contains(&recipe)
    }
    pub fn quantity(&self, material: u16) -> u32 {
        self.materials.get(&material).copied().unwrap_or_default()
    }

    pub fn campaign_count(&self, key: u16) -> Option<u32> {
        self.campaign_counts
            .as_ref()
            .map(|counts| counts.get(&key).copied().unwrap_or(0))
    }
}

/// The map serialized by 0x1054721 and restored by 0x103CEDB feeds
/// 0x3A1D04. A complete empty map is distinct from a missing one.
fn forge_campaign_counts(plain: &[u8]) -> Option<std::collections::BTreeMap<u16, u32>> {
    const COUNT: usize = 64;
    const STRIDE: usize = 46;
    let outer = [0x42FF_28A9u32, (4 + COUNT * STRIDE) as u32, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &outer)?;
    let mut result = std::collections::BTreeMap::new();
    for row in plain.get(at..at + COUNT * STRIDE)?.as_chunks::<STRIDE>().0 {
        for (offset, tag, width) in [
            (0, 0x4939_E9B7u32, 4u32),
            (12, 0xAC75_34D2, 4),
            (24, 0x76C4_A15C, 4),
            (36, 0x3E67_BFD5, 2),
        ] {
            if row[offset..offset + 4] != tag.to_le_bytes()
                || row[offset + 4..offset + 8] != width.to_le_bytes()
            {
                return None;
            }
        }
        let key = u16::try_from(u32::from_le_bytes(row[8..12].try_into().ok()?)).ok()?;
        let count = u32::from_le_bytes(row[20..24].try_into().ok()?);
        if key != 0 && result.insert(key, count).is_some() {
            return None;
        }
    }
    Some(result)
}

/// Character +0x5F68, the source-level cap used in 0x623458 and the forge.
fn saved_maximum_challenge(plain: &[u8]) -> Option<u16> {
    let header = [0x122C_2F69u32, 4].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &header)?;
    let following = [0x2F08_129Cu32, 4].map(u32::to_le_bytes).concat();
    if plain.get(at + 4..at + 12)? != following {
        return None;
    }
    u16::try_from(u32::from_le_bytes(plain.get(at..at + 4)?.try_into().ok()?)).ok()
}

/// The native mission selector writes the persistent visited byte. The
/// separate reward entry checks the per-journey settled array.
fn completed_missions(plain: &[u8]) -> Option<std::collections::BTreeMap<u16, [bool; 8]>> {
    const COUNT: usize = 1048;
    const STRIDE: usize = 0x181;
    let tag = [0x5E2C_51C8u32, (4 + COUNT * STRIDE) as u32, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &tag)?;
    let mut completed = std::collections::BTreeMap::new();
    let fields = [
        (0x1F49_B27Au32, 4usize),
        (0xE2B8_A671, 1),
        (0xEE07_BA9E, 1),
        (0x87E1_45B9, 1),
        (0xEF22_6FA4, 1),
        (0x6510_2CF5, 1),
        (0x9C9B_B6AA, 12),
        (0x2810_52AD, 12),
        (0xDB92_1C28, 12),
    ];
    for row in plain.get(at..at + COUNT * STRIDE)?.as_chunks::<STRIDE>().0 {
        let mut offset = 0;
        for (tag, width) in fields {
            if row[offset..offset + 4] != tag.to_le_bytes()
                || row[offset + 4..offset + 8] != (width as u32).to_le_bytes()
            {
                return None;
            }
            if width == 12 && row[offset + 8..offset + 12] != 8u32.to_le_bytes() {
                return None;
            }
            offset += 8 + width;
        }
        let key = u32::from_le_bytes(row[8..12].try_into().ok()?);
        if key == 0 || key > u32::from(u16::MAX) || row[56] != 1 {
            continue;
        }
        let flags: [u8; 8] = row[69..77].try_into().ok()?;
        if flags.iter().any(|&flag| flag > 1)
            || completed
                .insert(key as u16, flags.map(|f| f == 1))
                .is_some()
        {
            return None;
        }
    }
    Some(completed)
}

/// 0x10419AE restores all eight seeds before the next field at world+0x1C0.
fn saved_world_seeds(plain: &[u8]) -> Option<[u32; 8]> {
    let header = [0xBBB9_D5A5u32, 36, 8].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &header)?;
    if plain.get(at + 32..at + 36)? != 0x6E81_AEBDu32.to_le_bytes() {
        return None;
    }
    let mut seeds = [0; 8];
    for (seed, bytes) in seeds
        .iter_mut()
        .zip(plain.get(at..at + 32)?.as_chunks::<4>().0)
    {
        *seed = u32::from_le_bytes(*bytes);
    }
    Some(seeds)
}

fn world_drop_settings(plain: &[u8]) -> Option<[[bool; 3]; 8]> {
    let header = [0x2785_33CBu32, 8292, 8].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &header)?;
    let page_header = [0xD198_5692u32, 1028, 1024].map(u32::to_le_bytes).concat();
    let pages = plain.get(at..at + 8 * 1036)?.as_chunks::<1036>().0;
    let mut result = [[false; 3]; 8];
    for (i, p) in pages.iter().enumerate() {
        if p[..12] != page_header {
            return None;
        }
        result[i] = [p[12 + 126] == 1, p[12 + 534] == 1, p[12 + 117] == 1];
    }
    Some(result)
}

/// 0x217E7EC updates the per-cycle maximum only when a stone matures.
fn completed_stone_stages(plain: &[u8]) -> Option<[u32; 6]> {
    let header = [0xFF63_8AE9u32, 28, 6].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &header)?;
    let bytes = plain.get(at..at + 24)?;
    let mut values = [0u32; 6];
    for (i, raw) in bytes.as_chunks::<4>().0.iter().enumerate() {
        values[i] = u32::from_le_bytes(*raw);
        if i < 4
            && values[i]
                > u32::from(
                    nioh3_domain::equipment_generation::PenanceDeposit::max_stage(i as u8 + 2)?,
                )
        {
            return None;
        }
    }
    Some(values)
}

/// The three tags can also occur outside the deposit. Read them only inside
/// the single versioned player deposit object and reject malformed fields.
fn active_stone_stage(plain: &[u8]) -> Option<(u8, u8)> {
    let header = [0x6812_BF0Eu32, 545, 1].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &header)?;
    let mut payload = plain.get(at..at + 541)?;
    let (mut active, mut cycle, mut stage, mut meter) = (None, None, None, None);
    while !payload.is_empty() {
        let tag = u32::from_le_bytes(payload.get(..4)?.try_into().ok()?);
        let size = u32::from_le_bytes(payload.get(4..8)?.try_into().ok()?) as usize;
        let (field, rest) = payload.get(8..)?.split_at_checked(size)?;
        match tag {
            0xE881_36AC if active.is_none() && size == 1 => active = field.first().copied(),
            0x59BE_5208 if cycle.is_none() && size == 1 => cycle = field.first().copied(),
            0x8EDF_983F if stage.is_none() => {
                stage = Some(u32::from_le_bytes(field.try_into().ok()?))
            }
            0x0973_C954 if meter.is_none() => {
                meter = Some(u32::from_le_bytes(field.try_into().ok()?))
            }
            0xE881_36AC | 0x59BE_5208 | 0x8EDF_983F | 0x0973_C954 => return None,
            _ => {}
        }
        payload = rest;
    }
    if active != Some(1) || meter? > 1_000_000 {
        return None;
    }
    let cycle = cycle?;
    let max_stage = nioh3_domain::equipment_generation::PenanceDeposit::max_stage(cycle)?;
    let stage = u8::try_from(stage?).ok()?;
    (stage <= max_stage).then_some((cycle, stage))
}

/// Both player group dictionaries use 2000 fixed-width tagged records. Their
/// keys and permission fields belong to different maps in the native player.
fn group_permissions<const ROW: usize, const N: usize>(
    plain: &[u8],
    outer: u32,
    id_tag: u32,
    field_tags: [u32; N],
    permission: usize,
) -> Option<Vec<u16>> {
    let header = [outer, (2000 * ROW + 4) as u32, 2000]
        .map(u32::to_le_bytes)
        .concat();
    let at = find_unique(plain, &header)?;
    let mut groups = std::collections::BTreeMap::new();
    for entry in plain.get(at..at + 2000 * ROW)?.as_chunks::<ROW>().0 {
        if entry[..4] != id_tag.to_le_bytes() || entry[4..8] != 2u32.to_le_bytes() {
            return None;
        }
        let group = u16::from_le_bytes([entry[8], entry[9]]);
        for (field, tag) in entry[10..].as_chunks::<9>().0.iter().zip(field_tags) {
            if field[..4] != tag.to_le_bytes()
                || field[4..8] != 1u32.to_le_bytes()
                || field[8] > 1
                || group == 0 && field[8] != 0
            {
                return None;
            }
        }
        if group != 0
            && groups
                .insert(group, entry[18 + 9 * permission] == 1)
                .is_some()
        {
            return None;
        }
    }
    Some(
        groups
            .into_iter()
            .filter_map(|(id, enabled)| enabled.then_some(id))
            .collect(),
    )
}

fn historical_content_grants(plain: &[u8]) -> Option<[u8; 64]> {
    let tag = [0xAD02_9E66u32, 68, 64].map(u32::to_le_bytes).concat();
    let at = find_unique(plain, &tag)?;
    let values: [u8; 64] = plain.get(at..at + 64)?.try_into().ok()?;
    (plain.get(at + 64..at + 68)? == 0x710F_8D76u32.to_le_bytes()
        && values.iter().all(|&value| value <= 1))
    .then_some(values)
}

/// Item discovery bits consulted by the PC v2.02 native drop selector.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EquipmentDropUnlocks(std::collections::BTreeMap<u16, [u8; 2]>);

impl EquipmentDropUnlocks {
    /// The native node +0x12 and +0x13 tests use separate serialized bytes.
    pub fn item_flags(&self, item_id: u16) -> [bool; 2] {
        self.0
            .get(&item_id)
            .copied()
            .unwrap_or_default()
            .map(|value| value != 0)
    }
}

/// Original 0x105F2D7 stages 4096 nodes. Read the unique tagged collection
/// as a unit so a duplicate key or partial snapshot cannot grant an unlock.
pub fn equipment_drop_unlocks(plain: &[u8]) -> Option<EquipmentDropUnlocks> {
    const COUNT: usize = 4096;
    const TAGS: [u32; 6] = [
        0xD2E0_9428,
        0xACAC_991F,
        0xE765_F774,
        0x30DE_B57F,
        0x6294_717A,
        0x386E_76A3,
    ];
    let header = [0xB480_1375u32, 0x40004, COUNT as u32]
        .map(u32::to_le_bytes)
        .concat();
    let start = find_unique(plain, &header)?;
    let bytes = plain.get(start..)?.get(..COUNT * 64)?;
    let id_tag = [0x08F3_C003u32, 2].map(u32::to_le_bytes).concat();
    let mut result = EquipmentDropUnlocks::default();
    for entry in bytes.as_chunks::<64>().0 {
        if entry[..8] != id_tag {
            return None;
        }
        let id = u16::from_le_bytes([entry[8], entry[9]]);
        let mut values = [0; 6];
        for (i, (field, tag)) in entry[10..].as_chunks::<9>().0.iter().zip(TAGS).enumerate() {
            if field[..4] != tag.to_le_bytes() || field[4..8] != 1u32.to_le_bytes() {
                return None;
            }
            values[i] = field[8];
        }
        if values[0] > 1 || values[1] > 1 {
            return None;
        }
        if id == 0 {
            if values != [0, 0, 0, 0, 0, 0x40] {
                return None;
            }
        } else if result.0.insert(id, [values[0], values[1]]).is_some() {
            return None;
        }
    }
    Some(result)
}

/// Read the generator's player state from a decrypted save (PC v2.02). `None`
/// when any field is missing, repeated or out of range.
pub fn generation_progress(plain: &[u8]) -> Option<GenerationProgress> {
    let at = find_unique(plain, &DIFFICULTY_TAG)?;
    let difficulty = *plain.get(at)?;
    if !(1..=5).contains(&difficulty) {
        return None;
    }
    let mut counters = [[0u32; 8]; 3];
    for (counter, tag) in counters.iter_mut().zip(COUNTER_TAGS) {
        let at = find_unique(plain, &tag)?;
        let bytes = plain.get(at..at + 32)?;
        for (index, value) in counter.iter_mut().enumerate() {
            *value = u32::from_le_bytes([
                bytes[4 * index],
                bytes[4 * index + 1],
                bytes[4 * index + 2],
                bytes[4 * index + 3],
            ]);
        }
    }
    Some(GenerationProgress {
        difficulty,
        counters,
    })
}

/// What the game's load menu shows for one character save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SaveSummary {
    /// 等级 in the load menu.
    pub character_level: u32,
    /// 游玩时间 in the load menu, in whole seconds.
    pub play_time_seconds: u64,
    /// When the game wrote the save (Unix seconds).
    pub saved_at_unix: u32,
    /// The generator difficulty, which is the playthrough (1..=5), when readable.
    pub playthrough: Option<u8>,
}

/// The decrypted save opens with the load-menu summary block (PC v2.02):
/// `+0x20` u32 save time, `+0x28` u32 character level and `+0x30` u64 play time
/// in microseconds. Checked on 2026-10-11 against the load menu of two saves
/// (level 364 / 194:09 and 450 / 752:25, save times to the second).
///
/// The block is recognized by the header words every v2.02 save shares. The
/// word at `+0x10` is not one of them: it differs between accounts (a tester's
/// save had 0x415BF311 where the owner's all had 0x1AB5A87D, UI-028).
const SUMMARY_HEADER: [(usize, u32); 3] = [(0x00, 0x554E_4E52), (0x14, 0x0110_0001), (0x18, 0x158)];
const SUMMARY_SAVED_AT_OFFSET: usize = 0x20;
const SUMMARY_LEVEL_OFFSET: usize = 0x28;
const SUMMARY_PLAY_TIME_OFFSET: usize = 0x30;

/// Why [`save_summary`] found no summary, for diagnosing saves from other game
/// versions without guessing at their layout.
pub fn save_summary_problem(plain: &[u8]) -> String {
    let word = |offset: usize| {
        plain
            .get(offset..offset + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if let Some(&(offset, expected)) = SUMMARY_HEADER
        .iter()
        .find(|&&(offset, expected)| word(offset).is_some_and(|w| w != expected))
    {
        let found = word(offset).unwrap_or_default();
        return format!("header word +{offset:#04x} is {found:#010x}, expected {expected:#010x}");
    }
    match word(SUMMARY_LEVEL_OFFSET) {
        Some(level) => format!("character level {level} out of range"),
        None => format!("save is only {} bytes", plain.len()),
    }
}

/// Read the load-menu summary; `None` when the block is absent or implausible.
pub fn save_summary(plain: &[u8]) -> Option<SaveSummary> {
    let word = |offset: usize| -> Option<u32> {
        let bytes = plain.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    for (offset, expected) in SUMMARY_HEADER {
        if word(offset)? != expected {
            return None;
        }
    }
    let character_level = word(SUMMARY_LEVEL_OFFSET)?;
    if !(1..=9999).contains(&character_level) {
        return None;
    }
    let play_time = plain.get(SUMMARY_PLAY_TIME_OFFSET..SUMMARY_PLAY_TIME_OFFSET + 8)?;
    let mut micros = [0u8; 8];
    micros.copy_from_slice(play_time);
    Some(SaveSummary {
        character_level,
        play_time_seconds: u64::from_le_bytes(micros) / 1_000_000,
        saved_at_unix: word(SUMMARY_SAVED_AT_OFFSET)?,
        playthrough: generation_progress(plain).map(|progress| progress.difficulty),
    })
}

/// Effect entries in one equipment record.
pub const EQUIPMENT_EFFECT_COUNT: usize = 7;
/// Distance between effect entries.
pub const EQUIPMENT_EFFECT_STRIDE: usize = 0x18;
/// Effect id of the first entry; its value follows at `+4`.
pub const EQUIPMENT_EFFECT_ID_OFFSET: usize = 0x38;
/// An unused effect entry.
pub const EMPTY_EFFECT_ID: u32 = u32::MAX;

/// The decoded fields of one equipment record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EquipmentFields {
    pub item_id: u16,
    pub appearance_id: u16,
    pub quantity: u16,
    pub level: u16,
    pub level_before_forge: u16,
    pub plus: u16,
    pub familiarity: u32,
    /// The game's acquisition order; a full u32 in memory and in the save.
    pub inventory_key: u32,
    pub seed: u16,
    pub rarity: u8,
    /// `(effect id, raw value)` per entry; an unused entry has id `u32::MAX`.
    pub effects: Vec<(u32, u32)>,
    /// The star (✦) marker of each entry, as the game shows it.
    pub stars: Vec<bool>,
    /// The native per-entry marker (`+0x0E` bit `0x10`) for an applied familiarity bonus.
    pub familiarity_slots: Vec<bool>,
    /// The native per-entry marker for the restricted skill lottery.
    pub skill_slots: Vec<bool>,
    /// The hell-weapon marker (`+0x1A` bit `0x10`).
    pub hell: bool,
    /// The hell martial skill (`+0x10`).
    pub hell_skill: u16,
    /// The enhanced martial art (`+0x12`) on an ordinary R5 melee weapon.
    pub enhanced_skill: u16,
    /// PC3 Set Bonus+ bit. The host projects this on PC3 routes only.
    #[serde(skip)]
    pub set_bonus_plus: bool,
    /// Whether either equipment set wears the item.
    pub worn: bool,
    /// The game's protection (lock) mark.
    pub locked: bool,
    /// The game's 喜好项目 (favourite) mark.
    pub favorite: bool,
}

fn u16_at(record: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([record[offset], record[offset + 1]])
}

fn u32_at(record: &[u8], offset: usize) -> u32 {
    let mut value = [0u8; 4];
    value.copy_from_slice(&record[offset..offset + 4]);
    u32::from_le_bytes(value)
}

fn effect_offset(index: usize) -> usize {
    EQUIPMENT_EFFECT_ID_OFFSET + index * EQUIPMENT_EFFECT_STRIDE
}

/// Decode one `0xF0`-byte equipment record.
pub fn equipment_fields(record: &[u8]) -> Result<EquipmentFields, SaveReadError> {
    if record.len() != EQUIPMENT_RECORD_BYTES {
        return Err(SaveReadError::RecordLength {
            expected: EQUIPMENT_RECORD_BYTES,
            actual: record.len(),
        });
    }
    let payload = equipment_payload(&record[..0xe8])?;
    Ok(EquipmentFields {
        item_id: payload.item_id,
        appearance_id: payload.appearance_id,
        quantity: payload.quantity,
        level: payload.level,
        level_before_forge: payload.level_before_forge,
        plus: payload.plus,
        familiarity: payload.familiarity,
        inventory_key: u32_at(record, 0x1c),
        seed: payload.seed,
        rarity: payload.rarity,
        hell: payload.hell,
        hell_skill: payload.hell_skill,
        enhanced_skill: payload.enhanced_skill,
        set_bonus_plus: payload.set_bonus_plus,
        worn: equipment_is_worn(record),
        locked: u32_at(record, crate::layout::RECORD_FLAG_WORD_OFFSET)
            & crate::layout::RECORD_LOCK_FLAG
            != 0,
        favorite: u32_at(record, crate::layout::RECORD_FLAG_WORD_OFFSET)
            & crate::layout::RECORD_FAVORITE_FLAG
            != 0,
        effects: payload.effects,
        stars: payload.stars,
        familiarity_slots: payload.familiarity_slots,
        skill_slots: payload.skill_slots,
    })
}

/// Shared payload only. A copied or stored piece has no worn words.
pub struct EquipmentPayload {
    pub item_id: u16,
    pub appearance_id: u16,
    pub quantity: u16,
    pub level: u16,
    pub level_before_forge: u16,
    pub plus: u16,
    pub familiarity: u32,
    pub seed: u16,
    pub rarity: u8,
    pub hell: bool,
    pub hell_skill: u16,
    pub enhanced_skill: u16,
    pub set_bonus_plus: bool,
    pub effects: Vec<(u32, u32)>,
    pub stars: Vec<bool>,
    pub familiarity_slots: Vec<bool>,
    pub skill_slots: Vec<bool>,
}
pub fn equipment_payload(record: &[u8]) -> Result<EquipmentPayload, SaveReadError> {
    if record.len() != 0xe8 {
        return Err(SaveReadError::RecordLength {
            expected: 0xe8,
            actual: record.len(),
        });
    }
    Ok(EquipmentPayload {
        item_id: u16_at(record, 0x00),
        appearance_id: u16_at(record, 0x02),
        quantity: u16_at(record, 0x04),
        level: u16_at(record, 0x06),
        level_before_forge: u16_at(record, 0x08),
        plus: u16_at(record, 0x0A),
        familiarity: u32_at(record, 0x14),
        seed: u16_at(record, 0x22),
        rarity: record[0x30],
        hell: record[0x1A] & 0x10 != 0,
        hell_skill: u16_at(record, 0x10),
        enhanced_skill: u16_at(record, 0x12),
        set_bonus_plus: u32_at(record, 0x18) & SET_BONUS_PLUS_FLAG != 0,
        effects: (0..EQUIPMENT_EFFECT_COUNT)
            .map(|index| {
                let offset = effect_offset(index);
                (u32_at(record, offset), u32_at(record, offset + 4))
            })
            .collect(),
        stars: (0..EQUIPMENT_EFFECT_COUNT)
            .map(|index| record[effect_offset(index) + 0xA] & 0x04 != 0)
            .collect(),
        familiarity_slots: (0..EQUIPMENT_EFFECT_COUNT)
            .map(|index| record[effect_offset(index) + 0xA] & 0x10 != 0)
            .collect(),
        skill_slots: (0..EQUIPMENT_EFFECT_COUNT)
            .map(|index| record[effect_offset(index) + 0xA] & 0x40 != 0)
            .collect(),
    })
}

/// Trusted host-resolved role bits written to entry byte `+0x0E` low two bits
/// (`0x01` Set, `0x02` Grace, `0x00` Ordinary/Empty) on PC 3.x edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotRole {
    Ordinary,
    Set,
    Grace,
    Empty,
}

impl SlotRole {
    /// Entry byte `+0x0E` role bits (`0x03`).
    pub const fn flag_bits(self) -> u8 {
        match self {
            Self::Ordinary | Self::Empty => 0x00,
            Self::Set => 0x01,
            Self::Grace => 0x02,
        }
    }
}

/// Host decision for entry +0x0D bit 6, independent of the role and star.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FixedMarker {
    #[default]
    Preserve,
    Set,
    Clear,
}

/// One effect entry to overwrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentEffectPatch {
    pub index: usize,
    pub effect_id: u32,
    pub value: u32,
    /// Entry byte `+0xC`: the roll percent the value was derived from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll: Option<u8>,
    /// Entry byte `+0xE` bit `0x04`: the star (✦) marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub star: Option<bool>,
    /// Entry byte `+0xE` bits `0x03`: host-resolved slot role (`0x01` Set,
    /// `0x02` Grace, `0x00` Ordinary/Empty). Filled by PC 3.x `Equipment::patch`,
    /// never by the caller.
    #[serde(skip, default)]
    pub role: Option<SlotRole>,
    #[serde(skip, default)]
    pub fixed_marker: FixedMarker,
    /// Entry `+0x00` (u16): the effect's group, which the game shows the icon
    /// from. Filled by the host from the effect tables, never by the caller.
    #[serde(skip)]
    pub group: Option<u16>,
    /// Entry byte `+0x0D` low six bits: the group's category.
    #[serde(skip)]
    pub category: Option<u8>,
    /// Entry byte `+0x0E` bit `0x10`: whether a nonzero familiarity bonus is applied.
    #[serde(skip)]
    pub familiarity_applied: Option<bool>,
    /// Entry byte `+0x0E` bit `0x40`: whether this slot is the marked skill slot.
    #[serde(skip)]
    pub skill_slot: Option<bool>,
}

/// Field overwrites for one equipment record. `None` leaves a field as stored.
///
/// These are raw writes: nothing here checks that the result could occur
/// naturally, so callers must present them as modded edits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentPatch {
    pub level: Option<u16>,
    pub level_before_forge: Option<u16>,
    pub plus: Option<u16>,
    pub familiarity: Option<u32>,
    pub rarity: Option<u8>,
    #[serde(default)]
    pub effects: Vec<EquipmentEffectPatch>,
    /// Record byte `+0x1A` bit `0x10`: the hell-weapon marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hell: Option<bool>,
    /// Record `+0x10` (u16): the hell martial skill; 0 on a normal weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hell_skill: Option<u16>,
    /// Record `+0x12` (u16): the enhanced martial art (強化武技); 0 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enhanced_skill: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_bonus_plus: Option<bool>,
    /// The game's protection (lock) mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// The game's 喜好项目 (favourite) mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,
    /// Record `+0x0C` (u16): Soul Core / Scroll reroll counter (`word(record, 0x0C)`).
    /// Internal host-computed field; never exposed on frozen wire schemas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reroll_count: Option<u16>,
}

/// Apply `patch` to a copy of `record`.
pub fn patch_equipment(record: &[u8], patch: &EquipmentPatch) -> Result<Vec<u8>, SaveReadError> {
    equipment_fields(record)?;
    if equipment_slot_is_empty(record) {
        return Err(SaveReadError::RecordTypeZero);
    }
    let mut patched = record.to_vec();
    let mut put16 = |offset: usize, value: Option<u16>| {
        if let Some(value) = value {
            patched[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
    };
    put16(0x06, patch.level);
    put16(0x08, patch.level_before_forge);
    put16(0x0A, patch.plus);
    put16(0x0C, patch.reroll_count);
    if let Some(familiarity) = patch.familiarity {
        patched[0x14..0x18].copy_from_slice(&familiarity.to_le_bytes());
    }
    if let Some(rarity) = patch.rarity {
        patched[0x30] = rarity;
    }
    if let Some(hell) = patch.hell {
        patched[0x1A] = (patched[0x1A] & !0x10) | if hell { 0x10 } else { 0 };
    }
    if let Some(skill) = patch.hell_skill {
        patched[0x10..0x12].copy_from_slice(&skill.to_le_bytes());
    }
    if let Some(skill) = patch.enhanced_skill {
        patched[0x12..0x14].copy_from_slice(&skill.to_le_bytes());
    }
    if let Some(enabled) = patch.set_bonus_plus {
        let flags = u32_at(&patched, 0x18) & !SET_BONUS_PLUS_FLAG
            | if enabled { SET_BONUS_PLUS_FLAG } else { 0 };
        patched[0x18..0x1C].copy_from_slice(&flags.to_le_bytes());
    }
    crate::layout::set_record_marks(&mut patched, patch.locked, patch.favorite).ok_or(
        SaveReadError::RecordLength {
            expected: EQUIPMENT_RECORD_BYTES,
            actual: record.len(),
        },
    )?;
    let mut seen = Vec::new();
    for effect in &patch.effects {
        if effect.index >= EQUIPMENT_EFFECT_COUNT || seen.contains(&effect.index) {
            return Err(SaveReadError::InvalidTransform {
                message: format!("effect entry {} is out of range or repeated", effect.index),
            });
        }
        seen.push(effect.index);
        let offset = effect_offset(effect.index);
        patched[offset..offset + 4].copy_from_slice(&effect.effect_id.to_le_bytes());
        let value = if effect.effect_id == EMPTY_EFFECT_ID {
            0
        } else {
            effect.value
        };
        patched[offset + 4..offset + 8].copy_from_slice(&value.to_le_bytes());
        if let Some(roll) = effect.roll {
            patched[offset + 8] = roll;
        }
        if let Some(role) = effect.role {
            let flags = patched[offset + 0xA];
            if matches!(role, SlotRole::Empty) || effect.effect_id == EMPTY_EFFECT_ID {
                patched[offset + 0xA] = flags & !0x07;
            } else {
                let star_bit = match effect.star {
                    Some(true) => 0x04,
                    Some(false) => 0x00,
                    None => flags & 0x04,
                };
                patched[offset + 0xA] = (flags & !0x07) | role.flag_bits() | star_bit;
            }
        } else if let Some(star) = effect.star {
            patched[offset + 0xA] = (patched[offset + 0xA] & !0x04) | if star { 0x04 } else { 0 };
        }
        if let Some(familiarity_applied) = effect.familiarity_applied {
            patched[offset + 0xA] =
                (patched[offset + 0xA] & !0x10) | if familiarity_applied { 0x10 } else { 0 };
        }
        if let Some(skill_slot) = effect.skill_slot {
            patched[offset + 0xA] =
                (patched[offset + 0xA] & !0x40) | if skill_slot { 0x40 } else { 0 };
        }
        // Slot normalization clears the group of an unused entry.
        let group = if effect.effect_id == EMPTY_EFFECT_ID {
            Some(0)
        } else {
            effect.group
        };
        if let Some(group) = group {
            patched[offset - 4..offset - 2].copy_from_slice(&group.to_le_bytes());
        }
        if let Some(category) = effect.category {
            patched[offset + 9] = (patched[offset + 9] & !0x3F) | (category & 0x3F);
        }
        match effect.fixed_marker {
            FixedMarker::Preserve => {}
            FixedMarker::Set => patched[offset + 9] |= 0x40,
            FixedMarker::Clear => patched[offset + 9] &= !0x40,
        }
    }
    Ok(patched)
}

/// One item record (consumables, materials, books, key items).
pub const ITEM_RECORD_BYTES: usize = 0xE8;
/// Each record array in the save is preceded by `tag u32 | size + 4 u32 | size u32`.
pub const CONTAINER_HEADER_BYTES: usize = 0xC;
/// A record whose count spans `+4..+8` (u32) instead of `+4..+6` (u16).
pub const ITEM_WIDE_COUNT_FLAG: u32 = 0x20_0000;
/// A record the game always counts as one.
pub const ITEM_SINGLE_FLAG: u32 = 0x80_0000;
/// Standard owned-record flag on non-stackable `0xE8` records in `Held`
/// (observed live on PC 3.00.01 for unique class-6 records where `+0x04` holds
/// metadata rather than a stack count).
pub const ITEM_OWNED_FLAG: u32 = 0x00_0080;

/// The two item arrays that follow the owned equipment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemContainer {
    /// 持有: what the character carries.
    Held,
    /// 仓库: the storehouse.
    Storage,
}

impl ItemContainer {
    pub const ALL: [Self; 2] = [Self::Held, Self::Storage];

    pub const fn slots(self) -> usize {
        match self {
            Self::Held => 1500,
            Self::Storage => 400,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Storage => "storage",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|container| container.label() == label)
    }

    /// First record of the array in the decrypted save.
    pub const fn save_offset(self) -> usize {
        let held = EQUIPMENT_REGION_END + CONTAINER_HEADER_BYTES;
        match self {
            Self::Held => held,
            Self::Storage => held + Self::Held.slots() * ITEM_RECORD_BYTES + CONTAINER_HEADER_BYTES,
        }
    }
}

/// Check the size words in front of an item array, then return its bytes.
pub fn item_region(plain: &[u8], container: ItemContainer) -> Result<&[u8], SaveReadError> {
    let start = crate::UserLayout::detect(plain)?.item_start(container);
    let size = container.slots() * ITEM_RECORD_BYTES;
    let region =
        plain
            .get(start - 8..start + size)
            .ok_or(SaveReadError::InventoryRegionTruncated {
                needed: start + size,
                actual: plain.len(),
            })?;
    let declared = u32_at(region, 0) as usize;
    let payload = u32_at(region, 4) as usize;
    if declared != size + 4 || payload != size {
        return Err(SaveReadError::InvalidTransform {
            message: format!(
                "the {} item array header declares {payload:#x} bytes, not {size:#x}",
                container.label()
            ),
        });
    }
    Ok(&region[8..])
}

/// One item record.
pub fn item_record(
    plain: &[u8],
    container: ItemContainer,
    slot_index: usize,
) -> Result<&[u8], SaveReadError> {
    if slot_index >= container.slots() {
        return Err(SaveReadError::SlotIndex { index: slot_index });
    }
    let offset = slot_index * ITEM_RECORD_BYTES;
    Ok(&item_region(plain, container)?[offset..offset + ITEM_RECORD_BYTES])
}

/// The count the game shows, or `None` for non-stackable records.
pub fn item_quantity(record: &[u8]) -> Option<u32> {
    let flags = u32_at(record, 0x18);
    if flags & ITEM_SINGLE_FLAG != 0 {
        None
    } else if flags & ITEM_WIDE_COUNT_FLAG != 0 {
        Some(u32_at(record, 0x04))
    } else if flags & ITEM_OWNED_FLAG != 0 {
        None
    } else {
        Some(u32::from(u16_at(record, 0x04)))
    }
}

/// The inventory scope and, for held items, the installed template's carry cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemQuantityBounds {
    Held { carry_cap: Option<u32> },
    Storage,
}

/// The largest editable count in this container. An unresolved held cap
/// disables edits and is reported as zero.
pub fn item_quantity_limit(record: &[u8], bounds: ItemQuantityBounds) -> u32 {
    let width_limit = if u32_at(record, 0x18) & ITEM_WIDE_COUNT_FLAG != 0 {
        u32::MAX
    } else {
        u32::from(u16::MAX)
    };
    match bounds {
        ItemQuantityBounds::Held { carry_cap } => carry_cap.unwrap_or(0).min(width_limit),
        ItemQuantityBounds::Storage => width_limit,
    }
}

/// A copy of `record` with a new count; nothing else changes.
pub fn patch_item_quantity(
    record: &[u8],
    quantity: u32,
    bounds: ItemQuantityBounds,
) -> Result<Vec<u8>, SaveReadError> {
    if record.len() != ITEM_RECORD_BYTES {
        return Err(SaveReadError::RecordLength {
            expected: ITEM_RECORD_BYTES,
            actual: record.len(),
        });
    }
    if equipment_slot_is_empty(record) {
        return Err(SaveReadError::RecordTypeZero);
    }
    if item_quantity(record).is_none() {
        return Err(SaveReadError::InvalidTransform {
            message: "this item does not have an editable stack count".to_string(),
        });
    }
    if matches!(bounds, ItemQuantityBounds::Held { carry_cap: None }) {
        return Err(SaveReadError::InvalidTransform {
            message: "the held item carry limit is unavailable".to_string(),
        });
    }
    let limit = item_quantity_limit(record, bounds);
    if quantity > limit {
        return Err(SaveReadError::InvalidTransform {
            message: format!("requested item count {quantity} exceeds the limit of {limit}"),
        });
    }
    let mut patched = record.to_vec();
    if u32_at(record, 0x18) & ITEM_WIDE_COUNT_FLAG != 0 {
        patched[0x04..0x08].copy_from_slice(&quantity.to_le_bytes());
    } else {
        patched[0x04..0x06].copy_from_slice(&(quantity as u16).to_le_bytes());
    }
    Ok(patched)
}

/// True when two item records differ only in their count bytes.
pub fn only_count_differs(original: &[u8], replacement: &[u8]) -> bool {
    original.len() == ITEM_RECORD_BYTES
        && replacement.len() == ITEM_RECORD_BYTES
        && original[..0x04] == replacement[..0x04]
        && original[0x08..] == replacement[0x08..]
}

/// One change of the character block, gated on the stored original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum CharacterEdit {
    Currency {
        currency: Currency,
        expected: u64,
        replacement: u64,
    },
    Equipment {
        slot_index: usize,
        expected_original: Vec<u8>,
        replacement: Vec<u8>,
    },
    /// Free one occupied equipment slot as the game frees one, taking a worn
    /// item out of its sets; the free slot is built from the record found.
    RemoveEquipment {
        slot_index: usize,
        expected_original: Vec<u8>,
    },
    /// Write a new equipment record into a free slot and advance the save-wide
    /// key and serial counters past it, as the game does for a new item. The
    /// record was built for exactly `expected_free` and the counters `key` and
    /// `serial`; adds in one plan chain their counters in order.
    AddEquipment {
        slot_index: usize,
        expected_free: Vec<u8>,
        record: Vec<u8>,
        key: u32,
        serial: u32,
    },
    /// A count change of one item record; every other byte must stay.
    Item {
        container: ItemContainer,
        slot_index: usize,
        expected_original: Vec<u8>,
        replacement: Vec<u8>,
    },
}

impl CharacterEdit {
    fn describe(&self) -> String {
        match self {
            Self::Currency { currency, .. } => format!("currency {}", currency.label()),
            Self::Equipment { slot_index, .. }
            | Self::RemoveEquipment { slot_index, .. }
            | Self::AddEquipment { slot_index, .. } => format!("equipment slot {slot_index}"),
            Self::Item {
                container,
                slot_index,
                ..
            } => format!("{} item slot {slot_index}", container.label()),
        }
    }
}

/// Apply `edits` to a copy of `plain`, each gated on its expected original.
///
/// Every target may appear once. An equipment edit must replace an occupied
/// record with a record that still names an item; clearing a slot is
/// [`CharacterEdit::RemoveEquipment`] and creating into one is a separate
/// operation.
pub fn apply_character_edits(
    plain: &[u8],
    edits: &[CharacterEdit],
) -> Result<(Vec<u8>, Vec<usize>), SaveReadError> {
    if edits.is_empty() {
        return Err(SaveReadError::InvalidTransform {
            message: "at least one character edit is required".to_string(),
        });
    }
    let layout = crate::UserLayout::detect(plain)?;
    let mut removed = Vec::new();
    let count = edits
        .iter()
        .filter(|edit| matches!(edit, CharacterEdit::AddEquipment { .. }))
        .count();
    let reserved = equipment_reservations(plain, count)?;
    let mut identities = reserved.iter();
    let referenced = if count == 0 {
        std::collections::BTreeSet::new()
    } else {
        crate::loadout::ActiveBank::Held.referenced(plain)?
    };
    let mut seen: Vec<String> = Vec::new();
    let mut edited = plain.to_vec();
    let mut slots = Vec::new();
    for edit in edits {
        let target = edit.describe();
        if seen.contains(&target) {
            return Err(SaveReadError::InvalidTransform {
                message: format!("{target} cannot be edited twice in one plan"),
            });
        }
        seen.push(target.clone());
        match edit {
            CharacterEdit::Currency {
                currency,
                expected,
                replacement,
            } => {
                let offset = currency_offset(plain, *currency)?;
                let current = read_currency(plain, *currency)?;
                if current != *expected {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: target,
                        expected: expected.to_string(),
                        actual: current.to_string(),
                    });
                }
                edited[offset..offset + CURRENCY_WIDTH].copy_from_slice(&replacement.to_le_bytes());
            }
            CharacterEdit::Equipment {
                slot_index,
                expected_original,
                replacement,
            } => {
                if expected_original.len() != EQUIPMENT_RECORD_BYTES
                    || replacement.len() != EQUIPMENT_RECORD_BYTES
                {
                    return Err(SaveReadError::RecordLength {
                        expected: EQUIPMENT_RECORD_BYTES,
                        actual: expected_original.len().min(replacement.len()),
                    });
                }
                let current = equipment_record(plain, *slot_index)?;
                if equipment_slot_is_empty(current) {
                    return Err(SaveReadError::EmptyRecord {
                        slot_index: *slot_index,
                    });
                }
                if current != expected_original.as_slice() {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: target,
                        expected: crate::save::sha256_hex(expected_original),
                        actual: crate::save::sha256_hex(current),
                    });
                }
                if equipment_slot_is_empty(replacement) {
                    return Err(SaveReadError::RecordTypeZero);
                }
                let offset = layout
                    .equipment(*slot_index)
                    .ok_or(SaveReadError::SlotIndex { index: *slot_index })?;
                edited[offset..offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(replacement);
                slots.push(*slot_index);
            }
            CharacterEdit::RemoveEquipment {
                slot_index,
                expected_original,
            } => {
                let current = equipment_record(plain, *slot_index)?;
                if equipment_slot_is_empty(current) {
                    return Err(SaveReadError::EmptyRecord {
                        slot_index: *slot_index,
                    });
                }
                if current != expected_original.as_slice() {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: target,
                        expected: crate::save::sha256_hex(expected_original),
                        actual: crate::save::sha256_hex(current),
                    });
                }
                let freed = free_equipment_slot_unequipping(current)?;
                removed.push(*slot_index);
                let offset = layout
                    .equipment(*slot_index)
                    .ok_or(SaveReadError::SlotIndex { index: *slot_index })?;
                edited[offset..offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(&freed);
                slots.push(*slot_index);
            }
            CharacterEdit::AddEquipment {
                slot_index,
                expected_free,
                record,
                key,
                serial,
            } => {
                if referenced.contains(slot_index) {
                    return Err(SaveReadError::ActiveReference);
                }
                // Slots reflect earlier edits. Identities are bound to the
                // original snapshot, including items removed by this plan.
                let current = equipment_record(&edited, *slot_index)?;
                if !equipment_slot_is_empty(current) {
                    return Err(SaveReadError::SlotOccupied {
                        slot_index: *slot_index,
                    });
                }
                if current != expected_free.as_slice() {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: target,
                        expected: crate::save::sha256_hex(expected_free),
                        actual: crate::save::sha256_hex(current),
                    });
                }
                let counters = *identities.next().ok_or(SaveReadError::AllocationValue {
                    field: "generation serial",
                })?;
                if counters != (*key, *serial) {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: "equipment key and serial counters".to_string(),
                        expected: format!("{key:#x}/{serial:#x}"),
                        actual: format!("{:#x}/{:#x}", counters.0, counters.1),
                    });
                }
                let stored = |offset: usize| {
                    record
                        .get(offset..offset + 4)
                        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                };
                if record.len() != EQUIPMENT_RECORD_BYTES
                    || equipment_slot_is_empty(record)
                    || stored(0x1C) != Some(*key)
                    || stored(0x28) != Some(*serial)
                    || (layout == crate::UserLayout::Pc30001 && stored(0x2c) != Some(0))
                {
                    return Err(SaveReadError::InvalidTransform {
                        message: format!(
                            "{target}: the new record does not carry its key and serial"
                        ),
                    });
                }
                // Both successors were checked before admitting the batch.
                let next_serial = serial + 1;
                let offset = layout
                    .equipment(*slot_index)
                    .ok_or(SaveReadError::SlotIndex { index: *slot_index })?;
                edited[offset..offset + EQUIPMENT_RECORD_BYTES].copy_from_slice(record);
                edited[layout.inventory_key()..layout.inventory_key() + 4]
                    .copy_from_slice(&(key + 1).to_le_bytes());
                edited[layout.generation_serial()..layout.generation_serial() + 4]
                    .copy_from_slice(&next_serial.to_le_bytes());
                slots.push(*slot_index);
            }
            CharacterEdit::Item {
                container,
                slot_index,
                expected_original,
                replacement,
            } => {
                let current = item_record(plain, *container, *slot_index)?;
                if equipment_slot_is_empty(current) {
                    return Err(SaveReadError::EmptyRecord {
                        slot_index: *slot_index,
                    });
                }
                if current != expected_original.as_slice() {
                    return Err(SaveReadError::IntegrityMismatch {
                        path: target,
                        expected: crate::save::sha256_hex(expected_original),
                        actual: crate::save::sha256_hex(current),
                    });
                }
                if !only_count_differs(current, replacement) {
                    return Err(SaveReadError::InvalidTransform {
                        message: format!("{target}: only the count may change"),
                    });
                }
                let offset = layout.item_start(*container) + slot_index * ITEM_RECORD_BYTES;
                edited[offset..offset + ITEM_RECORD_BYTES].copy_from_slice(replacement);
            }
        }
    }
    crate::loadout::ActiveBank::Held.apply(plain, &mut edited, &removed)?;
    if !reserved.is_empty() {
        crate::loadout::identity::Occupied::verify(
            &edited,
            reserved.into_iter().map(|(_, id)| u64::from(id)),
        )?;
    }
    Ok((edited, slots))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn plain_with(amrita: u64, gold: u64) -> Vec<u8> {
        let mut plain = vec![0u8; EQUIPMENT_REGION_END + 0x100];
        let mut at = EQUIPMENT_REGION_END + 0x10;
        for (key, value) in [
            (Currency::Amrita.key(), amrita),
            (Currency::Gold.key(), gold),
        ] {
            plain[at..at + 4].copy_from_slice(&key.to_le_bytes());
            plain[at + 4..at + 8].copy_from_slice(&8u32.to_le_bytes());
            plain[at + 8..at + 16].copy_from_slice(&value.to_le_bytes());
            at += 16 + 1;
        }
        let slot = equipment_offset(3).unwrap();
        plain[slot..slot + 2].copy_from_slice(&0x8D5Bu16.to_le_bytes());
        plain[slot + 6] = 175;
        plain
    }

    /// A forged 甲斐国江 captured live (PC v2.02); its UI showed 近距离攻击精力伤害
    /// （地狱） +1.5%, 陷入水状态时精华槽增加 D+, 赋予造成伤害增加 and 风林火山.
    fn forged_record() -> Vec<u8> {
        let hex = [
            "5b8d5b8d0100af00af00000000000040000000000000000082010000d7c70000",
            "0100c3dc0000000017802600000000000300000046548c3f66a100000f000000",
            "4092003f0000803f00000000b6a70000e302000002000000551900be00000000",
            "000000008a520000763500003a0000004e0300d10000000000000000a64f0000",
            "24d5000000000000004c0154000000000000000000000000ffffffff00000000",
            "00000054000000000000000000000000ffffffff00000000000000ba00000000",
            "0000000000000000ffffffff000000000000002d000000000000000000000000",
            "0000000000000000ffffffff03000000",
        ]
        .concat();
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_live_equipment_record_decodes_to_its_ui_fields() {
        let fields = equipment_fields(&forged_record()).unwrap();
        assert_eq!(fields.item_id, 0x8D5B);
        assert_eq!(fields.level, 175);
        assert_eq!(fields.plus, 0);
        assert_eq!(fields.rarity, 3);
        assert_eq!(fields.seed, 0xDCC3);
        assert_eq!(
            fields.effects[..4],
            [(0xA166, 15), (0x02E3, 2), (0x3576, 58), (0xD524, 0)]
        );
        assert!(fields.effects[4..]
            .iter()
            .all(|(id, _)| *id == EMPTY_EFFECT_ID));
    }

    #[test]
    fn an_equipment_patch_writes_only_the_named_fields() {
        let record = forged_record();
        let patch = EquipmentPatch {
            plus: Some(20),
            effects: vec![
                EquipmentEffectPatch {
                    fixed_marker: FixedMarker::Preserve,
                    index: 0,
                    effect_id: 0x8D2B,
                    value: 4,
                    roll: None,
                    star: None,
                    role: None,
                    group: None,
                    category: None,
                    familiarity_applied: None,
                    skill_slot: None,
                },
                EquipmentEffectPatch {
                    fixed_marker: FixedMarker::Preserve,
                    index: 3,
                    effect_id: EMPTY_EFFECT_ID,
                    value: 9,
                    roll: None,
                    star: None,
                    role: None,
                    group: None,
                    category: None,
                    familiarity_applied: None,
                    skill_slot: None,
                },
            ],
            ..EquipmentPatch::default()
        };
        let patched = patch_equipment(&record, &patch).unwrap();
        let fields = equipment_fields(&patched).unwrap();
        assert_eq!(fields.plus, 20);
        assert_eq!(fields.level, 175);
        assert_eq!(fields.effects[0], (0x8D2B, 4));
        assert_eq!(fields.effects[3], (EMPTY_EFFECT_ID, 0));
        let changed: Vec<usize> = (0..record.len())
            .filter(|index| record[*index] != patched[*index])
            .collect();
        // Clearing entry 3 also clears its group marker at 0x7C.
        assert!(changed.iter().all(|offset| (0x0A..0x0C).contains(offset)
            || (0x38..0x40).contains(offset)
            || (0x7C..0x7E).contains(offset)
            || (0x80..0x88).contains(offset)));
        assert_eq!(&patched[0x7C..0x7E], &[0, 0]);
        let repeated = EquipmentPatch {
            effects: vec![patch.effects[0], patch.effects[0]],
            ..EquipmentPatch::default()
        };
        assert!(patch_equipment(&record, &repeated).is_err());
    }

    #[test]
    fn a_patch_can_toggle_the_hell_marker_and_skill_only() {
        let record = forged_record();
        assert!(!equipment_fields(&record).unwrap().hell);
        let to_hell = EquipmentPatch {
            hell: Some(true),
            hell_skill: Some(0xC0C1),
            ..EquipmentPatch::default()
        };
        let hell = patch_equipment(&record, &to_hell).unwrap();
        let fields = equipment_fields(&hell).unwrap();
        assert!(fields.hell);
        assert_eq!(fields.hell_skill, 0xC0C1);
        let changed: Vec<usize> = (0..record.len())
            .filter(|i| record[*i] != hell[*i])
            .collect();
        assert!(changed
            .iter()
            .all(|offset| matches!(offset, 0x10 | 0x11 | 0x1A)));
        let back = EquipmentPatch {
            hell: Some(false),
            hell_skill: Some(0),
            ..EquipmentPatch::default()
        };
        assert_eq!(patch_equipment(&hell, &back).unwrap(), record);
    }

    #[test]
    fn a_patch_and_builder_round_trip_enhanced_skill_bytes() {
        let record = forged_record();
        assert_eq!(equipment_fields(&record).unwrap().enhanced_skill, 0);

        let with_enhanced = patch_equipment(
            &record,
            &EquipmentPatch {
                enhanced_skill: Some(0x91B3),
                ..EquipmentPatch::default()
            },
        )
        .unwrap();
        assert_eq!(
            equipment_fields(&with_enhanced).unwrap().enhanced_skill,
            0x91B3
        );
        let changed: Vec<usize> = (0..record.len())
            .filter(|i| record[*i] != with_enhanced[*i])
            .collect();
        assert_eq!(changed, vec![0x12, 0x13]);

        // Omitting enhanced_skill preserves the existing +0x12 bytes untouched.
        let preserved = patch_equipment(
            &with_enhanced,
            &EquipmentPatch {
                level: Some(200),
                ..EquipmentPatch::default()
            },
        )
        .unwrap();
        assert_eq!(equipment_fields(&preserved).unwrap().enhanced_skill, 0x91B3);
        assert_eq!(equipment_fields(&preserved).unwrap().level, 200);

        // Explicit Some(0) clears +0x12 back to zero.
        let cleared = patch_equipment(
            &with_enhanced,
            &EquipmentPatch {
                enhanced_skill: Some(0),
                ..EquipmentPatch::default()
            },
        )
        .unwrap();
        assert_eq!(cleared, record);
    }

    #[test]
    fn an_effect_patch_can_set_the_roll_and_star_marker() {
        let record = forged_record();
        let with = |star: bool| EquipmentPatch {
            effects: vec![EquipmentEffectPatch {
                fixed_marker: FixedMarker::Preserve,
                index: 1,
                effect_id: 0x010A,
                value: 180,
                roll: Some(84),
                star: Some(star),
                role: None,
                group: None,
                category: None,
                familiarity_applied: None,
                skill_slot: None,
            }],
            ..EquipmentPatch::default()
        };
        let starred = patch_equipment(&record, &with(true)).unwrap();
        // Entry 1 starts at 0x4C: id +4, value +8, roll +0xC, flags +0xE.
        assert_eq!(starred[0x4C + 0xC], 84);
        assert_eq!(starred[0x4C + 0xE] & 0x04, 0x04);
        assert_eq!(starred[0x4C + 0xE] & !0x04, record[0x4C + 0xE] & !0x04);
        let plain = patch_equipment(&starred, &with(false)).unwrap();
        assert_eq!(plain[0x4C + 0xE] & 0x04, 0);
    }

    #[test]
    fn equipment_patch_writes_and_preserves_reroll_count_at_0x0c() {
        let record = forged_record();
        assert_eq!(u16::from_le_bytes([record[0x0C], record[0x0D]]), 0);
        let unchanged = patch_equipment(&record, &EquipmentPatch::default()).unwrap();
        assert_eq!(u16::from_le_bytes([unchanged[0x0C], unchanged[0x0D]]), 0);

        let bumped = patch_equipment(
            &record,
            &EquipmentPatch {
                reroll_count: Some(7),
                ..EquipmentPatch::default()
            },
        )
        .unwrap();
        assert_eq!(u16::from_le_bytes([bumped[0x0C], bumped[0x0D]]), 7);

        let preserved = patch_equipment(
            &bumped,
            &EquipmentPatch {
                locked: Some(true),
                ..EquipmentPatch::default()
            },
        )
        .unwrap();
        assert_eq!(u16::from_le_bytes([preserved[0x0C], preserved[0x0D]]), 7);
    }

    #[test]
    fn an_effect_patch_writes_the_group_marker_and_category_bits() {
        let record = forged_record();
        let patch = EquipmentPatch {
            effects: vec![EquipmentEffectPatch {
                fixed_marker: FixedMarker::Preserve,
                index: 1,
                effect_id: 0xD4F0,
                value: 126,
                roll: Some(86),
                star: Some(true),
                role: None,
                group: Some(0x766B),
                category: Some(0x1F),
                familiarity_applied: None,
                skill_slot: None,
            }],
            ..EquipmentPatch::default()
        };
        let patched = patch_equipment(&record, &patch).unwrap();
        // Entry 1 starts at 0x4C: group +0, category bits in +0xD.
        assert_eq!(&patched[0x4C..0x4E], &0x766Bu16.to_le_bytes());
        assert_eq!(patched[0x4C + 0xD] & 0x3F, 0x1F);
        assert_eq!(patched[0x4C + 0xD] & 0xC0, record[0x4C + 0xD] & 0xC0);
    }

    #[test]
    fn pc3_role_sync_updates_low_three_bits_and_preserves_high_bits_and_neighbors() {
        let mut record = forged_record();
        let target_flags = effect_offset(1) + 0xA;
        let neighbor_before = record[effect_offset(0) - 4..effect_offset(0) + 0x14].to_vec();

        for role in [
            SlotRole::Ordinary,
            SlotRole::Set,
            SlotRole::Grace,
            SlotRole::Empty,
        ] {
            for old_low in 0u8..=7 {
                for high in (0u8..=248).step_by(8) {
                    record[target_flags] = high | old_low;
                    for star in [None, Some(false), Some(true)] {
                        let effect_id = if role == SlotRole::Empty {
                            EMPTY_EFFECT_ID
                        } else {
                            0x010A
                        };
                        let patch = EquipmentPatch {
                            effects: vec![EquipmentEffectPatch {
                                fixed_marker: FixedMarker::Preserve,
                                index: 1,
                                effect_id,
                                value: 180,
                                roll: None,
                                star,
                                role: Some(role),
                                group: None,
                                category: None,
                                familiarity_applied: None,
                                skill_slot: None,
                            }],
                            ..EquipmentPatch::default()
                        };
                        let patched = patch_equipment(&record, &patch).unwrap();
                        let expected_low = if role == SlotRole::Empty {
                            0
                        } else {
                            let star_bit = match star {
                                Some(true) => 0x04,
                                Some(false) => 0x00,
                                None => old_low & 0x04,
                            };
                            role.flag_bits() | star_bit
                        };
                        assert_eq!(patched[target_flags], high | expected_low);
                        assert_eq!(
                            &patched[effect_offset(0) - 4..effect_offset(0) + 0x14],
                            neighbor_before.as_slice()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fixed_marker_is_host_only_and_independent_of_category_and_flags() {
        for index in 0..7 {
            let at = effect_offset(index);
            for high in [0, 0x40, 0x80, 0xc0] {
                for flags in [0x08, 0x10, 0x20, 0x40, 0x80, 0xff] {
                    let mut raw = forged_record();
                    raw[at + 9] = high | 9;
                    raw[at + 10] = flags;
                    let mut patch: EquipmentPatch = serde_json::from_value(serde_json::json!({
                        "effects":[{"index":index,"effect_id":266,"value":180,"fixed_marker":"Set"}]
                    }))
                    .unwrap();
                    assert_eq!(patch.effects[0].fixed_marker, FixedMarker::Preserve);
                    for marker in [FixedMarker::Preserve, FixedMarker::Set, FixedMarker::Clear] {
                        for category in [None, Some(0x1f)] {
                            patch.effects[0].fixed_marker = marker;
                            patch.effects[0].category = category;
                            let mut expected = raw.clone();
                            expected[at..at + 4].copy_from_slice(&266u32.to_le_bytes());
                            expected[at + 4..at + 8].copy_from_slice(&180u32.to_le_bytes());
                            let fixed = match marker {
                                FixedMarker::Preserve => high & 64,
                                FixedMarker::Set => 64,
                                FixedMarker::Clear => 0,
                            };
                            expected[at + 9] = (high & 128) | fixed | category.unwrap_or(9);
                            assert_eq!(patch_equipment(&raw, &patch).unwrap(), expected);
                        }
                    }
                    assert!(serde_json::to_value(&patch).unwrap()["effects"][0]
                        .get("fixed_marker")
                        .is_none());
                }
            }
        }
    }

    fn plain_with_items() -> Vec<u8> {
        let end = ItemContainer::Storage.save_offset()
            + ItemContainer::Storage.slots() * ITEM_RECORD_BYTES;
        let mut plain = vec![0u8; end + 0x10];
        for container in ItemContainer::ALL {
            let start = container.save_offset();
            let size = (container.slots() * ITEM_RECORD_BYTES) as u32;
            plain[start - 8..start - 4].copy_from_slice(&(size + 4).to_le_bytes());
            plain[start - 4..start].copy_from_slice(&size.to_le_bytes());
        }
        // 仙药 held x8 (wide count), 铁甲片 held 623127, 仙药 stored x6734.
        let put = |plain: &mut Vec<u8>,
                   container: ItemContainer,
                   slot: usize,
                   id: u16,
                   count: u32,
                   flags: u32| {
            let at = container.save_offset() + slot * ITEM_RECORD_BYTES;
            plain[at..at + 2].copy_from_slice(&id.to_le_bytes());
            plain[at + 4..at + 8].copy_from_slice(&count.to_le_bytes());
            plain[at + 0x18..at + 0x1C].copy_from_slice(&flags.to_le_bytes());
            plain[at + 0x40] = 0x5A;
        };
        put(&mut plain, ItemContainer::Held, 0, 0x05E7, 8, 0x20_0000);
        put(
            &mut plain,
            ItemContainer::Held,
            86,
            0xCE16,
            623_127,
            0x20_0000,
        );
        put(
            &mut plain,
            ItemContainer::Storage,
            2,
            0x05E7,
            6734,
            0x20_0002,
        );
        put(&mut plain, ItemContainer::Held, 5, 0x1234, 1, 0x80_0000);
        put(&mut plain, ItemContainer::Held, 6, 0x2224, 0, 0x00_0081);
        put(&mut plain, ItemContainer::Held, 7, 0x8DB5, 0, 0x10_0080);
        put(&mut plain, ItemContainer::Held, 8, 0xD2A9, 9010, 0x00_0080);
        plain
    }

    #[test]
    fn item_arrays_follow_the_equipment_and_carry_counts() {
        assert_eq!(ItemContainer::Held.save_offset(), 0x30_2832);
        assert_eq!(ItemContainer::Storage.save_offset(), 0x35_779E);
        let plain = plain_with_items();
        let held = item_record(&plain, ItemContainer::Held, 86).unwrap();
        assert_eq!(item_quantity(held), Some(623_127));
        let stored = item_record(&plain, ItemContainer::Storage, 2).unwrap();
        assert_eq!(item_quantity(stored), Some(6734));
        for slot in [5, 6, 7, 8] {
            let single = item_record(&plain, ItemContainer::Held, slot).unwrap();
            assert_eq!(item_quantity(single), None, "slot {slot}");
            let held = ItemQuantityBounds::Held { carry_cap: Some(1) };
            assert!(patch_item_quantity(single, 3, held).is_err(), "slot {slot}");
        }
        let mut broken = plain.clone();
        let start = ItemContainer::Storage.save_offset();
        broken[start - 4] ^= 1;
        assert!(item_record(&broken, ItemContainer::Storage, 2).is_err());
    }

    #[test]
    fn item_edits_change_only_the_count() {
        let plain = plain_with_items();
        let original = item_record(&plain, ItemContainer::Storage, 2)
            .unwrap()
            .to_vec();
        let replacement =
            patch_item_quantity(&original, 9999, ItemQuantityBounds::Storage).unwrap();
        let edit = CharacterEdit::Item {
            container: ItemContainer::Storage,
            slot_index: 2,
            expected_original: original.clone(),
            replacement: replacement.clone(),
        };
        let (edited, _) = apply_character_edits(&plain, &[edit]).unwrap();
        let after = item_record(&edited, ItemContainer::Storage, 2).unwrap();
        assert_eq!(item_quantity(after), Some(9999));
        assert_eq!(
            item_record(&edited, ItemContainer::Held, 0).unwrap(),
            item_record(&plain, ItemContainer::Held, 0).unwrap()
        );

        let mut sneaky = replacement.clone();
        sneaky[0] = 0x99;
        let rejected = CharacterEdit::Item {
            container: ItemContainer::Storage,
            slot_index: 2,
            expected_original: original.clone(),
            replacement: sneaky,
        };
        assert!(apply_character_edits(&plain, &[rejected]).is_err());
        let stale = CharacterEdit::Item {
            container: ItemContainer::Storage,
            slot_index: 2,
            expected_original: replacement.clone(),
            replacement,
        };
        assert!(apply_character_edits(&plain, &[stale]).is_err());
    }

    #[test]
    fn currencies_are_read_by_key() {
        let plain = plain_with(0, 19_072_714);
        assert_eq!(read_currency(&plain, Currency::Amrita).unwrap(), 0);
        assert_eq!(read_currency(&plain, Currency::Gold).unwrap(), 19_072_714);
    }

    #[test]
    fn a_duplicated_or_missing_key_fails_closed() {
        let mut plain = plain_with(1, 2);
        assert!(tagged_value_offset(&plain, 0xDEAD_BEEF, 8).is_err());
        let copy = EQUIPMENT_REGION_END + 0x60;
        plain[copy..copy + 4].copy_from_slice(&Currency::Gold.key().to_le_bytes());
        plain[copy + 4..copy + 8].copy_from_slice(&8u32.to_le_bytes());
        assert!(read_currency(&plain, Currency::Gold).is_err());
        assert_eq!(read_currency(&plain, Currency::Amrita).unwrap(), 1);
    }

    #[test]
    fn edits_are_gated_on_the_stored_original() {
        let plain = plain_with(0, 5);
        let stale = CharacterEdit::Currency {
            currency: Currency::Gold,
            expected: 4,
            replacement: 9,
        };
        assert!(apply_character_edits(&plain, &[stale]).is_err());
        let fresh = CharacterEdit::Currency {
            currency: Currency::Gold,
            expected: 5,
            replacement: 9,
        };
        let (edited, slots) = apply_character_edits(&plain, &[fresh]).unwrap();
        assert_eq!(read_currency(&edited, Currency::Gold).unwrap(), 9);
        assert!(slots.is_empty());
        let changed = plain.iter().zip(&edited).filter(|(a, b)| a != b).count();
        assert!(changed <= 8);
    }

    #[test]
    fn equipment_edits_replace_only_occupied_records() {
        let plain = plain_with(0, 0);
        let original = equipment_record(&plain, 3).unwrap().to_vec();
        let mut replacement = original.clone();
        replacement[0x0A] = 20;
        let edit = CharacterEdit::Equipment {
            slot_index: 3,
            expected_original: original.clone(),
            replacement: replacement.clone(),
        };
        let (edited, slots) = apply_character_edits(&plain, std::slice::from_ref(&edit)).unwrap();
        assert_eq!(
            equipment_record(&edited, 3).unwrap(),
            replacement.as_slice()
        );
        assert_eq!(slots, vec![3]);
        assert!(apply_character_edits(&plain, &[edit.clone(), edit]).is_err());

        let empty = CharacterEdit::Equipment {
            slot_index: 4,
            expected_original: equipment_record(&plain, 4).unwrap().to_vec(),
            replacement: replacement.clone(),
        };
        assert!(apply_character_edits(&plain, &[empty]).is_err());
        let mut cleared = replacement;
        cleared[0] = 0;
        cleared[1] = 0;
        let clearing = CharacterEdit::Equipment {
            slot_index: 3,
            expected_original: original,
            replacement: cleared,
        };
        assert!(apply_character_edits(&plain, &[clearing]).is_err());

        let removal = CharacterEdit::RemoveEquipment {
            slot_index: 3,
            expected_original: equipment_record(&plain, 3).unwrap().to_vec(),
        };
        let (removed, slots) =
            apply_character_edits(&plain, std::slice::from_ref(&removal)).unwrap();
        assert!(equipment_slot_is_empty(
            equipment_record(&removed, 3).unwrap()
        ));
        assert_eq!(slots, vec![3]);
        let stale = CharacterEdit::RemoveEquipment {
            slot_index: 3,
            expected_original: vec![0; EQUIPMENT_RECORD_BYTES],
        };
        assert!(apply_character_edits(&plain, &[stale]).is_err());
        let free = CharacterEdit::RemoveEquipment {
            slot_index: 4,
            expected_original: equipment_record(&plain, 4).unwrap().to_vec(),
        };
        assert!(apply_character_edits(&plain, &[free]).is_err());
        assert!(apply_character_edits(&plain, &[removal, edit_again(&plain)]).is_err());
    }

    fn edit_again(plain: &[u8]) -> CharacterEdit {
        let original = equipment_record(plain, 3).unwrap().to_vec();
        let mut replacement = original.clone();
        replacement[0x0A] = 7;
        CharacterEdit::Equipment {
            slot_index: 3,
            expected_original: original,
            replacement,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod free_slot_tests {
    use super::*;

    /// A free slot of a live PC v2.02 inventory, as the game left it.
    const LIVE_FREE_SLOT: &str = "00000000000000000000000000000040000000000000000002000000000000000000000000000000ffffffffffffffffff00000000000000ffffffff000000000000000f000000000000000000000000ffffffff0000000000000000000000000000000000000000ffffffff000000000000000f000000000000000000000000ffffffff0000000000000041000000000000000000000000ffffffff00000000000000ef000000000000000000000000ffffffff000000000000000f000000000000000000000000ffffffff000000000000003f0000a63f000000000000000000000000000000001100000011000000";

    fn live_free_slot() -> Vec<u8> {
        (0..LIVE_FREE_SLOT.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&LIVE_FREE_SLOT[index..index + 2], 16).unwrap())
            .collect()
    }

    /// The slot with an item in it: every byte the game clears is filled.
    fn occupied_from(free: &[u8]) -> Vec<u8> {
        let mut record = free.to_vec();
        record[0..0x28].copy_from_slice(&[0x5A; 0x28]);
        record[0x28..0x34].copy_from_slice(&[0x07; 0x0C]);
        for index in 0..EQUIPMENT_EFFECT_COUNT {
            let entry = 0x34 + index * EQUIPMENT_EFFECT_STRIDE;
            record[entry..entry + 2].copy_from_slice(&[0x12, 0x34]);
            record[entry + 4..entry + 0xE].copy_from_slice(&[0x21; 0x0A]);
            record[entry + 0x10..entry + 0x12].copy_from_slice(&[0x43, 0x65]);
            record[entry + 0x14..entry + 0x18].copy_from_slice(&[0x66; 4]);
        }
        record[0xDC..0xE8].copy_from_slice(&[0x77; 0x0C]);
        record
    }

    #[test]
    fn a_freed_record_is_the_slot_the_game_leaves() {
        let free = live_free_slot();
        let occupied = occupied_from(&free);
        assert!(!equipment_slot_is_empty(&occupied));
        assert!(!equipment_is_worn(&occupied));
        assert_eq!(free_equipment_slot(&occupied).unwrap(), free);
        assert!(
            free_equipment_slot(&free).is_err(),
            "a free slot is not freed again"
        );
    }

    #[test]
    fn a_worn_record_is_refused() {
        for offset in EQUIPMENT_SET_OFFSETS {
            let mut worn = occupied_from(&live_free_slot());
            worn[offset..offset + 4].copy_from_slice(&4u32.to_le_bytes());
            assert!(equipment_is_worn(&worn));
            assert!(equipment_fields(&worn).unwrap().worn);
            assert!(free_equipment_slot(&worn).is_err());
        }
    }

    #[test]
    fn a_save_removal_takes_a_worn_record_out_of_its_sets() {
        let free = live_free_slot();
        let mut worn = occupied_from(&free);
        worn[0xE8..0xEC].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(free_equipment_slot_unequipping(&worn).unwrap(), free);
        assert!(!equipment_is_worn(
            &free_equipment_slot_unequipping(&worn).unwrap()
        ));
        assert!(free_equipment_slot_unequipping(&free).is_err());
    }

    /// PC v2.02, owner's save: slot 1464 before and after one blacksmith
    /// purchase of 木刀 (`0x27BF`), key `0xC86F`, serial `0x26B007`.
    const PURCHASE_FREE: &str = "00000000000000000000000000000040000000000000000002000000000000000000000000000000ffffffffffffffffff00000000000000ffffffff000000000000000f000000000000000000000000ffffffff0000000000000000000000000000000000000000ffffffff000000000000000f000000000000000000000000ffffffff0000000000000041000000000000000000000000ffffffff00000000000000ef000000000000000000000000ffffffff000000000000000f000000000000000000000000ffffffff000000000000003f0000a63f000000000000000000000000000000001100000011000000";
    const PURCHASE_RECORD: &str = "bf27bf270100af00af000000000000400000000000000000800100006fc800000100affc0000000007b026000000000003000000093c0000f16800002a0000004f8300d50000000000000000d0a78c3f8915000050000000419f003f0000803f00000000a9610000e51600000b000000530900a0000000000000000000000000ffffffff00000000000000f4000000000000000000000000ffffffff00000000000000d5000000000000000000000000ffffffff000000000000009c000000000000000000000000ffffffff00000000000000ae00000000000000000000000000000000000000001100000011000000";

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    fn purchased_item() -> NewEquipment {
        let random =
            |group: u16, effect_id: u32, value: u32, roll: u8, category: u8| NewEquipmentEffect {
                role: NewEntryRole::Random,
                effect_id,
                value,
                roll,
                star: false,
                skill_slot: false,
                group,
                category,
            };
        NewEquipment {
            item_id: 0x27BF,
            level: 0xAF,
            plus: 0,
            rarity: 3,
            hell: false,
            hell_skill: 0,
            enhanced_skill: None,
            set_bonus_plus: false,
            reroll_count: 0,
            effects: [
                Some(random(0x3C09, 0x68F1, 42, 79, 0x03)),
                Some(random(0xA7D0, 0x1589, 80, 65, 0x1F)),
                Some(random(0x61A9, 0x16E5, 11, 83, 0x09)),
                None,
                None,
                None,
                None,
            ],
        }
    }

    #[test]
    fn a_new_record_writes_enhanced_skill_only_when_non_hell() {
        let free = unhex(PURCHASE_FREE);
        let mut item = purchased_item();
        item.rarity = 5;
        item.enhanced_skill = Some(0x0606);
        let built = build_equipment_record(&free, &item, 0xC86F, 0x26B007).unwrap();
        assert_eq!(equipment_fields(&built).unwrap().enhanced_skill, 0x0606);
        assert_eq!(equipment_fields(&built).unwrap().hell_skill, 0);

        // Clearing to None writes 0.
        item.enhanced_skill = None;
        let built_zero = build_equipment_record(&free, &item, 0xC86F, 0x26B007).unwrap();
        assert_eq!(equipment_fields(&built_zero).unwrap().enhanced_skill, 0);

        // Setting hell forces +0x12 to 0 even if enhanced_skill was populated directly.
        item.hell = true;
        item.hell_skill = 0x3435;
        item.enhanced_skill = Some(0x0606);
        let built_hell = build_equipment_record(&free, &item, 0xC86F, 0x26B007).unwrap();
        assert_eq!(equipment_fields(&built_hell).unwrap().hell_skill, 0x3435);
        assert_eq!(equipment_fields(&built_hell).unwrap().enhanced_skill, 0);
    }

    #[test]
    fn a_new_record_writes_reroll_count_at_0x0c() {
        let free = unhex(PURCHASE_FREE);
        let mut item = purchased_item();
        let built_zero = build_equipment_record(&free, &item, 0xC86F, 0x26B007).unwrap();
        assert_eq!(u16::from_le_bytes([built_zero[0x0C], built_zero[0x0D]]), 0);

        item.reroll_count = 1;
        let built_one = build_equipment_record(&free, &item, 0xC86F, 0x26B007).unwrap();
        assert_eq!(u16::from_le_bytes([built_one[0x0C], built_one[0x0D]]), 1);
    }

    #[test]
    fn a_new_record_matches_the_one_the_game_wrote_for_a_purchase() {
        let free = unhex(PURCHASE_FREE);
        let game = unhex(PURCHASE_RECORD);
        let built = build_equipment_record(&free, &purchased_item(), 0xC86F, 0x26B007).unwrap();
        // Bytes the game fills from state this tool does not model: the
        // purchase flag (0x180 against a drop's 0x82), the seed, and per entry
        // the second group word, the forge-material marker bits, the
        // undefined +0x0F byte and the optional scaled fields +0x10..+0x17.
        let mut unmodelled = vec![0x18, 0x19, 0x22, 0x23];
        for index in 0..EQUIPMENT_EFFECT_COUNT {
            let entry = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE;
            unmodelled.extend([entry + 2, entry + 3, entry + 0x0F]);
            unmodelled.extend(entry + 0x10..entry + EQUIPMENT_EFFECT_STRIDE);
        }
        for (offset, (ours, theirs)) in built.iter().zip(&game).enumerate() {
            if unmodelled.contains(&offset) {
                continue;
            }
            let mask =
                if (0x34..0x34 + 7 * 0x18).contains(&offset) && (offset - 0x34) % 0x18 == 0x0D {
                    0x3F
                } else {
                    0xFF
                };
            assert_eq!(ours & mask, theirs & mask, "byte {offset:#x}");
        }
        let fields = equipment_fields(&built).unwrap();
        assert_eq!(
            (
                fields.item_id,
                fields.level,
                fields.rarity,
                fields.inventory_key
            ),
            (0x27BF, 0xAF, 3, 0xC86F)
        );
        assert!(!fields.worn);
    }

    fn plain_with_counters(key: u32, serial: u32) -> Vec<u8> {
        let mut plain = vec![0u8; NEXT_GENERATION_SERIAL_OFFSET + 0x10];
        let free = unhex(PURCHASE_FREE);
        for slot in 0..4 {
            let at = equipment_offset(slot).unwrap();
            plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&free);
        }
        let at = equipment_offset(1).unwrap();
        plain[at..at + EQUIPMENT_RECORD_BYTES].copy_from_slice(&unhex(PURCHASE_RECORD));
        plain[NEXT_INVENTORY_KEY_OFFSET..NEXT_INVENTORY_KEY_OFFSET + 4]
            .copy_from_slice(&key.to_le_bytes());
        plain[NEXT_GENERATION_SERIAL_OFFSET..NEXT_GENERATION_SERIAL_OFFSET + 4]
            .copy_from_slice(&serial.to_le_bytes());
        plain
    }

    #[test]
    fn new_items_go_after_the_occupied_tail_and_take_consecutive_counters() {
        let plain = plain_with_counters(0x100, 0x5000);
        assert_eq!(equipment_counters(&plain).unwrap(), (0x100, 0x5000));
        let first = next_free_equipment_slot(&plain, &[]).unwrap();
        assert_eq!(first, 2, "the first free slot after the occupied tail");
        let second = next_free_equipment_slot(&plain, &[first]).unwrap();
        assert_eq!(second, 3);
        let add = |slot: usize, key: u32, serial: u32| CharacterEdit::AddEquipment {
            slot_index: slot,
            expected_free: equipment_record(&plain, slot).unwrap().to_vec(),
            record: build_equipment_record(&unhex(PURCHASE_FREE), &purchased_item(), key, serial)
                .unwrap(),
            key,
            serial,
        };
        let (edited, slots) = apply_character_edits(
            &plain,
            &[add(first, 0x100, 0x5000), add(second, 0x101, 0x5001)],
        )
        .unwrap();
        assert_eq!(slots, vec![first, second]);
        assert_eq!(equipment_counters(&edited).unwrap(), (0x102, 0x5002));
        assert_eq!(
            equipment_fields(equipment_record(&edited, second).unwrap())
                .unwrap()
                .inventory_key,
            0x101
        );
        // Nothing outside the two slots and the counters changed.
        for (offset, (before, after)) in plain.iter().zip(&edited).enumerate() {
            let inside = [first, second].iter().any(|slot| {
                let at = equipment_offset(*slot).unwrap();
                (at..at + EQUIPMENT_RECORD_BYTES).contains(&offset)
            }) || (NEXT_INVENTORY_KEY_OFFSET..NEXT_INVENTORY_KEY_OFFSET + 4)
                .contains(&offset)
                || (NEXT_GENERATION_SERIAL_OFFSET..NEXT_GENERATION_SERIAL_OFFSET + 4)
                    .contains(&offset);
            if !inside {
                assert_eq!(before, after, "byte {offset:#x}");
            }
        }
        // A plan built for other counters, an occupied slot, or a repeat is refused.
        assert!(apply_character_edits(&plain, &[add(first, 0x101, 0x5001)]).is_err());
        assert!(apply_character_edits(&plain, &[add(1, 0x100, 0x5000)]).is_err());
        assert!(apply_character_edits(
            &plain,
            &[add(first, 0x100, 0x5000), add(first, 0x101, 0x5001)]
        )
        .is_err());
        assert!(apply_character_edits(
            &plain_with_counters(u32::MAX, 1),
            &[add(first, u32::MAX, 1)]
        )
        .is_err());
        for key in [0xFFFF, 0x1_0000, 255_761, u32::MAX - 1] {
            let source = plain_with_counters(key, 1);
            let (added, _) = apply_character_edits(&source, &[add(first, key, 1)]).unwrap();
            assert_eq!(equipment_counters(&added).unwrap(), (key + 1, 2));
            assert_eq!(
                equipment_fields(equipment_record(&added, first).unwrap())
                    .unwrap()
                    .inventory_key,
                key
            );
            assert_eq!(
                equipment_record(&source, 1).unwrap(),
                equipment_record(&added, 1).unwrap()
            );
        }
        assert!(apply_character_edits(&plain_with_counters(0, 1), &[add(first, 0, 1)]).is_err());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod generation_state_tests {
    use super::*;

    /// The progress object as the owner's PC v2.02 save serializes it.
    fn serialized(difficulty: u8, a: [u32; 8], b: [u32; 8]) -> Vec<u8> {
        let mut plain = vec![0u8; 0x40];
        plain.extend([0xE4, 0x9C, 0x2D, 0x38, 1, 0, 0, 0, 3]);
        plain.extend(DIFFICULTY_TAG);
        plain.push(difficulty);
        for (tag, values) in COUNTER_TAGS.iter().zip([a, b, [0; 8]]) {
            plain.extend(tag);
            for value in values {
                plain.extend(value.to_le_bytes());
            }
        }
        plain.extend([0u8; 0x40]);
        plain
    }

    #[test]
    fn highest_played_includes_current_and_only_positive_other_journeys() {
        let mut state = super::GenerationProgress {
            difficulty: 2,
            counters: [[0; 8]; 3],
        };
        assert_eq!(state.highest_played(), 2);
        state.counters[1][4] = 1;
        assert_eq!(state.highest_played(), 4);
    }

    #[test]
    fn the_generator_state_is_read_from_the_progress_object() {
        let a = [0, 6510, 6510, 6510, 0, 0, 0, 0];
        let b = [0, 7710, 7710, 7710, 0, 0, 0, 0];
        let state = generation_progress(&serialized(3, a, b)).unwrap();
        assert_eq!(state.difficulty, 3);
        assert_eq!(state.progress(3), [6510, 7710, 0, 7710]);
        assert_eq!(state.difficulties(), vec![1, 2, 3]);
        // A save on difficulty 2 with difficulty 3 untouched.
        let early = generation_progress(&serialized(
            2,
            [0, 6510, 2200, 0, 0, 0, 0, 0],
            [0, 7350, 0, 0, 0, 0, 0, 0],
        ))
        .unwrap();
        assert_eq!(early.progress(2), [2200, 0, 0, 2200]);
        assert_eq!(early.difficulties(), vec![1, 2]);
        // Missing, repeated or out-of-range fields fail closed.
        let mut twice = serialized(3, a, b);
        twice.extend(serialized(3, a, b));
        assert!(generation_progress(&twice).is_none());
        assert!(generation_progress(&serialized(0, a, b)).is_none());
        assert!(generation_progress(&[0u8; 64]).is_none());
    }

    #[test]
    fn the_native_skill_array_reads_the_learned_flag_and_skips_zero_keys() {
        fn skill(key: u16, learned: u8, equipped: u8) -> Vec<u8> {
            let mut row = Vec::new();
            for (tag, value) in [
                (0xE6A3_A9B0u32, key.to_le_bytes().to_vec()),
                (0xCC03_F7B1, vec![learned]),
                (0x5E29_6F9C, vec![equipped]),
                (0xC573_E184, 1u16.to_le_bytes().to_vec()),
                (0x5EA8_3962, 1u16.to_le_bytes().to_vec()),
                (0x0474_B37D, 0u64.to_le_bytes().to_vec()),
            ] {
                row.extend(tag.to_le_bytes());
                row.extend((value.len() as u32).to_le_bytes());
                row.extend(value);
            }
            row
        }

        let mut plain = [0x9BB2_31A2u32, 128004, 2000]
            .map(u32::to_le_bytes)
            .concat();
        plain.extend(skill(0x9B3B, 1, 0));
        plain.extend(skill(0xA098, 0, 1));
        plain.extend(skill(0xB9BB, 1, 1));
        plain.extend(skill(0xB9BB, 0, 1));
        plain.extend(skill(0, 1, 0));
        plain.extend(skill(0, 0, 0).repeat(1995));
        assert_eq!(
            learned_skill_keys(&plain),
            Some([0x9B3B].into_iter().collect())
        );
        assert_eq!(learned_skill_keys(&plain[..plain.len() - 1]), None);
        plain[12 + 14] ^= 1;
        assert_eq!(learned_skill_keys(&plain), None);
    }

    /// The load-menu block of the owner's level-364 save (2026-10-11 capture).
    fn with_summary(mut plain: Vec<u8>) -> Vec<u8> {
        for (offset, value) in SUMMARY_HEADER {
            plain[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        // Account-specific, not part of the format (UI-028).
        plain[0x10..0x14].copy_from_slice(&0x415B_F311u32.to_le_bytes());
        plain[0x20..0x24].copy_from_slice(&0x6AC4_4D23u32.to_le_bytes());
        plain[0x28..0x2C].copy_from_slice(&364u32.to_le_bytes());
        plain[0x30..0x38].copy_from_slice(&694_875_282_830u64.to_le_bytes());
        plain
    }

    #[test]
    fn the_load_menu_summary_reads_level_play_time_and_playthrough() {
        let a = [0, 6510, 6510, 6510, 0, 0, 0, 0];
        let summary = save_summary(&with_summary(serialized(3, a, a))).unwrap();
        assert_eq!(
            summary,
            SaveSummary {
                character_level: 364,
                // 193:01 of play.
                play_time_seconds: 694_875,
                saved_at_unix: 0x6AC4_4D23,
                playthrough: Some(3),
            }
        );
        // Without the v2.02 header, or with an implausible level, there is no summary.
        assert!(save_summary(&serialized(3, a, a)).is_none());
        let mut zero = with_summary(serialized(3, a, a));
        zero[0x28..0x2C].copy_from_slice(&0u32.to_le_bytes());
        assert!(save_summary(&zero).is_none());
        // An unreadable progress object leaves only the playthrough unknown.
        let mut bare = with_summary(vec![0u8; 0x80]);
        bare.truncate(0x80);
        assert_eq!(save_summary(&bare).unwrap().playthrough, None);
    }

    #[test]
    fn protection_and_favourite_are_separate_flag_bits() {
        let mut record = vec![0u8; EQUIPMENT_RECORD_BYTES];
        let marks = |record: &[u8]| {
            let fields = equipment_fields(record).unwrap();
            (fields.locked, fields.favorite)
        };
        // The owner's capture: 0x80 -> 0x84 (protect), 0x20084 (favourite,
        // which also protects), 0x84 (favourite removed, protection kept).
        for (flags, expected) in [
            (0x80u32, (false, false)),
            (0x84, (true, false)),
            (0x2_0084, (true, true)),
            (0x2_0080, (false, true)),
        ] {
            record[0x18..0x1C].copy_from_slice(&flags.to_le_bytes());
            assert_eq!(marks(&record), expected, "{flags:#x}");
            let scroll = crate::layout::record_marks(&record).unwrap();
            assert_eq!((scroll.locked, scroll.favorite), expected, "{flags:#x}");
        }
        assert!(crate::layout::record_marks(&[0u8; 0x1A]).is_none());
    }

    #[test]
    fn a_generated_record_gets_the_inventory_fields() {
        let mut free = vec![0u8; EQUIPMENT_RECORD_BYTES];
        for index in 0..EQUIPMENT_EFFECT_COUNT {
            let entry = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE;
            free[entry + 4..entry + 8].copy_from_slice(&EMPTY_EFFECT_ID.to_le_bytes());
            free[entry + 0x0F] = 0x3F;
        }
        let mut generated = vec![0u8; EQUIPMENT_RECORD_BYTES];
        generated[0..4].copy_from_slice(&[0xBF, 0x27, 0xBF, 0x27]);
        generated[0x0F] = 0x40;
        generated[0x18] = 2;
        generated[0x20..0x24].copy_from_slice(&0x3A5C_0001u32.to_le_bytes());
        generated[0x28..0x30].fill(0xFF);
        generated[0x30] = 4;
        for index in 0..EQUIPMENT_EFFECT_COUNT {
            let entry = EQUIPMENT_EFFECT_ID_OFFSET - 4 + index * EQUIPMENT_EFFECT_STRIDE;
            generated[entry + 4..entry + 8].copy_from_slice(&EMPTY_EFFECT_ID.to_le_bytes());
        }
        let record = build_generated_equipment_record(&free, &generated, 0xC870, 0x26B008).unwrap();
        assert_eq!(record[0x18], 0x82);
        assert_eq!(&record[0x1C..0x20], &0xC870u32.to_le_bytes());
        assert_eq!(&record[0x28..0x30], &[0x08, 0xB0, 0x26, 0, 0, 0, 0, 0]);
        assert_eq!(&record[0x20..0x24], &0x3A5C_0001u32.to_le_bytes());
        assert_eq!(&record[0xE8..0xF0], &[0x11, 0, 0, 0, 0x11, 0, 0, 0]);
        assert_eq!(record[0x34 + 0x0F], 0x3F);
        assert!(!equipment_is_worn(&record));
        assert!(build_generated_equipment_record(&generated, &generated, 1, 1).is_err());
    }
}
