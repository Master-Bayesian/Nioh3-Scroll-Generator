use super::*;

fn row(mask: u16, group: u16, value: u32) -> Item {
    Item {
        mask,
        item: 1,
        level: 190,
        plus: 51,
        enhanced: false,
        lines: vec![Line {
            id: 0,
            group,
            value,
        }],
    }
}
fn pool(rows: Vec<Item>) -> Pool {
    Pool {
        current: [None; 30],
        rows,
    }
}

#[test]
fn physical_assignments_and_controlled_abort() -> Result<()> {
    let mut p = pool(vec![
        row(3, 0xaf2c, 200),
        row(3, 0x0bf9, 100),
        row(1, 0xaf2c, 3000),
        row(6144, 0xeb7a, 2),
        row(6144, 0xeb7a, 2),
        row(6144, 0xeb7a, 2),
        row(0, 0xeb7a, 800),
        row(768, 0, 0),
    ]);
    p.current[24] = Some(6);
    p.current[22] = Some(5);
    p.current[23] = Some(3);
    p.current[9] = Some(7);
    let r = solve(&p)?;
    assert_eq!(r.covered, "48");
    assert_eq!(r.hands.len(), 2);
    for h in r.hands {
        assert_eq!(h.count, "24");
        for w in h.goals {
            assert_eq!(w.picks[1], Some(h.weapon));
            assert_ne!(w.picks[0], w.picks[1]);
            assert_eq!(w.picks[8..10], [None, Some(7)]);
            assert_eq!(w.picks[11..], [Some(5), Some(3)]);
            assert_eq!(w.bonus, if h.weapon == 0 { 1004 } else { 804 });
        }
    }
    assert_eq!(
        solve_with(&p, &Catalog::load()?, Budget::empty()),
        Err(Error::Budget)
    );
    p.rows[6].mask = 6144;
    assert_eq!(solve(&p), Err(Error::BadProjection));
    Ok(())
}

#[test]
fn physical_scarcity_and_aliases() -> Result<()> {
    let mut p = pool(vec![row(3, 0, 0), row(6144, 0, 0), row(768, 0, 0)]);
    let r = solve(&p)?;
    assert_eq!(r.covered, "4");
    for winner in &r.hands[0].goals {
        assert_eq!(winner.picks[0], None);
        assert_eq!(winner.picks[1], Some(0));
        assert_eq!(winner.picks[8..10].iter().flatten().count(), 1);
        assert_eq!(winner.picks[11..].iter().flatten().count(), 1);
    }
    p.rows[0].mask = 1;
    assert_eq!(solve(&p), Err(Error::NoWeapon));
    p.rows[1].mask = 2;
    assert_eq!(solve(&p), Err(Error::BadProjection));
    p.rows[1].mask = 3;
    p.current[23] = Some(10);
    assert_eq!(solve(&p), Err(Error::BadProjection));
    Ok(())
}

#[test]
fn floor_ties_keep_the_current_item_and_two_negative_terms_reverse_order() -> Result<()> {
    let mut p = pool(vec![row(3, 0, 0), row(8, 0x0bf9, 990), row(8, 0x0bf9, 999)]);
    p.current[3] = Some(1);
    for winner in &solve(&p)?.hands[0].goals {
        assert_eq!(winner.picks[3], Some(1));
        assert_eq!(winner.factor_bits, 0.1f32.to_bits());
    }
    p.rows[1] = row(8, 0x0bf9, 1500);
    p.rows[2] = row(8, 0x0bf9, 1300);
    p.rows.push(row(16, 0x30a6, 2000));
    assert_eq!(solve(&p)?.hands[0].goals[2].picks[3], Some(2));
    p.rows[2] = row(8, 0x0bf9, u32::MAX);
    assert_eq!(solve(&p), Err(Error::Budget));
    Ok(())
}

#[test]
fn strict_guard_has_a_real_margin_and_degrades_conservatively() -> Result<()> {
    let mut box_max = [100u64, 750, 50, 400, 0, 1000, 0, 0];
    assert_eq!(Stats::pruning_u64(box_max, 1200)?, Pruning::Strict);
    assert_eq!(Stats::pruning_u64(box_max, 1201)?, Pruning::Monotone);
    box_max[1] += 1;
    assert_eq!(Stats::pruning_u64(box_max, 1200)?, Pruning::Monotone);
    box_max[1] = 1000;
    box_max[3] = 1000;
    assert_eq!(Stats::pruning_u64(box_max, 2050)?, Pruning::Equal);
    Ok(())
}

#[test]
fn reduction_on_scroll_activates_a_single_physical_member() -> Result<()> {
    let mut p = pool(vec![row(3, 0, 0), row(8, 0, 0), row(1024, 0, 0)]);
    let tables = Catalog::load()?;
    p.rows[1].item = 14145;
    p.rows[1].lines[0].id = 34437;
    assert_eq!(tables.marker(&p.rows[1]), Some(34437));
    assert_eq!(solve(&p)?.hands[0].goals[0].bonus, 0);
    p.rows[2].lines[0].group = 0x38ba;
    let r = solve(&p)?;
    assert_eq!(r.covered, "1");
    assert!(r.hands[0].goals[0].bonus > 0);
    p.rows[1].item = 42;
    assert_eq!(solve(&p)?.hands[0].goals[0].bonus, 0);
    Ok(())
}

#[test]
fn thousands_of_equivalent_yang_identities_do_not_expand_quadratically() -> Result<()> {
    let mut p = pool(vec![row(3, 0, 0)]);
    p.rows.extend((0..3000).map(|_| row(6144, 0x0bf9, 40)));
    p.current[22] = Some(2);
    p.current[23] = Some(1);
    let r = solve(&p)?;
    assert_eq!(r.covered, "8997000");
    assert!(r.extensions < 25);
    assert_eq!(r.hands[0].goals[0].picks[11..], [Some(2), Some(1)]);
    Ok(())
}

#[test]
fn dense_grace_across_eight_slots_completes_without_exponential_blowup() -> Result<()> {
    // 6 pieces per slot across 7 non-hand slots + 2 melee hands of Grace 30966.
    // Naive DFS would visit 7^8 > 5.7M subsets per discount pass.
    let mut rows = vec![row(3, 0, 0), row(3, 0x0bf9, 30)];
    rows[0].lines.push(Line {
        id: 30966,
        group: 0,
        value: 0,
    });
    rows[1].lines.push(Line {
        id: 30966,
        group: 0,
        value: 0,
    });
    for mask in [4u16, 8, 16, 32, 64, 128, 768] {
        for c in 0..6u32 {
            let mut item = row(mask, if c % 2 == 0 { 0x0bf9 } else { 0xaf2c }, 20 + c * 5);
            item.level = 200;
            item.plus = 30 + c as u16;
            item.lines.insert(
                0,
                Line {
                    id: 30966,
                    group: 0,
                    value: 0,
                },
            );
            rows.push(item);
        }
    }
    let p = pool(rows);
    let r = solve(&p)?;
    // 2 hands * 1 off-hand * 6^6 single slots * (6 * 5) accessories = 2,799,360
    assert_eq!(r.covered, "2799360");
    assert_eq!(r.hands.len(), 2);
    assert!(r.extensions < 50_000);
    Ok(())
}

#[test]
fn fixed_set_duplicate_items_in_single_slots_preserve_exact_multiplicity() -> Result<()> {
    let mut rows = vec![row(3, 0, 0)];
    // 5 copies of the same fixed-set helmet (marker 34437, item 14145) + 4 copies of chest
    for i in 0..5u32 {
        let mut helmet = row(8, 0xaf2c, i * 10);
        helmet.item = 14145;
        helmet.level = 200;
        helmet.lines.insert(
            0,
            Line {
                id: 34437,
                group: 0,
                value: 0,
            },
        );
        rows.push(helmet);
    }
    let mut scroll = row(1024, 0x38ba, 0);
    scroll.lines[0].id = 39430;
    rows.push(scroll);
    let p = pool(rows);
    let r = solve(&p)?;
    assert_eq!(r.covered, "5");
    // Best helmet (i=4 -> 40 bonus) + 2pc set bonus activated by scroll reduction (> 40)
    assert!(r.hands[0].goals[1].bonus > 40);
    assert_eq!(r.hands[0].goals[1].picks[3], Some(5));
    Ok(())
}

#[test]
fn constant_reward_preserves_duplicate_level_and_enhancement() -> Result<()> {
    let mut rows = Vec::new();
    // Deliberately give one catalog item two disjoint slot families. The
    // projection API admits that shape even though Studio will not produce it.
    for (item, mask, level, enhanced) in [
        (23175, 3, 150, false),
        (23175, 4, 100, true),
        (23175, 4, 160, true),
        (39620, 8, 120, true),
        (40824, 16, 120, true),
        (50167, 32, 120, true),
        (52711, 64, 120, true),
        (56888, 128, 120, true),
    ] {
        let mut r = row(mask, 0, 0);
        r.item = item;
        r.level = level;
        r.enhanced = enhanced;
        r.lines[0].id = 62493;
        rows.push(r);
    }
    let mut p = pool(rows);
    p.current[2] = Some(1);
    let report = solve(&p)?;
    assert_eq!(report.covered, "2");
    for goal in &report.hands[0].goals {
        assert_eq!(goal.picks[2], Some(2));
        assert_eq!(goal.bonus, 180);
    }
    Ok(())
}

#[test]
fn cap_the_unreduced_product_across_an_entire_layer() {
    let mut rows = vec![row(3, 0, 0)];
    for (mask, group) in [(8, 0x30a6), (16, 0x0fb2), (32, 0x0bf9)] {
        for i in 0..90 {
            rows.push(row(mask, group, 1000 + i));
        }
    }
    assert_eq!(solve(&pool(rows)), Err(Error::Budget));
}

#[cfg(feature = "audit")]
#[test]
fn replay_includes_seeds_and_does_not_truncate_large_inputs() -> Result<()> {
    let (report, trace) = audit::capture(&pool(vec![row(3, 0, 0)]))?;
    assert_eq!(report.covered, "1");
    assert_eq!(report.evaluated, 4);
    assert_eq!(trace.len(), 4);
    assert_eq!(
        audit::score([0, 1u64 << 32, 0, 0, 0, 0, 0, 0]).0,
        0.1f32.to_bits()
    );
    Ok(())
}

#[test]
fn scroll_grace_and_discount_can_complete_a_held_weapon_reward() -> Result<()> {
    // Numerical admission fixture, not a claim about legal drops.
    // Weapon, head and scroll plus a discount activate tier four.
    let marked = |mask| {
        let mut x = row(mask, 0, 0);
        x.lines[0].id = 0xedde;
        x
    };
    let mut p = pool(vec![
        marked(3),
        marked(8),
        marked(1024),
        row(1024, 0xaf2c, 99),
        row(16, 0x38ba, 1),
        row(6144, 0, 0),
        row(6144, 0, 0),
    ]);
    let r = solve(&p)?;
    assert_eq!(r.covered, "4");
    assert_eq!(r.hands[0].goals[1].bonus, 100);
    assert_eq!(r.hands[0].goals[1].picks[10], Some(2));
    p.rows[4].lines.clear();
    let neutral = solve(&p)?;
    assert_eq!(neutral.covered, "4");
    assert_eq!(neutral.hands[0].goals[1].bonus, 99);
    assert_eq!(neutral.hands[0].goals[1].picks[10], Some(3));
    // The same discount on the scroll is neither ignored nor doubled.
    p.rows[2].lines.push(Line {
        id: 39430,
        group: 0x38ba,
        value: 1,
    });
    let on_scroll = solve(&p)?;
    assert_eq!(on_scroll.hands[0].goals[1].bonus, 100);
    assert_eq!(on_scroll.covered, "4");
    Ok(())
}
