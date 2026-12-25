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
        WriterCapability::OrdinaryAndExistingDefeat,
        false,
    )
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
            ("eligible", 375),
            ("event_kind_unsupported", 30),
            ("side_path_key_unsupported", 22),
            ("already_at_cap", 50)
        ])
    );
    assert_eq!(groups.len(), 193);
    let mut rows = group(2, 38347, 0);
    assert_eq!(policy(&rows, B).unwrap_err(), Reason::Zero);
    rows[0].availability = Availability::Absent;
    rows[0].count = None;
    assert_eq!(policy(&rows, B).unwrap_err(), Reason::Absent);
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
