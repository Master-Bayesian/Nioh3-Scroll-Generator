//! One declared contact, with no interchange of animation branches or repeat counts.
use super::{
    action::{Action, Contact},
    contact::{Art, Modifiers, Outgoing, Raw, Scenario},
    equipment::Assembly,
    hit::{channel_hp, Correction, Hit},
    profile::Actor,
    vitals::Vitals,
    Issue, Result,
};
use crate::Resources;

#[derive(Clone, Copy, Debug)]
pub struct Direct {
    pub raw: Raw,
    pub terms: Outgoing,
    pub impact: f32,
    pub style: f32,
    pub rear: f32,
    pub dual: f32,
    pub skill: [f32; 2],
    pub receiver_vuln: [f32; 2],
    pub allow_min: [bool; 2],
    pub power: u32,
    pub enhanced: bool,
}
impl Direct {
    pub fn unrounded(&self, status: f32) -> [f32; 2] {
        let last = |skill| ((self.rear - 1.0) + skill) * self.style;
        let physical = (((self.raw.physical * status * self.impact) * self.terms.physical)
            * last(self.skill[0]))
            * self.receiver_vuln[0];
        let element = (((self.raw.element * status * self.terms.element) * self.dual)
            * last(self.skill[1]))
            * self.receiver_vuln[1];
        [physical, element]
    }
    pub fn settle(&self, status: f32) -> Result<Hit> {
        let [ph, el] = self.unrounded(status);
        Ok(Hit {
            physical: channel_hp(ph, self.allow_min[0], 999_999)?,
            element: channel_hp(el, self.allow_min[1], 999_999)?,
        })
    }
}
pub struct Model<'a> {
    pub r: &'a Resources,
    pub actor: &'a Actor,
    pub correction: &'a Correction,
}
impl Model<'_> {
    pub fn contact(
        &self,
        a: &Assembly,
        v: Vitals,
        action: &Action,
        hit: &Contact,
        positive: u8,
    ) -> Result<Direct> {
        self.contact_with(a, v, action, hit, positive, Scenario::default(), true)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn contact_with(
        &self,
        a: &Assembly,
        v: Vitals,
        action: &Action,
        hit: &Contact,
        positive: u8,
        scenario: Scenario,
        target_full_now: bool,
    ) -> Result<Direct> {
        let w = a.weapon;
        let source = if hit.uses_unarmed {
            a.unarmed
        } else {
            a.attack
        };
        let channel = if hit.uses_unarmed { 2 } else { w.impact };
        let mut condition = action.condition_for(
            a.style,
            scenario.stance,
            w.crucible,
            scenario.compat_ninja_stance,
        );
        condition.pierce = hit.pierce;
        let modifiers = Modifiers::prepare_with(
            self.r,
            self.actor,
            a,
            v,
            condition,
            scenario,
            action.arts_eligible,
            action.arts_history_eligible,
            target_full_now && scenario.target_full_hp,
        )?;
        let dual = if action.inherits {
            modifiers.side_factor(self.r, hit.second)?
        } else {
            1.0
        };
        let bound = modifiers.contact(action, hit);
        let active_element = hit.element.is_some()
            || (action.inherits && !hit.uses_unarmed && !hit.fixed_only && bound.coating.is_some());
        let terms = bound.at(self.r, positive)?;
        let raw = self
            .correction
            .direct_at(hit.motion, source, terms.imbue, scenario.defense)?;
        let style = if a.style == 1 && !hit.ignore_style {
            self.r.param(0xa50e).map_err(|_| Issue::Layout)?
        } else {
            1.0
        };
        let impact = if hit.impact == 2 || (hit.impact == 1 && channel == 2) {
            0.8
        } else {
            1.0
        };
        let enhanced = action.art.enhanced(w.enhanced);
        let has = |k| a.groups.lookup(k).is_some();
        let param = |k| self.r.param(k).map_err(|_| Issue::Layout);
        let effective_rear =
            (scenario.rear_hit || (action.shield_rear && w.family == 15)) && !has(0x83a4);
        let shield_only = !scenario.rear_hit && action.shield_rear && w.family == 15;
        let rear = if effective_rear {
            let base_rear = param(if a.style == 1 && !hit.ignore_style {
                0x6737
            } else {
                0x6afe
            })?;
            if shield_only {
                (base_rear * param(0x7717)?).max(1.0)
            } else {
                base_rear
            }
        } else {
            1.0
        };
        let skill = if action.art.kind == Art::Hell {
            let value = self
                .r
                .bonus_value(0x4058, w.familiarity - 1, u16::from(w.rarity))
                .map_err(|_| Issue::Layout)?;
            [value, 1.0]
        } else if enhanced && action.art.hp {
            [self.r.param(0xb6ec).map_err(|_| Issue::Layout)?; 2]
        } else {
            [1.0; 2]
        };
        // Native 0x6A4101..0x6A4901: minimum 1 HP gates on motion/active element presence,
        // not on post-correction raw > 0 or post-pool value > 0.
        let allow_min = [
            hit.motion.physical > 0,
            hit.motion.element > 0 && active_element,
        ];
        Ok(Direct {
            raw,
            terms,
            rear,
            dual,
            impact,
            style,
            skill,
            receiver_vuln: scenario.ailments.receiver_multipliers(),
            allow_min,
            power: source,
            enhanced,
        })
    }
}
