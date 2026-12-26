#![allow(clippy::unwrap_used)]
use super::*;
fn group(kind: u8, key: u32, count: u64) -> Vec<Title> {
    catalog_30002()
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
    let ids = rows.iter().map(|s| s.id).collect::<Vec<_>>();
    TitleEditPolicy::for_group(
        PlayerBuild::Pc30002,
        rows.iter().collect(),
        Some(&ids),
        &ids.iter().copied().collect(),
        Some(b),
        WriterCapability::OrdinaryExistingDefeatAndEvent,
        false,
    )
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
    // Absent defeat row remains strictly fail-closed.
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
