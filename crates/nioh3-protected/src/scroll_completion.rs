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
        if s[12] > 100 {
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
    let replace =
        |source: &Slots, target: usize, salt: u16, prior: &[u16]| -> Result<[u8; 24], String> {
            // Preserve all 7 physical (id, roll) pairs for reroll_seed (2500CE7..D4B).
            let entries = source.map(|s| (long(&s, 4), s[12]));
            let (_, mut rng) = sc::reroll_seed(seed, ctx.grade, target as u8, salt, entries)?;
            let mut caps = r.capacities(ctx.grade);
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
            let pool = r.candidates(
                ctx,
                CandidateFilter {
                    column: r.weight_slot(ctx.item, mode, target < n)?,
                    old,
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
            } else {
                result[0x14..0x18].copy_from_slice(&tail_1.to_le_bytes());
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
    let painting_effect = |i: usize, raw: u32| {
        if raw == 0 {
            return Err(format!("slot {i}: invalid effect id {raw:#x}"));
        }
        let id =
            u16::try_from(raw).map_err(|_| format!("slot {i}: unsupported effect id {raw:#x}"))?;
        r.effect(id)
            .map_err(|_| format!("slot {i}: unknown effect id {id}"))
    };
    if success {
        // Validate the original residual before any branch overwrites it.
        let raw = long(&slots[n], 4);
        if raw != u32::MAX {
            painting_effect(n, raw)?;
        }
    }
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
            after[n] = new;
            // PC 3.0.2.0 3478C2..34798F refreshes all seven prefixes before 347CB4.
            for (i, slot) in after.iter_mut().enumerate() {
                let raw = long(slot, 4);
                if raw == u32::MAX {
                    continue;
                }
                let effect = painting_effect(i, raw)?;
                slot[..2].copy_from_slice(&effect[2..4]);
            }
            let at = r.exchange_tracking(ctx.item, &mut after, n)?;
            bytes[27] |= 32;
            Some(describe(at, &after[at]))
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
}
