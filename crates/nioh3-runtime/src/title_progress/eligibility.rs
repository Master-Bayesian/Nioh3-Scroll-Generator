//! Passive lookup only. Native getters can insert a defeat row.
use super::*;
type Result<T> = std::result::Result<T, RuntimeError>;
struct Table {
    store: u64,
    slots: Vec<(u32, u32)>,
    empty: u32,
    count: u32,
}
impl Table {
    fn read(m: &dyn InventoryMemory, slot: u64) -> Result<Self> {
        let handle = read_ptr(m, slot)?;
        let store = read_ptr(m, handle)?;
        let count = read_word(m, store + 4)?;
        let desc = read_ptr(m, handle + 0x20)?;
        let empty = read_word(m, desc + 4)?;
        let start = read_ptr(m, desc + 8)?;
        let end = read_ptr(m, desc + 16)?;
        let size = end
            .checked_sub(start)
            .filter(|n| (8..=65536 * 8).contains(n) && n % 8 == 0)
            .ok_or_else(|| invalid("Invalid lookup size"))?;
        let mut keys = BTreeSet::new();
        let mut slots = Vec::new();
        for b in read_bytes(m, start, size as usize)?.as_chunks::<8>().0 {
            let k = read_u32(b, 0)?;
            let i = read_u32(b, 4)?;
            if k != empty && (!keys.insert(k) || i >= count) {
                return Err(invalid("Ambiguous lookup"));
            }
            slots.push((k, i));
        }
        Ok(Self {
            store,
            count,
            empty,
            slots,
        })
    }
    fn index_opt(&self, k: u32) -> Option<u32> {
        let x = k.wrapping_mul(9) & 0x7fffffff;
        let y = x ^ (x >> 11);
        let h = (y << 15).wrapping_add(y).wrapping_add(k >> 16) & 0x7fffffff;
        for j in 0..self.slots.len() {
            let (id, i) = self.slots[(h as usize + j) % self.slots.len()];
            if id == self.empty {
                break;
            }
            if id == k && i < self.count {
                return Some(i);
            }
        }
        None
    }
    fn index(&self, k: u32) -> Result<u32> {
        self.index_opt(k)
            .ok_or_else(|| invalid("Unresolved lookup"))
    }
}

fn byte(m: &dyn InventoryMemory, at: u64) -> Result<u8> {
    Ok(read_bytes(m, at, 1)?[0])
}
fn flag(
    m: &dyn InventoryMemory,
    t: &Table,
    state: u64,
    bank: u64,
    k: u32,
) -> Result<(u32, u8, bool)> {
    let i = t.index(k)?;
    if i >= 1024 {
        return Err(invalid("Invalid feature flag index"));
    }
    let raw = byte(m, state + 0x2f0 + bank * 0x400 + u64::from(i))?;
    let value = if raw == 255 {
        byte(m, t.store + 8 + 40 * u64::from(i) + 12)?
    } else {
        raw
    };
    if value > 1 {
        return Err(invalid("Unknown feature flag value"));
    }
    Ok((i, raw, value == 1))
}

fn permits(mask: u32, flag83: bool, flag124: bool, excluded: bool, features: u64) -> bool {
    let eight = features & 256 != 0;
    let nine = features & 512 != 0;
    flag83
        && (mask & 0x80 != 0 || flag124)
        && (mask & 0x200 == 0 || !excluded)
        && (mask & 8 == 0 || eight)
        && (mask & 16 == 0 || nine)
        && (mask & 32 == 0 || eight || nine)
}

pub(super) struct Gates {
    pub allowed: BTreeSet<u32>,
    pub evidence: Value,
}
pub(super) fn decode(m: &dyn InventoryMemory, build: PlayerBuild) -> Result<Gates> {
    let layout = build_layout(build)?;
    let base = checked_pointer(m.module_base())?;
    let p = base + layout.expected_manager_rva;
    let titles = Table::read(m, p + TITLE_TABLE_OFFSET)?;
    let conditions = Table::read(m, p + CONDITION_TABLE_OFFSET)?;
    let categories = Table::read(m, p + 0x7f0)?;
    let flags = Table::read(m, p + 0x18)?;
    let g = read_ptr(m, base + layout.playthrough_selector_rva)?;
    let s = read_ptr(m, g + 8)?;
    let selector = read_word(m, s + 0x28)?;
    // Exact native selector_gate (0x581a0c -> 0x1ba7ee6 -> 0x5878b8):
    // selector == 0 -> allowed; selector != 0 looks up [manager + 0x00] (stride 0x198);
    // NULL -> allowed; Some(idx) -> blocked iff (u32[row + 0x40] >> 2) & 1 != 0.
    let mode_evidence: Value = if selector == 0 {
        json!(null)
    } else {
        let modes = Table::read(m, p)?;
        match modes.index_opt(selector) {
            None => json!([modes.store, null, null]),
            Some(idx) => {
                let flags = read_word(m, modes.store + 8 + u64::from(idx) * 0x198 + 0x40)?;
                if (flags >> 2) & 1 != 0 {
                    return Err(invalid("Mode table blocks title acquisition"));
                }
                json!([modes.store, idx, flags])
            }
        }
    };
    let scene = read_ptr(m, read_ptr(m, base + layout.scene_ptr_rva)?)?;
    if byte(m, scene + 0x101af4)? != 0 || read_u16(&read_bytes(m, scene + 16, 2)?, 0)? == 1 {
        return Err(invalid("Scene blocks title acquisition"));
    }
    let source = byte(m, g)?;
    let kind = if source == 6 {
        byte(m, s + 0x10)?
    } else {
        source
    };
    let raw = read_word(m, g + 4)?;
    let mode = if raw == 0 {
        read_word(m, s + 0x24)?
    } else {
        raw
    };
    let bank = if mode == 2 {
        0
    } else if (1..=5).contains(&kind) {
        u64::from(kind)
    } else {
        return Err(invalid("Unknown bank"));
    };
    let a = flag(m, &flags, s, bank, 0x83)?;
    let b = flag(m, &flags, s, bank, 0x124)?;
    let system = read_ptr(m, base + layout.mode_ptr_rva)?;
    let switches = read_bytes(m, system + 0x3c, 5)?;
    let special = read_word(m, read_ptr(m, base + layout.special_ptr_rva)? + 8)?;
    let excluded = switches[1..].iter().any(|&x| x != 0) || special == 1;
    let bits = read_qword(m, read_ptr(m, base + layout.entitlement_rva)? + 8)?;
    let features = if switches[0] == 0 { bits } else { 0 };
    let mut allowed = BTreeSet::new();
    let mut verified = Vec::new();
    let mut category_keys = BTreeMap::new();
    for (idx, def) in catalog_for_build(build)?.titles.iter().enumerate() {
        if titles.index(def.id)? as usize != idx {
            return Err(invalid("Title lookup changed"));
        }
        let at = titles.store + 8 + idx as u64 * 0x58;
        let param = read_word(m, at + 0x18)?;
        if conditions.index(param)? as usize != def.parameter_index {
            return Err(invalid("Condition lookup changed"));
        }
        let category = categories.index(def.category_id)?;
        if category_keys
            .insert(category, def.category_id)
            .is_some_and(|id| id != def.category_id)
        {
            return Err(invalid("Ambiguous category lookup"));
        }
        let mask = read_word(m, at + 0x54)?;
        verified.push((def.id, category, mask));
        if permits(mask, a.2, b.2, excluded, features) {
            allowed.insert(def.id);
        }
    }
    let evidence = json!([
        g,
        s,
        selector,
        mode_evidence,
        scene,
        system,
        titles.store,
        conditions.store,
        categories.store,
        flags.store,
        source,
        kind,
        raw,
        mode,
        bank,
        a,
        b,
        switches,
        special,
        bits,
        verified
    ]);
    Ok(Gates { allowed, evidence })
}

pub(super) fn order(
    m: &dyn InventoryMemory,
    rows: &[&Title],
    build: PlayerBuild,
) -> Result<Vec<u32>> {
    let layout = build_layout(build)?;
    let first = rows.first().ok_or_else(|| invalid("Missing group"))?;
    let tree_offset = match first.kind {
        0 => 0,
        1 => 0x10,
        2 => 0x20,
        _ => return Err(invalid("Unknown counter")),
    };
    let slot = checked_pointer(m.module_base())? + layout.expected_eval_owner_rva + tree_offset;
    let head = read_ptr(m, slot)?;
    if byte(m, head + 0x19)? != 1 {
        return Err(invalid("Missing index sentinel"));
    }
    let mut at = read_ptr(m, head + 8)?;
    let mut seen = BTreeSet::new();
    let (mut low, mut high) = (i64::MIN, i64::MAX);
    let key = i64::from(first.key);
    while at != head && seen.len() < 64 && seen.insert(at) {
        if byte(m, at + 0x19)? != 0 {
            break;
        }
        let value = match first.kind {
            0 | 1 => i64::from(read_u16(&read_bytes(m, at + 32, 2)?, 0)?),
            2 => i64::from(read_word(m, at + 32)? as i32),
            _ => return Err(invalid("Unknown counter")),
        };
        if value <= low || value >= high {
            break;
        }
        if value == key {
            let start = read_ptr(m, at + 40)?;
            let end = read_qword(m, at + 48)?;
            if !(1..=4).contains(&rows.len()) || end != start + 4 * rows.len() as u64 {
                break;
            }
            let ids = (0..rows.len())
                .map(|i| read_word(m, start + i as u64 * 4))
                .collect::<Result<Vec<_>>>()?;
            if rows.iter().all(|r| ids.contains(&r.id)) {
                return Ok(ids);
            }
            break;
        } else if key < value {
            high = value;
            at = read_ptr(m, at)?
        } else {
            low = value;
            at = read_ptr(m, at + 16)?
        }
    }
    Err(invalid("Unverified evaluator group"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_and_lookup() {
        for mask in [0, 8, 16, 32, 128, 512] {
            assert!(!permits(mask, false, true, false, 768));
            assert_eq!(permits(mask, true, false, false, 768), mask == 128);
            assert_eq!(permits(mask, true, true, true, 768), mask != 512);
            assert_eq!(permits(mask, true, true, false, 0), mask & 56 == 0);
        }
        assert!(permits(32, true, true, false, 512));
        assert!(!permits(8, true, true, false, 512));
        let table = Table {
            store: 0,
            count: 3,
            empty: 0,
            slots: vec![(9, 2), (11, 1)],
        };
        assert_eq!(table.index(9).ok(), Some(2));
        assert!(table.index(10).is_err());

        // Unaligned lookup table byte size must fail closed instead of dropping trailing bytes.
        struct UnalignedMemory;
        impl InventoryMemory for UnalignedMemory {
            fn module_base(&self) -> u64 {
                0
            }
            fn process(&self) -> crate::inventory::InventoryProcess {
                crate::inventory::InventoryProcess {
                    pid: 1,
                    creation_filetime: 1,
                }
            }
            fn recheck_creation_filetime(&self) -> Result<u64> {
                Ok(1)
            }
            fn read(&self, addr: u64, len: usize) -> Result<Vec<u8>> {
                let mut buf = vec![0u8; len];
                match (addr, len) {
                    (0x100, 8) => buf.copy_from_slice(&0x200u64.to_le_bytes()),
                    (0x200, 8) => buf.copy_from_slice(&0x300u64.to_le_bytes()),
                    (0x304, 4) => buf.copy_from_slice(&1u32.to_le_bytes()),
                    (0x220, 8) => buf.copy_from_slice(&0x400u64.to_le_bytes()),
                    (0x404, 4) => buf.copy_from_slice(&0u32.to_le_bytes()),
                    (0x408, 8) => buf.copy_from_slice(&0x500u64.to_le_bytes()),
                    (0x410, 8) => buf.copy_from_slice(&0x509u64.to_le_bytes()),
                    _ => return Err(invalid("unexpected read")),
                }
                Ok(buf)
            }
        }
        assert!(Table::read(&UnalignedMemory, 0x100).is_err());
    }
}
