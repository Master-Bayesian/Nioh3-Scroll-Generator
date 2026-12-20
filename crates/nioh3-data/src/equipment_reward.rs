//! PC v2.02 source witnesses for the secondary enemy equipment reward.
use std::sync::OnceLock;

use nioh3_domain::equipment_generation::{DropGracePreference, EquipmentRewardAttempt};
type StoredRow = (u8, u8, u16, u32, u32, u32, u32, u32);

/// A regenerated scroll, its selected enemy and the installed native enemy kind.
#[derive(Debug)]
pub struct RewardScroll {
    pub class: u8,
    pub subtype: u8,
    pub effect: u16,
    pub threshold: u32,
    pub seed: u32,
    pub ambient_seed: u32,
    pub enemy_key: u32,
    pub enemy_kind: u32,
}

impl RewardScroll {
    fn key(&self) -> (u8, u8, u16, u32) {
        (self.class, self.subtype, self.effect, self.threshold)
    }
}

/// A single rank-two, no-extra-correction source stream at challenge 561.
/// Work backwards from the item's stored high half to the chance, level,
/// reinforcement, positive item ticket and the F985 preference ticket.
pub fn reward_header_preimage(
    class: u8,
    attempt: EquipmentRewardAttempt,
    header: DropHeader,
    ticket: (u32, u32, u32),
    preference_rate: u32,
) -> Option<u32> {
    reward_low_halves(
        class,
        attempt,
        header,
        ticket,
        preference_rate,
        0..=u16::MAX,
    )
}

fn reward_low_halves(
    class: u8,
    attempt: EquipmentRewardAttempt,
    header: DropHeader,
    ticket: (u32, u32, u32),
    preference_rate: u32,
    low_halves: std::ops::RangeInclusive<u16>,
) -> Option<u32> {
    let DropHeader {
        seed,
        rarity,
        level: raw_level,
        plus,
    } = header;
    if rarity != 4 || !matches!(preference_rate, 5000 | 6500 | 8000) {
        return None;
    }
    use nioh3_domain::rng::A_INV;
    if !matches!(class, 3 | 4) || ticket.2 == 0 {
        return None;
    }
    let ordinary = if class == 3 { 170 } else { 179 };
    if ![ordinary, ordinary + 10].contains(&raw_level) || !(16..=22).contains(&plus) {
        return None;
    }
    let scale = |h: u32, n: u32| ((h as f32 / 65536.0) * n as f32) as u32;
    let prior = |state: u32| state.wrapping_sub(1).wrapping_mul(A_INV);
    for low in low_halves {
        let mut state = u32::from(seed) << 16 | u32::from(low);
        let mut h = [0u32; 10];
        for value in &mut h {
            *value = state >> 16;
            state = prior(state);
        }
        let item = scale(h[1], ticket.2 + 1).min(ticket.2);
        if !(ticket.0..=ticket.1).contains(&item) || scale(h[2], 10000) >= preference_rate {
            continue;
        }
        if raw_level != ordinary + if scale(h[3], 10000) < 50 { 10 } else { 0 } {
            continue;
        }
        if class == 4 && scale(h[8], 10000) < 2720 {
            continue;
        }
        let (lo, hi): (f32, f32) = match scale(h[7], 10000) {
            0..100 => (-1.5, -0.9),
            100..1500 => (-0.9, -0.3),
            1500..4500 => (-0.3, 0.3),
            4500..8000 => (0.3, 0.9),
            _ => (0.9, 1.5),
        };
        let adjustment = (h[6] as f32 / 65535.0) * (hi - lo) + lo;
        let base = (18.0 + adjustment) as u16;
        let boosted = if scale(h[5], 10000) < 1000 {
            base + 3
        } else {
            base
        };
        if (if class == 3 { boosted.min(21) } else { boosted }) == plus {
            let count = if class == 3 { 9 } else { 10 };
            let start = (0..count).fold(u32::from(seed) << 16 | u32::from(low), |s, _| prior(s));
            if attempt == EquipmentRewardAttempt::Guaranteed {
                return Some(start);
            }
            // Kind 3 calls the 2000 affix threshold after emitting its first
            // reward at 10000. Scoped affix draws restore the parent stream.
            // Choosing F985 for both rewards keeps this exact parent length.
            if scale(prior(prior(start)) >> 16, 10000) >= preference_rate {
                continue;
            }
            let mut before_first = start;
            for _ in 0..count {
                before_first = prior(before_first);
            }
            if class == 4 {
                let first_grade = (0..8).fold(start, |s, _| prior(s));
                if scale(first_grade >> 16, 10000) < 2720 {
                    continue;
                }
            }
            return Some(before_first);
        }
    }
    None
}

/// Saved header fields that must come out of the same ordinary drop stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropHeader {
    pub seed: u16,
    pub rarity: u8,
    pub level: u16,
    pub plus: u16,
}

/// Saved world high-water byte 0x44 and the 900-qword table's equipment stat DB.
#[derive(Debug, Clone, Copy)]
pub struct EquipmentRank {
    pub highest_journey: u8,
    pub maximum_plus: u16,
}

impl EquipmentRank {
    fn reinforcement(self) -> crate::equipment_drop_rng::Reinforcement {
        crate::equipment_drop_rng::Reinforcement {
            base: 18.0,
            initial_cap: 21,
            absolute_cap: 30,
            offset: -5.0,
            half_width: 6.0,
            correction: self.highest_journey >= 3,
            statistic: self.maximum_plus,
        }
    }
}

fn reward_emission(
    start: u32,
    rank: EquipmentRank,
    rate: u32,
    total: u32,
) -> Option<(DropHeader, u32, u32)> {
    use crate::equipment_drop_rng::draw;
    let mut rng = nioh3_domain::rng::LcgStream::new(start);
    rng.u16(); // Both chance-table rows pass at 10000 for a third-journey kind-3 actor.
    let plus = rank
        .reinforcement()
        .roll(&mut rng, &[100, 1400, 3000, 3500, 2000, 1000])?;
    rng.u16(); // Level-bin result is clipped to the same journey cap.
    let level = 170 + if draw(&mut rng, 10000) < 50 { 10 } else { 0 };
    if draw(&mut rng, 10000) >= rate {
        return None;
    }
    let item = draw(&mut rng, total.checked_add(1)?).min(total);
    let seed = rng.u16();
    Some((
        DropHeader {
            seed,
            rarity: 4,
            level,
            plus,
        },
        item,
        rng.state(),
    ))
}

/// The second reward uses the actual end state of a successful first reward.
/// The two emissions may take different reinforcement branches.
pub fn ranked_reward_preimage(
    attempt: EquipmentRewardAttempt,
    header: DropHeader,
    ticket: (u32, u32, u32),
    rate: u32,
    rank: EquipmentRank,
) -> Option<u32> {
    use crate::equipment_drop_rng::find_origin;
    use nioh3_domain::rng::A_INV;
    if header.rarity != 4
        || ![170, 180].contains(&header.level)
        || header.plus > 30
        || !matches!(rate, 5000 | 6500 | 8000)
        || ticket.2 == 0
    {
        return None;
    }
    let mut root = None;
    find_origin(header.seed, &[9, 11], 0..=u16::MAX, |start, end| {
        if !admits_item_suffix(end, ticket, rate) {
            return false;
        }
        let Some((got, item, actual_end)) = reward_emission(start, rank, rate, ticket.2) else {
            return false;
        };
        if actual_end != end || got != header || !(ticket.0..=ticket.1).contains(&item) {
            return false;
        }
        if attempt == EquipmentRewardAttempt::Guaranteed {
            root = Some(start);
            return true;
        }
        for length in [9, 11] {
            let first = (0..length).fold(start, |s, _| s.wrapping_sub(1).wrapping_mul(A_INV));
            if reward_emission(first, rank, rate, ticket.2)
                .is_some_and(|(_, _, after)| after == start)
            {
                root = Some(first);
                return true;
            }
        }
        false
    })?;
    root
}

type OrdinarySlot = (u32, u32, u8, [u32; 5]);

fn ordinary_slot(key: u32) -> Option<&'static OrdinarySlot> {
    static SLOTS: OnceLock<Vec<OrdinarySlot>> = OnceLock::new();
    let slots = SLOTS.get_or_init(|| {
        serde_json::from_slice(include_bytes!("pc202_ordinary_drop_slots.json")).unwrap_or_default()
    });
    slots
        .binary_search_by_key(&key, |s| s.0)
        .ok()
        .map(|i| &slots[i])
}

fn admits_item_suffix(end: u32, ticket: (u32, u32, u32), rate: u32) -> bool {
    use crate::equipment_drop_rng::scaled;
    use nioh3_domain::rng::A_INV;
    let item = end.wrapping_sub(1).wrapping_mul(A_INV);
    let preferred = item.wrapping_sub(1).wrapping_mul(A_INV);
    (ticket.0..=ticket.1).contains(&scaled((item >> 16) as u16, ticket.2 + 1))
        && scaled((preferred >> 16) as u16, 10000) < rate
}

/// Source +0x25 and +0xD7 are copied from the same enemy byte. The
/// extra divine trial and the slot's 1.5 multiplier must travel together.
#[derive(Clone, Copy)]
pub struct OrdinaryDropSettings {
    pub divine: bool,
    pub stone_bonus: u32,
    pub rank: EquipmentRank,
}

/// 0x6271DC ordinary slot, 0x3D99 preferred item, then the separate
/// 0xA4E730 R3 reinforcement writer. The first quota is conservative when
/// several actor regions give different nonzero native multipliers.
pub fn ordinary_header_preimage(
    enemy_key: u32,
    header: DropHeader,
    ticket: (u32, u32, u32),
    settings: OrdinaryDropSettings,
    preference_rate: u32,
) -> Option<u32> {
    ordinary_low_halves(
        enemy_key,
        header,
        ticket,
        settings,
        preference_rate,
        0..=u16::MAX,
    )
}

fn ordinary_low_halves(
    enemy_key: u32,
    header: DropHeader,
    ticket: (u32, u32, u32),
    settings: OrdinaryDropSettings,
    preference_rate: u32,
    low_halves: std::ops::RangeInclusive<u16>,
) -> Option<u32> {
    use crate::equipment_drop_rng::{bin, draw, find_origin};
    let slot = ordinary_slot(enemy_key)?;
    let (plus_weights, level_weights, level_bonus) = match slot.2 {
        2 => (
            [500, 2500, 4000, 2500, 500, 100],
            [200, 2300, 5000, 2300, 200],
            10,
        ),
        3 => (
            [300, 2200, 3500, 3000, 1000, 600],
            [0, 500, 3500, 5000, 1000],
            20,
        ),
        _ => return None,
    };
    if header.rarity > 4
        || (header.rarity == 4 && !settings.divine)
        || ticket.2 == 0
        || header.plus > 30
        || !matches!(preference_rate, 5000 | 6500 | 8000)
    {
        return None;
    }
    let issue = |start, floor: u32, extra: u32| -> Option<(DropHeader, u32)> {
        let mut rng = nioh3_domain::rng::LcgStream::new(start);
        if draw(&mut rng, 10000) >= slot.1 * 3 / 2 {
            return None;
        }
        let forced = settings.divine && draw(&mut rng, 10000) < 1000 + settings.stone_bonus + extra;
        let grade_ticket = floor + draw(&mut rng, 10001 - floor);
        let mut total = 0;
        let normal = slot.3.iter().position(|&weight| {
            total += weight;
            weight > 0 && grade_ticket <= total
        })?;
        let grade = if forced {
            4
        } else if settings.divine {
            normal
        } else {
            normal.min(3)
        };
        let plus = settings
            .rank
            .reinforcement()
            .roll(&mut rng, &plus_weights)?;
        let level_bin = bin(draw(&mut rng, 10000), &level_weights)? as i32;
        let level = (175 + [-8, -5, -2, 1, 2][grade] + level_bin - 2).clamp(1, 170) as u16
            + if draw(&mut rng, 10000) < level_bonus {
                10
            } else {
                0
            };
        if draw(&mut rng, 10000) >= preference_rate {
            return None;
        }
        if !(ticket.0..=ticket.1).contains(&draw(&mut rng, ticket.2.checked_add(1)?).min(ticket.2))
        {
            return None;
        }
        let seed = rng.u16();
        let seed_state = rng.state();
        let plus = match grade {
            0..=2 => 0,
            3 if plus > 0 && draw(&mut rng, 100) > 20 => 0,
            _ => plus,
        };
        Some((
            DropHeader {
                seed,
                rarity: grade as u8,
                level,
                plus,
            },
            seed_state,
        ))
    };
    let lengths = if settings.divine { [11, 13] } else { [10, 12] };
    find_origin(header.seed, &lengths, low_halves, |start, end| {
        if !admits_item_suffix(end, ticket, preference_rate) {
            return false;
        }
        // The same candidate must work across the installed region and character
        // rarity bonuses. Both thresholds are monotone within this same clock.
        [2050, 8100].into_iter().all(|floor| {
            [0, 525]
                .into_iter()
                .all(|extra| issue(start, floor, extra) == Some((header, end)))
        })
    })
}

/// The mission's actual positive F985 probability and qualifying enemies.
pub struct MissionDropSource {
    pub preference_rate: u32,
    pub actors: Vec<u32>,
}

/// Resolve preferences, terrain and fresh enemy occurrences from one scroll seed.
pub fn mission_drop_source(
    data_root: &std::path::Path,
    class: u8,
    seed: u32,
    subtype: u8,
    grace: Option<DropGracePreference>,
) -> Option<MissionDropSource> {
    use nioh3_domain::enemy::MissionVariant;
    use nioh3_domain::preview::{
        compose_auxiliary_preview, compose_enemy_state_preview, CurseConditional,
        OccurrenceAvailability, PreviewTables,
    };
    static RESOURCES: OnceLock<Option<crate::PreviewResources>> = OnceLock::new();
    let r = RESOURCES
        .get_or_init(|| {
            crate::load_preview_resources_for_file_version(data_root, (2, 0, 2, 0)).ok()
        })
        .as_ref()?;
    let t = PreviewTables {
        roster: &r.roster,
        context: &r.context,
        rules: &r.rules,
        states: &r.states,
    };
    let p = compose_auxiliary_preview(seed, class, &t).ok()?;
    let word = |r: &[u8], at: usize| u16::from_le_bytes([r[at], r[at + 1]]);
    if word(&t.roster.terrains[p.terrain.selected_row_index], 0x2c) != 200 {
        return None;
    }
    let mut item = None;
    let mut chosen = None;
    for key in p.special_rules.keys {
        let at = t.rules.rule_keys.iter().position(|&r| r == key)?;
        let row = &t.rules.rules[at];
        if word(row, 0x2e) == 0xf985
            && f32::from_le_bytes(row[0x1c..0x20].try_into().unwrap_or_default()) >= 500.0
        {
            let strength = f32::from_le_bytes(row[0x1c..0x20].try_into().ok()?);
            item = Some((word(row, 0x34), (strength * 10.0) as u32));
        }
        if matches!(word(row, 0x2c), 0xD237 | 0xAB27) {
            return None;
        }
        if word(row, 0x2c) == 0xb11a {
            let amount = f32::from_le_bytes(row[0x18..0x1c].try_into().unwrap_or_default());
            chosen = Some(DropGracePreference {
                effect_id: word(row, 0x32),
                threshold: amount as u32 * 10,
            });
        }
    }
    let (item_type, preference_rate) = item?;
    if item_type != u16::from(subtype) || chosen != grace {
        return None;
    }
    let encounter = compose_enemy_state_preview(seed, class, MissionVariant::Solo, &t).ok()?;
    let actors: Vec<_> = encounter
        .occurrences
        .iter()
        .filter(|a| {
            a.availability == OccurrenceAvailability::Base
                && a.curse_if_fresh_null_source_selector_runs == CurseConditional::Guaranteed
                && ordinary_slot(a.lookup_key).is_some()
        })
        .map(|a| a.lookup_key)
        .collect();
    (!actors.is_empty()).then_some(MissionDropSource {
        preference_rate,
        actors,
    })
}

/// At 0xA35939 an ordinary world enemy first rolls scroll grade, drop chance
/// and the challenge offset. Two item-level draws precede the seed constructor.
/// The high grade and base chance below work for every nonempty normal pool.
fn ordinary_scroll_issuance(initial: u32, first_eligible_rank: u32) -> Option<(u32, u16)> {
    use nioh3_domain::rng::LcgStream;
    let mut rng = LcgStream::new(initial);
    let roll =
        |rng: &mut LcgStream, width: u32| (f32::from(rng.u16()) / 65536.0 * width as f32) as u32;
    if roll(&mut rng, 10001) < first_eligible_rank || roll(&mut rng, 10000) >= 200 {
        return None;
    }
    let challenge_delta = roll(&mut rng, 31) as u16;
    rng.u16();
    rng.u16();
    Some((
        nioh3_domain::sequence::acquired_scroll_seed(rng.state()),
        challenge_delta,
    ))
}

#[cfg(test)]
fn reaches_paired_challenge(selected_seed: u32, delta: u16) -> bool {
    // Each initial normal mission compatible with the captured challenge has
    // its own independent, zero-pity PC v2.02 donor. Both scrolls must be
    // issuable in that same normal mission before first-clear and fusion.
    static DONORS: OnceLock<Vec<(u16, u32, u32)>> = OnceLock::new();
    let donors = DONORS.get_or_init(|| {
        serde_json::from_slice(include_bytes!("pc202_challenge_donors.json")).unwrap_or_default()
    });
    const BASES: [u16; 11] = [533, 535, 540, 541, 543, 546, 548, 549, 551, 556, 559];
    donors.len() == BASES.len()
        && donors
            .iter()
            .zip(BASES)
            .all(|(&(mission, start, donor), base)| {
                mission == base
                    && donor != selected_seed
                    && mission + delta <= 561
                    && ordinary_scroll_issuance(start, 9935) == Some((donor, 561 - mission))
            })
}

type MissionOrigin = (u8, u16, u32, u16, u32, u32, u32);

/// The normal mission, its placed enemy, both native scrolls, and the
/// resulting encounter must all be compatible. The caller checks the
/// character's completed Chokodo mission and its local-world drop flag.
pub fn ordinary_mission_sources(
    root: &std::path::Path,
    class: u8,
    subtype: u8,
    grace: Option<DropGracePreference>,
    hamamatsu_completed: bool,
) -> Vec<MissionDropSource> {
    static ORIGINS: OnceLock<Vec<MissionOrigin>> = OnceLock::new();
    if class != 3 {
        return Vec::new();
    }
    let origins = ORIGINS.get_or_init(|| {
        serde_json::from_slice(include_bytes!("pc202_mission_scroll_origins.json"))
            .unwrap_or_default()
    });
    let (effect, threshold) = grace.map_or((0, 0), |g| (g.effect_id, g.threshold));
    let key = (subtype, effect, threshold);
    let Ok(i) = origins.binary_search_by_key(&key, |&(s, e, t, ..)| (s, e, t)) else {
        return Vec::new();
    };
    let (_, _, _, mission, initial, seed, actor) = origins[i];
    let base = match mission {
        0x19EA => 544,
        0x0034 if hamamatsu_completed => 384,
        _ => return Vec::new(),
    };
    // Enemy 3DDDF in 19EA and enemy 774DF in 0034 both use the installed
    // rank weights [0,4000,4800,720,480]. No consecutive misses are needed.
    let Some((issued, delta)) = ordinary_scroll_issuance(initial, 4001) else {
        return Vec::new();
    };
    let Some((donor, donor_delta)) = ordinary_scroll_issuance(0xF1E8_7A9B, 4001) else {
        return Vec::new();
    };
    if issued != seed
        || base + delta > 561
        || donor != 0x04B5_8961
        || donor == issued
        || 544 + donor_delta != 561
    {
        return Vec::new();
    }
    let Some(mut source) = mission_drop_source(root, class, seed, subtype, grace) else {
        return Vec::new();
    };
    source.actors.retain(|&key| key == actor);
    if source.actors.is_empty() {
        return Vec::new();
    }
    vec![source]
}

/// Rows are sorted by the two active stats and verified from the original inputs.
pub fn scrolls() -> &'static [RewardScroll] {
    static SCROLLS: OnceLock<Vec<RewardScroll>> = OnceLock::new();
    SCROLLS.get_or_init(|| {
        let stored: Vec<StoredRow> =
            serde_json::from_slice(include_bytes!("pc202_reward_scrolls.json")).unwrap_or_default();
        stored
            .into_iter()
            .map(
                |(class, subtype, effect, threshold, seed, enemy_key, enemy_kind, ambient_seed)| {
                    RewardScroll {
                        class,
                        subtype,
                        effect,
                        threshold,
                        seed,
                        ambient_seed,
                        enemy_key,
                        enemy_kind,
                    }
                },
            )
            .collect()
    })
}

pub fn witness(
    class: u8,
    subtype: u8,
    grace: Option<DropGracePreference>,
    attempt: EquipmentRewardAttempt,
) -> Option<&'static RewardScroll> {
    let (effect, threshold) = grace.map_or((0, 0), |p| (p.effect_id, p.threshold));
    let key = (class, subtype, effect, threshold);
    let rows = scrolls();
    let start = rows.partition_point(|row| row.key() < key);
    rows[start..]
        .iter()
        .take_while(|row| row.key() == key)
        .find(|row| {
            attempt.available_for_kind(row.enemy_kind)
                && nioh3_domain::sequence::acquired_scroll_seed(row.ambient_seed) == row.seed
        })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod original_issuance_tests {
    use super::*;

    #[test]
    fn original_unnamed_room_also_supplies_an_independent_donor() {
        assert!(reaches_paired_challenge(0x01C5_0884, 2));
        assert!(!reaches_paired_challenge(0x01C5_0884, 3));
    }

    #[test]
    fn recorded_reward_rng_covers_the_first_and_second_queue_entries() {
        let vectors: Vec<[u32; 11]> = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_reward_dispatch_v202.json"
        ))
        .unwrap();
        assert_eq!(vectors.len(), 6);
        for [item, stored, level, plus, lo, hi, total, rate, threshold, start, end] in vectors {
            let header = DropHeader {
                seed: (stored >> 16) as u16,
                rarity: 4,
                level: level as u16,
                plus: plus as u16,
            };
            let attempt = match threshold {
                10000 => EquipmentRewardAttempt::Guaranteed,
                2000 => EquipmentRewardAttempt::DifficultyThreshold,
                _ => panic!("unknown native reward"),
            };
            let low = end as u16;
            assert_eq!(
                reward_low_halves(3, attempt, header, (lo, hi, total), rate, low..=low),
                Some(start),
                "native {item:04X}"
            );
            let other = match attempt {
                EquipmentRewardAttempt::Guaranteed => EquipmentRewardAttempt::DifficultyThreshold,
                EquipmentRewardAttempt::DifficultyThreshold => EquipmentRewardAttempt::Guaranteed,
            };
            assert_ne!(
                reward_low_halves(3, other, header, (lo, hi, total), rate, low..=low),
                Some(start)
            );
        }
    }

    #[test]
    fn archived_rank_replays_original_special_and_ordinary_issuance() {
        let native: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_ranked_issuance_v202.json"
        ))
        .unwrap();
        let rank = EquipmentRank {
            highest_journey: 3,
            maximum_plus: 28,
        };
        let ordinary: Vec<[u32; 15]> = serde_json::from_value(native["ordinary"].clone()).unwrap();
        assert_eq!(ordinary.len(), 134);
        for [index, _, actor, rarity, level, plus, seed, lo, hi, sum, start, end, rate, stone_bonus, after] in
            ordinary
        {
            let expected_end = if rarity == 3 {
                end.wrapping_mul(nioh3_domain::rng::A).wrapping_add(1)
            } else {
                end
            };
            assert_eq!(after, expected_end, "post-pickup {index}");
            let header = DropHeader {
                seed: seed as u16,
                rarity: rarity as u8,
                level: level as u16,
                plus: plus as u16,
            };
            let state = OrdinaryDropSettings {
                divine: true,
                stone_bonus,
                rank,
            };
            let low = end as u16;
            assert_eq!(
                ordinary_low_halves(actor, header, (lo, hi, sum), state, rate, low..=low),
                Some(start),
                "ordinary {index}"
            );
        }
        let rewards: Vec<[u32; 12]> = serde_json::from_value(native["rewards"].clone()).unwrap();
        assert_eq!(rewards.len(), 7);
        for [item, seed, level, plus, lo, hi, total, rate, threshold, first, start, end] in rewards
        {
            let header = DropHeader {
                seed: seed as u16,
                rarity: 4,
                level: level as u16,
                plus: plus as u16,
            };
            let attempt = if threshold == 2000 {
                assert_eq!(reward_emission(first, rank, rate, total).unwrap().2, start);
                EquipmentRewardAttempt::DifficultyThreshold
            } else {
                assert_eq!(first, start);
                EquipmentRewardAttempt::Guaranteed
            };
            let (actual, chosen, after) = reward_emission(start, rank, rate, total).unwrap();
            assert_eq!((actual, after), (header, end), "source {item:04X}");
            assert!((lo..=hi).contains(&chosen));
            assert!(ranked_reward_preimage(attempt, header, (lo, hi, total), rate, rank).is_some());
        }
    }

    #[test]
    fn ordinary_parent_and_original_issued_header_share_one_rng() {
        // Index, item, actor, rarity, raw level, issued plus, equipment seed,
        // inclusive item tickets, pool total, parent RNG, final RNG and F985 rate.
        let vectors: Vec<[u32; 14]> = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_ordinary_issuance_v202.json"
        ))
        .unwrap();
        assert_eq!(vectors.len(), 127);
        for [index, _, actor, rarity, level, plus, seed, lo, hi, total, start, end, rate, stone_bonus] in
            vectors
        {
            let settings = OrdinaryDropSettings {
                divine: true,
                stone_bonus,
                rank: EquipmentRank {
                    highest_journey: 2,
                    maximum_plus: 28,
                },
            };
            let header = DropHeader {
                seed: seed as u16,
                rarity: rarity as u8,
                level: level as u16,
                plus: plus as u16,
            };
            let low = end as u16;
            let result =
                ordinary_low_halves(actor, header, (lo, hi, total), settings, rate, low..=low);
            assert_eq!(result, Some(start), "original index {index}");
            let broken = DropHeader {
                plus: header.plus + 1,
                ..header
            };
            assert_eq!(
                ordinary_low_halves(actor, broken, (lo, hi, total), settings, rate, low..=low),
                None
            );
        }
    }
}
