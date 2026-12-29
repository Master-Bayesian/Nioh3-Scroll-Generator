//! One declared contact, with no interchange of animation branches or repeat counts.
use super::{
    action::{Action, Contact},
    contact::{Art, Modifiers, Outgoing, Raw},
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
    pub power: u32,
    pub enhanced: bool,
}
impl Direct {
    pub fn unrounded(&self, status: f32) -> [f32; 2] {
        let last = |skill| ((self.rear - 1.0) + skill) * self.style;
        let physical = ((self.raw.physical * status * self.impact) * self.terms.physical)
            * last(self.skill[0]);
        let element =
            ((self.raw.element * status * self.terms.element) * self.dual) * last(self.skill[1]);
        [physical, element]
    }
    pub fn settle(&self, status: f32) -> Result<Hit> {
        let [ph, el] = self.unrounded(status);
        Ok(Hit {
            physical: channel_hp(ph, ph > 0.0, 999_999)?,
            element: channel_hp(el, el > 0.0, 999_999)?,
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
        let w = a.weapon;
        let source = if hit.uses_unarmed {
            a.unarmed
        } else {
            a.attack
        };
        let channel = if hit.uses_unarmed { 2 } else { w.impact };
        let mut condition = action.condition(w.crucible);
        condition.pierce = hit.pierce;
        let modifiers = Modifiers::prepare(self.r, self.actor, a, v, condition)?;
        let dual = if action.inherits {
            modifiers.side_factor(self.r, hit.second)?
        } else {
            1.0
        };
        let terms = modifiers.contact(action, hit).at(self.r, positive)?;
        let raw = self.correction.direct(hit.motion, source, terms.imbue)?;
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
        let rear = if action.shield_rear && w.family == 15 && !has(0x83a4) {
            (param(if a.style == 1 && !hit.ignore_style {
                0x6737
            } else {
                0x6afe
            })? * param(0x7717)?)
            .max(1.0)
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
        Ok(Direct {
            raw,
            terms,
            rear,
            dual,
            impact,
            style,
            skill,
            power: source,
            enhanced,
        })
    }
}
