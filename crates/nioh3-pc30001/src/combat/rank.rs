//! Each direct or fixed-route objective ranks settled integer damage only.
use super::{
    action::{Action, Contact},
    contact::{status_multiplier_for, Scenario},
    direct::Model,
    equipment::Assembly,
    vitals::Vitals,
    water::Water,
    Result,
};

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
}

pub enum Trial<'a> {
    Series(super::series::Series<'a>),
    Water(Water<'a>),
    Contact {
        model: Model<'a>,
        action: &'a Action,
        hit: &'a Contact,
        prior: u8,
        scenario: Scenario,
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
    pub fn scenario(&self) -> Scenario {
        match self {
            Self::Series(s) => s.scenario,
            Self::Contact { scenario, .. } => *scenario,
            Self::Water(_) => Scenario::default(),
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
                scenario,
            } => {
                let (status, positive) =
                    status_multiplier_for(model.r, model.actor, a, *prior, *scenario)?;
                let contact =
                    model.contact_with(a, v, action, hit, positive, *scenario, true)?;
                let damage = contact.settle(status)?.total() as u32;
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
