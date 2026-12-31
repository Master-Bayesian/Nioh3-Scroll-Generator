//! Adversarial counterexample, dense-Grace scaling, legality, multiplier,
//! cancellation/budget, and brute-force differential verification tests for
//! the PC 3.1.1.0 exact combat equipment optimizer.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use nioh3_pc30001::{
    combat::{
        action::{Action, ArtLink, Book, Contact, Element},
        contact::{status_multiplier, Ailments, Motion, PlayerHp, Scenario, Stance},
        direct::Model,
        equipment::{Builder, Outfit},
        groups::{LockedSet, REDUCTION},
        hit::{Correction, ENDGAME_DEFENSE_146_50, TRAINING_DEFENSE_741_4},
        item::Record,
        profile::Actor,
        rank::Trial,
        search::{Bag, Engine, Entry, LoadCap, Policy, ToughnessCap},
        series::{Route, Series},
        solver::{Execution, Plan, Report, EMPTY, SLOTS},
        tables::Tables,
        water::Tariff,
        Issue,
    },
    Resources,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn long(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn game_exe() -> Option<PathBuf> {
    let p = std::env::var_os("NIOH3_PC30001_EXECUTABLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Steam\steamapps\common\Nioh3\Nioh3.exe"));
    p.is_file().then_some(p)
}

fn default_actor(attrs: [u32; 7]) -> Actor {
    Actor {
        stage: 3,
        level: 600,
        attributes: attrs,
        ..Actor::default()
    }
}

/// Find an effect alias ID in `Resources` whose resolved group key equals `group_key`.
fn find_effect_alias(r: &Resources, group_key: u16) -> Option<u16> {
    for row in r.effect.rows() {
        let alias = word(row, 0);
        let key = word(row, 2);
        if key == group_key {
            return Some(alias);
        }
    }
    None
}

/// Find a Grace effect alias ID (where the set row has `long(row, 16) == 0` and
/// at least one damage-relevant tier).
fn find_grace_effect(r: &Resources, t: &Tables, wanted_group: u16) -> Option<(u16, u16)> {
    for row in r.effect.rows() {
        let alias = word(row, 0);
        let key = word(row, 2);
        if key == 0 {
            continue;
        }
        let Ok(g) = r.group(key) else { continue };
        let side = word(g, 8);
        if side == 0 {
            continue;
        }
        let Some(set_row) = t.set(side) else {
            continue;
        };
        if long(set_row, 16) != 0 {
            continue;
        }
        for off in (52..220).step_by(24) {
            if word(set_row, off + 8) == wanted_group {
                return Some((alias, side));
            }
        }
    }
    None
}

/// Find a real item ID of the given `kind` (`1=weapon`, `2=ranged/acc`, `3=armor`)
/// that fits slot `pos` and optionally matches `red_armor` or stat requirement.
fn find_item_id(
    r: &Resources,
    pos: usize,
    kind: u8,
    want_red: Option<bool>,
    want_heavy: bool,
) -> Option<u16> {
    let mut best: Option<(u16, u32)> = None;
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] != kind || !r.item_fits_slot_and_style(id, pos) {
            continue;
        }
        let is_red = kind == 3 && (long(row, 0xb0) & 0x100 != 0);
        if let Some(req_red) = want_red {
            if is_red != req_red {
                continue;
            }
        }
        let w = word(row, 0x3c) as u32;
        if want_heavy {
            if best.is_none_or(|(_, bw)| w > bw) {
                best = Some((id, w));
            }
        } else {
            return Some(id);
        }
    }
    best.map(|(id, _)| id)
}

fn find_heavy_armor(r: &Resources, builder: &Builder<'_>, pos: usize) -> Option<u16> {
    let mut best: Option<(u16, u32)> = None;
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] != 3 || !r.item_fits_slot_and_style(id, pos) {
            continue;
        }
        let rec = make_record(id, 200, 30, 5, 0, 0, &[]);
        if let Ok(g) = builder.item(&rec) {
            if g.permitted && best.is_none_or(|(_, bw)| g.weight > bw) {
                best = Some((id, g.weight));
            }
        }
    }
    best.map(|(id, _)| id)
}

fn find_light_armor(r: &Resources, builder: &Builder<'_>, pos: usize) -> Option<u16> {
    let mut best: Option<(u16, u32)> = None;
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] != 3 || !r.item_fits_slot_and_style(id, pos) {
            continue;
        }
        let rec = make_record(id, 200, 30, 5, 0, 0, &[]);
        if let Ok(g) = builder.item(&rec) {
            if g.permitted && g.weight > 0 && best.is_none_or(|(_, bw)| g.weight < bw) {
                best = Some((id, g.weight));
            }
        }
    }
    best.map(|(id, _)| id)
}
/// Find an armor piece that fails `permitted` for the given `builder`.
fn find_stat_gated_armor(r: &Resources, builder: &Builder<'_>, pos: usize) -> Option<u16> {
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] != 3 || !r.item_fits_slot_and_style(id, pos) {
            continue;
        }
        let rec = make_record(id, 200, 30, 5, 0, 0, &[]);
        if builder.item(&rec).is_ok_and(|g| !g.permitted) {
            return Some(id);
        }
    }
    None
}

/// Build a valid 232-byte equipment record with custom level, plus, familiarity,
/// flags, and up to 7 `(effect_alias, raw_value)` lines.
fn make_record(
    item_id: u16,
    level: u16,
    plus: u16,
    rarity: u8,
    raw_familiarity: u32,
    flags: u32,
    effects: &[(u16, u32)],
) -> Record {
    let mut b = [0u8; 232];
    b[0..2].copy_from_slice(&item_id.to_le_bytes());
    b[6..8].copy_from_slice(&level.to_le_bytes());
    b[10..12].copy_from_slice(&plus.to_le_bytes());
    b[12] = rarity;
    b[0x14..0x18].copy_from_slice(&raw_familiarity.to_le_bytes());
    b[0x18..0x1c].copy_from_slice(&flags.to_le_bytes());
    for (i, &(alias, val)) in effects.iter().take(7).enumerate() {
        let off = 0x38 + 24 * i;
        b[off..off + 4].copy_from_slice(&u32::from(alias).to_le_bytes());
        b[off + 4..off + 8].copy_from_slice(&val.to_le_bytes());
    }
    b
}

/// Independent Cartesian brute-force oracle for any small `Engine` domain
/// (respecting `LoadCap`, `different_cores`, `same_sets`, `same_gear`, `same_cores`, `minimal`).
fn brute_force_verify(e: &Engine<'_>, report: &Report) {
    let d = &e.domain;
    let mut feasible_count = 0u128;
    let mut infeasible_count = 0u128;
    let mut best = [0u32; 4]; // [best, same_gear, same_cores, same_sets]
    let mut fewest = [usize::MAX; 4];
    let mut has = [false; 4];
    let mut by_changes = [0u32; SLOTS + 1];
    let mut has_changes = [false; SLOTS + 1];
    let base_eval = e.evaluate(d.base, None).unwrap();
    let required = base_eval.assembly.sets[usize::from(e.baseline.style)]
        .rewards(e.model.tables, false)
        .unwrap();

    let mut ix = [0usize; SLOTS];
    let mut p: Plan = d.base;
    loop {
        for i in 0..SLOTS {
            p[i] = d.slots[i][ix[i]];
        }
        let distinct_phys = [(0, 1), (8, 9), (11, 12)]
            .into_iter()
            .all(|(i, j)| p[i] == EMPTY || p[i] != p[j]);
        let kind = |k| {
            if k == EMPTY {
                None
            } else {
                d.marks[usize::from(k)].core_kind
            }
        };
        let type_ok =
            p[11..] == d.base[11..] || kind(p[11]).is_none() || kind(p[11]) != kind(p[12]);
        if distinct_phys && type_ok {
            for hand in 0..2 {
                let can_attack = if d.bare_handed {
                    p[hand] == EMPTY
                } else {
                    p[hand] != EMPTY && d.marks[usize::from(p[hand])].attacks
                };
                if can_attack {
                    let ev = e.evaluate_at(p, hand, None).unwrap();
                    let ok = e.is_feasible(&ev);
                    if !ok {
                        infeasible_count += 1;
                        continue;
                    }
                    feasible_count += 1;
                    let y = ev.line.six;
                    let changes = p.iter().zip(d.base).filter(|(a, b)| **a != *b).count();
                    if !has_changes[changes] || y > by_changes[changes] {
                        by_changes[changes] = y;
                        has_changes[changes] = true;
                    }
                    let retained = ev.assembly.sets[usize::from(e.baseline.style)]
                        .rewards(e.model.tables, false)
                        .unwrap();
                    let all_sets = required.iter().all(|req| {
                        retained
                            .iter()
                            .any(|got| req.id == got.id && req.plus_only == got.plus_only)
                    });
                    assert_eq!(all_sets, !ev.line.lost_tiers);
                    let allow = [
                        true,
                        hand == e.baseline.hand && p[..11] == d.base[..11],
                        p[11..] == d.base[11..],
                        all_sets,
                    ];
                    for (j, admit) in allow.into_iter().enumerate() {
                        if admit
                            && (!has[j] || y > best[j] || (y == best[j] && changes < fewest[j]))
                        {
                            has[j] = true;
                            best[j] = y;
                            fewest[j] = changes;
                        }
                    }
                }
            }
        }
        let mut i = 0;
        while i < SLOTS && ix[i] + 1 == d.slots[i].len() {
            ix[i] = 0;
            i += 1;
        }
        if i == SLOTS {
            break;
        }
        ix[i] += 1;
    }

    assert_eq!(
        feasible_count + infeasible_count,
        report.volume,
        "volume mismatch"
    );
    assert_eq!(
        report.proof.total(),
        Some(report.volume),
        "proof partition sum mismatch"
    );
    assert!(feasible_count > 0);
    let l = &report.leads[0];
    assert_eq!(l.best.line.six, best[0], "best score mismatch");
    assert_eq!(
        usize::from(l.best.changes),
        fewest[0],
        "best changes mismatch"
    );
    let min_changes = by_changes
        .iter()
        .zip(has_changes)
        .position(|(&v, ok)| ok && u64::from(v) * 100 >= u64::from(best[0]) * 99)
        .unwrap();
    assert_eq!(
        usize::from(l.minimal.changes),
        min_changes,
        "minimal changes mismatch"
    );
    assert_eq!(
        l.minimal.line.six, by_changes[min_changes],
        "minimal score mismatch"
    );
    for (idx, opt) in [(1, l.same_gear), (2, l.same_cores), (3, l.same_sets)] {
        assert_eq!(
            opt.is_some(),
            has[idx],
            "optional lead {idx} presence mismatch"
        );
        if let Some(pick) = opt {
            assert_eq!(pick.line.six, best[idx], "lead {idx} score mismatch");
            assert_eq!(
                usize::from(pick.changes),
                fewest[idx],
                "lead {idx} changes mismatch"
            );
        }
    }
}

#[test]
fn dense_grace_scaling_k10_and_budget_cancel() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let correction = Correction::read(&r).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let action = book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne && a.attack_kind & 1 != 0)
        .unwrap();
    let hit = action.contacts.iter().find(|h| !h.uses_unarmed).unwrap();

    // Pick a real uniform Grace that gives melee damage (0xeb7a or 0xb762 or 0x16c8).
    let (grace_alias, _side) = find_grace_effect(&r, &t, 0xb762)
        .or_else(|| find_grace_effect(&r, &t, 0xeb7a))
        .or_else(|| find_grace_effect(&r, &t, 0x16c8))
        .expect("found a damage Grace");
    let melee_alias = find_effect_alias(&r, 0xb762)
        .or_else(|| find_effect_alias(&r, 0xeb7a))
        .expect("melee affix");
    let quick_alias = find_effect_alias(&r, 0x873f)
        .or_else(|| find_effect_alias(&r, 0x87d8))
        .or_else(|| find_effect_alias(&r, 0x8039))
        .expect("secondary affix");

    // Build a dense 8-slot bag with k=10 distinct items per slot sharing ONE Grace!
    // That is 10^8 = 100,000,000 combinations inside a single Grace (Astra blew up at k=4!).
    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let katana_id = find_item_id(&r, 0, 1, None, false).unwrap();
    let ranged_id = find_item_id(&r, 2, 2, None, false).unwrap();
    let armor_ids: Vec<u16> = (3..=7)
        .map(|pos| find_item_id(&r, pos, 3, None, false).unwrap())
        .collect();

    for slot in 0..8usize {
        let item_id = match slot {
            0 | 1 => katana_id,
            2 => ranged_id,
            3..=7 => armor_ids[slot - 3],
            _ => unreachable!(),
        };
        let slot_mask = match slot {
            0 | 1 => 0b11u32,
            _ => 1u32 << slot,
        };
        for k in 0..10u32 {
            // Different non-dominated tradeoffs of melee vs high-stance damage!
            let rec = make_record(
                item_id,
                200,
                30,
                5,
                99900,
                0,
                &[
                    (grace_alias, 1),
                    (melee_alias, 20 + k * 7),
                    (quick_alias, 90 - k * 6),
                ],
            );
            let gear = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if k == 0 && slot != 1 {
                bag.active[slot] = Some(id);
            }
            if slot == 1 && k == 1 {
                bag.active[1] = Some(id);
            }
            bag.entries.push(Entry {
                gear,
                slots: slot_mask,
            });
        }
    }
    bag.check().unwrap();

    let policy = Policy {
        different_cores: true,
        load_cap: LoadCap::NoOverload,
        ..Policy::default()
    };
    let trial = Trial::Contact {
        model: Model {
            r: &r,
            actor: &actor,
            correction: &correction,
        },
        action,
        hit,
        prior: 0,
        scenario: Scenario::default(),
    };
    let engine = Engine::bind(&builder, &bag, 0, policy, trial).unwrap();

    // 1. Dense Grace k=10 completes fast without exponential blowup!
    let t0 = Instant::now();
    let report = engine.run(Execution::default()).unwrap();
    let ms = t0.elapsed().as_millis();
    report.proof.verify(report.volume).unwrap();
    assert!(
        report.volume > 10_000_000,
        "expected >10M volume, got {}",
        report.volume
    );
    assert!(
        ms < 2_500,
        "dense k=10 Grace took {ms}ms (should be well under 2.5s!)"
    );

    // 2. Cooperative cancellation aborts immediately!
    let flag = Arc::new(AtomicBool::new(true));
    let cancelled = engine.run_with(Execution::default(), Some(&flag));
    assert_eq!(cancelled.unwrap_err(), Issue::Cancelled);

    // 3. Budget exhaustion fails closed with Issue::Budget (never OOM)!
    let budgeted = engine.run(Execution {
        threads: 1,
        max_nodes: 250_000,
        max_work: 10,
        max_states: 8192,
    });
    assert_eq!(budgeted.unwrap_err(), Issue::Budget);
    flag.store(false, Ordering::Relaxed);
}

#[test]
fn ninja_high_stance_and_load_cap_and_unpermitted_and_coat_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    // Low stats (10) so stat-gated armor is !permitted and Stamina capacity is tight!
    let actor = default_actor([10; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let correction = Correction::read(&r).unwrap();

    let melee_alias = find_effect_alias(&r, 0xb762)
        .or_else(|| find_effect_alias(&r, 0xeb7a))
        .unwrap();
    let quick_alias = find_effect_alias(&r, 0x873f)
        .or_else(|| find_effect_alias(&r, 0x87d8))
        .unwrap();
    let coat_alias = find_effect_alias(&r, 0x3503).unwrap();
    let da05_alias = find_effect_alias(&r, 0xda05).unwrap();
    let red_alias = find_effect_alias(&r, REDUCTION).unwrap();

    // --- A. Ninja vs Samurai High-Stance verification ---
    let ninja_book = Book::load(&exe, &t, 1).unwrap();
    assert_eq!(ninja_book.style, 1);
    let ninja_act = ninja_book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let ninja_hit = ninja_act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();
    let ninja_id = find_item_id(&r, 11, 1, None, false).unwrap();
    let ninja_plain = builder
        .item(&make_record(ninja_id, 200, 30, 5, 99900, 0, &[]))
        .unwrap();
    let mut actor_high = actor.clone();
    actor_high.extra_lines.push((0x16c8, 200));
    let builder_high = Builder::read(&r, &t, &actor_high).unwrap();
    let fam_n_plain = builder.select(1, 1).unwrap();
    let fam_n_high = builder_high.select(1, 1).unwrap();
    let mut o1: Outfit = [None; 30];
    o1[11] = Some(&ninja_plain);
    let a1 = fam_n_plain.assemble(&o1, 0).unwrap();
    let a2 = fam_n_high.assemble(&o1, 0).unwrap();
    let v1 = a1.vitals(&r, &actor).unwrap();
    let v2 = a2.vitals(&r, &actor_high).unwrap();
    let model = Model {
        r: &r,
        actor: &actor,
        correction: &correction,
    };
    let model_high = Model {
        r: &r,
        actor: &actor_high,
        correction: &correction,
    };
    let d1 = model
        .contact_with(&a1, v1, ninja_act, ninja_hit, 0, Scenario::default(), true)
        .unwrap()
        .settle(1.0)
        .unwrap();
    let d2 = model_high
        .contact_with(&a2, v2, ninja_act, ninja_hit, 0, Scenario::default(), true)
        .unwrap()
        .settle(1.0)
        .unwrap();
    assert_eq!(
        d1.total(),
        d2.total(),
        "Ninja MUST ignore High-Stance (0x16C8) bonus in default Scenario"
    );

    // Samurai DOES fire High-Stance when stance=High and ignores it when stance=Mid!
    let sam_book = Book::load(&exe, &t, 0).unwrap();
    let sam_act = sam_book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let sam_hit = sam_act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();
    let katana_id = find_item_id(&r, 0, 1, None, false).unwrap();
    let sam_plain = builder
        .item(&make_record(katana_id, 200, 30, 5, 99900, 0, &[]))
        .unwrap();
    let fam_s = builder.select(0, 0).unwrap();
    let fam_s_high = builder_high.select(0, 0).unwrap();
    let mut s1: Outfit = [None; 30];
    s1[0] = Some(&sam_plain);
    let as1 = fam_s.assemble(&s1, 0).unwrap();
    let as2 = fam_s_high.assemble(&s1, 0).unwrap();
    let vs1 = as1.vitals(&r, &actor).unwrap();
    let vs2 = as2.vitals(&r, &actor_high).unwrap();
    let ds1_hi = model
        .contact_with(&as1, vs1, sam_act, sam_hit, 0, Scenario::default(), true)
        .unwrap()
        .settle(1.0)
        .unwrap();
    let ds2_hi = model_high
        .contact_with(&as2, vs2, sam_act, sam_hit, 0, Scenario::default(), true)
        .unwrap()
        .settle(1.0)
        .unwrap();
    assert!(
        ds2_hi.total() > ds1_hi.total(),
        "Samurai High-Stance must increase damage"
    );
    let mid_scen = Scenario {
        stance: Stance::Mid,
        ..Scenario::default()
    };
    let ds2_mid = model_high
        .contact_with(&as2, vs2, sam_act, sam_hit, 0, mid_scen, true)
        .unwrap()
        .settle(1.0)
        .unwrap();
    assert_eq!(
        ds1_hi.total(),
        ds2_mid.total(),
        "Samurai Mid-Stance must NOT trigger High-Stance bonus"
    );

    // --- B. !permitted item: 0 affixes, 0 set count, 0 reduction, 0 0xDA05 ---
    let gated_torso_id = find_stat_gated_armor(&r, &builder, 4).expect("stat-gated torso");
    let (grace_alias, _) = find_grace_effect(&r, &t, 0xb762).unwrap();
    let unperm_gear = builder
        .item(&make_record(
            gated_torso_id,
            200,
            30,
            5,
            0,
            0,
            &[
                (grace_alias, 1),
                (red_alias, 1),
                (da05_alias, 500),
                (melee_alias, 300),
            ],
        ))
        .unwrap();
    assert!(!unperm_gear.permitted, "must be unpermitted at stats=10");
    assert_eq!(
        unperm_gear.lines().count(),
        0,
        "!permitted must drop all affixes"
    );
    let unperm_clean = builder
        .item(&make_record(gated_torso_id, 200, 30, 5, 0, 0, &[]))
        .unwrap();
    assert_eq!(
        unperm_gear.flat[1], unperm_clean.flat[1],
        "!permitted must suppress 0xDA05 defense"
    );
    let mut su: Outfit = [None; 30];
    su[0] = Some(&sam_plain);
    su[4] = Some(&unperm_gear);
    let asu = fam_s.assemble(&su, 0).unwrap();
    assert!(
        asu.sets[0].pieces.is_empty() && !asu.sets[0].reduction,
        "!permitted must grant 0 set pieces and 0 reduction"
    );

    // --- C. LoadCap (NoOverload / AgilityB / AgilityA / Infeasible) + non-weapon COAT + brute force ---
    let heavy_actor = default_actor([5; 7]);
    let heavy_builder = Builder::read(&r, &t, &heavy_actor).unwrap();
    let heavy_ids: Vec<u16> = (3..=7)
        .map(|pos| find_heavy_armor(&r, &heavy_builder, pos).unwrap())
        .collect();
    let light_torso = find_light_armor(&r, &heavy_builder, 4).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let push = |bag: &mut Bag, rec: Record, slots: u32, equip: Option<usize>| {
        let g = heavy_builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(pos) = equip {
            bag.active[pos] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
    };
    push(
        &mut bag,
        make_record(katana_id, 200, 30, 5, 99900, 0, &[]),
        0b11,
        Some(0),
    );
    // Equip all 5 heaviest armor pieces (guaranteed >100% load at Stamina=5!) + non-weapon COAT!
    for (idx, &id) in heavy_ids.iter().enumerate() {
        let pos = 3 + idx;
        let effs: &[(u16, u32)] = if pos == 4 {
            &[(melee_alias, 500), (coat_alias, 15)]
        } else {
            &[(melee_alias, 400)]
        };
        push(
            &mut bag,
            make_record(id, 200, 30, 5, 0, 0, effs),
            1 << pos,
            Some(pos),
        );
    }
    // Light torso + unpermitted torso!
    push(
        &mut bag,
        make_record(light_torso, 200, 30, 5, 0, 0, &[(quick_alias, 100)]),
        1 << 4,
        None,
    );
    push(
        &mut bag,
        make_record(
            gated_torso_id,
            200,
            30,
            5,
            0,
            0,
            &[(grace_alias, 1), (melee_alias, 900)],
        ),
        1 << 4,
        None,
    );
    bag.check().unwrap();

    // Test Unlimited, NoOverload, AgilityB, AgilityA against independent brute force!
    let mut scores = Vec::new();
    for cap in [
        LoadCap::Unlimited,
        LoadCap::NoOverload,
        LoadCap::AgilityB,
        LoadCap::AgilityA,
    ] {
        let policy = Policy {
            load_cap: cap,
            different_cores: true,
            ..Policy::default()
        };
        let trial = Trial::Contact {
            model: Model {
                r: &r,
                actor: &heavy_actor,
                correction: &correction,
            },
            action: sam_act,
            hit: sam_hit,
            prior: 0,
            scenario: Scenario::default(),
        };
        let engine = Engine::bind(&heavy_builder, &bag, 0, policy, trial).unwrap();
        let report = engine.run(Execution::default()).unwrap();
        brute_force_verify(&engine, &report);
        scores.push((
            cap,
            report.leads[0].best.line.six,
            report.proof.infeasible,
            report.base_feasible,
        ));
    }
    // Baseline wearing 5 heaviest pieces at Stamina=5 must be overloaded (!base_feasible under NoOverload),
    // Unlimited must strictly beat NoOverload, and AgilityA must strictly prune heavy combinations!
    assert!(
        scores[0].1 > scores[1].1 && scores[1].2 > 0 && !scores[1].3 && scores[3].2 > scores[1].2,
        "LoadCap must strictly prune overloaded/heavy plans: {scores:?}"
    );
    // keep_worn=true on an overloaded baseline under NoOverload must return Err(Issue::Infeasible)!
    let infeas_engine = Engine::bind(
        &heavy_builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            keep_worn: true,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &heavy_actor,
                correction: &correction,
            },
            action: sam_act,
            hit: sam_hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    assert_eq!(
        infeas_engine.run(Execution::default()).unwrap_err(),
        Issue::Infeasible
    );
}

#[test]
fn pc3110_verified_multipliers_and_scenarios_exact_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let actor = default_actor([99; 7]);
    let correction = Correction::read(&r).unwrap();
    let tariff = Tariff::read(&r).unwrap();

    let sam_book = Book::load(&exe, &t, 0).unwrap();
    let sam_act = sam_book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let sam_hit = sam_act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();
    let katana_id = find_item_id(&r, 0, 1, None, false).unwrap();
    let red_head = find_item_id(&r, 3, 3, Some(true), false).unwrap();

    let eval_with = |extra: &[(u16, u32)],
                     style0: &[(u16, u32)],
                     w_rec: Record,
                     arm_rec: Option<Record>,
                     scen: Scenario,
                     prior: u8|
     -> u64 {
        let mut act = actor.clone();
        act.extra_lines.extend_from_slice(extra);
        act.style_lines[0].extend_from_slice(style0);
        let b = Builder::read(&r, &t, &act).unwrap();
        let fam_s = b.select(0, 0).unwrap();
        let wg = b.item(&w_rec).unwrap();
        let ag = arm_rec.map(|rec| b.item(&rec).unwrap());
        let mut o: Outfit = [None; 30];
        o[0] = Some(&wg);
        if let Some(ref g) = ag {
            o[3] = Some(g);
        }
        let a = fam_s.assemble(&o, 0).unwrap();
        let v = a.vitals(&r, &act).unwrap();
        let (st, pos) = status_multiplier(&r, &a.groups, prior, scen).unwrap();
        let model = Model {
            r: &r,
            actor: &act,
            correction: &correction,
        };
        model
            .contact_with(&a, v, sam_act, sam_hit, pos, scen, true)
            .unwrap()
            .settle(st)
            .unwrap()
            .total()
    };

    let base_rec = make_record(katana_id, 200, 30, 5, 99900, 0, &[]);
    let base_dmg = eval_with(&[], &[], base_rec, None, Scenario::default(), 0);

    // 0. Shinsengumi Clan (0xE890) via style_lines[0]: native 0x69D267 multiplies curve 0x00EF by 0.001f.
    //    Grade 8 adds +10.2% (NOT +102%!).
    let shin_dmg = eval_with(&[], &[(0xe890, 8)], base_rec, None, Scenario::default(), 0);
    let shin_gain = shin_dmg as f64 / base_dmg as f64 - 1.0;
    assert!(
        (0.095..=0.110).contains(&shin_gain),
        "Shinsengumi 0xE890 grade 8 must add ~10.2% (got {:.4}, {base_dmg} -> {shin_dmg})",
        shin_gain
    );

    // 1. 0xCD4E: 0 bonus at full Ki (default), exact +25% (param 0x7775 = 0.25) at low_ki=true!
    assert_eq!(
        eval_with(&[(0xcd4e, 1)], &[], base_rec, None, Scenario::default(), 0),
        base_dmg,
        "0xCD4E must be 0 at full Ki!"
    );
    let low_ki_dmg = eval_with(
        &[(0xcd4e, 1)],
        &[],
        base_rec,
        None,
        Scenario {
            low_ki: true,
            ..Scenario::default()
        },
        0,
    );
    let low_ki_gain = low_ki_dmg as f64 / base_dmg as f64 - 1.0;
    assert!(
        (0.240..=0.260).contains(&low_ki_gain),
        "0xCD4E at low Ki must add ~25% (got {:.4}, {base_dmg} -> {low_ki_dmg})",
        low_ki_gain
    );

    // 2. 0x8A17 Familiarity Damage Bonus: scales with raw_familiarity/100 via curve 0xDD41 * 0.01
    //    (~+10.0..10.4% at grade 9, fam=999), suppressed by bit 23!
    let fam_999 = eval_with(
        &[(0x8a17, 9)],
        &[],
        make_record(katana_id, 200, 30, 5, 99900, 0, &[]),
        None,
        Scenario::default(),
        0,
    );
    let fam_0 = eval_with(
        &[(0x8a17, 9)],
        &[],
        make_record(katana_id, 200, 30, 5, 0, 0, &[]),
        None,
        Scenario::default(),
        0,
    );
    let fam_sup = eval_with(
        &[(0x8a17, 9)],
        &[],
        make_record(katana_id, 200, 30, 5, 99900, 0x800000, &[]),
        None,
        Scenario::default(),
        0,
    );
    let fam_gain = fam_999 as f64 / base_dmg as f64 - 1.0;
    assert!(
        (0.095..=0.115).contains(&fam_gain) && fam_999 > fam_0 && fam_sup == base_dmg,
        "0x8A17 grade 9 @ 999 must add ~10.2% (got {:.4}, {base_dmg} -> {fam_999})",
        fam_gain
    );

    // 3. 0x8048 Scroll Path of the Ruthless (native 0x69DCD2: option 0x3CE1 * 0.01 = +20%, NOT +2000%)!
    let ruth_dmg = eval_with(&[(0x8048, 1)], &[], base_rec, None, Scenario::default(), 0);
    let ruth_gain = ruth_dmg as f64 / base_dmg as f64 - 1.0;
    assert!(
        (0.190..=0.210).contains(&ruth_gain),
        "0x8048 Ruthless must add ~20% (got {:.4}, {base_dmg} -> {ruth_dmg})",
        ruth_gain
    );

    // 4. 0xCBEE Ii Crimson Zephyr scales with red_count!
    let red_0 = eval_with(&[(0xcbee, 20)], &[], base_rec, None, Scenario::default(), 0);
    let red_1 = eval_with(
        &[(0xcbee, 20)],
        &[],
        base_rec,
        Some(make_record(red_head, 200, 30, 5, 0, 0, &[])),
        Scenario::default(),
        0,
    );
    assert_eq!(red_0, base_dmg, "0xCBEE with 0 red pieces must be 0");
    assert!(
        red_1 > base_dmg,
        "0xCBEE with 1 red piece must increase damage"
    );

    // 5. PlayerHp::Critical (0x3864) vs Full (0x87D8) vs Normal!
    let hp_lines = [(0x87d8, 100), (0x3864, 250)];
    let d_full = eval_with(&hp_lines, &[], base_rec, None, Scenario::default(), 0);
    let d_norm = eval_with(
        &hp_lines,
        &[],
        base_rec,
        None,
        Scenario {
            player_hp: PlayerHp::Normal,
            ..Scenario::default()
        },
        0,
    );
    let d_crit = eval_with(
        &hp_lines,
        &[],
        base_rec,
        None,
        Scenario {
            player_hp: PlayerHp::Critical,
            ..Scenario::default()
        },
        0,
    );
    assert!(d_crit > d_full && d_full > d_norm && d_norm == base_dmg);

    // 6. Ailments (0x35E2, 0xAE4B, 0xE71C, Saturated 1.20x, Confusion 1.40x)
    let ail_lines = [(0x35e2, 100), (0xae4b, 100), (0xe71c, 1)];
    let ail_scen = Scenario {
        ailments: Ailments {
            scorched: true,
            saturated: true,
            electrified: false,
            blustered: false,
        },
        ..Scenario::default()
    };
    let d_ail_none = eval_with(&ail_lines, &[], base_rec, None, Scenario::default(), 0);
    let d_ail_both = eval_with(&ail_lines, &[], base_rec, None, ail_scen, 0);
    assert_eq!(d_ail_none, base_dmg);
    assert!(
        d_ail_both > base_dmg * 2,
        "Saturated(1.2) * Confusion(1.4) * affixes must more than double damage: {base_dmg} -> {d_ail_both}"
    );

    // 7. Death Dancer (0x5E16) + Rock Solid (0xDD84) + Arts Proficiency (0xEACD + 0x62C5)
    let dd_lines = [(0x5e16, 1), (0xdd84, 1), (0x62c5, 100)];
    let dd_scen = Scenario {
        death_dancer: 5,
        rock_solid: 5,
        arts_proficiency: true,
        defense: ENDGAME_DEFENSE_146_50,
        ..Scenario::default()
    };
    let d_dd = eval_with(&dd_lines, &[], base_rec, None, dd_scen, 0);
    let d_dd_base = eval_with(
        &[],
        &[],
        base_rec,
        None,
        Scenario {
            defense: ENDGAME_DEFENSE_146_50,
            ..Scenario::default()
        },
        0,
    );
    assert!(
        d_dd > d_dd_base,
        "Death Dancer + Rock Solid + Arts Prof must increase damage"
    );
    assert!(
        d_dd_base < base_dmg,
        "Endgame defense 4771 must reduce damage vs neutral 2636"
    );

    // 8. Multi-hit Series 0x8039 Unscathed Enemy drops on hit 2+!
    let route = Route::find(0, 25281).unwrap().resolve(&sam_book).unwrap();
    let mut act_u = actor.clone();
    act_u.extra_lines.push((0x8039, 200));
    let b_u = Builder::read(&r, &t, &act_u).unwrap();
    let b_b = Builder::read(&r, &t, &actor).unwrap();
    let w_u = b_u.item(&base_rec).unwrap();
    let w_b = b_b.item(&base_rec).unwrap();
    let mut o_u: Outfit = [None; 30];
    o_u[0] = Some(&w_u);
    let mut o_b: Outfit = [None; 30];
    o_b[0] = Some(&w_b);
    let a_u = b_u.select(0, 0).unwrap().assemble(&o_u, 0).unwrap();
    let a_b = b_b.select(0, 0).unwrap().assemble(&o_b, 0).unwrap();
    let v_u = a_u.vitals(&r, &act_u).unwrap();
    let v_b = a_b.vitals(&r, &actor).unwrap();
    let ser_u = Series {
        program: route,
        model: Model {
            r: &r,
            actor: &act_u,
            correction: &correction,
        },
        tariff: &tariff,
        scenario: Scenario {
            defense: TRAINING_DEFENSE_741_4,
            ..Scenario::default()
        },
    };
    let ser_b = Series {
        program: Route::find(0, 25281).unwrap().resolve(&sam_book).unwrap(),
        model: Model {
            r: &r,
            actor: &actor,
            correction: &correction,
        },
        tariff: &tariff,
        scenario: Scenario {
            defense: TRAINING_DEFENSE_741_4,
            ..Scenario::default()
        },
    };
    let mut hits_u = Vec::new();
    let mut hits_b = Vec::new();
    ser_u
        .trace(&a_u, v_u, 6, |st| {
            for h in &st.hits[..st.count] {
                hits_u.push(h.total());
            }
        })
        .unwrap();
    ser_b
        .trace(&a_b, v_b, 6, |st| {
            for h in &st.hits[..st.count] {
                hits_b.push(h.total());
            }
        })
        .unwrap();
    assert!(hits_u.len() >= 2);
    assert!(hits_u[0] > hits_b[0], "0x8039 must boost hit 1");
    assert_eq!(
        hits_u[1], hits_b[1],
        "0x8039 MUST turn off on hit 2 after hit 1 dealt damage!"
    );

    // 9. Exact solver brute-force parity across rich combined Scenario with real affixes + Sets!
    let mut rich_actor = actor.clone();
    rich_actor.style_lines[0].push((0xe890, 8));
    rich_actor.extra_lines.extend_from_slice(&[
        (0x8a17, 9),
        (0x8048, 1),
        (0xcbee, 25),
        (0x5e16, 1),
        (0xdd84, 1),
        (0xe71c, 1),
        (0xcd4e, 1),
    ]);
    let builder = Builder::read(&r, &t, &rich_actor).unwrap();
    let melee_alias = find_effect_alias(&r, 0xb762)
        .or_else(|| find_effect_alias(&r, 0xeb7a))
        .unwrap();
    let crit_alias = find_effect_alias(&r, 0x3864);
    let scorch_alias = find_effect_alias(&r, 0x35e2);
    let (grace_alias, _) = find_grace_effect(&r, &t, 0xb762).unwrap();
    let non_red_head = find_item_id(&r, 3, 3, Some(false), false).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut add_entry = |rec: Record, slots: u32, pos: Option<usize>| {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
    };
    add_entry(base_rec, 0b11, Some(0));
    let mut w_effs = vec![(grace_alias, 1), (melee_alias, 80)];
    if let Some(c) = crit_alias {
        w_effs.push((c, 150));
    }
    add_entry(
        make_record(katana_id, 200, 30, 5, 99900, 0, &w_effs),
        0b11,
        None,
    );
    let mut a_effs = vec![(grace_alias, 1)];
    if let Some(s) = scorch_alias {
        a_effs.push((s, 100));
    }
    add_entry(
        make_record(red_head, 200, 30, 5, 0, 0, &a_effs),
        1 << 3,
        Some(3),
    );
    add_entry(
        make_record(non_red_head, 200, 30, 5, 0, 0, &[(melee_alias, 120)]),
        1 << 3,
        None,
    );
    bag.check().unwrap();
    let rich_scen = Scenario {
        defense: ENDGAME_DEFENSE_146_50,
        stance: Stance::High,
        player_hp: PlayerHp::Critical,
        target_full_hp: true,
        low_ki: true,
        ailments: Ailments {
            scorched: true,
            saturated: true,
            electrified: true,
            blustered: false,
        },
        death_dancer: 7,
        rock_solid: 4,
        arts_proficiency: true,
        arts_history: 5,
        rear_hit: false,
        extra_positive: 4,
        ..Scenario::default()
    };
    let engine = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &rich_actor,
                correction: &correction,
            },
            action: sam_act,
            hit: sam_hit,
            prior: 3,
            scenario: rich_scen,
        },
    )
    .unwrap();
    let report = engine.run(Execution::default()).unwrap();
    brute_force_verify(&engine, &report);
}

fn find_weapon_id(r: &Resources, builder: &Builder<'_>, fam: u8, pos: usize) -> Option<u16> {
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] != 1 || !r.item_fits_slot_and_style(id, pos) {
            continue;
        }
        let rec = make_record(id, 190, 30, 5, 99900, 0, &[]);
        if builder
            .item(&rec)
            .is_ok_and(|g| g.weapon.is_some_and(|w| w.family == fam))
        {
            return Some(id);
        }
    }
    None
}

#[test]
fn dominance_soundness_counterexamples_and_non_compat_verification() {
    let Some(exe) = game_exe() else {
        return;
    };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let books = Book::all(&exe, &t).unwrap();

    let melee_alias = find_effect_alias(&r, 0xeb7a)
        .or_else(|| find_effect_alias(&r, 0xb762))
        .expect("melee damage alias");
    let fam_alias = find_effect_alias(&r, 0x8a17).expect("0x8a17 familiarity bonus alias");
    let quick_alias = find_effect_alias(&r, 0x873f).expect("0x873f quick attack alias");
    let high_alias = find_effect_alias(&r, 0x16c8).expect("0x16c8 high stance alias");
    let mid_alias = find_effect_alias(&r, 0xd989).expect("0xd989 mid stance alias");
    let low_alias = find_effect_alias(&r, 0xaa25).expect("0xaa25 low stance alias");
    let unscathed_alias = find_effect_alias(&r, 0x87d8).expect("0x87d8 full hp alias");

    // -------------------------------------------------------------------------
    // Counterexample 1: Native PC 3.1.1.0 Arts Proficiency (0x32F458(0x104) / 0x18BC18 / 0x69E707):
    // - Samurai quick attack (`!arts_eligible`) & Ninja (`style == 1`, even with `arts_eligible`):
    //   Arts Proficiency + 0x62C5 MUST be strictly 0!
    // - Samurai strong attack (`dc < 0`, `f8_bit21 == true`) AND Samurai martial-art kick
    //   (`arts_eligible && uses_unarmed`): Arts Proficiency + 0x62C5 MUST be strictly positive!
    // - Familiarity 0x8A17 is suppressed when weapon has `suppress_familiarity` (bit 23), and
    //   must never dominate active melee damage (0xEB7A) when suppressed.
    // (Direct Gear 0x62C5=200 vs 0x3000=100 dominance is additionally covered in
    //  dominance::tests::astra_counterexample_0x62c5_gate_never_dominates_active_melee.)
    // -------------------------------------------------------------------------
    let (sam_fam, quick_act, quick_hit, kick_act, kick_hit, strong_act, strong_hit) = books
        .iter()
        .enumerate()
        .filter(|(_, b)| b.style == 0)
        .find_map(|(fam, book)| {
            let quick = book.actions.iter().find_map(|a| {
                (!a.arts_eligible)
                    .then(|| {
                        a.contacts
                            .iter()
                            .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                            .map(|h| (a, h))
                    })
                    .flatten()
            })?;
            let kick = book.actions.iter().find_map(|a| {
                a.arts_eligible
                    .then(|| {
                        a.contacts
                            .iter()
                            .find(|h| h.uses_unarmed && h.motion.physical > 0)
                            .map(|h| (a, h))
                    })
                    .flatten()
            })?;
            let strong = book.actions.iter().find_map(|a| {
                (a.arts_eligible && a.art.key == 0)
                    .then(|| {
                        a.contacts
                            .iter()
                            .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                            .map(|h| (a, h))
                    })
                    .flatten()
            })?;
            Some((
                fam as u8, quick.0, quick.1, kick.0, kick.1, strong.0, strong.1,
            ))
        })
        .expect("Samurai family with quick, strong, and martial-art kick contacts");

    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sam_wpn_id = find_weapon_id(&r, &builder, sam_fam, 0).unwrap();
    let sam_chest_id = find_item_id(&r, 4, 3, None, false).unwrap();

    // Weapon with bit 23 (`suppress_familiarity`): 0x8A17 is strictly 0, so +10% 0xEB7A must win!
    let wpn_sup = make_record(sam_wpn_id, 190, 30, 5, 99900, 0x800000, &[]);
    let item_a = make_record(sam_chest_id, 190, 30, 5, 0, 0, &[(fam_alias, 15)]);
    let item_b = make_record(sam_chest_id, 190, 30, 5, 0, 0, &[(melee_alias, 100)]);
    let item_base = make_record(sam_chest_id, 190, 30, 5, 0, 0, &[]);

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(wpn_sup, 3, Some(0));
    let _id_base = push(item_base, 1 << 4, Some(4));
    let id_a = push(item_a, 1 << 4, None);
    let id_b = push(item_b, 1 << 4, None);
    bag.check().unwrap();

    let arts_scen = Scenario {
        arts_proficiency: true,
        ..Scenario::default()
    };
    let engine = Engine::bind(
        &builder,
        &bag,
        sam_fam,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: quick_act,
            hit: quick_hit,
            prior: 0,
            scenario: arts_scen,
        },
    )
    .unwrap();
    let mut plan_a = engine.domain.base;
    plan_a[4] = id_a;
    let mut plan_b = engine.domain.base;
    plan_b[4] = id_b;
    let dmg_a = engine.evaluate(plan_a, None).unwrap().line.six;
    let dmg_b = engine.evaluate(plan_b, None).unwrap().line.six;
    assert!(
        dmg_b > dmg_a,
        "With suppress_familiarity, 0xEB7A (+10%) must beat suppressed 0x8A17: B={dmg_b} vs A={dmg_a}"
    );
    let report = engine.run(Execution::default()).unwrap();
    assert_eq!(report.leads[0].best.key[4], id_b);
    assert_eq!(report.leads[0].best.line.six, dmg_b);
    brute_force_verify(&engine, &report);

    // Direct 0x62C5 (Sanada Clan Arts Proficiency) + 0x18BC18 + style==0 verification:
    let wpn_rec = make_record(sam_wpn_id, 190, 30, 5, 99900, 0, &[]);
    let mut actor_62c5 = actor.clone();
    actor_62c5.style_lines[0].push((0x62c5, 200));
    actor_62c5.style_lines[1].push((0x62c5, 200));
    let b_62c5 = Builder::read(&r, &t, &actor_62c5).unwrap();
    let eval_with_scen =
        |b: &Builder<'_>, act_ref: &Actor, fam: u8, wrec: Record, act, hit, sc| -> u32 {
            let st = usize::from(nioh3_pc30001::combat::action::style(fam).unwrap());
            let g = b.item(&wrec).unwrap();
            let mut outfit: Outfit = [None; 30];
            outfit[st * 11] = Some(&g);
            let asm = b
                .select(fam, st as u8)
                .unwrap()
                .assemble(&outfit, 0)
                .unwrap();
            let vit = asm.vitals(&r, act_ref).unwrap();
            let m = Model {
                r: &r,
                actor: act_ref,
                correction: &correction,
            };
            m.contact_with(&asm, vit, act, hit, 0, sc, true)
                .unwrap()
                .settle(1.0)
                .unwrap()
                .total() as u32
        };
    // (a) Samurai Quick Attack (!arts_eligible): exact 0 delta even with arts_proficiency=true + 0x62C5!
    assert_eq!(
        eval_with_scen(
            &builder,
            &actor,
            sam_fam,
            wpn_rec,
            quick_act,
            quick_hit,
            Scenario::default()
        ),
        eval_with_scen(
            &b_62c5,
            &actor_62c5,
            sam_fam,
            wpn_rec,
            quick_act,
            quick_hit,
            arts_scen
        ),
        "Samurai quick attack (!0x18BC18) must receive 0 Arts Proficiency / 0x62C5 bonus"
    );
    // (b) Samurai Strong Attack (dc < 0, f8 bit 21): strictly positive base + 0x62C5!
    let strong_base = eval_with_scen(
        &builder,
        &actor,
        sam_fam,
        wpn_rec,
        strong_act,
        strong_hit,
        Scenario::default(),
    );
    let strong_arts = eval_with_scen(
        &builder, &actor, sam_fam, wpn_rec, strong_act, strong_hit, arts_scen,
    );
    let strong_62c5 = eval_with_scen(
        &b_62c5,
        &actor_62c5,
        sam_fam,
        wpn_rec,
        strong_act,
        strong_hit,
        arts_scen,
    );
    assert!(
        strong_62c5 > strong_arts && strong_arts > strong_base,
        "Samurai strong attack (0x18BC18 neg+bit21) must activate Arts Prof + 0x62C5: {strong_base} < {strong_arts} < {strong_62c5}"
    );
    // (c) Samurai Martial Art kick (`uses_unarmed == true && arts_eligible == true`): MUST activate Arts Prof + 0x62C5!
    let kick_base = eval_with_scen(
        &builder,
        &actor,
        sam_fam,
        wpn_rec,
        kick_act,
        kick_hit,
        Scenario::default(),
    );
    let kick_arts = eval_with_scen(
        &builder, &actor, sam_fam, wpn_rec, kick_act, kick_hit, arts_scen,
    );
    let kick_62c5 = eval_with_scen(
        &b_62c5,
        &actor_62c5,
        sam_fam,
        wpn_rec,
        kick_act,
        kick_hit,
        arts_scen,
    );
    assert!(
        kick_62c5 > kick_arts && kick_arts > kick_base,
        "Samurai martial-art kick (uses_unarmed=true, arts_eligible=true) MUST activate Arts Prof + 0x62C5: {kick_base} < {kick_arts} < {kick_62c5}"
    );
    // (d) Ninja (`style == 1`, even with `arts_eligible == true`): exact 0 delta!
    let (nin_fam, nin_act, nin_hit) = books
        .iter()
        .enumerate()
        .filter(|(_, b)| b.style == 1)
        .find_map(|(f, book)| {
            book.actions.iter().find_map(|a| {
                a.arts_eligible
                    .then(|| {
                        a.contacts
                            .iter()
                            .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                            .map(|h| (f as u8, a, h))
                    })
                    .flatten()
            })
        })
        .expect("Ninja arts_eligible action");
    let nin_wpn_id = find_weapon_id(&r, &builder, nin_fam, 11).unwrap();
    let nin_wpn_rec = make_record(nin_wpn_id, 190, 30, 5, 99900, 0, &[]);
    assert_eq!(
        eval_with_scen(
            &builder,
            &actor,
            nin_fam,
            nin_wpn_rec,
            nin_act,
            nin_hit,
            Scenario::default()
        ),
        eval_with_scen(
            &b_62c5,
            &actor_62c5,
            nin_fam,
            nin_wpn_rec,
            nin_act,
            nin_hit,
            arts_scen
        ),
        "Ninja (style == 1) must NEVER receive Arts Proficiency / 0x62C5 bonus"
    );

    // -------------------------------------------------------------------------
    // Counterexample 2: 0x2E35 on family 15 rear contact when 0x83A4 is FIXED
    // on actor/fixed gear (NOT in s.axes!) — 0x2E35 is suppressed by !has(0x83a4)
    // and MUST NOT enter lin_sum or dominate 0x3000!
    // -------------------------------------------------------------------------
    if let (Some(rear_alias), Some((rear_act, rear_hit))) = (
        find_effect_alias(&r, 0x2e35),
        books[15].actions.iter().find_map(|a| {
            let c = a.condition_for(1, Stance::None, false, false);
            if !c.rear {
                return None;
            }
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        }),
    ) {
        let mut actor_fixed_83a4 = actor.clone();
        actor_fixed_83a4.extra_lines.push((0x83a4, 50));
        let b15 = Builder::read(&r, &t, &actor_fixed_83a4).unwrap();
        let w15_id = find_weapon_id(&r, &b15, 15, 11).unwrap();
        let c15_id = find_item_id(&r, 11 + 4, 3, None, false).unwrap();
        let mut bag15 = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push15 = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = b15.item(&rec).unwrap();
            let id = bag15.entries.len() as u16;
            if let Some(p) = pos {
                bag15.active[p] = Some(id);
            }
            bag15.entries.push(Entry { gear: g, slots });
            id
        };
        push15(
            make_record(w15_id, 190, 30, 5, 99900, 0, &[]),
            3 << 11,
            Some(11),
        );
        push15(
            make_record(c15_id, 190, 30, 5, 0, 0, &[]),
            1 << (11 + 4),
            Some(11 + 4),
        );
        let id_rear = push15(
            make_record(c15_id, 190, 30, 5, 0, 0, &[(rear_alias, 200)]),
            1 << (11 + 4),
            None,
        );
        let id_melee = push15(
            make_record(c15_id, 190, 30, 5, 0, 0, &[(melee_alias, 100)]),
            1 << (11 + 4),
            None,
        );
        bag15.check().unwrap();
        let eng15 = Engine::bind(
            &b15,
            &bag15,
            15,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor_fixed_83a4,
                    correction: &correction,
                },
                action: rear_act,
                hit: rear_hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let mut p_rear = eng15.domain.base;
        p_rear[4] = id_rear;
        let mut p_melee = eng15.domain.base;
        p_melee[4] = id_melee;
        assert!(
            eng15.evaluate(p_melee, None).unwrap().line.six
                > eng15.evaluate(p_rear, None).unwrap().line.six,
            "With fixed 0x83A4 active, 0x2E35 must be suppressed so 0x3000 wins"
        );
        let rep15 = eng15.run(Execution::default()).unwrap();
        assert_eq!(rep15.leads[0].best.key[4], id_melee);
        brute_force_verify(&eng15, &rep15);
    }

    // -------------------------------------------------------------------------
    // Counterexample 3: Near-tie (0/1/2 raw-unit splits across multiple active
    // linear keys) + high-magnitude dynamic lin_margin scaling vs brute force!
    // -------------------------------------------------------------------------
    let katana_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let (quick_act, quick_hit) = books[0]
        .actions
        .iter()
        .find_map(|a| {
            let c = a.condition_for(0, Stance::High, false, false);
            if c.art != nioh3_pc30001::combat::contact::Art::None
                || (c.attack_kind & 2) != 0
                || (c.attack_kind & 1) == 0
            {
                return None;
            }
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .expect("samurai quick attack");
    let mut bag_tie = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push_t = |rec: Record, slots: u32, pos: Option<usize>| {
        let g = builder.item(&rec).unwrap();
        let id = bag_tie.entries.len() as u16;
        if let Some(p) = pos {
            bag_tie.active[p] = Some(id);
        }
        bag_tie.entries.push(Entry { gear: g, slots });
    };
    push_t(
        make_record(katana_id, 190, 30, 5, 99900, 0, &[]),
        0b11,
        Some(0),
    );
    push_t(
        make_record(chest_id, 190, 30, 5, 0, 0, &[]),
        1 << 4,
        Some(4),
    );
    // Near-ties differing by 0, 1, 2 raw units across 4 distinct active linear keys
    push_t(
        make_record(
            chest_id,
            190,
            30,
            5,
            0,
            0,
            &[(melee_alias, 50), (quick_alias, 50)],
        ),
        1 << 4,
        None,
    );
    push_t(
        make_record(
            chest_id,
            190,
            30,
            5,
            0,
            0,
            &[(high_alias, 51), (unscathed_alias, 50)],
        ),
        1 << 4,
        None,
    );
    push_t(
        make_record(chest_id, 190, 30, 5, 0, 0, &[(melee_alias, 101)]),
        1 << 4,
        None,
    );
    push_t(
        make_record(
            chest_id,
            190,
            30,
            5,
            0,
            0,
            &[(high_alias, 52), (quick_alias, 50)],
        ),
        1 << 4,
        None,
    );
    // Large-magnitude suffix on head slot so U_max is huge (~500 -> dynamic lin_margin scales up!)
    push_t(
        make_record(head_id, 190, 30, 5, 0, 0, &[(melee_alias, 200_000)]),
        1 << 3,
        None,
    );
    push_t(
        make_record(head_id, 190, 30, 5, 0, 0, &[(quick_alias, 200_001)]),
        1 << 3,
        None,
    );
    bag_tie.check().unwrap();
    let eng_tie = Engine::bind(
        &builder,
        &bag_tie,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: quick_act,
            hit: quick_hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let rep_tie = eng_tie.run(Execution::default()).unwrap();
    brute_force_verify(&eng_tie, &rep_tie);

    // -------------------------------------------------------------------------
    // Counterexample 4: Direct NON-COMPAT (Scenario::default()) verification of
    // PC 3.1.1.0 fixes: Ninja stance isolation (High/Mid/Low), Samurai stance
    // sensitivity, 0xCD4E full-Ki == 0, per-style Clan isolation, and allow_min[1].
    // -------------------------------------------------------------------------
    let ninja_wpn_id = find_weapon_id(&r, &builder, 1, 11).unwrap();
    let ninja_chest_id = find_item_id(&r, 11 + 4, 3, None, false).unwrap();
    let (ninja_act, ninja_hit) = books[1]
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .expect("ninja katana physical hit");

    // Ninja with +30% High/Mid/Low stance chest must get IDENTICAL damage to plain chest
    // under Scenario::default() across ALL three stance settings!
    let mut ninja_bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push_n = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = ninja_bag.entries.len() as u16;
        if let Some(p) = pos {
            ninja_bag.active[p] = Some(id);
        }
        ninja_bag.entries.push(Entry { gear: g, slots });
        id
    };
    push_n(
        make_record(ninja_wpn_id, 190, 30, 5, 99900, 0, &[]),
        3 << 11,
        Some(11),
    );
    let n_plain = push_n(
        make_record(ninja_chest_id, 190, 30, 5, 0, 0, &[]),
        1 << 15,
        Some(15),
    );
    let n_stances = push_n(
        make_record(
            ninja_chest_id,
            190,
            30,
            5,
            0,
            0,
            &[(high_alias, 300), (mid_alias, 300), (low_alias, 300)],
        ),
        1 << 15,
        None,
    );
    ninja_bag.check().unwrap();
    for stance in [Stance::High, Stance::Mid, Stance::Low] {
        let eng_n = Engine::bind(
            &builder,
            &ninja_bag,
            1,
            Policy::default(),
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: ninja_act,
                hit: ninja_hit,
                prior: 0,
                scenario: Scenario {
                    stance,
                    ..Scenario::default()
                },
            },
        )
        .unwrap();
        let mut p_plain = eng_n.domain.base;
        p_plain[4] = n_plain;
        let mut p_st = eng_n.domain.base;
        p_st[4] = n_stances;
        assert_eq!(
            eng_n.evaluate(p_plain, None).unwrap().line.six,
            eng_n.evaluate(p_st, None).unwrap().line.six,
            "Ninja must ignore Samurai stance {stance:?} under non-compat Scenario::default()"
        );
    }

    // Per-style Clan isolation: Samurai clan (style_lines[0]) must NOT affect Ninja,
    // and Ninja clan (style_lines[1]) must NOT affect Samurai.
    let mut sam_clan_actor = actor.clone();
    sam_clan_actor.style_lines[0].push((0xe890, 10));
    let b_sam_clan = Builder::read(&r, &t, &sam_clan_actor).unwrap();
    let sam_base_rec = make_record(katana_id, 190, 30, 5, 99900, 0, &[]);
    let eval_single = |b: &Builder<'_>, act_ref: &Actor, fam: u8, rec: &Record, act, hit| -> u32 {
        let style = usize::from(nioh3_pc30001::combat::action::style(fam).unwrap());
        let g = b.item(rec).unwrap();
        let mut outfit: Outfit = [None; 30];
        outfit[style * 11] = Some(&g);
        let fam_sel = b.select(fam, style as u8).unwrap();
        let asm = fam_sel.assemble(&outfit, 0).unwrap();
        let vit = asm.vitals(&r, act_ref).unwrap();
        let m = Model {
            r: &r,
            actor: act_ref,
            correction: &correction,
        };
        m.contact_with(&asm, vit, act, hit, 0, Scenario::default(), true)
            .unwrap()
            .settle(1.0)
            .unwrap()
            .total() as u32
    };
    let sam_no_clan = eval_single(&builder, &actor, 0, &sam_base_rec, quick_act, quick_hit);
    let sam_with_sam_clan = eval_single(
        &b_sam_clan,
        &sam_clan_actor,
        0,
        &sam_base_rec,
        quick_act,
        quick_hit,
    );
    assert!(
        sam_with_sam_clan > sam_no_clan,
        "Samurai Shinsengumi 0xE890 clan must boost Samurai damage"
    );
    let nin_base_rec = make_record(ninja_wpn_id, 190, 30, 5, 99900, 0, &[]);
    let nin_no_clan = eval_single(&builder, &actor, 1, &nin_base_rec, ninja_act, ninja_hit);
    let nin_with_sam_clan = eval_single(
        &b_sam_clan,
        &sam_clan_actor,
        1,
        &nin_base_rec,
        ninja_act,
        ninja_hit,
    );
    assert_eq!(
        nin_no_clan, nin_with_sam_clan,
        "Samurai-only clan style_lines[0] must NOT leak to Ninja style!"
    );

    // Non-compat 0xCD4E: exact 0 delta at full Ki (low_ki=false), >0 at low_ki=true.
    let mut cd4e_actor = actor.clone();
    cd4e_actor.extra_lines.push((0xcd4e, 1));
    let b_cd4e = Builder::read(&r, &t, &cd4e_actor).unwrap();
    let cd4e_full_ki = eval_single(&b_cd4e, &cd4e_actor, 0, &sam_base_rec, quick_act, quick_hit);
    assert_eq!(
        cd4e_full_ki, sam_no_clan,
        "0xCD4E must contribute exact 0 at full Ki (Scenario::default())"
    );
    let g_cd4e = b_cd4e.item(&sam_base_rec).unwrap();
    let mut outfit_cd4e: Outfit = [None; 30];
    outfit_cd4e[0] = Some(&g_cd4e);
    let asm_cd4e = b_cd4e
        .select(0, 0)
        .unwrap()
        .assemble(&outfit_cd4e, 0)
        .unwrap();
    let vit_cd4e = asm_cd4e.vitals(&r, &cd4e_actor).unwrap();
    let m_cd4e = Model {
        r: &r,
        actor: &cd4e_actor,
        correction: &correction,
    };
    let cd4e_low_ki = m_cd4e
        .contact_with(
            &asm_cd4e,
            vit_cd4e,
            quick_act,
            quick_hit,
            0,
            Scenario {
                low_ki: true,
                ..Scenario::default()
            },
            true,
        )
        .unwrap()
        .settle(1.0)
        .unwrap()
        .total() as u32;
    assert!(
        cd4e_low_ki > cd4e_full_ki,
        "0xCD4E must activate when low_ki=true"
    );

    // Non-compat allow_min[1]: elemental-motion action with no coating/no fixed element
    // must settle elemental channel to 0 (NOT 1).
    if let Some((el_act, el_hit)) = books[0].actions.iter().find_map(|a| {
        if !a.inherits {
            return None;
        }
        a.contacts
            .iter()
            .find(|h| !h.uses_unarmed && h.motion.element > 0 && h.element.is_none())
            .map(|h| (a, h))
    }) {
        let g0 = builder.item(&sam_base_rec).unwrap();
        let mut outfit0: Outfit = [None; 30];
        outfit0[0] = Some(&g0);
        let asm0 = builder.select(0, 0).unwrap().assemble(&outfit0, 0).unwrap();
        let vit0 = asm0.vitals(&r, &actor).unwrap();
        let m0 = Model {
            r: &r,
            actor: &actor,
            correction: &correction,
        };
        let d0 = m0
            .contact_with(&asm0, vit0, el_act, el_hit, 0, Scenario::default(), true)
            .unwrap();
        assert!(
            !d0.allow_min[1],
            "Uncoated inherited hit must have allow_min[1] == false"
        );
        assert_eq!(d0.settle(1.0).unwrap().element, 0);
    }
}

/// Verified PC 3.1.1.0 Mystic Art skill IDs (`0xE6DE8251` -> `ord 351`/`ord 1329`) for each combat-damage group.
fn find_mystic_skill(wanted_group: u16) -> Option<u16> {
    match wanted_group {
        0xdb3c => Some(0xd609),
        0x5589 => Some(0x9125),
        0x134b => Some(0xff2c),
        0x4bb4 => Some(0xe58f),
        0x33c9 => Some(0x1e71),
        0x4702 => Some(0xcdd4),
        _ => None,
    }
}

/// Find a scroll item ID (`kind == 18`) fitting slot `pos`.
fn find_scroll_id(r: &Resources, pos: usize) -> Option<u16> {
    for row in r.item.rows() {
        let id = word(row, 338);
        if row[0x182] == 18 && r.item_fits_slot_and_style(id, pos) {
            return Some(id);
        }
    }
    None
}

#[test]
fn bare_handed_0x3c2e_exact_solver_and_brute_force_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();

    let sam_bare = Book::load(&exe, &t, 16).unwrap();
    let nin_bare = Book::load(&exe, &t, 17).unwrap();
    assert_eq!((sam_bare.token, sam_bare.style), (0x3c2e, 0));
    assert_eq!((nin_bare.token, nin_bare.style), (0x3c2e, 1));
    assert_eq!(sam_bare.count(), 72);
    assert_eq!(nin_bare.count(), 72);

    // Pick a bare-handed hit with impact == 1 (must receive 0.8x blunt channel penalty!)
    let (bare_act, bare_hit) = sam_bare
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.impact == 1 && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .expect("0x3c2e impact==1 contact");
    // Also pick a Samurai bare-handed strong attack (arts_eligible && !arts_history_eligible)
    let (bare_strong_act, bare_strong_hit) = sam_bare
        .actions
        .iter()
        .find_map(|a| {
            (a.arts_eligible && !a.arts_history_eligible)
                .then(|| {
                    a.contacts
                        .iter()
                        .find(|h| h.motion.physical > 0)
                        .map(|h| (a, h))
                })
                .flatten()
        })
        .expect("0x3c2e strong attack with arts_eligible && !arts_history_eligible");

    let eval_bare = |act_ref: &Actor, fam: u8, action, hit, scen: Scenario| -> (u64, f32) {
        let b = Builder::read(&r, &t, act_ref).unwrap();
        let st = usize::from(nioh3_pc30001::combat::action::style(fam).unwrap());
        let o: Outfit = [None; 30];
        let asm = b.select(fam, st as u8).unwrap().assemble(&o, 0).unwrap();
        let vit = asm.vitals(&r, act_ref).unwrap();
        let m = Model {
            r: &r,
            actor: act_ref,
            correction: &correction,
        };
        let d = m
            .contact_with(&asm, vit, action, hit, 0, scen, true)
            .unwrap();
        (d.settle(1.0).unwrap().total(), d.impact)
    };

    // 1. Save-backed unarmed base attack (0x6DF759E5 / 0x2EC1E76C) & blunt impact == 0.8
    let mut actor_hi = default_actor([99; 7]);
    actor_hi.unarmed_level = 190;
    actor_hi.unarmed_upgrade = 30;
    let mut actor_lo = actor_hi.clone();
    actor_lo.unarmed_level = 1;
    actor_lo.unarmed_upgrade = 0;
    let (dmg_hi, imp_hi) = eval_bare(&actor_hi, 16, bare_act, bare_hit, Scenario::default());
    let (dmg_lo, _) = eval_bare(&actor_lo, 16, bare_act, bare_hit, Scenario::default());
    assert!(
        (imp_hi - 0.8).abs() < 1e-6,
        "0x3c2e impact==1 must apply 0.8x blunt channel"
    );
    assert!(
        dmg_hi > dmg_lo,
        "higher unarmed level/upgrade must increase bare-handed damage"
    );

    // 2. 0xB489 boosts 0x3C2E; 0x8C47 / 0xB762 / 0x8A17 give EXACT 0 delta on 0x3C2E; 0xF919 boosts 0x3C2E!
    let mut actor_b489 = actor_hi.clone();
    actor_b489.extra_lines.push((0xb489, 500));
    let mut actor_excluded = actor_hi.clone();
    actor_excluded
        .extra_lines
        .extend_from_slice(&[(0x8c47, 500), (0xb762, 500), (0x8a17, 15)]);
    let mut actor_f919 = actor_hi.clone();
    actor_f919.extra_lines.push((0xf919, 200));
    assert!(eval_bare(&actor_b489, 16, bare_act, bare_hit, Scenario::default()).0 > dmg_hi);
    assert_eq!(
        eval_bare(&actor_excluded, 16, bare_act, bare_hit, Scenario::default()).0,
        dmg_hi,
        "0x8C47, 0xB762, and 0x8A17 must contribute exact 0 on 0x3C2E"
    );
    assert!(eval_bare(&actor_f919, 16, bare_act, bare_hit, Scenario::default()).0 > dmg_hi);

    // 3. Samurai 0x3C2E strong attack gets Arts Prof base + 0x62C5, with 0 history even at stack 10 + 0xFA29
    let mut actor_fa29 = actor_hi.clone();
    actor_fa29.ranks.push([0xfa29, 1, 1]);
    let s_off = eval_bare(
        &actor_fa29,
        16,
        bare_strong_act,
        bare_strong_hit,
        Scenario::default(),
    )
    .0;
    let s_h0 = eval_bare(
        &actor_fa29,
        16,
        bare_strong_act,
        bare_strong_hit,
        Scenario {
            arts_proficiency: true,
            arts_history: 0,
            ..Scenario::default()
        },
    )
    .0;
    let s_h10 = eval_bare(
        &actor_fa29,
        16,
        bare_strong_act,
        bare_strong_hit,
        Scenario {
            arts_proficiency: true,
            arts_history: 10,
            ..Scenario::default()
        },
    )
    .0;
    assert!(
        s_h0 > s_off && s_h0 == s_h10,
        "0x3c2e strong attack: base Arts > 0, history == 0"
    );

    // 4. Exact solver + brute-force parity on BOTH Samurai (16) & Ninja (17) bare-handed,
    //    verifying offhand Grace + `-1` reduction weapon and `0xB489` vs `0x8C47` dominance!
    let builder = Builder::read(&r, &t, &actor_hi).unwrap();
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let b489_alias = find_effect_alias(&r, 0xb489).expect("0xb489 bare-handed damage alias");
    let atk_common_alias = find_effect_alias(&r, 0x8459).expect("0x8459 flat attack alias");
    let fam_alias = find_effect_alias(&r, 0x8a17).expect("0x8a17 familiarity bonus alias");
    let red_alias = find_effect_alias(&r, REDUCTION).unwrap();
    // Pick Tajikarao (or any Grace with a 0xB489 / 0xEB7A damage tier at 6..=7 pieces) so
    // 5 armor pieces give 5pc and adding the offhand weapon (+ Grace + `-1` reduction) unlocks 7pc!
    let (grace_alias, _) = find_grace_effect(&r, &t, 0xb489)
        .or_else(|| find_grace_effect(&r, &t, 0xeb7a))
        .expect("bare-handed or melee damage Grace");

    for (fam, book) in [(16u8, &sam_bare), (17u8, &nin_bare)] {
        let st = usize::from(book.style);
        let base_slot = st * 11;
        let wpn_id = find_item_id(&r, base_slot, 1, None, false).unwrap();
        let armor_ids: [u16; 5] =
            std::array::from_fn(|k| find_item_id(&r, base_slot + 3 + k, 3, None, false).unwrap());
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        // Active slot 0 starts with an armed weapon (solver must vacate attacking hand to EMPTY!)
        push(
            make_record(wpn_id, 190, 30, 5, 99900, 0, &[(melee_alias, 500)]),
            3 << base_slot,
            Some(base_slot),
        );
        // Offhand candidate weapon with Grace + `-1` reduction (legal offhand for bare-handed;
        // lifts 5 armor pieces from 5pc to 7pc to unlock Tajikarao 7pc 0xB489!)
        let offhand_grace = push(
            make_record(
                wpn_id,
                190,
                30,
                5,
                99900,
                0,
                &[(grace_alias, 1), (red_alias, 1)],
            ),
            3 << base_slot,
            None,
        );
        // 5 armor slots with Grace (plus competing head/chest pieces testing 0xB489, 0x8459, inactive 0x8A17)
        push(
            make_record(armor_ids[0], 190, 30, 5, 0, 0, &[(grace_alias, 1)]),
            1 << (base_slot + 3),
            Some(base_slot + 3),
        );
        push(
            make_record(
                armor_ids[0],
                190,
                30,
                5,
                0,
                0,
                &[(grace_alias, 1), (b489_alias, 200)],
            ),
            1 << (base_slot + 3),
            None,
        );
        push(
            make_record(
                armor_ids[1],
                190,
                30,
                5,
                0,
                0,
                &[(grace_alias, 1), (fam_alias, 15)],
            ),
            1 << (base_slot + 4),
            Some(base_slot + 4),
        );
        push(
            make_record(
                armor_ids[1],
                190,
                30,
                5,
                0,
                0,
                &[(melee_alias, 100), (atk_common_alias, 40), (grace_alias, 1)],
            ),
            1 << (base_slot + 4),
            None,
        );
        for (k, &armor_id) in armor_ids.iter().enumerate().skip(2) {
            push(
                make_record(armor_id, 190, 30, 5, 0, 0, &[(grace_alias, 1)]),
                1 << (base_slot + 3 + k),
                Some(base_slot + 3 + k),
            );
        }
        bag.check().unwrap();

        // Reject explicit weapon pin on bare-handed!
        let bad = Engine::bind(
            &builder,
            &bag,
            fam,
            Policy {
                weapon: Some(0),
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor_hi,
                    correction: &correction,
                },
                action: bare_act,
                hit: bare_hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        );
        assert!(matches!(bad, Err(Issue::Eligibility)));

        for keep_worn in [false, true] {
            let engine = Engine::bind(
                &builder,
                &bag,
                fam,
                Policy {
                    load_cap: LoadCap::NoOverload,
                    different_cores: true,
                    keep_worn,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor_hi,
                        correction: &correction,
                    },
                    action: bare_act,
                    hit: bare_hit,
                    prior: 0,
                    scenario: Scenario::default(),
                },
            )
            .unwrap();
            let report = engine.run(Execution::default()).unwrap();
            let pick = report.leads[0].best;
            assert_eq!(pick.key[pick.hand], EMPTY, "attacking hand must be EMPTY");
            if !keep_worn {
                assert_eq!(
                    pick.key[1 - pick.hand],
                    offhand_grace,
                    "bare-handed solver should equip Grace+-1 weapon in offhand"
                );
            }
            brute_force_verify(&engine, &report);
        }
    }
}

#[test]
fn arts_proficiency_history_and_0xfa29_secret_gate_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let sam_book = Book::load(&exe, &t, 0).unwrap();
    let nin_book = Book::load(&exe, &t, 1).unwrap();

    let (ma_act, ma_hit) = sam_book
        .actions
        .iter()
        .find_map(|a| {
            (a.arts_eligible && a.arts_history_eligible)
                .then(|| {
                    a.contacts
                        .iter()
                        .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                        .map(|h| (a, h))
                })
                .flatten()
        })
        .expect("Samurai martial art eligible for arts history");
    let (strong_act, strong_hit) = sam_book
        .actions
        .iter()
        .find_map(|a| {
            (a.arts_eligible && !a.arts_history_eligible)
                .then(|| {
                    a.contacts
                        .iter()
                        .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                        .map(|h| (a, h))
                })
                .flatten()
        })
        .expect("Samurai strong attack ineligible for arts history");
    let (quick_act, quick_hit) = sam_book
        .actions
        .iter()
        .find_map(|a| {
            (!a.arts_eligible)
                .then(|| {
                    a.contacts
                        .iter()
                        .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                        .map(|h| (a, h))
                })
                .flatten()
        })
        .expect("Samurai quick attack");
    let (nin_act, nin_hit) = nin_book
        .actions
        .iter()
        .find_map(|a| {
            (a.arts_eligible && a.arts_history_eligible)
                .then(|| {
                    a.contacts
                        .iter()
                        .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                        .map(|h| (a, h))
                })
                .flatten()
        })
        .expect("Ninja arts-eligible action");

    let actor_no_sec = default_actor([99; 7]);
    let mut actor_sec = actor_no_sec.clone();
    actor_sec.ranks.push([0xfa29, 1, 1]);
    let b_no = Builder::read(&r, &t, &actor_no_sec).unwrap();
    let b_sec = Builder::read(&r, &t, &actor_sec).unwrap();
    let sam_wpn = make_record(
        find_weapon_id(&r, &b_no, 0, 0).unwrap(),
        190,
        30,
        5,
        99900,
        0,
        &[],
    );
    let nin_wpn = make_record(
        find_weapon_id(&r, &b_no, 1, 11).unwrap(),
        190,
        30,
        5,
        99900,
        0,
        &[],
    );

    let eval_h = |b: &Builder<'_>,
                  act_ref: &Actor,
                  fam: u8,
                  wrec: Record,
                  act,
                  hit,
                  on: bool,
                  h: u8|
     -> u64 {
        let st = usize::from(nioh3_pc30001::combat::action::style(fam).unwrap());
        let g = b.item(&wrec).unwrap();
        let mut o: Outfit = [None; 30];
        o[st * 11] = Some(&g);
        let asm = b.select(fam, st as u8).unwrap().assemble(&o, 0).unwrap();
        let vit = asm.vitals(&r, act_ref).unwrap();
        let m = Model {
            r: &r,
            actor: act_ref,
            correction: &correction,
        };
        m.contact_with(
            &asm,
            vit,
            act,
            hit,
            0,
            Scenario {
                arts_proficiency: on,
                arts_history: h,
                ..Scenario::default()
            },
            true,
        )
        .unwrap()
        .settle(1.0)
        .unwrap()
        .total()
    };

    // Without 0xFA29: caps strictly at 5 stacks (+50%)
    let no_0 = eval_h(&b_no, &actor_no_sec, 0, sam_wpn, ma_act, ma_hit, true, 0);
    let no_3 = eval_h(&b_no, &actor_no_sec, 0, sam_wpn, ma_act, ma_hit, true, 3);
    let no_5 = eval_h(&b_no, &actor_no_sec, 0, sam_wpn, ma_act, ma_hit, true, 5);
    let no_8 = eval_h(&b_no, &actor_no_sec, 0, sam_wpn, ma_act, ma_hit, true, 8);
    let no_10 = eval_h(&b_no, &actor_no_sec, 0, sam_wpn, ma_act, ma_hit, true, 10);
    assert!(no_0 < no_3 && no_3 < no_5 && no_5 == no_8 && no_8 == no_10);

    // With 0xFA29: scales strictly up to 10 stacks (+100%)
    let sec_5 = eval_h(&b_sec, &actor_sec, 0, sam_wpn, ma_act, ma_hit, true, 5);
    let sec_8 = eval_h(&b_sec, &actor_sec, 0, sam_wpn, ma_act, ma_hit, true, 8);
    let sec_10 = eval_h(&b_sec, &actor_sec, 0, sam_wpn, ma_act, ma_hit, true, 10);
    assert_eq!(sec_5, no_5);
    assert!(sec_5 < sec_8 && sec_8 < sec_10);

    // Strong attack (!arts_history_eligible): 0 history delta even with 0xFA29
    assert_eq!(
        eval_h(&b_sec, &actor_sec, 0, sam_wpn, strong_act, strong_hit, true, 0),
        eval_h(&b_sec, &actor_sec, 0, sam_wpn, strong_act, strong_hit, true, 10),
    );
    // Quick attack & Ninja: 0 Arts Prof delta
    assert_eq!(
        eval_h(&b_sec, &actor_sec, 0, sam_wpn, quick_act, quick_hit, false, 0),
        eval_h(&b_sec, &actor_sec, 0, sam_wpn, quick_act, quick_hit, true, 10),
    );
    assert_eq!(
        eval_h(&b_sec, &actor_sec, 1, nin_wpn, nin_act, nin_hit, false, 0),
        eval_h(&b_sec, &actor_sec, 1, nin_wpn, nin_act, nin_hit, true, 10),
    );

    // Exact solver + brute force with arts_history = 8 + 0xFA29 + 0x62C5 vs 0xEB7A
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let w_g = b_sec.item(&sam_wpn).unwrap();
    let c0 = b_sec
        .item(&make_record(chest_id, 190, 30, 5, 0, 0, &[]))
        .unwrap();
    let c1 = b_sec
        .item(&make_record(
            chest_id,
            190,
            30,
            5,
            0,
            0,
            &[(melee_alias, 150)],
        ))
        .unwrap();
    bag.entries.push(Entry {
        gear: w_g,
        slots: 3,
    });
    bag.entries.push(Entry {
        gear: c0,
        slots: 1 << 4,
    });
    bag.entries.push(Entry {
        gear: c1,
        slots: 1 << 4,
    });
    bag.active[0] = Some(0);
    bag.active[4] = Some(1);
    bag.check().unwrap();
    let eng = Engine::bind(
        &b_sec,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor_sec,
                correction: &correction,
            },
            action: ma_act,
            hit: ma_hit,
            prior: 0,
            scenario: Scenario {
                arts_proficiency: true,
                arts_history: 8,
                ..Scenario::default()
            },
        },
    )
    .unwrap();
    let rep = eng.run(Execution::default()).unwrap();
    brute_force_verify(&eng, &rep);
}

#[test]
fn general_rear_hit_and_0x83a4_suppression_dominance_and_brute_force() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let sword_book = Book::load(&exe, &t, 0).unwrap();
    let nin_sword_book = Book::load(&exe, &t, 1).unwrap();
    let (sw_act, sw_hit) = sword_book
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .unwrap();
    let (ns_act, ns_hit) = nin_sword_book
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && !h.ignore_style && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .unwrap();

    // 1. Rear multiplier verification: 1.20x (Samurai 0x6AFE) vs 2.60x (Ninja 0x6737), suppressed to 1.0x by 0x83A4
    let mut actor = default_actor([99; 7]);
    let db3c_skill = find_mystic_skill(0xdb3c).expect("Sword 0xDB3C Mystic Art");
    actor.mystic_assignments[0][0] = db3c_skill;
    let b = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &b, 0, 0).unwrap();
    let ns_id = find_weapon_id(&r, &b, 1, 11).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let rear_alias = find_effect_alias(&r, 0x2e35).expect("0x2e35 rear damage alias");
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();

    // Verify Ninja 0x6737 rear multiplier is 2.60x (not attenuated by 0x7717 shield-only 0.65x)
    let ns_g = b
        .item(&make_record(ns_id, 190, 30, 5, 99900, 0, &[]))
        .unwrap();
    let mut o_ns: Outfit = [None; 30];
    o_ns[11] = Some(&ns_g);
    let asm_ns = b.select(1, 1).unwrap().assemble(&o_ns, 0).unwrap();
    let vit_ns = asm_ns.vitals(&r, &actor).unwrap();
    let m = Model {
        r: &r,
        actor: &actor,
        correction: &correction,
    };
    let d_ns_rear = m
        .contact_with(
            &asm_ns,
            vit_ns,
            ns_act,
            ns_hit,
            0,
            Scenario {
                rear_hit: true,
                ..Scenario::default()
            },
            true,
        )
        .unwrap();
    assert!(
        (d_ns_rear.rear - 2.60).abs() < 1e-4,
        "Ninja general rear must be 2.60x, got {}",
        d_ns_rear.rear
    );

    // 2. General rear_hit=true exact solver + brute force:
    //    - Without 0x83A4: 0x2E35 (+30%) + 1.20x rear + 0xDB3C (+20%) beats 0xEB7A (+15%)!
    //    - With 0x83A4 active (on actor): 0x83A4 kills rear (1.0x), 0x2E35, and 0xDB3C -> 0xEB7A MUST beat 0x2E35!
    //    (Variable gear 0x83A4 trade-off is additionally tested in dominance::tests::variable_83a4_89ed_and_bare_8c47_dominance_soundness.)
    for has_83a4 in [false, true] {
        let mut act_run = actor.clone();
        if has_83a4 {
            act_run.extra_lines.push((0x83a4, 120));
        }
        let b_run = Builder::read(&r, &t, &act_run).unwrap();
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = b_run.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        push(make_record(sw_id, 190, 30, 5, 99900, 0, &[]), 3, Some(0));
        push(make_record(head_id, 190, 30, 5, 0, 0, &[]), 1 << 3, Some(3));
        push(
            make_record(chest_id, 190, 30, 5, 0, 0, &[]),
            1 << 4,
            Some(4),
        );
        let c_rear = push(
            make_record(chest_id, 190, 30, 5, 0, 0, &[(rear_alias, 300)]),
            1 << 4,
            None,
        );
        let c_melee = push(
            make_record(chest_id, 190, 30, 5, 0, 0, &[(melee_alias, 150)]),
            1 << 4,
            None,
        );
        bag.check().unwrap();

        let eng = Engine::bind(
            &b_run,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &act_run,
                    correction: &correction,
                },
                action: sw_act,
                hit: sw_hit,
                prior: 0,
                scenario: Scenario {
                    rear_hit: true,
                    ..Scenario::default()
                },
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        let best = rep.leads[0].best;
        if !has_83a4 {
            assert_eq!(
                best.key[4], c_rear,
                "Without 0x83A4, 0x2E35 (+30%) must beat 0xEB7A (+15%)"
            );
        } else {
            assert_eq!(
                best.key[4], c_melee,
                "With 0x83A4 active, 0xEB7A must beat suppressed 0x2E35"
            );
        }
        brute_force_verify(&eng, &rep);
    }
}

#[test]
fn mystic_arts_and_dynamic_mystic_dyad_solver_brute_force() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let books = Book::all(&exe, &t).unwrap();

    // 1. Verify all 5 combat-damage Mystic Arts (6 group triggers) fire ONLY on matching contacts!
    struct MysticCase {
        fam: u8,
        grp: u16,
        want_rear: bool,
        want_pierce: Option<bool>,
        want_second: Option<bool>,
    }
    let checks = [
        MysticCase {
            fam: 0,
            grp: 0xdb3c,
            want_rear: true,
            want_pierce: None,
            want_second: None,
        },
        MysticCase {
            fam: 1,
            grp: 0x5589,
            want_rear: true,
            want_pierce: None,
            want_second: None,
        },
        MysticCase {
            fam: 4,
            grp: 0x134b,
            want_rear: false,
            want_pierce: Some(true),
            want_second: None,
        },
        MysticCase {
            fam: 6,
            grp: 0x4bb4,
            want_rear: false,
            want_pierce: None,
            want_second: Some(true),
        },
        MysticCase {
            fam: 6,
            grp: 0x33c9,
            want_rear: false,
            want_pierce: None,
            want_second: Some(false),
        },
        MysticCase {
            fam: 15,
            grp: 0x4702,
            want_rear: false,
            want_pierce: None,
            want_second: Some(false),
        },
    ];
    for MysticCase {
        fam,
        grp,
        want_rear,
        want_pierce,
        want_second,
    } in checks
    {
        let skill = find_mystic_skill(grp).expect("mystic skill");
        let book = &books[usize::from(fam)];
        let (act, hit) = book
            .actions
            .iter()
            .find_map(|a| {
                a.contacts
                    .iter()
                    .find(|h| {
                        !h.uses_unarmed
                            && h.motion.physical > 0
                            && want_pierce.is_none_or(|p| h.pierce == p)
                            && want_second.is_none_or(|s| h.second == s)
                    })
                    .map(|h| (a, h))
            })
            .expect("matching contact for mystic art");
        let base_actor = default_actor([99; 7]);
        let mut mystic_actor = base_actor.clone();
        mystic_actor.mystic_assignments[usize::from(fam)][0] = skill;
        let b0 = Builder::read(&r, &t, &base_actor).unwrap();
        let b1 = Builder::read(&r, &t, &mystic_actor).unwrap();
        let st = usize::from(book.style);
        let wid = find_weapon_id(&r, &b0, fam, st * 11).unwrap();
        let wrec = make_record(wid, 190, 30, 5, 99900, 0, &[]);
        let eval_m = |b: &Builder<'_>, act_ref: &Actor, sc: Scenario| -> u64 {
            let g = b.item(&wrec).unwrap();
            let mut o: Outfit = [None; 30];
            o[st * 11] = Some(&g);
            let asm = b.select(fam, st as u8).unwrap().assemble(&o, 0).unwrap();
            let vit = asm.vitals(&r, act_ref).unwrap();
            Model {
                r: &r,
                actor: act_ref,
                correction: &correction,
            }
            .contact_with(&asm, vit, act, hit, 0, sc, true)
            .unwrap()
            .settle(1.0)
            .unwrap()
            .total()
        };
        let sc = Scenario {
            rear_hit: want_rear,
            ..Scenario::default()
        };
        let d0 = eval_m(&b0, &base_actor, sc);
        let d1 = eval_m(&b1, &mystic_actor, sc);
        assert!(
            d1 > d0,
            "Mystic Art {grp:#x} on fam {fam} must boost damage: {d0} -> {d1}"
        );
        if want_rear {
            // Must NOT fire when rear_hit == false!
            let sc_front = Scenario {
                rear_hit: false,
                ..Scenario::default()
            };
            assert_eq!(
                eval_m(&b0, &base_actor, sc_front),
                eval_m(&b1, &mystic_actor, sc_front)
            );
        }
    }

    // 2. Dynamic Mystic Dyad Solver Verification:
    //    Actor has Sword secondary Mystic Art = 0xDB3C (+20% rear), primary = 0.
    //    Scroll A has +10% 0xEB7A (no Dyad); Scroll B has Sword Mystic Dyad (0xE16D).
    //    - With rear_hit = true: solver MUST choose Scroll B (unlocking +20% 0xDB3C)!
    //    - With rear_hit = false: solver MUST choose Scroll A (+10% 0xEB7A)!
    let db3c_skill = find_mystic_skill(0xdb3c).unwrap();
    let dyad_alias = find_effect_alias(&r, 0xe16d)
        .or_else(|| find_effect_alias(&r, 0xf0e7))
        .or_else(|| find_effect_alias(&r, 0xafd5))
        .expect("Mystic Dyad effect alias");
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let mut dyad_actor = default_actor([99; 7]);
    dyad_actor.mystic_assignments[0][1] = db3c_skill;
    let b = Builder::read(&r, &t, &dyad_actor).unwrap();
    let sw_id = find_weapon_id(&r, &b, 0, 0).unwrap();
    let scroll_id = find_scroll_id(&r, 10).expect("Samurai scroll item id");
    let (sw_act, sw_hit) = books[0]
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = b.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(make_record(sw_id, 190, 30, 5, 99900, 0, &[]), 3, Some(0));
    push(
        make_record(scroll_id, 190, 0, 5, 0, 0, &[]),
        1 << 10,
        Some(10),
    );
    let sc_melee = push(
        make_record(scroll_id, 190, 0, 5, 0, 0, &[(melee_alias, 100)]),
        1 << 10,
        None,
    );
    let sc_dyad = push(
        make_record(scroll_id, 190, 0, 5, 0, 0, &[(dyad_alias, 1)]),
        1 << 10,
        None,
    );
    bag.check().unwrap();

    for rear_hit in [true, false] {
        let eng = Engine::bind(
            &b,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &dyad_actor,
                    correction: &correction,
                },
                action: sw_act,
                hit: sw_hit,
                prior: 0,
                scenario: Scenario {
                    rear_hit,
                    ..Scenario::default()
                },
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        let want = if rear_hit { sc_dyad } else { sc_melee };
        assert_eq!(
            rep.leads[0].best.key[10], want,
            "rear_hit={rear_hit}: expected scroll {want}, got {}",
            rep.leads[0].best.key[10]
        );
        brute_force_verify(&eng, &rep);
    }
}

#[test]
fn afflicted_0x89ed_and_extra_positive_0xf2ca_exact_brute_force() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let (act, hit) = book
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .unwrap();

    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let scorch_alias = find_effect_alias(&r, 0x35e2).expect("0x35e2 scorched enemy alias");

    // 1. Kuroda Clan 0xF2CA scales strictly with extra_positive (0 < 4 < 10)
    //    AND 0x89ED (Melee Damage vs. Afflicted Enemy) activates iff ailments.any()!
    let mut kuroda_actor = default_actor([99; 7]);
    kuroda_actor.style_lines[0].push((0xf2ca, 10));
    let mut aff_actor = kuroda_actor.clone();
    aff_actor.extra_lines.push((0x89ed, 250));
    let bk = Builder::read(&r, &t, &kuroda_actor).unwrap();
    let ba = Builder::read(&r, &t, &aff_actor).unwrap();
    let wid = find_weapon_id(&r, &bk, 0, 0).unwrap();
    let wrec = make_record(wid, 190, 30, 5, 99900, 0, &[]);
    let eval_k = |b_ref: &Builder<'_>, act_ref: &Actor, ep: u8, ail: Ailments| -> u64 {
        let wg = b_ref.item(&wrec).unwrap();
        let mut o: Outfit = [None; 30];
        o[0] = Some(&wg);
        let asm = b_ref.select(0, 0).unwrap().assemble(&o, 0).unwrap();
        let vit = asm.vitals(&r, act_ref).unwrap();
        let sc = Scenario {
            extra_positive: ep,
            ailments: ail,
            ..Scenario::default()
        };
        let (st, pos) = status_multiplier(&r, &asm.groups, 0, sc).unwrap();
        Model {
            r: &r,
            actor: act_ref,
            correction: &correction,
        }
        .contact_with(&asm, vit, act, hit, pos, sc, true)
        .unwrap()
        .settle(st)
        .unwrap()
        .total()
    };
    let d0 = eval_k(&bk, &kuroda_actor, 0, Ailments::default());
    let d4 = eval_k(&bk, &kuroda_actor, 4, Ailments::default());
    let d10 = eval_k(&bk, &kuroda_actor, 10, Ailments::default());
    assert!(
        d0 < d4 && d4 < d10,
        "0xF2CA must scale with extra_positive: {d0} < {d4} < {d10}"
    );
    // 0x89ED exact 0 with no ailments; strictly positive for every individual ailment!
    assert_eq!(eval_k(&ba, &aff_actor, 0, Ailments::default()), d0);
    for ail in [
        Ailments {
            scorched: true,
            ..Default::default()
        },
        Ailments {
            saturated: true,
            ..Default::default()
        },
        Ailments {
            electrified: true,
            ..Default::default()
        },
        Ailments {
            blustered: true,
            ..Default::default()
        },
    ] {
        assert!(
            eval_k(&ba, &aff_actor, 0, ail) > eval_k(&bk, &kuroda_actor, 0, ail),
            "0x89ED must activate for {ail:?}"
        );
    }

    // 2. Exact solver + brute force with Kuroda 0xF2CA + extra_positive=6 + 0x89ED + scorched vs melee!
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = ba.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(wrec, 3, Some(0));
    push(
        make_record(chest_id, 190, 30, 5, 0, 0, &[]),
        1 << 4,
        Some(4),
    );
    let c_aff = push(
        make_record(chest_id, 190, 30, 5, 0, 0, &[(scorch_alias, 250)]),
        1 << 4,
        None,
    );
    let c_mel = push(
        make_record(chest_id, 190, 30, 5, 0, 0, &[(melee_alias, 100)]),
        1 << 4,
        None,
    );
    bag.check().unwrap();

    for scorched in [false, true] {
        let sc = Scenario {
            ailments: Ailments {
                scorched,
                ..Ailments::default()
            },
            extra_positive: 6,
            ..Scenario::default()
        };
        let eng = Engine::bind(
            &ba,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &aff_actor,
                    correction: &correction,
                },
                action: act,
                hit,
                prior: 0,
                scenario: sc,
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        let want = if scorched { c_aff } else { c_mel };
        assert_eq!(
            rep.leads[0].best.key[4], want,
            "scorched={scorched}: expected {want}"
        );
        brute_force_verify(&eng, &rep);
    }
}

/// Astra counterexample regression & native parity test:
/// Ninja Pure Bare-Handed (`family=17`, `0x3C2E`) when the opposite Samurai page activates
/// 5pc Pacifier of the Realm (`0x725A` -> `0xCB4B`, either 5 pieces or 4 pieces + `-1` reduction).
/// Native PC 3.1.1.0 `0x317030` runs a second `0x314F80` weapon pass without repeating `0xA40FA0`,
/// wiping active-page Scroll `flat[0]` for BOTH armed and empty bare-handed slots while preserving
/// later Guardian Spirit and Yang Soul Core `flat[0]` additions.
#[test]
fn ninja_bare_handed_repeated_cross_style_scroll_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let nin_bare = Book::load(&exe, &t, 17).unwrap();
    let (bare_act, bare_hit) = nin_bare
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                .map(|h| (a, h))
        })
        .expect("ninja bare-handed physical contact");

    let actor = default_actor([100, 25, 50, 200, 130, 25, 82]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let peace_armor: [u16; 5] = [0xa564, 0x1d85, 0x4937, 0xcefc, 0xf0bf];
    let sam_acc_id = find_item_id(&r, 8, 3, None, false).unwrap_or(0x2b98);
    let scroll_id = find_scroll_id(&r, 11 + 10).expect("Ninja scroll id");
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let red_alias = find_effect_alias(&r, REDUCTION).unwrap();

    // Test all three cross-style regimes:
    // (4, false): non-repeated -> Scroll flat[0] MUST count!
    // (5, false): repeated -> Scroll flat[0] MUST be wiped (0), Yang Core flat[0] MUST survive!
    // (4, true):  repeated via `-1` reduction -> Scroll flat[0] MUST be wiped (0), Yang Core flat[0] MUST survive!
    for (peace_count, with_reduction, expect_repeated) in
        [(4usize, false, false), (5, false, true), (4, true, true)]
    {
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        // Opposite Samurai page (slots 3..=7 + optional slot 8 `-1` accessory)
        for (k, &aid) in peace_armor.iter().take(peace_count).enumerate() {
            push(
                make_record(aid, 200, 30, 5, 0, 0, &[(0x725a, 0)]),
                1 << (3 + k),
                Some(3 + k),
            );
        }
        if with_reduction {
            push(
                make_record(sam_acc_id, 200, 30, 5, 0, 0, &[(red_alias, 1)]),
                1 << 8,
                Some(8),
            );
        }
        // Ninja Scroll candidates (slot 11 + 10 = 21):
        // sc_low:  lv 100 R4 (lower flat[0]), +10% 0xEB7A
        // sc_high: lv 200 R5 (higher flat[0]), +10% 0xEB7A
        // sc_weak: lv 200 R5 (higher flat[0]), +5%  0xEB7A
        let sc_low = push(
            make_record(scroll_id, 100, 0, 4, 0, 0, &[(melee_alias, 100)]),
            1 << (11 + 10),
            Some(11 + 10),
        );
        let sc_high = push(
            make_record(scroll_id, 200, 0, 5, 0, 0, &[(melee_alias, 100)]),
            1 << (11 + 10),
            None,
        );
        let _sc_weak = push(
            make_record(scroll_id, 200, 0, 5, 0, 0, &[(melee_alias, 50)]),
            1 << (11 + 10),
            None,
        );
        // Yang Soul Core candidates (slots 22, 23): low vs high flat[0] (MUST survive repeated!)
        let core_low = push(
            make_record(0x3da6, 100, 0, 3, 0, 0, &[]),
            (1 << 22) | (1 << 23),
            Some(22),
        );
        let core_high = push(
            make_record(0x3da6, 200, 30, 5, 0, 0, &[]),
            (1 << 22) | (1 << 23),
            None,
        );
        drop(push);
        assert!(
            bag.entries[usize::from(sc_high)].gear.flat[0]
                > bag.entries[usize::from(sc_low)].gear.flat[0],
            "lv200 R5 scroll must have strictly higher flat[0] than lv100 R4 scroll"
        );
        assert!(
            bag.entries[usize::from(core_high)].gear.flat[0]
                > bag.entries[usize::from(core_low)].gear.flat[0]
        );
        bag.check().unwrap();

        let eng = Engine::bind(
            &builder,
            &bag,
            17,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: bare_act,
                hit: bare_hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();

        let mut p_low = eng.domain.base;
        p_low[10] = sc_low;
        p_low[11] = core_low;
        let mut p_high = eng.domain.base;
        p_high[10] = sc_high;
        p_high[11] = core_low;
        let mut p_core_hi = eng.domain.base;
        p_core_hi[10] = sc_low;
        p_core_hi[11] = core_high;

        let ev_low = eng.evaluate(p_low, None).unwrap();
        let ev_high = eng.evaluate(p_high, None).unwrap();
        let ev_core_hi = eng.evaluate(p_core_hi, None).unwrap();
        assert_eq!(ev_low.assembly.repeated, expect_repeated);
        assert!(
            ev_core_hi.assembly.attack > ev_low.assembly.attack,
            "Yang Core flat[0] must survive both repeated=false and repeated=true"
        );
        if expect_repeated {
            assert_eq!(
                ev_low.assembly.attack, ev_high.assembly.attack,
                "Under repeated=true (peace={peace_count}, red={with_reduction}), scroll flat[0] MUST be wiped"
            );
        } else {
            assert!(
                ev_high.assembly.attack > ev_low.assembly.attack,
                "Under repeated=false, higher scroll flat[0] MUST increase bare-handed attack"
            );
        }

        let rep = eng.run(Execution::default()).unwrap();
        brute_force_verify(&eng, &rep);
        if expect_repeated {
            assert_eq!(
                rep.leads[0].best.key[10], sc_low,
                "Under repeated=true, equal-damage baseline scroll wins tie on fewer changes"
            );
        } else {
            assert_eq!(
                rep.leads[0].best.key[10], sc_high,
                "Under repeated=false, higher flat[0] scroll must win"
            );
        }
    }
}

/// AUDIT.md F2 end-to-end solver regression:
/// 1. Present-zero coating (`0x3503` raw `0`) vs absent coating on an inherited non-fixed
///    untyped elemental hit (`0` vs `1` via elemental minimum) MUST NOT be merged in
///    projection or dominance; exact solver finds the `+1` optimum.
/// 2. Reverse F2 on an intrinsic-element hit: absent coating defaults to `imbue = 100`
///    while present-zero coating overrides to `imbue = 0`; exact solver keeps absent.
#[test]
fn astra_audit_f2_present_zero_coating_vs_absent_exact_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let fire_coat_alias = find_effect_alias(&r, 0x3503).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(make_record(sw_id, 200, 30, 5, 99900, 0, &[]), 3, Some(0));
    let c_base = push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
    // Two non-baseline same-cost chest items so dominance directly compares them:
    let c_absent = push(make_record(chest_id, 200, 1, 5, 0, 0, &[]), 1 << 4, None);
    let c_zero = push(
        make_record(chest_id, 200, 1, 5, 0, 0, &[(fire_coat_alias, 0)]),
        1 << 4,
        None,
    );
    drop(push);
    bag.check().unwrap();

    // Case 1: Untyped inherited elemental hit (absent -> 0, present-zero -> 1).
    let hit_untyped = Contact {
        ordinal: 0,
        reference: 0,
        motion: Motion {
            physical: 20,
            element: 12,
        },
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: None,
        fixed_only: false,
        second: false,
        pierce: false,
    };
    let act_untyped = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit_untyped.clone()],
    };
    let eng1 = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: &act_untyped,
            hit: &hit_untyped,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let mut p_abs = eng1.domain.base;
    p_abs[4] = c_absent;
    let mut p_zero = eng1.domain.base;
    p_zero[4] = c_zero;
    let d_abs = eng1.evaluate(p_abs, None).unwrap().line.six;
    let d_zero = eng1.evaluate(p_zero, None).unwrap().line.six;
    assert_eq!(
        d_zero,
        d_abs + 1,
        "F2 witness: present-zero coating must settle +1 elemental minimum over absent"
    );
    let rep1 = eng1.run(Execution::default()).unwrap();
    brute_force_verify(&eng1, &rep1);
    assert_eq!(rep1.leads[0].best.key[4], c_zero);

    // Case 2: Intrinsic Fire inherited hit (absent -> default imbue 100, present-zero -> imbue 0).
    let hit_intr = Contact {
        element: Some(Element::Fire),
        ..hit_untyped
    };
    let act_intr = Action {
        contacts: vec![hit_intr.clone()],
        ..act_untyped
    };
    let eng2 = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: &act_intr,
            hit: &hit_intr,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let d2_abs = eng2.evaluate(p_abs, None).unwrap().line.six;
    let d2_zero = eng2.evaluate(p_zero, None).unwrap().line.six;
    assert!(
        d2_abs > d2_zero,
        "F2 reverse witness: intrinsic element absent (imbue=100, {d2_abs}) must beat present-zero (imbue=0, {d2_zero})"
    );
    let rep2 = eng2.run(Execution::default()).unwrap();
    brute_force_verify(&eng2, &rep2);
    assert_eq!(rep2.leads[0].best.key[4], c_base);
}

/// AUDIT.md F3 end-to-end solver regression:
/// Uncoated held weapon carrying fixed `0x7000` (+20%) and `0xBF4A` (+15%) elemental affinities
/// plus a variable Fire coating `0x3503` (100) on chest. Variable coating activates the fixed
/// affinities; Packet upper bound MUST enclose fixed+variable affinities without under-bounding.
#[test]
fn astra_audit_f3_variable_coating_activates_fixed_affinity_bound_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let elem_all_alias = find_effect_alias(&r, 0x7000).unwrap();
    let fire_dmg_alias = find_effect_alias(&r, 0xbf4a).unwrap();
    let fire_coat_alias = find_effect_alias(&r, 0x3503).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    // Uncoated held weapon with fixed +20% Elemental Damage (0x7000) & +15% Fire Damage (0xBF4A)
    push(
        make_record(
            sw_id,
            200,
            30,
            5,
            99900,
            0,
            &[(elem_all_alias, 200), (fire_dmg_alias, 150)],
        ),
        3,
        Some(0),
    );
    let _c_uncoated = push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
    let c_fire = push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(fire_coat_alias, 100)]),
        1 << 4,
        None,
    );
    drop(push);
    bag.check().unwrap();

    let hit = Contact {
        ordinal: 0,
        reference: 0,
        motion: Motion {
            physical: 20,
            element: 12,
        },
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: None,
        fixed_only: false,
        second: false,
        pierce: false,
    };
    let act = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit.clone()],
    };
    let eng = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: &act,
            hit: &hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let rep = eng.run(Execution::default()).unwrap();
    brute_force_verify(&eng, &rep);
    assert_eq!(rep.leads[0].best.key[4], c_fire);
}

/// AUDIT.md F4 end-to-end solver regression:
/// Construct an exact non-monotonic imbue witness (`imbue_lo` settles strictly higher than
/// `imbue_lo + 1` due to `remaining < 1.0` cutoff in `Correction::correct`, mirroring
/// `witness.mjs` 439 -> 108 vs 440 -> 107). Set baseline at the higher imbue (`CHANGE=0`)
/// so a naive `max_imbue` upper bound would prune the subtree and miss the global optimum!
#[test]
fn astra_audit_f4_non_monotone_imbue_solver_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let fire_coat_alias = find_effect_alias(&r, 0x3503).unwrap();

    // Probe weapon's exact attack power, set defense = attack - 11, and find an exact
    // adjacent imbue pair (lo, lo + 1) where settled(lo) > settled(lo + 1) on motion_elem = 1!
    let w_rec = make_record(sw_id, 200, 30, 5, 99900, 0, &[]);
    let w_gear = builder.item(&w_rec).unwrap();
    let fam = builder.select(0, 0).unwrap();
    let mut probe_outfit: Outfit<'_> = [None; 30];
    probe_outfit[0] = Some(&w_gear);
    let base_atk = fam.assemble(&probe_outfit, 0).unwrap().attack;
    let defense = base_atk.saturating_sub(11);
    let motion = Motion {
        physical: 0,
        element: 1,
    };
    let (imbue_lo, imbue_hi) = (10u32..1000)
        .find_map(|im| {
            let a = correction
                .direct_at(motion, base_atk, im, defense)
                .unwrap()
                .element as u32;
            let b = correction
                .direct_at(motion, base_atk, im + 1, defense)
                .unwrap()
                .element as u32;
            (a > b).then_some((im, im + 1))
        })
        .expect("F4 adjacent non-monotone imbue pair at gap=11");

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(w_rec, 3, Some(0));
    push(make_record(head_id, 200, 0, 5, 0, 0, &[]), 1 << 3, Some(3));
    // Baseline chest has the HIGHER imbue (strictly LOWER settled damage!) at CHANGE=0
    let c_hi = push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(fire_coat_alias, imbue_hi)]),
        1 << 4,
        Some(4),
    );
    // Candidate chest has the LOWER imbue (strictly HIGHER settled damage!) at CHANGE=1
    let c_lo = push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(fire_coat_alias, imbue_lo)]),
        1 << 4,
        None,
    );
    // Also add an uncoated chest so whole_hull sees absent + lo + hi simultaneously
    push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, None);
    drop(push);
    bag.check().unwrap();

    let hit = Contact {
        ordinal: 0,
        reference: 0,
        motion,
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: None,
        fixed_only: false,
        second: false,
        pierce: false,
    };
    let act = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit.clone()],
    };
    let eng = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: &act,
            hit: &hit,
            prior: 0,
            scenario: Scenario {
                defense,
                ..Scenario::default()
            },
        },
    )
    .unwrap();
    let mut p_hi = eng.domain.base;
    p_hi[4] = c_hi;
    let mut p_lo = eng.domain.base;
    p_lo[4] = c_lo;
    let d_hi = eng.evaluate(p_hi, None).unwrap().line.six;
    let d_lo = eng.evaluate(p_lo, None).unwrap().line.six;
    assert!(
        d_lo > d_hi,
        "F4 witness: imbue {imbue_lo} ({d_lo}) must strictly exceed imbue {imbue_hi} ({d_hi})"
    );
    let rep = eng.run(Execution::default()).unwrap();
    brute_force_verify(&eng, &rep);
    assert_eq!(
        rep.leads[0].best.key[4], c_lo,
        "Exact solver must find non-monotone lower-imbue optimum {imbue_lo} instead of pruning at {imbue_hi}"
    );
}

/// AUDIT.md Section 3 & 4 regression:
/// 1. `fixed_only = true` with an intrinsic element (`hit.element = Some(Fire)`) still inherits
///    a variable coating's imbue (`contact.rs:634`); Packet bound MUST enclose imbue > 100.
/// 2. Pre-penalty `U_max` with active `0xB556` (`down < 1.0`) and multiple variable linear axes.
#[test]
fn astra_audit_fixed_only_intrinsic_and_pre_penalty_parity() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let mut actor = default_actor([99; 7]);
    // Inject fixed 50% elemental resistance penalty (0xB556 -> down = 0.50 < 1.0) so
    // pre-penalty `U_max` strictly exceeds post-product `up * down`!
    actor.extra_lines.push((0xb556, 500));
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let fire_coat_alias = find_effect_alias(&r, 0x3503).unwrap();
    let high_alias = find_effect_alias(&r, 0x16c8).unwrap();
    let close_alias = find_effect_alias(&r, 0xeb7a).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(make_record(sw_id, 200, 30, 5, 99900, 0, &[]), 3, Some(0));
    push(
        make_record(head_id, 200, 0, 5, 0, 0, &[(high_alias, 50)]),
        1 << 3,
        Some(3),
    );
    push(
        make_record(head_id, 200, 0, 5, 0, 0, &[(close_alias, 80)]),
        1 << 3,
        None,
    );
    push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
    let c_big_imbue = push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(fire_coat_alias, 300)]),
        1 << 4,
        None,
    );
    drop(push);
    bag.check().unwrap();

    let hit = Contact {
        ordinal: 0,
        reference: 0,
        motion: Motion {
            physical: 20,
            element: 12,
        },
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: Some(Element::Fire),
        fixed_only: true,
        second: false,
        pierce: false,
    };
    let act = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit.clone()],
    };
    let eng = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: &act,
            hit: &hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let rep = eng.run(Execution::default()).unwrap();
    brute_force_verify(&eng, &rep);
    assert_eq!(
        rep.leads[0].best.key[4], c_big_imbue,
        "fixed_only intrinsic element inherits variable imbue=300 over default 100"
    );
}

/// Find distinct Yang Soul Core item IDs from `Resources::item` (`kind == 4` or fitting slot 22).
fn find_core_ids(r: &Resources, builder: &Builder<'_>, need: usize) -> Vec<u16> {
    let mut out = Vec::new();
    for row in r.item.rows() {
        let id = word(row, 338);
        if !r.item_fits_slot_and_style(id, 22) {
            continue;
        }
        let rec = make_record(id, 200, 30, 5, 0, 0, &[]);
        if builder.item(&rec).is_ok() {
            out.push(id);
            if out.len() >= need {
                break;
            }
        }
    }
    out
}

/// Adversarial brute-force differential verification for suffix-closed curve folding
/// (`dominance.rs::FoldCurve` & `CompiledRules::seen` / `yang()`):
/// 1. Disjoint Yang-only `BY_ATTRIBUTE` curves (`0x0A12`, `0x20A1`, `0x48CA`) folded into
///    `eff_lin_micro` with linear `0xEB7A` and sub-margin binary32 tie-break pairs.
/// 2. Overlapping gear+Yang `BY_ATTRIBUTE` curve (`0x6F80`) where rank stacking (`max+count-1`)
///    is non-linear and MUST stay unfolded inside `yang()` so gear+Yang synergy wins.
#[test]
fn adversarial_suffix_closed_curve_folding_disjoint_vs_overlapping() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    // Asymmetric attributes so each BY_ATTRIBUTE curve has a distinct exact f32 value!
    let actor = default_actor([40, 120, 80, 50, 99, 60, 70]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let (act, hit) = book
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0 && h.element.is_none())
                .map(|h| (a, h))
        })
        .unwrap();

    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let cores = find_core_ids(&r, &builder, 8);
    assert!(cores.len() >= 6, "need at least 6 distinct Soul Core IDs");

    let k_0a12 = find_effect_alias(&r, 0x0a12).unwrap();
    let k_20a1 = find_effect_alias(&r, 0x20a1).unwrap();
    let k_48ca = find_effect_alias(&r, 0x48ca).unwrap();
    let k_6f80 = find_effect_alias(&r, 0x6f80).unwrap();
    let k_eb7a = find_effect_alias(&r, 0xeb7a).unwrap();
    let k_87d8 = find_effect_alias(&r, 0x87d8).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(make_record(sw_id, 200, 30, 5, 99900, 0, &[]), 3, Some(0));
    // Gear slot 3: carries overlapping 0x6F80 vs pure linear 0xEB7A
    push(make_record(head_id, 200, 0, 5, 0, 0, &[]), 1 << 3, Some(3));
    push(
        make_record(head_id, 200, 0, 5, 0, 0, &[(k_6f80, 6)]),
        1 << 3,
        None,
    );
    push(
        make_record(head_id, 200, 0, 5, 0, 0, &[(k_eb7a, 95)]),
        1 << 3,
        None,
    );
    // Gear slot 4: carries gear-only 0x87D8 + 0xEB7A near sub-margin tie
    push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
    push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(k_87d8, 100)]),
        1 << 4,
        None,
    );
    push(
        make_record(chest_id, 200, 0, 5, 0, 0, &[(k_eb7a, 100)]),
        1 << 4,
        None,
    );
    // 6 distinct Yang cores covering disjoint Yang-only curves (0x0A12, 0x20A1, 0x48CA),
    // shared gear+Yang curve (0x6F80), linear 0xEB7A, and varying flat attack levels.
    push(
        make_record(cores[0], 120, 0, 3, 0, 0, &[]),
        (1 << 22) | (1 << 23),
        Some(22),
    );
    push(
        make_record(cores[1], 120, 0, 3, 0, 0, &[]),
        (1 << 22) | (1 << 23),
        Some(23),
    );
    push(
        make_record(cores[2], 200, 20, 5, 0, 0, &[(k_0a12, 6), (k_eb7a, 30)]),
        (1 << 22) | (1 << 23),
        None,
    );
    push(
        make_record(cores[3], 200, 20, 5, 0, 0, &[(k_20a1, 6), (k_eb7a, 31)]),
        (1 << 22) | (1 << 23),
        None,
    );
    push(
        make_record(cores[4], 200, 20, 5, 0, 0, &[(k_48ca, 6), (k_eb7a, 45)]),
        (1 << 22) | (1 << 23),
        None,
    );
    push(
        make_record(cores[5], 200, 25, 5, 0, 0, &[(k_6f80, 6)]),
        (1 << 22) | (1 << 23),
        None,
    );
    drop(push);
    bag.check().unwrap();

    let eng = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: act,
            hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    let rep = eng.run(Execution::default()).unwrap();
    brute_force_verify(&eng, &rep);
}

/// Adversarial brute-force differential verification for dead child-field projection
/// (`dominance.rs::ChildDep`):
/// Tests both cases where `0xD903` (parent of `0x0526` & `0x0F5D`) and `0xA61B` (parent of
/// `0x3B0E`) appear on an early slot OR on a late slot (scroll/accessory), ensuring:
/// - Child fields stay live whenever any parent is present OR reachable in the suffix;
/// - Child fields safely project to 0 only when all parents are absent in fixed, prefix, and suffix.
#[test]
fn adversarial_dead_child_field_projection_active_vs_inactive_parent() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let (act, hit) = book
        .actions
        .iter()
        .find_map(|a| {
            a.contacts
                .iter()
                .find(|h| !h.uses_unarmed && h.motion.physical > 0 && h.element.is_none())
                .map(|h| (a, h))
        })
        .unwrap();

    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let hands_id = find_item_id(&r, 5, 3, None, false).unwrap();
    let scroll_id = r
        .item
        .rows()
        .iter()
        .find_map(|row| {
            let id = word(row, 338);
            r.item_fits_slot_and_style(id, 10).then_some(id)
        })
        .unwrap();

    let k_d903 = find_effect_alias(&r, 0xd903).unwrap();
    let k_0526 = find_effect_alias(&r, 0x0526).unwrap();
    let k_0f5d = find_effect_alias(&r, 0x0f5d).unwrap();
    let k_a61b = find_effect_alias(&r, 0xa61b).unwrap();
    let k_3b0e = find_effect_alias(&r, 0x3b0e).unwrap();
    let k_eb7a = find_effect_alias(&r, 0xeb7a).unwrap();

    // Test both parent-on-early-slot (head) and parent-on-late-slot (scroll)!
    for parent_on_scroll in [false, true] {
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        push(make_record(sw_id, 200, 30, 5, 99900, 0, &[]), 3, Some(0));
        push(make_record(head_id, 200, 0, 5, 0, 0, &[]), 1 << 3, Some(3));
        if !parent_on_scroll {
            push(
                make_record(head_id, 200, 0, 5, 0, 0, &[(k_d903, 12)]),
                1 << 3,
                None,
            );
            push(
                make_record(head_id, 200, 0, 5, 0, 0, &[(k_eb7a, 40)]),
                1 << 3,
                None,
            );
        } else {
            push(
                make_record(head_id, 200, 0, 5, 0, 0, &[(k_0526, 400), (k_0f5d, 400)]),
                1 << 3,
                None,
            );
            push(
                make_record(head_id, 200, 0, 5, 0, 0, &[(k_eb7a, 10)]),
                1 << 3,
                None,
            );
        }
        // Chest & hands carry competing child fields (0x0526/0x0F5D/0x3B0E) vs pure melee 0xEB7A
        push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
        push(
            make_record(chest_id, 200, 0, 5, 0, 0, &[(k_0526, 500), (k_0f5d, 500)]),
            1 << 4,
            None,
        );
        push(
            make_record(chest_id, 200, 0, 5, 0, 0, &[(k_eb7a, 35)]),
            1 << 4,
            None,
        );
        push(make_record(hands_id, 200, 0, 5, 0, 0, &[]), 1 << 5, Some(5));
        push(
            make_record(hands_id, 200, 0, 5, 0, 0, &[(k_3b0e, 500)]),
            1 << 5,
            None,
        );
        push(
            make_record(hands_id, 200, 0, 5, 0, 0, &[(k_eb7a, 20)]),
            1 << 5,
            None,
        );
        // Scroll slot 10
        push(
            make_record(scroll_id, 200, 0, 5, 0, 0, &[]),
            1 << 10,
            Some(10),
        );
        if parent_on_scroll {
            push(
                make_record(scroll_id, 200, 0, 5, 0, 0, &[(k_d903, 18), (k_a61b, 14)]),
                1 << 10,
                None,
            );
        } else {
            push(
                make_record(scroll_id, 200, 0, 5, 0, 0, &[(k_a61b, 12)]),
                1 << 10,
                None,
            );
        }
        drop(push);
        bag.check().unwrap();

        let eng = Engine::bind(
            &builder,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: act,
                hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        brute_force_verify(&eng, &rep);
    }
}

/// Adversarial brute-force differential verification for `elem_sum` merging, dead elemental
/// axis elimination, and `0xDF3F` physical-only channel isolation:
/// 1. Uncoated weapon (`fixed_contact_elem == Some(None)`): dead elemental keys `{0x7000,
///    0xFE30, 0xBF4A, 0xB628}` never distort dominance and `0xDF3F` safely folds into `both`.
/// 2. Fixed Lightning-coated weapon (`fixed_contact_elem == Some(Some(2))`): `{0x7000, 0xFE30,
///    0x5B9D, 0xB628}` merge into `elem_sum`, wrong element `0xBF4A` (Fire) is dead, and
///    `0xDF3F` (physical-only) is NOT falsely folded into `both`!
#[test]
fn adversarial_elem_sum_dead_element_and_0xdf3f_channel_isolation() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();

    let k_coat_lit = find_effect_alias(&r, 0xbb6d).unwrap();
    let k_7000 = find_effect_alias(&r, 0x7000).unwrap();
    let k_fe30 = find_effect_alias(&r, 0xfe30).unwrap();
    let k_bf4a = find_effect_alias(&r, 0xbf4a).unwrap();
    let k_5b9d = find_effect_alias(&r, 0x5b9d);
    let k_df3f = find_effect_alias(&r, 0xdf3f).unwrap();
    let k_eb7a = find_effect_alias(&r, 0xeb7a).unwrap();

    let hit = Contact {
        ordinal: 0,
        reference: 0,
        motion: Motion {
            physical: 20,
            element: 15,
        },
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: None,
        fixed_only: false,
        second: false,
        pierce: false,
    };
    let act = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit.clone()],
    };

    for coated in [false, true] {
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        let wpn_fx: Vec<(u16, u32)> = if coated {
            vec![(k_coat_lit, 25)]
        } else {
            vec![]
        };
        push(
            make_record(sw_id, 200, 30, 5, 99900, 0, &wpn_fx),
            3,
            Some(0),
        );
        push(make_record(head_id, 200, 0, 5, 0, 0, &[]), 1 << 3, Some(3));
        push(
            make_record(head_id, 200, 0, 5, 0, 0, &[(k_7000, 120), (k_bf4a, 400)]),
            1 << 3,
            None,
        );
        push(
            make_record(head_id, 200, 0, 5, 0, 0, &[(k_fe30, 130)]),
            1 << 3,
            None,
        );
        let head3_fx: Vec<(u16, u32)> = if let Some(k_w) = k_5b9d {
            vec![(k_7000, 60), (k_w, 65)]
        } else {
            vec![(k_7000, 60), (k_fe30, 65)]
        };
        push(
            make_record(head_id, 200, 0, 5, 0, 0, &head3_fx),
            1 << 3,
            None,
        );
        push(make_record(chest_id, 200, 0, 5, 0, 0, &[]), 1 << 4, Some(4));
        // Physical-only 0xDF3F vs both-channel 0xEB7A + elemental 0xFE30
        push(
            make_record(chest_id, 200, 0, 5, 0, 0, &[(k_df3f, 10)]),
            1 << 4,
            None,
        );
        push(
            make_record(chest_id, 200, 0, 5, 0, 0, &[(k_eb7a, 60), (k_fe30, 200)]),
            1 << 4,
            None,
        );
        drop(push);
        bag.check().unwrap();

        let eng = Engine::bind(
            &builder,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: &act,
                hit: &hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        brute_force_verify(&eng, &rep);
    }
}

/// Adversarial brute-force differential verification for `Grid::tighten_to`, calibrated
/// `(lambda_lo, lambda_hi)` coupled tangent slopes, 3D k-d Yang `Tree` with depth-3
/// sub-hull pruning, and edge-level hull pre-pruning under both `NoOverload` and `AgilityA`.
#[test]
fn adversarial_grid_tightening_calibrated_lambdas_and_kdtree_yang() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let correction = Correction::read(&r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let sw_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let head_light = find_light_armor(&r, &builder, 3).unwrap();
    let head_heavy = find_heavy_armor(&r, &builder, 3).unwrap();
    let chest_light = find_light_armor(&r, &builder, 4).unwrap();
    let chest_heavy = find_heavy_armor(&r, &builder, 4).unwrap();
    let cores = find_core_ids(&r, &builder, 10);
    assert!(
        cores.len() >= 10,
        "need 10 distinct Soul Core IDs for multi-level k-d tree"
    );

    let k_coat_lit = find_effect_alias(&r, 0xbb6d).unwrap();
    let k_267e = find_effect_alias(&r, 0x267e).unwrap();
    let k_ae3d = find_effect_alias(&r, 0xae3d).unwrap();
    let k_d903 = find_effect_alias(&r, 0xd903).unwrap();
    let k_0526 = find_effect_alias(&r, 0x0526).unwrap();
    let k_0f5d = find_effect_alias(&r, 0x0f5d).unwrap();
    let k_eb7a = find_effect_alias(&r, 0xeb7a).unwrap();
    let k_fe30 = find_effect_alias(&r, 0xfe30).unwrap();
    let k_0a12 = find_effect_alias(&r, 0x0a12).unwrap();

    let hit = Contact {
        ordinal: 0,
        reference: 0,
        motion: Motion {
            physical: 25,
            element: 12,
        },
        first_frame: 0,
        uses_unarmed: false,
        impact: 0,
        ignore_style: false,
        element: None,
        fixed_only: false,
        second: false,
        pierce: false,
    };
    let act = Action {
        index: 0,
        number: 0,
        cost: 0,
        duration: 0,
        trigger: 0,
        art: ArtLink::default(),
        airborne: false,
        assassination: false,
        shield_rear: false,
        inherits: true,
        attack_kind: 1,
        arts_eligible: false,
        arts_history_eligible: false,
        contacts: vec![hit.clone()],
    };

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
        id
    };
    push(
        make_record(sw_id, 200, 30, 5, 99900, 0, &[(k_coat_lit, 20)]),
        3,
        Some(0),
    );
    // Mix heavy/light armor with weight curve (0x267E), agility curve (0xAE3D), ranged curve (0xD903).
    push(
        make_record(head_light, 200, 0, 5, 0, 0, &[(k_ae3d, 6)]),
        1 << 3,
        Some(3),
    );
    push(
        make_record(head_heavy, 200, 0, 5, 0, 0, &[(k_267e, 10), (k_0526, 200)]),
        1 << 3,
        None,
    );
    push(
        make_record(head_light, 200, 0, 5, 0, 0, &[(k_d903, 12), (k_0f5d, 150)]),
        1 << 3,
        None,
    );
    push(
        make_record(chest_light, 200, 0, 5, 0, 0, &[]),
        1 << 4,
        Some(4),
    );
    push(
        make_record(chest_heavy, 200, 0, 5, 0, 0, &[(k_eb7a, 90)]),
        1 << 4,
        None,
    );
    push(
        make_record(chest_light, 200, 0, 5, 0, 0, &[(k_eb7a, 50), (k_fe30, 180)]),
        1 << 4,
        None,
    );
    // 10 distinct Soul Cores spanning pure-ATK, pure-%-rate, pure-elemental, and balanced trade-offs
    // (45+ ordered pairs -> forces multi-level k-d Tree splits & depth-3 sub-hull probes!).
    type CoreSpec = (u16, u16, u8, Vec<(u16, u32)>);
    let core_specs: [CoreSpec; 10] = [
        (100, 0, 3, vec![]),
        (100, 0, 3, vec![]),
        (200, 30, 5, vec![]),
        (200, 30, 5, vec![(k_eb7a, 20)]),
        (180, 20, 5, vec![(k_eb7a, 80)]),
        (150, 10, 5, vec![(k_eb7a, 140)]),
        (120, 0, 5, vec![(k_0a12, 8), (k_eb7a, 60)]),
        (170, 15, 5, vec![(k_fe30, 240)]),
        (190, 25, 5, vec![(k_fe30, 160), (k_eb7a, 30)]),
        (140, 5, 5, vec![(k_267e, 4), (k_eb7a, 70)]),
    ];
    for (idx, (lv, plus, rar, fx)) in core_specs.into_iter().enumerate() {
        let pos = match idx {
            0 => Some(22),
            1 => Some(23),
            _ => None,
        };
        push(
            make_record(cores[idx], lv, plus, rar, 0, 0, &fx),
            (1 << 22) | (1 << 23),
            pos,
        );
    }
    drop(push);
    bag.check().unwrap();

    for load_cap in [LoadCap::NoOverload, LoadCap::AgilityA] {
        let eng = Engine::bind(
            &builder,
            &bag,
            0,
            Policy {
                load_cap,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: &act,
                hit: &hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        brute_force_verify(&eng, &rep);
    }
}

#[test]
fn toughness_cap_and_0xecc1_and_0x4329_brute_force_exact() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    // Stamina = 150 satisfies 0x4329 (Ultimate Stamina) requirement!
    let actor = default_actor([150; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let correction = Correction::read(&r).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let act = book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let hit = act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();

    let katana_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let tough_alias = find_effect_alias(&r, 0xecc1).unwrap();
    let ult_stam_alias = find_effect_alias(&r, 0x4329).unwrap();
    let scroll_id = find_scroll_id(&r, 10).unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
    };
    push(
        make_record(katana_id, 200, 30, 5, 99900, 0, &[]),
        3,
        Some(0),
    );
    // Light high-damage armor vs heavy high-toughness armor across head/chest/gloves/pants/boots
    for pos in 3..=7 {
        let light = find_light_armor(&r, &builder, pos).unwrap();
        let heavy = find_heavy_armor(&r, &builder, pos).unwrap();
        push(
            make_record(light, 200, 30, 5, 0, 0, &[(melee_alias, 180)]),
            1 << pos,
            Some(pos),
        );
        push(
            make_record(heavy, 200, 30, 5, 0, 0, &[(tough_alias, 15)]),
            1 << pos,
            None,
        );
    }
    // Two scrolls: one with raw damage, one with Ultimate Stamina (0x4329) + Toughness (+40)
    push(
        make_record(scroll_id, 180, 0, 4, 0, 0, &[(melee_alias, 200)]),
        1 << 10,
        Some(10),
    );
    push(
        make_record(
            scroll_id,
            180,
            0,
            4,
            0,
            0,
            &[(ult_stam_alias, 150), (tough_alias, 40)],
        ),
        1 << 10,
        None,
    );
    drop(push);
    bag.check().unwrap();

    let mut best_by_cap = Vec::new();
    for tough_cap in [
        ToughnessCap::Unlimited,
        ToughnessCap::GradeB,
        ToughnessCap::GradeA,
        ToughnessCap::GradeAA,
    ] {
        for load_cap in [LoadCap::NoOverload, LoadCap::AgilityB] {
            let eng = Engine::bind(
                &builder,
                &bag,
                0,
                Policy {
                    load_cap,
                    toughness_cap: tough_cap,
                    different_cores: true,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor,
                        correction: &correction,
                    },
                    action: act,
                    hit,
                    prior: 0,
                    scenario: Scenario::default(),
                },
            )
            .unwrap();
            let rep = eng.run(Execution::default()).unwrap();
            brute_force_verify(&eng, &rep);
            if load_cap == LoadCap::NoOverload {
                best_by_cap.push((tough_cap, rep.leads[0].best.line.six, rep.proof.infeasible));
            }
        }
    }
    // Tighter toughness caps must strictly increase infeasible count and lower/equal damage!
    assert!(
        best_by_cap[0].1 >= best_by_cap[1].1
            && best_by_cap[1].1 >= best_by_cap[2].1
            && best_by_cap[2].1 > best_by_cap[3].1
            && best_by_cap[3].2 > best_by_cap[2].2,
        "ToughnessCap progression mismatch: {best_by_cap:?}"
    );
    // Impossible AA when Stamina < 150 (0x4329 rejected by REQUIREMENTS) -> Err(Issue::Infeasible)!
    let low_actor = default_actor([50; 7]);
    let low_builder = Builder::read(&r, &t, &low_actor).unwrap();
    let mut low_bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    low_bag.entries.push(Entry {
        gear: low_builder
            .item(&make_record(katana_id, 200, 30, 5, 99900, 0, &[]))
            .unwrap(),
        slots: 3,
    });
    low_bag.active[0] = Some(0);
    low_bag.check().unwrap();
    let infeas = Engine::bind(
        &low_builder,
        &low_bag,
        0,
        Policy {
            load_cap: LoadCap::Unlimited,
            toughness_cap: ToughnessCap::GradeAA,
            different_cores: true,
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &low_actor,
                correction: &correction,
            },
            action: act,
            hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    assert_eq!(
        infeas.run(Execution::default()).unwrap_err(),
        Issue::Infeasible
    );
}

#[test]
fn spell_source_is_unique_per_spell_and_requires_an_open_slot() {
    use nioh3_pc30001::combat::equipment::summon_sources;
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let core = |id, level, plus| {
        let mut rec = make_record(id, level, plus, 5, 0, 0, &[]);
        rec[0x30] = 5;
        builder.item(&rec).unwrap()
    };
    let a = core(0xa688, 180, 30);
    let b = core(0x2e00, 200, 28);
    let high = core(0xa688, 181, 30);
    let other = core(0x3da6, 200, 30);
    assert_eq!(summon_sources([None; 6], 99), [None; 6]);
    let sources =
        |x, y, magic| summon_sources([Some(x), Some(y), None, None, None, Some(&other)], magic);
    assert_eq!(sources(&a, &b, 4), [None; 6]);
    assert_eq!(
        sources(&a, &high, 5),
        [Some(a.flat[0]), None, None, None, None, None]
    );
    assert_eq!(
        sources(&a, &b, 99),
        [Some(a.flat[0]), None, None, None, None, Some(other.flat[0])]
    );
    assert_eq!(sources(&b, &a, 99)[0], Some(b.flat[0]));
    assert_eq!(
        sources(&b, &high, 99),
        [
            None,
            Some(high.flat[0]),
            None,
            None,
            None,
            Some(other.flat[0])
        ]
    );
}

#[test]
fn empowered_onmyo_summoning_gozu_5pc_and_9bec_dominance_brute_force() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let mut actor = default_actor([99; 7]);
    // Enable Kuroda clan (0xF2CA) and Death Dancer (0x5E16) on actor so positive-status
    // object count interactions (+1 from 0x8505, +1 from 0xA180) and early H+0x78/0x7C
    // status multiplication are exercised end-to-end!
    actor.extra_lines.push((0xf2ca, 11));
    actor.extra_lines.push((0x5e16, 1));
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let correction = Correction::read(&r).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let act = book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let hit = act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();

    let katana_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let ranged_id = find_item_id(&r, 2, 2, None, false).unwrap();
    let head_id = find_item_id(&r, 3, 3, None, false).unwrap();
    let chest_id = find_item_id(&r, 4, 3, None, false).unwrap();
    let hands_id = find_item_id(&r, 5, 3, None, false).unwrap();
    let legs_id = find_item_id(&r, 6, 3, None, false).unwrap();
    let feet_id = find_item_id(&r, 7, 3, None, false).unwrap();
    let acc_id = 0x2b98u16;
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();
    let onmyo_pow_alias = find_effect_alias(&r, 0x9bec).unwrap();
    let red_alias = find_effect_alias(&r, REDUCTION).unwrap();
    let (tsuku_alias, _tsuku_side) =
        find_grace_effect(&r, &t, 0x8505).expect("Tsukuyomi Grace (0x8505)");
    let (saru_alias, _saru_side) =
        find_grace_effect(&r, &t, 0xa180).expect("Sarutahiko Grace (0xA180)");
    let (gozu_alias, _gozu_side) =
        find_grace_effect(&r, &t, 0x3268).expect("Gozu Tenno Grace (0x3268)");

    // Find a real Soul Core for fixed Yin slot 24
    let core_id = find_core_ids(&r, &builder, 1)[0];

    // Part 1: Tsukuyomi 7pc (0x8505) + adversarial 0x9BEC dominance test WITHOUT 0xD764!
    // 5 fixed Tsukuyomi pieces + `-1` accessory -> head chooses [plain, Tsukuyomi (7pc!), +15% melee],
    // chest chooses [plain, +400 Onmyo Magic Power (0x9BEC), +5% melee].
    // With empowered_onmyo=true, Tsukuyomi 7pc + 400 Onmyo Power MUST NOT be pruned by +5% melee!
    {
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| -> u16 {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
            id
        };
        push(
            make_record(katana_id, 200, 30, 5, 99900, 0, &[(tsuku_alias, 1)]),
            3,
            Some(0),
        );
        push(
            make_record(ranged_id, 200, 30, 5, 0, 0, &[(tsuku_alias, 1)]),
            1 << 2,
            Some(2),
        );
        push(
            make_record(hands_id, 200, 30, 5, 0, 0, &[(tsuku_alias, 1)]),
            1 << 5,
            Some(5),
        );
        push(
            make_record(legs_id, 200, 30, 5, 0, 0, &[(tsuku_alias, 1)]),
            1 << 6,
            Some(6),
        );
        push(
            make_record(feet_id, 200, 30, 5, 0, 0, &[(tsuku_alias, 1)]),
            1 << 7,
            Some(7),
        );
        push(
            make_record(acc_id, 200, 30, 5, 0, 0, &[(red_alias, 1)]),
            1 << 8,
            Some(8),
        );
        push(make_record(head_id, 200, 30, 5, 0, 0, &[]), 1 << 3, Some(3));
        let h_tsuku = push(
            make_record(head_id, 200, 30, 5, 0, 0, &[(tsuku_alias, 1)]),
            1 << 3,
            None,
        );
        push(
            make_record(head_id, 200, 30, 5, 0, 0, &[(melee_alias, 150)]),
            1 << 3,
            None,
        );
        push(
            make_record(chest_id, 200, 30, 5, 0, 0, &[]),
            1 << 4,
            Some(4),
        );
        let c_onmyo = push(
            make_record(chest_id, 200, 30, 5, 0, 0, &[(onmyo_pow_alias, 400)]),
            1 << 4,
            None,
        );
        let c_melee = push(
            make_record(chest_id, 200, 30, 5, 0, 0, &[(melee_alias, 30)]),
            1 << 4,
            None,
        );
        drop(push);
        bag.check().unwrap();

        for (emp_on, expect_chest) in [(false, c_melee), (true, c_onmyo)] {
            let eng = Engine::bind(
                &builder,
                &bag,
                0,
                Policy {
                    load_cap: LoadCap::NoOverload,
                    different_cores: true,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor,
                        correction: &correction,
                    },
                    action: act,
                    hit,
                    prior: 0,
                    scenario: Scenario {
                        empowered_onmyo: emp_on,
                        death_dancer: 5,
                        ..Scenario::default()
                    },
                },
            )
            .unwrap();
            let rep = eng.run(Execution::default()).unwrap();
            brute_force_verify(&eng, &rep);
            assert_eq!(rep.leads[0].best.key[4], expect_chest);
            if emp_on {
                assert_eq!(rep.leads[0].best.key[3], h_tsuku);
            }
        }
    }

    // Part 2: Real Sarutahiko 6pc (0xA180 + fixed Yin core at slot 24) vs Gozu Tenno 5pc
    // (0x3268 + faint_infernal_glow) vs raw melee across all scenario combinations!
    {
        let mut bag = Bag {
            active: [None; 30],
            entries: Vec::new(),
        };
        let mut push = |rec: Record, slots: u32, pos: Option<usize>| {
            let g = builder.item(&rec).unwrap();
            let id = bag.entries.len() as u16;
            if let Some(p) = pos {
                bag.active[p] = Some(id);
            }
            bag.entries.push(Entry { gear: g, slots });
        };
        // Active katana: Sarutahiko or Gozu
        push(
            make_record(katana_id, 200, 30, 5, 99900, 0, &[(saru_alias, 1)]),
            3,
            Some(0),
        );
        push(
            make_record(katana_id, 200, 30, 5, 99900, 0, &[(gozu_alias, 1)]),
            3,
            None,
        );
        // Fixed Yin Soul Core at slot 24 (level 200 +30 -> flat[0] >= 100 -> 1.30x on 0xA180!)
        push(
            make_record(core_id, 200, 30, 5, 0, 0, &[]),
            1 << 24,
            Some(24),
        );
        // Accessory with `-1` set requirement
        push(
            make_record(acc_id, 200, 30, 5, 0, 0, &[(red_alias, 1)]),
            1 << 8,
            Some(8),
        );
        // 4 armor slots + ranged slot: each chooses between Sarutahiko, Gozu, and raw +6% melee
        for (slot, item_id) in [
            (2usize, ranged_id),
            (3, head_id),
            (4, chest_id),
            (5, hands_id),
            (6, legs_id),
        ] {
            push(
                make_record(item_id, 200, 30, 5, 0, 0, &[(melee_alias, 60)]),
                1 << slot,
                Some(slot),
            );
            push(
                make_record(item_id, 200, 30, 5, 0, 0, &[(saru_alias, 1)]),
                1 << slot,
                None,
            );
            push(
                make_record(item_id, 200, 30, 5, 0, 0, &[(gozu_alias, 1)]),
                1 << slot,
                None,
            );
        }
        drop(push);
        bag.check().unwrap();

        for scen in [
            Scenario::default(),
            Scenario {
                faint_infernal_glow: true,
                ..Scenario::default()
            },
            Scenario {
                summon_slot: Some(1),
                death_dancer: 5,
                ..Scenario::default()
            },
            Scenario {
                summon_slot: Some(1),
                faint_infernal_glow: true,
                death_dancer: 9,
                ..Scenario::default()
            },
        ] {
            let eng = Engine::bind(
                &builder,
                &bag,
                0,
                Policy {
                    load_cap: LoadCap::NoOverload,
                    different_cores: true,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor,
                        correction: &correction,
                    },
                    action: act,
                    hit,
                    prior: 0,
                    scenario: scen,
                },
            )
            .unwrap();
            let rep = eng.run(Execution::default()).unwrap();
            brute_force_verify(&eng, &rep);
        }
    }
}

#[test]
fn locked_sets_grace_and_fixed_plus_and_zero_damage_utility_brute_force() {
    let Some(exe) = game_exe() else { return };
    let r = Resources::load(&exe).unwrap();
    let t = Tables::read(&exe, &r).unwrap();
    let actor = default_actor([99; 7]);
    let builder = Builder::read(&r, &t, &actor).unwrap();
    let correction = Correction::read(&r).unwrap();
    let book = Book::load(&exe, &t, 0).unwrap();
    let act = book
        .actions
        .iter()
        .find(|a| !a.contacts.is_empty() && !a.airborne)
        .unwrap();
    let hit = act.contacts.iter().find(|h| !h.uses_unarmed).unwrap();

    // Find Kiso Purple / Unmatched Warrior (side 0xB2C1: 100% zero-damage utility set with 6pc+!)
    // and Gozu Tenno Grace (side 0x796E)!
    let find_set_marker = |target_side: u16| -> u16 {
        r.effect
            .rows()
            .iter()
            .find_map(|row| {
                let alias = word(row, 0);
                let key = word(row, 2);
                let g = r.group(key).ok()?;
                (word(g, 8) == target_side).then_some(alias)
            })
            .expect("marker alias for side")
    };
    let kiso_side = 0xb2c1u16;
    let gozu_side = 0x796eu16;
    let kiso_marker = find_set_marker(kiso_side);
    let gozu_marker = find_set_marker(gozu_side);
    let red_alias = find_effect_alias(&r, REDUCTION).unwrap();
    let melee_alias = find_effect_alias(&r, 0xeb7a).unwrap();

    // Read the exact 5 armor + 1 weapon member item IDs of Kiso Purple (side 0xB2C1) from ord 273!
    let kiso_row = t.set(kiso_side).unwrap();
    let kiso_members: Vec<u16> = (0..7)
        .map(|i| word(kiso_row, 24 + 4 * i))
        .filter(|&id| id != 0)
        .collect();
    assert!(kiso_members.len() >= 5);

    let katana_id = find_weapon_id(&r, &builder, 0, 0).unwrap();
    let acc_id = r
        .item
        .rows()
        .iter()
        .find_map(|row| {
            let id = word(row, 338);
            r.item_fits_slot_and_style(id, 8).then_some(id)
        })
        .unwrap();

    let mut bag = Bag {
        active: [None; 30],
        entries: Vec::new(),
    };
    let mut push = |rec: Record, slots: u32, pos: Option<usize>| {
        let g = builder.item(&rec).unwrap();
        let id = bag.entries.len() as u16;
        if let Some(p) = pos {
            bag.active[p] = Some(id);
        }
        bag.entries.push(Entry { gear: g, slots });
    };
    // Active katana with Gozu Grace
    push(
        make_record(katana_id, 200, 30, 5, 99900, 0, &[(gozu_marker, 1)]),
        3,
        Some(0),
    );
    // Add all Kiso Purple members into their fitting Samurai slots:
    // BOTH non-plus (with higher +20% melee) AND plus (flags = 0x80000, with lower +5% melee),
    // PLUS a non-Kiso Gozu piece (+30% melee) in every armor slot to force real trade-offs
    // AND mixed `(mask, credit)` buckets (`LOCK_FAIL = 0` vs `LOCK_FAIL = 1` in same bucket)!
    for &mid in &kiso_members {
        let fit_slot = (0..10).find(|&pos| r.item_fits_slot_and_style(mid, pos));
        let Some(pos) = fit_slot else { continue };
        let mask = if pos < 2 { 3 } else { 1 << pos };
        // Non-plus Kiso piece with higher melee
        push(
            make_record(
                mid,
                200,
                30,
                5,
                0,
                0,
                &[(kiso_marker, 1), (melee_alias, 200)],
            ),
            mask,
            None,
        );
        // Plus Kiso piece (`flags & 0x80000`) with lower melee
        push(
            make_record(
                mid,
                200,
                30,
                5,
                0,
                0x80000,
                &[(kiso_marker, 1), (melee_alias, 50)],
            ),
            mask,
            None,
        );
    }
    // Equip plain non-Kiso armor with Gozu Grace & huge melee (+30%) as baseline
    for pos in 3..=7 {
        let armor_id = find_light_armor(&r, &builder, pos).unwrap();
        push(
            make_record(
                armor_id,
                200,
                30,
                5,
                0,
                0,
                &[(gozu_marker, 1), (melee_alias, 300)],
            ),
            1 << pos,
            Some(pos),
        );
    }
    // Accessories: one with `-1` reduction + Gozu, one plain with huge melee
    push(
        make_record(
            acc_id,
            200,
            30,
            5,
            0,
            0,
            &[(red_alias, 1), (gozu_marker, 1)],
        ),
        (1 << 8) | (1 << 9),
        Some(8),
    );
    push(
        make_record(acc_id, 200, 30, 5, 0, 0, &[(melee_alias, 400)]),
        (1 << 8) | (1 << 9),
        None,
    );
    drop(push);
    bag.check().unwrap();

    // 1. Lock Kiso Purple 5pc (normal, zero direct damage!)
    // 2. Lock Kiso Purple 6pc+ (`plus_only = true` -> MUST wear plus pieces + `-1` reduction!)
    // 3. Lock BOTH Kiso Purple 5pc AND Gozu Tenno 3pc simultaneously!
    for locks in [
        vec![LockedSet {
            side: kiso_side,
            threshold: 5,
            plus_only: false,
        }],
        vec![LockedSet {
            side: kiso_side,
            threshold: 6,
            plus_only: true,
        }],
        vec![
            LockedSet {
                side: kiso_side,
                threshold: 5,
                plus_only: false,
            },
            LockedSet {
                side: gozu_side,
                threshold: 3,
                plus_only: false,
            },
        ],
    ] {
        let eng = Engine::bind(
            &builder,
            &bag,
            0,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                locked_sets: locks.clone(),
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: act,
                hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let rep = eng.run(Execution::default()).unwrap();
        brute_force_verify(&eng, &rep);
        // Baseline wears 0 Kiso pieces -> base_feasible must be false and same_gear must be None!
        assert!(!rep.base_feasible);
        assert!(rep.leads[0].same_gear.is_none());
        assert!(rep.proof.infeasible > 0);
    }

    // 4. Impossible locked set (7pc Kiso Purple when only 6 pieces exist + max +1 = 7, lock 7pc+ or nonexistent side)
    let imp_eng = Engine::bind(
        &builder,
        &bag,
        0,
        Policy {
            load_cap: LoadCap::NoOverload,
            different_cores: true,
            locked_sets: vec![LockedSet {
                side: 0x16e3, // Tsukuyomi: 0 pieces in bag!
                threshold: 7,
                plus_only: false,
            }],
            ..Policy::default()
        },
        Trial::Contact {
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            action: act,
            hit,
            prior: 0,
            scenario: Scenario::default(),
        },
    )
    .unwrap();
    assert_eq!(
        imp_eng.run(Execution::default()).unwrap_err(),
        Issue::Infeasible
    );
}
