#![allow(clippy::unwrap_used)]
use super::*;
use crate::title_progress::tests::map_fixture;
fn group(kind: u8, key: u32, count: u64) -> Vec<Title> {
    group_for_build(PlayerBuild::Pc30002, kind, key, count)
}
fn group_for_build(build: PlayerBuild, kind: u8, key: u32, count: u64) -> Vec<Title> {
    catalog_for_build(build)
        .unwrap()
        .titles
        .iter()
        .filter(|s| (s.kind, s.key) == (kind, key))
        .map(|s| Title {
            id: s.id,
            category_id: s.category_id,
            key,
            kind,
            count: Some(count),
            availability: Availability::Present,
            threshold: s.threshold,
            fame: s.fame,
            acquisition: Acquisition::Absent,
        })
        .collect()
}
fn policy(rows: &[Title], b: Budget) -> Result<TitleEditPolicy<'_>, Reason> {
    policy_for_build(PlayerBuild::Pc30002, rows, b)
}
fn policy_for_build(
    build: PlayerBuild,
    rows: &[Title],
    b: Budget,
) -> Result<TitleEditPolicy<'_>, Reason> {
    let ids = rows.iter().map(|s| s.id).collect::<Vec<_>>();
    TitleEditPolicy::for_group(
        build,
        rows.iter().collect(),
        Some(&ids),
        &ids.iter().copied().collect(),
        Some(b),
        WriterCapability::OrdinaryExistingDefeatAndEvent,
        false,
    )
}
#[test]
fn cached_claim_and_defeat_depth_64_fits_but_65_clamps_or_refuses() {
    fn chain(key: u32, depth: usize) -> Vec<u32> {
        std::iter::once(key)
            .chain(
                (1..=u32::from(u16::MAX))
                    .filter(|&k| k != key && map_bucket(k, 127) == map_bucket(key, 127)),
            )
            .take(depth)
            .collect()
    }
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        for depth in [64, 65] {
            let mut rows = group_for_build(build, 0, 805, 5);
            let award = rows.iter_mut().find(|r| r.threshold == 10).unwrap();
            award.acquisition = Acquisition::Unacquired;
            let id = award.id;
            let (m, index, claims) =
                map_fixture(build, 128, &chain(id, depth), &chain(38347, depth));
            assert_eq!(index.claims[&id].depth, depth);
            assert_eq!(index.defeats[&38347].depth, depth);
            let evaluate = |rows: &[Title]| {
                policy_for_build(build, rows, B)?
                    .with_dispatch_limits(&DispatchBudget::new(&m, &m, &index, &claims, 10))
                    .map(|p| p.limit)
            };
            let defeat = group_for_build(build, 2, 38347, 0);
            let full = policy_for_build(build, &rows, B).unwrap();
            let plan = full.plan(10).unwrap();
            assert_eq!(claims.witness(&m, &plan).is_some(), depth == 64);
            if depth == 64 {
                assert_eq!(evaluate(&rows), Ok(full.limit));
                assert_eq!(evaluate(&defeat), Ok(3));
            } else {
                assert_eq!(evaluate(&rows), Ok(9));
                for row in &mut rows {
                    row.count = Some(9);
                }
                assert_eq!(evaluate(&rows), Err(Reason::Eligibility));
                assert_eq!(evaluate(&defeat), Err(Reason::Counter));
            }
        }
    }
}

#[test]
fn aggregate_guard_budget_matches_selected_witness_at_8192_and_8193() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let (m, index, claims) = map_fixture(build, 8, &[], &[38347]);
        let rows = group_for_build(build, 2, 38347, 0);
        let at = 0x200300000 + DEFEAT_MAP_OFFSET;
        let defeat = TitleMap::read(&m, at, DEFEAT_MAP_MAX)
            .unwrap()
            .defeat_witness(&m, at, 38347)
            .unwrap();
        let base = policy_for_build(build, &rows, B).unwrap();
        let plan = base.plan(1).unwrap();
        let cost = defeat.checks().len() + claims.witness(&m, &plan).unwrap().checks.len();
        let world = 8192 - cost;
        assert_eq!(MAX_DISPATCH_GUARDS, 8192);
        let test = |n| {
            policy_for_build(build, &rows, B)?
                .with_dispatch_limits(&DispatchBudget::new(&m, &m, &index, &claims, n))
        };
        assert!(test(world).unwrap().plan(1).is_ok());
        assert_eq!(test(world + 1).unwrap_err(), Reason::Eligibility);

        let rows = group_for_build(build, 0, 805, 5);
        let evaluate = |n| {
            policy_for_build(build, &rows, B)?
                .with_dispatch_limits(&DispatchBudget::new(&m, &m, &index, &claims, n))
        };
        let world = 8192 - index.claim_map.insertion_cost();
        assert!(evaluate(world).unwrap().plan(10).is_ok());
        let limited = evaluate(world + 1).unwrap();
        assert_eq!(limited.limit, 9);
        assert_eq!(limited.plan(10), Err(ReviewError::TargetLimit));
    }
}

#[test]
fn large_empty_and_read_only_claim_maps_only_limit_targets_requiring_insertion() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let event = group_for_build(build, 1, 101, 0);
        let ordinary = group_for_build(build, 0, 805, 5);
        for capacity in [8, 2048, 4096] {
            let full = [1, 2, 3, 4, 5, 6, 7, 8];
            let existing: &[u32] = if capacity == 8 { &full } else { &[] };
            let (mut m, index, claims) = map_fixture(build, capacity, existing, &[]);
            assert_eq!(
                index.claim_map.insertion_cost(),
                10 + capacity as usize * 2 + existing.len() * 3
            );
            for writable in [true, false] {
                m.read_only = (!writable).then_some(index.claim_map.sentinel);
                let budget = DispatchBudget::new(&m, &m, &index, &claims, 64);
                let fits = capacity <= 2048 && writable;
                let evaluate = |rows: &[Title]| {
                    policy_for_build(build, rows, B)?
                        .with_dispatch_limits(&budget)
                        .map(|p| p.limit)
                };
                assert_eq!(evaluate(&ordinary), Ok(if fits { 30 } else { 9 }));
                assert_eq!(
                    evaluate(&event),
                    if fits {
                        Ok(1)
                    } else {
                        Err(Reason::Eligibility)
                    }
                );
            }
        }
    }
}

#[test]
fn read_only_defeat_counter_only_refuses_its_own_group() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let (mut m, index, claims) = map_fixture(build, 8, &[], &[38347]);
        let defeat = group_for_build(build, 2, 38347, 0);
        let ordinary = group_for_build(build, 0, 805, 5);
        for writable in [false, true] {
            m.read_only = (!writable).then_some(index.defeats[&38347].address + 0x18);
            let budget = DispatchBudget::new(&m, &m, &index, &claims, 64);
            let evaluate = |rows: &[Title]| {
                policy_for_build(build, rows, B)?
                    .with_dispatch_limits(&budget)
                    .map(|p| p.limit)
            };
            assert_eq!(evaluate(&ordinary), Ok(30));
            assert_eq!(
                evaluate(&defeat),
                if writable {
                    Ok(3)
                } else {
                    Err(Reason::Counter)
                }
            );
        }
    }
}

#[test]
fn read_only_unacquired_claim_flag_clamps_before_award_on_both_builds() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let mut rows = group_for_build(build, 0, 805, 5);
        let award = rows.iter_mut().find(|r| r.threshold == 10).unwrap();
        award.acquisition = Acquisition::Unacquired;
        let id = award.id;
        let (mut m, index, claims) = map_fixture(build, 8, &[id], &[]);
        for writable in [false, true] {
            m.read_only = (!writable).then_some(index.claims[&id].address + 0x14);
            let budget = DispatchBudget::new(&m, &m, &index, &claims, 10);
            let evaluate = |rows: &[Title]| {
                policy_for_build(build, rows, B)?
                    .with_dispatch_limits(&budget)
                    .map(|p| p.limit)
            };
            let full = policy_for_build(build, &rows, B).unwrap();
            assert_eq!(evaluate(&rows), Ok(if writable { full.limit } else { 9 }));
            let mut at_nine = rows.clone();
            for row in &mut at_nine {
                row.count = Some(9);
            }
            assert_eq!(
                evaluate(&at_nine),
                if writable {
                    Ok(full.limit)
                } else {
                    Err(Reason::Eligibility)
                }
            );
        }
    }
}

#[test]
fn mixed_masks_clamp_only_unclaimed_thresholds_and_refuse_overdue_awards() {
    fn masked(
        rows: &[Title],
        excluded: bool,
        features: u64,
    ) -> Result<TitleEditPolicy<'_>, Reason> {
        let ids = rows.iter().rev().map(|s| s.id).collect::<Vec<_>>();
        let allowed = rows
            .iter()
            .filter(|s| {
                let mask = match s.threshold {
                    10 | 50 => 0x81,
                    80 if excluded => 0x200,
                    80 => 0x08,
                    85 => 0x10,
                    _ => unreachable!(),
                };
                eligibility::permits(mask, true, true, excluded, features)
            })
            .map(|s| s.id)
            .collect();
        TitleEditPolicy::for_group(
            PlayerBuild::Pc30002,
            rows.iter().collect(),
            Some(&ids),
            &allowed,
            Some(B),
            WriterCapability::Ordinary,
            false,
        )
    }
    let mut rows = group(0, 154, 0);
    assert_eq!(rows.len(), 4);
    let p = masked(&rows, false, 0x100).unwrap();
    assert_eq!(p.limit, 84);
    assert_eq!(p.plan(10).unwrap()["fame_delta"], 19);
    assert!(p.plan(84).is_ok());
    assert_eq!(p.plan(85), Err(ReviewError::TargetLimit));
    assert_eq!(masked(&rows, false, 0).unwrap().limit, 79);
    assert_eq!(masked(&rows, true, 0x300).unwrap().limit, 79);
    assert_eq!(masked(&rows, false, 0x300).unwrap().limit, 85);
    for row in &mut rows {
        row.count = Some(80);
    }
    assert_eq!(masked(&rows, true, 0x300).unwrap_err(), Reason::Eligibility);
    rows.iter_mut()
        .find(|s| s.threshold == 80)
        .unwrap()
        .acquisition = Acquisition::Acquired;
    assert_eq!(masked(&rows, true, 0x300).unwrap().limit, 85);
}

const B: Budget = Budget {
    fame: 1185,
    rank: 23,
    earned: 1300,
    spent: 1270,
};
#[test]
fn catalog_groups_and_priority() {
    let mut counts = BTreeMap::new();
    let mut groups = BTreeSet::new();
    for s in &catalog_30002().unwrap().titles {
        let rows = group(s.kind, s.key, u64::from(s.kind == 2));
        let reason = policy(&rows, B).err().map_or("eligible", Reason::wire);
        *counts.entry(reason).or_insert(0) += 1;
        if reason == "eligible" {
            groups.insert((s.kind, s.key));
        }
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("eligible", 405),
            ("side_path_key_unsupported", 22),
            ("already_at_cap", 50)
        ])
    );
    assert_eq!(groups.len(), 223);
    // Zero-count existing defeat row is unlocked (0 -> 1..=3).
    let mut rows = group(2, 38347, 0);
    let zero_policy = policy(&rows, B).unwrap();
    assert_eq!(zero_policy.limit, 3);
    let mut zero_plan = zero_policy.plan(1).unwrap();
    zero_plan["review_id"] = json!("a".repeat(64));
    assert_eq!(zero_plan["current"], "0");
    assert_eq!(zero_plan["target"], "1");
    assert!(valid_plan(&zero_plan));
    // A legacy capability cannot admit a miss.
    rows[0].availability = Availability::Absent;
    rows[0].count = None;
    assert_eq!(policy(&rows, B).unwrap_err(), Reason::Absent);
    // Event row (kind == 1, 0 -> 1) is unlocked and valid; target > 1 refused.
    let event_def = catalog_30002()
        .unwrap()
        .titles
        .iter()
        .find(|t| t.kind == 1)
        .unwrap();
    let event_rows = group(1, event_def.key, 0);
    let event_policy = policy(&event_rows, B).unwrap();
    assert_eq!(event_policy.limit, 1);
    let mut event_plan = event_policy.plan(1).unwrap();
    event_plan["review_id"] = json!("b".repeat(64));
    assert_eq!(event_plan["kind"], 1);
    assert_eq!(event_plan["current"], "0");
    assert_eq!(event_plan["target"], "1");
    assert!(valid_plan(&event_plan));
    assert_eq!(event_policy.plan(2), Err(ReviewError::TargetLimit));
    // Legacy OrdinaryAndExistingDefeat capability refuses event rows with Reason::Writer.
    let event_ids: Vec<u32> = event_rows.iter().map(|r| r.id).collect();
    assert_eq!(
        TitleEditPolicy::for_group(
            PlayerBuild::Pc30002,
            event_rows.iter().collect(),
            Some(&event_ids),
            &event_ids.iter().copied().collect(),
            Some(B),
            WriterCapability::OrdinaryAndExistingDefeat,
            false,
        )
        .unwrap_err(),
        Reason::Writer
    );
    // All 8 Steam trophy side-path keys remain strictly fail-closed.
    for side_key in SIDE_KEYS {
        let side_rows = group(0, side_key, 0);
        assert!(!side_rows.is_empty(), "missing side key {side_key}");
        assert_eq!(
            policy(&side_rows, B).unwrap_err(),
            Reason::SidePath,
            "side key {side_key} must stay fail-closed"
        );
    }
    assert_eq!(
        policy(&group(0, 805, u64::MAX), B).unwrap_err(),
        Reason::Cap
    );
}
#[test]
fn e3_ordinary_and_defeat() {
    let rows = group(0, 805, 5);
    let p = policy(&rows, B).unwrap();
    assert_eq!(p.plan(5), Err(ReviewError::NotIncreasing));
    assert_eq!(p.plan(9).unwrap()["expected"], B.json());
    assert_eq!(
        p.plan(10).unwrap()["expected"],
        json!({"fame":1215,"rank":24,"earned":1400,"spent":1270,"available":130})
    );
    assert_eq!(p.plan(30).unwrap()["expected"]["available"], 230);
    let rows = group(2, 38347, 17);
    let p = policy(
        &rows,
        Budget {
            fame: 1130,
            rank: 22,
            earned: 1200,
            spent: 1174,
        },
    )
    .unwrap();
    assert_eq!(p.plan(20).unwrap()["expected"]["available"], 126);
    assert_eq!(
        policy(&group(2, 38347, 1), B).unwrap().plan(5),
        Err(ReviewError::TargetLimit)
    );
}
#[test]
fn overdue_acquired_fame_and_point_caps() {
    let mut rows = group(0, 805, 10);
    assert_eq!(
        policy(&rows, B).unwrap().plan(11).unwrap()["fame_delta"],
        30
    );
    for s in &mut rows {
        if s.id == 59714 {
            s.acquisition = Acquisition::Acquired
        }
    }
    assert_eq!(
        policy(
            &rows,
            Budget {
                fame: 1215,
                rank: 24,
                earned: 1400,
                ..B
            }
        )
        .unwrap()
        .plan(30)
        .unwrap()["fame_delta"],
        35
    );
    let rows = group(0, 81, 4);
    let plan = policy(
        &rows,
        Budget {
            fame: 1240,
            rank: 24,
            ..B
        },
    )
    .unwrap()
    .plan(25)
    .unwrap();
    assert_eq!(plan["fame_delta"], 10);
    assert_eq!(plan["siblings"].as_array().unwrap().len(), 4);
    assert_eq!(
        policy(&group(0, 805, 5), Budget { earned: 1950, ..B })
            .unwrap()
            .limit,
        9
    );
    assert_eq!(
        policy(&group(0, 805, 9), Budget { earned: 1950, ..B }).unwrap_err(),
        Reason::Reward
    );
}

fn absent_policy(build: PlayerBuild, rows: &[Title]) -> Result<TitleEditPolicy<'_>, Reason> {
    let ids = rows.iter().map(|s| s.id).collect::<Vec<_>>();
    TitleEditPolicy::for_group(
        build,
        rows.iter().collect(),
        Some(&ids),
        &ids.iter().copied().collect(),
        Some(B),
        WriterCapability::OrdinaryDefeatInsertionAndEvent,
        false,
    )
}

fn absent_group(build: PlayerBuild, key: u32) -> Vec<Title> {
    let mut rows = group_for_build(build, 2, key, 0);
    for row in &mut rows {
        row.availability = Availability::Absent;
        row.count = None;
    }
    rows
}

#[test]
fn absent_defeat_requires_verified_origin_and_canonical_bounded_target() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        for (id, key, threshold, fame, maximum) in [
            (58566, 18445, 1, 16, 1),
            (8327, 41535, 2, 17, 2),
            (17017, 61450, 10, 24, 3),
        ] {
            let mut rows = absent_group(build, key);
            assert_eq!(rows.len(), 1);
            assert_eq!(
                (rows[0].id, rows[0].threshold, rows[0].fame),
                (id, threshold, fame)
            );
            let candidate = absent_policy(build, &rows).unwrap();
            assert_eq!(candidate.origin, CounterOrigin::AbsentDefeat);
            assert_eq!(candidate.limit, maximum);
            assert_eq!(candidate.plan(0), Err(ReviewError::NotIncreasing));
            assert_eq!(candidate.plan(maximum + 1), Err(ReviewError::TargetLimit));
            for target in 1..=maximum {
                let mut plan = candidate.plan(target).unwrap();
                assert_eq!(plan["current"], "0");
                assert_eq!(
                    plan["fame_delta"],
                    if target == u64::from(threshold) {
                        fame
                    } else {
                        0
                    }
                );
                plan["review_id"] = json!("e".repeat(64));
                assert!(valid_plan_for_build(build, &plan));
                for bad in ["0", "01", "+1", "4", "18446744073709551616"] {
                    plan["target"] = json!(bad);
                    assert!(!valid_plan_for_build(build, &plan));
                }
            }
            assert_eq!(
                absent_policy(PlayerBuild::Pc202, &rows).unwrap_err(),
                Reason::Absent
            );
            rows[0].count = Some(0);
            assert_eq!(absent_policy(build, &rows).unwrap_err(), Reason::Counter);
            rows[0].availability = Availability::Present;
            assert_eq!(
                absent_policy(build, &rows).unwrap().origin,
                CounterOrigin::Existing { current: 0 }
            );
            rows.push(absent_group(build, key).remove(0));
            rows[1].id += 1;
            assert_eq!(absent_policy(build, &rows).unwrap_err(), Reason::Counter);
            rows.remove(0);
            rows[0].key = 0;
            assert_eq!(absent_policy(build, &rows).unwrap_err(), Reason::Counter);
        }
    }
}

#[test]
fn absent_defeat_claim_insertion_is_independent_and_only_trims_award_steps() {
    let at = 0x200300000 + DEFEAT_MAP_OFFSET;
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let rows = absent_group(build, 41535);
        let (mut m, index, claims) = map_fixture(build, 8, &[], &[]);
        let table = DefeatTable::read(&m, &m, at, &index).unwrap();
        let fixed = table.cost();
        let cap = |m: &crate::title_progress::tests::SparseMemory, n| {
            let mut budget = DispatchBudget::new(m, m, &index, &claims, n);
            budget.absent = Some(&table);
            absent_policy(build, &rows)?
                .with_dispatch_limits(&budget)
                .map(|p| p.limit)
        };
        assert_eq!(
            cap(
                &m,
                MAX_DISPATCH_GUARDS - fixed - index.claim_map.insertion_cost()
            ),
            Ok(2)
        );
        assert_eq!(
            cap(
                &m,
                MAX_DISPATCH_GUARDS - fixed - index.claim_map.insertion_cost() + 1
            ),
            Ok(1)
        );
        assert_eq!(
            cap(&m, MAX_DISPATCH_GUARDS - fixed - MAP_HEADER_GUARDS),
            Ok(1)
        );
        assert_eq!(
            cap(&m, MAX_DISPATCH_GUARDS - fixed - MAP_HEADER_GUARDS + 1),
            Err(Reason::Eligibility)
        );
        m.read_only = Some(index.claim_map.sentinel + 8);
        assert_eq!(cap(&m, 8), Ok(1));
        m.read_only = Some(at + 8);
        assert!(DefeatTable::read(&m, &m, at, &index).is_err());
        assert!(index.check_insertion(&m, &m).is_ok());
    }
}
