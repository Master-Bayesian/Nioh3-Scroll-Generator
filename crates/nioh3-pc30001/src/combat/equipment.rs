//! Body, weapon, scroll, spirit and Soul Core assembly for one selected style.
//! The protected snapshot reader owns physical identity, role and uniqueness checks.
use super::{
    action::is_bare_handed,
    groups::{Groups, Omission, TierId, WornSets, BOTH_SPIRITS, REDUCTION},
    item::{Items, Record, Weapon},
    profile::{Actor, Spirit},
    tables::Tables,
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    Resources,
};

/// Individual per-weapon Mystic Dyad group IDs (`0x59A40C`, indices 0..16).
pub(super) const MYSTIC_DYAD: [u16; 16] = [
    0xe16d, 0x336f, 0x75b8, 0xb6e8, 0xfdda, 0xb932, 0x3b94, 0x87e3, 0x58fa, 0x337b, 0x6afb,
    0x5f71, 0x7321, 0xba9a, 0xb2c9, 0x8414,
];
pub(super) fn mystic_dyad_keys(family: u8, style: u8) -> Option<[u16; 3]> {
    if family >= 16 {
        return None;
    }
    Some([
        MYSTIC_DYAD[usize::from(family)],
        if style == 0 { 0xf0e7 } else { 0x8ce2 },
        0xafd5,
    ])
}

const FOREIGN_SCROLL: [u16; 19] = [
    0xf79f, 0x62cb, 0x17b4, 0xe16d, 0x75b8, 0xfdda, 0xb932, 0x87e3, 0x6afb, 0x7321, 0x3b94, 0x58fa,
    0x337b, 0x5f71, 0xba9a, 0x336f, 0xb6e8, 0xb2c9, 0x8414,
];
const MAGIC: [u32; 8] = [0, 0, 5, 7, 10, 15, 25, 40];

#[derive(Clone, Copy, Debug)]
struct Line {
    key: u16,
    value: u32,
    yin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    EmptyTail,
    Wide,
    Unknown,
    Value,
}

// Only after an exact alias lookup fails. The PC 3.1.1.0 equipment collectors
// ignore this zero-valued half-word tail. A valid zero-valued effect still matters.
fn missing_alias(kind: u8, effect: u16, prefix: u16, value: u32) -> Skipped {
    if matches!(kind, 1..=3 | 9) && effect == u16::MAX && prefix == 0 && value == 0 {
        Skipped::EmptyTail
    } else {
        Skipped::Unknown
    }
}

#[derive(Clone, Debug)]
pub struct Gear {
    pub id: u16,
    pub weapon: Option<Weapon>,
    pub permitted: bool,
    /// True for the five red-armor pieces carrying ord 282 +0xB0 bit 0x100 (Ii clan synergy).
    pub red_armor: bool,
    pub level: u16,
    pub plus: bool,
    pub flat: [u32; 2],
    yin_source: Option<(u16, u32)>,
    pub weight: u32,
    pub toughness: u32,
    pub marker: u16,
    pub marker_effect: u16,
    pub reinforcement: u16,
    pub omissions: [Option<Skipped>; 7],
    lines: Vec<Line>,
}
impl Gear {
    pub fn lines(&self) -> impl Iterator<Item = (u16, u32)> + '_ {
        self.lines.iter().map(|l| (l.key, l.value))
    }
    #[cfg(test)]
    pub(super) fn push_test_line(&mut self, key: u16, value: u32) {
        self.lines.push(Line {
            key,
            value,
            yin: false,
        });
    }
    fn build(items: &Items<'_>, r: &Resources, actor: &Actor, b: &Record) -> Result<Self> {
        let id = word(b, 0);
        let item = items.get(id)?;
        let kind = item[0x182];
        let flags = long(b, 0x18);
        let level = if flags & 0x200000 == 0 {
            word(b, 6).min(200)
        } else {
            0
        };
        let plus = flags & 0x80000 != 0;
        let permitted = !matches!(kind, 1..=3) || items.permitted(b)?;
        let mut gear = Self {
            id,
            weapon: None,
            permitted,
            red_armor: kind == 3 && (long(item, 0xb0) & 0x100 != 0),
            level,
            plus,
            weight: 0,
            toughness: 0,
            flat: [0; 2],
            yin_source: None,
            marker: 0,
            marker_effect: 0,
            reinforcement: if kind == 18 { 0 } else { word(b, 10) },
            omissions: [None; 7],
            lines: Vec::new(),
        };
        let mut magic = [0; 7];
        match kind {
            1 => gear.weapon = Some(items.weapon(b, false)?),
            2 => {}
            3 => {
                gear.flat[1] = items.armor(b)?;
                gear.weight = items.weight(b)?;
                gear.toughness = items.toughness(b)?;
            }
            9 => {
                gear.flat = items.core(b)?;
                gear.yin_source = Some(items.yin_source(b)?);
                let needs = items.core_requirements(b)?;
                magic[..2].copy_from_slice(&needs);
            }
            18 => gear.flat = items.scroll(b)?,
            _ => return Err(Issue::UnknownItem),
        }
        for (i, need) in magic.into_iter().enumerate() {
            let off = 0x38 + 24 * i;
            let effect = long(b, off);
            if matches!(effect, 0 | u32::MAX) {
                continue;
            }
            let prefix = word(b, off - 4);
            let value = long(b, off + 4);
            // Active scroll effects resolve by their full alias even with a blank prefix.
            // Never use a low-half match or the saved prefix as a replacement id.
            let Ok(effect) = u16::try_from(effect) else {
                gear.omissions[i] = Some(
                    if kind != 18 && effect == 0xffff0000 && prefix == 0 && value == 0 {
                        Skipped::EmptyTail
                    } else {
                        Skipped::Wide
                    },
                );
                continue;
            };
            let Ok(alias) = r.effect(effect) else {
                gear.omissions[i] = Some(missing_alias(kind, effect, prefix, value));
                continue;
            };
            let key = word(alias, 2);
            if key == 0 {
                continue;
            }
            let group = r.group(key).map_err(|_| Issue::UnknownItem)?;
            let side = word(group, 8);
            if side != 0 && gear.marker == 0 {
                gear.marker = side;
                gear.marker_effect = effect;
                continue;
            }
            if value > 1_000_000 && key != REDUCTION {
                gear.omissions[i] = Some(Skipped::Value);
                continue;
            }
            if !permitted
                || (matches!(kind, 1 | 2) && key == 0x8459)
                || (kind == 3 && key == 0xda05)
                || actor.attributes[6] < need
            {
                continue;
            }
            gear.lines.push(Line {
                key,
                value,
                yin: b[off + 10] & 0x20 != 0,
            });
        }
        Ok(gear)
    }
}

pub type Outfit<'a> = [Option<&'a Gear>; 30];

#[derive(Clone, Debug)]
pub struct Assembly {
    pub style: u8,
    pub weapon: Weapon,
    pub enhanced_attack_key: Option<u16>,
    pub red_count: u8,
    pub repeated: bool,
    pub(super) peer_spirit: bool,
    pub(super) secondary_mystic_active: bool,
    pub sets: [WornSets; 2],
    pub groups: Groups,
    pub attack: u32,
    pub unarmed: u32,
    pub unarmed_add: u32,
    pub defense: u32,
    pub weight: u32,
    pub toughness: u32,
    /// One effective casting slot per nonzero spell key.
    pub summon_sources: [Option<u32>; 6],
}

pub struct Builder<'a> {
    items: Items<'a>,
    pub r: &'a Resources,
    pub actor: &'a Actor,
    pub tables: &'a Tables,
    spirits: [Spirit; 2],
    pub unarmed_base: u32,
}
pub struct Family<'a> {
    pub style: u8,
    pub family: u8,
    model: &'a Builder<'a>,
    start: Groups,
    pub(super) secondary_mystic: Vec<(u16, u32)>,
}
/// PC 3.1.1.0 1B3E2A2..1B3E333. Yang keys and Yin keys are disjoint
/// in this version. Strictly higher rank wins, ties keep physical order.
pub fn summon_sources(yin: [Option<&Gear>; 6], magic: u32) -> [Option<u32>; 6] {
    let entries = std::array::from_fn::<_, 6, _>(|i| {
        let core = yin[i]?;
        let (key, rank) = core.yin_source?;
        (key != 0 && rank != 0 && magic >= MAGIC[i + 2]).then_some((key, rank, core.flat[0]))
    });
    std::array::from_fn(|i| {
        let (key, rank, attack) = entries[i]?;
        let displaced = entries.iter().enumerate().any(|(j, entry)| {
            entry.is_some_and(|(k, r, _)| k == key && (r > rank || (r == rank && j < i)))
        });
        (!displaced).then_some(attack)
    })
}

impl<'a> Builder<'a> {
    pub fn read(r: &'a Resources, t: &'a Tables, actor: &'a Actor) -> Result<Self> {
        let items = Items::read(r, actor.stage, actor.attributes)?;
        let unarmed_base = items.unarmed_base(actor.unarmed_level, actor.unarmed_upgrade)?;
        Ok(Self {
            items,
            r,
            tables: t,
            actor,
            spirits: [actor.spirit(t, 0)?, actor.spirit(t, 1)?],
            unarmed_base,
        })
    }
    pub(super) fn secondary_lines(&self, style: u8) -> &[(u16, u32)] {
        &self.spirits[1 - usize::from(style)].lines
    }
    pub fn item(&self, b: &Record) -> Result<Gear> {
        Gear::build(&self.items, self.r, self.actor, b)
    }
    pub fn select(&'a self, family: u8, style: u8) -> Result<Family<'a>> {
        let mut start = Groups::default();
        start.collect(
            self.r,
            &self.actor.attributes,
            &self.actor.skills(self.r, self.tables, style, family)?,
        )?;
        let secondary_mystic = self.actor.mystic_groups(self.tables, family, 1)?;
        Ok(Family {
            family,
            style,
            model: self,
            start,
            secondary_mystic,
        })
    }
}

fn increase(out: &mut u32, amount: u32) -> Result<()> {
    *out = out.checked_add(amount).ok_or(Issue::Range)?;
    Ok(())
}

impl Family<'_> {
    pub fn assemble(&self, outfit: &Outfit<'_>, hand: usize) -> Result<Assembly> {
        self.assemble_except(outfit, hand, None)
    }
    /// Isolate the marginal effect of exactly one granted tier, without altering gear.
    pub fn assemble_except(
        &self,
        outfit: &Outfit<'_>,
        hand: usize,
        exclude: Option<TierId>,
    ) -> Result<Assembly> {
        self.project(outfit, hand, exclude.map_or(Omission::None, Omission::Tier))
    }
    pub(super) fn project(
        &self,
        outfit: &Outfit<'_>,
        hand: usize,
        omit: Omission,
    ) -> Result<Assembly> {
        if hand > 1 {
            return Err(Issue::Eligibility);
        }
        let model = self.model;
        let r = model.r;
        let stats = &model.actor.attributes;
        let t = model.tables;
        let style = usize::from(self.style);
        let bare = is_bare_handed(self.family);
        let held = if bare {
            if outfit[style * 11 + hand].is_some() {
                return Err(Issue::Eligibility);
            }
            Weapon::bare_handed(self.family, model.unarmed_base)
        } else {
            let w = outfit[style * 11 + hand]
                .and_then(|x| x.weapon)
                .ok_or(Issue::Eligibility)?;
            if w.family != self.family {
                return Err(Issue::Eligibility);
            }
            w
        };
        let mut groups = self.start.clone();
        let mut sets = [WornSets::default(), WornSets::default()];
        let mut flat = [0; 2];
        let mut weight = 0u32;
        let mut toughness = 0u32;
        let mut red_count = 0u8;
        for page in [style, 1 - style] {
            let set = &mut sets[page];
            let active = page == style;
            for (i, slot) in outfit[11 * page..11 * page + 11].iter().enumerate() {
                let Some(item) = slot else { continue };
                // Native 0x314F80 / 0x316354 skip 0x316E5C and 0x316D2C when !permitted.
                if item.permitted && item.marker != 0 && (active || i != 10) {
                    set.add(t, item.marker, item.id, item.level, item.plus)?;
                }
                if active {
                    increase(&mut flat[0], item.flat[0])?;
                    increase(&mut flat[1], item.flat[1])?;
                    increase(&mut weight, item.weight)?;
                    increase(&mut toughness, item.toughness)?;
                    if (3..=7).contains(&i) && item.red_armor {
                        red_count += 1;
                    }
                }
                for (key, value) in item.lines() {
                    if key == REDUCTION && (active || i != 10) {
                        set.reduction = true;
                    }
                    let enabled = if active {
                        i >= 2 || i == hand || key == REDUCTION
                    } else {
                        i == 10 && FOREIGN_SCROLL.contains(&key)
                    };
                    if enabled {
                        groups.add(r, stats, key, value)?;
                    }
                }
            }
        }
        sets[style].reduction |= groups.lookup(REDUCTION).is_some();
        if omit == Omission::ActiveReduction {
            sets[style].reduction = false;
        }
        let mut repeated = false;
        for side in [style, 1 - style] {
            repeated |= sets[side].visit(t, side != style, |reward| {
                if omit == Omission::Tier(reward.id) {
                    return Ok(false);
                }
                groups.add(r, stats, reward.key, reward.raw)?;
                Ok(side != style && matches!((self.style, reward.key), (1, 0xcb4b) | (0, 0xd7bf)))
            })?;
        }
        // Native PC 3.1.1.0 0x317030 (317614..31769C): when a cross-style 5pc set
        // (0xCB4B / 0xD7BF) triggers the second 0x314F80 weapon pass, A40FA0 (scroll
        // flat attack) is NOT re-run, so active-page `flat[0]` is overwritten to 0
        // for BOTH armed weapons AND empty bare-handed slots (0, 1, 5), while later
        // Guardian Spirit and Yang Soul Core `flat[0]` additions survive. Only the
        // weapon scaling-mask remask requires an armed held weapon (`!bare`).
        let mut intrinsic = held.intrinsic;
        if repeated {
            if !bare {
                if let Some(peer) = outfit[11 * (1 - style) + hand].and_then(|x| x.weapon) {
                    intrinsic = held.remask(model.items.points(held.token, peer.mask)?)?;
                }
            }
            flat[0] = 0;
        }
        let mut peer_spirit = false;
        for (side, spirit) in model.spirits.iter().enumerate() {
            if side == style {
                increase(&mut flat[0], spirit.flat[0])?;
                increase(&mut flat[1], spirit.flat[1])?;
            }
            if side == style || groups.lookup(BOTH_SPIRITS).is_some() {
                peer_spirit |= side != style;
                groups.collect(r, stats, &spirit.lines)?;
            }
        }
        let summon_sources = summon_sources(std::array::from_fn(|i| outfit[i + 24]), stats[6]);
        for (i, cell) in outfit[22..].iter().enumerate() {
            let Some(core) = cell else { continue };
            if stats[6] < MAGIC[i] {
                continue;
            }
            if i < 2 {
                increase(&mut flat[0], core.flat[0])?;
                increase(&mut flat[1], core.flat[1])?;
            }
            for line in &core.lines {
                if i < 2 || line.yin {
                    groups.add(r, stats, line.key, line.value)?;
                }
            }
        }
        let mut secondary_mystic_active = false;
        if !self.secondary_mystic.is_empty() {
            if let Some(dyad_keys) = mystic_dyad_keys(self.family, self.style) {
                if dyad_keys.iter().any(|&k| groups.lookup(k).is_some()) {
                    secondary_mystic_active = true;
                    groups.collect(r, stats, &self.secondary_mystic)?;
                }
            }
        }
        let mut unarmed_add = flat[0];
        for k in [0x8459, 0x6a7c] {
            increase(&mut unarmed_add, groups.get(k))?;
        }
        let mut attack = intrinsic;
        increase(&mut attack, unarmed_add)?;
        increase(
            &mut attack,
            groups.get(if style == 0 { 0xf919 } else { 0x052d }),
        )?;
        // Native Unicorn verification: empty melee slot 0 receives style attack (0xF919/0x052D)
        // plus common flat attack (flat[0] + 0x8459 + 0x6A7C), NOT 0x8C47 or weapon family_keys.
        if !bare {
            increase(&mut attack, groups.get(0x8c47))?;
            if let Some(&key) = t.family_keys.get(&held.token) {
                increase(&mut attack, groups.get(key))?;
            }
        }
        let mut unarmed = model.unarmed_base;
        increase(&mut unarmed, unarmed_add)?;
        let enhanced_attack_key = if bare {
            None
        } else {
            t.enhanced_attack_keys.get(&held.token).copied()
        };
        Ok(Assembly {
            unarmed,
            style: self.style,
            weapon: held,
            enhanced_attack_key,
            red_count,
            repeated,
            peer_spirit,
            secondary_mystic_active,
            sets,
            groups,
            attack,
            unarmed_add,
            defense: flat[1],
            weight,
            toughness,
            summon_sources,
        })
    }
}

impl Assembly {
    /// Single source of truth for native PC 3.1.1.0 `0x317030` flat-attack survival:
    /// when a cross-style 5pc set (`0xCB4B` / `0xD7BF`) triggers the second `0x314F80`
    /// weapon pass, active-page `flat[0]` (`slot < 11`, including active Scroll slot `10`
    /// on both armed and bare-handed builds) is overwritten to `0`, while late Guardian
    /// Spirit and Yang Soul Core (`slot >= 11`) additions survive.
    #[inline]
    pub const fn flat_attack_survives(&self, slot: usize) -> bool {
        slot >= 11 || !self.repeated
    }
}

#[cfg(test)]
mod tail_tests {
    use super::{missing_alias, Skipped};

    #[test]
    fn unresolved_halfword_tail_is_narrow_and_never_applies_to_scrolls() {
        for kind in [1, 2, 3, 9] {
            assert_eq!(missing_alias(kind, 0xffff, 0, 0), Skipped::EmptyTail);
            assert_eq!(missing_alias(kind, 0xfffe, 0, 0), Skipped::Unknown);
            assert_eq!(missing_alias(kind, 0xffff, 1, 0), Skipped::Unknown);
            assert_eq!(missing_alias(kind, 0xffff, 0, 1), Skipped::Unknown);
        }
        assert_eq!(missing_alias(18, 0xffff, 0, 0), Skipped::Unknown);
    }
}
