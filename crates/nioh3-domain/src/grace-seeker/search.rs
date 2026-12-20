//! Unit-cost breadth-first search over read-only smith simulations.
//! A grace change and an ordinary replacement each count as one operation.
//! Material costs and unlocks are unknown; manual-gated choices are excluded.
use super::{
    accept, draw,
    menu::{self, Menu, MenuError, OptionRow},
    predict_limited, Context, Error, Grace, Record, CATALOG, EFFECT_ENTRY_COUNT, POOL_LEN,
};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone)]
pub struct Settings {
    /// Zero-based slots. The grace slot is always handled separately.
    pub protected: [bool; EFFECT_ENTRY_COUNT],
    pub max_steps: usize,
    /// Includes the starting record. The final accept needs no queued state.
    pub max_states: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            protected: [true; EFFECT_ENTRY_COUNT],
            max_steps: POOL_LEN + 1,
            max_states: 120_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Grace(Grace),
    Ordinary { slot: usize, choice: OptionRow },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Move {
    pub action: Action,
    /// Grace and visible offer immediately after this operation.
    pub current: Grace,
    pub next: Option<Grace>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Input(Error),
    InvalidTarget,
    NoCandidate,
    MissingMenu,
    Menu(MenuError),
    /// All reachable states under the specified protections were exhausted.
    Unreachable,
    StepLimit,
    StateLimit,
    Cancelled,
}

struct Node {
    record: Record,
    parent: Option<(usize, Action)>,
    offer: Grace,
}

fn route(nodes: &[Node], mut id: usize, slot: usize, target: Grace) -> Result<Vec<Move>, Failure> {
    let mut last = nodes[id].record;
    accept(&mut last, slot, target);
    let mut path = vec![Move {
        action: Action::Grace(target),
        current: target,
        next: draw(&last, slot).map_err(Failure::Input)?.0.candidate,
    }];
    while let Some((parent, action)) = nodes[id].parent {
        let state = &nodes[id];
        path.push(Move {
            action,
            current: draw(&state.record, slot).map_err(Failure::Input)?.0.current,
            next: Some(state.offer),
        });
        id = parent;
    }
    path.reverse();
    Ok(path)
}

/// Return one shortest route, or an empty path if already at the target.
/// A prepared menu is needed only for editable, unprotected ordinary slots.
/// Ties follow grace first, then slot and table order. Limits never imply
/// that a target is unreachable. The caller retains the original record.
pub fn search(
    initial: &Record,
    ctx: Context,
    target: Grace,
    menu: Option<&Menu>,
    cfg: &Settings,
    cancel: &AtomicBool,
) -> Result<Vec<Move>, Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    if !CATALOG.contains(&target) {
        return Err(Failure::InvalidTarget);
    }
    let first = predict_limited(initial, ctx, 1).map_err(Failure::Input)?;
    let slot = first.slot;
    let start = &first.steps()[0];
    if start.current == target {
        return Ok(Vec::new());
    }
    let offer = start.candidate.ok_or(Failure::NoCandidate)?;
    if !CATALOG[..POOL_LEN].contains(&target) {
        return Err(Failure::Unreachable);
    }
    if cfg.max_steps == 0 {
        return Err(Failure::StepLimit);
    }
    if cfg.max_states == 0 {
        return Err(Failure::StateLimit);
    }
    let mut nodes = vec![Node {
        record: *initial,
        parent: None,
        offer,
    }];
    if offer == target {
        return route(&nodes, 0, slot, target);
    }
    // Eligibility flags never change. Group conflicts and capacities do,
    // so re-evaluate the options for each record in the frontier.
    let editable: Vec<_> = (0..EFFECT_ENTRY_COUNT)
        .filter(|&i| i != slot && !cfg.protected[i] && menu::editable(initial, i))
        .collect();
    let mut seen = HashSet::from([*initial]);
    let mut layer = 0..1;
    // Only a grace accept can reach a different target. Check the offer
    // on insertion so the final layer never has to be expanded.
    for _ in 1..cfg.max_steps {
        let begin = nodes.len();
        for id in layer {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let record = nodes[id].record;
            let offer = nodes[id].offer;
            let mut visit = |action| -> Result<Option<Vec<Move>>, Failure> {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Failure::Cancelled);
                }
                let mut next = record;
                match action {
                    Action::Grace(g) => accept(&mut next, slot, g),
                    Action::Ordinary { slot, choice } => menu::apply(&mut next, slot, choice),
                }
                if !seen.insert(next) {
                    return Ok(None);
                }
                if nodes.len() >= cfg.max_states {
                    return Err(Failure::StateLimit);
                }
                let offer = draw(&next, slot)
                    .map_err(Failure::Input)?
                    .0
                    .candidate
                    .ok_or(Failure::NoCandidate)?;
                nodes.push(Node {
                    record: next,
                    parent: Some((id, action)),
                    offer,
                });
                if offer == target {
                    return route(&nodes, nodes.len() - 1, slot, target).map(Some);
                }
                Ok(None)
            };
            if let Some(path) = visit(Action::Grace(offer))? {
                return Ok(path);
            }
            for &i in &editable {
                let choices = menu
                    .ok_or(Failure::MissingMenu)?
                    .options(&record, i, ctx)
                    .map_err(Failure::Menu)?;
                for choice in choices.into_iter().filter(|x| !x.manual) {
                    if let Some(path) = visit(Action::Ordinary { slot: i, choice })? {
                        return Ok(path);
                    }
                }
            }
        }
        if begin == nodes.len() {
            return Err(Failure::Unreachable);
        }
        layer = begin..nodes.len();
    }
    Err(Failure::StepLimit)
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
