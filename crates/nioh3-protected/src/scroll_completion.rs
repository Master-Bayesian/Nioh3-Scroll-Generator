//! Read-only, generation-context-bound ordinary scroll completion prediction.

use crate::HostError;
use nioh3_domain::{
    effect::EffectTableIndex,
    record::ScrollRecordBytes,
    scroll_completion::{predict, Replacement},
};
use nioh3_worker::{EngineContext, GameFileVersion};
use serde_json::{json, Value};
use std::path::Path;

fn effect(value: &Replacement) -> Value {
    json!({"slot":value.slot,"effect_id":value.effect_id,"roll":value.roll,"value":value.value})
}

pub(crate) fn decode_record_hex(text: &str) -> Result<ScrollRecordBytes, HostError> {
    if text.len() != 0xE8 * 2 {
        return Err(HostError::invalid_request());
    }
    let bytes: Result<Vec<u8>, _> = text
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|v| u8::from_str_radix(v, 16).ok())
                .ok_or_else(HostError::invalid_request)
        })
        .collect();
    ScrollRecordBytes::from_slice(&bytes?).map_err(|_| HostError::invalid_request())
}

pub(crate) fn context_supports_pc3(context: &EngineContext) -> bool {
    matches!(
        context,
        EngineContext::Production(c)
            if matches!(
                c.game_file_version,
                GameFileVersion(3, 0, 1, 0)
                    | GameFileVersion(3, 0, 2, 0)
                    | GameFileVersion(3, 1, 1, 0)
            )
    )
}

pub fn prediction_json(
    data_root: &Path,
    context: &EngineContext,
    params: &Value,
) -> Result<Value, HostError> {
    let supported = matches!(context,EngineContext::Production(c) if c.game_file_version==GameFileVersion(2,0,2,0));
    let pc = context_supports_pc3(context);
    if (!supported && !pc) || params["context_digest"].as_str() != Some(context.digest()) {
        return Err(HostError::rejected(
            "Scroll prediction requires the matching production context",
        ));
    }
    let text = params["record_hex"]
        .as_str()
        .ok_or_else(HostError::invalid_request)?;
    let record = decode_record_hex(text)?;
    if pc {
        let threshold = params
            .get("preservation_threshold")
            .map_or(Some(0), Value::as_u64)
            .filter(|n| *n <= 10000)
            .ok_or_else(HostError::invalid_request)?;
        return installed_prediction(&crate::pc30001::installed()?.r, &record, threshold as u32)
            .map_err(HostError::rejected);
    }
    let resource = nioh3_data::load_effect_resource_for_file_version(data_root, (2, 0, 2, 0))
        .map_err(|e| HostError::rejected(format!("Scroll prediction tables unavailable: {e:?}")))?;
    let tables = EffectTableIndex::from_resource(&resource)
        .map_err(|e| HostError::rejected(format!("{e:?}")))?;
    let prediction = predict(&tables, &record).map_err(|e| {
        HostError::rejected(format!("Scroll completion prediction rejected: {e:?}"))
    })?;
    Ok(json!({"completion_prediction":{
        "ordinary_completion_only":true,"reveal_status":"unknown",
        "seed":record.displayed_seed(),"counter":record.completion_salt(),"pity":record.as_bytes()[50],"attempts":record.as_bytes()[51],
        "candidates":prediction.candidates.iter().map(effect).collect::<Vec<_>>(),
        "painting":{"eligible":prediction.painting.eligible,"draw":prediction.painting.draw,
            "threshold":prediction.painting.threshold,"success":prediction.painting.success},
        "branches":prediction.branches.iter().map(|branch|json!({"choice":branch.choice,
            "painting_effect":branch.painting_effect.as_ref().map(effect),
            "record_hex":branch.record.as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>()
        })).collect::<Vec<_>>()
    }}))
}

use crate::pc30001::{long, word};
use nioh3_pc30001::{
    scroll_engine::{self as sc, CandidateFilter, CandidateSlot, ScrollContext},
    Resources, Revision, Stream,
};

pub(crate) type Slots = [[u8; 24]; 7];

#[derive(Clone, Copy, Debug)]
pub(crate) struct ValidatedScrollHeader {
    pub ctx: ScrollContext,
    pub revision: Revision,
    pub mode: u8,
    pub level: u16,
    pub seed: u32,
    pub counter: u16,
    pub pity: u8,
    pub attempts: u8,
    pub occupied: usize,
    pub finished: bool,
    pub finishing_slot: Option<usize>,
    pub painted: bool,
    pub slots: Slots,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollOffer {
    pub slot: usize,
    pub bytes: [u8; 24],
    pub effect_id: u16,
    pub roll: u8,
    pub value: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollPaintingInfo {
    pub eligible: bool,
    pub draw: u32,
    pub threshold: u32,
    pub success: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ScrollBranchStep {
    pub choice: Option<usize>,
    pub offer: Option<ScrollOffer>,
    pub replaced_effect_id: Option<u16>,
    pub painting: Option<ScrollOffer>,
    pub finishing_success: bool,
    pub finishing_new_rarity: Option<u8>,
    pub finishing_grace_effect_id: Option<u16>,
    pub finishing_boosted_slots: Vec<u8>,
    pub attempt_preserved: bool,
    pub attempts_before: u8,
    pub attempts_after: u8,
    pub counter_after: u16,
    pub pity_after: u8,
    /// Origin mapping from `exchange_tracking_all`: `origins[new_idx]` is the
    /// physical slot index before sorting. Identity `[0,1,2,3,4,5,6]` when
    /// painting did not run.
    pub origins: [usize; 7],
    pub record: [u8; 232],
}

#[derive(Clone, Debug)]
pub(crate) struct ScrollStepPlan {
    pub header: ValidatedScrollHeader,
    pub offers: Vec<ScrollOffer>,
    pub painting: ScrollPaintingInfo,
    pub branches: Vec<ScrollBranchStep>,
}

/// Pre-indexed scroll candidate table for one fixed `(ctx, mode)`.
/// Preserves the exact row iteration order and weight calculations of
/// `Resources::candidates`.
#[derive(Clone, Debug)]
pub(crate) struct PoolEntry {
    pub id: u16,
    pub group: u16,
    pub category: u8,
    pub mask0: u32,
    pub mask1: u32,
    pub weight: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct PoolIndex {
    pub ctx: ScrollContext,
    pub mode: u8,
    pub base_caps: [u8; 32],
    /// Indexed by `(usize::from(reveal) << 1) | usize::from(special)`.
    entries: [Vec<PoolEntry>; 4],
}

impl PoolIndex {
    pub(crate) fn build(r: &Resources, ctx: ScrollContext, mode: u8) -> Result<Self, String> {
        let school = long(r.item(ctx.item)?, 176);
        let weight_ctx = ctx.weight()?;
        let base_caps = r.capacities(ctx.grade);
        let col_false = r.weight_slot(ctx.item, mode, false)?;
        let col_true = r.weight_slot(ctx.item, mode, true)?;
        let mut entries: [Vec<PoolEntry>; 4] = Default::default();
        for x in r.effect.rows().iter().skip(1) {
            if !x[206..214].iter().any(|&b| b != 0) {
                continue;
            }
            let flags = long(x, 28);
            if flags & 64 == 0
                || flags & 4 != 0 && school & 2048 == 0
                || flags & 8 != 0 && school & 4096 == 0
            {
                continue;
            }
            let id = word(x, 0);
            let group = word(x, 2);
            let g_row = r.group(group)?;
            let category = word(g_row, 36) as u8;
            if base_caps.get(usize::from(category)).copied().unwrap_or(0) == 0 {
                continue;
            }
            let mask0 = long(g_row, 84);
            let mask1 = long(g_row, 88);
            let w_false = r.effect_weight(x, col_false, weight_ctx)?;
            let w_true = r.effect_weight(x, col_true, weight_ctx)?;
            for (reveal, w) in [(false, w_false), (true, w_true)] {
                if w == 0 {
                    continue;
                }
                for special in [false, true] {
                    if (CandidateSlot::Replacement { special }).matches(flags, x[32] & 8 != 0) {
                        let bucket = (usize::from(reveal) << 1) | usize::from(special);
                        entries[bucket].push(PoolEntry {
                            id,
                            group,
                            category,
                            mask0,
                            mask1,
                            weight: w,
                        });
                    }
                }
            }
        }
        Ok(Self {
            ctx,
            mode,
            base_caps,
            entries,
        })
    }

    pub(crate) fn bucket(&self, reveal: bool, special: bool) -> &[PoolEntry] {
        &self.entries[(usize::from(reveal) << 1) | usize::from(special)]
    }

    pub(crate) fn candidates(
        &self,
        r: &Resources,
        reveal: bool,
        special: bool,
        old: Option<u16>,
        prior_groups: &[u16],
        caps: &[u8; 32],
    ) -> Result<Vec<(u16, u32)>, String> {
        let mut prior_masks = Vec::with_capacity(prior_groups.len());
        for &prior in prior_groups {
            let p = r.group(prior)?;
            prior_masks.push((prior, long(p, 84), long(p, 88)));
        }
        let mut out = Vec::new();
        'row: for entry in self.bucket(reveal, special) {
            if Some(entry.id) == old || caps[usize::from(entry.category)] == 0 {
                continue;
            }
            for &(prior, pm0, pm1) in &prior_masks {
                if entry.group == prior || (pm0 & entry.mask0) != 0 || (pm1 & entry.mask1) != 0 {
                    continue 'row;
                }
            }
            out.push((entry.id, entry.weight));
        }
        Ok(out)
    }
}

pub(crate) fn validate_scroll_state(
    r: &Resources,
    b: &[u8; 232],
    require_attempts: bool,
) -> Result<ValidatedScrollHeader, String> {
    let item_id = word(b, 0);
    let ctx = ScrollContext::new(item_id, b[48])?;
    let rev = Revision::read(b[15])?;
    let level = u16::from_le_bytes([b[6], b[7]]);
    let seed = long(b, 32);
    let counter = word(b, 12);
    let (pity, attempts) = (b[50], b[51]);
    if !(1..=200).contains(&level) {
        return Err("invalid level".into());
    }
    if require_attempts && attempts == 0 {
        return Err("invalid level or no attempts".into());
    }
    let (mode, _) = r
        .scroll_math
        .mode_terrain(rev, sc::playthrough(ctx.item)?, seed)?;
    let mut slots = [[0; 24]; 7];
    slots.as_flattened_mut().copy_from_slice(&b[52..220]);
    let mut n = 0;
    let mut finishing_slot = None;
    for (i, s) in slots.iter().enumerate() {
        // PC 3.0.2.0 2504C7C..9F / 2500E21..7C: occupancy is strictly prefix word != 0.
        // Trailing zero-prefix slots (including residual Grace IDs) are unoccupied.
        if word(s, 0) == 0 {
            continue;
        }
        if n != i {
            return Err(format!("slot {i}: occupied slot after empty slot"));
        }
        let id = long(s, 4);
        if id == 0 || id == u32::MAX {
            return Err(format!("slot {i}: invalid effect id {id:#x}"));
        }
        let id_u16 =
            u16::try_from(id).map_err(|_| format!("slot {i}: unsupported effect id {id:#x}"))?;
        let _x = r
            .effect(id_u16)
            .map_err(|_| format!("slot {i}: unknown effect id {id_u16}"))?;
        // For Unfinished Masterpiece (ID 1), byte +0x0C stores the Finishing
        // Touches pity counter (saturates at 255 per 0x24FE48C, clamped to 100
        // on read per 0x2502510).
        if id_u16 == 1 && finishing_slot.is_none() {
            finishing_slot = Some(i);
        } else if s[12] > 100 {
            return Err(format!("slot {i}: roll out of range ({})", s[12]));
        }
        if s[13] & 63 >= 32 {
            return Err(format!("slot {i}: category out of range ({})", s[13] & 63));
        }
        // PC 3.0.2.0 201FBA / 201FE6..F2 resolves exclusion groups from the effect
        // table rather than comparing against the stored prefix word.
        n += 1;
    }
    if n == 0 {
        return Err("empty scroll".into());
    }
    Ok(ValidatedScrollHeader {
        ctx,
        revision: rev,
        mode,
        level,
        seed,
        counter,
        pity,
        attempts,
        occupied: n,
        finished: b[27] & 16 != 0,
        finishing_slot,
        painted: b[27] & 32 != 0,
        slots,
    })
}

fn describe_offer(slot: usize, s: &[u8; 24]) -> ScrollOffer {
    ScrollOffer {
        slot,
        bytes: *s,
        effect_id: word(s, 4),
        roll: s[12],
        value: long(s, 8) as i32,
    }
}

fn replace_slot(
    r: &Resources,
    pool_index: Option<&PoolIndex>,
    header: &ValidatedScrollHeader,
    source: &Slots,
    target: usize,
    salt: u16,
    prior: &[u16],
) -> Result<[u8; 24], String> {
    let ctx = header.ctx;
    let n = header.occupied;
    // Preserve all 7 physical (id, roll) pairs for reroll_seed (2500CE7..D4B).
    let entries = source.map(|s| (long(&s, 4), s[12]));
    let (_, mut rng) = sc::reroll_seed(header.seed, ctx.grade, target as u8, salt, entries)?;
    let matched_pool_index = pool_index.filter(|idx| {
        idx.ctx.item == ctx.item && idx.ctx.grade == ctx.grade && idx.mode == header.mode
    });
    let mut caps = matched_pool_index.map_or_else(|| r.capacities(ctx.grade), |idx| idx.base_caps);
    let mut used = [0; 32];
    let mut groups = prior.to_vec();
    for (i, s) in source[..n].iter().enumerate() {
        if i == target {
            continue;
        }
        let id_u16 = u16::try_from(long(s, 4))
            .map_err(|_| format!("slot {i}: unsupported effect id {:#x}", long(s, 4)))?;
        let effect = r
            .effect(id_u16)
            .map_err(|_| format!("slot {i}: unknown effect id {id_u16}"))?;
        groups.push(word(effect, 2));
        if s[14] & 3 == 0 {
            let c = usize::from(s[13] & 63);
            caps[c] = caps[c].saturating_sub(1);
            used[c] += 1;
        }
    }
    if target < n && !r.category_pool(ctx.grade, &used)?.is_empty() {
        r.category_allocator(ctx.grade, &mut used, 0, &mut rng)?;
    }
    // Preserve target tail on occupied replacements (tested by installed_calamity_path_round_trips);
    // for painting into target == n, mask tail_1 to bit 0 per PC 3.0.2.0 2500DB6..DC2.
    let tail_1 = if target < n {
        long(&source[target], 0x14)
    } else {
        long(&source[target], 0x14) & 1
    };
    // PC 3.0.2.0 2500FA2 compares the original target ID even when target == n.
    let old = match long(&source[target], 4) {
        0 | u32::MAX => None,
        raw => u16::try_from(raw).ok(),
    };
    let pool = match matched_pool_index {
        Some(idx) => idx.candidates(r, target < n, tail_1 & 1 != 0, old, &groups, &caps)?,
        None => r.candidates(
            ctx,
            CandidateFilter {
                column: r.weight_slot(ctx.item, header.mode, target < n)?,
                old,
                prior_groups: &groups,
                caps: &caps,
                slot: CandidateSlot::replacement(tail_1),
            },
        )?,
    };
    let (id, v) = r.replacement(&pool, ctx.grade, header.level, &mut rng)?;
    if v.category >= 32 {
        return Err("unsupported category".into());
    }
    let mut result = [0; 24];
    if target < n {
        result[0x10..].copy_from_slice(&source[target][0x10..]);
    } else {
        result[0x14..0x18].copy_from_slice(&tail_1.to_le_bytes());
    }
    result[4..6].copy_from_slice(&id.to_le_bytes());
    result[14] = (r.effect(id)?[32] >> 1) & 4;
    v.apply(&mut result);
    Ok(result)
}

fn validate_painting_effect(r: &Resources, i: usize, raw: u32) -> Result<&[u8; 216], String> {
    if raw == 0 {
        return Err(format!("slot {i}: invalid effect id {raw:#x}"));
    }
    let id = u16::try_from(raw).map_err(|_| format!("slot {i}: unsupported effect id {raw:#x}"))?;
    r.effect(id)
        .map_err(|_| format!("slot {i}: unknown effect id {id}"))
}

/// Shared single-step ordinary-clear transition used verbatim by both
/// `installed_prediction` and the bounded BFS route planner in `scroll_route`.
///
/// Generates ALL native offers in native order BEFORE any caller-side lock
/// filtering so `prior_groups` exclusion matches the game identically.
pub(crate) fn evaluate_step(
    r: &Resources,
    pool_index: Option<&PoolIndex>,
    b: &[u8; 232],
    threshold: u32,
) -> Result<ScrollStepPlan, String> {
    evaluate_checked_step(r, pool_index, b, threshold).map_err(|error| match error {
        StepError::Residual(detail) | StepError::Transition(detail) => detail,
    })
}

#[derive(Debug)]
pub(crate) enum StepError {
    Residual(String),
    Transition(String),
}
impl From<String> for StepError {
    fn from(detail: String) -> Self {
        Self::Transition(detail)
    }
}

pub(crate) fn evaluate_checked_step(
    r: &Resources,
    pool_index: Option<&PoolIndex>,
    b: &[u8; 232],
    threshold: u32,
) -> Result<ScrollStepPlan, StepError> {
    let header = validate_scroll_state(r, b, true)?;
    let next = header
        .counter
        .checked_add(1)
        .ok_or_else(|| "counter overflow".to_owned())?;
    let n = header.occupied;
    let mut prior = Vec::new();
    let mut offers = Vec::new();
    for (i, s) in header.slots[..n].iter().enumerate() {
        if s[13] & 64 != 0 || s[14] & 2 != 0 || long(s, 4) == 1 {
            continue;
        }
        let new = replace_slot(
            r,
            pool_index,
            &header,
            &header.slots,
            i,
            header.counter,
            &prior,
        )?;
        prior.push(word(&new, 0));
        offers.push(describe_offer(i, &new));
    }
    // Mission completion (0x1FB83C7..0x1FB840C) runs Finishing Touches
    // (0x236DBAC -> 0x24FF100) before Revision/Painting (0x236DB38 -> 0x24FEF04).
    // While an Unfinished Masterpiece (ID 1) is eligible for Finishing Touches,
    // Revision does not run on the same clear.
    let finishing_slot = if !header.finished {
        header.finishing_slot
    } else {
        None
    };
    let finishing_eligible = finishing_slot.is_some();
    let finishing_upgrade = if let Some(id1_idx) = finishing_slot {
        let ft_pity = header.slots[id1_idx][12];
        let ft_ticket = r.finishing_ticket_at(header.seed, ft_pity)?;
        if ft_ticket.accepted() {
            let max_grade = if header.revision == Revision::Expanded {
                5
            } else {
                4
            };
            let new_grade = (header.ctx.grade.get() + 1).min(max_grade);
            let new_ctx = ScrollContext::new(header.ctx.item, new_grade)?;
            let gpool = r.grace_pool(
                new_ctx.weight()?,
                sc::grace_mask(header.ctx.item, header.seed),
                u32::MAX,
                false,
            )?;
            if gpool.is_empty() {
                return Err(StepError::Transition(format!(
                    "missing R{new_grade} grace pool for finishing touches"
                )));
            }
            let mut grng = Stream::new(header.seed & sc::DISPLAY_MASK);
            let grace_id = sc::draw_weighted(&gpool, &mut grng)?;
            let norm = r.normalize_slot(
                grace_id,
                0,
                new_ctx.grade.value_level(header.level),
                false,
                false,
            )?;
            let mut grace_slot = [0u8; 24];
            grace_slot[4..6].copy_from_slice(&grace_id.to_le_bytes());
            grace_slot[14] = 0x82;
            norm.apply(&mut grace_slot);
            Some((id1_idx, new_ctx, grace_slot))
        } else {
            None
        }
    } else {
        None
    };

    let ticket = r.painting_ticket(header.seed, header.pity)?;
    let eligible = !finishing_eligible && n < 7 && !header.painted && r.painting_eligible(b[48], n);
    let success = eligible && ticket.accepted();
    let preserved = sc::preserve_attempt(header.seed, header.counter, threshold);
    if success {
        // Validate the original residual before any branch overwrites it.
        let raw = long(&header.slots[n], 4);
        if raw != u32::MAX {
            validate_painting_effect(r, n, raw).map_err(StepError::Residual)?;
        }
    }
    let attempts_after = header.attempts - u8::from(!preserved);
    let mut branches = Vec::with_capacity(1 + offers.len());
    for choice in std::iter::once(None).chain(offers.iter().copied().map(Some)) {
        let mut bytes = *b;
        let mut after = header.slots;
        let replaced_effect_id = choice.map(|offer| {
            let old_id = word(&after[offer.slot], 4);
            after[offer.slot] = offer.bytes;
            old_id
        });
        bytes[12..14].copy_from_slice(&next.to_le_bytes());
        bytes[51] = attempts_after;
        let mut origins = [0, 1, 2, 3, 4, 5, 6];
        let mut boosted = [false; 7];
        let painting = if let Some((id1_idx, new_ctx, grace_slot)) = finishing_upgrade {
            after[id1_idx] = grace_slot;
            // 0x250008C upgrades non-Grace rolls only when reaching R5.
            if new_ctx.grade.get() >= 5 {
                let d = header.seed & sc::DISPLAY_MASK;
                let mut brng = Stream::new(
                    (d + 5)
                        .wrapping_shl(16)
                        .wrapping_add(5)
                        .wrapping_add(d >> 16),
                );
                let vlevel = new_ctx.grade.value_level(header.level);
                for (index, slot) in after[..n].iter_mut().enumerate() {
                    if slot[14] & 2 != 0 || long(slot, 4) == u32::MAX {
                        continue;
                    }
                    let old_roll = slot[12];
                    let new_roll = r.roll(new_ctx.grade, &mut brng)?;
                    if new_roll > old_roll {
                        let eff_id = word(slot, 4);
                        let norm = r.normalize_slot(eff_id, new_roll, vlevel, false, false)?;
                        slot[8..12].copy_from_slice(&norm.value.to_le_bytes());
                        boosted[index] = true;
                        slot[12] = new_roll;
                    }
                }
            }
            origins = r.exchange_tracking_all(header.ctx.item, &mut after)?;
            bytes[48] = new_ctx.grade.get();
            bytes[27] |= 16;
            None
        } else if let Some(id1_idx) = finishing_slot {
            // 0x24FE48C saturates the Unfinished Masterpiece pity byte at 255.
            after[id1_idx][12] = after[id1_idx][12].saturating_add(1);
            None
        } else if success {
            let new = replace_slot(r, pool_index, &header, &after, n, next, &[])?;
            after[n] = new;
            // PC 3.0.2.0 3478C2..34798F refreshes all seven prefixes before 347CB4.
            for (i, slot) in after.iter_mut().enumerate() {
                let raw = long(slot, 4);
                if raw == u32::MAX {
                    continue;
                }
                let effect = validate_painting_effect(r, i, raw).map_err(StepError::Residual)?;
                slot[..2].copy_from_slice(&effect[2..4]);
            }
            origins = r.exchange_tracking_all(header.ctx.item, &mut after)?;
            let at = origins
                .iter()
                .position(|&origin| origin == n)
                .ok_or_else(|| "painting slot tracking failed".to_string())?;
            bytes[27] |= 32;
            Some(describe_offer(at, &after[at]))
        } else {
            if eligible {
                bytes[50] = sc::failed_pity(header.pity);
            }
            None
        };
        bytes[52..220].copy_from_slice(after.as_flattened());
        branches.push(ScrollBranchStep {
            choice: choice.map(|o| o.slot),
            offer: choice,
            replaced_effect_id,
            painting,
            finishing_success: finishing_upgrade.is_some(),
            finishing_new_rarity: finishing_upgrade.map(|(_, ctx, _)| ctx.grade.get()),
            finishing_grace_effect_id: finishing_upgrade.map(|(_, _, slot)| word(&slot, 4)),
            finishing_boosted_slots: origins
                .iter()
                .enumerate()
                .filter_map(|(i, &origin)| boosted[origin].then_some(i as u8))
                .collect(),
            attempt_preserved: preserved,
            attempts_before: header.attempts,
            attempts_after,
            counter_after: next,
            pity_after: bytes[50],
            origins,
            record: bytes,
        });
    }
    Ok(ScrollStepPlan {
        header,
        offers,
        painting: ScrollPaintingInfo {
            eligible,
            draw: ticket.draw,
            threshold: ticket.threshold,
            success,
        },
        branches,
    })
}

fn offer_json(offer: &ScrollOffer) -> Value {
    json!({"slot":offer.slot,"effect_id":offer.effect_id,"roll":offer.roll,"value":offer.value})
}

fn installed_prediction(
    r: &Resources,
    record: &ScrollRecordBytes,
    threshold: u32,
) -> Result<Value, String> {
    let b: &[u8; 232] = record.as_bytes();
    let step = evaluate_step(r, None, b, threshold)?;
    let candidates: Vec<_> = step.offers.iter().map(offer_json).collect();
    let branches: Vec<_> = step
        .branches
        .iter()
        .map(|branch| {
            json!({
                "choice": branch.choice,
                "painting_effect": branch.painting.as_ref().map(offer_json),
                "record_hex": branch.record.iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
            })
        })
        .collect();
    Ok(json!({
        "completion_prediction": {
            "ordinary_completion_only": true,
            "reveal_status": "unknown",
            "seed": step.header.seed,
            "counter": step.header.counter,
            "pity": step.header.pity,
            "attempts": step.header.attempts,
            "candidates": candidates,
            "painting": {
                "eligible": step.painting.eligible,
                "draw": step.painting.draw,
                "threshold": step.painting.threshold,
                "success": step.painting.success,
            },
            "branches": branches,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEEDBACK_627_HEX: &str = "04e610010100b400b400000000000001b700b700415bf3118000800f1ed60000efc74f0f00000000612c26000000000004040003c5ec000013b6000096000000574d0400000000000000000011370000f0df000096000000570d04000000000000000000804c000047460000120000006403000000000000000000005bbe000053ea00000f00000064110000000000000000000053a900007a3e0000500000006417000000000000000000000000000068ce000000000000000c0200000000000000000000000000ffffffff00000000000000000000000000000000000000000000000000000000";

    fn decode_record(hex: &str) -> Result<ScrollRecordBytes, String> {
        let bytes: Vec<u8> = hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("zz"), 16).unwrap_or(0)
            })
            .collect();
        ScrollRecordBytes::from_slice(&bytes).map_err(|e| format!("{e:?}"))
    }

    // Keep the full post-sort record. The forecast may model one extra
    // attempt only on an exhausted *copy*. A positive count must have no
    // other effect on the ordinary-completion projection.
    #[test]
    fn installed_completion_forecast_replays_choices_and_extra_attempts() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let mut capture = std::collections::BTreeMap::new();
        let mut compared = 0;
        let original = decode_record(FEEDBACK_627_HEX)?;
        let root = *original.as_bytes();
        let mut roots = Vec::new();
        for remaining in [root[51], 1] {
            let mut start = root;
            start[51] = remaining;
            roots.push(start.iter().map(|b| format!("{b:02x}")).collect::<String>());
            let step = evaluate_step(&eq.r, None, &start, 0)?;
            for first in 0..step.branches.len() {
                let mut input = start;
                for round in 0..10 {
                    if input[51] == 0 {
                        input[51] = 1;
                    }
                    let key = input.iter().map(|b| format!("{b:02x}")).collect::<String>();
                    let record = decode_record(&key)?;
                    let actual = installed_prediction(&eq.r, &record, 0)?;
                    assert_eq!(record.as_bytes(), &input);
                    assert_eq!(actual["completion_prediction"]["attempts"], input[51]);
                    assert_eq!(actual["completion_prediction"]["counter"], word(&input, 12));
                    let mut control = input;
                    control[51] = input[51] + 1;
                    let left = evaluate_step(&eq.r, None, &input, 0)?;
                    let right = evaluate_step(&eq.r, None, &control, 0)?;
                    assert_eq!(
                        left.offers.iter().map(offer_json).collect::<Vec<_>>(),
                        right.offers.iter().map(offer_json).collect::<Vec<_>>()
                    );
                    assert_eq!(left.painting.draw, right.painting.draw);
                    assert_eq!(left.painting.success, right.painting.success);
                    assert_eq!(left.branches.len(), right.branches.len());
                    for (a, b) in left.branches.iter().zip(&right.branches) {
                        assert_eq!(a.choice, b.choice);
                        assert_eq!(
                            a.painting.as_ref().map(offer_json),
                            b.painting.as_ref().map(offer_json)
                        );
                        let mut normalized = b.record;
                        normalized[51] -= 1;
                        assert_eq!(normalized, a.record);
                        assert_eq!(a.record[51], input[51] - 1);
                        assert_eq!(word(&a.record, 12), word(&input, 12) + 1);
                        compared += 1;
                        // The UI can compare immediate alternatives from any
                        // visible row. No recursive tree is materialized here.
                        let mut child = a.record;
                        child[51] = child[51].max(1);
                        let child_key =
                            child.iter().map(|b| format!("{b:02x}")).collect::<String>();
                        if let std::collections::btree_map::Entry::Vacant(entry) =
                            capture.entry(child_key)
                        {
                            let child_record = decode_record(entry.key())?;
                            entry.insert(installed_prediction(&eq.r, &child_record, 0)?);
                        }
                    }
                    input = left.branches[if round == 0 { first } else { 0 }].record;
                    capture.insert(key, actual);
                }
            }
        }
        assert_eq!(original.as_bytes(), &root);
        assert!(compared >= 100);
        eprintln!(
            "PC ordinary completion records={}, attempt controls={compared}",
            capture.len()
        );
        if let Some(dir) = std::env::var_os("NIOH3_SCROLL_FORECAST_ARTIFACTS") {
            let root = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            std::fs::write(
                root.join("installed-forecast.json"),
                serde_json::to_vec(&json!({
                    "roots":roots,"compared":compared,"predictions":capture
                }))
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    #[test]
    fn pool_index_matches_resources_candidates_order_and_weights() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let record = decode_record(FEEDBACK_627_HEX)?;
        let b: &[u8; 232] = record.as_bytes();
        let header = validate_scroll_state(r, b, false)?;
        let idx = PoolIndex::build(r, header.ctx, header.mode)?;
        let caps = r.capacities(header.ctx.grade);
        let sample_group = word(r.effect(0xDF_F0)?, 2);
        for reveal in [false, true] {
            let col = r.weight_slot(header.ctx.item, header.mode, reveal)?;
            for special in [false, true] {
                for (old, prior) in [(None, &[][..]), (Some(0xDF_F0), &[sample_group][..])] {
                    let expected = r.candidates(
                        header.ctx,
                        CandidateFilter {
                            column: col,
                            old,
                            prior_groups: prior,
                            caps: &caps,
                            slot: CandidateSlot::Replacement { special },
                        },
                    )?;
                    let actual = idx.candidates(r, reveal, special, old, prior, &caps)?;
                    assert_eq!(actual, expected, "reveal={reveal} special={special}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn forced_painting_normalizes_residual_and_tracks_exchange() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let mut source = *decode_record(FEEDBACK_627_HEX)?.as_bytes();
        source[50] = 5;
        for residual in [true, false] {
            let mut raw = source;
            if residual {
                raw.copy_within(172..196, 196);
            } else {
                // Mark Finishing Touches already done (bit 28) so painting runs
                // and shifts priority-4 placeholder ID 1 from slot 4 to slot 5.
                raw[27] |= 16;
                raw[152..156].copy_from_slice(&1u32.to_le_bytes());
                raw[162] = 0x80;
            }
            let record = ScrollRecordBytes::from_slice(&raw).map_err(|e| format!("{e:?}"))?;
            let prediction = installed_prediction(r, &record, 0)?;
            assert_eq!(record.as_bytes(), &raw);
            let cp = &prediction["completion_prediction"];
            assert_eq!(cp["painting"]["success"], true);
            for branch in cp["branches"].as_array().ok_or("missing array")? {
                let next = decode_record(branch["record_hex"].as_str().ok_or("missing record")?)?;
                let slots = next.as_bytes()[52..220].as_chunks::<24>().0;
                let count = if residual { 7 } else { 6 };
                assert_eq!(slots.iter().filter(|s| word(*s, 0) != 0).count(), count);
                for slot in &slots[..count] {
                    assert_eq!(word(slot, 0), word(r.effect(word(slot, 4))?, 2));
                }
                let at = if residual { 5 } else { 4 };
                if branch["choice"].is_null() {
                    let expected = [0xb613, 0xdff0, 0x4647, 0xea53, 0x3e7a];
                    for (slot, expected_id) in slots[..at].iter().zip(expected) {
                        assert_eq!(long(slot, 4), expected_id);
                    }
                }
                assert_eq!(branch["painting_effect"]["slot"], at);
                assert_eq!(branch["painting_effect"]["effect_id"], word(&slots[at], 4));
                assert_eq!(long(&slots[at + 1], 4), if residual { 0xCE68 } else { 1 });
                installed_prediction(r, &next, 0)?;
            }
        }
        assert_eq!(long(&source, 176), 52840);
        for id in [52840u32, u32::MAX] {
            let mut raw = source;
            raw[176..180].copy_from_slice(&id.to_le_bytes());
            let record = ScrollRecordBytes::from_slice(&raw).map_err(|e| format!("{e:?}"))?;
            let prediction = installed_prediction(r, &record, 0)?;
            assert_eq!(
                prediction["completion_prediction"]["painting"]["success"],
                true
            );
        }
        for (slot, id, expected) in [
            (5, 0xffffu32, "slot 5: unknown effect id 65535"),
            (5, 0, "slot 5: invalid effect id 0x0"),
            (5, 0x10000, "slot 5: unsupported effect id 0x10000"),
            (6, 0xffff, "slot 6: unknown effect id 65535"),
        ] {
            let mut raw = source;
            let offset = 56 + 24 * slot;
            raw[offset..offset + 4].copy_from_slice(&id.to_le_bytes());
            let record = ScrollRecordBytes::from_slice(&raw).map_err(|e| format!("{e:?}"))?;
            let error = installed_prediction(r, &record, 0)
                .err()
                .ok_or("expected rejection")?;
            assert_eq!(error, expected);
        }
        Ok(())
    }

    #[test]
    fn feedback_627_stale_prefix_and_trailing_zero_prefix_grace_parity() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;
        let record = decode_record(FEEDBACK_627_HEX)?;

        // Verify the installed effect groups for slots 2..=5.
        assert_eq!(word(r.effect(17991)?, 2), 0xB6A5);
        assert_eq!(word(r.effect(59987)?, 2), 0xECC1);
        assert_eq!(word(r.effect(15994)?, 2), 0xD405);
        assert_eq!(word(r.effect(52840)?, 2), 0xA953);

        // Prediction succeeds with count=5 (reroll choices are slots 1, 2, 3, 4; never 5).
        let pred = installed_prediction(r, &record, 0)?;
        let cp = &pred["completion_prediction"];
        let candidates = cp["candidates"].as_array().ok_or("missing array")?;
        let choice_slots: Vec<u64> = candidates
            .iter()
            .map(|c| c["slot"].as_u64().ok_or("missing slot"))
            .collect::<Result<_, _>>()?;
        assert_eq!(choice_slots, vec![1, 2, 3, 4]);
        assert_eq!(cp["painting"]["eligible"], true);

        // Untouched slots keep their exact raw stale prefix bytes (never normalized in place).
        let branches = cp["branches"].as_array().ok_or("missing array")?;
        assert_eq!(branches.len(), 5); // keep + 4 reroll choices
        let keep_bytes =
            decode_record(branches[0]["record_hex"].as_str().ok_or("missing record")?)?;
        for untouched in [2usize, 3, 4] {
            let off = 52 + untouched * 24;
            assert_eq!(
                &keep_bytes.as_bytes()[off..off + 24],
                &record.as_bytes()[off..off + 24],
                "untouched slot {untouched} must remain byte-identical"
            );
        }
        // Painting (when successful) targets slot 5, overwriting the trailing zero-prefix Grace.
        if cp["painting"]["success"] == true {
            assert_eq!(branches[0]["painting_effect"]["slot"], 5);
        } else {
            // Confirm raw slot 5 bytes stay untouched when painting does not fire.
            let off5 = 52 + 5 * 24;
            assert_eq!(
                &keep_bytes.as_bytes()[off5..off5 + 24],
                &record.as_bytes()[off5..off5 + 24]
            );
        }

        // Physical (id, roll) seed inputs stay unchanged: changing slot 5's residual roll
        // from 0 to 50 still parses as count=5 AND changes the reroll RNG stream.
        let mut residual_roll = record.as_bytes().to_vec();
        residual_roll[52 + 5 * 24 + 12] = 50;
        let pred_residual = installed_prediction(
            r,
            &ScrollRecordBytes::from_slice(&residual_roll).map_err(|e| format!("{e:?}"))?,
            0,
        )?;
        assert_ne!(
            pred_residual["completion_prediction"]["candidates"], cp["candidates"],
            "slot 5 physical roll must remain part of reroll_seed inputs"
        );

        // Multi-round branch validity: every returned branch feeds cleanly into the next round.
        for branch in branches {
            let next_rec = decode_record(branch["record_hex"].as_str().ok_or("missing record")?)?;
            let next_pred = installed_prediction(r, &next_rec, 0)?;
            assert_eq!(
                next_pred["completion_prediction"]["counter"],
                cp["counter"].as_u64().ok_or("missing counter")? + 1
            );
        }

        // Negative controls with structured per-slot diagnostics.
        let mutate = |f: &dyn Fn(&mut [u8])| {
            let mut buf = record.as_bytes().to_vec();
            f(&mut buf);
            installed_prediction(
                r,
                &ScrollRecordBytes::from_slice(&buf).map_err(|e| format!("{e:?}"))?,
                0,
            )
        };
        let err_hole = mutate(&|buf| {
            buf[52 + 2 * 24] = 0;
            buf[52 + 2 * 24 + 1] = 0;
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_hole, "slot 3: occupied slot after empty slot");

        let err_roll = mutate(&|buf| {
            buf[52 + 3 * 24 + 12] = 101;
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_roll, "slot 3: roll out of range (101)");

        let err_cat = mutate(&|buf| {
            buf[52 + 2 * 24 + 13] = 32;
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_cat, "slot 2: category out of range (32)");

        let err_zero_id = mutate(&|buf| {
            buf[52 + 2 * 24 + 4..52 + 2 * 24 + 8].fill(0);
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_zero_id, "slot 2: invalid effect id 0x0");

        let err_unknown_id = mutate(&|buf| {
            buf[52 + 2 * 24 + 4..52 + 2 * 24 + 8].copy_from_slice(&0xDEADu32.to_le_bytes());
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_unknown_id, "slot 2: unknown effect id 57005");

        let err_empty = mutate(&|buf| {
            for slot in 0..7 {
                buf[52 + slot * 24] = 0;
                buf[52 + slot * 24 + 1] = 0;
            }
        })
        .err()
        .ok_or("expected rejection")?;
        assert_eq!(err_empty, "empty scroll");
        Ok(())
    }

    #[test]
    fn finishing_touches_r4_masterpiece_441187179_matches_live_save() -> Result<(), String> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let eq = crate::pc30001::Equipment::load(&exe)?;
        let r = &eq.r;

        // Post-first-clear R4 Unfinished Masterpiece (seed 441187179 = 0x1A4BFB6B, counter 0).
        const SEED_441187179_POST_FC_HEX: &str = "23d510010100be00be0000000000000250045004415bf311800080047c4002006bfb4b1a00000000c676b2000000000004040007a5b60000084e00001000000060430000000000000000000009b70000cf1f000000000000590d000000000000010000009431000079950000910000005c190000000000000000000029430000e823000096000000550d04000000000000000000010000000100000000000000000c84000000000000000000c5ec000046a10000960000005d0d0400000000000000000000000000ffffffff00000000000000000000000000000000ffffffff0000000000000000";

        let r0 = decode_record(SEED_441187179_POST_FC_HEX)?;
        // Round 1 (counter 0 -> 1, keep): Finishing Touches succeeds (R4 -> R5, Susanoo Grace 52840,
        // R5 roll boost on slots 1, 2 and 3, bit 28 set, painting suppressed so pity stays 0).
        let step1 = evaluate_step(r, None, r0.as_bytes(), 0)?;
        assert!(!step1.painting.eligible);
        assert!(!step1.painting.success);
        let b1 = step1
            .branches
            .iter()
            .find(|b| b.choice.is_none())
            .ok_or("missing keep branch on round 1")?;
        assert!(b1.painting.is_none());
        assert_eq!(b1.record[48], 5);
        assert_ne!(b1.record[27] & 16, 0);
        assert_eq!(b1.record[50], 0);
        let s1 = b1.record[52..220].as_chunks::<24>().0;
        assert_eq!(word(&s1[2], 4), 38265);
        assert_eq!(s1[2][12], 94);
        assert_eq!(long(&s1[2], 8), 146);
        assert_eq!(word(&s1[3], 4), 9192);
        assert_eq!(s1[3][12], 93);
        assert_eq!(word(&s1[4], 4), 41286);
        assert_eq!(word(&s1[5], 4), 52840);
        assert_eq!(s1[5][14], 0x82);

        // Round 2 (counter 1 -> 2, replace slot 1): Guide becomes 53035 (Asura Realm),
        // painting fails and increments pity 0 -> 1.
        let step2 = evaluate_step(r, None, &b1.record, 0)?;
        assert!(step2.painting.eligible);
        assert!(!step2.painting.success);
        let b2 = step2
            .branches
            .iter()
            .find(|b| b.choice == Some(1))
            .ok_or("missing slot 1 branch on round 2")?;
        assert_eq!(b2.offer.ok_or("missing offer")?.effect_id, 53035);
        assert_eq!(b2.offer.ok_or("missing offer")?.roll, 92);
        assert_eq!(b2.pity_after, 1);

        // Round 3 (counter 2 -> 3, replace slot 1): Guide becomes 49694 (Desire Realm),
        // painting succeeds with 40610 (Item Drop Rate, roll 96, value 101).
        let step3 = evaluate_step(r, None, &b2.record, 0)?;
        assert!(step3.painting.eligible);
        assert!(step3.painting.success);
        let b3 = step3
            .branches
            .iter()
            .find(|b| b.choice == Some(1))
            .ok_or("missing slot 1 branch on round 3")?;
        assert_eq!(b3.offer.ok_or("missing offer")?.effect_id, 49694);
        assert_eq!(b3.offer.ok_or("missing offer")?.roll, 92);
        let painted = b3.painting.ok_or("missing painting on round 3")?;
        assert_eq!(painted.slot, 5);
        assert_eq!(painted.effect_id, 40610);
        assert_eq!(painted.roll, 96);
        assert_eq!(painted.value, 101);
        let s3 = b3.record[52..220].as_chunks::<24>().0;
        assert_eq!(word(&s3[5], 4), 40610);
        assert_eq!(word(&s3[6], 4), 52840);

        // Route planner must also traverse R4 -> R5 Finishing Touches to reach 49694 + 40610.
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let req = crate::scroll_route::RouteRequest {
            record: *r0.as_bytes(),
            target_effect_ids: vec![49694, 40610],
            target_effect_groups: Vec::new(),
            keep_effect_ids: Vec::new(),
            lock_default_painting: false,
            locked_mask: 0,
            preservation_threshold: 0,
            max_depth: 3,
            max_states: 10_000,
            max_solutions: 1,
            time_budget_ms: 5_000,
        };
        let plan = crate::scroll_route::plan_scroll_route(r, &req, &cancel);
        assert_eq!(plan["status"], "found");
        let steps = plan["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing solution steps")?;
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0]["finishing_success"], true);
        assert_eq!(steps[0]["finishing_new_rarity"], 5);
        assert_eq!(steps[0]["finishing_grace_effect_id"], 52840);
        assert_eq!(steps[0]["finishing_boosted_slots"], json!([1, 2, 3]));
        assert_eq!(steps[0]["action"], "keep");
        assert_eq!(steps[1]["action"], "replace");
        assert_eq!(steps[1]["target_slot"], 1);
        assert_eq!(steps[1]["gained_effect_id"], 53035);
        assert_eq!(steps[2]["action"], "replace");
        assert_eq!(steps[2]["target_slot"], 1);
        assert_eq!(steps[2]["gained_effect_id"], 49694);
        assert_eq!(steps[2]["painting_effect_id"], 40610);

        // Finishing already grants the target on round one. A locked
        // Revision must also occur, and be checked at its exchanged slot.
        let keep_two = step2
            .branches
            .iter()
            .find(|b| b.choice.is_none())
            .ok_or("keep two")?;
        let keep_three = evaluate_step(r, None, &keep_two.record, 0)?;
        let baseline = keep_three
            .branches
            .iter()
            .find(|b| b.choice.is_none())
            .and_then(|b| b.painting)
            .ok_or("third clear must add an effect")?;
        let mut locked = req;
        locked.target_effect_ids = vec![52840];
        let free = crate::scroll_route::plan_scroll_route(r, &locked, &cancel);
        assert_eq!(
            free["solutions"][0]["steps"].as_array().map(Vec::len),
            Some(1)
        );
        locked.lock_default_painting = true;
        let proof = crate::scroll_route::plan_scroll_route(r, &locked, &cancel);
        assert_eq!(proof["status"], "found");
        let locked_steps = proof["solutions"][0]["steps"]
            .as_array()
            .ok_or("missing locked path")?;
        assert_eq!(
            locked_steps.len(),
            3,
            "the lock must be resolved before success"
        );
        let last = &locked_steps[2];
        assert_eq!(last["painting_effect_id"], baseline.effect_id);
        let slot = last["painting_slot"].as_u64().ok_or("missing slot")? as usize;
        assert_eq!(last["result_effects"][slot]["is_locked"], true);
        assert_eq!(
            last["result_effects"][slot]["effect_id"],
            baseline.effect_id
        );
        locked.max_depth = 2;
        let short = crate::scroll_route::plan_scroll_route(r, &locked, &cancel);
        assert_eq!(short["status"], "depth_limit");
        assert_eq!(short["solutions"], json!([]));
        Ok(())
    }
}
