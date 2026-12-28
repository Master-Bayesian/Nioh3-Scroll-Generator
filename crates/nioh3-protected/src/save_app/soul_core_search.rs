//! Read-only PC3 Shrine prediction bound to a verified save snapshot.
use super::*;
use crate::pc30001::{long, word};
use nioh3_domain::equipment_generation::{PlayerState, ShrineMenu, GENERATED_RECORD_BYTES};
use nioh3_save::character::{generation_progress, shrine_unlocked_groups};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

type Record = [u8; GENERATED_RECORD_BYTES];
const LIMIT: usize = 180_000;
pub(super) struct Snapshot {
    key: (String, String),
    player: PlayerState,
    unlocked: Vec<u16>,
}

fn targets(p: &Value) -> Result<Vec<Vec<u16>>, HostError> {
    let primary: Vec<u16> = serde_json::from_value(p["target_effect_ids"].clone())
        .map_err(|_| crate::forecast_targets::invalid())?;
    crate::forecast_targets::groups(p, &primary, crate::forecast_targets::Scope::SoulCore)
}

fn preview_error() -> HostError {
    HostError::coded("AFFIX_PREVIEW", "AFFIX_PREVIEW")
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Preview,
    Found,
    Unreachable,
    Cancelled,
    StepLimit,
    StateLimit,
    TimeLimit,
}

impl Outcome {
    fn code(&self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Found => "found",
            Self::Unreachable => "unreachable",
            Self::Cancelled => "cancelled",
            Self::StepLimit => "step_limit",
            Self::StateLimit => "state_limit",
            Self::TimeLimit => "time_limit",
        }
    }
}

impl SaveApplication {
    pub(super) fn soul_core_search(
        &mut self,
        p: &Value,
        ctx: &JobContext,
    ) -> Result<Value, HostError> {
        let start = Instant::now();
        let save_id = param_str(p, "save_id")?;
        let path = self.save_path(&save_id)?;
        let digest = param_str(p, "source_sha256")?;
        let bytes = read_save_bytes(&path)?;
        let current = sha256_bytes(&bytes);
        let stale = || HostError::coded("SAVE_VIEW_STALE", "SAVE_VIEW_STALE");
        if !current.eq_ignore_ascii_case(&digest) {
            return Err(stale());
        }
        let fresh;
        let save = match self.cached_read(&save_id, &current) {
            Some(s) => s,
            None => {
                fresh = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
                &fresh
            }
        };
        self.source.layout_gate(save.layout(), false)?;
        let plain = save.as_bytes();
        let root: Record = equipment_record(plain, param_u64(p, "slot_index")? as usize)
            .map_err(HostError::from_save)?
            .try_into()
            .map_err(|_| preview_error())?;
        if equipment_slot_is_empty(&root) {
            return Err(preview_error());
        }
        let key = (save_id, current);
        if self.shrine_snapshot.as_ref().is_none_or(|s| s.key != key) {
            let progress = generation_progress(plain).ok_or_else(preview_error)?;
            let player = PlayerState {
                type_class: progress.difficulty,
                progress: progress.progress(progress.difficulty),
            };
            let unlocked = shrine_unlocked_groups(plain).ok_or_else(preview_error)?;
            self.shrine_snapshot = Some(Snapshot {
                key,
                player,
                unlocked,
            });
        }
        let snapshot = self.shrine_snapshot.as_ref().ok_or_else(preview_error)?;
        let generator = self
            .source
            .installed()
            .ok_or_else(preview_error)?
            .equipment
            .soul_generator();
        let menu = generator
            .shrine_menu(&root, snapshot.player, &snapshot.unlocked)
            .ok_or_else(preview_error)?;
        let mask = u8::try_from(param_u64(p, "replace_mask")?)
            .map_err(|_| crate::forecast_targets::invalid())?;
        let depth = p.get("max_depth").and_then(Value::as_u64).unwrap_or(10);
        if mask & !menu.editable != 0 || !(1..=20).contains(&depth) {
            return Err(crate::forecast_targets::invalid());
        }
        let goals = targets(p)?;
        let state = State::read(&root, menu.held_stars);
        let mut pool = menu
            .stars
            .iter()
            .copied()
            .filter(|id| menu.fits(&state.ids, !menu.editable, &[*id]))
            .collect::<Vec<_>>();
        for i in 0..7 {
            if state.stars & (1 << i) != 0 && !pool.contains(&state.ids[i]) {
                pool.push(state.ids[i]);
            }
        }
        let mut stats = Stats::default();
        let mut progress = |depth: u8, n: usize| {
            ctx.progress(json!({"phase":"shrine","depth":depth,"states":n,"elapsed_ms":start.elapsed().as_millis()}))
        };
        let (status, moves) = if ctx.cancelled() {
            (Outcome::Cancelled, vec![])
        } else if goals.is_empty() {
            (Outcome::Preview, vec![])
        } else if !possible(&menu, state, &goals, mask) {
            (Outcome::Unreachable, vec![])
        } else {
            search(
                state,
                Goal {
                    goals: &goals,
                    mask,
                    max: depth as u8,
                    star_limit: menu.star_limit,
                    state_limit: LIMIT,
                },
                ctx.cancel_flag(),
                &mut stats,
                &mut progress,
                |s, slot| {
                    menu.offers(&s.ids, s.stars, slot, s.counter)
                        .into_iter()
                        .map(|o| (o.effect_id, menu.stars.binary_search(&o.effect_id).is_ok()))
                        .collect()
                },
            )
        };
        if !ctx.cancelled() && !sha256_file(&path)?.eq_ignore_ascii_case(&digest) {
            return Err(stale());
        }
        let (status, moves) = if ctx.cancelled() {
            (Outcome::Cancelled, vec![])
        } else {
            (status, moves)
        };
        Ok(
            json!({"soul_core_pool":pool,"editable_mask":menu.editable,"status":status.code(),"moves":moves,
            "states":stats.states,"complete_depth":stats.complete,"elapsed_ms":start.elapsed().as_millis()}),
        )
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct State {
    ids: [u16; 7],
    stars: u8,
    counter: u16,
}
impl State {
    fn read(r: &Record, stars: u8) -> Self {
        Self {
            ids: std::array::from_fn(|i| long(r, 56 + 24 * i) as u16),
            stars,
            counter: word(r, 12),
        }
    }
    fn has(&self, group: &[u16], slots: u8) -> bool {
        self.ids
            .iter()
            .enumerate()
            .any(|(i, id)| self.stars & slots & (1 << i) != 0 && group.contains(id))
    }
    fn missing(&self, goals: &[Vec<u16>]) -> usize {
        goals.iter().filter(|g| !self.has(g, 127)).count()
    }
    fn apply(mut self, slot: usize, id: u16, star: bool) -> Self {
        self.counter = self.counter.wrapping_add(1);
        self.ids[slot] = id;
        self.stars = (self.stars & !(1 << slot)) | (u8::from(star) << slot);
        self
    }
}

// Count protected stars, never the current number of unprotected stars.
// A non-star slot can receive a discovered star, and vice versa.
fn possible(menu: &ShrineMenu, s: State, goals: &[Vec<u16>], mask: u8) -> bool {
    if goals.len() > usize::from(menu.star_limit) {
        return false;
    }
    if s.missing(goals) == 0 && s.stars.count_ones() <= u32::from(menu.star_limit) {
        return true;
    }
    let needed: Vec<_> = goals.iter().filter(|g| !s.has(g, !mask)).collect();
    if needed.len() > mask.count_ones() as usize
        || (s.stars & !mask).count_ones() as usize + needed.len() > usize::from(menu.star_limit)
    {
        return false;
    }
    let valid = |id: &u16| menu.stars.binary_search(id).is_ok() || s.has(&[*id], mask);
    match needed.as_slice() {
        [] => true,
        [a] => a
            .iter()
            .filter(|id| valid(id))
            .any(|&id| menu.fits(&s.ids, !mask, &[id])),
        [a, b] => a.iter().filter(|id| valid(id)).any(|&i| {
            b.iter()
                .filter(|id| valid(id))
                .any(|&j| menu.fits(&s.ids, !mask, &[i, j]))
        }),
        _ => false,
    }
}
struct Node {
    s: State,
    parent: usize,
    slot: usize,
    choice: u8,
}
#[derive(Default)]
struct Stats {
    states: usize,
    complete: u8,
}

fn path(nodes: &[Node]) -> Vec<Value> {
    let mut moves = vec![];
    let mut at = nodes.len() - 1;
    while at != 0 {
        let Node {
            s,
            parent,
            slot,
            choice,
        } = nodes[at];
        let old = nodes[parent].s;
        moves.push(json!({"slot":slot,"choice":choice,"effect_id":s.ids[slot],"replaced_effect_id":old.ids[slot],
            "star":s.stars & (1<<slot)!=0,"counter_after":s.counter}));
        at = parent;
    }
    moves.reverse();
    moves
}

// Layered BFS. At each depth all paths have spent exactly the same number
// of Shrine actions. Only physical IDs and star markers affect future menus.
struct Goal<'a> {
    goals: &'a [Vec<u16>],
    mask: u8,
    max: u8,
    star_limit: u8,
    state_limit: usize,
}

fn search(
    root: State,
    Goal {
        goals,
        mask,
        max,
        star_limit,
        state_limit,
    }: Goal<'_>,
    cancel: &AtomicBool,
    stats: &mut Stats,
    progress: &mut impl FnMut(u8, usize),
    mut offers: impl FnMut(State, usize) -> Vec<(u16, bool)>,
) -> (Outcome, Vec<Value>) {
    use std::sync::atomic::Ordering::Relaxed;
    let started = Instant::now();
    if cancel.load(Relaxed) {
        return (Outcome::Cancelled, vec![]);
    }
    if goals.len() > usize::from(star_limit) {
        return (Outcome::Unreachable, vec![]);
    }
    stats.states = 1;
    if root.missing(goals) == 0 && root.stars.count_ones() <= u32::from(star_limit) {
        return (Outcome::Found, vec![]);
    }
    if mask == 0 {
        return (Outcome::Unreachable, vec![]);
    }
    let mut nodes = vec![Node {
        s: root,
        parent: 0,
        slot: 0,
        choice: 0,
    }];
    let mut first = 0;
    let mut seen = HashSet::new();
    let mut menus = HashMap::new();
    for depth in 1..=max {
        let end = nodes.len();
        progress(depth, end);
        seen.clear();
        menus.clear();
        for parent in first..end {
            if cancel.load(Relaxed) {
                return (Outcome::Cancelled, vec![]);
            }
            if parent % 64 == 0 {
                progress(depth, nodes.len());
                if started.elapsed() > Duration::from_secs(5) {
                    return (Outcome::TimeLimit, vec![]);
                }
            }
            let s = nodes[parent].s;
            let mut refresh = None;
            for slot in 0..7 {
                if mask & (1 << slot) == 0 {
                    continue;
                }
                // The menu ignores physical order among the other slots.
                let mut others = s.ids;
                others[slot] = u16::MAX;
                others.sort_unstable();
                let key = (s.ids[slot], others, (s.stars & !(1 << slot)).count_ones());
                let menu = menus.entry(key).or_insert_with(|| offers(s, slot));
                if !menu.is_empty() {
                    refresh = Some(slot);
                }
                for (index, &(id, star)) in menu.iter().enumerate() {
                    let child = s.apply(slot, id, star);
                    if child.stars.count_ones() > u32::from(star_limit) {
                        continue;
                    }
                    let missing = child.missing(goals);
                    if missing > usize::from(max - depth) || !seen.insert(child) {
                        continue;
                    }
                    if cancel.load(Relaxed) {
                        return (Outcome::Cancelled, vec![]);
                    }
                    if nodes.len() >= state_limit {
                        return (Outcome::StateLimit, vec![]);
                    }
                    nodes.push(Node {
                        s: child,
                        parent,
                        slot,
                        choice: (index + 1) as u8,
                    });
                    stats.states = nodes.len();
                    if missing == 0 {
                        return (Outcome::Found, path(&nodes));
                    }
                }
            }
            // Refresh consumes one counter tick without changing any affix.
            if let Some(slot) = refresh {
                let child = s.apply(slot, s.ids[slot], s.stars & (1 << slot) != 0);
                if child.missing(goals) <= usize::from(max - depth) && seen.insert(child) {
                    if nodes.len() >= state_limit {
                        return (Outcome::StateLimit, vec![]);
                    }
                    nodes.push(Node {
                        s: child,
                        parent,
                        slot,
                        choice: 0,
                    });
                }
            }
            stats.states = nodes.len();
            if nodes.len() >= state_limit {
                return (Outcome::StateLimit, vec![]);
            }
        }
        stats.complete = depth;
        first = end;
        if nodes.len() == first {
            break;
        }
    }
    (Outcome::StepLimit, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> State {
        State {
            ids: [1, 2, 3, 4, 5, u16::MAX, u16::MAX],
            stars: 0,
            counter: 0,
        }
    }
    fn run(
        s: State,
        mask: u8,
        depth: u8,
        cancel: bool,
        menu: impl FnMut(State, usize) -> Vec<(u16, bool)>,
    ) -> (Outcome, Vec<Value>) {
        search(
            s,
            Goal {
                goals: &[vec![7, 8], vec![9]],
                mask,
                max: depth,
                star_limit: 2,
                state_limit: LIMIT,
            },
            &AtomicBool::new(cancel),
            &mut Stats::default(),
            &mut |_, _| {},
            menu,
        )
    }
    #[test]
    fn zero_to_two_and_refresh() {
        let (status, path) = run(root(), 12, 3, false, |s, i| match (s.counter, i) {
            (0, _) => vec![(6, false)],
            (1, 2) if s.ids[2] == 3 && s.ids[3] == 4 => vec![(8, true)],
            (2, 3) => vec![(9, true)],
            _ => vec![],
        });
        assert_eq!(status, Outcome::Found);
        assert_eq!(path.len(), 3);
        assert_eq!(path[0]["choice"], 0);
        assert_eq!(path[2]["counter_after"], 3);
    }
    #[test]
    fn new_row_controls_star_and_counter_wraps() {
        let mut s = root();
        s.counter = u16::MAX;
        let starred = s.apply(2, 8, true);
        assert_eq!((starred.stars, starred.counter), (4, 0));
        assert_eq!(starred.apply(2, 5, false).stars, 0);
    }
    #[test]
    fn no_third_star_or_locked_change() {
        let mut s = root();
        s.stars = 3;
        s.ids[0] = 7;
        assert_ne!(
            run(s, 4, 1, false, |_, _| vec![(9, true)]).0,
            Outcome::Found
        );
        assert_eq!(run(s, 0, 1, false, |_, _| vec![]).0, Outcome::Unreachable);
        assert_eq!(run(s, 4, 1, true, |_, _| vec![]).0, Outcome::Cancelled);
    }
    #[test]
    fn limits_are_checked_before_accepting_a_solution() {
        let mut stats = Stats::default();
        let cap = |s, star_limit, stats: &mut Stats| {
            search(
                s,
                Goal {
                    goals: &[vec![9]],
                    mask: 4,
                    max: 2,
                    star_limit,
                    state_limit: 2,
                },
                &AtomicBool::new(false),
                stats,
                &mut |_, _| {},
                |_, _| vec![(6, false), (9, true)],
            )
        };
        assert_eq!(cap(root(), 1, &mut stats).0, Outcome::StateLimit);
        assert_eq!(stats.states, 2);
        let mut already = root();
        already.ids[2] = 9;
        already.stars = 4;
        assert_eq!(
            cap(already, 0, &mut Stats::default()).0,
            Outcome::Unreachable
        );
        assert_eq!(cap(already, 1, &mut Stats::default()).0, Outcome::Found);
        already.stars |= 8;
        assert_ne!(cap(already, 1, &mut Stats::default()).0, Outcome::Found);
    }

    #[test]
    fn cancellation_between_menu_and_solution_wins() {
        let stop = AtomicBool::new(false);
        let (status, moves) = search(
            root(),
            Goal {
                goals: &[vec![9]],
                mask: 4,
                max: 1,
                star_limit: 1,
                state_limit: 2,
            },
            &stop,
            &mut Stats::default(),
            &mut |_, _| {},
            |_, _| {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
                vec![(9, true)]
            },
        );
        assert_eq!(status, Outcome::Cancelled);
        assert!(moves.is_empty());
    }

    #[test]
    fn disjoint_groups() {
        assert!(
            targets(&json!({"target_effect_ids":[1,2],"target_effect_groups":[[1,2],[2]]}))
                .is_err()
        );
        assert!(targets(&json!({"target_effect_ids":[1,2,3]})).is_err());
    }
}
#[test]
fn soul_core_contract_round_trip() -> Result<(), String> {
    let mut contract = crate::Contract::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
    )?;
    contract.enable_pc30001()?;
    let mut request = json!({"protocol":1,"id":"s","method":"save.soul_core_search","params":{"save_id":"a".repeat(32),"source_sha256":"b".repeat(64),"slot_index":1,"target_effect_ids":[22],"target_effect_groups":[[22,23]],"replace_mask":4}});
    assert!(contract.request_valid(&request));
    request["params"]["max_depth"] = json!(21);
    assert!(!contract.request_valid(&request));
    let result = json!({"soul_core_pool":[23],"editable_mask":4,"status":"found","moves":[{"slot":2,"replaced_effect_id":11,"effect_id":23,"star":true,"counter_after":1}]});
    assert!(contract.response_valid(&json!({"protocol":1,"id":"s","ok":true,"result":{"job_id":"a".repeat(32),"kind":"save.soul_core_search","state":"completed","sequence":1,"cancellable":false,"progress":null,"result":result,"error":null}})));
    Ok(())
}
