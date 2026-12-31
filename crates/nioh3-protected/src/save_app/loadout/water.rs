//! Read-only projection for one active Studio save. Indices only live for this response.
use super::read_scope::{Disposition, Scope};
use super::*;
use nioh3_domain::record::ScrollRecordBytes;
use std::collections::HashMap;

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

// The optimizer accepts complete fixed-width rows. An unrecognized line cannot
// change the row identity, occupancy, physical links or eligibility for a slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Omission {
    ZeroTail,
    WideId,
    UnknownId,
    ValueRange,
}
impl Omission {
    fn tag(self) -> &'static str {
        match self {
            Self::ZeroTail => "zero_tail",
            Self::WideId => "wide_id",
            Self::UnknownId => "unknown_id",
            Self::ValueRange => "value_range",
        }
    }
}

#[derive(Default)]
struct Omitted {
    count: usize,
    tails: usize,
    worn: Vec<Value>,
}
impl Omitted {
    fn observe(&mut self, reason: Omission, slots: u32, i: usize) {
        self.count += 1;
        self.tails += usize::from(reason == Omission::ZeroTail);
        if slots != 0 {
            let positions: Vec<usize> = (0..30).filter(|p| slots & (1u32 << p) != 0).collect();
            self.worn
                .push(json!({"positions":positions,"line":i+1,"reason":reason.tag()}));
        }
    }
    fn attach(self, out: &mut Value, physical: usize, excluded: usize) {
        if self.count == 0 && physical == 0 && excluded == 0 {
            return;
        }
        let mut notice = json!({"physical":physical,"excluded":excluded});
        if self.count != 0 {
            notice["ignored"] = json!({"count":self.count,"tails":self.tails,"worn":self.worn});
        }
        out["read_notice"] = notice;
    }
}

fn recognized(
    e: &nioh3_domain::record::RecordSlot,
    scroll: bool,
    lookup: impl FnOnce(u16) -> Option<u16>,
) -> std::result::Result<nioh3_water::Line, Omission> {
    // The game looks up the entire raw word, not the low half or the saved prefix.
    if !scroll && e.raw_id == 0xffff0000 && e.prefix_id() == 0 && e.value == 0 {
        return Err(Omission::ZeroTail);
    }
    let id = u16::try_from(e.raw_id).map_err(|_| Omission::WideId)?;
    let group = lookup(id).ok_or(Omission::UnknownId)?;
    let value = nioh3_water::modifier_value(group, e.value).ok_or(Omission::ValueRange)?;
    Ok(nioh3_water::Line { id, group, value })
}

pub(super) fn project(s: &ReadOnlySnapshot, r: &Resources, plain: &[u8]) -> Result<Value> {
    let scope = Scope::resolve(s).map_err(ReadIssue::error)?;
    let ranges = tag_ranges(plain).map_err(|_| ReadIssue::Stage.error())?;
    let stage = ranges
        .get(&0xa6c2d359)
        .and_then(|range| plain.get(range.clone()));
    let ceiling = match stage {
        Some([2]) => 15,
        Some([3]) => 30,
        Some([4]) => 100,
        Some([5]) => 120,
        Some([_]) => 5,
        None | Some([]) | Some([_, _, ..]) => return Err(ReadIssue::Stage.error()),
    };
    let dual = long(r.item(0x4167).map_err(|_| ReadIssue::Tables.error())?, 0x58);
    let mut held = 0;
    let mut scrolls = 0;
    let mut rows = Vec::with_capacity(s.inventory.len());
    let mut current = [None; 30];
    let mut physical = 0usize;
    let mut excluded = 0usize;
    let mut subtype_by_key: Option<HashMap<u16, &[u8]>> = None;
    let active = &s.active.positions;
    let magic = s.active.attributes[6];
    let mut omitted = Omitted::default();
    for (ordinal, row) in s.inventory.iter().enumerate() {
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
        let disposition = scope.get(ordinal);
        let slots = disposition.slots();
        let fits = |i| {
            scroll == matches!(i, 10 | 21)
                && p.preset_eligible(ItemRole::at(i))
                && r.item_fits_slot_and_style(p.id(), i)
        };
        if slots != 0 && (0..30).any(|i| (slots & (1 << i)) != 0 && !fits(i)) {
            return Err(ReadIssue::Role.error());
        }
        let Some(first) = (0..30).find(|&i| fits(i)) else {
            continue;
        };
        match disposition {
            // This legacy response cannot disclose residual links. Keep its original exclusion.
            Disposition::Exclude | Disposition::Candidate { stale_worn: true } => {
                excluded += 1;
                continue;
            }
            Disposition::Active {
                physical_only: true,
                ..
            } => physical += 1,
            Disposition::Candidate { stale_worn: false }
            | Disposition::Active {
                physical_only: false,
                ..
            } => {}
        }
        let item = r.item(p.id()).map_err(|_| ReadIssue::Tables.error())?;
        let yin_slot = (24..30).find(|&i| slots & (1 << i) != 0);
        let mut mask = 0u16;
        for (bit, slot) in (0..11).chain(22..24).enumerate() {
            if !fits(slot) || (slot == 1 && long(item, 0x58) != dual) || yin_slot.is_some() {
                continue;
            }
            if (3..=9).contains(&slot) {
                let plus = usize::from(word(&p.0, 10)).min(ceiling);
                let price = r
                    .prices
                    .rows()
                    .get(plus)
                    .ok_or_else(|| ReadIssue::Tables.error())?;
                if !eligible(item, &p.0, &s.active.attributes, word(price, 0x62)) {
                    continue;
                }
            }
            mask |= 1 << bit;
        }
        let role = ItemRole::at(first);
        let record = ScrollRecordBytes::from_slice(&p.0).map_err(|_| ReadIssue::Record.error())?;
        let (level, plus, enhanced) = match role {
            ItemRole::Scroll => (record.level(), 0, false),
            ItemRole::Equipment | ItemRole::SoulCore => {
                let f = nioh3_save::character::equipment_payload(&p.0)
                    .map_err(|_| ReadIssue::Record.error())?;
                (f.level, f.plus, f.set_bonus_plus)
            }
        };
        let core = if role == ItemRole::SoulCore {
            let map = subtype_by_key.get_or_insert_with(|| {
                let mut m = HashMap::with_capacity(r.subtype.rows().len());
                for sub_row in r.subtype.rows() {
                    m.entry(word(sub_row, 12)).or_insert(sub_row.as_slice());
                }
                m
            });
            let key = word(item, 384);
            Some(*map.get(&key).ok_or_else(|| ReadIssue::Tables.error())?)
        } else {
            None
        };
        let slot_min = match yin_slot {
            Some(j) => r
                .soul_core_magic_threshold(j - 22)
                .ok_or_else(|| ReadIssue::Tables.error())?,
            None => 0,
        };
        let mut lines = Vec::with_capacity(7);
        for i in 0..7 {
            let e = record.slot(i).map_err(|_| ReadIssue::Record.error())?;
            // PC 3.1.1.0 combat reads an exact nonempty alias with or without
            // an editing prefix. Never derive it from the prefix.
            if e.is_empty() || (scroll && e.raw_id == 0) {
                continue;
            }
            if let Some(sub) = core {
                let min = if i < 2 { word(sub, 76 + 2 * i) } else { 0 };
                if !enabled(magic, slot_min, min, yin_slot.is_some(), p.0[0x42 + 24 * i]) {
                    continue;
                }
            }
            match recognized(&e, scroll, |id| {
                r.effect(id).ok().map(|effect| word(effect, 2))
            }) {
                Ok(entry) => lines.push(entry),
                Err(reason) => omitted.observe(reason, slots, i),
            }
        }
        let row_idx = u16::try_from(rows.len()).map_err(|_| ReadIssue::Pool.error())?;
        for (pos, dst) in current.iter_mut().enumerate() {
            if slots & (1 << pos) != 0 {
                *dst = Some(row_idx);
            }
        }
        rows.push(nioh3_water::Item {
            item: p.id(),
            level,
            plus,
            enhanced,
            mask,
            lines,
        });
    }
    if current
        .iter()
        .zip(active)
        .any(|(row, p)| row.is_some() != p.is_some())
    {
        return Err(ReadIssue::Links.error());
    }
    let pool = nioh3_water::Pool { current, rows };
    let native = solve_native(&pool)?;
    let mut result = json!({
        "held": held,
        "scrolls": scrolls,
        "current": pool.current,
        "rows": pool.rows,
        "native": native,
    });
    omitted.attach(&mut result, physical, excluded);
    Ok(result)
}

fn solve_native(pool: &nioh3_water::Pool) -> Result<Value> {
    use nioh3_water::Error as SearchError;
    match nioh3_water::solve(pool) {
        Ok(report) => Ok(json!({"mode":"complete","report":report})),
        Err(SearchError::Budget) => Ok(json!({"mode":"bounded"})),
        Err(SearchError::NoWeapon) => Ok(json!({"mode":"no_dual"})),
        Err(SearchError::BadProjection) => Err(ReadIssue::Pool.error()),
        Err(SearchError::InvalidCatalog) => Err(ReadIssue::Catalog.error()),
        Err(SearchError::Incomplete) => Err(ReadIssue::Search.error()),
    }
}

#[cfg(test)]
fn attach_search(projection: &mut Value) -> Result<()> {
    use serde::Deserialize;
    let pool =
        nioh3_water::Pool::deserialize(&*projection).map_err(|_| ReadIssue::Record.error())?;
    projection["native"] = solve_native(&pool)?;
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
    fn unrecognized_lines_are_local_and_cannot_alias_a_known_effect() -> Result<()> {
        use nioh3_domain::record::RecordSlot;
        let sample = RecordSlot {
            raw_id: 0x0001_1234,
            prefix_word: 0xaf2c,
            value: 36,
            roll_percent: 0,
            category_and_flags: 0,
            effect_flags: 0,
            byte_0f: 0,
            tail_0: 0,
            tail_1: 0,
        };
        let lookup = |id| (id == 0x1234).then_some(0xaf2c);
        for high in [1, 0x8000, 0xffff] {
            let row = RecordSlot {
                raw_id: (high << 16) | 0x1234,
                ..sample
            };
            assert_eq!(
                recognized(&row, false, lookup).err(),
                Some(Omission::WideId)
            );
        }
        let tail = RecordSlot {
            raw_id: 0xffff0000,
            prefix_word: 0,
            value: 0,
            ..sample
        };
        for flags in [0, 0x80, 0x88] {
            assert_eq!(
                recognized(
                    &RecordSlot {
                        effect_flags: flags,
                        ..tail
                    },
                    false,
                    lookup
                )
                .err(),
                Some(Omission::ZeroTail)
            );
        }
        assert_eq!(
            recognized(
                &RecordSlot {
                    prefix_word: 1,
                    ..tail
                },
                false,
                lookup
            )
            .err(),
            Some(Omission::WideId)
        );
        assert_eq!(
            recognized(&RecordSlot { value: 1, ..tail }, false, lookup).err(),
            Some(Omission::WideId)
        );
        assert_eq!(
            recognized(
                &RecordSlot {
                    raw_id: 0x1235,
                    ..sample
                },
                true,
                lookup
            )
            .err(),
            Some(Omission::UnknownId)
        );
        for value in [-1, i32::MIN, 1_000_001, i32::MAX] {
            assert_eq!(
                recognized(
                    &RecordSlot {
                        value,
                        raw_id: 0x1234,
                        ..sample
                    },
                    false,
                    lookup
                )
                .err(),
                Some(Omission::ValueRange)
            );
        }
        let ok = recognized(
            &RecordSlot {
                raw_id: 0x1234,
                ..sample
            },
            false,
            lookup,
        )
        .map_err(|_| ReadIssue::Record.error())?;
        assert_eq!((ok.id, ok.group, ok.value), (0x1234, 0xaf2c, 36));
        let marker = recognized(
            &RecordSlot {
                raw_id: 0x53d4,
                value: -1,
                ..sample
            },
            false,
            |_| Some(0x38ba),
        )
        .map_err(|_| ReadIssue::Record.error())?;
        assert_eq!(marker.value, u32::MAX);
        Ok(())
    }
    #[test]
    fn ignored_line_has_no_impact_on_row_identity_or_link_warnings() {
        let mut omitted = Omitted::default();
        omitted.observe(Omission::WideId, 0, 6);
        omitted.observe(Omission::ZeroTail, (1 << 10) | (1 << 21), 5);
        omitted.observe(Omission::UnknownId, 1 << 29, 0);
        omitted.observe(Omission::ValueRange, 0, 0);
        let mut response = json!({"current":[7,8]});
        omitted.attach(&mut response, 1, 2);
        assert_eq!(
            response,
            json!({"current":[7,8],"read_notice":{"physical":1,"excluded":2,
          "ignored":{"count":4,"tails":1,"worn":[{"positions":[10,21],"line":6,"reason":"zero_tail"},
             {"positions":[29],"line":1,"reason":"unknown_id"}]}}})
        );
        let mut clean = json!({});
        Omitted::default().attach(&mut clean, 0, 0);
        assert_eq!(clean, json!({}));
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
