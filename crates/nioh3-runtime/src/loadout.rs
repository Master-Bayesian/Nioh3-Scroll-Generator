//! No native calls. Read the two inventory projections, player and shrine under
//! one process identity, then compare an independent second observation.
use crate::{
    character::locate_roots,
    error::RuntimeError,
    inventory::{InventoryMemory, InventoryProcess},
    pc30001::Container,
    player_build::PlayerBuild,
};
use nioh3_domain::loadout::*;
use sha2::{Digest, Sha256};
type Result<T> = std::result::Result<T, RuntimeError>;
fn stale() -> RuntimeError {
    RuntimeError::InventoryChain {
        detail: "LOADOUT_STALE".into(),
    }
}
fn read(m: &dyn InventoryMemory, base: u64, offset: u64, n: usize) -> Result<Vec<u8>> {
    let address = base.checked_add(offset).ok_or_else(stale)?;
    if base == 0 || address.checked_add(n as u64).is_none() {
        return Err(stale());
    }
    let v = m.read(address, n)?;
    if v.len() != n {
        return Err(stale());
    }
    Ok(v)
}
fn ptr(m: &dyn InventoryMemory, base: u64, off: u64) -> Result<u64> {
    Ok(u64::from_le_bytes(
        read(m, base, off, 8)?.try_into().map_err(|_| stale())?,
    ))
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn observe(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    process: InventoryProcess,
    selection: SourceSelection,
) -> Result<(ReadOnlySnapshot, String, Option<Vec<u8>>)> {
    let base = m.module_base();
    let shrine_slot_rva = build.shrine_slot_rva().ok_or_else(stale)?;
    let level_offset = build.player_level_offset().ok_or_else(stale)?;
    if base.checked_add(build.wrapper_rva() + 8).is_none()
        || m.process() != process
        || m.recheck_creation_filetime()? != process.creation_filetime
    {
        return Err(stale());
    }
    let roots = locate_roots(m, build.character_layout())?;
    let l_slot = ptr(m, base, shrine_slot_rva)?;
    let shrine = ptr(m, l_slot, 0)?;
    let owner_slot = ptr(m, base, build.wrapper_rva())?;
    if ptr(m, owner_slot, 0)? != roots.player || shrine == 0 {
        return Err(stale());
    }
    let mut digest = Sha256::new();
    for v in [
        base,
        roots.player,
        roots.data,
        owner_slot,
        l_slot,
        shrine,
        u64::from(process.pid),
        process.creation_filetime,
    ] {
        digest.update(v.to_le_bytes())
    }
    let mut inventory = Vec::new();
    let mut coverage = Coverage::Complete;
    for (kind, location) in [
        (Container::Equipment, Bank::Held),
        (Container::ScrollMain, Bank::ScrollMain),
        (Container::Storehouse, Bank::Storage),
    ] {
        let (offset, width, count) = kind.layout();
        let bytes = width * count;
        if ptr(m, roots.data, offset + bytes as u64)? != count as u64 {
            if location == Bank::Storage {
                coverage = Coverage::Partial;
                continue;
            }
            return Err(stale());
        }
        let b = read(m, roots.data, offset, bytes)?;
        digest.update(&b);
        inventory.extend(bank(&b, location).map_err(|_| stale())?);
    }
    let indices = read(m, roots.data, 0x23b62c, 4 + 136 + 40)?;
    let level = read(m, roots.player, level_offset, 4)?;
    let attrs = read(m, roots.player, 0x94, 28)?;
    let spirits = read(m, roots.player, 0x100, 8)?;
    for v in [&indices, &level, &attrs, &spirits] {
        digest.update(v)
    }
    let mut headers = Vec::with_capacity(20);
    let mut selected = None;
    let mut raw = None;
    for i in 0..20 {
        let off = 0x3ba70 + (i * STRIDE) as u64;
        let mut b = vec![0; STRIDE];
        for (start, len) in [(0, 1), (0x2ee8, 74), (0x4dc0, 4)] {
            let part = read(m, shrine, off + start as u64, len)?;
            digest.update(&part);
            b[start..start + len].copy_from_slice(&part);
        }
        let h = header(&b).map_err(|_| stale())?;
        if matches!(selection,SourceSelection::Preset(index) if index.get()==i) {
            let slot = read(m, shrine, off, STRIDE)?;
            if header(&slot).map_err(|_| stale())? != h {
                return Err(stale());
            }
            selected = Some(preset(&slot).map_err(|_| stale())?);
            raw = Some(slot);
        }
        headers.push(h);
    }
    // The native shortcut map and skill trees are not contiguous save arrays.
    let active = Detail {
        level: word(&level, 0),
        attributes: std::array::from_fn(|i| word(&attrs, i * 4)),
        guardians: [word(&spirits, 0), word(&spirits, 4)],
        incomplete: true,
        ..Default::default()
    };
    let mut view = ReadOnlySnapshot {
        headers,
        inventory,
        coverage,
        active,
        selected,
        current_style: word(&indices, 0),
        equipment: std::array::from_fn(|i| {
            std::array::from_fn(|j| word(&indices, 4 + i * 68 + j * 4))
        }),
        cores: std::array::from_fn(|i| word(&indices, 140 + i * 4)),
    };
    view.resolve_active().map_err(|_| stale())?;
    if locate_roots(m, build.character_layout())? != roots
        || ptr(m, base, shrine_slot_rva)? != l_slot
        || ptr(m, l_slot, 0)? != shrine
        || ptr(m, base, build.wrapper_rva())? != owner_slot
        || ptr(m, owner_slot, 0)? != roots.player
        || m.process() != process
        || m.recheck_creation_filetime()? != process.creation_filetime
    {
        return Err(stale());
    }
    Ok((view, format!("{:x}", digest.finalize()), raw))
}
pub fn capture(
    m: &dyn InventoryMemory,
    version: &str,
    hash: &str,
    process: InventoryProcess,
    selection: SourceSelection,
) -> Result<(ReadOnlySnapshot, String)> {
    let Some(build) = PlayerBuild::verified(version, hash).filter(|b| b.is_pc3()) else {
        return Err(stale());
    };
    if process.pid == 0 || process.creation_filetime == 0 {
        return Err(stale());
    }
    let a = observe(m, build, process, selection)?;
    if observe(m, build, process, selection)? != a {
        return Err(stale());
    }
    Ok((a.0, a.1))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pc30001::*;
    use std::cell::Cell;
    struct Memory(Cell<bool>, bool);
    impl InventoryMemory for Memory {
        fn module_base(&self) -> u64 {
            0x10000000
        }
        fn process(&self) -> InventoryProcess {
            InventoryProcess {
                pid: 2,
                creation_filetime: 3,
            }
        }
        fn recheck_creation_filetime(&self) -> Result<u64> {
            Ok(3)
        }
        fn read(&self, a: u64, n: usize) -> Result<Vec<u8>> {
            let base = self.module_base();
            for (address, value) in [
                (base + V30002_PLAYER, 0x20000000),
                (base + V30002_MANAGER, 0x30000000),
                (0x30000000, 0x40000000),
                (0x20000000, base + V30002_PLAYER_VTABLE),
                (base + 0x4eb50d0, 0x50000000),
                (0x50000000, 0x20000000),
                (base + 0x4eb4d20, 0x60000000),
                (0x60000000, 0x70000000),
            ] {
                if address == a {
                    return Ok(value.to_le_bytes().to_vec());
                }
            }
            for c in [
                Container::Equipment,
                Container::ScrollMain,
                Container::Storehouse,
            ] {
                let (off, s, count) = c.layout();
                if a == 0x40000000 + off + (s * count) as u64 {
                    return Ok((count as u64).to_le_bytes().to_vec());
                }
            }
            let mut out = vec![0; n];
            let last = 0x70000000 + 0x3ba70 + 19 * STRIDE as u64;
            if a == last {
                out[0] = 1;
                if n == STRIDE {
                    out[0x4dc0] = 21;
                }
            } else if a == last + 0x4dc0 {
                out[0] = 21;
            }
            if a == 0x4023b62c {
                out[4..].fill(255)
            }
            if a == 0x20006a50 && self.1 && self.0.replace(true) {
                out[0] = 1
            }
            Ok(out)
        }
    }
    #[test]
    fn loadout_last_preset_and_snapshot_binding() -> Result<()> {
        let m = Memory(Cell::new(false), false);
        let run = |selection| capture(&m, BUILD, V30002_SHA256, m.process(), selection);
        let (index, snapshot) = run(SourceSelection::Active)?;
        assert_eq!(index.headers.len(), 20);
        assert!(index.headers[19].occupied);
        let (detail, token) = run(SourceSelection::Preset(
            PresetIndex::new(19).ok_or_else(stale)?,
        ))?;
        assert_eq!(token, snapshot);
        assert_eq!(detail.selected.ok_or_else(stale)?.level, 21);
        assert!(run(SourceSelection::Preset(
            PresetIndex::new(18).ok_or_else(stale)?
        ))
        .is_err());
        Ok(())
    }
    #[test]
    fn loadout_torn_or_reused_process() {
        let m = Memory(Cell::new(false), false);
        let run = |m: &Memory, p| capture(m, BUILD, V30002_SHA256, p, SourceSelection::Active);
        assert!(run(&m, m.process()).is_ok());
        assert!(run(&Memory(Cell::new(false), true), m.process()).is_err());
        assert!(run(
            &m,
            InventoryProcess {
                pid: 2,
                creation_filetime: 4
            }
        )
        .is_err());
        assert!(capture(&m, BUILD, "bad", m.process(), SourceSelection::Active).is_err());
    }
}
