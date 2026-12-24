//! PC 3.0.2.0 character tags. Walk immediate siblings only, never scan payloads.
use crate::UserLayout;
use nioh3_domain::loadout::*;
use std::collections::{BTreeMap, BTreeSet};
type Result<T> = std::result::Result<T, Error>;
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
    // The active benefit identifiers have different semantics from copied clan cells.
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
}
