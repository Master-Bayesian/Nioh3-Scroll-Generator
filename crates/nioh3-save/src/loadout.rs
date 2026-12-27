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
    selected_ranges(plain, |_| true)
}

// Validate framing even for skipped tags. A duplicate outside the selected
// groups must never obscure a separately verifiable active or identity table.
fn selected_ranges(
    plain: &[u8],
    include: impl Fn(u32) -> bool,
) -> WriteResult<BTreeMap<u32, Range<usize>>> {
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
        if include(tag) && out.insert(tag, value_start..value_end).is_some() {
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
    if !before.coverage.all_banks_read() {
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
        if !before.owns_unique_identity(r.identity64) {
            return Err(WriteError::Reference);
        }
        if !payload.preset_eligible(role) {
            return Err(WriteError::MissingItems);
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
    if after.coverage != before.coverage {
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

pub const EQUIP_POSITIONS_COUNT: usize = 22;
pub const CORE_POSITIONS_COUNT: usize = MAX_RECORDS - EQUIP_POSITIONS_COUNT;
pub type CorePositions = [Option<ResolvedLocalRef>; CORE_POSITIONS_COUNT];
pub(crate) mod identity;
mod removal;
pub use removal::ActiveBank;
mod core_tables;
mod cores;
use core_tables::digest;
pub use core_tables::VerifiedCoreTables;
use cores::CoreDirective;
pub use cores::{validate_core_equip, validate_core_layout};
const EQUIPMENT_NOT_WORN: u32 = 0x11;
const HELL_BINDING_COUNT: usize = 0x1700;

struct EquipLayout {
    selectors: [Range<usize>; 2],
    hell_bindings: Range<usize>,
}

fn equip_layout(plain: &[u8], ranges: &BTreeMap<u32, Range<usize>>) -> WriteResult<EquipLayout> {
    let selector = |tag| {
        ranges
            .get(&tag)
            .filter(|range| range.len() == 4 && matches!(u(plain, range.start), 0 | 1))
            .cloned()
            .ok_or(WriteError::Layout)
    };
    Ok(EquipLayout {
        selectors: [selector(0xde252889)?, selector(0x74a03954)?],
        hell_bindings: group_range(ranges, plain, 0xbad30588, HELL_BINDING_COUNT, 2)?,
    })
}

/// Read-only readiness gate for the extra tables required by direct equip.
/// Inspection and Shrine presets do not depend on these tables.
pub fn validate_equip_layout(plain: &[u8]) -> WriteResult<()> {
    equip_layout(plain, &tag_ranges(plain)?).map(|_| ())
}

/// Ordinals 351 and 1329 provide one nonzero command and its ordered subset
/// of the four stances. Validate every destination, including unused entries.
pub fn validate_hell_destinations(indices: &[u16]) -> WriteResult<()> {
    let Some(&first) = indices.first() else {
        return Err(WriteError::EquipIncompatible);
    };
    if indices
        .iter()
        .any(|&index| usize::from(index) >= HELL_BINDING_COUNT)
    {
        return Err(WriteError::Layout);
    }
    let command = first / 4;
    if command & 0x3f == 0
        || indices.iter().any(|&index| index / 4 != command)
        || indices.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(WriteError::EquipIncompatible);
    }
    Ok(())
}

/// The save crate is a dependency of the PC adapter. Authenticate its three
/// headerless table slices before trusting *any* caller-supplied destinations.
/// Pins and row semantics match Resources::materialize, item_fits_slot_and_style
/// and hell_skill_binding_map (archive 03, ordinals 282, 351 and 1329).
pub struct VerifiedEquipTables<'a> {
    items: &'a [[u8; 416]],
    skills: &'a [[u8; 196]],
    commands: &'a [[u8; 20]],
}

impl<'a> VerifiedEquipTables<'a> {
    pub fn from_installed_rows(
        items: &'a [[u8; 416]],
        skills: &'a [[u8; 196]],
        commands: &'a [[u8; 20]],
    ) -> WriteResult<Self> {
        // Both supported item tables have the same schema. The skill and
        // command tables are byte-identical across these PC releases.
        if items.len() != 3785
            || skills.len() != 1191
            || commands.len() != 78
            || !matches!(
                digest(items).as_str(),
                "b2ec71979b9df3bc4914a58d323b29d8b4a4ac0cecf04e5cf54111c3e940d6db"
                    | "fe0769e66fe9d669a926b3d74d786dacfd4db8fe63610eeec4b46069bdc14be2"
            )
            || digest(skills) != "945eca33a27290b8ad60f937d5092f32a2779603c43dd55137e1c297b8411a10"
            || digest(commands)
                != "4f4fcede424f01cd67eb3667fa22da2f78df2ec4fc11d2a2e6bca895085bddaa"
        {
            return Err(WriteError::EquipIncompatible);
        }
        Ok(Self {
            items,
            skills,
            commands,
        })
    }

    fn fits(&self, id: u16, position: usize) -> bool {
        let Some(item) = self.items.iter().find(|row| s(*row, 338) == id) else {
            return false;
        };
        if matches!(position, 10 | 21) {
            return item[0x182] == 0x12 && UserLayout::Pc30001.difficulty(id).is_some();
        }
        let style = if position < 11 { 0x800 } else { 0x1000 };
        if u(item, 0xb0) & style == 0 {
            return false;
        }
        match position % 11 {
            0 | 1 => item[0x182] == 1 && u(item, 0x58) != 0,
            2 => item[0x182] == 2 && u(item, 0x5c) != 0,
            slot @ 3..=9 => {
                const ARMOR_OR_ACCESSORY: [u32; 7] =
                    [0xdf9, 0x2b2f, 0x7b7, 0x403b, 0x9a9, 0x2d32, 0x2d32];
                item[0x182] == 3 && u(item, 0x60) == ARMOR_OR_ACCESSORY[slot - 3]
            }
            _ => false,
        }
    }

    fn destinations(&self, skill: u16) -> Option<Vec<u16>> {
        self.skills.iter().rev().find_map(|row| {
            let command = s(row, 0x2c);
            let weapon = u16::from(row[0xac]);
            let stances = &row[0xba..0xbe];
            if skill == 0
                || s(row, 0x18) != skill
                || !(1..0x40).contains(&command)
                || weapon > 0x16
                || stances.iter().all(|&v| v == 0)
            {
                return None;
            }
            let entry = self
                .commands
                .iter()
                .rfind(|r| u(*r, 0x10) == u32::from(command))?;
            let base = ((weapon << 6) + command) * 4;
            Some(
                (0..4u16)
                    .filter(|&i| entry[0x0c] & 1 != 0 || stances[usize::from(i)] != 0)
                    .map(|i| base + i)
                    .collect(),
            )
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipScope {
    EquipmentAndScrolls,
    EquipmentScrollsAndCores,
}

/// The protected caller contributes a digest of the one-use review, target,
/// installed archive identity and source container. The writer binds it to
/// the selected scope, plaintext, actual revision and authenticated members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct EquipAuthorization {
    scope: EquipScope,
    revision: u32,
    review_sha256: String,
    resources_sha256: String,
}

/// Only the verified constructor below can issue an in-memory replay plan.
/// Deserialization would bypass the resource and slot checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoadoutEquipWritePlan {
    authorization: Option<Box<EquipAuthorization>>,
    cores: CoreDirective,
    expected_plaintext_sha256: String,
    equipment_positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT],
    /// Pre-verified `0xBAD30588` binding index map (`hell_skill -> indices in 0..5888`)
    /// derived from `ord 351` + `ord 1329` for unmastered Hell weapons equipped by this plan.
    hell_skill_bindings: BTreeMap<u16, Vec<u16>>,
    expected_output_plaintext_sha256: String,
}

impl LoadoutEquipWritePlan {
    fn validate_bindings(&self) -> WriteResult<()> {
        for (&skill, indices) in &self.hell_skill_bindings {
            if skill == 0 {
                return Err(WriteError::EquipIncompatible);
            }
            validate_hell_destinations(indices)?;
        }
        Ok(())
    }

    pub(crate) fn validate_frozen(&self) -> WriteResult<()> {
        if let Some(auth) = &self.authorization {
            if !crate::transaction::is_sha256(&auth.review_sha256)
                || !crate::transaction::is_sha256(&auth.resources_sha256)
            {
                return Err(WriteError::Stale);
            }
        }
        if matches!(self.cores, CoreDirective::Replace(_))
            && self.authorization.as_ref().map(|a| a.scope)
                != Some(EquipScope::EquipmentScrollsAndCores)
        {
            return Err(WriteError::Stale);
        }
        if !crate::transaction::is_sha256(&self.expected_output_plaintext_sha256)
            || !crate::transaction::is_sha256(&self.expected_plaintext_sha256)
        {
            return Err(WriteError::Stale);
        }
        self.validate_bindings()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipWriteOutcome {
    pub plaintext: Vec<u8>,
    pub plaintext_sha256: String,
    pub checksum: (u32, u32),
    pub preview: EquipWritePreview,
}

fn active_rows(plain: &[u8], ranges: &BTreeMap<u32, Range<usize>>) -> WriteResult<Range<usize>> {
    let rows = group_range(ranges, plain, 0x6b52db66, 2, 80)?;
    for row in plain[rows.clone()].as_chunks::<80>().0 {
        if u(row, 0) != 0x54b7_8304 || u(row, 4) != 72 || u(row, 8) != 17 {
            return Err(WriteError::Layout);
        }
    }
    Ok(rows)
}

fn learned_skills(
    plain: &[u8],
    ranges: &BTreeMap<u32, Range<usize>>,
) -> WriteResult<BTreeSet<u16>> {
    let learned_range = group_range(ranges, plain, 0x9bb231a2, 2000, 64)?;
    let mut learned_skills = BTreeSet::new();
    for row in plain[learned_range].as_chunks::<64>().0 {
        fields(row, SKILL)?;
        let key = s(row, 8);
        if key != 0 && row[18] != 0 {
            learned_skills.insert(key);
        }
    }
    Ok(learned_skills)
}

fn unmastered_hell_skill(
    plain: &[u8],
    held_range: &Range<usize>,
    slot_idx: u32,
    learned_skills: &BTreeSet<u16>,
) -> WriteResult<Option<u16>> {
    if slot_idx == EMPTY {
        return Ok(None);
    }
    let idx = slot_idx as usize;
    if idx >= 2500 {
        return Err(WriteError::Layout);
    }
    let start = held_range.start + idx * 240;
    let payload = Payload(
        plain[start..start + 0xe8]
            .try_into()
            .map_err(|_| WriteError::Layout)?,
    );
    if !payload.is_hell() {
        return Ok(None);
    }
    let skill = payload.hell_skill();
    if skill == 0 || learned_skills.contains(&skill) {
        return Ok(None);
    }
    Ok(Some(skill))
}

/// Apply one Module B direct active equip across the 22 Samurai + Ninja
/// equipment and scroll slots (`0x6B52DB66`), maintaining exact bidirectional
/// `Held +0xE8/+0xEC` worn-slot sync, clamping active melee slots (`0xDE252889` /
/// `0x74A03954`) if the active melee slot becomes empty while the other melee slot
/// is occupied, and deterministically unbinding/binding unmastered Hell weapon
/// skills in `0xBAD30588`. Only an explicit changed core selection may modify
/// Soul Cores and Prepared Onmyo, within the same authenticated transaction.
pub fn apply_loadout_equip(
    plain: &[u8],
    plan: &LoadoutEquipWritePlan,
) -> WriteResult<EquipWriteOutcome> {
    plan.validate_frozen()?;
    let outcome = build_equip_output(plain, plan, None)?;
    if !outcome
        .plaintext_sha256
        .eq_ignore_ascii_case(&plan.expected_output_plaintext_sha256)
    {
        return Err(WriteError::Stale);
    }
    Ok(outcome)
}

// Only preparation may consume this result without comparing a frozen digest.
fn build_equip_output(
    plain: &[u8],
    plan: &LoadoutEquipWritePlan,
    tables: Option<&VerifiedEquipTables<'_>>,
) -> WriteResult<EquipWriteOutcome> {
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

    let before = inspect(plain, SourceSelection::Active)?;
    if !before.coverage.all_banks_read() {
        return Err(WriteError::CoverageIncomplete);
    }
    if !before.coverage.active_links_verified() {
        return Err(WriteError::EquipIncompatible);
    }
    if let CoreDirective::Replace(target) = &plan.cores {
        for reference in target.positions.iter().flatten() {
            if !before.owns_unique_identity(reference.identity64) {
                return Err(WriteError::Reference);
            }
        }
    }

    let ranges = tag_ranges(plain)?;
    if plan
        .authorization
        .as_ref()
        .is_some_and(|auth| auth.revision != u(plain, 8))
    {
        return Err(WriteError::Stale);
    }
    let equip_tag_range = active_rows(plain, &ranges)?;
    let held_range = group_range(&ranges, plain, 0x938a61dd, 2500 * 240, 1)?;
    let scroll_range = group_range(&ranges, plain, 0xd73a7c7f, 400 * 232, 1)?;
    let EquipLayout {
        selectors,
        hell_bindings: hell_bind_range,
    } = equip_layout(plain, &ranges)?;
    let learned_skills = learned_skills(plain, &ranges)?;

    let mut positions_written = 0usize;
    let mut new_equipment = before.equipment;
    let mut style_held_pos: [BTreeMap<usize, usize>; 2] = [BTreeMap::new(), BTreeMap::new()];

    for (pos, entry) in plan.equipment_positions.iter().enumerate() {
        let style = pos / 11;
        let local_j = pos % 11;
        let code = CODES[local_j] as usize;
        let role = Role::at(pos);
        let Some(r) = entry else {
            new_equipment[style][code] = EMPTY;
            continue;
        };
        positions_written += 1;
        match (role, r.bank) {
            (Role::Equipment, LocalBank::Held) | (Role::Scroll, LocalBank::ScrollMain) => {}
            (_, LocalBank::Storage) => return Err(WriteError::ItemsInStorage),
            _ => return Err(WriteError::EquipIncompatible),
        }

        let rec_range = match r.bank {
            LocalBank::Held => {
                if r.slot_index >= 2500 {
                    return Err(WriteError::Reference);
                }
                if style_held_pos[style]
                    .insert(r.slot_index, local_j)
                    .is_some()
                {
                    return Err(WriteError::EquipIncompatible);
                }
                if style == 1 {
                    if let Some(&s0_j) = style_held_pos[0].get(&r.slot_index) {
                        if !(local_j == s0_j
                            || matches!((local_j, s0_j), (0 | 1, 0 | 1) | (8 | 9, 8 | 9)))
                        {
                            return Err(WriteError::EquipIncompatible);
                        }
                    }
                }
                let start = held_range.start + r.slot_index * 240;
                start..start + 240
            }
            LocalBank::ScrollMain => {
                if r.slot_index >= 400 {
                    return Err(WriteError::Reference);
                }
                let start = scroll_range.start + r.slot_index * 232;
                start..start + 232
            }
            LocalBank::Storage => return Err(WriteError::ItemsInStorage),
        };
        let raw = &plain[rec_range];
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
        if !before.owns_unique_identity(r.identity64) {
            return Err(WriteError::Reference);
        }
        if !payload.preset_eligible(role) {
            return Err(WriteError::MissingItems);
        }
        if tables.is_some_and(|catalog| !catalog.fits(payload.id(), pos)) {
            return Err(WriteError::EquipIncompatible);
        }
        new_equipment[style][code] = r.slot_index as u32;
    }

    let mut equipment_changed = 0usize;
    let mut scrolls_changed = 0usize;
    for (old_row, new_row) in before.equipment.iter().zip(new_equipment.iter()) {
        for (local_j, &slot_code) in CODES.iter().enumerate() {
            let code = slot_code as usize;
            if new_row[code] != old_row[code] {
                if local_j == 10 {
                    scrolls_changed += 1;
                } else {
                    equipment_changed += 1;
                }
            }
        }
    }
    let projection = plan.cores.project(plain, &ranges)?;
    let gear_changed = equipment_changed != 0 || scrolls_changed != 0;
    if !gear_changed && projection.is_none() {
        return Err(WriteError::NoChanges);
    }

    let mut edited = plain.to_vec();
    let mut allowed_slot_offsets: BTreeSet<usize> = BTreeSet::new();
    let mut allowed_worn_offsets: BTreeSet<usize> = BTreeSet::new();
    let mut allowed_melee_clamp_offsets: BTreeSet<usize> = BTreeSet::new();
    let mut allowed_hell_offsets: BTreeSet<usize> = BTreeSet::new();

    // 1. Update Held +0xE8 / +0xEC worn-slot words for affected equipment slots.
    for (style, (old_row, new_row)) in before
        .equipment
        .iter()
        .zip(new_equipment.iter())
        .enumerate()
    {
        for &slot_code in &CODES[..10] {
            let code = slot_code as usize;
            let old_idx = old_row[code];
            if old_idx != EMPTY && old_idx != new_row[code] {
                let off = held_range.start + (old_idx as usize) * 240 + 0xe8 + style * 4;
                edited[off..off + 4].copy_from_slice(&EQUIPMENT_NOT_WORN.to_le_bytes());
                allowed_worn_offsets.extend(off..off + 4);
            }
        }
        for &slot_code in &CODES[..10] {
            let code = slot_code as usize;
            let new_idx = new_row[code];
            if new_idx != EMPTY && new_idx != old_row[code] {
                let off = held_range.start + (new_idx as usize) * 240 + 0xe8 + style * 4;
                edited[off..off + 4].copy_from_slice(&(code as u32).to_le_bytes());
                allowed_worn_offsets.extend(off..off + 4);
            }
        }
    }

    // 2. Write the 22 active slot dwords inside 0x6B52DB66 (leaving reserved codes untouched).
    for (style, new_row) in new_equipment.iter().enumerate() {
        for &slot_code in &CODES {
            let code = slot_code as usize;
            if before.equipment[style][code] == new_row[code] {
                continue;
            }
            let off = equip_tag_range.start + style * 80 + 12 + code * 4;
            edited[off..off + 4].copy_from_slice(&new_row[code].to_le_bytes());
            allowed_slot_offsets.extend(off..off + 4);
        }
    }

    // 3. Auto-clamp active melee slot tags (0xDE252889 Samurai, 0x74A03954 Ninja).
    let mut active_melee_clamped = false;
    for (style, melee_range) in selectors.into_iter().enumerate() {
        if !gear_changed {
            continue;
        }
        let current_active = u(plain, melee_range.start);
        let m0 = new_equipment[style][0] != EMPTY;
        let m1 = new_equipment[style][1] != EMPTY;
        let clamped = match current_active {
            0 if !m0 && m1 => Some(1u32),
            1 if !m1 && m0 => Some(0u32),
            _ => None,
        };
        if let Some(target_slot) = clamped {
            edited[melee_range.clone()].copy_from_slice(&target_slot.to_le_bytes());
            allowed_melee_clamp_offsets.extend(melee_range);
            active_melee_clamped = true;
        }
    }

    // 4. Deterministic unmastered Hell weapon 0xBAD30588 unbind/bind sync.
    let mut unbound_skills: BTreeSet<u16> = BTreeSet::new();
    for (old_row, new_row) in before.equipment.iter().zip(new_equipment.iter()) {
        for code in [0usize, 1usize] {
            let old_idx = old_row[code];
            if old_idx != new_row[code] {
                if let Some(old_sk) =
                    unmastered_hell_skill(plain, &held_range, old_idx, &learned_skills)?
                {
                    for i in 0..HELL_BINDING_COUNT {
                        let off = hell_bind_range.start + i * 2;
                        if s(&edited, off) == old_sk {
                            edited[off..off + 2].copy_from_slice(&0u16.to_le_bytes());
                            allowed_hell_offsets.extend(off..off + 2);
                        }
                    }
                    unbound_skills.insert(old_sk);
                }
            }
        }
    }
    let mut target_skills = BTreeSet::new();
    for (old_row, new_row) in before.equipment.iter().zip(new_equipment.iter()) {
        for code in [0usize, 1usize] {
            let new_idx = new_row[code];
            if let Some(new_sk) =
                unmastered_hell_skill(plain, &held_range, new_idx, &learned_skills)?
            {
                if let Some(catalog) = tables {
                    let expected = catalog
                        .destinations(new_sk)
                        .ok_or(WriteError::EquipIncompatible)?;
                    if plan.hell_skill_bindings.get(&new_sk) != Some(&expected) {
                        return Err(WriteError::EquipIncompatible);
                    }
                }
                target_skills.insert(new_sk);
                if new_idx != old_row[code] || unbound_skills.contains(&new_sk) {
                    let indices = plan
                        .hell_skill_bindings
                        .get(&new_sk)
                        .ok_or(WriteError::EquipIncompatible)?;
                    for &idx in indices {
                        let off = hell_bind_range.start + usize::from(idx) * 2;
                        edited[off..off + 2].copy_from_slice(&new_sk.to_le_bytes());
                        allowed_hell_offsets.extend(off..off + 2);
                    }
                }
            }
        }
    }
    if plan
        .hell_skill_bindings
        .keys()
        .any(|skill| !target_skills.contains(skill))
    {
        return Err(WriteError::EquipIncompatible);
    }
    let hell_bindings_updated = (0..HELL_BINDING_COUNT)
        .filter(|&i| {
            let off = hell_bind_range.start + i * 2;
            s(plain, off) != s(&edited, off)
        })
        .count();

    if let Some(core) = &projection {
        core.apply(&mut edited);
        // Full scope counts populated positions and explicit clears, even
        // when the entire target is empty. Legacy preview counts stay intact.
        positions_written = plan
            .equipment_positions
            .iter()
            .enumerate()
            .filter(|(i, r)| r.is_some() || before.active.positions[*i].is_some())
            .count();
        if let CoreDirective::Replace(target) = &plan.cores {
            positions_written += target
                .positions
                .iter()
                .enumerate()
                .filter(|(i, r)| r.is_some() || before.cores[*i] != EMPTY)
                .count();
        }
    }
    let checksum = patch_user_checksum(&mut edited).map_err(|_| WriteError::Layout)?;
    verify_user_checksum(&edited).map_err(|_| WriteError::Layout)?;

    // 5. Strict byte-diff containment across the entire 9,437,616-byte plaintext save.
    let checksum_range = USER_CHECKSUM_VALUE_OFFSET..USER_CHECKSUM_VALUE_OFFSET + 4;
    for (offset, (&old_b, &new_b)) in plain.iter().zip(edited.iter()).enumerate() {
        if old_b == new_b {
            continue;
        }
        if allowed_slot_offsets.contains(&offset)
            || allowed_worn_offsets.contains(&offset)
            || allowed_melee_clamp_offsets.contains(&offset)
            || allowed_hell_offsets.contains(&offset)
            || projection
                .as_ref()
                .is_some_and(|core| core.allows(offset, new_b))
            || checksum_range.contains(&offset)
        {
            continue;
        }
        return Err(WriteError::Layout);
    }

    let plaintext_sha256 = crate::sha256_hex(&edited);

    // 6. Post-write inspect() round-trip verification.
    let after = inspect(&edited, SourceSelection::Active)?;
    if after.coverage != before.coverage || after.equipment != new_equipment {
        return Err(WriteError::Layout);
    }
    match (&plan.cores, &projection) {
        (CoreDirective::Preserve, None) if after.cores == before.cores => {}
        (CoreDirective::Replace(target), Some(core)) => {
            core.verify(&after, &edited, &target.positions)?
        }
        _ => return Err(WriteError::Layout),
    }
    for (pos, expected_ref) in plan.equipment_positions.iter().enumerate() {
        match (expected_ref, &after.active.positions[pos]) {
            (None, None) => {}
            (Some(r), Some(p)) => {
                if p.id() != r.item_id
                    || p.key() != r.inventory_key
                    || p.identity().0 != r.identity64
                {
                    return Err(WriteError::Layout);
                }
            }
            (Some(_), None) | (None, Some(_)) => return Err(WriteError::Layout),
        }
    }

    Ok(EquipWriteOutcome {
        plaintext: edited,
        plaintext_sha256,
        checksum,
        preview: EquipWritePreview {
            positions_written,
            equipment_changed,
            scrolls_changed,
            hell_bindings_updated,
            active_melee_clamped,
            soul_cores_untouched: projection.is_none(),
            soul_cores_changed: projection.as_ref().map_or(0, |p| p.changed),
            prepared_onmyo_written: projection.as_ref().map_or(0, |p| p.emitted),
            serials_consumed: projection.as_ref().map_or(0, |p| p.emitted),
            seen_items_updated: projection.as_ref().map_or(0, |p| p.discovered),
        },
    })
}

/// Authenticate all selected slots and the complete, possibly sparse stance
/// set for every unmastered skill before freezing the output digest.
pub fn prepare_loadout_equip(
    plain: &[u8],
    equipment_positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT],
    hell_skill_bindings: BTreeMap<u16, Vec<u16>>,
    tables: &VerifiedEquipTables<'_>,
) -> WriteResult<(LoadoutEquipWritePlan, EquipWritePreview)> {
    let plan = LoadoutEquipWritePlan {
        authorization: None,
        cores: CoreDirective::Preserve,
        expected_plaintext_sha256: crate::sha256_hex(plain),
        equipment_positions,
        hell_skill_bindings,
        expected_output_plaintext_sha256: String::new(),
    };
    freeze_equip(plain, plan, tables)
}

/// A full review authorizes one final selection, never a separately supplied
/// Prepared payload. Missing core tables cannot silently reduce the scope.
pub fn prepare_reviewed_loadout_equip(
    plain: &[u8],
    positions: &[Option<ResolvedLocalRef>; MAX_RECORDS],
    hell_skill_bindings: BTreeMap<u16, Vec<u16>>,
    tables: &VerifiedEquipTables<'_>,
    scope: EquipScope,
    core_tables: Option<&VerifiedCoreTables>,
    review_sha256: String,
) -> WriteResult<(LoadoutEquipWritePlan, EquipWritePreview)> {
    if !crate::transaction::is_sha256(&review_sha256) {
        return Err(WriteError::Stale);
    }
    let ranges = tag_ranges(plain)?;
    let mut resources = vec![
        digest(tables.items),
        digest(tables.skills),
        digest(tables.commands),
    ];
    let cores = match scope {
        EquipScope::EquipmentAndScrolls => CoreDirective::Preserve,
        EquipScope::EquipmentScrollsAndCores => {
            let catalog = core_tables.ok_or(WriteError::Unsupported)?;
            if resources[0] != catalog.digests[0] || resources[1] != catalog.digests[4] {
                return Err(WriteError::EquipIncompatible);
            }
            resources.extend_from_slice(&catalog.digests);
            let target = std::array::from_fn(|i| positions[EQUIP_POSITIONS_COUNT + i].clone());
            if cores::needs_rebuild(plain, &ranges, &target, catalog)
                .map_err(CoreEquipBlocker::write_error)?
            {
                CoreDirective::replace(target, catalog)
            } else {
                CoreDirective::Preserve
            }
        }
    };
    let plan = LoadoutEquipWritePlan {
        authorization: Some(Box::new(EquipAuthorization {
            scope,
            revision: u(plain, 8),
            review_sha256,
            resources_sha256: crate::sha256_hex(resources.concat().as_bytes()),
        })),
        cores,
        expected_plaintext_sha256: crate::sha256_hex(plain),
        equipment_positions: std::array::from_fn(|i| positions[i].clone()),
        hell_skill_bindings,
        expected_output_plaintext_sha256: String::new(),
    };
    freeze_equip(plain, plan, tables)
}

fn freeze_equip(
    plain: &[u8],
    mut plan: LoadoutEquipWritePlan,
    tables: &VerifiedEquipTables<'_>,
) -> WriteResult<(LoadoutEquipWritePlan, EquipWritePreview)> {
    plan.validate_bindings()?;
    let outcome = build_equip_output(plain, &plan, Some(tables))?;
    plan.expected_output_plaintext_sha256 = outcome.plaintext_sha256;
    Ok((plan, outcome.preview))
}

#[cfg(test)]
fn prepare_fixture_equip(
    plain: &[u8],
    mut plan: LoadoutEquipWritePlan,
) -> WriteResult<(LoadoutEquipWritePlan, EquipWritePreview)> {
    plan.validate_bindings()?;
    let outcome = build_equip_output(plain, &plan, None)?;
    plan.expected_output_plaintext_sha256 = outcome.plaintext_sha256;
    Ok((plan, outcome.preview))
}

#[cfg(test)]
mod core_tests;
#[cfg(test)]
mod integrity_tests;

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

    pub(super) fn u32_at(b: &mut [u8], at: usize, v: u32) {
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
    pub(super) fn tlv_rows(tag: u32, count: usize, fields_spec: &[(u32, usize)]) -> Vec<u8> {
        let row: Vec<u8> = fields_spec
            .iter()
            .flat_map(|&(t, n)| tlv_field(t, &vec![0; n]))
            .collect();
        tlv_array(tag, count, &row.repeat(count))
    }

    pub(super) fn synthetic_save_with_fb0387e4(
    ) -> std::result::Result<Vec<u8>, Box<dyn std::error::Error>> {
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
            tlv_array(0xbad30588, 0x1700, &vec![0; 0x2e00]),
            tlv_field(0xde252889, &0u32.to_le_bytes()),
            tlv_field(0x74a03954, &0u32.to_le_bytes()),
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

    pub(super) fn make_ref(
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

        // Even a second owner outside the plan invalidates this identity.
        let mut collision = base.clone();
        u32_at(&mut collision, 0x18d9fa + 5 * 232 + 0x28, 1001);
        patch_user_checksum(&mut collision)?;
        assert_eq!(
            prepare_loadout_preset(&collision, mk_plan(&collision, 0, positions.clone(), true)),
            Err(WriteError::Reference)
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

    #[test]
    fn loadout_equip_direct_save_hell_sync_melee_clamp_and_byte_containment(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut base = synthetic_save_with_fb0387e4()?;
        // Held[2]: unmastered Hell weapon (skill 0x99af, NOT in 0x9BB231A2).
        let h2 = 0x270306usize + 2 * 240;
        base[h2..h2 + 2].copy_from_slice(&0x3334u16.to_le_bytes());
        base[h2 + 0x10..h2 + 0x12].copy_from_slice(&0x99afu16.to_le_bytes());
        u32_at(&mut base, h2 + 0x18, HELL_WEAPON_FLAG | 0x80);
        u32_at(&mut base, h2 + 0x1c, 22);
        u32_at(&mut base, h2 + 0x28, 2002);
        u32_at(&mut base, h2 + 0xe8, 17);
        u32_at(&mut base, h2 + 0xec, 17);

        // Held[3]: mastered Hell weapon (skill 200, already learned in 0x9BB231A2!).
        let h3 = 0x270306usize + 3 * 240;
        base[h3..h3 + 2].copy_from_slice(&0x3335u16.to_le_bytes());
        base[h3 + 0x10..h3 + 0x12].copy_from_slice(&200u16.to_le_bytes());
        u32_at(&mut base, h3 + 0x18, HELL_WEAPON_FLAG | 0x80);
        u32_at(&mut base, h3 + 0x1c, 23);
        u32_at(&mut base, h3 + 0x28, 2003);
        u32_at(&mut base, h3 + 0xe8, 17);
        u32_at(&mut base, h3 + 0xec, 17);

        // Held[4]: second normal weapon for melee clamp testing.
        let h4 = 0x270306usize + 4 * 240;
        base[h4..h4 + 2].copy_from_slice(&0x3336u16.to_le_bytes());
        u32_at(&mut base, h4 + 0x18, 0x80);
        u32_at(&mut base, h4 + 0x1c, 24);
        u32_at(&mut base, h4 + 0x28, 2004);
        u32_at(&mut base, h4 + 0xe8, 17);
        u32_at(&mut base, h4 + 0xec, 17);

        patch_user_checksum(&mut base)?;
        let ranges = tag_ranges(&base)?;
        let hell_range = group_range(&ranges, &base, 0xbad30588, 0x1700, 2)?;
        let sam_melee = ranges.get(&0xde252889).ok_or("de252889")?.clone();
        let cores_before = base[ranges.get(&0xab0e9943).ok_or("cores")?.clone()].to_vec();
        let onmyo_before = base[ranges.get(&0xbbfb81a6).ok_or("onmyo")?.clone()].to_vec();
        let storage_before = base[ranges.get(&0xfe422a50).ok_or("storage")?.clone()].to_vec();
        let scroll_before = base[ranges.get(&0xd73a7c7f).ok_or("scroll")?.clone()].to_vec();
        let preset_before = base[ranges.get(&0x7d6ab068).ok_or("preset")?.clone()].to_vec();
        let fb_before = base[ranges.get(&0xfb0387e4).ok_or("fb")?.clone()].to_vec();
        let serial_before = base[ranges.get(&0x7bf6f8b4).ok_or("serial")?.clone()].to_vec();

        // 1. Equip unmastered Hell weapon into Samurai Melee2 (leaving Melee1 empty -> clamps 0xDE252889 0 -> 1!)
        //    plus ScrollMain[2] into Samurai Scroll (pos 10).
        let mut positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        positions[1] = Some(make_ref(&base, LocalBank::Held, 2)?);
        positions[10] = Some(make_ref(&base, LocalBank::ScrollMain, 2)?);
        let mut hell_map = BTreeMap::new();
        hell_map.insert(0x99afu16, vec![12u16, 13u16]);
        let (frozen, preview) = prepare_fixture_equip(
            &base,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: crate::sha256_hex(&base),
                equipment_positions: positions,
                hell_skill_bindings: hell_map,
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        assert_eq!(preview.positions_written, 2);
        assert_eq!(preview.equipment_changed, 1);
        assert_eq!(preview.scrolls_changed, 1);
        assert_eq!(preview.hell_bindings_updated, 2);
        assert!(preview.active_melee_clamped);
        assert!(preview.soul_cores_untouched);

        let step1 = apply_loadout_equip(&base, &frozen)?;
        assert_eq!(u(&step1.plaintext, sam_melee.start), 1);
        assert_eq!(s(&step1.plaintext, hell_range.start + 12 * 2), 0x99af);
        assert_eq!(s(&step1.plaintext, hell_range.start + 13 * 2), 0x99af);
        assert_eq!(u(&step1.plaintext, h2 + 0xe8), 1); // worn in Samurai Melee2
        assert_eq!(u(&step1.plaintext, h2 + 0xec), EQUIPMENT_NOT_WORN);
        // Zero lock-flag or payload drift on Held[2] [0..0xe8).
        assert_eq!(&step1.plaintext[h2..h2 + 0xe8], &base[h2..h2 + 0xe8]);
        // All unrelated tags are 0-byte diff.
        assert_eq!(
            &step1.plaintext[ranges[&0xab0e9943].clone()],
            cores_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0xbbfb81a6].clone()],
            onmyo_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0xfe422a50].clone()],
            storage_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0xd73a7c7f].clone()],
            scroll_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0x7d6ab068].clone()],
            preset_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0xfb0387e4].clone()],
            fb_before.as_slice()
        );
        assert_eq!(
            &step1.plaintext[ranges[&0x7bf6f8b4].clone()],
            serial_before.as_slice()
        );

        // 2. Replace unmastered Hell weapon in Melee2 with mastered Hell weapon in Melee1
        //    -> unbinds 0x99af from 0xBAD30588, clamps 0xDE252889 back 1 -> 0, does NOT bind mastered skill 200!
        let mut pos2: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        pos2[0] = Some(make_ref(&step1.plaintext, LocalBank::Held, 3)?);
        pos2[10] = Some(make_ref(&step1.plaintext, LocalBank::ScrollMain, 2)?);
        let (frozen2, prev2) = prepare_fixture_equip(
            &step1.plaintext,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: step1.plaintext_sha256.clone(),
                equipment_positions: pos2,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        assert_eq!(prev2.equipment_changed, 2);
        assert_eq!(prev2.scrolls_changed, 0);
        assert_eq!(prev2.hell_bindings_updated, 2); // 2 unbound entries zeroed
        assert!(prev2.active_melee_clamped);
        let step2 = apply_loadout_equip(&step1.plaintext, &frozen2)?;
        assert_eq!(u(&step2.plaintext, sam_melee.start), 0);
        assert!(step2.plaintext[hell_range.clone()].iter().all(|&x| x == 0));
        assert_eq!(u(&step2.plaintext, h2 + 0xe8), EQUIPMENT_NOT_WORN);
        assert_eq!(u(&step2.plaintext, h3 + 0xe8), 0);

        // 3. Swapping mastered Hell weapon -> normal weapon leaves 0xBAD30588 0-byte diff.
        let mut pos3: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        pos3[0] = Some(make_ref(&step2.plaintext, LocalBank::Held, 4)?);
        pos3[10] = Some(make_ref(&step2.plaintext, LocalBank::ScrollMain, 2)?);
        let (_, prev3) = prepare_fixture_equip(
            &step2.plaintext,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: step2.plaintext_sha256.clone(),
                equipment_positions: pos3,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        assert_eq!(prev3.hell_bindings_updated, 0);
        assert!(!prev3.active_melee_clamped);
        Ok(())
    }

    #[test]
    fn loadout_equip_refuses_storage_duplicate_ineligible_noop_and_stale(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut base = synthetic_save_with_fb0387e4()?;
        let h2 = 0x270306usize + 2 * 240;
        base[h2..h2 + 2].copy_from_slice(&0x3334u16.to_le_bytes());
        base[h2 + 0x10..h2 + 0x12].copy_from_slice(&0x99afu16.to_le_bytes());
        u32_at(&mut base, h2 + 0x18, HELL_WEAPON_FLAG | 0x80);
        u32_at(&mut base, h2 + 0x1c, 22);
        u32_at(&mut base, h2 + 0x28, 2002);
        u32_at(&mut base, h2 + 0xe8, 17);
        u32_at(&mut base, h2 + 0xec, 17);
        patch_user_checksum(&mut base)?;

        let mk_plan = |buf: &[u8], pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT]| {
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: crate::sha256_hex(buf),
                equipment_positions: pos,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            }
        };

        // A valid plan cannot bind a serial also owned by a storage item.
        let mut collision = base.clone();
        u32_at(&mut collision, 0x18d9fa + 5 * 232 + 0x28, 1001);
        patch_user_checksum(&mut collision)?;
        let mut aliased: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        aliased[0] = Some(make_ref(&base, LocalBank::Held, 0)?);
        assert_eq!(
            prepare_fixture_equip(&collision, mk_plan(&collision, aliased)),
            Err(WriteError::Reference)
        );

        // 1. Storehouse item refused with ItemsInStorage.
        let mut st_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        st_pos[3] = Some(make_ref(&base, LocalBank::Storage, 5)?);
        assert_eq!(
            prepare_fixture_equip(&base, mk_plan(&base, st_pos)),
            Err(WriteError::ItemsInStorage)
        );

        // 2. Duplicate Held index within same style refused with EquipIncompatible.
        let mut dup_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        let w = make_ref(&base, LocalBank::Held, 0)?;
        dup_pos[0] = Some(w.clone());
        dup_pos[1] = Some(w);
        assert_eq!(
            prepare_fixture_equip(&base, mk_plan(&base, dup_pos)),
            Err(WriteError::EquipIncompatible)
        );

        // 3. Missing Hell binding map for unmastered Hell weapon fails closed.
        let mut hell_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        hell_pos[0] = Some(make_ref(&base, LocalBank::Held, 2)?);
        assert_eq!(
            prepare_fixture_equip(&base, mk_plan(&base, hell_pos)),
            Err(WriteError::EquipIncompatible)
        );

        // 4. No-op (identical to current active empty slots) refused cleanly.
        let empty_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        assert_eq!(
            prepare_fixture_equip(&base, mk_plan(&base, empty_pos)),
            Err(WriteError::NoChanges)
        );

        // 5. Unrevealed scroll refused with MissingItems.
        let mut unrev = base.clone();
        u32_at(&mut unrev, 0x176f6e + 2 * 232 + 0x18, 0x0680_0082);
        patch_user_checksum(&mut unrev)?;
        let mut sc_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        sc_pos[10] = Some(make_ref(&unrev, LocalBank::ScrollMain, 2)?);
        assert_eq!(
            prepare_fixture_equip(&unrev, mk_plan(&unrev, sc_pos)),
            Err(WriteError::MissingItems)
        );

        // 6. Tampered output digest refused with Stale on commit replay.
        let mut ok_pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        ok_pos[0] = Some(make_ref(&base, LocalBank::Held, 0)?);
        let (mut frozen, _) = prepare_fixture_equip(&base, mk_plan(&base, ok_pos))?;
        frozen.expected_output_plaintext_sha256 = "0".repeat(64);
        assert_eq!(apply_loadout_equip(&base, &frozen), Err(WriteError::Stale));
        Ok(())
    }

    #[test]
    fn equip_freeze_checks_sparse_stances_and_slot_style_against_the_catalog(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut plain = synthetic_save_with_fb0387e4()?;
        let held = UserLayout::Pc30001.equipment(0).ok_or("held")?;
        let skill = 0x99afu16;
        plain[held + 0x10..held + 0x12].copy_from_slice(&skill.to_le_bytes());
        u32_at(&mut plain, held + 0x18, HELL_WEAPON_FLAG | 0x80);
        patch_user_checksum(&mut plain)?;
        let selected = make_ref(&plain, LocalBank::Held, 0)?;
        let mut item = [0u8; 416];
        item[338..340].copy_from_slice(&selected.item_id.to_le_bytes());
        item[0x182] = 1;
        u32_at(&mut item, 0xb0, 0x800);
        u32_at(&mut item, 0x58, 1);
        let mut row = [0u8; 196];
        row[0x18..0x1a].copy_from_slice(&skill.to_le_bytes());
        row[0x2c] = 3;
        row[0xba..0xbe].copy_from_slice(&[1, 0, 0, 1]);
        let mut command = [0u8; 20];
        u32_at(&mut command, 0x10, 3);
        // Private test rows cannot mint a catalog through the public API.
        assert!(VerifiedEquipTables::from_installed_rows(&[item], &[row], &[command]).is_err());
        let tables = VerifiedEquipTables {
            items: &[item],
            skills: &[row],
            commands: &[command],
        };
        let prepare = |position: usize, indices: Vec<u16>| {
            let mut positions = std::array::from_fn(|_| None);
            positions[position] = Some(selected.clone());
            prepare_loadout_equip(
                &plain,
                positions,
                BTreeMap::from([(skill, indices)]),
                &tables,
            )
        };
        for indices in [vec![12], vec![12, 13], vec![16, 19], vec![12, 13, 14, 15]] {
            validate_hell_destinations(&indices)?;
            assert_eq!(prepare(0, indices), Err(WriteError::EquipIncompatible));
        }
        for wrong_slot in [2, 11] {
            assert_eq!(
                prepare(wrong_slot, vec![12, 15]),
                Err(WriteError::EquipIncompatible)
            );
        }
        let (verified, preview) = prepare(0, vec![12, 15])?;
        assert_eq!(preview.hell_bindings_updated, 2);
        let output = apply_loadout_equip(&plain, &verified)?;
        let start = equip_layout(&plain, &tag_ranges(&plain)?)?
            .hell_bindings
            .start;
        assert_eq!(
            [12, 13, 14, 15].map(|i| s(&output.plaintext, start + 2 * i)),
            [skill, 0, 0, skill]
        );
        Ok(())
    }

    #[test]
    fn equip_replay_requires_a_frozen_digest_and_complete_hell_destinations(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut plain = synthetic_save_with_fb0387e4()?;
        let held = UserLayout::Pc30001.equipment(0).ok_or("held")?;
        let skill = 0x99afu16;
        plain[held + 0x10..held + 0x12].copy_from_slice(&skill.to_le_bytes());
        u32_at(&mut plain, held + 0x18, HELL_WEAPON_FLAG | 0x80);
        patch_user_checksum(&mut plain)?;
        let mut positions = std::array::from_fn(|_| None);
        positions[0] = Some(make_ref(&plain, LocalBank::Held, 0)?);
        let draft = LoadoutEquipWritePlan {
            authorization: None,
            cores: CoreDirective::Preserve,
            expected_plaintext_sha256: crate::sha256_hex(&plain),
            equipment_positions: positions,
            hell_skill_bindings: BTreeMap::from([(skill, vec![0x16fe, 0x16ff])]),
            expected_output_plaintext_sha256: String::new(),
        };
        assert_eq!(apply_loadout_equip(&plain, &draft), Err(WriteError::Stale));
        let (frozen, preview) = prepare_fixture_equip(&plain, draft)?;
        assert_eq!(preview.hell_bindings_updated, 2);
        let output = apply_loadout_equip(&plain, &frozen)?;
        let layout = equip_layout(&plain, &tag_ranges(&plain)?)?;
        assert_eq!(s(&output.plaintext, layout.hell_bindings.end - 2), skill);
        for (indices, error) in [
            (vec![], WriteError::EquipIncompatible),
            (vec![0x1700], WriteError::Layout),
            (vec![12, 12], WriteError::EquipIncompatible),
            (vec![12, 16], WriteError::EquipIncompatible),
        ] {
            let mut changed = frozen.clone();
            changed.hell_skill_bindings.insert(skill, indices);
            assert_eq!(apply_loadout_equip(&plain, &changed), Err(error));
            assert_eq!(prepare_fixture_equip(&plain, changed), Err(error));
        }
        let mut missing = frozen.clone();
        missing.hell_skill_bindings.clear();
        assert_eq!(
            apply_loadout_equip(&plain, &missing),
            Err(WriteError::EquipIncompatible)
        );
        let mut extra = frozen.clone();
        extra.hell_skill_bindings.insert(100, vec![12]);
        assert_eq!(
            apply_loadout_equip(&plain, &extra),
            Err(WriteError::EquipIncompatible)
        );
        let mut partial = frozen;
        partial.hell_skill_bindings.insert(skill, vec![0x16fe]);
        assert_eq!(
            apply_loadout_equip(&plain, &partial),
            Err(WriteError::Stale)
        );
        Ok(())
    }

    #[test]
    fn equip_layout_rejects_invalid_selectors_and_hell_table_at_apply(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let plain = synthetic_save_with_fb0387e4()?;
        let ranges = tag_ranges(&plain)?;
        let mut positions = std::array::from_fn(|_| None);
        positions[10] = Some(make_ref(&plain, LocalBank::ScrollMain, 2)?);
        let (frozen, _) = prepare_fixture_equip(
            &plain,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: crate::sha256_hex(&plain),
                equipment_positions: positions,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        for (offset, value) in [
            (ranges[&0xde252889].start, 2),
            (ranges[&0x74a03954].start, u32::MAX),
            (ranges[&0xbad30588].start, 0x16ff),
            (ranges[&0xbad30588].start - 8, 0x1234_5678),
        ] {
            let mut damaged = plain.clone();
            u32_at(&mut damaged, offset, value);
            patch_user_checksum(&mut damaged)?;
            let mut replay = frozen.clone();
            replay.expected_plaintext_sha256 = crate::sha256_hex(&damaged);
            assert_eq!(validate_equip_layout(&damaged), Err(WriteError::Layout));
            assert_eq!(
                apply_loadout_equip(&damaged, &replay),
                Err(WriteError::Layout)
            );
        }
        Ok(())
    }

    #[test]
    fn loadout_equip_commits_atomically_via_save_transaction_host(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let plain = synthetic_save_with_fb0387e4()?;
        let mut positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        positions[0] = Some(make_ref(&plain, LocalBank::Held, 0)?);
        positions[10] = Some(make_ref(&plain, LocalBank::ScrollMain, 2)?);
        let (plan_data, preview) = prepare_fixture_equip(
            &plain,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: crate::sha256_hex(&plain),
                equipment_positions: positions,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        assert_eq!(preview.equipment_changed, 1);
        assert_eq!(preview.scrolls_changed, 1);
        let expected_out = plan_data.expected_output_plaintext_sha256.clone();

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("nioh3-loadout-equip-tx-{unique}"));
        let save_path = root.join("123456/SAVEDATA00/SAVEDATA.BIN");
        std::fs::create_dir_all(save_path.parent().ok_or("parent")?)?;
        let before_enc = crate::crypto::encrypt_container(&plain)?;
        std::fs::write(&save_path, &before_enc)?;
        let source_sha = crate::sha256_hex(&before_enc);

        let host = crate::SaveTransactionHost::with_faults(
            &root.join("state"),
            crate::transaction::TransactionFaults::default(),
        );
        let mut draft = plan_data.clone();
        draft.expected_output_plaintext_sha256.clear();
        let transform = crate::SaveTransformHost::register(&save_path)?;
        assert!(matches!(
            transform.apply_loadout_equip(&draft),
            Err(crate::SaveReadError::LoadoutWrite(WriteError::Stale))
        ));
        assert!(matches!(
            host.plan_loadout_equip(&save_path, &source_sha, draft.clone()),
            Err(crate::SaveReadError::LoadoutWrite(WriteError::Stale))
        ));
        let plan = host.plan_loadout_equip(&save_path, &source_sha, plan_data)?;
        let mut unfrozen = plan.clone();
        unfrozen.product = Some(crate::ProductPlanData::LoadoutActiveEquip { plan: draft });
        assert!(matches!(
            host.commit(&unfrozen),
            Err(crate::SaveReadError::LoadoutWrite(WriteError::Stale))
        ));
        assert!(host.store_plan(&plan).is_err());
        assert!(serde_json::from_slice::<crate::SavePlan>(&serde_json::to_vec(&plan)?).is_err());
        assert!(!host.backup_root().exists());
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
        let view =
            inspect(after_dec.as_bytes(), SourceSelection::Active).map_err(WriteError::from)?;
        assert_eq!(view.coverage, Coverage::Complete);
        assert_eq!(view.equipment[0][0], 0);
        assert_eq!(view.equipment[0][15], 2);
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn loadout_equip_real_tester_saves_roundtrip_when_present(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let Some(dir) =
            std::env::var_os("NIOH3_TEST_DECRYPTED_SAVES_DIR").map(std::path::PathBuf::from)
        else {
            return Ok(());
        };
        let mut executed = 0usize;
        for name in ["set1_SAVEDATA.dec", "set2_SAVEDATA.dec"] {
            let path = dir.join(name);
            if !path.is_file() {
                continue;
            }
            let plain = std::fs::read(&path)?;
            let before = inspect(&plain, SourceSelection::Active).map_err(WriteError::from)?;
            assert_eq!(before.coverage, Coverage::Complete);
            // Build current active 22 positions, then unequip Samurai Scroll (pos 10)
            // and verify strict byte-diff containment, checksum, and round-trip inspect().
            let mut positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] =
                Default::default();
            for pos in 0..EQUIP_POSITIONS_COUNT {
                let code = CODES[pos % 11] as usize;
                let idx = before.equipment[pos / 11][code];
                if idx == EMPTY {
                    continue;
                }
                let bank = if Role::at(pos) == Role::Scroll {
                    LocalBank::ScrollMain
                } else {
                    LocalBank::Held
                };
                positions[pos] = Some(make_ref(&plain, bank, idx as usize)?);
            }
            // Clear Samurai scroll (pos 10) if occupied, else Ninja scroll (pos 21).
            if positions[10].is_some() {
                positions[10] = None;
            } else {
                positions[21] = None;
            }
            let (frozen, preview) = prepare_fixture_equip(
                &plain,
                LoadoutEquipWritePlan {
                    authorization: None,
                    cores: CoreDirective::Preserve,
                    expected_plaintext_sha256: crate::sha256_hex(&plain),
                    equipment_positions: positions,
                    hell_skill_bindings: BTreeMap::new(),
                    expected_output_plaintext_sha256: String::new(),
                },
            )?;
            assert_eq!(preview.scrolls_changed, 1);
            assert_eq!(preview.equipment_changed, 0);
            assert_eq!(preview.hell_bindings_updated, 0);
            assert!(preview.soul_cores_untouched);
            let applied = apply_loadout_equip(&plain, &frozen)?;
            let after =
                inspect(&applied.plaintext, SourceSelection::Active).map_err(WriteError::from)?;
            assert_eq!(after.coverage, Coverage::Complete);
            assert_eq!(after.cores, before.cores);
            executed += 1;
        }
        eprintln!("loadout decrypted-save round trips executed={executed}");
        assert!(
            executed > 0,
            "NIOH3_TEST_DECRYPTED_SAVES_DIR contains no supported fixtures"
        );
        Ok(())
    }
}
