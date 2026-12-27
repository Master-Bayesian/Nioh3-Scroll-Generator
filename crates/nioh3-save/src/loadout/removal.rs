//! A removal edits only the matching active bank. Shrine presets are snapshots.
//! Recompute from the reviewed source during commit, never trust UI slot flags.
use super::*;
use crate::SaveReadError;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveBank {
    Held,
    Scroll,
}

#[derive(PartialEq, Eq)]
struct ActiveRows {
    range: Range<usize>,
    equipment: [[u32; 17]; 2],
    cores: Option<[u32; 10]>,
}

impl ActiveRows {
    fn read(plain: &[u8], bank: ActiveBank) -> WriteResult<Self> {
        let held = bank == ActiveBank::Held;
        let ranges = selected_ranges(plain, |tag| {
            tag == 0x6b52db66 || (held && tag == 0xab0e9943)
        })?;
        let range = active_rows(plain, &ranges)?;
        let equipment = std::array::from_fn(|style| {
            std::array::from_fn(|code| u(plain, range.start + 80 * style + 12 + 4 * code))
        });
        let cores = if held {
            let core_range = group_range(&ranges, plain, 0xab0e9943, 10, 12)?;
            let mut slots = [EMPTY; 10];
            for (slot, row) in slots.iter_mut().zip(plain[core_range].as_chunks::<12>().0) {
                fields(row, &[(0x36bfe4b6, 4)])?;
                *slot = u(row, 8);
            }
            Some(slots)
        } else {
            None
        };
        Ok(Self {
            range,
            equipment,
            cores,
        })
    }

    fn positions(&self, bank: ActiveBank) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
        self.equipment
            .iter()
            .enumerate()
            .flat_map(move |(style, row)| {
                CODES
                    .into_iter()
                    .filter(move |code| (*code == SlotCode::Scroll) == (bank == ActiveBank::Scroll))
                    .map(move |code| (style, code as usize, row[code as usize]))
            })
    }
}

struct Detach {
    expected: ActiveRows,
    coverage: Result<Coverage>,
    selectors: Vec<(Range<usize>, u32)>,
    bindings: Vec<usize>,
}

impl ActiveBank {
    /// A legacy deletion could leave an empty slot referenced by a style or
    /// Soul Core. Inserting there would equip an item without a reviewed plan.
    pub(crate) fn referenced(
        self,
        plain: &[u8],
    ) -> std::result::Result<BTreeSet<usize>, SaveReadError> {
        if UserLayout::detect(plain)? == UserLayout::Legacy {
            return Ok(BTreeSet::new());
        }
        let active = ActiveRows::read(plain, self).map_err(|_| SaveReadError::ActiveReference)?;
        let occupied = active
            .positions(self)
            .map(|(_, _, index)| index)
            .chain(active.cores.into_iter().flatten())
            .filter(|&index| index != EMPTY)
            .map(|index| index as usize)
            .collect();
        Ok(occupied)
    }

    /// Preflight at the service boundary, before offering a write plan.
    pub fn validate(self, plain: &[u8], slots: &[usize]) -> std::result::Result<(), SaveReadError> {
        self.delta(plain, plain, slots).map(|_| ())
    }

    fn delta(
        self,
        plain: &[u8],
        survivors: &[u8],
        slots: &[usize],
    ) -> std::result::Result<Option<Detach>, SaveReadError> {
        if slots.is_empty() || UserLayout::detect(plain)? == UserLayout::Legacy {
            return Ok(None);
        }
        self.resolve(plain, survivors, slots)
            .map_err(|_| SaveReadError::ActiveReference)
    }

    fn resolve(
        self,
        plain: &[u8],
        survivors: &[u8],
        slots: &[usize],
    ) -> WriteResult<Option<Detach>> {
        let mut expected = ActiveRows::read(plain, self)?;
        let targets: BTreeSet<usize> = slots.iter().copied().collect();
        let targeted = |index: u32| index != EMPTY && targets.contains(&(index as usize));
        if expected.cores.into_iter().flatten().any(targeted) {
            // Core changes also require rebuilding Prepared. Removal has no
            // authority for that transition.
            return Err(WriteError::Layout);
        }
        let mut cleared = Vec::new();
        for (style, code, idx) in expected.positions(self) {
            if !targeted(idx) {
                continue;
            }
            if self == Self::Held {
                let base = UserLayout::Pc30001
                    .equipment(idx as usize)
                    .ok_or(WriteError::Layout)?;
                if u(plain, base + 0xe8 + 4 * style) != code as u32 {
                    return Err(WriteError::Layout);
                }
            }
            cleared.push((style, code));
        }
        if cleared.is_empty() {
            return Ok(None);
        }
        let original = expected.equipment;
        for &(style, code) in &cleared {
            expected.equipment[style][code] = EMPTY;
        }
        // The exact target projection is independently verifiable even if
        // another bank already has a broken pointer.
        let mut delta = Detach {
            expected,
            coverage: inspect(plain, SourceSelection::Active).map(|snapshot| snapshot.coverage),
            selectors: Vec::new(),
            bindings: Vec::new(),
        };
        if cleared.iter().any(|&(_, code)| code < 2) {
            let ranges = selected_ranges(plain, |tag| {
                matches!(
                    tag,
                    0xde252889 | 0x74a03954 | 0xbad30588 | 0x938a61dd | 0x9bb231a2
                )
            })?;
            let layout = equip_layout(plain, &ranges)?;
            let held = group_range(&ranges, plain, 0x938a61dd, 2500 * 240, 1)?;
            let learned = learned_skills(plain, &ranges)?;
            let mut removed = BTreeSet::new();
            let mut retained = BTreeSet::new();
            for (style, selector) in layout.selectors.into_iter().enumerate() {
                let current = u(plain, selector.start) as usize;
                if cleared.contains(&(style, current))
                    && delta.expected.equipment[style][1 - current] != EMPTY
                {
                    delta.selectors.push((selector, (1 - current) as u32));
                }
                for (code, &previous) in original[style][..2].iter().enumerate() {
                    if delta.expected.equipment[style][code] == EMPTY {
                        if let Some(id) = unmastered_hell_skill(plain, &held, previous, &learned)? {
                            removed.insert(id);
                        }
                    } else if let Some(id) = unmastered_hell_skill(
                        survivors,
                        &held,
                        delta.expected.equipment[style][code],
                        &learned,
                    )? {
                        retained.insert(id);
                    }
                }
            }
            for offset in layout.hell_bindings.step_by(2) {
                let id = s(plain, offset);
                if removed.contains(&id) && !retained.contains(&id) {
                    delta.bindings.push(offset);
                }
            }
        }
        Ok(Some(delta))
    }

    pub(crate) fn apply(
        self,
        plain: &[u8],
        edited: &mut [u8],
        slots: &[usize],
    ) -> std::result::Result<(), SaveReadError> {
        let Some(delta) = self.delta(plain, edited, slots)? else {
            return Ok(());
        };
        for (style, row) in delta.expected.equipment.iter().enumerate() {
            for code in CODES {
                let index = code as usize;
                let at = delta.expected.range.start + style * 80 + 12 + index * 4;
                if u(plain, at) != row[index] {
                    edited[at..at + 4].copy_from_slice(&row[index].to_le_bytes());
                }
            }
        }
        for (range, value) in delta.selectors {
            edited[range].copy_from_slice(&value.to_le_bytes());
        }
        for offset in delta.bindings {
            edited[offset..offset + 2].fill(0);
        }
        let observed =
            ActiveRows::read(edited, self).map_err(|_| SaveReadError::ActiveReference)?;
        let after = inspect(edited, SourceSelection::Active).map(|snapshot| snapshot.coverage);
        let no_regression = match after {
            Ok(Coverage::Complete) => true,
            Ok(Coverage::IdentityConflicts) => delta.coverage != Ok(Coverage::Complete),
            Ok(Coverage::ActiveConflicts) => matches!(
                delta.coverage,
                Ok(Coverage::ActiveConflicts | Coverage::Partial) | Err(_)
            ),
            Ok(Coverage::Partial) => matches!(delta.coverage, Ok(Coverage::Partial) | Err(_)),
            Err(error) => delta.coverage == Err(error),
        };
        if observed != delta.expected || !no_regression {
            return Err(SaveReadError::ActiveReference);
        }
        Ok(())
    }
}
