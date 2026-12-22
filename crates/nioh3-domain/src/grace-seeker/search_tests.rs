use super::super::{entry, EQUIPMENT_RECORD_BYTES};
use super::*;
use crate::effect::*;
use menu::Tables;

const CTX: Context = Context {
    version: (3, 0, 2),
    difficulty: 4,
    item_type: 1,
};
static RUN: AtomicBool = AtomicBool::new(false);

fn initial() -> Record {
    let mut r = [0; EQUIPMENT_RECORD_BYTES];
    r[0] = 1;
    r[48] = 4;
    r[32..36].copy_from_slice(&0x12345678u32.to_le_bytes());
    accept(&mut r, 5, CATALOG[7]);
    r[entry(5) + 14] = 2;
    for (slot, id) in [(1, 100u16), (2, 200)] {
        let a = entry(slot);
        r[a..a + 2].copy_from_slice(&id.to_le_bytes());
        r[a + 4..a + 6].copy_from_slice(&id.to_le_bytes());
        r[a + 12] = 99;
    }
    r
}

fn fixture_tables() -> (
    [u8; ITEM_ROW_BYTES],
    Vec<[u8; EFFECT_ROW_BYTES]>,
    Vec<[u8; EFFECT_GROUP_ROW_BYTES]>,
    [[u8; RARITY_ROLL_ROW_BYTES]; 5],
) {
    let mut item = [0; ITEM_ROW_BYTES];
    item[338] = 1;
    item[386] = 1;
    let mut effects = vec![[0; EFFECT_ROW_BYTES]];
    let mut groups = Vec::new();
    let rows = CATALOG.iter().map(|g| (g.effect, g.group)).chain([
        (100, 100),
        (200, 200),
        (203, 203),
        (711, 711),
        (712, 711),
        (900, 900),
        (901, 901),
    ]);
    for (id, key) in rows {
        let mut e = [0; EFFECT_ROW_BYTES];
        e[..2].copy_from_slice(&id.to_le_bytes());
        e[2..4].copy_from_slice(&key.to_le_bytes());
        let mut g = [0; EFFECT_GROUP_ROW_BYTES];
        g[12..14].copy_from_slice(&key.to_le_bytes());
        if id < 1000 && !CATALOG.iter().any(|x| x.effect == id) {
            e[28] = 0x40;
            e[88] = 1;
            e[8..10].copy_from_slice(&id.to_le_bytes());
            g[36] = 3;
            if key == 900 {
                g[104] = 1;
            }
            if key == 200 || key == 901 {
                g[84] = 1;
            }
        } else {
            g[36] = 9;
        }
        effects.push(e);
        groups.push(g);
    }
    let mut rarity = [[0; RARITY_ROLL_ROW_BYTES]; 5];
    rarity[4][32] = 100;
    (item, effects, groups, rarity)
}

fn fixture(r: &Record, cap: u8) -> Menu {
    let (item, effects, groups, rarity) = fixture_tables();
    let mut category = [0; CATEGORY_ROW_BYTES];
    category[8] = 3;
    category[32] = cap;
    category[38] = 2;
    Menu::prepare(
        &Tables {
            items: &[item],
            effects: &effects,
            groups: &groups,
            categories: &[category],
            levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
            rarity: &rarity,
        },
        r,
        CTX,
    )
    .unwrap()
}

#[test]
fn menu_checks_conflicts_caps_flags_and_context() {
    let mut r = initial();
    let menu = fixture(&r, 2);
    let choices = menu.options(&r, 1, CTX).unwrap();
    assert_eq!(
        choices
            .iter()
            .map(|x| (x.effect, x.manual))
            .collect::<Vec<_>>(),
        [(203, false), (712, false), (900, true)]
    );
    assert_eq!(choices[1].value, 712);
    assert_eq!(choices[1].group, 711);
    assert!(menu
        .options(&r, 2, CTX)
        .unwrap()
        .iter()
        .any(|x| x.effect == 901));
    assert!(fixture(&r, 1).options(&r, 1, CTX).unwrap().is_empty());
    for i in [0, 5, 7] {
        assert!(menu.options(&r, i, CTX).unwrap().is_empty());
    }
    r[entry(1) + 13] = 0x40;
    assert!(menu.options(&r, 1, CTX).unwrap().is_empty());
    r[6] = 1;
    assert_eq!(menu.options(&r, 1, CTX), Err(MenuError::Context));
}

#[test]
fn outgoing_identity_overrides_corrupt_markers() {
    let mut r = initial();
    let (mut item, effects, mut groups, rarity) = fixture_tables();
    item[340..342].copy_from_slice(&100u16.to_le_bytes());
    item[344..346].copy_from_slice(&200u16.to_le_bytes());
    let complete = Tables {
        items: &[item],
        effects: &effects,
        groups: &groups,
        categories: &[[0; CATEGORY_ROW_BYTES]],
        levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
        rarity: &rarity,
    };
    let menu = Menu::prepare(&complete, &r, CTX).unwrap();
    for slot in [1, 2] {
        assert_eq!(r[entry(slot) + 14] & 7, 0);
        assert!(menu.options(&r, slot, CTX).unwrap().is_empty());
    }
    assert_eq!(complete.editable_mask(&r, 5), Ok(0));
    groups.retain(|g| g[12] != 100);
    let tables = Tables {
        items: &[item],
        effects: &effects,
        groups: &groups,
        categories: &[[0; CATEGORY_ROW_BYTES]],
        levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
        rarity: &rarity,
    };
    assert!(!super::super::supported_family(3, 0xdead));
    assert_eq!(tables.editable_mask(&r, 5), Ok(0));
    assert!(super::super::predict(&r, CTX).is_ok());
    assert_eq!(
        Menu::prepare(&tables, &r, CTX).err(),
        Some(MenuError::MissingGroup)
    );
    r[entry(1)] = 101;
    assert_eq!(tables.editable_mask(&r, 5), Err(MenuError::MissingEffect));
}

#[test]
fn menu_rejects_unknown_family_and_unresolved_fixed_group() {
    let r = initial();
    let (mut item, effects, groups, rarity) = fixture_tables();
    let mut category = [0; CATEGORY_ROW_BYTES];
    category[8] = 3;
    category[32] = 2;
    category[38] = 2;

    // Unknown armor family must fail closed rather than assuming cap column 0.
    item[386] = 3;
    item[96..100].copy_from_slice(&0xDEADu32.to_le_bytes());
    let armor_ctx = Context {
        item_type: 3,
        ..CTX
    };
    let err = Menu::prepare(
        &Tables {
            items: &[item],
            effects: &effects,
            groups: &groups,
            categories: &[category],
            levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
            rarity: &rarity,
        },
        &r,
        armor_ctx,
    )
    .err();
    assert_eq!(err, Some(MenuError::Item));

    // Unresolved fixed effect ID must fail closed instead of zeroing fixed_mask.
    item[386] = 1;
    item[96..100].fill(0);
    item[340..342].copy_from_slice(&0x9999u16.to_le_bytes());
    let err = Menu::prepare(
        &Tables {
            items: &[item],
            effects: &effects,
            groups: &groups,
            categories: &[category],
            levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
            rarity: &rarity,
        },
        &r,
        CTX,
    )
    .err();
    assert_eq!(err, Some(MenuError::MissingEffect));
}

#[test]
fn menu_group_selection_negative_values_and_ties() {
    let r = initial();
    let (item, mut effects, mut groups, rarity) = fixture_tables();
    let mut category = [0; CATEGORY_ROW_BYTES];
    category[8] = 3;
    category[32] = 2;
    category[38] = 2;

    // Group 800 tests negative unsigned-cast ordering: -1 (0xFFFF_FFFF) beats +5 (0x0000_0005)
    // and tie keeps the first row in table order.
    let mut g800 = [0; EFFECT_GROUP_ROW_BYTES];
    g800[12..14].copy_from_slice(&800u16.to_le_bytes());
    g800[36] = 3;
    groups.push(g800);

    let mut add_eff = |id: u16, key: u16, val: i16| {
        let mut e = [0; EFFECT_ROW_BYTES];
        e[..2].copy_from_slice(&id.to_le_bytes());
        e[2..4].copy_from_slice(&key.to_le_bytes());
        e[28] = 0x40;
        e[88] = 1;
        e[8..10].copy_from_slice(&val.to_le_bytes());
        effects.push(e);
    };
    add_eff(801, 800, 5);
    add_eff(802, 800, -1);
    add_eff(803, 800, -1);

    let menu = Menu::prepare(
        &Tables {
            items: &[item],
            effects: &effects,
            groups: &groups,
            categories: &[category],
            levels: &[[0; LEVEL_CURVE_ROW_BYTES]],
            rarity: &rarity,
        },
        &r,
        CTX,
    )
    .unwrap();
    let picked = menu
        .options(&r, 1, CTX)
        .unwrap()
        .into_iter()
        .find(|x| x.group == 800)
        .unwrap();
    assert_eq!(picked.effect, 802);
    assert_eq!(picked.value, -1);
}

// Exhaustive tree without deduplication, independent of the BFS.
fn enumerate(r: Record, menu: &Menu, protected: [bool; 7], depth: usize, best: &mut [usize; 32]) {
    let step = predict_limited(&r, CTX, 1).unwrap();
    let i = CATALOG
        .iter()
        .position(|g| *g == step.steps()[0].current)
        .unwrap();
    best[i] = best[i].min(depth);
    if depth == 4 {
        return;
    }
    let mut next = r;
    accept(&mut next, 5, step.steps()[0].candidate.unwrap());
    enumerate(next, menu, protected, depth + 1, best);
    for (slot, keep) in protected.into_iter().enumerate() {
        if keep {
            continue;
        }
        for choice in menu.options(&r, slot, CTX).unwrap() {
            if choice.manual {
                continue;
            }
            let mut next = r;
            menu::apply(&mut next, slot, choice);
            enumerate(next, menu, protected, depth + 1, best);
        }
    }
}

#[test]
fn all_targets_match_exhaustive_tree_and_replay() {
    let r = initial();
    let menu = fixture(&r, 2);
    let mut branched = false;
    for mask in 0..4 {
        let mut cfg = Settings {
            max_steps: 4,
            ..Settings::default()
        };
        cfg.protected[1] = mask & 1 == 0;
        cfg.protected[2] = mask & 2 == 0;
        let mut best = [usize::MAX; 32];
        enumerate(r, &menu, cfg.protected, 0, &mut best);
        for (target, depth) in CATALOG.into_iter().zip(best) {
            let result = search(&r, CTX, target, Some(&menu), &cfg, &RUN);
            if depth == usize::MAX {
                assert!(matches!(
                    result,
                    Err(Failure::StepLimit | Failure::Unreachable)
                ));
                continue;
            }
            let path = result.unwrap();
            assert_eq!(path.len(), depth);
            let mut state = r;
            for m in path {
                match m.action {
                    Action::Grace(g) => {
                        assert_eq!(draw(&state, 5).unwrap().0.candidate, Some(g));
                        accept(&mut state, 5, g);
                    }
                    Action::Ordinary { slot, choice } => {
                        branched = true;
                        assert!(!cfg.protected[slot] && !choice.manual);
                        assert!(menu.options(&state, slot, CTX).unwrap().contains(&choice));
                        menu::apply(&mut state, slot, choice);
                    }
                }
                let step = draw(&state, 5).unwrap().0;
                assert_eq!((m.current, m.next), (step.current, step.candidate));
            }
            assert_eq!(draw(&state, 5).unwrap().0.current, target);
        }
    }
    assert!(branched);
    assert_eq!(r, initial());
}

#[test]
fn distinct_limits_and_grace_only_cycle() {
    let mut r = initial();
    let seq = super::super::predict(&r, CTX).unwrap();
    let target = CATALOG[..32]
        .iter()
        .copied()
        .find(|g| !seq.steps().iter().any(|s| s.current == *g))
        .unwrap();
    let mut cfg = Settings::default();
    let solve = |c: &Settings| search(&r, CTX, target, None, c, &RUN);
    assert_eq!(solve(&cfg), Err(Failure::Unreachable));
    assert_eq!(
        search(&r, CTX, target, None, &cfg, &AtomicBool::new(true)),
        Err(Failure::Cancelled)
    );
    cfg.max_steps = 1;
    assert_eq!(solve(&cfg), Err(Failure::StepLimit));
    cfg.max_steps = 4;
    cfg.max_states = 1;
    assert_eq!(solve(&cfg), Err(Failure::StateLimit));
    cfg.max_states = 100;
    cfg.protected[1] = false;
    assert_eq!(solve(&cfg), Err(Failure::MissingMenu));
    r[entry(5) + 13] = 0x40;
    assert_eq!(
        search(&r, CTX, target, None, &cfg, &RUN),
        Err(Failure::NoCandidate)
    );
    assert!(search(&r, CTX, CATALOG[7], None, &cfg, &RUN)
        .unwrap()
        .is_empty());
}
