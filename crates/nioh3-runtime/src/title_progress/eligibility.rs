//! Passive lookup only. Native getters can insert a defeat row.
use super::*;
type Result<T> = std::result::Result<T, RuntimeError>;
struct Table {
    store: u64,
    slots: Vec<(u32, u32)>,
    empty: u32,
    count: u32,
    start: u64,
    header: Vec<Guard>,
}
fn lookup_size(start: u64, end: u64) -> Result<usize> {
    end.checked_sub(start)
        .filter(|n| (8..=65536 * 8).contains(n) && n.is_multiple_of(8))
        .map(|n| n as usize)
        .ok_or_else(|| invalid("Invalid lookup size"))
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
        let size = lookup_size(start, end)?;
        let mut keys = BTreeSet::new();
        let mut slots = Vec::new();
        for b in read_bytes(m, start, size)?.as_chunks::<8>().0 {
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
            start,
            header: vec![
                Guard::Qword(slot, handle),
                Guard::Qword(handle, store),
                Guard::Dword(store + 4, count),
                Guard::Qword(handle + 0x20, desc),
                Guard::Dword(desc + 4, empty),
                Guard::Qword(desc + 8, start),
                Guard::Qword(desc + 16, end),
            ],
        })
    }
    fn probe(&self, k: u32, mut record: impl FnMut(Guard)) -> Option<u32> {
        let x = k.wrapping_mul(9) & 0x7fffffff;
        let y = x ^ (x >> 11);
        let h = (y << 15).wrapping_add(y).wrapping_add(k >> 16) & 0x7fffffff;
        for j in 0..self.slots.len() {
            let slot = (h as usize + j) % self.slots.len();
            let (id, i) = self.slots[slot];
            record(Guard::Qword(
                self.start + slot as u64 * 8,
                u64::from(id) | (u64::from(i) << 32),
            ));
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
        self.probe(k, |_| {})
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
    checks: &mut Vec<Guard>,
) -> Result<(u32, u8, bool)> {
    let i = t
        .probe(k, |g| checks.push(g))
        .ok_or_else(|| invalid("Unresolved flag"))?;
    if i >= 1024 {
        return Err(invalid("Invalid feature flag index"));
    }
    let at = state + 0x2f0 + bank * 0x400 + u64::from(i);
    let raw = byte(m, at)?;
    checks.push(Guard::Byte(at, raw));
    let value = if raw == 255 {
        let default = t.store + 8 + 40 * u64::from(i) + 12;
        let value = byte(m, default)?;
        checks.push(Guard::Byte(default, value));
        value
    } else {
        raw
    };
    if value > 1 {
        return Err(invalid("Unknown feature flag value"));
    }
    Ok((i, raw, value == 1))
}

pub(super) fn permits(
    mask: u32,
    flag83: bool,
    flag124: bool,
    excluded: bool,
    features: u64,
) -> bool {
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
    pub checks: Vec<Guard>,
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
    let mut checks = vec![
        Guard::Qword(base + layout.playthrough_selector_rva, g),
        Guard::Qword(g + 8, s),
        Guard::Dword(s + 0x28, selector),
    ];
    // Exact native selector_gate (0x581a0c -> 0x1ba7ee6 -> 0x5878b8):
    // selector == 0 -> allowed; selector != 0 looks up [manager + 0x00] (stride 0x198);
    // NULL -> allowed; Some(idx) -> blocked iff (u32[row + 0x40] >> 2) & 1 != 0.
    let mode_evidence: Value = if selector == 0 {
        json!(null)
    } else {
        let modes = Table::read(m, p)?;
        // The native probe compares the key before it tests for an empty slot.
        // A reserved marker cannot establish a trustworthy hit or miss.
        if selector == modes.empty {
            return Err(invalid("Ambiguous mode selector"));
        }
        checks.extend_from_slice(&modes.header);
        match modes.probe(selector, |g| checks.push(g)) {
            None => json!([modes.store, null, null]),
            Some(idx) => {
                let at = modes.store + 8 + u64::from(idx) * 0x198 + 0x40;
                let flags = read_word(m, at)?;
                checks.push(Guard::Dword(at, flags));
                if (flags >> 2) & 1 != 0 {
                    return Err(invalid("Mode table blocks title acquisition"));
                }
                json!([modes.store, idx, flags])
            }
        }
    };
    let scene_root = read_ptr(m, base + layout.scene_ptr_rva)?;
    let scene = read_ptr(m, scene_root)?;
    let scene_state = read_u16(&read_bytes(m, scene + 16, 2)?, 0)?;
    if byte(m, scene + 0x101af4)? != 0 || scene_state == 1 {
        return Err(invalid("Scene blocks title acquisition"));
    }
    checks.extend([
        Guard::Qword(base + layout.scene_ptr_rva, scene_root),
        Guard::Qword(scene_root, scene),
        Guard::Byte(scene + 0x101af4, 0),
        Guard::Word(scene + 16, scene_state),
    ]);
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
    checks.extend([Guard::Byte(g, source), Guard::Dword(g + 4, raw)]);
    if source == 6 {
        checks.push(Guard::Byte(s + 0x10, kind));
    }
    if raw == 0 {
        checks.push(Guard::Dword(s + 0x24, mode));
    }
    for table in [&titles, &conditions, &categories, &flags] {
        checks.extend_from_slice(&table.header);
    }
    let a = flag(m, &flags, s, bank, 0x83, &mut checks)?;
    if !a.2 {
        return Err(invalid("Title progression flag is disabled"));
    }
    let b = flag(m, &flags, s, bank, 0x124, &mut checks)?;
    let system = read_ptr(m, base + layout.mode_ptr_rva)?;
    let switches = read_bytes(m, system + 0x3c, 5)?;
    let special_root = read_ptr(m, base + layout.special_ptr_rva)?;
    let special = read_word(m, special_root + 8)?;
    let excluded = switches[1..].iter().any(|&x| x != 0) || special == 1;
    let entitlement = read_ptr(m, base + layout.entitlement_rva)?;
    let bits = read_qword(m, entitlement + 8)?;
    checks.extend([
        Guard::Qword(base + layout.mode_ptr_rva, system),
        Guard::Dword(system + 0x3c, read_u32(&switches, 0)?),
        Guard::Byte(system + 0x40, switches[4]),
        Guard::Qword(base + layout.special_ptr_rva, special_root),
        Guard::Dword(special_root + 8, special),
        Guard::Qword(base + layout.entitlement_rva, entitlement),
        Guard::Qword(entitlement + 8, bits),
    ]);
    if checks.len() > MAX_DISPATCH_GUARDS {
        return Err(invalid("Unbounded world lookup"));
    }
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
    Ok(Gates {
        allowed,
        evidence,
        checks,
    })
}

pub(super) fn order(
    m: &dyn InventoryMemory,
    rows: &[&Title],
    build: PlayerBuild,
) -> Result<Vec<u32>> {
    ordered(m, rows, build, |_| {})
}

// Only the inserting route consumes extra guard budget for the exact
// evaluator path and the category that may receive the award.
pub(super) fn insertion_order(
    m: &dyn InventoryMemory,
    rows: &[&Title],
    build: PlayerBuild,
    snapshot: &Snapshot,
    prestige: &crate::prestige::Snapshot,
    checks: &mut Vec<Guard>,
) -> Result<Vec<u32>> {
    let row = rows
        .first()
        .ok_or_else(|| invalid("Missing defeat group"))?;
    let category = prestige
        .categories
        .iter()
        .find(|c| c.id == row.category_id)
        .ok_or_else(|| invalid("Unknown defeat category"))?;
    let node = category
        .node
        .ok_or_else(|| invalid("Missing defeat category"))?;
    let at = snapshot.owner + build.prestige_maps().0;
    let map = TitleMap::read(m, at, 9)?;
    checks.extend(map.header(at));
    map.lookup_path(m, category.id, node, checks)?;
    for (address, value) in [
        (node + 0x14, category.rank),
        (node + 0x18, category.fame),
        (node + 0x1c, category.earned),
    ] {
        if read_word(m, address)? != value {
            return Err(invalid("Changed defeat category"));
        }
        checks.push(Guard::Dword(address, value));
    }
    ordered(m, rows, build, |g| checks.push(g))
}

fn ordered(
    m: &dyn InventoryMemory,
    rows: &[&Title],
    build: PlayerBuild,
    mut record: impl FnMut(Guard),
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
    record(Guard::Qword(slot, head));
    record(Guard::Byte(head + 0x19, 1));
    record(Guard::Qword(head + 8, at));
    let mut seen = BTreeSet::new();
    let (mut low, mut high) = (i64::MIN, i64::MAX);
    let key = i64::from(first.key);
    // Native lower_bound retains equality but still reads the left subtree.
    // Only the original sentinel terminates the walk. Never trust a vector
    // until the entire path (including the suffix after equality) is valid.
    let mut candidate = None;
    while at != head {
        if seen.len() >= 64 || !seen.insert(at) || byte(m, at + 0x19)? != 0 {
            return Err(invalid("Invalid evaluator tree path"));
        }
        let value = match first.kind {
            0 | 1 => i64::from(read_u16(&read_bytes(m, at + 32, 2)?, 0)?),
            2 => i64::from(read_word(m, at + 32)? as i32),
            _ => return Err(invalid("Unknown counter")),
        };
        record(Guard::Byte(at + 0x19, 0));
        record(if first.kind == 2 {
            Guard::Dword(at + 32, value as u32)
        } else {
            Guard::Word(at + 32, value as u16)
        });
        if value <= low || value >= high {
            return Err(invalid("Invalid evaluator tree ordering"));
        }
        let link = if key <= value {
            if key == value {
                candidate = Some(at);
            }
            high = value;
            at
        } else {
            low = value;
            at + 16
        };
        at = read_ptr(m, link)?;
        record(Guard::Qword(link, at));
    }
    let node = candidate.ok_or_else(|| invalid("Missing evaluator group"))?;
    let start = read_ptr(m, node + 40)?;
    let end = read_qword(m, node + 48)?;
    if !(1..=4).contains(&rows.len()) || end != start + 4 * rows.len() as u64 {
        return Err(invalid("Invalid evaluator vector size"));
    }
    record(Guard::Qword(node + 40, start));
    record(Guard::Qword(node + 48, end));
    let ids = (0..rows.len())
        .map(|i| read_word(m, start + i as u64 * 4))
        .collect::<Result<Vec<_>>>()?;
    if !rows.iter().all(|r| ids.contains(&r.id)) {
        return Err(invalid("Unverified evaluator group"));
    }
    for (i, &id) in ids.iter().enumerate() {
        record(Guard::Dword(start + 4 * i as u64, id));
    }
    Ok(ids)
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
            start: 0x10000,
            header: Vec::new(),
        };
        assert_eq!(table.index(9).ok(), Some(2));
        assert!(table.index(10).is_err());
    }

    #[test]
    fn lookup_checks_canonical_endpoints_and_exact_slot_lengths() {
        use std::cell::RefCell;

        struct UnalignedMemory {
            end: u64,
            reads: RefCell<Vec<(u64, usize)>>,
        }
        impl InventoryMemory for UnalignedMemory {
            fn module_base(&self) -> u64 {
                0x10000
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
                self.reads.borrow_mut().push((addr, len));
                let value: u64 = match (addr, len) {
                    (0x10100, 8) => 0x10200,
                    (0x10200, 8) => 0x10300,
                    (0x10304, 4) => 1,
                    (0x10220, 8) => 0x10400,
                    (0x10404, 4) => 0,
                    (0x10408, 8) => 0x10500,
                    (0x10410, 8) => self.end,
                    (0x10500, 8) if self.end == 0x10508 => 9,
                    _ => unreachable!("unexpected lookup read at {addr:#x} of {len} bytes"),
                };
                Ok(value.to_le_bytes()[..len].to_vec())
            }
        }
        for (end, expected) in [
            (0x10508, None),
            (0x10509, Some("title progress invalid pointer")),
            (0x104f8, Some("Invalid lookup size")),
            (0x10500, Some("Invalid lookup size")),
            (0x10500 + 65537 * 8, Some("Invalid lookup size")),
        ] {
            let m = UnalignedMemory {
                end,
                reads: RefCell::default(),
            };
            let mut reads = vec![
                (0x10100, 8),
                (0x10200, 8),
                (0x10304, 4),
                (0x10220, 8),
                (0x10404, 4),
                (0x10408, 8),
                (0x10410, 8),
            ];
            let table = Table::read(&m, 0x10100);
            if let Some(reason) = expected {
                assert!(
                    matches!(table, Err(RuntimeError::NativeDispatch { detail }) if detail == reason)
                );
            } else {
                assert_eq!(table.and_then(|t| t.index(9)).ok(), Some(0));
                reads.push((0x10500, 8));
            }
            assert_eq!(m.reads.into_inner(), reads);
        }
        // Aligned pointers cannot exercise the independent divisibility check.
        assert!(matches!(lookup_size(0x10500, 0x10509),
            Err(RuntimeError::NativeDispatch { detail }) if detail == "Invalid lookup size"));
    }
}
