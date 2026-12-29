//! Adversarial counterexample, dense-Grace scaling, legality, multiplier,
//! cancellation/budget, and brute-force differential verification tests for
//! the PC 3.1.1.0 exact combat equipment optimizer.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use nioh3_pc30001::{
    combat::{
        action::Book,
        contact::{status_multiplier, Ailments, PlayerHp, Scenario, Stance},
        direct::Model,
        equipment::{Builder, Outfit},
        groups::REDUCTION,
        hit::{Correction, ENDGAME_DEFENSE_146_50, TRAINING_DEFENSE_741_4},
        item::Record,
        profile::Actor,
        rank::Trial,
        search::{Bag, Engine, Entry, LoadCap, Policy},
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
        roster: [[0, 0], [0, 0]],
        threshold: 0,
        prestige: Vec::new(),
        ranks: Vec::new(),
        extra_lines: Vec::new(),
        style_lines: [Vec::new(), Vec::new()],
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
                if p[hand] != EMPTY && d.marks[usize::from(p[hand])].attacks {
                    let ev = e.evaluate_at(p, hand, None).unwrap();
                    let ok = e.load_cap.satisfies(
                        ev.assembly.weight,
                        ev.vitals.capacity,
                        ev.vitals.agility,
                    );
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
    assert_eq!(usize::from(l.best.changes), fewest[0], "best changes mismatch");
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
    assert_eq!(l.minimal.line.six, by_changes[min_changes], "minimal score mismatch");
    for (idx, opt) in [(1, l.same_gear), (2, l.same_cores), (3, l.same_sets)] {
        assert_eq!(opt.is_some(), has[idx], "optional lead {idx} presence mismatch");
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
    assert_eq!(unperm_gear.lines().count(), 0, "!permitted must drop all affixes");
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

    // 0. Shinsengumi Clan (0xE890) via style_lines[0]: boosts Samurai, NOT Ninja!
    let shin_dmg = eval_with(&[], &[(0xe890, 8)], base_rec, None, Scenario::default(), 0);
    assert!(shin_dmg > base_dmg, "Shinsengumi 0xE890 must boost Samurai style");

    // 1. 0xCD4E: 0 bonus at full Ki (default), strictly positive at low_ki=true!
    assert_eq!(
        eval_with(&[(0xcd4e, 1)], &[], base_rec, None, Scenario::default(), 0),
        base_dmg,
        "0xCD4E must be 0 at full Ki!"
    );
    assert!(
        eval_with(
            &[(0xcd4e, 1)],
            &[],
            base_rec,
            None,
            Scenario {
                low_ki: true,
                ..Scenario::default()
            },
            0
        ) > base_dmg,
        "0xCD4E must fire at low Ki!"
    );

    // 2. 0x8A17 Familiarity Damage Bonus: scales with raw_familiarity/100, suppressed by bit 23!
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
    assert!(fam_999 > fam_0 && fam_sup == base_dmg);

    // 3. 0x8048 Scroll Path of the Ruthless (+20% into pool.both)!
    let ruth_dmg = eval_with(&[(0x8048, 1)], &[], base_rec, None, Scenario::default(), 0);
    assert!(ruth_dmg > base_dmg, "0x8048 Ruthless must increase damage");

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
    assert!(red_1 > base_dmg, "0xCBEE with 1 red piece must increase damage");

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
    assert!(d_dd > d_dd_base, "Death Dancer + Rock Solid + Arts Prof must increase damage");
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
        compat_ninja_stance: false,
        compat_keep_target_full: false,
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
