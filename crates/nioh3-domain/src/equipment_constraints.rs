use crate::effect::{EffectGroupDefinition, CATEGORY_CAPACITY_SLOTS};

/// The two native effect-table lanes selected by the runtime predicates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EffectEnvironment {
    #[default]
    Standard,
    Alternate,
}

impl EffectEnvironment {
    pub(crate) fn allows(self, effect_flags: u32, item_flags: u32) -> bool {
        let context_bit = match self {
            Self::Standard => 0x40,
            Self::Alternate => 0x80,
        };
        effect_flags & context_bit != 0 && item_flags_allow(effect_flags, item_flags)
    }
}

/// Possible runtime flags for an existing generated record whose source is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PossibleEnvironments(u32);

impl PossibleEnvironments {
    pub(crate) fn unknown() -> Self {
        Self(0x40 | 0x80)
    }

    /// All generated random entries and the hell draw see the same runtime lane.
    /// Keep the last viable set after a conflict so an error stays on its slot.
    pub(crate) fn narrow(&mut self, effect_flags: u32) -> bool {
        let remaining = self.0 & effect_flags;
        if remaining == 0 {
            return false;
        }
        self.0 = remaining;
        true
    }
}

pub(crate) fn item_flags_allow(effect_flags: u32, item_flags: u32) -> bool {
    (effect_flags & 4 == 0 || item_flags & 0x0800 != 0)
        && (effect_flags & 8 == 0 || item_flags & 0x1000 != 0)
}

/// Random entries use one weight column. The restricted column also needs
/// the player's eligible skills, which are not present in an equipment record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RandomSlot {
    ItemColumn(u16),
    SkillRestricted,
}

impl RandomSlot {
    pub(crate) fn for_item(kind: u32, item_flags: u32, weight_column: u16) -> Self {
        if kind == 0x2D32 && item_flags & 0x1000 != 0 {
            Self::SkillRestricted
        } else {
            Self::ItemColumn(weight_column)
        }
    }

    pub(crate) fn weight_column(self) -> usize {
        match self {
            Self::ItemColumn(column) => usize::from(column),
            Self::SkillRestricted => 0x29,
        }
    }
}

/// A generated star is chosen by the lottery. A soul-core replacement
/// normalizes the new row while retaining the marker already in that slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarPolicy {
    Generated,
    PreserveSlotMarker,
}

impl StarPolicy {
    pub(crate) fn marker_matches(self, star_row: bool, marked: bool) -> bool {
        match self {
            Self::Generated => star_row == marked,
            Self::PreserveSlotMarker => true,
        }
    }

    pub(crate) fn counts_as_star(self, star_row: bool, marked: bool) -> bool {
        match self {
            Self::Generated => star_row,
            Self::PreserveSlotMarker => marked,
        }
    }
}

pub(crate) fn replacement_flags_allow(flags: u32, group_unlocked: bool) -> bool {
    flags & 0x200 == 0 && (flags & 0x100 != 0 || group_unlocked)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    Innate,
    SetOrGrace,
    Hell,
    Random,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AffixKey {
    pub group: u16,
    pub category: u16,
    pub masks: [u32; 2],
}

impl From<&EffectGroupDefinition> for AffixKey {
    fn from(group: &EffectGroupDefinition) -> Self {
        Self {
            group: group.group_key,
            category: group.category_key,
            masks: [group.conflict_mask_0, group.conflict_mask_1],
        }
    }
}

impl AffixKey {
    fn masks_overlap(self, other: Self) -> bool {
        self.masks[0] & other.masks[0] != 0 || self.masks[1] & other.masks[1] != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CapacityExceeded {
    pub limit: u16,
    pub first_slot: Option<usize>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Admission {
    pub conflict: Option<usize>,
    pub capacity: Option<CapacityExceeded>,
}

impl Admission {
    pub fn allowed(&self) -> bool {
        self.conflict.is_none() && self.capacity.is_none()
    }
}

#[derive(Debug, Clone, Copy)]
struct CategoryBudget {
    limit: u16,
    remaining: u16,
    first_slot: Option<usize>,
}

/// The accepted groups and per-category capacity at one point in generation.
/// A recorded slot is observed after checking it, even when the audit found
/// it impossible. The lottery observes only placements it actually makes.
pub(crate) struct AffixState {
    accepted: Vec<(usize, AffixKey)>,
    special: Option<(usize, AffixKey)>,
    budgets: [Option<CategoryBudget>; CATEGORY_CAPACITY_SLOTS],
}

impl AffixState {
    pub fn new(limits: [Option<u16>; CATEGORY_CAPACITY_SLOTS]) -> Self {
        Self {
            accepted: Vec::with_capacity(7),
            special: None,
            budgets: limits.map(|limit| {
                limit.map(|limit| CategoryBudget {
                    limit,
                    remaining: limit,
                    first_slot: None,
                })
            }),
        }
    }

    pub fn check(&self, role: Placement, key: AffixKey) -> Admission {
        match role {
            Placement::Innate | Placement::SetOrGrace => Admission::default(),
            Placement::Hell | Placement::Random => {
                let conflict = self
                    .accepted
                    .iter()
                    .find(|(_, other)| key.group == other.group || key.masks_overlap(*other))
                    .map(|(slot, _)| *slot)
                    .or_else(|| {
                        self.special
                            .filter(|(_, special)| key.masks_overlap(*special))
                            .map(|(slot, _)| slot)
                    });
                let capacity = match role {
                    Placement::Random => self
                        .budgets
                        .get(usize::from(key.category))
                        .and_then(|budget| *budget)
                        .filter(|budget| budget.remaining == 0)
                        .map(|budget| CapacityExceeded {
                            limit: budget.limit,
                            first_slot: budget.first_slot,
                        }),
                    _ => None,
                };
                Admission { conflict, capacity }
            }
        }
    }

    /// Set and grace constrain masks only. Innates, hell and random draws
    /// constrain group equality as well as the masks of later draws.
    pub fn observe_group(&mut self, slot: usize, role: Placement, key: AffixKey) {
        match role {
            Placement::SetOrGrace => self.special = Some((slot, key)),
            Placement::Innate | Placement::Hell | Placement::Random => {
                self.accepted.push((slot, key));
            }
        }
    }

    pub fn consume_category(&mut self, slot: usize, role: Placement, category: u16) {
        if role == Placement::SetOrGrace {
            return;
        }
        if let Some(Some(budget)) = self.budgets.get_mut(usize::from(category)) {
            budget.remaining = budget.remaining.saturating_sub(1);
            budget.first_slot.get_or_insert(slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AffixKey, AffixState, CapacityExceeded, Placement, PossibleEnvironments};

    #[test]
    fn slots_from_different_runtime_lanes_cannot_share_a_generation() {
        let mut possible = PossibleEnvironments::unknown();
        assert!(possible.narrow(0xC0));
        assert!(possible.narrow(0x40 | 4));
        assert!(!possible.narrow(0x80 | 4));
        assert!(possible.narrow(0x40 | 8));

        let mut possible = PossibleEnvironments::unknown();
        assert!(possible.narrow(0x80));
        assert!(!possible.narrow(0x40));
    }

    #[test]
    fn placement_replays_the_group_mask_and_capacity_counterexamples() {
        let key = |group, category, masks| AffixKey {
            group,
            category,
            masks,
        };
        let mut limits = [None; 32];
        limits[1] = Some(1);
        limits[2] = Some(2);
        let mut state = AffixState::new(limits);

        let set = key(8, 2, [1, 0]);
        state.observe_group(0, Placement::SetOrGrace, set);
        state.consume_category(0, Placement::SetOrGrace, set.category);
        assert_eq!(
            state.check(Placement::Random, key(10, 2, [1, 0])).conflict,
            Some(0)
        );
        // A fixed set excludes its mask even when there is no group match.
        // Equality alone is not a conflict against the special slot.
        assert!(state.check(Placement::Random, key(8, 2, [0, 0])).allowed());

        let innate = key(5, 1, [0, 0]);
        state.observe_group(1, Placement::Innate, innate);
        state.consume_category(1, Placement::Innate, innate.category);
        assert_eq!(
            state.check(Placement::Random, key(5, 2, [0, 0])).conflict,
            Some(1)
        );
        assert_eq!(
            state.check(Placement::Random, key(6, 1, [0, 0])).capacity,
            Some(CapacityExceeded {
                limit: 1,
                first_slot: Some(1)
            })
        );

        let first_draw = key(7, 2, [0, 4]);
        assert!(state.check(Placement::Random, first_draw).allowed());
        state.observe_group(2, Placement::Random, first_draw);
        state.consume_category(2, Placement::Random, first_draw.category);
        assert_eq!(
            state.check(Placement::Random, key(9, 2, [0, 4])).conflict,
            Some(2)
        );
        assert!(state.check(Placement::Random, key(9, 2, [0, 0])).allowed());
    }
}
