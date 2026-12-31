//! These links authorize only a comparison of decoded rows in this snapshot.
//! Writer identity and ownership checks deliberately remain in the domain layer.
use super::{Bank, ItemRole, ReadIssue, ReadOnlySnapshot};
use nioh3_domain::loadout::{Local, CODES, EMPTY};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Disposition {
    Candidate { stale_worn: bool },
    Active { slots: u32, physical_only: bool },
    Exclude,
}

impl Disposition {
    pub(super) fn slots(self) -> u32 {
        match self {
            Self::Active { slots, .. } => slots,
            Self::Candidate { .. } | Self::Exclude => 0,
        }
    }
}

#[derive(Debug)]
pub(super) struct Scope {
    rows: Vec<Disposition>,
}

fn stale_link(s: &ReadOnlySnapshot, row: &Local) -> bool {
    row.worn.is_some_and(|back| {
        back.into_iter().enumerate().any(|(page, code)| {
            code != 17
                && (!CODES[..10].iter().any(|&c| c as u32 == code)
                    || s.equipment[page].get(code as usize) != Some(&(row.index as u32)))
        })
    })
}

fn physical(row: &Local) -> (bool, usize) {
    (row.bank == Bank::ScrollMain, row.index)
}

impl Scope {
    pub(super) fn get(&self, index: usize) -> Disposition {
        self.rows[index]
    }

    pub(super) fn resolve(s: &ReadOnlySnapshot) -> Result<Self, ReadIssue> {
        Self::resolve_with(s, false)
    }

    pub(super) fn resolve_with(
        s: &ReadOnlySnapshot,
        include_storage: bool,
    ) -> Result<Self, ReadIssue> {
        if s.active.incomplete {
            return Err(ReadIssue::Active);
        }
        if !s.coverage.all_banks_read() {
            return Err(ReadIssue::Banks);
        }
        if s.current_style > 1
            || s.cores[8..] != [EMPTY; 2]
            || s.equipment.iter().any(|page| {
                page.iter().enumerate().any(|(code, &value)| {
                    value != EMPTY && !CODES.iter().any(|&c| c as usize == code)
                })
            })
        {
            return Err(ReadIssue::Layout);
        }

        let mut owners = HashMap::<u64, usize>::with_capacity(s.inventory.len());
        let mut by_position = HashMap::with_capacity(s.inventory.len());
        for (n, row) in s.inventory.iter().enumerate() {
            *owners.entry(row.payload.identity().0).or_default() += 1;
            if row.bank != Bank::Storage && by_position.insert(physical(row), n).is_some() {
                return Err(ReadIssue::Alias);
            }
        }
        let mut active_serials = HashMap::new();
        let mut rows = vec![Disposition::Exclude; s.inventory.len()];
        for (pos, p) in s.active.positions.iter().enumerate() {
            let code = CODES[pos % 11] as usize;
            let index = if pos >= 22 {
                s.cores[pos - 22]
            } else {
                s.equipment[pos / 11][code]
            };
            if index == EMPTY && p.is_none() {
                continue;
            }
            let p = p.as_ref().ok_or(ReadIssue::Links)?;
            let role = ItemRole::at(pos);
            let &ordinal = by_position
                .get(&(role == ItemRole::Scroll, index as usize))
                .ok_or(ReadIssue::Links)?;
            let row = &s.inventory[ordinal];
            if index == EMPTY
                || row.payload != *p
                || (role == ItemRole::Equipment
                    && row.worn.map(|v| v[pos / 11]) != Some(code as u32))
            {
                return Err(ReadIssue::Links);
            }
            if !p.preset_eligible(role) {
                return Err(ReadIssue::Role);
            }
            let serial = p.identity().0;
            let meaningful = !matches!(serial, 0 | u64::MAX);
            if meaningful
                && active_serials
                    .insert(serial, ordinal)
                    .is_some_and(|prev| prev != ordinal)
            {
                return Err(ReadIssue::Alias);
            }
            let slots = rows[ordinal].slots();
            // Both styles may share an item. A page or the set of all eight cores cannot.
            let group = match pos {
                0..=10 => (1 << 11) - 1,
                11..=21 => ((1 << 11) - 1) << 11,
                _ => 0xff << 22,
            };
            if slots & group != 0 {
                return Err(ReadIssue::Alias);
            }
            let physical_only =
                !meaningful || owners[&serial] != 1 || p.key() == 0 || stale_link(s, row);
            rows[ordinal] = Disposition::Active {
                slots: slots | (1 << pos),
                physical_only,
            };
        }
        for (row, kind) in s.inventory.iter().zip(&mut rows) {
            if (!include_storage && row.bank == Bank::Storage) || kind.slots() != 0 {
                continue;
            }
            let serial = row.payload.identity().0;
            if !matches!(serial, 0 | u64::MAX)
                && owners[&serial] == 1
                && row.payload.key() != 0
            {
                // Forward equipment slots are the game's authority for active occupancy.
                // Admit unequipped items with unique identity and complete payload even if
                // a residual worn backpointer remains, surfacing `stale_worn` for read-only
                // anomaly disclosure while keeping write paths strictly unchanged.
                *kind = Disposition::Candidate {
                    stale_worn: stale_link(s, row),
                };
            }
        }
        Ok(Self { rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_app::loadout::{validate_optimizer_request, BUILD, BUILD_30101};
    use nioh3_domain::loadout::{Coverage, Detail, Payload};
    use serde_json::json;

    fn row(index: usize, serial: u64, key: u32) -> Local {
        let mut p = Payload([0; 232]);
        p.0[0] = 9;
        p.0[40..48].copy_from_slice(&serial.to_le_bytes());
        p.0[28..32].copy_from_slice(&key.to_le_bytes());
        Local {
            bank: Bank::Held,
            index,
            payload: p,
            worn: Some([17; 2]),
        }
    }

    fn worn(serial: u64, key: u32) -> ReadOnlySnapshot {
        let mut torso = row(9, serial, key);
        torso.worn = Some([5, 17]);
        let mut s = ReadOnlySnapshot {
            active: Detail::default(),
            selected: None,
            headers: vec![],
            coverage: Coverage::Complete,
            current_style: 0,
            cores: [EMPTY; 10],
            equipment: [[EMPTY; 17]; 2],
            inventory: vec![row(5, 90, 2), torso],
        };
        s.equipment[0][5] = 9;
        assert!(s.resolve_active().is_ok());
        s
    }

    #[test]
    fn verified_worn_torso_survives_missing_write_identity() -> Result<(), ReadIssue> {
        for (serial, key) in [(0, 0), (u64::MAX, 0), (82, 0), (0, 42)] {
            let s = worn(serial, key);
            let before = s.clone();
            let scope = Scope::resolve(&s)?;
            assert_eq!(
                scope.get(1),
                Disposition::Active {
                    slots: 1 << 4,
                    physical_only: true
                }
            );
            assert!(s == before);
            if key == 0 {
                assert_eq!(s.inventory[1].payload.key(), 0);
            }
            if serial == 0 || serial == u64::MAX {
                assert!(!s.owns_unique_identity(serial));
            }
        }
        Ok(())
    }
    #[test]
    fn unrelated_invalid_records_do_not_erase_or_alias_the_torso() -> Result<(), ReadIssue> {
        let mut s = worn(42, 1);
        s.inventory.push(row(100, 42, 2));
        s.inventory.push(row(101, 500, 3));
        s.inventory[3].worn = Some([4, 17]);
        s.inventory.push(row(102, 0, 0));
        // Stale worn backpointer with missing key or duplicate serial must still be excluded.
        let mut bad_stale = row(103, 501, 0);
        bad_stale.worn = Some([4, 17]);
        s.inventory.push(bad_stale);
        assert!(s.resolve_active().is_ok());
        assert!(!s.coverage.active_links_verified());
        assert!(!s.owns_unique_identity(42));
        let scope = Scope::resolve(&s)?;
        assert_eq!(
            scope.rows,
            [
                Disposition::Candidate { stale_worn: false },
                Disposition::Active {
                    slots: 1 << 4,
                    physical_only: true
                },
                Disposition::Exclude,
                Disposition::Candidate { stale_worn: true },
                Disposition::Exclude,
                Disposition::Exclude,
            ]
        );
        Ok(())
    }
    #[test]
    fn unrelated_storage_and_held_indices_are_distinct() -> Result<(), ReadIssue> {
        let mut s = worn(42, 1);
        let mut stored = row(9, 42, 1);
        stored.bank = Bank::Storage;
        stored.worn = None;
        s.inventory.push(stored);
        assert!(s.resolve_active().is_ok());
        assert!(!s.owns_unique_identity(42));
        assert_eq!(Scope::resolve(&s)?.get(2), Disposition::Exclude);
        s.inventory.push(row(9, 70, 2));
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Alias));
        Ok(())
    }
    #[test]
    fn verified_shared_gear_may_span_two_styles_but_not_two_cores() -> Result<(), ReadIssue> {
        let mut s = worn(42, 1);
        s.equipment[1][5] = 9;
        s.inventory[1].worn = Some([5, 5]);
        assert!(s.resolve_active().is_ok());
        assert_eq!(Scope::resolve(&s)?.get(1).slots(), (1 << 4) | (1 << 15));
        s.cores[2] = 5;
        assert!(s.resolve_active().is_ok());
        assert_eq!(Scope::resolve(&s)?.get(0).slots(), 1 << 24);
        s.cores[1] = 5;
        assert!(s.resolve_active().is_ok());
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Alias));
        Ok(())
    }
    #[test]
    fn invalid_active_rows_never_fall_back_to_serial_or_empty() {
        let mut s = worn(42, 1);
        s.inventory[1].worn = Some([4, 17]);
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Links));
        let mut s = worn(42, 1);
        s.active.positions[4] = None;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Links));
        let mut s = worn(42, 1);
        s.inventory[1].payload.0[19] = 1;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Links));
        let mut s = worn(42, 1);
        s.inventory[1].payload.0[25] |= 4;
        assert!(s.resolve_active().is_ok());
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Role));
        let mut s = worn(90, 1);
        s.cores[0] = 5;
        assert!(s.resolve_active().is_ok());
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Alias));
    }
    #[test]
    fn missing_banks_and_unknown_lanes_remain_closed() {
        let mut s = worn(42, 1);
        s.active.incomplete = true;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Active));
        s.active.incomplete = false;
        s.coverage = Coverage::Partial;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Banks));
        s.coverage = Coverage::Complete;
        s.cores[9] = 1;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Layout));
        s.cores[9] = EMPTY;
        s.equipment[0][2] = 1;
        assert_eq!(Scope::resolve(&s).err(), Some(ReadIssue::Layout));
    }
    #[test]
    fn source_guards_are_independent() {
        let params = json!({"water":true,"selection":{"kind":"active"}});
        let verify = |game, build, selected| {
            validate_optimizer_request("loadout_detail", &params, game, build, selected)
        };
        assert!(verify(true, BUILD_30101, false).is_ok());
        assert!(verify(false, BUILD_30101, false).is_err());
        assert!(verify(true, BUILD, false).is_err());
        assert!(verify(true, BUILD_30101, true).is_err());
        assert!(
            validate_optimizer_request("loadout_index", &params, true, BUILD_30101, false).is_err()
        );
    }
}
