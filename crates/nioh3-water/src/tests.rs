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
    let mut box_max = Stats([100, 750, 50, 400, 0, 1000, 0, 0]);
    assert_eq!(box_max.pruning(1200)?, Pruning::Strict);
    assert_eq!(box_max.pruning(1201)?, Pruning::Monotone);
    box_max.0[1] += 1;
    assert_eq!(box_max.pruning(1200)?, Pruning::Monotone);
    box_max.0[1] = 1000;
    box_max.0[3] = 1000;
    assert_eq!(box_max.pruning(2050)?, Pruning::Equal);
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
