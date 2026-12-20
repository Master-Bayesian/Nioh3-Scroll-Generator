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

pub fn prediction_json(
    data_root: &Path,
    context: &EngineContext,
    params: &Value,
) -> Result<Value, HostError> {
    let supported = matches!(context,EngineContext::Production(c) if c.game_file_version==GameFileVersion(2,0,2,0));
    let pc = matches!(context,EngineContext::Production(c) if matches!(c.game_file_version, GameFileVersion(3,0,1,0) | GameFileVersion(3,0,2,0)));
    if (!supported && !pc) || params["context_digest"].as_str() != Some(context.digest()) {
        return Err(HostError::rejected(
            "Scroll prediction requires the matching production context",
        ));
    }
    let text = params["record_hex"]
        .as_str()
        .ok_or_else(HostError::invalid_request)?;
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
    let record =
        ScrollRecordBytes::from_slice(&bytes?).map_err(|_| HostError::invalid_request())?;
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
    Resources, Revision,
};

type Slots = [[u8; 24]; 7];

fn installed_prediction(
    r: &Resources,
    record: &ScrollRecordBytes,
    threshold: u32,
) -> Result<Value, String> {
    let b = record.as_bytes();
    let ctx = ScrollContext::new(record.record_type(), b[48])?;
    let rev = Revision::read(b[15])?;
    let level = record.level();
    let seed = record.displayed_seed();
    let counter = record.completion_salt();
    let next = counter.checked_add(1).ok_or("counter overflow")?;
    let (pity, attempts) = (b[50], b[51]);
    if !(1..=200).contains(&level) || attempts == 0 {
        return Err("invalid level or no attempts".into());
    }
    let (mode, _) = r
        .scroll_math
        .mode_terrain(rev, sc::playthrough(ctx.item)?, seed)?;
    let mut slots = [[0; 24]; 7];
    slots.as_flattened_mut().copy_from_slice(&b[52..220]);
    let mut n = 0;
    for (i, s) in slots.iter().enumerate() {
        let id = long(s, 4);
        if id == u32::MAX && word(s, 0) == 0 {
            continue;
        }
        let x = r.effect(u16::try_from(id).map_err(|_| "invalid effect")?)?;
        if n != i || id == 0 || s[12] > 100 || s[13] & 63 >= 32 || word(x, 2) != word(s, 0) {
            return Err("invalid scroll slot".into());
        }
        n += 1;
    }
    if n == 0 {
        return Err("empty scroll".into());
    }
    let replace =
        |source: &Slots, target: usize, salt: u16, prior: &[u16]| -> Result<[u8; 24], String> {
            let entries = source.map(|s| (long(&s, 4), s[12]));
            let (_, mut rng) = sc::reroll_seed(seed, ctx.grade, target as u8, salt, entries)?;
            let mut caps = r.capacities(ctx.grade);
            let mut used = [0; 32];
            let mut groups = prior.to_vec();
            for (i, s) in source[..n].iter().enumerate() {
                if i == target {
                    continue;
                }
                groups.push(word(s, 0));
                if s[14] & 3 == 0 {
                    let c = usize::from(s[13] & 63);
                    caps[c] = caps[c].saturating_sub(1);
                    used[c] += 1;
                }
            }
            if target < n && !r.category_pool(ctx.grade, &used)?.is_empty() {
                r.category_allocator(ctx.grade, &mut used, 0, &mut rng)?;
            }
            let tail_1 = if target < n {
                long(&source[target], 0x14)
            } else {
                0
            };
            let pool = r.candidates(
                ctx,
                CandidateFilter {
                    column: r.weight_slot(ctx.item, mode, target < n)?,
                    old: (target < n).then(|| word(&source[target], 4)),
                    prior_groups: &groups,
                    caps: &caps,
                    slot: CandidateSlot::replacement(tail_1),
                },
            )?;
            let (id, v) = r.replacement(&pool, ctx.grade, level, &mut rng)?;
            if v.category >= 32 {
                return Err("unsupported category".into());
            }
            let mut result = [0; 24];
            if target < n {
                result[0x10..].copy_from_slice(&source[target][0x10..]);
            }
            result[4..6].copy_from_slice(&id.to_le_bytes());
            result[14] = (r.effect(id)?[32] >> 1) & 4;
            v.apply(&mut result);
            Ok(result)
        };
    let describe = |slot: usize, s: &[u8; 24]| json!({"slot":slot,"effect_id":word(s,4),"roll":s[12],"value":long(s,8) as i32});
    let mut prior = vec![];
    let mut choices = vec![];
    let mut candidates = vec![];
    for (i, s) in slots[..n].iter().enumerate() {
        if s[13] & 64 != 0 || s[14] & 2 != 0 || long(s, 4) == 1 {
            continue;
        }
        let new = replace(&slots, i, counter, &prior)?;
        prior.push(word(&new, 0));
        candidates.push(describe(i, &new));
        choices.push((i, new));
    }
    let ticket = r.painting_ticket(seed, pity)?;
    let eligible = n < 7 && b[27] & 32 == 0 && r.painting_eligible(b[48], n);
    let success = eligible && ticket.accepted();
    let preserved = sc::preserve_attempt(seed, counter, threshold);
    let mut branches = vec![];
    for choice in std::iter::once(None).chain(choices.into_iter().map(Some)) {
        let mut bytes = *b;
        let mut after = slots;
        if let Some((i, new)) = choice {
            after[i] = new;
        }
        bytes[12..14].copy_from_slice(&next.to_le_bytes());
        bytes[51] -= u8::from(!preserved);
        let painting = if success {
            let new = replace(&after, n, next, &[])?;
            let at = after[..n].iter().position(|s| s[14] & 2 != 0).unwrap_or(n);
            after.copy_within(at..n, at + 1);
            after[at] = new;
            bytes[27] |= 32;
            Some(describe(at, &new))
        } else {
            if eligible {
                bytes[50] = sc::failed_pity(pity)
            }
            None
        };
        bytes[52..220].copy_from_slice(after.as_flattened());
        branches.push(json!({"choice":choice.map(|(i,_)|i),"painting_effect":painting,"record_hex":bytes.iter().map(|b|format!("{b:02x}")).collect::<String>()}));
    }
    Ok(
        json!({"completion_prediction":{"ordinary_completion_only":true,"reveal_status":"unknown","seed":seed,"counter":counter,"pity":pity,"attempts":attempts,"candidates":candidates,"painting":{"eligible":eligible,"draw":ticket.draw,"threshold":ticket.threshold,"success":success},"branches":branches}}),
    )
}
