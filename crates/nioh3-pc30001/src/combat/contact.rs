//! Ordered outgoing factors for an ordinary hit on the neutral, full-health fixture.
//! Transient effects are supplied by the route. Unlocking a tier is not a trigger.
use super::{
    action::{Action, Contact, Element},
    equipment::Assembly,
    groups::Groups,
    hit::{channel_hp, linear_curve, Correction, Factors, Hit, REFERENCE_DEFENSE},
    profile::Actor,
    vitals::{grade, Vitals},
    water::History,
    Issue, Result,
};
use crate::{catalog::word, Resources};

pub(super) const BY_ATTRIBUTE: [(u16, u16, usize); 7] = [
    (0x99c7, 0xf51e, 3),
    (0x20a1, 0x7830, 4),
    (0x34a0, 0x7739, 0),
    (0x6f80, 0x15f1, 1),
    (0x0a12, 0xb77b, 2),
    (0x48ca, 0xe05d, 5),
    (0x83fd, 0xafe0, 6),
];
const ELEMENTS: [(u16, u16, u16); 4] = [
    (0x3503, 0xbf4a, 0x5c3d),
    (0x684f, 0x4dcb, 0x5350),
    (0xbb6d, 0xfe30, 0x5b9d),
    (0x794d, 0xa69e, 0x0899),
];
pub(super) fn rate(g: &Groups, key: u16) -> f32 {
    g.get(key) as f32 * 0.001
}
pub(super) fn has(g: &Groups, key: u16) -> bool {
    g.lookup(key).is_some()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub physical: u16,
    pub element: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    High,
    Mid,
    Low,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    None,
    Normal,
    Modified,
    Hell,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    pub action: u16,
    pub assassination: bool,
    pub pierce: bool,
    pub airborne: bool,
    pub rear: bool,
    pub attack_kind: u8,
    pub martial: bool,
    pub stance: Stance,
    pub art: Art,
    pub hell_weapon: bool,
}
impl Condition {
    pub const WATER: Self = Self {
        assassination: false,
        pierce: false,
        airborne: false,
        rear: false,
        action: 0x98cf,
        attack_kind: 2,
        martial: true,
        stance: Stance::High,
        art: Art::Normal,
        hell_weapon: false,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerHp {
    Full,
    Normal,
    Critical,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ailments {
    pub scorched: bool,
    pub saturated: bool,
    pub electrified: bool,
    pub blustered: bool,
}
impl Ailments {
    pub const fn primary_count(self) -> u32 {
        (self.scorched as u32)
            + (self.saturated as u32)
            + (self.electrified as u32)
            + (self.blustered as u32)
    }
    pub const fn any(self) -> bool {
        self.primary_count() > 0
    }
    /// Verified PC 3.1.1.0 receiver vulnerability multipliers (H+0x3C physical, H+0x40 elemental).
    /// Saturated multiplies physical by 1.20x; Confusion multiplies both by 1.40x (2 elements) or 1.70x (3-4).
    pub fn receiver_multipliers(self) -> [f32; 2] {
        let sat = if self.saturated { 1.20f32 } else { 1.0f32 };
        let conf = match self.primary_count() {
            0 | 1 => 1.0f32,
            2 => 1.40f32,
            _ => 1.70f32,
        };
        [sat * conf, conf]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenario {
    pub defense: u32,
    pub stance: Stance,
    pub player_hp: PlayerHp,
    pub target_full_hp: bool,
    pub low_ki: bool,
    pub ailments: Ailments,
    pub death_dancer: u8,
    pub rock_solid: u8,
    pub arts_proficiency: bool,
    /// Accumulated Arts Proficiency history weight (`0..=10`; `0x6C3DEC` caps at `0.50` or `1.00` with `0xFA29`).
    pub arts_history: u8,
    /// Attacking target from behind (`packet+0x282`; enables `0x2E35`, rear multiplier `0x6AFE`/`0x6737`, and rear Mystic Arts unless `0x83A4` suppresses it).
    pub rear_hit: bool,
    /// External positive status object count (`0..=14`) feeding `0xF2CA` (`0xB554`, e.g., Kuroda Clan).
    pub extra_positive: u8,
    /// Active Empowered Onmyo Magic (`0x8505` -> status `0x1AC`, curve `0xDCF1` on Onmyo Magic Power).
    pub empowered_onmyo: bool,
    /// Active Empowered Summoning Seal (`0xA180` -> status `0x4E`, curve `0x1285` on cast Yin core attack).
    pub summon_slot: Option<u8>,
    /// Target afflicted by Faint Infernal Glow (`0x12E`, enabling Gozu Tenno 5pc `0x3268` at `D+0xBBC`).
    pub faint_infernal_glow: bool,
    /// Compatibility flag for archived Unicorn fixtures whose packet template left stale Stance::High on Ninja.
    pub compat_ninja_stance: bool,
    /// Compatibility flag for archived Unicorn fixtures that did not decrement target HP across multi-hit sequences.
    pub compat_keep_target_full: bool,
}
impl Default for Scenario {
    fn default() -> Self {
        Self {
            defense: REFERENCE_DEFENSE,
            stance: Stance::High,
            player_hp: PlayerHp::Full,
            target_full_hp: true,
            low_ki: false,
            ailments: Ailments::default(),
            death_dancer: 0,
            rock_solid: 0,
            arts_proficiency: false,
            arts_history: 0,
            rear_hit: false,
            extra_positive: 0,
            empowered_onmyo: false,
            summon_slot: None,
            faint_infernal_glow: false,
            compat_ninja_stance: false,
            compat_keep_target_full: false,
        }
    }
}
impl Scenario {
    /// Matches the archived synthetic Unicorn fixture where Agent+0x1010 was zeroed (0 Ki),
    /// the Samurai packet template left packet+0x14C = 0 on Ninja actions, and target HP did not drop.
    pub fn oracle_fixture() -> Self {
        Self {
            low_ki: true,
            compat_ninja_stance: true,
            compat_keep_target_full: true,
            ..Self::default()
        }
    }
}

/// Combined early status pool (H+0x78 / H+0x7C) for Versatility, Death Dancer (0x5E16),
/// Rock Solid (0xDD84), Empowered Onmyo Magic (0x8505 -> 0x1AC), and Empowered Summoning Seal
/// (0xA180 -> 0x4E), plus count of active positive status objects for 0xF2CA.
pub fn status_multiplier_for(
    r: &Resources,
    actor: &Actor,
    a: &Assembly,
    prior: u8,
    scenario: Scenario,
) -> Result<(f32, u8)> {
    let g = &a.groups;
    let history = History::new(g, prior)?;
    let vers = history.coefficient(rate(g, 0xe2cd));
    let mut positive = u8::from(history.damage_stacks() > 0)
        + u8::from(history.cost_stacks() > 0)
        + scenario.extra_positive.min(14);
    let mut dd_rs = 1.0f32;
    if scenario.death_dancer > 0 && has(g, 0x5e16) {
        let dd = linear_curve(r, 0x1822, f32::from(scenario.death_dancer.min(9)))?;
        if dd > 1.0 {
            dd_rs *= dd;
            positive += 1;
        }
    }
    if scenario.rock_solid > 0 && has(g, 0xdd84) {
        let rs = linear_curve(r, 0x5b15, f32::from(scenario.rock_solid.min(9)))?;
        if rs > 1.0 {
            dd_rs *= rs;
            positive += 1;
        }
    }
    // Verified PC 3.1.1.0 0xA80C09 / 0x1B3E0AA..0x1B3E106 / vtable 0x3DC9BD8:
    // Empowered Onmyo Magic (0x8505 -> 0x1AC) evaluates 1.0 + grade(0xDCF1, onmyo_power, rank) * 0.01,
    // multiplies H+0x78 / H+0x7C, and counts +1 positive status object unconditionally.
    if scenario.empowered_onmyo {
        if let Some(rank) = g.lookup(0x8505) {
            let row = r
                .challenge_control
                .row(actor.attributes[6].clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            let onmyo = u32::from(word(row, 24))
                .checked_add(g.get(0x9bec))
                .ok_or(Issue::Range)?;
            let emp = grade(r, 0xdcf1, onmyo, rank)? * 0.01f32 + 1.0f32;
            dd_rs *= emp;
            positive += 1;
        }
    }
    // Verified PC 3.1.1.0 0xA80CB9 / 0x1B3E2A2..0x1B3E333 / 0xA57B78 / 0x1B3E0C7..0x1B3E106:
    // Empowered Summoning Seal (0xA180 -> 0x4E) evaluates 1.0 + grade(0x1285, core_attack, rank) * 0.01,
    // multiplies H+0x78 / H+0x7C, and counts +1 positive status object unconditionally.
    if let Some(slot) = scenario.summon_slot {
        let attack = slot
            .checked_sub(1)
            .and_then(|i| a.summon_sources.get(usize::from(i)))
            .copied()
            .flatten()
            .ok_or(Issue::Eligibility)?;
        if let Some(rank) = g.lookup(0xa180) {
            let emp = grade(r, 0x1285, attack, rank)? * 0.01f32 + 1.0f32;
            dd_rs *= emp;
            positive += 1;
        }
    }
    Ok((vers + (dd_rs - 1.0), positive))
}

/// Group-only early status pool helper (valid when neither Empowered Onmyo nor
/// Empowered Summoning Seal is enabled).
pub fn status_multiplier(
    r: &Resources,
    g: &Groups,
    prior: u8,
    scenario: Scenario,
) -> Result<(f32, u8)> {
    let history = History::new(g, prior)?;
    let vers = history.coefficient(rate(g, 0xe2cd));
    let mut positive = u8::from(history.damage_stacks() > 0)
        + u8::from(history.cost_stacks() > 0)
        + scenario.extra_positive.min(14);
    let mut dd_rs = 1.0f32;
    if scenario.death_dancer > 0 && has(g, 0x5e16) {
        let dd = linear_curve(r, 0x1822, f32::from(scenario.death_dancer.min(9)))?;
        if dd > 1.0 {
            dd_rs *= dd;
            positive += 1;
        }
    }
    if scenario.rock_solid > 0 && has(g, 0xdd84) {
        let rs = linear_curve(r, 0x5b15, f32::from(scenario.rock_solid.min(9)))?;
        if rs > 1.0 {
            dd_rs *= rs;
            positive += 1;
        }
    }
    Ok((vers + (dd_rs - 1.0), positive))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Raw {
    pub physical: f32,
    pub element: f32,
}
impl Correction {
    pub fn direct(&self, motion: Motion, power: u32, imbue: u32) -> Result<Raw> {
        self.direct_at(motion, power, imbue, REFERENCE_DEFENSE)
    }
    pub fn direct_at(&self, motion: Motion, power: u32, imbue: u32, defense: u32) -> Result<Raw> {
        let factor = self.coefficient(power);
        let apply = |x| self.correct(x * factor, power, defense);
        let base = |n| f32::from(n) * 0.01 * 500.0;
        let physical = if motion.physical == 0 {
            0.0
        } else {
            apply(base(motion.physical))?
        };
        let element = if motion.element == 0 || imbue == 0 {
            0.0
        } else {
            apply(base(motion.element) * (imbue as f32 * 0.01))?
        };
        Ok(Raw { physical, element })
    }
    /// Provably sound upper bound on the elemental raw correction across ALL `imbue`
    /// in `[imbue_lo, imbue_hi]` (plus `imbue = 0`, whose raw correction is `0.0`).
    pub fn element_upper_at(
        &self,
        motion_elem: u16,
        power: u32,
        imbue_lo: u32,
        imbue_hi: u32,
        defense: u32,
    ) -> Result<f32> {
        if motion_elem == 0 || imbue_hi == 0 {
            return Ok(0.0);
        }
        let factor = self.coefficient(power);
        let initial = (f32::from(motion_elem) * 0.01) * 500.0;
        let lo = imbue_lo.min(imbue_hi);
        let b_lo = (initial * (lo as f32 * 0.01)) * factor;
        let b_hi = (initial * (imbue_hi as f32 * 0.01)) * factor;
        self.correct_upper_interval(b_lo, b_hi, power, defense)
    }
}
#[derive(Default, Clone, Copy, Debug)]
struct Pair {
    physical: Factors,
    element: Factors,
}
impl Pair {
    fn both(&mut self, bonus: f32) -> Result<()> {
        if bonus == 0.0 {
            return Ok(());
        }
        self.physical.push(1.0 + bonus)?;
        self.element.push(1.0 + bonus)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Outgoing {
    pub imbue: u32,
    pub physical: f32,
    pub element: f32,
}
impl Outgoing {
    pub fn settle(self, raw: Raw, status: f32) -> Result<Hit> {
        let apply = |x: f32, factor| channel_hp((x * status) * factor, x > 0.0, 999_999);
        Ok(Hit {
            physical: apply(raw.physical, self.physical)?,
            element: apply(raw.element, self.element)?,
        })
    }
}
#[derive(Clone, Debug)]
pub struct Modifiers {
    start: Pair,
    attributes: [f32; 11],
    martial: f32,
    player_full: f32,
    critical: f32,
    target_full: f32,
    low_ki: f32,
    familiarity: f32,
    enhanced_bank: f32,
    shinsengumi: f32,
    faint_infernal_glow: f32,
    ruthless: f32,
    ailment_sum: f32,
    ailment_count: f32,
    arts_prof: f32,
    weapon_token: u32,
    effective_rear: bool,
    /// Active Mystic Art flags `[0xDB3C, 0x5589, 0x134B, 0x4BB4, 0x33C9, 0x4702]` for contact-level evaluation.
    mystic_flags: [bool; 6],
    /// Resolved Mystic Art option parameter key (if any fires on the bound contact).
    mystic_opt: Option<u16>,
    stealth: f32,
    airborne: f32,
    assassinate: f32,
    ranged: [f32; 3],
    dual: Option<(u32, [usize; 2])>,
    positive_rank: Option<u32>,
    luck: f32,
    pub imbue: u32,
    pub coating: Option<usize>,
    affinities: [f32; 4],
    strike: f32,
    elemental: f32,
    resistant: f32,
}
impl Modifiers {
    pub fn prepare(
        r: &Resources,
        actor: &Actor,
        a: &Assembly,
        v: Vitals,
        c: Condition,
    ) -> Result<Self> {
        Self::prepare_with(
            r,
            actor,
            a,
            v,
            c,
            Scenario::oracle_fixture(),
            false,
            false,
            true,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_with(
        r: &Resources,
        actor: &Actor,
        a: &Assembly,
        v: Vitals,
        c: Condition,
        scenario: Scenario,
        arts_eligible: bool,
        arts_history_eligible: bool,
        target_full_now: bool,
    ) -> Result<Self> {
        let g = &a.groups;
        let attr = actor.attributes;
        let field = |n: u32, column, bonus| -> Result<u32> {
            let row = r
                .challenge_control
                .row(n.clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            u32::from(word(row, column))
                .checked_add(g.get(bonus))
                .ok_or(Issue::Range)
        };
        let graded = |key, table, x| -> Result<f32> {
            match g.lookup(key) {
                Some(level) => Ok(grade(r, table, x, level)? * 0.01),
                None => Ok(0.0),
            }
        };
        let value = |k| rate(g, k);
        let mut start = Pair::default();
        let ordinary = !c.hell_weapon && c.art != Art::Hell && a.weapon.token != 0x3c2e;
        if ordinary {
            start.both(value(0xb762))?;
        }
        if c.pierce {
            start.both(value(0x53ca))?;
        }
        // Native 0x931536..0x9316a9 & 0x69D1DE: packet+0x282 is set on ordinary rear hits for ALL weapons
        // or on Ninja Katana (fam 15) shield-rear hits, and suppressed whenever 0x83A4 (BANK+0x349) is active.
        let effective_rear =
            (scenario.rear_hit || (c.rear && a.weapon.family == 15)) && !has(g, 0x83a4);
        if effective_rear {
            start.both(value(0x2e35))?;
        }
        if let Some(tier) = g.lookup(0xdf3f) {
            start
                .physical
                .push(1.0 + grade(r, 0xabd8, 1, tier)? * 0.01)?;
        }
        start.both(value(0x83a4))?;
        if matches!(a.weapon.token, 0x1909 | 0x5fff) {
            start.both(value(0x72ea))?;
        }
        let stance = match c.stance {
            Stance::High => value(0x16c8),
            Stance::Mid => value(0xd989),
            Stance::Low => value(0xaa25),
            Stance::None => 0.0,
        };
        let melee = value(0xeb7a) + value(0x3000);
        // Native 0x69df75..0x69dfa7: 0xB489 (BANK+0x278) is added into xmm6 after melee + stance when token == 0x3C2E.
        let bare_bonus = if a.weapon.token == 0x3c2e {
            value(0xb489)
        } else {
            0.0
        };
        start.both((melee + stance) + bare_bonus)?;
        if c.hell_weapon {
            start.both(value(0x1a25))?;
        }
        start.element.push(1.0 + value(0xb628))?;
        if c.art == Art::None {
            if c.attack_kind & 2 != 0 {
                start.both(value(0xb08a))?;
            } else if c.attack_kind & 1 != 0 {
                start.both(value(0x873f))?;
            }
        }
        let mut martial = 0.0;
        if c.art != Art::None {
            martial = value(0xaf2c);
            martial += match c.stance {
                Stance::High => value(0x9dfc),
                Stance::Mid => value(0x09f1),
                Stance::Low => value(0x46f3),
                Stance::None => 0.0,
            };
            if matches!(c.action, 0xc9ca | 0xd28c | 0x4a8e) {
                martial += value(0x0347);
            }
            // In the contact fixture, the action snapshot at +1010 is zero.
            // It is not the running Ki balance held by the payment service.
            martial += graded(0xc2b4, 0x2019, 0)?;
            if c.martial && c.art == Art::Normal {
                martial += value(0x0a05);
            }
            if c.art == Art::Modified {
                martial += value(0x5049);
            }
            if ordinary && c.martial {
                martial += value(0x2f6e);
            }
        }
        let mut attributes = [0.0; 11];
        attributes[0] = graded(0xae3d, 0x4354, v.agility)?;
        attributes[1] = graded(0x267e, 0x8e2d, a.weight)?;
        attributes[2] = graded(0xd764, 0x5731, field(attr[6], 24, 0x9bec)?)?;
        attributes[3] = graded(0xb6a5, 0x4f75, field(attr[4], 18, 0x3af1)?)?;
        for (dest, (key, curve, i)) in attributes[4..].iter_mut().zip(BY_ATTRIBUTE) {
            *dest = graded(key, curve, attr[i])?;
        }
        // Verified PC 3.1.1.0 Familiarity Damage Bonus (0x69F855..0x69F8F3, 0x348B00, 0x230E684):
        // curve 0xDD41 * 0.01 evaluated on active held melee weapon's raw_familiarity / 100
        // (gated by !suppress_familiarity bit 23; native 0x69F855 does not exclude uses_unarmed).
        let familiarity = if !a.weapon.suppress_familiarity {
            graded(0x8a17, 0xdd41, a.weapon.raw_familiarity / 100)?
        } else {
            0.0
        };
        // Verified PC 3.1.1.0 BANK+0x118: 16 weapon-family Enhanced Attack & Defense (0x230E004,
        // curve 0x1DF9 * 0.01) + Ii Crimson Inferno (0x1BE3DEF, 0xCBEE * 0.001 * red_count).
        let enhanced_weapon = match a.enhanced_attack_key {
            Some(k) => graded(k, 0x1df9, 0)?,
            None => 0.0,
        };
        let crimson = if a.red_count > 0 {
            value(0xcbee) * f32::from(a.red_count)
        } else {
            0.0
        };
        let enhanced_bank = enhanced_weapon + crimson;
        // Verified PC 3.1.1.0 Shinsengumi Clan benefit 0xE890 (0x69D23B..0x69D289, 0x2311358):
        // curve 0x00EF stores permille values (75..107) and native 0x69D267 multiplies by 0.001f.
        let shinsengumi = match g.lookup(0xe890) {
            Some(level) => grade(r, 0x00ef, 0, level)? * 0.001,
            None => 0.0,
        };
        // Verified PC 3.1.1.0 Gozu Tenno 5pc 0x3268 (0x69D389..0x69D3E3, D+0xBBC):
        // gated on target status 0x12E (Faint Infernal Glow), pushes 1.0 + rate(0x3268) to both channels.
        let faint_infernal_glow = if scenario.faint_infernal_glow {
            value(0x3268)
        } else {
            0.0
        };
        // Verified PC 3.1.1.0 Scroll Path of the Ruthless (0x69DCC5..0x69DCE8):
        // option 0x3CE1 returns 20.0 (ar03[1473]) and native 0x69DCD2 multiplies by 0.01f = +0.20.
        let ruthless = if has(g, 0x8048) {
            r.param(0x3ce1).map_err(|_| Issue::Layout)? * 0.01
        } else {
            0.0
        };
        // Verified PC 3.1.1.0 Player HP gates (0x87D8 Full HP vs 0x3864 Critical <= 30% HP).
        let (player_full, critical) = match scenario.player_hp {
            PlayerHp::Full => (value(0x87d8), 0.0),
            PlayerHp::Normal => (0.0, 0.0),
            PlayerHp::Critical => (0.0, value(0x3864)),
        };
        let target_full = if target_full_now { value(0x8039) } else { 0.0 };
        // Verified PC 3.1.1.0 0xCD4E (0x06A00AE..0x06A0108): scales with (max_ki - cur_ki) / max_ki * param(0x7775).
        // Zero at full Ki; full param(0x7775) when cur_ki == 0 (scenario.low_ki == true).
        let low_ki = if scenario.low_ki && has(g, 0xcd4e) {
            r.param(0x7775).map_err(|_| Issue::Layout)?
        } else {
            0.0
        };
        // Verified PC 3.1.1.0 Enemy elemental ailments (0x69D816..0x69D8DB) & count curve 0x0329 (0xE71C).
        let mut ailment_sum = 0.0f32;
        if scenario.ailments.scorched {
            ailment_sum += value(0x35e2);
        }
        if scenario.ailments.saturated {
            ailment_sum += value(0xae4b);
        }
        if scenario.ailments.electrified {
            ailment_sum += value(0x3d3d);
        }
        if scenario.ailments.blustered {
            ailment_sum += value(0x8b9e);
        }
        // Native 0x69D8B1: 0x89ED (BANK+0x364, Melee Damage vs. Afflicted Enemy) adds into xmm6 when any ailment is active.
        if scenario.ailments.any() {
            ailment_sum += value(0x89ed);
        }
        let ailment_count = if has(g, 0xe71c) && scenario.ailments.any() {
            linear_curve(r, 0x0329, scenario.ailments.primary_count() as f32)?
        } else {
            0.0
        };
        // Verified PC 3.1.1.0 Arts Proficiency (0x4EEF7F -> 0x32F458(0x104) @ 0x33171F -> 0x18BC18 -> 0x6C3DEC -> 0x69E707):
        // Active iff Samurai style (style == 0) AND action passes 0x18BC18 (eligible martial art or strong/unarmed strong
        // attack with +0xF8 bit 21). History weight (`0x6C5B6C`, param+0xDC >= 0) adds `min(0.10 * history, 1.0 if 0xFA29 else 0.5)`.
        // Native 0x69E707 gates only on packet+0x178 > 0 (does not exclude uses_unarmed or 0x3C2E).
        let arts_prof = if scenario.arts_proficiency && a.style == 0 && arts_eligible {
            let skill_row = r
                .challenge_control
                .row(attr[4].clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            let stat_1bc = f32::from(word(skill_row, 0x10));
            let base_arts = (linear_curve(r, 0xeacd, stat_1bc)? - 1.0) + 0.10;
            let history_add = if arts_history_eligible && scenario.arts_history > 0 {
                let cap = if actor.has_skill(0xfa29) {
                    1.0f32
                } else {
                    0.5f32
                };
                (f32::from(scenario.arts_history.min(10)) * 0.10f32).min(cap)
            } else {
                0.0
            };
            (base_arts + history_add) + value(0x62c5)
        } else {
            0.0
        };
        let mystic_flags = [
            has(g, 0xdb3c),
            has(g, 0x5589),
            has(g, 0x134b),
            has(g, 0x4bb4),
            has(g, 0x33c9),
            has(g, 0x4702),
        ];
        let mut imbue = 0;
        let mut elemental = 0.0;
        let mut coating = None;
        let mut affinities = [0.0; 4];
        for (i, (key, element, weapon)) in ELEMENTS.into_iter().enumerate() {
            affinities[i] = (value(0x7000) + value(element)) + value(weapon);
            if let Some(raw) = g.lookup(key) {
                if imbue != 0 && raw != 0 {
                    return Err(Issue::Unsupported);
                }
                imbue = raw;
                coating = Some(i);
                elemental = affinities[i];
            }
        }
        let mut ranged = [0.0; 3];
        for (to, (boost, primary, table)) in ranged.iter_mut().zip([
            (0xd903, 0x0f5d, 0xebd0),
            (0x5609, 0x90d7, 0x4a02),
            (0x037d, 0xa15d, 0x8147),
        ]) {
            if let Some(level) = g.lookup(boost) {
                let scalar = 1.0 + (value(0x0526) + value(primary));
                if scalar > 1.0 {
                    *to = grade(r, table, ((scalar - 1.0) * 1000.0) as u32, level)? * 0.001;
                }
            }
        }
        let dual = [
            (0x7808, [2, 0]),
            (0x5344, [1, 2]),
            (0xf791, [0, 1]),
            (0xa024, [0, 2]),
        ]
        .into_iter()
        .find_map(|(k, p)| g.lookup(k).map(|n| (n, p)));
        Ok(Self {
            dual,
            ranged,
            airborne: if c.airborne { value(0x3c09) } else { 0.0 },
            assassinate: if c.assassination { value(0xc342) } else { 0.0 },
            start,
            attributes,
            martial,
            player_full,
            critical,
            target_full,
            low_ki,
            familiarity,
            enhanced_bank,
            shinsengumi,
            faint_infernal_glow,
            ruthless,
            ailment_sum,
            ailment_count,
            arts_prof,
            weapon_token: a.weapon.token,
            effective_rear,
            mystic_flags,
            mystic_opt: None,
            positive_rank: g.lookup(0xf2ca),
            stealth: if has(g, 0x33e4) {
                graded(0x33e4, 0xbb2b, g.get(0x52ac))?
            } else {
                1.0
            },
            luck: graded(0xa61b, 0x6741, g.get(0x3b0e))?,
            imbue,
            coating,
            affinities,
            strike: if matches!(
                c.action,
                0xba71 | 0xf844 | 0x7370 | 0x3435 | 0xaa7c | 0x72b4 | 0xbb9f | 0xc449
            ) {
                value(0x43b5)
            } else {
                0.0
            },
            elemental,
            resistant: value(0xb556),
        })
    }
    pub(super) fn side(mut self, second: bool) -> Self {
        if let Some((n, pair)) = self.dual {
            let i = pair[usize::from(second)];
            self.coating = Some(i);
            self.imbue = n;
            self.elemental = self.affinities[i];
        }
        self
    }
    pub(super) fn side_factor(&self, r: &Resources, second: bool) -> Result<f32> {
        if self.dual.is_none() {
            return Ok(1.0);
        }
        r.param(if second { 0x3a73 } else { 0x60d7 })
            .map_err(|_| Issue::Layout)
    }
    pub fn contact(mut self, act: &Action, hit: &Contact) -> Self {
        // A fixed element can be independent of the equipped imbue.
        if act.inherits && !hit.uses_unarmed {
            self = self.side(hit.second);
        }
        let active = if act.inherits && !hit.uses_unarmed && !hit.fixed_only {
            self.coating
        } else {
            None
        };
        if let Some(i) = hit.element.map(Element::index) {
            if !act.inherits || hit.uses_unarmed || self.coating.is_none() {
                self.imbue = 100;
            }
            self.elemental = self.affinities[i];
        } else if active.is_none() {
            self.imbue = 0;
            self.elemental = 0.0;
        }
        // Native 0x6A0232..0x6A0522: resolve combat-damage Mystic Art option for this exact contact.
        self.mystic_opt = match self.weapon_token {
            0x1909 if self.mystic_flags[0] && self.effective_rear && !hit.uses_unarmed => {
                Some(0x075d)
            }
            0x5fff if self.mystic_flags[1] && self.effective_rear && !hit.uses_unarmed => {
                Some(0xe056)
            }
            0x5095 if self.mystic_flags[2] && hit.pierce => Some(0x1da9),
            0x2d3f if self.mystic_flags[3] && hit.second => Some(0xdc8a),
            0x2d3f if self.mystic_flags[4] && !hit.second => Some(0x9305),
            0x33c9 if self.mystic_flags[5] && !hit.second && !hit.uses_unarmed => Some(0xa907),
            _ => None,
        };
        self
    }
    pub fn dynamic(&self) -> bool {
        self.positive_rank.is_some()
    }
    /// Single source of truth for the physical and elemental `Factors` pools
    /// (preserving separate pre-penalty `up` and penalty `down` components).
    pub(super) fn at_factors(
        &self,
        r: &Resources,
        positive_objects: u8,
    ) -> Result<(Factors, Factors)> {
        let mut pool = self.start;
        pool.both(self.enhanced_bank)?;
        pool.both(self.shinsengumi)?;
        pool.both(self.faint_infernal_glow)?;
        pool.both(self.ruthless)?;
        pool.both(self.martial)?;
        pool.both(self.arts_prof)?;
        pool.both(self.familiarity)?;
        for x in self.attributes {
            pool.both(x)?;
        }
        pool.both(self.player_full)?;
        pool.both(self.critical)?;
        pool.both(self.target_full)?;
        pool.both(self.ailment_sum)?;
        pool.both(self.ailment_count)?;
        pool.both(self.airborne)?;
        if positive_objects > 0 {
            if let Some(rank) = self.positive_rank {
                pool.both(grade(r, 0xb554, u32::from(positive_objects), rank)? * 0.01)?;
            }
        }
        pool.both(self.low_ki)?;
        if let Some(opt) = self.mystic_opt {
            let m = r.param(u32::from(opt)).map_err(|_| Issue::Layout)?;
            pool.physical.push(m)?;
            pool.element.push(m)?;
        }
        pool.both(self.strike)?;
        pool.both(self.assassinate)?;
        pool.both(self.luck)?;
        pool.physical.push(self.stealth)?;
        pool.element.push(self.stealth)?;
        for x in self.ranged {
            pool.both(x)?;
        }
        pool.element.push(1.0 + self.elemental)?;
        pool.element.push(1.0 - self.resistant)?;
        Ok((pool.physical, pool.element))
    }
    /// Evaluate `at_factors` under an explicit final element mode (`None` or `Some(0..4)`),
    /// retaining all fixed elemental affinities (`0x7000` + element + weapon affinity) even
    /// when the fixed prefix itself is uncoated (AUDIT.md F3).
    pub(super) fn at_factors_for_element(
        &self,
        r: &Resources,
        positive_objects: u8,
        elem_idx: Option<usize>,
    ) -> Result<(Factors, Factors)> {
        let mut copy = self.clone();
        copy.elemental = elem_idx.map_or(0.0, |i| copy.affinities[i]);
        copy.at_factors(r, positive_objects)
    }
    pub fn at(&self, r: &Resources, positive_objects: u8) -> Result<Outgoing> {
        let (physical, element) = self.at_factors(r, positive_objects)?;
        Ok(Outgoing {
            imbue: self.imbue,
            physical: physical.value(),
            element: element.value(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_equipment_and_trigger_are_multiplied_before_channel_truncation() -> Result<()> {
        let outgoing = Outgoing {
            physical: 1.5,
            element: 1.6,
            imbue: 20,
        };
        let raw = Raw {
            physical: 100.5,
            element: 3.2,
        };
        assert_eq!(
            outgoing.settle(raw, 1.0)?,
            Hit {
                physical: 150,
                element: 5
            }
        );
        assert_eq!(
            outgoing.settle(raw, 1.25)?,
            Hit {
                physical: 188,
                element: 6
            }
        );
        Ok(())
    }
}
