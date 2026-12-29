//! Ranking is defined exclusively by settled integer packets. Single-slot
//! differences in the planner are proposal weights, never the displayed score.
use super::{
    action::{Action, Contact},
    contact::rate,
    direct::Model,
    equipment::Assembly,
    vitals::Vitals,
    water::{History, Water},
    Result,
};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Opening,
    Duration,
    Window,
    Length,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub first: u32,
    pub six: u32,
    pub total: u32,
    pub hits: u32,
    pub window: u32,
    pub defense: u32,
    pub hp: u32,
    pub agility: u32,
    pub lost_tiers: bool,
}
impl Line {
    pub fn value(self, goal: Goal) -> u32 {
        match goal {
            Goal::Opening => self.six,
            Goal::Duration => self.total,
            Goal::Window => self.window,
            Goal::Length => self.hits,
        }
    }
    pub(super) fn priority(
        self,
        goal: Goal,
        changes: u8,
    ) -> (u32, u32, Reverse<u8>, u32, u32, u32) {
        let pair = match goal {
            Goal::Opening => (self.six, self.total),
            Goal::Duration => (self.total, self.six),
            Goal::Window => (self.window, self.six),
            Goal::Length => (self.hits, self.total),
        };
        (
            pair.0,
            pair.1,
            Reverse(changes),
            self.agility,
            self.hp,
            self.defense,
        )
    }
}

pub enum Trial<'a> {
    Series(super::series::Series<'a>),
    Water(Water<'a>),
    Contact {
        model: Model<'a>,
        action: &'a Action,
        hit: &'a Contact,
        prior: u8,
    },
}

impl Trial<'_> {
    pub fn prior(&self) -> u8 {
        match self {
            Self::Water(w) => w.prior,
            Self::Series(_) => 0,
            Self::Contact { prior, .. } => *prior,
        }
    }
    pub fn goals(&self) -> &'static [Goal] {
        match self {
            Self::Water(_) => &[Goal::Opening, Goal::Duration, Goal::Window],
            Self::Series(s) if s.program.route.paid() => &[Goal::Window, Goal::Duration],
            Self::Series(_) | Self::Contact { .. } => &[Goal::Opening],
        }
    }
    pub fn eval(&self, a: &Assembly, v: Vitals, limit: u32) -> Result<Line> {
        let (first, six, total, hits, window) = match self {
            Self::Series(s) => return s.trace(a, v, limit, |_| {}),
            Self::Water(w) => {
                let mut window = 0;
                let mut n = 0;
                let line = w.trace(a, v, |step| {
                    for h in step.hits {
                        if n < limit {
                            window += h.total() as u32;
                        }
                        n += 1;
                    }
                })?;
                // A shorter route is ineligible for a like-for-like objective.
                if n < limit {
                    window = 0;
                }
                (line.first, line.six, line.total, line.hits, window)
            }
            Self::Contact {
                model,
                action,
                hit,
                prior,
            } => {
                let state = History::new(&a.groups, *prior)?;
                let positive =
                    u8::from(state.damage_stacks() > 0) + u8::from(state.cost_stacks() > 0);
                let contact = model.contact(a, v, action, hit, positive)?;
                let damage = contact
                    .settle(state.coefficient(rate(&a.groups, 0xe2cd)))?
                    .total() as u32;
                (damage, damage, damage, 1, damage)
            }
        };
        Ok(Line {
            first,
            six,
            total,
            hits,
            window,
            hp: v.hp,
            agility: v.agility,
            defense: v.defense,
            lost_tiers: false,
        })
    }
}
