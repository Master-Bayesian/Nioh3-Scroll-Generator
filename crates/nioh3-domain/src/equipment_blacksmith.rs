//! PC v2.02 blacksmith replacement of a generated equipment affix.
use super::*;

fn grace_tier(row: &[u8]) -> u8 {
    if u32_at(row, 0x1C) & 2 == 0 {
        return 6;
    }
    [0x44, 0x48, 0x4C, 0x50]
        .into_iter()
        .position(|at| f32_at(row, at) > 0.)
        .map_or(6, |i| 2 + i as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlacksmithChoice {
    pub effect_id: u16,
    pub roll: u8,
    pub group: u16,
    pub needs_manual: bool,
}

impl EquipmentGenerator<'_> {
    /// A native replacement can be outside the initial rarity pool. This
    /// necessary test classifies a missing predecessor as uncertain. It is
    /// never sufficient for a positive verdict.
    pub fn may_be_blacksmith_result(&self, record: &[u8], slot: usize) -> bool {
        let Ok(record) = <&[u8; GENERATED_RECORD_BYTES]>::try_from(record) else {
            return false;
        };
        let Some(item) = self.item_row(u16_at(record, 0)) else {
            return false;
        };
        if slot >= 7 || !matches!(item[0x182], 1..=3) {
            return false;
        }
        let at = 0x34 + 24 * slot;
        let Some(row) = self.effect_row(u32_at(record, at + 4)) else {
            return false;
        };
        let Some(roll) = self.resource.rarity_roll.row(usize::from(record[0x30])) else {
            return false;
        };
        if record[at + 13] & 0x40 != 0
            || record[at + 14] & 5 != 0
            || u32::from(record[at + 12]) != u32_at(roll, 0x20).saturating_sub(1).min(100)
        {
            return false;
        }
        if record[at + 14] & 2 != 0 {
            return u32_at(row, 0x1C) & 2 != 0;
        }
        let col = usize::from(u16_at(item, 0x15C));
        col < 64
            && u16_at(row, 0x58 + 2 * col) > 0
            && u32_at(row, 0x20) & 8 == 0
            && u32_at(row, 0x1C) & 0x10 == 0
            && [EffectEnvironment::Standard, EffectEnvironment::Alternate]
                .iter()
                .any(|env| env.allows(u32_at(row, 0x1C), u32_at(item, 0xB0)))
    }

    /// The ordinary menu at 0x20CBB0C emits at most one option per group. It
    /// retains the greatest normalized value, breaking ties by native row order.
    pub fn blacksmith_option(
        &self,
        before: &[u8; GENERATED_RECORD_BYTES],
        slot: usize,
        wanted: u16,
        player: PlayerState,
        grace_access: Option<u8>,
    ) -> Option<BlacksmithChoice> {
        if slot >= 7 {
            return None;
        }
        let item_id = u16_at(before, 0);
        let item = self.item_row(item_id)?;
        let rarity = before[0x30];
        let at = 0x34 + slot * 0x18;
        if !matches!(item[0x182], 1..=3)
            || before[at + 13] & 0x40 != 0
            || before[at + 14] & 5 != 0
            || u32_at(before, at + 4) == EMPTY_ENTRY
        {
            return None;
        }
        let group = self.group_of(self.effect_row(u32::from(wanted))?)?;
        let old_group = u16_at(before, at);
        if old_group == 0 || group.key == 0 || group.smith_disabled || group.key == old_group {
            return None;
        }
        let roll_row = self.resource.rarity_roll.row(usize::from(rarity))?;
        let roll = u8::try_from(u32_at(roll_row, 0x20).checked_sub(1)?)
            .ok()?
            .min(100);
        if before[at + 14] & 2 != 0 {
            return self.blacksmith_grace_option(before, slot, wanted, grace_access?, roll);
        }
        let column = usize::from(u16_at(item, 0x15C));
        if column >= 0x40 {
            return None;
        }
        let prepared = self.prepare(item_id, rarity, player).ok()?;
        let mut state = AffixState::new(prepared.caps.map(|v| Some(u16::from(v))));
        for other in 0..7 {
            let off = 0x34 + other * 0x18;
            if other == slot || u16_at(before, off) == 0 {
                continue;
            }
            let peer = self.group_of(self.effect_row(u32_at(before, off + 4))?)?;
            state.observe_group(other, Placement::Random, peer.affix());
            state.consume_category(other, Placement::Random, peer.category);
        }
        if !state.check(Placement::Random, group.affix()).allowed() {
            return None;
        }
        if let Some(fixed) = self
            .effect_row(u32::from(u16_at(item, 0x154)))
            .and_then(|r| self.group_of(r))
        {
            if fixed.masks[0] & group.masks[0] != 0 || fixed.masks[1] & group.masks[1] != 0 {
                return None;
            }
        }
        let level = equipment_value_level(u16_at(before, 6), rarity);
        let secondary = item[0x182] == 3 && u32_at(item, 0x60) == SECONDARY_VALUE_KIND;
        let mut winner = None;
        for row in self
            .resource
            .effect
            .rows
            .chunks(self.resource.effect.row_size)
        {
            if u16_at(row, 2) != group.key
                || u32_at(row, 0x20) & 8 != 0
                || u32_at(row, 0x1C) & 0x10 != 0
                || !EffectEnvironment::Standard.allows(u32_at(row, 0x1C), u32_at(item, 0xB0))
                || u16_at(row, 0x58 + 2 * column) == 0
            {
                continue;
            }
            let id = u16_at(row, 0);
            let comparable = crate::equipment::equipment_effect_value(
                self.index,
                u32::from(id),
                roll,
                level,
                secondary,
            )
            .ok()? as u32;
            if winner.is_none_or(|(_, best)| comparable > best) {
                winner = Some((id, comparable));
            }
        }
        (winner?.0 == wanted).then_some(BlacksmithChoice {
            effect_id: wanted,
            roll,
            group: group.key,
            needs_manual: group.smith_manual_cost != 0,
        })
    }

    /// An accepted offer changes a single slot and leaves the stored seed and
    /// counter in place. The caller binds any required manual to this character.
    pub fn blacksmith_commit(
        &self,
        before: &[u8; GENERATED_RECORD_BYTES],
        slot: usize,
        wanted: u16,
        player: PlayerState,
        grace_access: Option<u8>,
        learned_manuals: &[u16],
    ) -> Option<[u8; GENERATED_RECORD_BYTES]> {
        let choice = self.blacksmith_option(before, slot, wanted, player, grace_access)?;
        if choice.needs_manual && !learned_manuals.contains(&choice.group) {
            return None;
        }
        let mut after = *before;
        self.normalize_replacement(&mut after, slot, choice.effect_id, choice.roll)?;
        Some(after)
    }

    fn blacksmith_grace_option(
        &self,
        before: &[u8; GENERATED_RECORD_BYTES],
        slot: usize,
        wanted: u16,
        access: u8,
        roll: u8,
    ) -> Option<BlacksmithChoice> {
        if !(1..=5).contains(&access) {
            return None;
        }
        let limit = access - 1;
        let old = self.effect_row(u32_at(before, 0x38 + 24 * slot))?;
        if grace_tier(old) > limit {
            return None;
        }
        let mut candidates = Vec::new();
        for row in self
            .resource
            .effect
            .rows
            .chunks(self.resource.effect.row_size)
        {
            if u32_at(row, 0x1C) & 2 == 0
                || u16_at(row, 2) == u16_at(old, 2)
                || u32_at(row, 0x20) & 8 != 0
                || grace_tier(row) > limit
            {
                continue;
            }
            if self.group_of(row).is_some_and(|g| !g.smith_disabled) {
                candidates.push(u16_at(row, 0));
            }
        }
        let stored = u32_at(before, 0x20);
        let stride = (stored >> 16)
            .wrapping_mul(u32::from(before[0x30]))
            .wrapping_add(1);
        let mut seed = stored.wrapping_add(stride.wrapping_mul(u32::from(u16_at(before, 12))));
        for i in 0..7 {
            let at = 0x34 + 24 * i;
            seed = seed
                .wrapping_add(
                    u32_at(before, at + 4).wrapping_mul(u32::from(before[at + 12].min(100))),
                )
                .wrapping_add(100 * slot as u32);
        }
        let selected = random_int(&mut LcgStream::new(seed), candidates.len() as u32)? as usize;
        if candidates[selected] != wanted {
            return None;
        }
        let group = self.group_of(self.effect_row(u32::from(wanted))?)?;
        Some(BlacksmithChoice {
            effect_id: wanted,
            roll,
            group: group.key,
            needs_manual: group.smith_manual_cost != 0,
        })
    }
}
