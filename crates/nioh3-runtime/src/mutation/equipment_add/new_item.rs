//! A PC 3.1.1 acquisition can clear the New Items bit while admitting a piece.
//! Only the caller that just submitted this insertion may restore that bit.
//! See docs/knowledge/versions/pc-v3.01.01/equipment-new-items.md.
use super::{
    equipment_matches, first_record_diff, hex_decode, requested_enhanced_skill, EquipmentAbi,
    Value, ENHANCED_SKILL_END, ENHANCED_SKILL_OFFSET,
};
use crate::character::InventoryOwner;

const FLAGS: usize = 0x18;
const NEW: u8 = 0x02;
const PICKUP: u8 = 0x80;
const POLICY: &str = "mark_on_insertion_v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Observation {
    JustInserted,
    Recovery,
}

pub(super) fn bind(abi: EquipmentAbi, class: Option<u64>, preview: &[u8], plan: &mut Value) {
    if abi == EquipmentAbi::Pc30101
        && matches!(class, Some(1..=3))
        && preview.len() == 0xF0
        && preview[FLAGS] & (NEW | PICKUP) == NEW
    {
        plan["new_item_policy"] = POLICY.into();
    }
}

pub(super) fn enabled(abi: EquipmentAbi, plan: &Value) -> bool {
    abi == EquipmentAbi::Pc30101 && plan["new_item_policy"] == POLICY
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarkReview {
    NativeOnly,
    Marked,
    LeaveCleared,
    Restore,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum MarkResult {
    NativeOnly,
    Present,
    Restored(Vec<u8>),
    Absent,
    Unconfirmed,
}

pub(super) fn owner(snapshot: &Value) -> Option<InventoryOwner> {
    Some(InventoryOwner {
        manager: snapshot["manager"].as_u64().filter(|&v| v != 0)?,
        data: snapshot["data"].as_u64().filter(|&v| v != 0)?,
    })
}

/// Reuse the insertion guard with the actual dispatch serial, which may
/// have advanced after preview. The preview itself must still be unowned.
pub(super) fn source_matches_plan(plan: &Value, source: &[u8]) -> bool {
    let (Some(serial), Some(preview)) =
        (plan["serial"].as_u64(), plan["preview_record_hex"].as_str())
    else {
        return false;
    };
    let (Ok(expected), Ok(skill)) = (hex_decode(preview), requested_enhanced_skill(plan)) else {
        return false;
    };
    serial < super::SAVE_GENERATION_SERIAL_MAX
        && expected.len() == 0xF0
        && expected[FLAGS] & (NEW | PICKUP) == NEW
        && expected[0x28..0x30] == [0xff; 8]
        && first_record_diff(source, &expected, serial, skill.is_some()).is_none()
}

impl MarkReview {
    /// Classify the only allowed extra difference before running the normal
    /// complete destination comparison. Missing evidence keeps strict parity.
    pub(super) fn inspect(
        abi: EquipmentAbi,
        plan: &Value,
        observation: Observation,
        source: &[u8],
        acknowledgement: Option<&[u8]>,
        observed: &[u8],
    ) -> Self {
        if !enabled(abi, plan)
            || source.len() != 0xF0
            || observed.len() != 0xF0
            || source[FLAGS] & (NEW | PICKUP) != NEW
            || observed[FLAGS] & PICKUP == 0
        {
            return Self::NativeOnly;
        }
        let Some(ack) = acknowledgement.filter(|a| a.len() == 0xF0) else {
            return Self::NativeOnly;
        };
        if observed[FLAGS] & NEW != 0 {
            return Self::Marked;
        }
        let Ok(skill) = requested_enhanced_skill(plan) else {
            return Self::NativeOnly;
        };
        // The player may already have seen the item. Never re-mark a piece
        // that was marked when the game returned it, or one seen on recovery.
        if ack == observed && observation == Observation::JustInserted {
            return Self::Restore;
        }
        let mut original = ack.to_vec();
        original[FLAGS] &= !NEW;
        let confirmed_skill = observation == Observation::Recovery
            && skill.is_some_and(|id| {
                observed[ENHANCED_SKILL_OFFSET..ENHANCED_SKILL_END] == id.to_le_bytes()
            })
            && equipment_matches(&original, observed, skill);
        if original == observed || confirmed_skill {
            Self::LeaveCleared
        } else {
            Self::NativeOnly
        }
    }

    /// Do not mask other flag changes, including lock, favorite or Set Bonus+.
    pub(super) fn comparison_source(self, source: &[u8]) -> std::borrow::Cow<'_, [u8]> {
        match self {
            Self::NativeOnly | Self::Marked => source.into(),
            Self::Restore | Self::LeaveCleared => {
                let mut expected = source.to_vec();
                expected[FLAGS] &= !NEW;
                expected.into()
            }
        }
    }

    /// Called only after normal slot verification and any confirmed skill
    /// edit. Reuse that exact record so the existing edit spans one byte.
    pub(super) fn finish(
        self,
        record: &[u8],
        apply: impl FnOnce(&[u8], &[u8]) -> bool,
    ) -> MarkResult {
        match self {
            Self::NativeOnly => MarkResult::NativeOnly,
            Self::Marked => MarkResult::Present,
            Self::LeaveCleared => MarkResult::Absent,
            Self::Restore => {
                let mut marked = record.to_vec();
                marked[FLAGS] |= NEW;
                if apply(record, &marked) {
                    MarkResult::Restored(marked)
                } else {
                    MarkResult::Unconfirmed
                }
            }
        }
    }
}
