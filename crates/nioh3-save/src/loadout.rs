//! PC 3.0.2.0 character tags and Shrine Battle Preparation preset writes.
//! Walk immediate siblings only, never scan payloads or hardcode save offsets.
use crate::codec::{patch_user_checksum, verify_user_checksum, USER_CHECKSUM_VALUE_OFFSET};
use crate::layout::{
    record_marks, set_record_marks, RECORD_FLAG_WORD_OFFSET, RECORD_LOCK_FLAG, USER_SAVE_BYTES,
};
use crate::UserLayout;
use nioh3_domain::loadout::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
type Result<T> = std::result::Result<T, Error>;
type WriteResult<T> = std::result::Result<T, WriteError>;
const HELD_EQUIP_CAPACITY_LIMIT: usize = 2000;
fn allocations(rows: impl Iterator<Item = Result<(u32, u32)>>) -> Result<Vec<u32>> {
    let mut values = vec![0; 10];
    let mut seen = BTreeSet::new();
    for row in rows {
        let (key, amount) = row?;
        if (key, amount) == (0, 0) {
            continue;
        }
        if !seen.insert(key) {
            return Err(Error::Field);
        }
        *values.get_mut(key as usize).ok_or(Error::Field)? = amount;
    }
    Ok(values)
}
fn u(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn s(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn tags(mut b: &[u8]) -> Result<BTreeMap<u32, &[u8]>> {
    let mut out = BTreeMap::new();
    while !b.is_empty() {
        if b.len() < 8 {
            return Err(Error::Layout);
        }
        let tag = u(b, 0);
        if tag == 0 {
            if b.iter().any(|&v| v != 0) {
                return Err(Error::Layout);
            }
            break;
        }
        let end = 8 + u(b, 4) as usize;
        let value = b.get(8..end).ok_or(Error::Layout)?;
        if out.insert(tag, value).is_some() {
            return Err(Error::Layout);
        }
        b = &b[end..];
    }
    Ok(out)
}
fn group<'a>(t: &BTreeMap<u32, &'a [u8]>, tag: u32, n: usize, width: usize) -> Result<&'a [u8]> {
    let b = *t.get(&tag).ok_or(Error::Layout)?;
    if b.len() != 4 + n * width || u(b, 0) as usize != n {
        return Err(Error::Layout);
    }
    Ok(&b[4..])
}
fn fields(b: &[u8], layout: &[(u32, usize)]) -> Result<()> {
    let mut at = 0;
    for &(tag, len) in layout {
        if at + 8 + len > b.len() || u(b, at) != tag || u(b, at + 4) as usize != len {
            return Err(Error::Layout);
        }
        at += 8 + len;
    }
    if at != b.len() {
        return Err(Error::Layout);
    }
    Ok(())
}
const SKILL: &[(u32, usize)] = &[
    (0xe6a3a9b0, 2),
    (0xcc03f7b1, 1),
    (0x5e296f9c, 1),
    (0xc573e184, 2),
    (0x5ea83962, 2),
    (0x0474b37d, 8),
];
const PRESTIGE: &[(u32, usize)] = &[
    (0x36b39cc7, 2),
    (0x53310fc2, 1),
    (0xa4af439b, 4),
    (0x27d63d4f, 4),
];
const CLAN: &[(u32, usize)] = &[
    (0xba6279e7, 2),
    (0x9fbccab5, 4),
    (0x15c9a99d, 4),
    (0x512062d6, 4),
];
const ALLOCATION: &[(u32, usize)] = &[(0xc95973d7, 4), (0x43720f86, 4), (0xf45a73bd, 4)];
pub fn inspect(plain: &[u8], selection: SourceSelection) -> Result<ReadOnlySnapshot> {
    let layout = UserLayout::detect(plain).map_err(|_| Error::Layout)?;
    if layout != UserLayout::Pc30001 {
        return Err(Error::Layout);
    }
    let t = tags(&plain[0x190..plain.len() - 32])?;
    let scalar = |key| {
        t.get(&key)
            .filter(|r| r.len() == 4)
            .map(|r| u(r, 0))
            .ok_or(Error::Layout)
    };
    let current_style = scalar(0xf39d4f09)?;
    let mut equipment = [[EMPTY; 17]; 2];
    for (dst, r) in equipment
        .iter_mut()
        .zip(group(&t, 0x6b52db66, 2, 80)?.as_chunks::<80>().0)
    {
        let row = group(&tags(r)?, 0x54b78304, 17, 4)?;
        *dst = std::array::from_fn(|i| u(row, i * 4));
    }
    let mut cores = [EMPTY; 10];
    for (dst, r) in cores
        .iter_mut()
        .zip(group(&t, 0xab0e9943, 10, 12)?.as_chunks::<12>().0)
    {
        fields(r, &[(0x36bfe4b6, 4)])?;
        *dst = u(r, 8);
    }
    let mut shortcuts = [0; 32];
    for (i, r) in group(&t, 0xb9ed21b2, 2, 56)?
        .as_chunks::<56>()
        .0
        .iter()
        .enumerate()
    {
        fields(r, &[(0xf3ef06e4, 4), (0x9b3f0b2c, 36)])?;
        if u(r, 8) != i as u32 || u(r, 20) != 16 {
            return Err(Error::Layout);
        }
        for j in 0..16 {
            shortcuts[i * 16 + j] = s(r, 24 + j * 2)
        }
    }
    let attrs = group(&t, 0x607e11ff, 7, 4)?;
    let spirits = group(&t, 0x3520992b, 2, 4)?;
    let mut config = Configuration::default();
    for row in group(&t, 0x9bb231a2, 2000, 64)?.as_chunks::<64>().0 {
        fields(row, SKILL)?;
        if s(row, 8) != 0 && row[18] != 0 {
            config.skills.push([s(row, 8), s(row, 36), s(row, 46)])
        }
    }
    let mut seen = BTreeSet::new();
    if config.skills.iter().any(|r| !seen.insert(r[0])) {
        return Err(Error::Field);
    }
    seen.clear();
    for row in group(&t, 0x5b7b8239, 200, 43)?.as_chunks::<43>().0 {
        fields(row, PRESTIGE)?;
        let level = u(row, 27);
        if level > 0 {
            if s(row, 8) == 0 || !seen.insert(s(row, 8)) {
                return Err(Error::Field);
            }
            config
                .prestige
                .push([s(row, 8), level.try_into().map_err(|_| Error::Field)?]);
        }
    }
    // 0x32AF52F6 (4 x 46B) maps 1:1 to preset clan benefits at 0x7CEC..0x7D2C;
    // 0x7E4E8121 is the separate clan membership scalar (not copied by 0x240BA9A).
    let _membership = scalar(0x7e4e8121)?;
    for row in group(&t, 0x32af52f6, 4, 46)?.as_chunks::<46>().0 {
        fields(row, CLAN)?;
    }
    config.allocations = allocations(
        group(&t, 0x083c1325, 10, 36)?
            .as_chunks::<36>()
            .0
            .iter()
            .map(|r| {
                fields(r, ALLOCATION)?;
                Ok((u(r, 8), u(r, 32)))
            }),
    )?;
    for (tag, n) in [(0x33966e95, 0x1700), (0x7083601d, 6)] {
        config.bindings.extend(
            group(&t, tag, n, 2)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|r| s(r, 0)),
        );
    }
    for row in group(&t, 0xe6de8251, 27, 20)?.as_chunks::<20>().0 {
        let lanes = group(&tags(row)?, 0x601f2285, 4, 2)?;
        config.controls.push([s(lanes, 0), s(lanes, 2)]);
    }
    let active = Detail {
        level: scalar(0x5f81d21b)?,
        attributes: std::array::from_fn(|i| u(attrs, i * 4)),
        guardians: [u(spirits, 0), u(spirits, 4)],
        shortcuts,
        config,
        ..Default::default()
    };
    let slots = group(&t, 0x7d6ab068, STRIDE * 20, 1)?;
    let headers = slots
        .as_chunks::<STRIDE>()
        .0
        .iter()
        .map(|b| header(b))
        .collect::<Result<Vec<_>>>()?;
    let selected = match selection {
        SourceSelection::Active => None,
        SourceSelection::Preset(i) => {
            Some(preset(&slots[i.get() * STRIDE..(i.get() + 1) * STRIDE])?)
        }
    };
    let mut inventory = bank(group(&t, 0x938a61dd, 2500 * 240, 1)?, Bank::Held)?;
    inventory.extend(bank(
        group(&t, 0xd73a7c7f, 400 * 232, 1)?,
        Bank::ScrollMain,
    )?);
    let coverage = if let Some(range) = layout.storehouse_equipment(plain) {
        inventory.extend(bank(group(&t, 0xfe422a50, range.len(), 1)?, Bank::Storage)?);
        Coverage::Complete
    } else {
        Coverage::Partial
    };
    let mut out = ReadOnlySnapshot {
        active,
        selected,
        headers,
        inventory,
        coverage,
        equipment,
        cores,
        current_style,
    };
    out.resolve_active()?;
    Ok(out)
}

/// Walk immediate top-level siblings in `plain[0x190..plain.len() - 32]` and
/// return each tag's exact value byte range inside `plain`.
pub fn tag_ranges(plain: &[u8]) -> WriteResult<BTreeMap<u32, Range<usize>>> {
    if plain.len() != USER_SAVE_BYTES {
        return Err(WriteError::Layout);
    }
    let layout = UserLayout::detect(plain).map_err(|_| WriteError::Layout)?;
    if layout != UserLayout::Pc30001 {
        return Err(WriteError::Layout);
    }
    let end_limit = plain.len().checked_sub(32).ok_or(WriteError::Layout)?;
    let mut pos = 0x190usize;
    let mut out = BTreeMap::new();
    while pos < end_limit {
        if pos + 8 > end_limit {
            return Err(WriteError::Layout);
        }
        let tag = u(plain, pos);
        if tag == 0 {
            if plain[pos..end_limit].iter().any(|&v| v != 0) {
                return Err(WriteError::Layout);
            }
            break;
        }
        let size = u(plain, pos + 4) as usize;
        let value_start = pos + 8;
        let value_end = value_start.checked_add(size).ok_or(WriteError::Layout)?;
        if value_end > end_limit {
            return Err(WriteError::Layout);
        }
        if out.insert(tag, value_start..value_end).is_some() {
            return Err(WriteError::Layout);
        }
        pos = value_end;
    }
    Ok(out)
}

fn group_range(
    ranges: &BTreeMap<u32, Range<usize>>,
    plain: &[u8],
    tag: u32,
    count: usize,
    width: usize,
) -> WriteResult<Range<usize>> {
    let range = ranges.get(&tag).ok_or(WriteError::Layout)?;
    let expected = count
        .checked_mul(width)
        .and_then(|v| v.checked_add(4))
        .ok_or(WriteError::Layout)?;
    if range.len() != expected || u(plain, range.start) as usize != count {
        return Err(WriteError::Layout);
    }
    Ok(range.start + 4..range.end)
}

/// Return the strictly all-zero (`0x80D0` bytes) empty Shrine preset slot indices (`0..20`).
pub fn empty_preset_slots(plain: &[u8]) -> WriteResult<Vec<u8>> {
    let ranges = tag_ranges(plain)?;
    let slots = group_range(&ranges, plain, 0x7d6ab068, STRIDE * PRESET_COUNT, 1)?;
    let mut empty = Vec::new();
    for i in 0..PRESET_COUNT {
        let start = slots.start + i * STRIDE;
        let slice = &plain[start..start + STRIDE];
        if slice[0] > 1 {
            return Err(WriteError::Layout);
        }
        if is_empty_slot(slice) {
            empty.push(i as u8);
        }
    }
    Ok(empty)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalBank {
    Held,
    Storage,
    ScrollMain,
}

impl LocalBank {
    pub fn from_bank(bank: Bank) -> Self {
        match bank {
            Bank::Held => Self::Held,
            Bank::Storage => Self::Storage,
            Bank::ScrollMain => Self::ScrollMain,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedLocalRef {
    pub bank: LocalBank,
    pub slot_index: usize,
    pub item_id: u16,
    pub inventory_key: u32,
    pub identity64: u64,
    /// SHA-256 of the full backing record bytes (`240` B for Held, `232` B for
    /// Storage/ScrollMain) before locking.
    pub expected_record_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadoutPresetWritePlan {
    pub expected_plaintext_sha256: String,
    pub preset_index: u8,
    pub preset_name_utf16: Vec<u16>,
    pub utc_seconds: u64,
    pub positions: [Option<ResolvedLocalRef>; MAX_RECORDS],
    pub lock_referenced_items: bool,
    #[serde(default)]
    pub skill_order: Option<Vec<u16>>,
    #[serde(default)]
    pub prestige_order: Option<Vec<u16>>,
    pub expected_preset_sha256: String,
    pub expected_output_plaintext_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetWriteOutcome {
    pub plaintext: Vec<u8>,
    pub preset_sha256: String,
    pub plaintext_sha256: String,
    pub checksum: (u32, u32),
    pub preview: PresetWritePreview,
}

pub struct PresetSynthesisInput<'a> {
    pub plain: &'a [u8],
    pub preset_name_utf16: &'a [u16],
    pub utc_seconds: u64,
    pub positions: &'a [Option<[u8; 0xe8]>; MAX_RECORDS],
    pub skill_order: Option<&'a [u16]>,
    pub prestige_order: Option<&'a [u16]>,
}

/// Exact mirror of PC 3.0.2.0 `0x715C90 -> 0x1BE2B6C -> 0x715D54`:
/// searches `0xE255E585` (HeldItems) -> `0xBBFB81A6` (Prepared Onmyo/Jutsu) ->
/// `0x938A61DD` (HeldEquip) in strict order.
pub fn held_item_qty_715c90(
    held_items: &[u8],
    prepared_items: &[u8],
    held_eq: &[u8],
    item_id: u16,
) -> u32 {
    if item_id == 0 {
        return 0;
    }
    let qty_from_rec = |rec: &[u8]| -> u32 {
        let flags = u(rec, 0x18);
        if flags & 0x0080_0000 != 0 {
            1
        } else if flags & 0x0020_0000 != 0 {
            u(rec, 4)
        } else {
            u32::from(s(rec, 4))
        }
    };
    for rec in held_items.as_chunks::<0xe8>().0 {
        if s(rec, 0) == item_id {
            return qty_from_rec(rec);
        }
    }
    for rec in prepared_items.as_chunks::<0xe8>().0 {
        if s(rec, 0) == item_id {
            return qty_from_rec(rec);
        }
    }
    for rec in held_eq.as_chunks::<0xf0>().0 {
        if s(rec, 0) == item_id {
            return qty_from_rec(rec);
        }
    }
    0
}

/// Synthesize one complete `0x80D0`-byte Shrine Battle Preparation preset slot
/// strictly from the target save's own active profile tags and caller-verified
/// `0xE8` item payloads.
pub fn synthesize_preset_slot(input: &PresetSynthesisInput<'_>) -> WriteResult<[u8; STRIDE]> {
    let plain = input.plain;
    let _name = validate_preset_name_units(input.preset_name_utf16)?;
    let ranges = tag_ranges(plain)?;
    let slice = |tag: u32, count: usize, width: usize| -> WriteResult<&[u8]> {
        Ok(&plain[group_range(&ranges, plain, tag, count, width)?])
    };
    let scalar = |tag: u32| -> WriteResult<u32> {
        let r = ranges.get(&tag).ok_or(WriteError::Layout)?;
        if r.len() != 4 {
            return Err(WriteError::Layout);
        }
        Ok(u(plain, r.start))
    };

    let mut slot = [0u8; STRIDE];
    // 0x0000..0x0004: occupied = 1 + 3 zero bytes.
    slot[0] = 1;

    // 0x0004..0x2E04: 0x33966E95 (0x1700 x u16 skill bindings).
    slot[0x0004..0x2e04].copy_from_slice(slice(0x33966e95, 0x1700, 2)?);

    // 0x2E04..0x2E10: 0x7083601D (6 x u16 martial-art/control words).
    slot[0x2e04..0x2e10].copy_from_slice(slice(0x7083601d, 6, 2)?);

    // 0x2E10..0x2EE8: 0xE6DE8251 -> 27 x (u16 lane0, u16 lane1, 0, 0).
    for (k, row) in slice(0xe6de8251, 27, 20)?
        .as_chunks::<20>()
        .0
        .iter()
        .enumerate()
    {
        let inner = tags(row)?;
        let lanes = group(&inner, 0x601f2285, 4, 2)?;
        slot[0x2e10 + 8 * k..0x2e10 + 8 * k + 4].copy_from_slice(&lanes[0..4]);
    }

    // 0x2EE8..0x2EF0: Unix epoch UTC timestamp u64.
    slot[PRESET_UTC_OFFSET..PRESET_UTC_OFFSET + 8]
        .copy_from_slice(&input.utc_seconds.to_le_bytes());

    // 0x2EF0..0x2F32: validated UTF-16LE name (33 x u16, NUL-terminated, zero-padded).
    for (i, &unit) in input.preset_name_utf16.iter().enumerate() {
        let off = PRESET_NAME_OFFSET + 2 * i;
        slot[off..off + 2].copy_from_slice(&unit.to_le_bytes());
    }

    // 0x2F34..0x2F38: constant format stamp 0x25061800.
    slot[PRESET_VERSION_OFFSET..PRESET_VERSION_OFFSET + 4]
        .copy_from_slice(&PRESET_VERSION_STAMP.to_le_bytes());

    // 0x2FB8..0x4578: 2 x 12 x 0xE8 equipment/scroll snapshots; j=11 spare stays zero.
    let empty_rec = empty_item_34885c();
    for style in 0..2 {
        for j in 0..11 {
            let pos = style * 11 + j;
            let dst_off = 0x2fb8 + 0xe8 * (12 * style + j);
            let src = input.positions[pos].as_ref().unwrap_or(&empty_rec);
            copy_item_348550(&mut slot[dst_off..dst_off + 0xe8], src)?;
        }
    }

    // 0x4578..0x45B8 & 0x45B8..0x45F8: shortcuts + 715C90 quantities across all 3 tags.
    let held_items = slice(0xe255e585, 1500 * 0xe8, 1)?;
    let prepared_items = slice(0xbbfb81a6, 200 * 0xe8, 1)?;
    let held_eq = slice(0x938a61dd, 2500 * 0xf0, 1)?;
    for (style, row) in slice(0xb9ed21b2, 2, 56)?
        .as_chunks::<56>()
        .0
        .iter()
        .enumerate()
    {
        fields(row, &[(0xf3ef06e4, 4), (0x9b3f0b2c, 36)])?;
        if u(row, 8) != style as u32 || u(row, 20) != 16 {
            return Err(WriteError::Layout);
        }
        for k in 0..16 {
            let item_id = s(row, 24 + 2 * k);
            let idx = 16 * style + k;
            slot[0x4578 + 2 * idx..0x4578 + 2 * idx + 2].copy_from_slice(&item_id.to_le_bytes());
            let qty = held_item_qty_715c90(held_items, prepared_items, held_eq, item_id) as u16;
            slot[0x45b8 + 2 * idx..0x45b8 + 2 * idx + 2].copy_from_slice(&qty.to_le_bytes());
        }
    }

    // 0x45F8..0x4600: 0x3520992B (2 x u32 Guardian Spirits).
    slot[0x45f8..0x4600].copy_from_slice(slice(0x3520992b, 2, 4)?);

    // 0x4600..0x4D40: 8 x 0xE8 Soul Core snapshots; 0x4D40..0x4DC0 reserved stays zero.
    for c in 0..8 {
        let dst_off = 0x4600 + 0xe8 * c;
        let src = input.positions[22 + c].as_ref().unwrap_or(&empty_rec);
        copy_item_348550(&mut slot[dst_off..dst_off + 0xe8], src)?;
    }

    // 0x4DC0..0x4DE0: 0x5F81D21B (level u32) + 0x607E11FF (7 x u32 attributes).
    slot[0x4dc0..0x4dc4].copy_from_slice(&scalar(0x5f81d21b)?.to_le_bytes());
    slot[0x4dc4..0x4de0].copy_from_slice(slice(0x607e11ff, 7, 4)?);

    // 0x4DE0..0x7CC4: 0x9BB231A2 learned skills in pinned ord 351 order (or sorted fallback).
    let mut sk_map: BTreeMap<u16, (u16, u16)> = BTreeMap::new();
    for row in slice(0x9bb231a2, 2000, 64)?.as_chunks::<64>().0 {
        fields(row, SKILL)?;
        let key = s(row, 8);
        if key != 0 && row[18] != 0 && sk_map.insert(key, (s(row, 36), s(row, 46))).is_some() {
            return Err(WriteError::Field);
        }
    }
    let mut sk_list: Vec<(u16, u16, u16)> = Vec::with_capacity(sk_map.len());
    if let Some(order) = input.skill_order {
        for &key in order {
            if let Some((a, b)) = sk_map.remove(&key) {
                sk_list.push((key, a, b));
            }
        }
    }
    for (key, (a, b)) in sk_map {
        sk_list.push((key, a, b));
    }
    if sk_list.len() > 2000 {
        return Err(WriteError::Layout);
    }
    for (i, &(k, a, b)) in sk_list.iter().enumerate() {
        let off = 0x4de0 + 6 * i;
        slot[off..off + 2].copy_from_slice(&k.to_le_bytes());
        slot[off + 2..off + 4].copy_from_slice(&a.to_le_bytes());
        slot[off + 4..off + 6].copy_from_slice(&b.to_le_bytes());
    }
    slot[0x7cc0..0x7cc4].copy_from_slice(&(sk_list.len() as u32).to_le_bytes());

    // 0x7CC4..0x7CEC: 0x083C1325 (10 x u32 allocations; fail closed on key >= 10).
    let alloc_values = allocations(slice(0x083c1325, 10, 36)?.as_chunks::<36>().0.iter().map(
        |r| {
            fields(r, ALLOCATION)?;
            Ok((u(r, 8), u(r, 32)))
        },
    ))?;
    for (k, val) in alloc_values.into_iter().enumerate() {
        slot[0x7cc4 + 4 * k..0x7cc4 + 4 * k + 4].copy_from_slice(&val.to_le_bytes());
    }

    // 0x7CEC..0x7D2C: 0x32AF52F6 (4 x 46B rows -> 2 groups x 4 lanes; lanes 2..3 zero).
    let clan_rows = slice(0x32af52f6, 4, 46)?.as_chunks::<46>().0;
    for row in clan_rows {
        fields(row, CLAN)?;
    }
    for grp in 0..2 {
        for lane in 0..2 {
            let row = &clan_rows[2 * grp + lane];
            let clan_id = u(row, 30);
            let variant = u16::try_from(u(row, 42)).map_err(|_| WriteError::Field)?;
            let off = 0x7cec + 8 * (4 * grp + lane);
            slot[off..off + 4].copy_from_slice(&clan_id.to_le_bytes());
            slot[off + 4..off + 6].copy_from_slice(&variant.to_le_bytes());
        }
    }

    // 0x7D2C..0x8050: 0x5B7B8239 prestige in pinned ord 782 order (or sorted fallback).
    let mut pr_map: BTreeMap<u16, u16> = BTreeMap::new();
    for row in slice(0x5b7b8239, 200, 43)?.as_chunks::<43>().0 {
        fields(row, PRESTIGE)?;
        let level = u(row, 27);
        if level > 0 {
            let key = s(row, 8);
            let lv = u16::try_from(level).map_err(|_| WriteError::Field)?;
            if key == 0 || pr_map.insert(key, lv).is_some() {
                return Err(WriteError::Field);
            }
        }
    }
    let mut pr_list: Vec<(u16, u16)> = Vec::with_capacity(pr_map.len());
    if let Some(order) = input.prestige_order {
        for &key in order {
            if let Some(lv) = pr_map.remove(&key) {
                pr_list.push((key, lv));
            }
        }
    }
    for (key, lv) in pr_map {
        pr_list.push((key, lv));
    }
    if pr_list.len() > 200 {
        return Err(WriteError::Layout);
    }
    for (i, &(k, lv)) in pr_list.iter().enumerate() {
        let off = 0x7d2c + 4 * i;
        slot[off..off + 2].copy_from_slice(&k.to_le_bytes());
        slot[off + 2..off + 4].copy_from_slice(&lv.to_le_bytes());
    }
    slot[0x804c..0x8050].copy_from_slice(&(pr_list.len() as u32).to_le_bytes());

    validate_synthesized_preset(&slot)?;
    Ok(slot)
}

/// Synthesize one `0x80D0` slot directly from a decrypted save's currently active
/// equipped items, scrolls, and Soul Cores (used by golden parity verification).
pub fn synthesize_active_preset_slot(
    plain: &[u8],
    preset_name: &str,
    utc_seconds: u64,
    skill_order: Option<&[u16]>,
    prestige_order: Option<&[u16]>,
) -> WriteResult<[u8; STRIDE]> {
    let (_, name_units) = encode_preset_name_utf16(preset_name)?;
    let view = inspect(plain, SourceSelection::Active)?;
    let positions: [Option<[u8; 0xe8]>; MAX_RECORDS] =
        std::array::from_fn(|i| view.active.positions[i].as_ref().map(|p| p.0));
    synthesize_preset_slot(&PresetSynthesisInput {
        plain,
        preset_name_utf16: &name_units,
        utc_seconds,
        positions: &positions,
        skill_order,
        prestige_order,
    })
}

/// Apply one Module A Shrine Battle Preparation preset write to `plain`, locking
/// every distinct referenced Held / Storage / ScrollMain record, enforcing the
/// exact byte-diff containment boundary, updating the folded user checksum, and
/// round-trip validating the result with [`inspect`].
pub fn apply_loadout_preset(
    plain: &[u8],
    plan: &LoadoutPresetWritePlan,
) -> WriteResult<PresetWriteOutcome> {
    if plain.len() != USER_SAVE_BYTES {
        return Err(WriteError::Layout);
    }
    let layout = UserLayout::detect(plain).map_err(|_| WriteError::Layout)?;
    if layout != UserLayout::Pc30001 {
        return Err(WriteError::Layout);
    }
    verify_user_checksum(plain).map_err(|_| WriteError::Layout)?;
    if !crate::sha256_hex(plain).eq_ignore_ascii_case(&plan.expected_plaintext_sha256) {
        return Err(WriteError::Stale);
    }
    if !plan.lock_referenced_items {
        return Err(WriteError::Unsupported);
    }
    let preset_idx = PresetIndex::new(plan.preset_index).ok_or(WriteError::Reference)?;
    let normalized_name = validate_preset_name_units(&plan.preset_name_utf16)?;

    let before = inspect(plain, SourceSelection::Active)?;
    if before.coverage != Coverage::Complete {
        return Err(WriteError::CoverageIncomplete);
    }

    let ranges = tag_ranges(plain)?;
    let slots_range = group_range(&ranges, plain, 0x7d6ab068, STRIDE * PRESET_COUNT, 1)?;
    let mut any_empty = false;
    for i in 0..PRESET_COUNT {
        let start = slots_range.start + i * STRIDE;
        let slice = &plain[start..start + STRIDE];
        if slice[0] > 1 {
            return Err(WriteError::Layout);
        }
        if is_empty_slot(slice) {
            any_empty = true;
        }
    }
    if !any_empty {
        return Err(WriteError::PresetFull);
    }
    let target_slot_start = slots_range.start + preset_idx.get() * STRIDE;
    let target_slot_range = target_slot_start..target_slot_start + STRIDE;
    if !is_empty_slot(&plain[target_slot_range.clone()]) {
        return Err(WriteError::PresetOccupied);
    }

    let held_range = group_range(&ranges, plain, 0x938a61dd, 2500 * 240, 1)?;
    let scroll_range = group_range(&ranges, plain, 0xd73a7c7f, 400 * 232, 1)?;
    let storage_range = group_range(&ranges, plain, 0xfe422a50, 4000 * 232, 1)?;
    if layout.storehouse_equipment(plain) != Some(storage_range.clone()) {
        return Err(WriteError::CoverageIncomplete);
    }

    // Verify all 30 position references, ownership, eligibility, and distinctness.
    let mut positions_written = 0usize;
    let mut distinct_records: BTreeMap<(LocalBank, usize), Range<usize>> = BTreeMap::new();
    let mut style0_pos: BTreeMap<(LocalBank, usize), usize> = BTreeMap::new();
    let mut style1_pos: BTreeMap<(LocalBank, usize), usize> = BTreeMap::new();
    let mut core_records: BTreeSet<(LocalBank, usize)> = BTreeSet::new();
    let mut core_ids: BTreeSet<u64> = BTreeSet::new();
    let mut id_owners: BTreeMap<u64, (LocalBank, usize)> = BTreeMap::new();
    let mut pos_keys: [Option<(LocalBank, usize)>; MAX_RECORDS] = [None; MAX_RECORDS];

    for (pos, entry) in plan.positions.iter().enumerate() {
        let Some(r) = entry else { continue };
        positions_written += 1;
        let role = Role::at(pos);
        match (role, r.bank) {
            (Role::Scroll, LocalBank::ScrollMain)
            | (Role::Equipment | Role::SoulCore, LocalBank::Held | LocalBank::Storage) => {}
            (Role::Scroll, LocalBank::Held | LocalBank::Storage)
            | (Role::Equipment | Role::SoulCore, LocalBank::ScrollMain) => {
                return Err(WriteError::MissingItems);
            }
        }
        let bank_slot = (r.bank, r.slot_index);
        if pos < 11 {
            if style0_pos.insert(bank_slot, pos).is_some() {
                return Err(WriteError::Reference);
            }
        } else if pos < 22 {
            let local_j = pos - 11;
            if style1_pos.insert(bank_slot, local_j).is_some() {
                return Err(WriteError::Reference);
            }
            if let Some(&s0_j) = style0_pos.get(&bank_slot) {
                if !(local_j == s0_j || matches!((local_j, s0_j), (0 | 1, 0 | 1) | (8 | 9, 8 | 9)))
                {
                    return Err(WriteError::Reference);
                }
            }
        } else if !core_records.insert(bank_slot) || !core_ids.insert(r.identity64) {
            return Err(WriteError::Reference);
        }

        let rec_range = match r.bank {
            LocalBank::Held => {
                if r.slot_index >= 2500 {
                    return Err(WriteError::Reference);
                }
                let start = held_range.start + r.slot_index * 240;
                start..start + 240
            }
            LocalBank::Storage => {
                if r.slot_index >= 4000 {
                    return Err(WriteError::Reference);
                }
                let start = storage_range.start + r.slot_index * 232;
                start..start + 232
            }
            LocalBank::ScrollMain => {
                if r.slot_index >= 400 {
                    return Err(WriteError::Reference);
                }
                let start = scroll_range.start + r.slot_index * 232;
                start..start + 232
            }
        };
        let raw = &plain[rec_range.clone()];
        if !crate::sha256_hex(raw).eq_ignore_ascii_case(&r.expected_record_sha256) {
            return Err(WriteError::Stale);
        }
        let payload = Payload(raw[..0xe8].try_into().map_err(|_| WriteError::Layout)?);
        if r.item_id == 0
            || r.inventory_key == 0
            || r.identity64 == 0
            || payload.id() != r.item_id
            || payload.key() != r.inventory_key
            || payload.identity().0 != r.identity64
        {
            return Err(WriteError::Stale);
        }
        if !payload.preset_eligible(role) {
            return Err(WriteError::MissingItems);
        }
        if let Some(&existing) = id_owners.get(&r.identity64) {
            if existing != bank_slot {
                return Err(WriteError::MissingItems);
            }
        } else {
            id_owners.insert(r.identity64, bank_slot);
        }
        distinct_records.insert(bank_slot, rec_range);
        pos_keys[pos] = Some(bank_slot);
    }

    if positions_written == 0 {
        return Err(WriteError::MissingItems);
    }

    let occupied_held = plain[held_range.clone()]
        .as_chunks::<240>()
        .0
        .iter()
        .filter(|r| s(*r, 0) != 0)
        .count();
    let held_items = distinct_records
        .keys()
        .filter(|(bank, _)| *bank == LocalBank::Held)
        .count();
    let storage_items = distinct_records
        .keys()
        .filter(|(bank, _)| *bank == LocalBank::Storage)
        .count();
    let scroll_items = distinct_records
        .keys()
        .filter(|(bank, _)| *bank == LocalBank::ScrollMain)
        .count();
    if storage_items > HELD_EQUIP_CAPACITY_LIMIT.saturating_sub(occupied_held) {
        return Err(WriteError::Capacity);
    }

    // Mutate only a cloned buffer: lock referenced backing records before
    // copying their 0xE8 payloads. Native 0x240BB74 copies 0xE8 snapshots
    // before locking on first registration (and post-lock on subsequent
    // registrations), while 0x2402AE0 ignores embedded +0x18 flags (reading
    // only item_id and id64 on the embedded copy and checking flags strictly
    // on the resolved backing record), so post-lock snapshots stay safe and
    // match native re-registration parity.
    let mut edited = plain.to_vec();
    let mut items_newly_locked = 0usize;
    let mut items_already_locked = 0usize;
    let mut lock_flag_offsets = BTreeSet::new();
    for rec_range in distinct_records.values() {
        let marks = record_marks(&edited[rec_range.clone()]).ok_or(WriteError::Layout)?;
        if marks.locked {
            items_already_locked += 1;
        } else {
            set_record_marks(&mut edited[rec_range.clone()], Some(true), None)
                .ok_or(WriteError::Layout)?;
            items_newly_locked += 1;
        }
        lock_flag_offsets.insert(rec_range.start + RECORD_FLAG_WORD_OFFSET);
    }

    let mut payloads: [Option<[u8; 0xe8]>; MAX_RECORDS] = [None; MAX_RECORDS];
    for (pos, key) in pos_keys.iter().enumerate() {
        if let Some(bank_slot) = key {
            let rec_range = &distinct_records[bank_slot];
            payloads[pos] = Some(
                edited[rec_range.start..rec_range.start + 0xe8]
                    .try_into()
                    .map_err(|_| WriteError::Layout)?,
            );
        }
    }

    let slot_bytes = synthesize_preset_slot(&PresetSynthesisInput {
        plain: &edited,
        preset_name_utf16: &plan.preset_name_utf16,
        utc_seconds: plan.utc_seconds,
        positions: &payloads,
        skill_order: plan.skill_order.as_deref(),
        prestige_order: plan.prestige_order.as_deref(),
    })?;
    edited[target_slot_range.clone()].copy_from_slice(&slot_bytes);

    let checksum = patch_user_checksum(&mut edited).map_err(|_| WriteError::Layout)?;
    verify_user_checksum(&edited).map_err(|_| WriteError::Layout)?;

    // Strict byte-diff containment check across the entire 9,437,616-byte save.
    let checksum_range = USER_CHECKSUM_VALUE_OFFSET..USER_CHECKSUM_VALUE_OFFSET + 4;
    for (offset, (&old_b, &new_b)) in plain.iter().zip(edited.iter()).enumerate() {
        if old_b == new_b {
            continue;
        }
        if target_slot_range.contains(&offset) || checksum_range.contains(&offset) {
            continue;
        }
        if lock_flag_offsets.contains(&offset) {
            let diff = old_b ^ new_b;
            if diff != (RECORD_LOCK_FLAG as u8) || (new_b & (RECORD_LOCK_FLAG as u8)) == 0 {
                return Err(WriteError::Layout);
            }
            continue;
        }
        return Err(WriteError::Layout);
    }

    let preset_sha256 = crate::sha256_hex(&edited[target_slot_range]);
    let plaintext_sha256 = crate::sha256_hex(&edited);
    if !plan.expected_preset_sha256.is_empty()
        && !preset_sha256.eq_ignore_ascii_case(&plan.expected_preset_sha256)
    {
        return Err(WriteError::Stale);
    }
    if !plan.expected_output_plaintext_sha256.is_empty()
        && !plaintext_sha256.eq_ignore_ascii_case(&plan.expected_output_plaintext_sha256)
    {
        return Err(WriteError::Stale);
    }

    // Round-trip re-parse verification via inspect().
    let after = inspect(&edited, SourceSelection::Preset(preset_idx))?;
    if after.coverage != Coverage::Complete {
        return Err(WriteError::Layout);
    }
    let header = &after.headers[preset_idx.get()];
    if !header.occupied
        || header.name.as_deref() != Some(normalized_name.as_str())
        || header.utc_seconds != plan.utc_seconds
    {
        return Err(WriteError::Layout);
    }
    let selected = after.selected.as_ref().ok_or(WriteError::Layout)?;
    if selected.incomplete {
        return Err(WriteError::Layout);
    }
    for (i, expected_ref) in plan.positions.iter().enumerate() {
        match (expected_ref, &selected.positions[i]) {
            (None, None) => {}
            (Some(r), Some(p)) => {
                if p.id() != r.item_id
                    || p.key() != r.inventory_key
                    || p.identity().0 != r.identity64
                    || !p.is_locked()
                {
                    return Err(WriteError::Layout);
                }
                match after.bind(p, Role::at(i)) {
                    Binding::SameSourceIdentity | Binding::StorageOnly => {}
                    Binding::EquivalentLocalRecipe
                    | Binding::Ambiguous
                    | Binding::Missing
                    | Binding::UnverifiedCoverage
                    | Binding::Unsupported => return Err(WriteError::Layout),
                }
            }
            (Some(_), None) | (None, Some(_)) => return Err(WriteError::Layout),
        }
    }

    Ok(PresetWriteOutcome {
        plaintext: edited,
        preset_sha256,
        plaintext_sha256,
        checksum,
        preview: PresetWritePreview {
            preset_index: plan.preset_index,
            preset_name: normalized_name,
            positions_written,
            distinct_items: distinct_records.len(),
            held_items,
            storage_items,
            scroll_items,
            items_newly_locked,
            items_already_locked,
            profile_source: "target_save",
        },
    })
}

/// Run a pure in-memory dry-run of [`apply_loadout_preset`] and freeze the exact
/// `expected_preset_sha256` and `expected_output_plaintext_sha256` digests onto
/// the returned plan for atomic commit replay.
pub fn prepare_loadout_preset(
    plain: &[u8],
    mut plan: LoadoutPresetWritePlan,
) -> WriteResult<(LoadoutPresetWritePlan, PresetWritePreview)> {
    plan.expected_preset_sha256.clear();
    plan.expected_output_plaintext_sha256.clear();
    let outcome = apply_loadout_preset(plain, &plan)?;
    plan.expected_preset_sha256 = outcome.preset_sha256;
    plan.expected_output_plaintext_sha256 = outcome.plaintext_sha256;
    Ok((plan, outcome.preview))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loadout_populated_zero_survives_blank_cells() -> Result<()> {
        for position in 0..10 {
            let mut rows = [(0, 0); 10];
            rows[position] = (0, 42);
            assert_eq!(allocations(rows.into_iter().map(Ok))?[0], 42);
        }
        assert_eq!(
            allocations([(0, 1), (0, 0), (0, 2)].into_iter().map(Ok)),
            Err(Error::Field)
        );
        Ok(())
    }
    #[test]
    fn loadout_nested_bounds() {
        let row = [0x54b78304u32, 4, 17].map(u32::to_le_bytes).concat();
        assert!(tags(&row.repeat(2)).is_err());
        assert!(tags(&row[..11]).is_err());
        assert!(tags(&row)
            .and_then(|v| group(&v, 0x54b78304, 17, 4))
            .is_err());
        assert!(inspect(&[0; 40], SourceSelection::Active).is_err());
    }
    #[test]
    fn loadout_copy_when_configured() -> Result<()> {
        let Some(path) = std::env::var_os("LOADOUT_COPY") else {
            return Ok(());
        };
        let b = std::fs::read(path).map_err(|_| Error::Layout)?;
        let hash = crate::sha256_hex(&b);
        let view = inspect(&b, SourceSelection::Active)?;
        assert_eq!(view.headers.len(), 20);
        assert_eq!(view.headers.iter().filter(|v| v.occupied).count(), 5);
        assert_eq!(view.coverage, Coverage::Complete);
        assert_eq!(view.active.positions.iter().flatten().count(), 22);
        for (i, count) in [30, 30, 22, 0, 29].into_iter().enumerate() {
            let row = inspect(
                &b,
                SourceSelection::Preset(PresetIndex::new(i as u8).ok_or(Error::Layout)?),
            )?
            .selected
            .ok_or(Error::Layout)?;
            assert_eq!(row.positions.iter().flatten().count(), count);
            for (j, p) in row.positions.iter().enumerate() {
                if let Some(p) = p {
                    assert!(matches!(
                        view.bind(p, Role::at(j)),
                        Binding::SameSourceIdentity | Binding::StorageOnly
                    ));
                }
            }
        }
        assert_eq!(hash, crate::sha256_hex(&b));
        Ok(())
    }

    fn u32_at(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn tlv_field(tag: u32, value: &[u8]) -> Vec<u8> {
        [
            tag.to_le_bytes().as_slice(),
            &(value.len() as u32).to_le_bytes(),
            value,
        ]
        .concat()
    }
    fn tlv_array(tag: u32, n: usize, rows: &[u8]) -> Vec<u8> {
        tlv_field(tag, &[&(n as u32).to_le_bytes()[..], rows].concat())
    }
    fn tlv_rows(tag: u32, count: usize, fields_spec: &[(u32, usize)]) -> Vec<u8> {
        let row: Vec<u8> = fields_spec
            .iter()
            .flat_map(|&(t, n)| tlv_field(t, &vec![0; n]))
            .collect();
        tlv_array(tag, count, &row.repeat(count))
    }

    fn synthetic_save_with_fb0387e4() -> std::result::Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut b = vec![0u8; USER_SAVE_BYTES];
        b[..6].copy_from_slice(crate::layout::USER_SAVE_MAGIC);
        for (at, v) in [
            (8, 0x3000001),
            (0x15c, 0x3000001),
            (0x14, 0x01100001),
            (0x18, 0x158),
            (0x1c, 0x900058),
        ] {
            u32_at(&mut b, at, v);
        }
        let mut at = 0x190usize;
        for (start, tag, len) in [
            (0x176f6e, 0xd73a7c7f, 400 * 232),
            (0x18d9fa, 0xfe422a50, 4000 * 232),
            (0x270306, 0x938a61dd, 2500 * 240),
            (0x302ad2, 0xe255e585, 1500 * 232),
            (0x357a3e, 0x7e3d5d38, 400 * 232),
            (0x36e4ca, 0, 0),
        ] {
            let end = start - 12;
            if end > at {
                u32_at(&mut b, at, start as u32);
                u32_at(&mut b, at + 4, (end - at - 8) as u32);
            }
            if tag == 0 {
                at = end;
                break;
            }
            let a = tlv_array(tag, len, &vec![0; len]);
            b[end..start + len].copy_from_slice(&a);
            at = start + len;
        }
        let shortcut = |i: u32, ids: [u16; 16]| {
            let mut raw = [0u8; 32];
            for (k, id) in ids.into_iter().enumerate() {
                raw[2 * k..2 * k + 2].copy_from_slice(&id.to_le_bytes());
            }
            [
                tlv_field(0xf3ef06e4, &i.to_le_bytes()),
                tlv_array(0x9b3f0b2c, 16, &raw),
            ]
            .concat()
        };
        let mut s0_ids = [0u16; 16];
        s0_ids[0] = 0x1111; // in HeldItems (0xE255E585)
        s0_ids[1] = 0x2222; // in PreparedJutsu (0xBBFB81A6)
        let mut s1_ids = [0u16; 16];
        s1_ids[0] = 0x3333; // in HeldEquip (0x938A61DD) with 0x800000 flag -> qty 1

        let mut prepared = vec![0u8; 200 * 0xe8];
        prepared[0..2].copy_from_slice(&0x2222u16.to_le_bytes());
        prepared[4..6].copy_from_slice(&6u16.to_le_bytes());

        let mut fb_small = vec![0u8; 20 * 0x2fb8];
        fb_small[0] = 1;
        fb_small[4..12].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd, 0x11, 0x22, 0x33, 0x44]);

        let mut clan_rows = tlv_rows(0x32af52f6, 4, CLAN);
        // Set row 0 -> (13, 0), row 1 -> (31, 1), row 2 -> (42, 1), row 3 -> (14, 0).
        let base_clan = 12usize;
        for (idx, (cid, var)) in [(13u32, 0u32), (31, 1), (42, 1), (14, 0)]
            .into_iter()
            .enumerate()
        {
            let row_off = base_clan + idx * 46;
            u32_at(&mut clan_rows, row_off + 30, cid);
            u32_at(&mut clan_rows, row_off + 42, var);
        }

        let mut sk_rows = tlv_rows(0x9bb231a2, 2000, SKILL);
        // Populate 2 learned skills: key 200 (1, 2) and key 100 (3, 4).
        let sk_base = 12usize;
        sk_rows[sk_base + 8..sk_base + 10].copy_from_slice(&200u16.to_le_bytes());
        sk_rows[sk_base + 18] = 1;
        sk_rows[sk_base + 36..sk_base + 38].copy_from_slice(&1u16.to_le_bytes());
        sk_rows[sk_base + 46..sk_base + 48].copy_from_slice(&2u16.to_le_bytes());
        sk_rows[sk_base + 64 + 8..sk_base + 64 + 10].copy_from_slice(&100u16.to_le_bytes());
        sk_rows[sk_base + 64 + 18] = 1;
        sk_rows[sk_base + 64 + 36..sk_base + 64 + 38].copy_from_slice(&3u16.to_le_bytes());
        sk_rows[sk_base + 64 + 46..sk_base + 64 + 48].copy_from_slice(&4u16.to_le_bytes());

        let mut pr_rows = tlv_rows(0x5b7b8239, 200, PRESTIGE);
        let pr_base = 12usize;
        pr_rows[pr_base + 8..pr_base + 10].copy_from_slice(&50u16.to_le_bytes());
        u32_at(&mut pr_rows, pr_base + 27, 3);

        let mut alloc_rows = tlv_rows(0x083c1325, 10, ALLOCATION);
        let al_base = 12usize;
        u32_at(&mut alloc_rows, al_base + 8, 4);
        u32_at(&mut alloc_rows, al_base + 32, 364);

        let mut attrs = [0u8; 28];
        for (i, v) in [20u32, 30, 40, 50, 60, 70, 150].into_iter().enumerate() {
            attrs[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }

        for part in [
            tlv_field(0xad8691ab, &201u32.to_le_bytes()),
            tlv_field(0x7bf6f8b4, &9999u64.to_le_bytes()),
            tlv_array(0xbbfb81a6, 200 * 0xe8, &prepared),
            tlv_field(0xf39d4f09, &[0; 4]),
            tlv_array(
                0x6b52db66,
                2,
                &tlv_array(0x54b78304, 17, &[255; 68]).repeat(2),
            ),
            tlv_array(0xab0e9943, 10, &tlv_field(0x36bfe4b6, &[255; 4]).repeat(10)),
            tlv_array(
                0xb9ed21b2,
                2,
                &[shortcut(0, s0_ids), shortcut(1, s1_ids)].concat(),
            ),
            tlv_array(0x607e11ff, 7, &attrs),
            tlv_array(0x3520992b, 2, &[37u32, 380].map(u32::to_le_bytes).concat()),
            sk_rows,
            pr_rows,
            tlv_field(0x7e4e8121, &0x32u32.to_le_bytes()),
            clan_rows,
            alloc_rows,
            tlv_array(0x33966e95, 0x1700, &vec![0; 0x2e00]),
            tlv_array(0x7083601d, 6, &[0; 12]),
            tlv_array(
                0xe6de8251,
                27,
                &tlv_array(0x601f2285, 4, &[0; 8]).repeat(27),
            ),
            tlv_field(0x5f81d21b, &639u32.to_le_bytes()),
            tlv_array(0xfb0387e4, 20 * 0x2fb8, &fb_small),
            tlv_array(
                0x7d6ab068,
                STRIDE * PRESET_COUNT,
                &vec![0; STRIDE * PRESET_COUNT],
            ),
        ] {
            b[at..at + part.len()].copy_from_slice(&part);
            at += part.len();
        }

        // HeldItem 0x1111 qty 5
        b[0x302ad2..0x302ad4].copy_from_slice(&0x1111u16.to_le_bytes());
        b[0x302ad6..0x302ad8].copy_from_slice(&5u16.to_le_bytes());

        // Held[0]: unlocked weapon 0x3333 (flags = 0x0080_0080 -> qty 1 via 715C90, unlocked)
        let h0 = 0x270306usize;
        b[h0..h0 + 2].copy_from_slice(&0x3333u16.to_le_bytes());
        u32_at(&mut b, h0 + 0x18, 0x0080_0080);
        u32_at(&mut b, h0 + 0x1c, 11);
        u32_at(&mut b, h0 + 0x28, 1001);
        u32_at(&mut b, h0 + 0xe8, 17);
        u32_at(&mut b, h0 + 0xec, 17);

        // Held[1]: already-locked Soul Core 48491
        let h1 = 0x270306usize + 240;
        b[h1..h1 + 2].copy_from_slice(&48491u16.to_le_bytes());
        u32_at(&mut b, h1 + 0x18, RECORD_LOCK_FLAG);
        u32_at(&mut b, h1 + 0x1c, 12);
        u32_at(&mut b, h1 + 0x28, 1002);
        u32_at(&mut b, h1 + 0xe8, 17);
        u32_at(&mut b, h1 + 0xec, 17);

        // Storage[5]: unlocked armor 0x4444
        let st5 = 0x18d9fausize + 5 * 232;
        b[st5..st5 + 2].copy_from_slice(&0x4444u16.to_le_bytes());
        u32_at(&mut b, st5 + 0x18, 0x0000_0080);
        u32_at(&mut b, st5 + 0x1c, 13);
        u32_at(&mut b, st5 + 0x28, 1003);

        // ScrollMain[2]: unlocked revealed scroll 0xe604
        let sc2 = 0x176f6eusize + 2 * 232;
        b[sc2..sc2 + 2].copy_from_slice(&0xe604u16.to_le_bytes());
        b[sc2 + 15] = 2;
        u32_at(&mut b, sc2 + 0x18, SCROLL_EQUIPPABLE_FLAG);
        u32_at(&mut b, sc2 + 0x1c, 14);
        u32_at(&mut b, sc2 + 0x28, 1004);
        b[sc2 + 48] = 4;

        patch_user_checksum(&mut b)?;
        Ok(b)
    }

    fn make_ref(
        plain: &[u8],
        bank: LocalBank,
        slot_index: usize,
    ) -> std::result::Result<ResolvedLocalRef, Box<dyn std::error::Error>> {
        let ranges = tag_ranges(plain)?;
        let rec = match bank {
            LocalBank::Held => {
                let r = group_range(&ranges, plain, 0x938a61dd, 2500 * 240, 1)?;
                &plain[r.start + slot_index * 240..r.start + (slot_index + 1) * 240]
            }
            LocalBank::Storage => {
                let r = group_range(&ranges, plain, 0xfe422a50, 4000 * 232, 1)?;
                &plain[r.start + slot_index * 232..r.start + (slot_index + 1) * 232]
            }
            LocalBank::ScrollMain => {
                let r = group_range(&ranges, plain, 0xd73a7c7f, 400 * 232, 1)?;
                &plain[r.start + slot_index * 232..r.start + (slot_index + 1) * 232]
            }
        };
        let payload = Payload(rec[..0xe8].try_into()?);
        Ok(ResolvedLocalRef {
            bank,
            slot_index,
            item_id: payload.id(),
            inventory_key: payload.key(),
            identity64: payload.identity().0,
            expected_record_sha256: crate::sha256_hex(rec),
        })
    }

    #[test]
    fn loadout_preset_write_locks_held_storage_scroll_and_preserves_fb0387e4(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let plain = synthetic_save_with_fb0387e4()?;
        let ranges = tag_ranges(&plain)?;
        let fb_range = group_range(&ranges, &plain, 0xfb0387e4, 20 * 0x2fb8, 1)?;
        let fb_before = plain[fb_range.clone()].to_vec();

        let mut positions: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        let held_weapon = make_ref(&plain, LocalBank::Held, 0)?;
        positions[0] = Some(held_weapon.clone());
        positions[11] = Some(held_weapon); // shared across Samurai & Ninja Melee1
        positions[3] = Some(make_ref(&plain, LocalBank::Storage, 5)?);
        positions[10] = Some(make_ref(&plain, LocalBank::ScrollMain, 2)?);
        positions[22] = Some(make_ref(&plain, LocalBank::Held, 1)?);

        let (_, name_units) = encode_preset_name_utf16("测试预设 1")?;
        let raw_plan = LoadoutPresetWritePlan {
            expected_plaintext_sha256: crate::sha256_hex(&plain),
            preset_index: 3,
            preset_name_utf16: name_units.clone(),
            utc_seconds: 1_798_000_000,
            positions,
            lock_referenced_items: true,
            skill_order: Some(vec![200, 100]),
            prestige_order: Some(vec![50]),
            expected_preset_sha256: String::new(),
            expected_output_plaintext_sha256: String::new(),
        };
        let (frozen, preview) = prepare_loadout_preset(&plain, raw_plan)?;
        assert_eq!(preview.preset_index, 3);
        assert_eq!(preview.preset_name, "测试预设 1");
        assert_eq!(preview.positions_written, 5);
        assert_eq!(preview.distinct_items, 4);
        assert_eq!(preview.held_items, 2);
        assert_eq!(preview.storage_items, 1);
        assert_eq!(preview.scroll_items, 1);
        assert_eq!(preview.items_newly_locked, 3);
        assert_eq!(preview.items_already_locked, 1);
        assert_eq!(preview.profile_source, "target_save");

        let applied = apply_loadout_preset(&plain, &frozen)?;
        assert_eq!(
            applied.plaintext_sha256,
            frozen.expected_output_plaintext_sha256
        );
        assert_eq!(applied.preset_sha256, frozen.expected_preset_sha256);
        // 0xFB0387E4 is 100% untouched.
        assert_eq!(&applied.plaintext[fb_range], fb_before.as_slice());

        // Inspect written slot 3 and confirm shortcut quantities, clan benefits, skills & empty slots.
        let slots_range = group_range(
            &ranges,
            &applied.plaintext,
            0x7d6ab068,
            STRIDE * PRESET_COUNT,
            1,
        )?;
        let slot3 =
            &applied.plaintext[slots_range.start + 3 * STRIDE..slots_range.start + 4 * STRIDE];
        assert_eq!(u(slot3, PRESET_VERSION_OFFSET), PRESET_VERSION_STAMP);
        assert_eq!(s(slot3, 0x45b8), 5); // HeldItem 0x1111
        assert_eq!(s(slot3, 0x45ba), 6); // PreparedJutsu 0x2222
        assert_eq!(s(slot3, 0x45b8 + 32), 1); // HeldEquip 0x3333 with 0x800000 flag
                                              // Skills emitted in requested pinned order [200, 100].
        assert_eq!(s(slot3, 0x4de0), 200);
        assert_eq!(s(slot3, 0x4de6), 100);
        // Clan benefits mapped 1:1 from 0x32AF52F6.
        assert_eq!(u(slot3, 0x7cec), 13);
        assert_eq!(u(slot3, 0x7cf4), 31);
        assert_eq!(u(slot3, 0x7d0c), 42);
        assert_eq!(u(slot3, 0x7d14), 14);
        assert!(slot3[0x7cfc..0x7d0c].iter().all(|&x| x == 0));
        assert!(slot3[0x7d1c..0x7d2c].iter().all(|&x| x == 0));
        // Empty equipment position (style 0 j=1) matches canonical 34885C; spare j=11 is all-zero.
        assert_eq!(
            &slot3[0x2fb8 + 0xe8..0x2fb8 + 2 * 0xe8],
            &empty_item_34885c()
        );
        assert!(slot3[0x39b0..0x3a98].iter().all(|&x| x == 0));
        assert!(slot3[0x4490..0x4578].iter().all(|&x| x == 0));
        // All other 19 slots remain empty.
        let remaining_empty = empty_preset_slots(&applied.plaintext)?;
        assert_eq!(remaining_empty.len(), 19);
        assert!(!remaining_empty.contains(&3));

        // Lock idempotency: second write to slot 4 with the same items reports 0 newly locked.
        let mut pos2: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        pos2[0] = Some(make_ref(&applied.plaintext, LocalBank::Held, 0)?);
        pos2[3] = Some(make_ref(&applied.plaintext, LocalBank::Storage, 5)?);
        pos2[10] = Some(make_ref(&applied.plaintext, LocalBank::ScrollMain, 2)?);
        pos2[22] = Some(make_ref(&applied.plaintext, LocalBank::Held, 1)?);
        let plan2 = LoadoutPresetWritePlan {
            expected_plaintext_sha256: applied.plaintext_sha256.clone(),
            preset_index: 4,
            preset_name_utf16: name_units,
            utc_seconds: 1_798_000_001,
            positions: pos2,
            lock_referenced_items: true,
            skill_order: None,
            prestige_order: None,
            expected_preset_sha256: String::new(),
            expected_output_plaintext_sha256: String::new(),
        };
        let (_, preview2) = prepare_loadout_preset(&applied.plaintext, plan2)?;
        assert_eq!(preview2.items_newly_locked, 0);
        assert_eq!(preview2.items_already_locked, 4);
        Ok(())
    }

    #[test]
    fn loadout_preset_write_refuses_occupied_corrupt_full_ineligible_and_missing_tags(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let base = synthetic_save_with_fb0387e4()?;
        let ranges = tag_ranges(&base)?;
        let slots_range = group_range(&ranges, &base, 0x7d6ab068, STRIDE * PRESET_COUNT, 1)?;
        let mut positions: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        positions[0] = Some(make_ref(&base, LocalBank::Held, 0)?);

        let mk_plan =
            |buf: &[u8], idx: u8, pos: [Option<ResolvedLocalRef>; MAX_RECORDS], lock: bool| {
                LoadoutPresetWritePlan {
                    expected_plaintext_sha256: crate::sha256_hex(buf),
                    preset_index: idx,
                    preset_name_utf16: vec![],
                    utc_seconds: 1_798_000_000,
                    positions: pos,
                    lock_referenced_items: lock,
                    skill_order: None,
                    prestige_order: None,
                    expected_preset_sha256: String::new(),
                    expected_output_plaintext_sha256: String::new(),
                }
            };

        // lock_referenced_items == false refused.
        assert_eq!(
            prepare_loadout_preset(&base, mk_plan(&base, 0, positions.clone(), false)),
            Err(WriteError::Unsupported)
        );

        // Occupied slot (b[0] == 1) refused.
        let mut occ = base.clone();
        occ[slots_range.start] = 1;
        patch_user_checksum(&mut occ)?;
        assert_eq!(
            prepare_loadout_preset(&occ, mk_plan(&occ, 0, positions.clone(), true)),
            Err(WriteError::PresetOccupied)
        );

        // Partially populated/corrupt slot (b[0] == 0, nonzero byte at +0x4000) refused & excluded.
        let mut partial = base.clone();
        partial[slots_range.start + STRIDE + 0x4000] = 0x55;
        patch_user_checksum(&mut partial)?;
        assert!(!empty_preset_slots(&partial)?.contains(&1));
        assert_eq!(
            prepare_loadout_preset(&partial, mk_plan(&partial, 1, positions.clone(), true)),
            Err(WriteError::PresetOccupied)
        );

        // All 20 slots occupied -> PresetFull.
        let mut full = base.clone();
        for i in 0..PRESET_COUNT {
            full[slots_range.start + i * STRIDE] = 1;
        }
        patch_user_checksum(&mut full)?;
        assert!(empty_preset_slots(&full)?.is_empty());
        assert_eq!(
            prepare_loadout_preset(&full, mk_plan(&full, 0, positions.clone(), true)),
            Err(WriteError::PresetFull)
        );

        // Unrevealed scroll (flags & 0x0100_0000 == 0) refused.
        let mut unrev = base.clone();
        u32_at(&mut unrev, 0x176f6e + 2 * 232 + 0x18, 0x0680_0082);
        patch_user_checksum(&mut unrev)?;
        let mut sc_pos: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        sc_pos[10] = Some(make_ref(&unrev, LocalBank::ScrollMain, 2)?);
        assert_eq!(
            prepare_loadout_preset(&unrev, mk_plan(&unrev, 0, sc_pos, true)),
            Err(WriteError::MissingItems)
        );

        // Storehouse scroll refused.
        let mut bad_scroll_bank: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        bad_scroll_bank[10] = Some(make_ref(&base, LocalBank::Storage, 5)?);
        assert_eq!(
            prepare_loadout_preset(&base, mk_plan(&base, 0, bad_scroll_bank, true)),
            Err(WriteError::MissingItems)
        );

        // Unpurified Soul Core (flags & 0x400 != 0) refused.
        let mut unpur = base.clone();
        u32_at(&mut unpur, 0x270306 + 240 + 0x18, UNPURIFIED_FLAG);
        patch_user_checksum(&mut unpur)?;
        let mut core_pos: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        core_pos[22] = Some(make_ref(&unpur, LocalBank::Held, 1)?);
        assert_eq!(
            prepare_loadout_preset(&unpur, mk_plan(&unpur, 0, core_pos, true)),
            Err(WriteError::MissingItems)
        );

        // Storehouse withdrawal exceeding 2000 - occupied_held refused with Capacity.
        let mut full_bag = base.clone();
        for i in 0..2000 {
            let off = 0x270306 + i * 240;
            full_bag[off..off + 2].copy_from_slice(&0x3333u16.to_le_bytes());
            u32_at(&mut full_bag, off + 0x1c, 500 + i as u32);
            u32_at(&mut full_bag, off + 0x28, 50_000 + i as u32);
            u32_at(&mut full_bag, off + 0xe8, 17);
            u32_at(&mut full_bag, off + 0xec, 17);
        }
        patch_user_checksum(&mut full_bag)?;
        let mut st_pos: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        st_pos[3] = Some(make_ref(&full_bag, LocalBank::Storage, 5)?);
        assert_eq!(
            prepare_loadout_preset(&full_bag, mk_plan(&full_bag, 0, st_pos, true)),
            Err(WriteError::Capacity)
        );

        // Missing required tag (corrupt 0xBBFB81A6 tag ID) refused with Layout.
        let mut missing_tag = base.clone();
        let bbfb = ranges.get(&0xbbfb81a6).ok_or("missing bbfb")?;
        u32_at(&mut missing_tag, bbfb.start - 8, 0xdeadbeef);
        patch_user_checksum(&mut missing_tag)?;
        assert_eq!(
            prepare_loadout_preset(
                &missing_tag,
                mk_plan(&missing_tag, 0, positions.clone(), true)
            ),
            Err(WriteError::Layout)
        );

        // Tampered expected_output_plaintext_sha256 refused on commit replay.
        let (mut frozen, _) = prepare_loadout_preset(&base, mk_plan(&base, 2, positions, true))?;
        frozen.expected_output_plaintext_sha256 = "0".repeat(64);
        assert_eq!(apply_loadout_preset(&base, &frozen), Err(WriteError::Stale));
        Ok(())
    }

    #[test]
    fn loadout_preset_write_commits_atomically_via_save_transaction_host(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let plain = synthetic_save_with_fb0387e4()?;
        let mut positions: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        positions[0] = Some(make_ref(&plain, LocalBank::Held, 0)?);
        positions[3] = Some(make_ref(&plain, LocalBank::Storage, 5)?);
        let (_, name_units) = encode_preset_name_utf16("TX_PRESET")?;
        let (plan_data, _) = prepare_loadout_preset(
            &plain,
            LoadoutPresetWritePlan {
                expected_plaintext_sha256: crate::sha256_hex(&plain),
                preset_index: 7,
                preset_name_utf16: name_units,
                utc_seconds: 1_798_000_123,
                positions,
                lock_referenced_items: true,
                skill_order: None,
                prestige_order: None,
                expected_preset_sha256: String::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        let expected_out = plan_data.expected_output_plaintext_sha256.clone();

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("nioh3-loadout-tx-{unique}"));
        let save_path = root.join("123456/SAVEDATA00/SAVEDATA.BIN");
        std::fs::create_dir_all(save_path.parent().ok_or("parent")?)?;
        let before_enc = crate::crypto::encrypt_container(&plain)?;
        std::fs::write(&save_path, &before_enc)?;
        let source_sha = crate::sha256_hex(&before_enc);

        let host = crate::SaveTransactionHost::with_faults(
            &root.join("state"),
            crate::transaction::TransactionFaults::default(),
        );
        let plan = host.plan_loadout_preset(&save_path, &source_sha, plan_data)?;
        assert_eq!(plan.kind, crate::PlanKind::Edit);
        assert_eq!(std::fs::read(&save_path)?, before_enc);
        let receipt = host.commit(&plan)?;
        assert_eq!(
            receipt.outcome,
            crate::transaction::ReceiptOutcome::Committed
        );
        let after_enc = std::fs::read(&save_path)?;
        let after_dec = crate::DecryptedSave::from_container(&after_enc)?;
        assert_eq!(crate::sha256_hex(after_dec.as_bytes()), expected_out);
        let view = inspect(
            after_dec.as_bytes(),
            SourceSelection::Preset(PresetIndex::new(7).ok_or("idx")?),
        )
        .map_err(WriteError::from)?;
        assert_eq!(view.headers[7].name.as_deref(), Some("TX_PRESET"));
        assert!(view.headers[7].occupied);
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn loadout_golden_preset5_save_only_parity_when_configured(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (Some(save_path), Some(preset_path)) = (
            std::env::var_os("LOADOUT_COPY"),
            std::env::var_os("LOADOUT_PRESET"),
        ) else {
            return Ok(());
        };
        let plain = std::fs::read(&save_path)?;
        let actual = std::fs::read(&preset_path)?;
        assert_eq!(actual.len(), STRIDE);
        let ts = u64::from_le_bytes(actual[PRESET_UTC_OFFSET..PRESET_UTC_OFFSET + 8].try_into()?);
        let synth = synthesize_active_preset_slot(&plain, "战斗准备 6", ts, None, None)?;

        // Outside skill/prestige ordering regions, exactly 28 documented bytes differ.
        let mut non_order_diffs = Vec::new();
        for i in 0..STRIDE {
            if (0x4de0..0x7cc0).contains(&i) || (0x7d2c..0x804c).contains(&i) {
                continue;
            }
            if synth[i] != actual[i] {
                non_order_diffs.push(i);
            }
        }
        assert_eq!(
            non_order_diffs.len(),
            28,
            "unexpected non-order diffs: {non_order_diffs:?}"
        );
        // Skills and prestige sets are 100% equal.
        let synth_detail = preset(&synth).map_err(WriteError::from)?;
        let actual_detail = preset(&actual).map_err(WriteError::from)?;
        assert_eq!(synth_detail.config.skills.len(), 881);
        assert_eq!(actual_detail.config.skills.len(), 881);
        assert_eq!(
            synth_detail
                .config
                .skills
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            actual_detail
                .config
                .skills
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
        );
        assert_eq!(synth_detail.config.prestige.len(), 27);
        assert_eq!(actual_detail.config.prestige.len(), 27);
        assert_eq!(
            synth_detail
                .config
                .prestige
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            actual_detail
                .config
                .prestige
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
        );
        Ok(())
    }
}
