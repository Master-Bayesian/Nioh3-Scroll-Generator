use super::*;

/// Prepared once per forecast. Order in this vector is the native lottery order.
pub struct ShrineMenu {
    rows: Vec<(SoulCoreOfferCandidate, Group, bool)>,
    groups: HashMap<u16, Group>,
    caps: [u8; 32],
    rarity: Vec<u8>,
    seed: u32,
    pub editable: u8,
    /// Occupied random positions whose marker and actual effect row agree.
    /// Already held effects need not be currently unlocked for reroll.
    pub held_stars: u8,
    pub star_limit: u8,
    pub stars: Vec<u16>,
}

impl EquipmentGenerator<'_> {
    pub fn shrine_menu(
        &self,
        record: &[u8; GENERATED_RECORD_BYTES],
        player: PlayerState,
        unlocked: &[u16],
    ) -> Option<ShrineMenu> {
        let id = u16_at(record, 0);
        let grade = record[0x30];
        let item = self.item_row(id)?;
        if item[0x182] != SOUL_CORE_MODE {
            return None;
        }
        let caps = self.prepare(id, grade, player).ok()?.caps;
        let column = usize::from(u16_at(item, 0x15c));
        if column >= 64 {
            return None;
        }
        let mut menu = ShrineMenu {
            rows: Vec::new(),
            groups: HashMap::new(),
            caps,
            rarity: self.resource.rarity_roll.row(usize::from(grade))?.to_vec(),
            seed: u32_at(record, 0x20),
            editable: 0,
            held_stars: 0,
            star_limit: match grade {
                0 | 1 => 0,
                2 => 1,
                3..=5 => 2,
                _ => return None,
            },
            stars: Vec::new(),
        };
        for slot in 0..7 {
            let off = 0x34 + slot * 24;
            let raw = u32_at(record, off + 4);
            if raw == EMPTY_ENTRY {
                continue;
            }
            let effect = u16::try_from(raw).ok()?;
            if effect == u16::MAX {
                return None;
            }
            let row = self.effect_row(raw)?;
            menu.groups.insert(effect, self.group_of(row)?);
            // The Shrine excludes both innate positions even on edited records.
            if slot < 2 || [u16_at(item, 0x158), u16_at(item, 0x15a)].contains(&effect) {
                continue;
            }
            if menu.star_limit > 0 && record[off + 14] & 4 != 0 && u32_at(row, 0x20) & 8 != 0 {
                menu.held_stars |= 1 << slot;
            }
            if record[off + 13] & 64 == 0 && record[off + 14] & 3 == 0 {
                menu.editable |= 1 << slot;
            }
        }
        for row in self
            .resource
            .effect
            .rows
            .chunks_exact(self.resource.effect.row_size)
            .skip(1)
        {
            let flags = u32_at(row, 0x1c);
            if !EffectEnvironment::Standard.allows(flags, u32_at(item, 0xb0)) {
                continue;
            }
            let Some(group) = self.group_of(row) else {
                continue;
            };
            if group.key == 0 || !replacement_flags_allow(flags, unlocked.contains(&group.key)) {
                continue;
            }
            let weight = (f32::from(u16_at(row, 0x58 + column * 2))
                * 100.0
                * base_weight(row, player, grade, 0)) as u32;
            if weight == 0 {
                continue;
            }
            let effect_id = u16_at(row, 0);
            let star = u32_at(row, 0x20) & 8 != 0;
            if star && menu.star_limit > 0 {
                menu.stars.push(effect_id);
            }
            menu.groups.insert(effect_id, group);
            menu.rows.push((
                SoulCoreOfferCandidate {
                    effect_id,
                    group: group.key,
                    weight,
                },
                group,
                star,
            ));
        }
        menu.stars.sort_unstable();
        menu.stars.dedup();
        Some(menu)
    }
}

impl ShrineMenu {
    /// Test only permanent constraints. Mutable non-target slots may be cleared first.
    pub fn fits(&self, ids: &[u16; 7], held: u8, required: &[u16]) -> bool {
        let mut state = AffixState::new(self.caps.map(|n| Some(u16::from(n))));
        for (i, id) in ids.iter().enumerate() {
            if held & (1 << i) == 0 || *id == u16::MAX {
                continue;
            }
            let Some(g) = self.groups.get(id) else {
                return false;
            };
            if g.key != 0 {
                state.observe_group(i, Placement::Random, g.affix());
                state.consume_category(i, Placement::Random, g.category);
            }
        }
        for &id in required {
            let Some(g) = self.groups.get(&id) else {
                return false;
            };
            if !state.check(Placement::Random, g.affix()).allowed() {
                return false;
            }
            state.observe_group(7, Placement::Random, g.affix());
            state.consume_category(7, Placement::Random, g.category);
        }
        true
    }

    pub fn offers(
        &self,
        ids: &[u16; 7],
        stars: u8,
        slot: usize,
        counter: u16,
    ) -> Vec<SoulCoreOffer> {
        if slot >= 7 || self.editable & (1 << slot) == 0 {
            return vec![];
        }
        let mut keys = [0u16; 7];
        let mut masks = [0u32; 2];
        let mut caps = self.caps;
        for (i, id) in ids.iter().enumerate() {
            if *id == u16::MAX {
                continue;
            }
            let Some(g) = self.groups.get(id) else {
                return vec![];
            };
            keys[i] = g.key;
            if i == slot || g.key == 0 {
                continue;
            }
            masks[0] |= g.masks[0];
            masks[1] |= g.masks[1];
            if let Some(c) = caps.get_mut(usize::from(g.category)) {
                *c = c.saturating_sub(1);
            }
        }
        let full = (stars & !(1 << slot)).count_ones() >= u32::from(self.star_limit);
        let mut pool = Vec::with_capacity(self.rows.len());
        for &(candidate, g, star) in &self.rows {
            if (star && full)
                || keys.contains(&g.key)
                || masks[0] & g.masks[0] != 0
                || masks[1] & g.masks[1] != 0
                || caps.get(usize::from(g.category)) == Some(&0)
            {
                continue;
            }
            pool.push(candidate);
        }
        draw_soul_core_offers(pool, self.seed, counter, &self.rarity)
    }
}
