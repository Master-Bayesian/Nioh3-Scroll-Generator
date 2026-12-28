//! Read-only, cancellable, bounded FIFO BFS shortest-path planner for PC 3.x
//! ordinary scroll clears. Reuses `scroll_completion::evaluate_step` verbatim.

use crate::pc30001::{long, word};
use crate::scroll_completion::{
    context_supports_pc3, decode_record_hex, evaluate_checked_step, validate_scroll_state,
    PoolIndex, ScrollBranchStep, StepError, ValidatedScrollHeader,
};
use crate::HostError;
use nioh3_pc30001::Resources;
use nioh3_worker::EngineContext;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub(crate) const DEFAULT_PRESERVATION_THRESHOLD: u32 = 0;
pub(crate) const DEFAULT_MAX_DEPTH: u8 = 5;
pub(crate) const DEFAULT_MAX_STATES: u32 = 50_000;
pub(crate) const DEFAULT_MAX_SOLUTIONS: u8 = 3;
pub(crate) const DEFAULT_TIME_BUDGET_MS: u32 = 5_000;
const PREFLIGHT_COMBINATION_BUDGET: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RouteStatus {
    AlreadySatisfied,
    Found,
    Impossible,
    Exhausted,
    DepthLimit,
    StateLimit,
    TimeLimit,
    Cancelled,
    InsufficientData,
}

impl RouteStatus {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::AlreadySatisfied => "already_satisfied",
            Self::Found => "found",
            Self::Impossible => "impossible",
            Self::Exhausted => "exhausted",
            Self::DepthLimit => "depth_limit",
            Self::StateLimit => "state_limit",
            Self::TimeLimit => "time_limit",
            Self::Cancelled => "cancelled",
            Self::InsufficientData => "insufficient_data",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RouteRequest {
    pub record: [u8; 232],
    pub target_effect_ids: Vec<u16>,
    pub target_effect_groups: Vec<Vec<u16>>,
    pub keep_effect_ids: Vec<u16>,
    pub lock_default_painting: bool,
    pub locked_mask: u8,
    pub preservation_threshold: u32,
    pub max_depth: u8,
    pub max_states: u32,
    pub max_solutions: u8,
    pub time_budget_ms: u32,
}

impl RouteRequest {
    fn from_params(params: &Value) -> Result<Self, HostError> {
        let hex = params["record_hex"]
            .as_str()
            .ok_or_else(HostError::invalid_request)?;
        let decoded = decode_record_hex(hex)?;
        let record: [u8; 232] = *decoded.as_bytes();
        let parse_id_list = |key: &str, required: bool| -> Result<Vec<u16>, HostError> {
            let Some(raw) = params.get(key) else {
                return if required {
                    Err(HostError::invalid_request())
                } else {
                    Ok(Vec::new())
                };
            };
            let arr = raw.as_array().ok_or_else(HostError::invalid_request)?;
            let mut seen = BTreeSet::new();
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let id = item
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .filter(|&id| id >= 1)
                    .ok_or_else(HostError::invalid_request)?;
                if !seen.insert(id) {
                    return Err(HostError::invalid_request());
                }
                out.push(id);
            }
            if (required && out.is_empty()) || out.len() > 7 {
                return Err(HostError::invalid_request());
            }
            Ok(out)
        };
        let target_effect_ids = parse_id_list("target_effect_ids", true)?;
        let target_effect_groups = match params.get("target_effect_groups") {
            None => Vec::new(),
            Some(raw) => {
                let arr = raw.as_array().ok_or_else(HostError::invalid_request)?;
                if arr.is_empty() || arr.len() > 7 {
                    return Err(HostError::invalid_request());
                }
                let mut groups = Vec::with_capacity(arr.len());
                for item in arr {
                    let sub = item.as_array().ok_or_else(HostError::invalid_request)?;
                    if sub.is_empty() || sub.len() > 16 {
                        return Err(HostError::invalid_request());
                    }
                    let mut seen = BTreeSet::new();
                    let mut ids = Vec::with_capacity(sub.len());
                    for entry in sub {
                        let id = entry
                            .as_u64()
                            .and_then(|n| u16::try_from(n).ok())
                            .filter(|&id| id >= 1)
                            .ok_or_else(HostError::invalid_request)?;
                        if !seen.insert(id) {
                            return Err(HostError::invalid_request());
                        }
                        ids.push(id);
                    }
                    groups.push(ids);
                }
                groups
            }
        };
        let keep_effect_ids = parse_id_list("keep_effect_ids", false)?;
        let locked_mask = params
            .get("locked_mask")
            .map_or(Some(0), Value::as_u64)
            .filter(|&n| n <= 127)
            .ok_or_else(HostError::invalid_request)? as u8;
        let preservation_threshold = params
            .get("preservation_threshold")
            .map_or(
                Some(u64::from(DEFAULT_PRESERVATION_THRESHOLD)),
                Value::as_u64,
            )
            .filter(|&n| n <= 10_000)
            .ok_or_else(HostError::invalid_request)? as u32;
        let max_depth = params
            .get("max_depth")
            .map_or(Some(u64::from(DEFAULT_MAX_DEPTH)), Value::as_u64)
            .filter(|&n| (1..=20).contains(&n))
            .ok_or_else(HostError::invalid_request)? as u8;
        let max_states = params
            .get("max_states")
            .map_or(Some(u64::from(DEFAULT_MAX_STATES)), Value::as_u64)
            .filter(|&n| (1..=100_000).contains(&n))
            .ok_or_else(HostError::invalid_request)? as u32;
        let max_solutions = params
            .get("max_solutions")
            .map_or(Some(u64::from(DEFAULT_MAX_SOLUTIONS)), Value::as_u64)
            .filter(|&n| (1..=5).contains(&n))
            .ok_or_else(HostError::invalid_request)? as u8;
        let time_budget_ms = params
            .get("time_budget_ms")
            .map_or(Some(u64::from(DEFAULT_TIME_BUDGET_MS)), Value::as_u64)
            .filter(|&n| (100..=30_000).contains(&n))
            .ok_or_else(HostError::invalid_request)? as u32;
        Ok(Self {
            record,
            target_effect_ids,
            target_effect_groups,
            keep_effect_ids,
            lock_default_painting: match params.get("lock_default_painting") {
                None => false,
                Some(value) => value.as_bool().ok_or_else(HostError::invalid_request)?,
            },
            locked_mask,
            preservation_threshold,
            max_depth,
            max_states,
            max_solutions,
            time_budget_ms,
        })
    }
}

#[derive(Clone, Debug)]
struct StepMeta {
    choice: Option<u8>,
    replaced_effect_id: Option<u16>,
    gained_effect_id: Option<u16>,
    gained_value: Option<i32>,
    gained_roll: Option<u8>,
    painting_effect_id: Option<u16>,
    painting_slot: Option<u8>,
    finishing_success: bool,
    finishing_new_rarity: Option<u8>,
    finishing_grace_effect_id: Option<u16>,
    finishing_boosted_slots: Vec<u8>,
    attempt_preserved: bool,
    attempts_before: u8,
    attempts_after: u8,
    counter_after: u16,
    pity_after: u8,
}

impl StepMeta {
    fn from_branch(branch: &ScrollBranchStep) -> Self {
        Self {
            choice: branch.choice.map(|s| s as u8),
            replaced_effect_id: branch.replaced_effect_id,
            gained_effect_id: branch.offer.map(|o| o.effect_id),
            gained_value: branch.offer.map(|o| o.value),
            gained_roll: branch.offer.map(|o| o.roll),
            painting_effect_id: branch.painting.map(|o| o.effect_id),
            painting_slot: branch.painting.map(|o| o.slot as u8),
            finishing_success: branch.finishing_success,
            finishing_new_rarity: branch.finishing_new_rarity,
            finishing_grace_effect_id: branch.finishing_grace_effect_id,
            finishing_boosted_slots: branch.finishing_boosted_slots.clone(),
            attempt_preserved: branch.attempt_preserved,
            attempts_before: branch.attempts_before,
            attempts_after: branch.attempts_after,
            counter_after: branch.counter_after,
            pity_after: branch.pity_after,
        }
    }
}

#[derive(Clone, Debug)]
struct ParentEdge {
    parent_idx: usize,
    meta: StepMeta,
}

struct Node {
    record: [u8; 232],
    locked_mask: u8,
    depth: u8,
    parents: Vec<ParentEdge>,
    overflowed_ties: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cutoff {
    StateLimit,
    TimeLimit,
    Cancelled,
}

struct GoalCheck {
    required_ids: Vec<u16>,
    required_groups: Vec<Vec<u16>>,
}

impl GoalCheck {
    fn new(targets: &[u16], target_groups: &[Vec<u16>], keeps: &[u16]) -> Self {
        let mut set = BTreeSet::new();
        set.extend(targets.iter().copied());
        set.extend(keeps.iter().copied());
        let mut groups: Vec<Vec<u16>> = if target_groups.is_empty() {
            targets.iter().map(|&id| vec![id]).collect()
        } else {
            target_groups.to_vec()
        };
        for &k in keeps {
            if !groups.iter().any(|g| g.as_slice() == [k]) {
                groups.push(vec![k]);
            }
        }
        Self {
            required_ids: set.into_iter().collect(),
            required_groups: groups,
        }
    }

    fn has_multi_id_group(&self) -> bool {
        self.required_groups.iter().any(|g| g.len() > 1)
    }

    fn satisfied_by(&self, b: &[u8; 232]) -> bool {
        let slots = b[52..220].as_chunks::<24>().0;
        let mut present = [0u16; 7];
        let mut count = 0usize;
        for s in slots {
            if word(s, 0) == 0 {
                break;
            }
            present[count] = word(s, 4);
            count += 1;
        }
        self.required_groups
            .iter()
            .all(|group| group.iter().any(|req| present[..count].contains(req)))
    }
}

fn remap_locked_mask(old_mask: u8, origins: &[usize; 7]) -> u8 {
    let mut next = 0u8;
    for (new_idx, &origin) in origins.iter().enumerate() {
        if old_mask & (1 << origin) != 0 {
            next |= 1 << new_idx;
        }
    }
    next
}

fn is_fixed_slot(slot: &[u8; 24], locked: bool) -> bool {
    slot[13] & 64 != 0 || slot[14] & 2 != 0 || long(slot, 4) == 1 || locked
}

fn result_effects_json(b: &[u8; 232], locked_mask: u8) -> Value {
    let slots = b[52..220].as_chunks::<24>().0;
    let mut out = Vec::new();
    for (slot_idx, s) in slots.iter().enumerate() {
        if word(s, 0) == 0 {
            break;
        }
        let effect_id = word(s, 4);
        let is_grace = s[14] & 2 != 0;
        let star = s[14] & 4 != 0 && !is_grace && effect_id != 1;
        out.push(json!({
            "slot": slot_idx,
            "effect_id": effect_id,
            "value": long(s, 8) as i32,
            "roll_percent": s[12].min(100),
            "star": star,
            "is_grace": is_grace,
            "is_locked": locked_mask & (1 << slot_idx) != 0,
        }));
    }
    Value::Array(out)
}

#[derive(Clone, Copy, Debug)]
struct RouteMetrics {
    expanded_states: u32,
    discovered_states: u32,
    elapsed_ms: u32,
    deepest_complete_depth: u8,
    all_ties_enumerated: bool,
}

fn build_plan_json(
    status: RouteStatus,
    reason_code: Option<&str>,
    reason_detail: Option<String>,
    reason_effect_ids: Vec<u16>,
    solutions: Vec<Value>,
    metrics: RouteMetrics,
) -> Value {
    json!({
        "status": status.label(),
        "reason_code": reason_code,
        "reason_detail": reason_detail,
        "reason_effect_ids": reason_effect_ids,
        "solutions": solutions,
        "metrics": {
            "expanded_states": metrics.expanded_states,
            "discovered_states": metrics.discovered_states,
            "elapsed_ms": metrics.elapsed_ms,
            "deepest_complete_depth": metrics.deepest_complete_depth,
            "all_ties_enumerated": metrics.all_ties_enumerated,
        }
    })
}

fn preflight_targets(
    r: &Resources,
    pool_index: &PoolIndex,
    header: &ValidatedScrollHeader,
    goal: &GoalCheck,
    locked_mask: u8,
) -> Option<(&'static str, String, Vec<u16>)> {
    if goal.has_multi_id_group() {
        // Enumerate only a bounded product. One possible member or an
        // unfinished product leaves the verdict to the actual search.
        let groups = &goal.required_groups;
        let mut cursor = vec![0; groups.len()];
        let mut first_rejection = None;
        for _ in 0..PREFLIGHT_COMBINATION_BUDGET {
            let mut ids = Vec::with_capacity(groups.len());
            for (group, &index) in groups.iter().zip(&cursor) {
                ids.push(*group.get(index)?);
            }
            let candidate = GoalCheck::new(&ids, &[], &[]);
            let rejection = preflight_targets(r, pool_index, header, &candidate, locked_mask)?;
            first_rejection.get_or_insert(rejection);
            let Some(index) = (0..cursor.len())
                .rev()
                .find(|&i| cursor[i] + 1 < groups[i].len())
            else {
                return first_rejection;
            };
            cursor[index] += 1;
            cursor[index + 1..].fill(0);
        }
        return None;
    }

    if goal.required_ids.len() > 7 {
        return Some((
            "too_many_required_effects",
            format!(
                "{} unique required effects exceed 7 scroll slots",
                goal.required_ids.len()
            ),
            goal.required_ids.iter().copied().take(7).collect(),
        ));
    }

    // 1. Validate every required ID exists in the effect table.
    let mut infos = Vec::with_capacity(goal.required_ids.len());
    for &id in &goal.required_ids {
        let Ok(eff) = r.effect(id) else {
            return Some((
                "unknown_target_effect",
                format!("effect {id} does not exist in installed table"),
                vec![id],
            ));
        };
        let group = word(eff, 2);
        let Ok(g_row) = r.group(group) else {
            return Some((
                "unknown_target_effect",
                format!("effect {id} references unknown group {group}"),
                vec![id],
            ));
        };
        infos.push((
            id,
            group,
            word(g_row, 36) as u8,
            long(g_row, 84),
            long(g_row, 88),
        ));
    }

    // 2. Partition current occupants into fixed (unreplaceable or user-locked) vs replaceable.
    let mut current_present = BTreeSet::new();
    let mut fixed_ids = BTreeSet::new();
    let mut fixed_infos = Vec::new();
    let mut fixed_cat_used = [0u8; 32];

    for (i, s) in header.slots[..header.occupied].iter().enumerate() {
        let id = word(s, 4);
        current_present.insert(id);
        let fixed = is_fixed_slot(s, locked_mask & (1 << i) != 0);
        if fixed {
            fixed_ids.insert(id);
            if let Ok(eff) = r.effect(id) {
                let group = word(eff, 2);
                if let Ok(g_row) = r.group(group) {
                    let cat = word(g_row, 36) as u8;
                    fixed_infos.push((id, group, cat, long(g_row, 84), long(g_row, 88)));
                }
            }
            if s[14] & 3 == 0 {
                let c = usize::from(s[13] & 63);
                if c < 32 {
                    fixed_cat_used[c] = fixed_cat_used[c].saturating_add(1);
                }
            }
        }
    }

    // Scrolls eligible for Finishing Touches can upgrade rarity (e.g. R4 -> R5),
    // unlocking a new Grace, higher category caps, and a 7th painting slot.
    // Skip root-rarity preflight pruning and let BFS explore the actual transitions.
    if !header.finished && header.finishing_slot.is_some() {
        return None;
    }

    // 3. Check reachability for required IDs that are not already present on root.
    let can_paint = header.occupied < 7
        && !header.painted
        && r.painting_eligible(header.ctx.grade.get(), header.occupied);
    // Painting refreshes all physical prefixes, including rows beyond its destination.
    if can_paint
        && header.slots[header.occupied + 1..]
            .iter()
            .any(|s| long(s, 4) != u32::MAX)
    {
        return None;
    }

    // Tail provenance follows each slot through exchange. A held ID can stay
    // in its own slot even if it could never be drawn there today.
    let mut choices = Vec::new();
    let mut missing_new = Vec::new();
    for &info @ (id, _, _, _, _) in &infos {
        if fixed_ids.contains(&id) {
            continue;
        }
        let mut mask = 0u8;
        for (i, s) in header.slots[..header.occupied + usize::from(can_paint)]
            .iter()
            .enumerate()
        {
            let painting = i == header.occupied;
            if !painting && is_fixed_slot(s, locked_mask & (1 << i) != 0) {
                continue;
            }
            let special = long(s, 20) & 1 != 0;
            let drawable = |reveal| {
                pool_index
                    .bucket(reveal, special)
                    .iter()
                    .any(|e| e.id == id)
            };
            if (!painting && word(s, 4) == id) || drawable(true) || (painting && drawable(false)) {
                mask |= 1 << i;
            }
        }
        if mask == 0 {
            return Some((
                "unreachable_in_scroll_pool",
                format!("effect {id} cannot roll on this scroll"),
                vec![id],
            ));
        }
        choices.push(mask);
        if !current_present.contains(&id) {
            missing_new.push(info);
        }
    }
    fn assign(choices: &[u8], used: u8) -> bool {
        let Some((&mask, rest)) = choices.split_first() else {
            return true;
        };
        (0..7).any(|i| mask & !used & (1 << i) != 0 && assign(rest, used | (1 << i)))
    }
    if !assign(&choices, 0) {
        return Some((
            "fixed_slot_capacity",
            "not enough compatible slots for required effects".into(),
            missing_new.iter().map(|info| info.0).collect(),
        ));
    }

    // 5. Pairwise group/mask conflict among required effects.
    for i in 0..infos.len() {
        for j in (i + 1)..infos.len() {
            let (id_a, ga, _, ma0, ma1) = infos[i];
            let (id_b, gb, _, mb0, mb1) = infos[j];
            if current_present.contains(&id_a) && current_present.contains(&id_b) {
                continue;
            }
            if ga == gb {
                return Some((
                    "conflict_group",
                    format!("effects {id_a} and {id_b} share exclusion group {ga:#06x}"),
                    vec![id_a, id_b],
                ));
            }
            if (ma0 & mb0) != 0 || (ma1 & mb1) != 0 {
                return Some((
                    "conflict_mask",
                    format!("effects {id_a} and {id_b} have overlapping exclusion masks"),
                    vec![id_a, id_b],
                ));
            }
        }
    }

    // 6. Conflict between newly required effects and fixed/unreplaceable/locked occupants.
    for &(id_req, gr, _, mr0, mr1) in &missing_new {
        for &(id_fix, gf, _, mf0, mf1) in &fixed_infos {
            if gr == gf {
                return Some((
                    "conflict_group",
                    format!("target {id_req} conflicts with fixed/locked effect {id_fix}"),
                    vec![id_req, id_fix],
                ));
            }
            if (mr0 & mf0) != 0 || (mr1 & mf1) != 0 {
                return Some((
                    "conflict_mask",
                    format!("target {id_req} exclusion mask conflicts with fixed/locked effect {id_fix}"),
                    vec![id_req, id_fix],
                ));
            }
        }
    }

    // Only a new draw can violate a cap. A held row may be replaced and
    // redrawn, so charge it only when every stored copy agrees with the table.
    let mut need_cat = fixed_cat_used;
    for &(id, _, cat, _, _) in &infos {
        if !fixed_ids.contains(&id)
            && current_present.contains(&id)
            && header.slots[..header.occupied]
                .iter()
                .filter(|s| word(*s, 4) == id)
                .all(|s| s[14] & 3 == 0 && s[13] & 63 == cat)
            && cat < 32
        {
            need_cat[usize::from(cat)] += 1;
        }
    }
    for &(_, _, cat, _, _) in &missing_new {
        let c = usize::from(cat);
        if c < 32 {
            need_cat[c] = need_cat[c].saturating_add(1);
            if need_cat[c] > pool_index.base_caps[c] {
                let involved: Vec<u16> = infos
                    .iter()
                    .filter(|(_, _, ic, _, _)| *ic == cat)
                    .map(|(iid, _, _, _, _)| *iid)
                    .take(7)
                    .collect();
                return Some((
                    "category_cap_exceeded",
                    format!(
                        "category {cat} requires {} slots but grade cap is {}",
                        need_cat[c], pool_index.base_caps[c]
                    ),
                    involved,
                ));
            }
        }
    }
    None
}

fn reconstruct_solutions(
    nodes: &[Node],
    goal_indices: &[usize],
    max_solutions: usize,
) -> (Vec<Value>, bool) {
    let mut out = Vec::new();
    let mut more_available = false;
    let mut idx_stack: Vec<Vec<(usize, Option<StepMeta>)>> = Vec::new();
    for &goal_idx in goal_indices {
        if out.len() >= max_solutions {
            more_available = true;
            break;
        }
        idx_stack.clear();
        idx_stack.push(vec![(goal_idx, None)]);
        while let Some(path) = idx_stack.pop() {
            if out.len() >= max_solutions {
                more_available = true;
                break;
            }
            let &(cur_idx, _) = path.last().unwrap_or(&(0, None));
            let node = &nodes[cur_idx];
            if node.overflowed_ties {
                more_available = true;
            }
            if node.depth == 0 {
                let mut steps = Vec::with_capacity(path.len().saturating_sub(1));
                for (step_no, window) in path.windows(2).rev().enumerate() {
                    let (after_idx, _) = window[0];
                    let (_, Some(ref meta)) = window[1] else {
                        continue;
                    };
                    let after_node = &nodes[after_idx];
                    steps.push(json!({
                        "step": step_no + 1,
                        "action": if meta.choice.is_some() { "replace" } else { "keep" },
                        "target_slot": meta.choice,
                        "replaced_effect_id": meta.replaced_effect_id,
                        "gained_effect_id": meta.gained_effect_id,
                        "gained_value": meta.gained_value,
                        "gained_roll": meta.gained_roll,
                        "painting_effect_id": meta.painting_effect_id,
                        "painting_slot": meta.painting_slot,
                        "finishing_success": meta.finishing_success,
                        "finishing_new_rarity": meta.finishing_new_rarity,
                        "finishing_grace_effect_id": meta.finishing_grace_effect_id,
                        "finishing_boosted_slots": meta.finishing_boosted_slots,
                        "attempt_preserved": meta.attempt_preserved,
                        "attempts_before": meta.attempts_before,
                        "attempts_after": meta.attempts_after,
                        "counter_after": meta.counter_after,
                        "pity_after": meta.pity_after,
                        "result_effects": result_effects_json(&after_node.record, after_node.locked_mask),
                    }));
                }
                out.push(json!({ "steps": steps }));
                continue;
            }
            for edge in node.parents.iter().rev() {
                let mut next = path.clone();
                next.push((edge.parent_idx, Some(edge.meta.clone())));
                idx_stack.push(next);
            }
        }
    }
    (out, more_available)
}

pub(crate) fn plan_scroll_route(r: &Resources, req: &RouteRequest, cancel: &AtomicBool) -> Value {
    let started = Instant::now();
    let elapsed_ms = || started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;

    let header = match validate_scroll_state(r, &req.record, false) {
        Ok(h) => h,
        Err(detail) => {
            return build_plan_json(
                RouteStatus::InsufficientData,
                Some("invalid_record"),
                Some(detail),
                Vec::new(),
                Vec::new(),
                RouteMetrics {
                    expanded_states: 0,
                    discovered_states: 0,
                    elapsed_ms: elapsed_ms(),
                    deepest_complete_depth: 0,
                    all_ties_enumerated: false,
                },
            );
        }
    };

    let goal = GoalCheck::new(
        &req.target_effect_ids,
        &req.target_effect_groups,
        &req.keep_effect_ids,
    );
    let require_paint = req.lock_default_painting && !header.painted;
    if !require_paint && goal.satisfied_by(&req.record) {
        return build_plan_json(
            RouteStatus::AlreadySatisfied,
            None,
            None,
            Vec::new(),
            Vec::new(),
            RouteMetrics {
                expanded_states: 0,
                discovered_states: 1,
                elapsed_ms: elapsed_ms(),
                deepest_complete_depth: 0,
                all_ties_enumerated: true,
            },
        );
    }

    let pool_index = match PoolIndex::build(r, header.ctx, header.mode) {
        Ok(idx) => idx,
        Err(detail) => {
            return build_plan_json(
                RouteStatus::InsufficientData,
                Some("pool_index_failed"),
                Some(detail),
                Vec::new(),
                Vec::new(),
                RouteMetrics {
                    expanded_states: 0,
                    discovered_states: 1,
                    elapsed_ms: elapsed_ms(),
                    deepest_complete_depth: 0,
                    all_ties_enumerated: false,
                },
            );
        }
    };

    if let Some((code, detail, ids)) =
        preflight_targets(r, &pool_index, &header, &goal, req.locked_mask)
    {
        return build_plan_json(
            RouteStatus::Impossible,
            Some(code),
            Some(detail),
            ids,
            Vec::new(),
            RouteMetrics {
                expanded_states: 0,
                discovered_states: 1,
                elapsed_ms: elapsed_ms(),
                deepest_complete_depth: 0,
                all_ties_enumerated: true,
            },
        );
    }

    let mut pool_indices: [Option<PoolIndex>; 6] = [None, None, None, None, None, None];
    let root_grade = usize::from(header.ctx.grade.get());
    if root_grade < pool_indices.len() {
        pool_indices[root_grade] = Some(pool_index);
    }

    if header.attempts == 0 || header.counter == u16::MAX {
        return build_plan_json(
            RouteStatus::Exhausted,
            Some(if header.attempts == 0 {
                "no_attempts_remaining"
            } else {
                "counter_limit_reached"
            }),
            None,
            Vec::new(),
            Vec::new(),
            RouteMetrics {
                expanded_states: 0,
                discovered_states: 1,
                elapsed_ms: elapsed_ms(),
                deepest_complete_depth: 0,
                all_ties_enumerated: true,
            },
        );
    }

    if cancel.load(Ordering::Relaxed) {
        return build_plan_json(
            RouteStatus::Cancelled,
            None,
            None,
            Vec::new(),
            Vec::new(),
            RouteMetrics {
                expanded_states: 0,
                discovered_states: 1,
                elapsed_ms: elapsed_ms(),
                deepest_complete_depth: 0,
                all_ties_enumerated: false,
            },
        );
    }

    let max_states = req.max_states as usize;
    let max_solutions = req.max_solutions as usize;
    let time_budget_ms = u128::from(req.time_budget_ms);

    // The default paint is the first one on the unmodified keep-only path.
    // Comparing against each node's keep branch would allow earlier swaps
    // to change the very effect the user chose to protect.
    let default_paint = if require_paint {
        let no_route = |status, reason, detail| {
            build_plan_json(
                status,
                reason,
                detail,
                Vec::new(),
                Vec::new(),
                RouteMetrics {
                    expanded_states: 0,
                    discovered_states: 1,
                    elapsed_ms: elapsed_ms(),
                    deepest_complete_depth: 0,
                    all_ties_enumerated: false,
                },
            )
        };
        let mut baseline = req.record;
        let mut expected = None;
        for _ in 0..req.max_depth {
            if cancel.load(Ordering::Relaxed) {
                return no_route(RouteStatus::Cancelled, None, None);
            }
            if started.elapsed().as_millis() >= time_budget_ms {
                return no_route(RouteStatus::TimeLimit, None, None);
            }
            if baseline[51] == 0 || word(&baseline, 12) == u16::MAX {
                let reason = if baseline[51] == 0 {
                    "no_attempts_remaining"
                } else {
                    "counter_limit_reached"
                };
                return no_route(RouteStatus::Exhausted, Some(reason), None);
            }
            let step = match evaluate_checked_step(r, None, &baseline, req.preservation_threshold) {
                Ok(step) => step,
                Err(error) => {
                    let (reason, detail) = match error {
                        StepError::Residual(detail) => ("painting_residual_invalid", detail),
                        StepError::Transition(detail) => ("transition_unavailable", detail),
                    };
                    return no_route(RouteStatus::InsufficientData, Some(reason), Some(detail));
                }
            };
            let Some(keep) = step.branches.iter().find(|branch| branch.choice.is_none()) else {
                return no_route(
                    RouteStatus::InsufficientData,
                    Some("transition_unavailable"),
                    None,
                );
            };
            if let Some(paint) = keep.painting {
                expected = Some(paint.effect_id);
                break;
            }
            baseline = keep.record;
        }
        if expected.is_none() {
            return no_route(RouteStatus::DepthLimit, None, None);
        }
        expected
    } else {
        None
    };

    let mut nodes: Vec<Node> = vec![Node {
        record: req.record,
        locked_mask: req.locked_mask,
        depth: 0,
        parents: Vec::new(),
        overflowed_ties: false,
    }];
    let mut visited: HashMap<([u8; 232], u8), usize> = HashMap::new();
    visited.insert((req.record, req.locked_mask), 0);

    let mut queue: VecDeque<usize> = VecDeque::new();
    queue.push_back(0);

    let mut expanded_states: u32 = 0;
    let mut deepest_complete_depth: u8 = 0;
    let mut current_layer: u8 = 0;
    let mut generated = false;
    let mut hit_depth_limit = false;
    let mut cutoff: Option<Cutoff> = None;
    let mut winning_depth: Option<u8> = None;
    let mut goal_indices: Vec<usize> = Vec::new();

    while let Some(node_idx) = queue.pop_front() {
        let node_depth = nodes[node_idx].depth;
        let node_record = nodes[node_idx].record;
        let node_locked = nodes[node_idx].locked_mask;

        if node_depth > current_layer {
            if generated {
                deepest_complete_depth = current_layer + 1;
            }
            current_layer = node_depth;
            generated = false;
        }

        if let Some(win_d) = winning_depth {
            if node_depth >= win_d {
                break;
            }
        }
        if node_depth >= req.max_depth {
            hit_depth_limit = true;
            continue;
        }

        let node_attempts = node_record[51];
        let node_counter = word(&node_record, 12);
        if node_attempts == 0 || node_counter == u16::MAX {
            continue;
        }

        if cancel.load(Ordering::Relaxed) {
            cutoff = Some(Cutoff::Cancelled);
            break;
        }
        if expanded_states & 31 == 0 && started.elapsed().as_millis() >= time_budget_ms {
            cutoff = Some(Cutoff::TimeLimit);
            break;
        }

        let node_grade = usize::from(node_record[48]);
        if node_grade < pool_indices.len() && pool_indices[node_grade].is_none() {
            if let Ok(ctx) =
                nioh3_pc30001::scroll_engine::ScrollContext::new(header.ctx.item, node_record[48])
            {
                if let Ok(idx) = PoolIndex::build(r, ctx, header.mode) {
                    pool_indices[node_grade] = Some(idx);
                }
            }
        }
        let active_pool = pool_indices.get(node_grade).and_then(Option::as_ref);
        let step_plan =
            match evaluate_checked_step(r, active_pool, &node_record, req.preservation_threshold) {
                Ok(plan) => plan,
                Err(error) => {
                    let (reason, detail) = match error {
                        StepError::Residual(detail) => ("painting_residual_invalid", detail),
                        StepError::Transition(detail) => ("transition_unavailable", detail),
                    };
                    return build_plan_json(
                        RouteStatus::InsufficientData,
                        Some(reason),
                        Some(detail),
                        Vec::new(),
                        Vec::new(),
                        RouteMetrics {
                            expanded_states,
                            discovered_states: nodes.len() as u32,
                            elapsed_ms: elapsed_ms(),
                            deepest_complete_depth,
                            all_ties_enumerated: false,
                        },
                    );
                }
            };
        expanded_states += 1;

        let child_depth = node_depth + 1;
        for branch in &step_plan.branches {
            // All native offers were already generated in native order inside
            // `evaluate_step`. Only now suppress choices targeting user-locked slots.
            if let Some(slot) = branch.choice {
                if node_locked & (1 << slot) != 0 {
                    continue;
                }
            }
            let mut child_locked = remap_locked_mask(node_locked, &branch.origins);
            if let (Some(expected), Some(paint)) = (default_paint, branch.painting) {
                if paint.effect_id != expected {
                    continue;
                }
                child_locked |= 1 << paint.slot;
            }
            generated = true;
            let key = (branch.record, child_locked);
            let meta = StepMeta::from_branch(branch);

            if let Some(&existing_idx) = visited.get(&key) {
                if nodes[existing_idx].depth == child_depth {
                    let edge_cap = max_solutions.max(1);
                    if nodes[existing_idx].parents.len() < edge_cap {
                        nodes[existing_idx].parents.push(ParentEdge {
                            parent_idx: node_idx,
                            meta,
                        });
                    } else {
                        nodes[existing_idx].overflowed_ties = true;
                    }
                }
                continue;
            }

            if nodes.len() >= max_states {
                cutoff = Some(Cutoff::StateLimit);
                break;
            }

            let child_idx = nodes.len();
            nodes.push(Node {
                record: branch.record,
                locked_mask: child_locked,
                depth: child_depth,
                parents: vec![ParentEdge {
                    parent_idx: node_idx,
                    meta,
                }],
                overflowed_ties: false,
            });
            visited.insert(key, child_idx);

            // The painted bit can only be set on the verified transition
            // above. After exchange its slot stays locked on every descendant.
            let paint_resolved = default_paint.is_none() || branch.record[27] & 32 != 0;
            if paint_resolved && goal.satisfied_by(&branch.record) {
                winning_depth = Some(child_depth);
                goal_indices.push(child_idx);
            } else if winning_depth.is_none()
                && branch.record[51] > 0
                && word(&branch.record, 12) < u16::MAX
            {
                if child_depth < req.max_depth {
                    queue.push_back(child_idx);
                } else {
                    hit_depth_limit = true;
                }
            }
        }

        if cutoff.is_some() {
            break;
        }
    }

    if cutoff.is_none() && generated {
        deepest_complete_depth = current_layer + 1;
    }

    let discovered_states = nodes.len() as u32;
    if winning_depth.is_some() {
        let (solutions, more_available) =
            reconstruct_solutions(&nodes, &goal_indices, max_solutions);
        let all_ties_enumerated = cutoff.is_none() && !more_available;
        return build_plan_json(
            RouteStatus::Found,
            None,
            None,
            Vec::new(),
            solutions,
            RouteMetrics {
                expanded_states,
                discovered_states,
                elapsed_ms: elapsed_ms(),
                deepest_complete_depth: deepest_complete_depth.min(winning_depth.unwrap_or(0)),
                all_ties_enumerated,
            },
        );
    }

    let status = match cutoff {
        Some(Cutoff::Cancelled) => RouteStatus::Cancelled,
        Some(Cutoff::TimeLimit) => RouteStatus::TimeLimit,
        Some(Cutoff::StateLimit) => RouteStatus::StateLimit,
        None if hit_depth_limit => RouteStatus::DepthLimit,
        None => RouteStatus::Exhausted,
    };

    build_plan_json(
        status,
        None,
        None,
        Vec::new(),
        Vec::new(),
        RouteMetrics {
            expanded_states,
            discovered_states,
            elapsed_ms: elapsed_ms(),
            deepest_complete_depth,
            all_ties_enumerated: status == RouteStatus::Exhausted,
        },
    )
}

pub fn plan_json(
    context: &EngineContext,
    params: &Value,
    cancel: &AtomicBool,
) -> Result<Value, HostError> {
    if !context_supports_pc3(context) || params["context_digest"].as_str() != Some(context.digest())
    {
        return Err(HostError::rejected(
            "Scroll route planner requires the matching PC 3.x production context",
        ));
    }
    let req = RouteRequest::from_params(params)?;
    let equipment = crate::pc30001::installed()?;
    Ok(plan_scroll_route(&equipment.r, &req, cancel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scroll_completion::evaluate_step;
    use std::path::Path;

    const FEEDBACK_627_HEX: &str = "04e610010100b400b400000000000001b700b700415bf3118000800f1ed60000efc74f0f00000000612c26000000000004040003c5ec000013b6000096000000574d0400000000000000000011370000f0df000096000000570d04000000000000000000804c000047460000120000006403000000000000000000005bbe000053ea00000f00000064110000000000000000000053a900007a3e0000500000006417000000000000000000000000000068ce000000000000000c0200000000000000000000000000ffffffff00000000000000000000000000000000000000000000000000000000";

    fn decode_627() -> Result<[u8; 232], String> {
        let bytes = decode_record_hex(FEEDBACK_627_HEX).map_err(|e| e.message)?;
        Ok(*bytes.as_bytes())
    }

    fn base_req(record: [u8; 232], targets: Vec<u16>) -> RouteRequest {
        RouteRequest {
            record,
            target_effect_ids: targets,
            target_effect_groups: Vec::new(),
            keep_effect_ids: Vec::new(),
            lock_default_painting: false,
            locked_mask: 0,
            preservation_threshold: 0,
            max_depth: 5,
            max_states: 50_000,
            max_solutions: 3,
            time_budget_ms: 5_000,
        }
    }

    #[test]
    fn route_residual_held_and_terminal_controls() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let run = |req: RouteRequest| plan_scroll_route(r, &req, &AtomicBool::new(false));
        let mut root = decode_627()?;
        root[50] = 5;
        root.copy_within(172..196, 196);
        let restored = run(base_req(root, vec![0xce68]));
        assert_eq!(restored["status"], "found", "{restored}");
        assert_eq!(
            restored["solutions"][0]["steps"][0]["result_effects"][6]["effect_id"],
            0xce68
        );
        let mut held = decode_627()?;
        held[27] |= 32;
        held[80..84].copy_from_slice(&0xa146u32.to_le_bytes());
        let step = evaluate_step(r, None, &held, 0)?;
        let offer = step
            .branches
            .iter()
            .find(|b| b.choice == Some(2))
            .and_then(|b| b.offer)
            .ok_or("slot two")?;
        let mut req = base_req(held, vec![0xb613, 0xa146, offer.effect_id]);
        req.locked_mask = 2;
        let plan = run(req);
        assert_eq!(plan["status"], "found", "{plan}");
        let steps = plan["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing route steps")?;
        assert_eq!(steps.len(), 1);
        let mut spent = decode_627()?;
        spent[27] |= 32;
        spent[51] = 1;
        let step = evaluate_step(r, None, &spent, 0)?;
        let pool = PoolIndex::build(r, step.header.ctx, step.header.mode)?;
        let target = pool
            .bucket(true, false)
            .iter()
            .map(|e| e.id)
            .find(|&id| {
                let goal = GoalCheck::new(&[id], &[], &[]);
                !step.branches.iter().any(|b| goal.satisfied_by(&b.record))
                    && preflight_targets(r, &pool, &step.header, &goal, 0).is_none()
            })
            .ok_or("missing exhaustion control")?;
        let exhausted = run(base_req(spent, vec![target]));
        assert_eq!(exhausted["status"], "exhausted", "{exhausted}");
        assert_eq!(exhausted["metrics"]["deepest_complete_depth"], 1);
        spent[96] |= 1;
        let failed = run(base_req(spent, vec![target]));
        assert_eq!(failed["reason_code"], "transition_unavailable", "{failed}");
        spent[..2].copy_from_slice(&0xdd82u16.to_le_bytes());
        let impossible = run(base_req(spent, vec![0x5a80, 0xe2e1]));
        assert_eq!(
            impossible["reason_code"], "fixed_slot_capacity",
            "{impossible}"
        );
        Ok(())
    }

    #[test]
    fn route_already_satisfied_and_single_step_parity() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let root = decode_627()?;

        // Already satisfied at root.
        let satisfied =
            plan_scroll_route(r, &base_req(root, vec![0xDF_F0]), &AtomicBool::new(false));
        assert_eq!(satisfied["status"], "already_satisfied");
        assert_eq!(satisfied["metrics"]["expanded_states"], 0);
        assert_eq!(satisfied["metrics"]["discovered_states"], 1);
        assert_eq!(satisfied["metrics"]["all_ties_enumerated"], true);

        // Pick a real 1-step effect from evaluate_step and verify exact parity.
        let step1 = evaluate_step(r, None, &root, 0)?;
        let branch = step1
            .branches
            .iter()
            .find(|b| b.offer.is_some())
            .ok_or("missing replace branch")?;
        let target_id = branch.offer.ok_or("missing offer")?.effect_id;
        let req = base_req(root, vec![target_id]);
        let plan = plan_scroll_route(r, &req, &AtomicBool::new(false));
        assert_eq!(plan["status"], "found", "{plan}");
        let steps = plan["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing steps")?;
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0]["gained_effect_id"], target_id);
        assert_eq!(steps[0]["target_slot"], json!(branch.choice));
        assert_eq!(steps[0]["attempts_before"], root[51]);
        assert_eq!(steps[0]["attempts_after"], root[51] - 1);
        assert_eq!(steps[0]["counter_after"], word(&root, 12) + 1);
        Ok(())
    }

    #[test]
    fn route_multi_step_parity_and_depth5_benchmark() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let root = decode_627()?;

        // Walk 2 real steps forward to obtain a reachable multi-step target.
        let s1 = evaluate_step(r, None, &root, 0)?;
        let b1 = &s1.branches[1];
        let s2 = evaluate_step(r, None, &b1.record, 0)?;
        let b2 = s2
            .branches
            .iter()
            .find(|b| b.offer.is_some())
            .ok_or("missing step2 replace")?;
        let target = b2.offer.ok_or("missing offer")?.effect_id;
        let mut req = base_req(root, vec![target]);
        req.max_depth = 5;
        let plan = plan_scroll_route(r, &req, &AtomicBool::new(false));
        assert_eq!(plan["status"], "found", "{plan}");
        let steps = plan["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing steps")?;
        assert!(!steps.is_empty() && steps.len() <= 2);

        // Replay every step with evaluate_step verbatim to prove 1:1 parity.
        let mut cur = root;
        for step in steps {
            let single = evaluate_step(r, None, &cur, 0)?;
            let want_choice = step["target_slot"].as_u64().map(|n| n as usize);
            let matched = single
                .branches
                .iter()
                .find(|b| b.choice == want_choice)
                .ok_or("missing matching branch")?;
            assert_eq!(step["attempt_preserved"], matched.attempt_preserved);
            assert_eq!(step["counter_after"], matched.counter_after);
            assert_eq!(step["pity_after"], matched.pity_after);
            if let Some(offer) = matched.offer {
                assert_eq!(step["gained_effect_id"], offer.effect_id);
                assert_eq!(step["gained_value"], offer.value);
                assert_eq!(step["gained_roll"], offer.roll);
            }
            if let Some(paint) = matched.painting {
                assert_eq!(step["painting_effect_id"], paint.effect_id);
                assert_eq!(step["painting_slot"], paint.slot);
            }
            cur = matched.record;
        }

        // Depth-5 wall-clock benchmark searching for a reachable 3-target combo
        // that exercises the full depth-5 frontier (up to max_states).
        let mut bench_root = root;
        bench_root[51] = 10;
        let pool_idx = PoolIndex::build(r, s1.header.ctx, s1.header.mode)?;
        let mut bench_targets = Vec::new();
        let mut seen_groups = BTreeSet::new();
        for e in pool_idx.bucket(true, false).iter().rev() {
            let on_root = root[52..220]
                .as_chunks::<24>()
                .0
                .iter()
                .take(5)
                .any(|s| word(s, 4) == e.id);
            if !on_root && seen_groups.insert(e.group) {
                bench_targets.push(e.id);
                if bench_targets.len() == 3 {
                    break;
                }
            }
        }
        let mut bench_req = base_req(bench_root, bench_targets.clone());
        bench_req.max_depth = 5;
        bench_req.max_states = 50_000;
        bench_req.time_budget_ms = 30_000;
        let bench = plan_scroll_route(r, &bench_req, &AtomicBool::new(false));
        eprintln!(
            "scroll_route depth-5 bench: targets={bench_targets:x?} status={} expanded={} discovered={} elapsed_ms={} deepest={}",
            bench["status"],
            bench["metrics"]["expanded_states"],
            bench["metrics"]["discovered_states"],
            bench["metrics"]["elapsed_ms"],
            bench["metrics"]["deepest_complete_depth"],
        );
        assert_ne!(bench["status"], "insufficient_data");
        Ok(())
    }

    #[test]
    fn route_handles_preserve_attempt_on_last_attempt_and_counter_ceiling() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let mut root = decode_627()?;

        // Force last attempt (1) + preservation_threshold=10000 -> attempt preserved (1 -> 1).
        root[51] = 1;
        let s1 = evaluate_step(r, None, &root, 10_000)?;
        let b1 = &s1.branches[1];
        assert!(b1.attempt_preserved);
        assert_eq!(b1.attempts_after, 1);
        let s2 = evaluate_step(r, None, &b1.record, 10_000)?;
        let target = s2
            .branches
            .iter()
            .find(|b| b.offer.is_some())
            .ok_or("missing s2 offer")?
            .offer
            .ok_or("offer")?
            .effect_id;
        let mut req = base_req(root, vec![target]);
        req.preservation_threshold = 10_000;
        let plan = plan_scroll_route(r, &req, &AtomicBool::new(false));
        assert_eq!(plan["status"], "found", "{plan}");
        let steps = plan["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing steps")?;
        assert!(steps.iter().all(|s| s["attempt_preserved"] == true));
        assert!(steps.iter().all(|s| s["attempts_after"] == 1));

        // Counter at 65535 must NOT wrap and must return exhausted.
        let mut max_counter = decode_627()?;
        max_counter[12..14].copy_from_slice(&u16::MAX.to_le_bytes());
        let exhausted = plan_scroll_route(
            r,
            &base_req(max_counter, vec![target]),
            &AtomicBool::new(false),
        );
        assert_eq!(exhausted["status"], "exhausted");
        assert_eq!(exhausted["reason_code"], "counter_limit_reached");
        assert_eq!(exhausted["metrics"]["expanded_states"], 0);
        Ok(())
    }

    #[test]
    fn route_handles_locked_mask_across_painting_exchange_and_impossible_conflicts(
    ) -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let mut root = decode_627()?;
        // Force painting on step 1 with residual intact -> painting lands at slot 5.
        root[50] = 5;
        let s1 = evaluate_step(r, None, &root, 0)?;
        assert!(s1.painting.success);
        let paint_at = s1.branches[0].painting.ok_or("missing paint")?.slot;
        assert_eq!(paint_at, 5);
        assert_eq!(remap_locked_mask(1 << 4, &s1.branches[0].origins), 1 << 4);

        // Force painting exchange shift: put priority-4 placeholder ID 1 in slot 4
        // with Finishing Touches bit 28 already set so painting executes.
        let mut shift_root = root;
        shift_root[27] |= 16;
        shift_root[152..156].copy_from_slice(&1u32.to_le_bytes());
        shift_root[162] = 0x80;
        let s1_shift = evaluate_step(r, None, &shift_root, 0)?;
        assert!(s1_shift.painting.success);
        let projected = result_effects_json(&s1_shift.branches[0].record, 0);
        assert_eq!(projected[5]["effect_id"], 1);
        assert_eq!(projected[5]["star"], false);
        assert_eq!(projected[5]["is_grace"], false);
        assert_eq!(
            s1_shift.branches[0].painting.ok_or("missing paint")?.slot,
            4
        );
        assert_eq!(
            remap_locked_mask(1 << 4, &s1_shift.branches[0].origins),
            1 << 5
        );

        // Mutually exclusive targets: check conflict_group or conflict_mask across
        // reachable scroll-pool effects (or against root's current occupants).
        let pool_idx = PoolIndex::build(r, s1.header.ctx, s1.header.mode)?;
        let mut reachable_all = Vec::new();
        for reveal in [true, false] {
            for special in [false, true] {
                for e in pool_idx.bucket(reveal, special) {
                    if !reachable_all
                        .iter()
                        .any(|x: &crate::scroll_completion::PoolEntry| x.id == e.id)
                    {
                        reachable_all.push(e.clone());
                    }
                }
            }
        }
        if let Some((a_id, b_id, expected_code)) =
            reachable_all.iter().enumerate().find_map(|(i, a)| {
                reachable_all[i + 1..].iter().find_map(|b| {
                    if a.id == b.id {
                        return None;
                    }
                    if a.group == b.group {
                        Some((a.id, b.id, "conflict_group"))
                    } else if (a.mask0 & b.mask0) != 0 || (a.mask1 & b.mask1) != 0 {
                        Some((a.id, b.id, "conflict_mask"))
                    } else {
                        None
                    }
                })
            })
        {
            let impossible = plan_scroll_route(
                r,
                &base_req(decode_627()?, vec![a_id, b_id]),
                &AtomicBool::new(false),
            );
            assert_eq!(impossible["status"], "impossible");
            assert_eq!(impossible["reason_code"], expected_code);
        } else {
            // Fall back to checking fixed-slot capacity when this scroll pool has disjoint groups/masks.
            let mut req_cap = base_req(
                decode_627()?,
                vec![reachable_all[0].id, reachable_all[1].id],
            );
            req_cap.locked_mask = 0x1F; // lock all 5 occupied slots (no painting room for 2 new targets)
            let impossible = plan_scroll_route(r, &req_cap, &AtomicBool::new(false));
            assert_eq!(impossible["status"], "impossible");
            assert_eq!(impossible["reason_code"], "fixed_slot_capacity");
        }

        // Too many required effects (7 targets + 1 keep = 8 > 7).
        let mut too_many = base_req(
            decode_627()?,
            reachable_all.iter().take(7).map(|e| e.id).collect(),
        );
        too_many.keep_effect_ids = vec![reachable_all[7].id];
        let tm_res = plan_scroll_route(r, &too_many, &AtomicBool::new(false));
        assert_eq!(tm_res["status"], "impossible");
        assert_eq!(tm_res["reason_code"], "too_many_required_effects");

        // Unknown target effect -> impossible.
        let unknown = plan_scroll_route(
            r,
            &base_req(decode_627()?, vec![0xDEAD]),
            &AtomicBool::new(false),
        );
        assert_eq!(unknown["status"], "impossible");
        assert_eq!(unknown["reason_code"], "unknown_target_effect");
        Ok(())
    }

    #[test]
    fn equivalent_target_does_not_relax_an_exact_keep() {
        let goal = GoalCheck::new(&[1], &[vec![1, 2]], &[2]);
        let mut bytes = [0; 232];
        bytes[52] = 1;
        bytes[56] = 1;
        assert!(!goal.satisfied_by(&bytes));
        bytes[56] = 2;
        assert!(goal.satisfied_by(&bytes));
    }

    #[test]
    fn multi_id_group_preflight_rejects_only_when_every_choice_is_impossible() -> Result<(), String>
    {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let root = decode_627()?;
        let header = validate_scroll_state(r, &root, false)?;
        let pool = PoolIndex::build(r, header.ctx, header.mode)?;
        let reachable = pool
            .bucket(true, false)
            .first()
            .ok_or("missing reachable effect")?
            .id;

        let mixed = GoalCheck::new(&[], &[vec![0xDEAD, reachable]], &[]);
        assert!(preflight_targets(r, &pool, &header, &mixed, 0).is_none());

        let impossible = GoalCheck::new(&[], &[vec![0xDEAD, 0xBEEF]], &[]);
        assert_eq!(
            preflight_targets(r, &pool, &header, &impossible, 0).map(|result| result.0),
            Some("unknown_target_effect")
        );

        Ok(())
    }

    #[test]
    fn route_distinguishes_depth_state_cancel_and_bad_residual() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let mut root = decode_627()?;
        root[51] = 10;
        let header = validate_scroll_state(r, &root, false)?;
        let pool_idx = PoolIndex::build(r, header.ctx, header.mode)?;
        let candidate = pool_idx
            .bucket(true, false)
            .iter()
            .map(|e| e.id)
            .find(|&id| {
                !root[52..220]
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .take(5)
                    .any(|s| word(s, 4) == id)
            })
            .ok_or("missing candidate")?;

        // Cancelled before start.
        let cancelled =
            plan_scroll_route(r, &base_req(root, vec![candidate]), &AtomicBool::new(true));
        assert_eq!(cancelled["status"], "cancelled");

        // State limit (1 = root only).
        let mut state_lim_req = base_req(root, vec![candidate]);
        state_lim_req.max_states = 1;
        let state_lim = plan_scroll_route(r, &state_lim_req, &AtomicBool::new(false));
        assert_eq!(state_lim["status"], "state_limit");

        // Depth limit (1) when target is not found at depth 1.
        let s1 = evaluate_step(r, None, &root, 0)?;
        let not_at_depth1 = pool_idx
            .bucket(true, false)
            .iter()
            .map(|e| e.id)
            .find(|&id| {
                !root[52..220]
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .take(5)
                    .any(|s| word(s, 4) == id)
                    && !s1.offers.iter().any(|o| o.effect_id == id)
            })
            .ok_or("missing not_at_depth1")?;
        let mut depth_lim_req = base_req(root, vec![not_at_depth1]);
        depth_lim_req.max_depth = 1;
        let depth_lim = plan_scroll_route(r, &depth_lim_req, &AtomicBool::new(false));
        assert_eq!(depth_lim["status"], "depth_limit");
        assert_eq!(depth_lim["metrics"]["deepest_complete_depth"], 1);

        // Bad residual ID at painting destination slot fails closed with insufficient_data.
        let mut bad_res = decode_627()?;
        bad_res[50] = 5; // triggers painting
        let offset = 56 + 24 * 5;
        bad_res[offset..offset + 4].copy_from_slice(&0xFFFFu32.to_le_bytes());
        let failed = plan_scroll_route(
            r,
            &base_req(bad_res, vec![candidate]),
            &AtomicBool::new(false),
        );
        assert_eq!(failed["status"], "insufficient_data");
        assert_eq!(failed["reason_code"], "painting_residual_invalid");
        Ok(())
    }

    #[test]
    fn route_ties_enumerated_up_to_max_solutions() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let root = decode_627()?;
        // Any effect produced by painting (which fires on ALL branches? or Keep + replace)
        // produces ties at depth 1. Find a forced painting result.
        let mut painted_root = root;
        painted_root[50] = 5;
        let s1 = evaluate_step(r, None, &painted_root, 0)?;
        assert!(s1.painting.success);
        // Check if any painting_effect_id appears on >=2 branches at depth 1.
        let mut counts = HashMap::<u16, usize>::new();
        for b in &s1.branches {
            if let Some(p) = b.painting {
                *counts.entry(p.effect_id).or_default() += 1;
            }
        }
        if let Some((&tied_id, &cnt)) = counts.iter().find(|&(_, &c)| c >= 2) {
            let mut req = base_req(painted_root, vec![tied_id]);
            req.max_solutions = 3;
            let plan = plan_scroll_route(r, &req, &AtomicBool::new(false));
            assert_eq!(plan["status"], "found");
            let sols = plan["solutions"].as_array().ok_or("missing solutions")?;
            assert_eq!(sols.len(), cnt.min(3));
            assert_eq!(plan["metrics"]["all_ties_enumerated"], cnt <= 3);
        }
        Ok(())
    }

    #[test]
    fn route_contract_accepts_valid_and_rejects_invalid_for_both_roles() -> Result<(), String> {
        let mut contract = crate::Contract::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )?;
        contract.enable_pc30001()?;
        for method in [
            "save.scroll_completion_plan",
            "runtime.scroll_completion_plan",
        ] {
            let req = json!({
                "protocol": 1,
                "id": "sr-1",
                "method": method,
                "params": {
                    "record_hex": FEEDBACK_627_HEX,
                    "context_digest": "a".repeat(64),
                    "target_effect_ids": [0xDF_F0],
                    "keep_effect_ids": [0xB6_13],
                    "locked_mask": 0,
                    "preservation_threshold": 0,
                    "max_depth": 5,
                    "max_states": 50000,
                    "max_solutions": 3,
                    "time_budget_ms": 5000
                }
            });
            assert!(contract.request_valid(&req), "{method}");
            let mut bad = req.clone();
            bad["params"]["target_effect_ids"] = json!([]);
            assert!(!contract.request_valid(&bad));
            let mut bad2 = req.clone();
            bad2["params"]["extra"] = json!(true);
            assert!(!contract.request_valid(&bad2));
            let mut bad3 = req.clone();
            bad3["params"]["max_depth"] = json!(20);
            bad3["params"]["lock_default_painting"] = json!(true);
            assert!(contract.request_valid(&bad3));
            bad3["params"]["max_depth"] = json!(21);
            assert!(!contract.request_valid(&bad3));

            let resp = json!({
                "protocol": 1,
                "id": "sr-1",
                "ok": true,
                "result": {
                    "job_id": "a".repeat(32),
                    "kind": method,
                    "state": "completed",
                    "sequence": 1,
                    "cancellable": false,
                    "progress": null,
                    "result": build_plan_json(
                        RouteStatus::AlreadySatisfied,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                        RouteMetrics {
                            expanded_states: 0,
                            discovered_states: 1,
                            elapsed_ms: 1,
                            deepest_complete_depth: 0,
                            all_ties_enumerated: true,
                        },
                    ),
                    "error": null
                }
            });
            assert!(contract.response_valid(&resp), "{method}");
            let mut changed = resp.clone();
            for code in [
                "transition_unavailable",
                "painting_residual_invalid",
                "pool_index_failed",
                "unreachable_in_scroll_pool",
                "counter_limit_reached",
            ] {
                changed["result"]["result"]["reason_code"] = json!(code);
                assert!(contract.response_valid(&changed), "{method} {code}");
            }
            changed["result"]["result"]["reason_code"] = json!("obsolete");
            assert!(!contract.response_valid(&changed), "{method}");
        }
        Ok(())
    }
}
