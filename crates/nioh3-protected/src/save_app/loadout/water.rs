//! Read-only projection for one active Studio save. Indices only live for this response.
use super::*;

fn eligible(item: &[u8; 416], b: &[u8], stats: &[u32; 7], price: u16) -> bool {
    let base = 0x18c + usize::from(b[0x30] >= 5 && long(item, 0x60) != 0x2d32);
    let remodels = b[0x31..0x33].iter().filter(|&&v| v == 1).count();
    let fee = if b[0x30] >= 3 {
        remodels as u32 * u32::from(price) / 2
    } else {
        0
    };
    stats.iter().enumerate().all(|(i, &value)| {
        let min = u32::from(item[base + 2 * i]);
        min == 0 || value >= min + fee
    })
}

fn enabled(magic: u32, slot_min: u32, line_min: u16, yin: bool, flags: u8) -> bool {
    magic >= slot_min && magic >= u32::from(line_min) && (!yin || flags & 0x20 != 0)
}

pub(super) fn project(s: &ReadOnlySnapshot, r: &Resources, plain: &[u8]) -> Result<Value> {
    if s.active.incomplete || !s.coverage.active_links_verified() {
        return Err(unsupported());
    }
    let ranges = tag_ranges(plain).map_err(|_| unsupported())?;
    let stage = ranges
        .get(&0xa6c2d359)
        .and_then(|range| plain.get(range.clone()));
    let ceiling = match stage {
        Some([2]) => 15,
        Some([3]) => 30,
        Some([4]) => 100,
        Some([5]) => 120,
        Some([_]) => 5,
        _ => return Err(unsupported()),
    };
    let dual = long(r.item(0x4167).map_err(|_| unsupported())?, 0x58);
    let mut held = 0;
    let mut scrolls = 0;
    let mut rows = Vec::new();
    let mut index = BTreeMap::new();
    let active = &s.active.positions;
    let magic = s.active.attributes[6];
    for row in &s.inventory {
        let scroll = match row.bank {
            Bank::Storage => continue,
            Bank::Held => {
                held += 1;
                false
            }
            Bank::ScrollMain => {
                scrolls += 1;
                true
            }
        };
        let p = &row.payload;
        let serial = p.identity().0;
        if p.key() == 0 || !s.owns_unique_identity(serial) {
            continue;
        }
        let fits = |i| {
            scroll == matches!(i, 10 | 21)
                && p.preset_eligible(ItemRole::at(i))
                && r.item_fits_slot_and_style(p.id(), i)
        };
        let Some(first) = (0..30).find(|&i| fits(i)) else {
            continue;
        };
        let item = r.item(p.id()).map_err(|_| unsupported())?;
        let yin_slot =
            (24..30).find(|&i| active[i].as_ref().is_some_and(|x| x.identity().0 == serial));
        let mut mask = 0u16;
        for (bit, slot) in (0..11).chain(22..24).enumerate() {
            if !fits(slot) || (slot == 1 && long(item, 0x58) != dual) || yin_slot.is_some() {
                continue;
            }
            if (3..=9).contains(&slot) {
                let plus = usize::from(word(&p.0, 10)).min(ceiling);
                let price = r.prices.rows().get(plus).ok_or_else(unsupported)?;
                if !eligible(item, &p.0, &s.active.attributes, word(price, 0x62)) {
                    continue;
                }
            }
            mask |= 1 << bit;
        }
        let role = ItemRole::at(first);
        let data = recipe(p, role)?;
        let fields = &data["fields"];
        let mut lines = Vec::new();
        let core = if role == ItemRole::SoulCore {
            let key = word(item, 384);
            Some(
                r.subtype
                    .rows()
                    .iter()
                    .find(|row| word(*row, 12) == key)
                    .ok_or_else(unsupported)?,
            )
        } else {
            None
        };
        let slot_min = match yin_slot {
            Some(j) => r
                .soul_core_magic_threshold(j - 22)
                .ok_or_else(unsupported)?,
            None => 0,
        };
        for (i, line) in data["effects"]
            .as_array()
            .ok_or_else(unsupported)?
            .iter()
            .enumerate()
        {
            if line.is_null() || (scroll && line["group"] == 0) {
                continue;
            }
            if let Some(sub) = core {
                let min = if i < 2 { word(sub, 76 + 2 * i) } else { 0 };
                if !enabled(magic, slot_min, min, yin_slot.is_some(), p.0[0x42 + 24 * i]) {
                    continue;
                }
            }
            let id = line["effect_id"]
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(unsupported)?;
            let Ok(effect) = r.effect(id) else { continue };
            lines.push(json!({"id":id, "group":word(effect,2), "value":line["value"]}));
        }
        index.insert(serial, (rows.len(), p));
        rows.push(json!({
            "item":p.id(), "level":fields["level"], "mask":mask, "lines":lines,
            "plus":fields["plus"].as_u64().unwrap_or(0), "enhanced":fields["set_bonus_plus"] == true
        }));
    }
    let mut current = [None; 30];
    for (pos, opt) in active.iter().enumerate() {
        if let Some(p) = opt {
            let &(id, original) = index.get(&p.identity().0).ok_or_else(unsupported)?;
            if p != original || !r.item_fits_slot_and_style(p.id(), pos) {
                return Err(unsupported());
            }
            current[pos] = Some(id);
        }
    }
    let mut projection = json!({"held":held,"scrolls":scrolls,"current":current,"rows":rows});
    attach_search(&mut projection)?;
    Ok(projection)
}

fn attach_search(projection: &mut Value) -> Result<()> {
    use nioh3_water::Error as SearchError;
    use serde::Deserialize;
    let pool = nioh3_water::Pool::deserialize(&*projection).map_err(|_| unsupported())?;
    projection["native"] = match nioh3_water::solve(&pool) {
        Ok(report) => json!({"mode":"complete","report":report}),
        Err(SearchError::Budget) => json!({"mode":"bounded"}),
        Err(SearchError::NoWeapon) => json!({"mode":"no_dual"}),
        Err(SearchError::BadProjection | SearchError::InvalidCatalog | SearchError::Incomplete) => {
            return Err(unsupported());
        }
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_terminal_outcomes_never_certify_partial_results() -> Result<()> {
        let mut data = json!({"current":vec![None::<u16>; 30], "rows":[]});
        attach_search(&mut data)?;
        assert_eq!(data["native"]["mode"], "no_dual");
        data["rows"] =
            json!([{"mask":3,"item":42,"level":181,"plus":20,"enhanced":false,"lines":[]}]);
        attach_search(&mut data)?;
        assert_eq!(data["native"]["report"]["covered"], "1");
        data["rows"][0]["lines"] = json!([{"id":0,"group":0xaf2c,"value":4_000_000u32}]);
        attach_search(&mut data)?;
        assert_eq!(data["native"], json!({"mode":"bounded"}));
        data["rows"][0]["mask"] = json!(2);
        assert!(attach_search(&mut data).is_err());
        Ok(())
    }

    #[test]
    fn yin_permission_never_bypasses_magic() {
        assert!(!enabled(40, 5, 12, true, 0));
        assert!(!enabled(11, 5, 12, true, 32));
        assert!(!enabled(15, 25, 12, true, 32));
        assert!(enabled(12, 5, 12, true, 32));
        assert!(enabled(12, 0, 12, false, 0));
        assert!(!enabled(11, 0, 12, false, 32));
    }

    #[test]
    fn remodel_only_charges_required_attributes() {
        let mut item = [0; 416];
        let mut rec = [0; 232];
        item[0x18d] = 10;
        rec[0x30..0x33].copy_from_slice(&[5, 1, 1]);
        assert!(eligible(&item, &rec, &[17, 0, 0, 0, 0, 0, 0], 7));
        assert!(!eligible(&item, &rec, &[16, 0, 0, 0, 0, 0, 0], 7));
    }
}
