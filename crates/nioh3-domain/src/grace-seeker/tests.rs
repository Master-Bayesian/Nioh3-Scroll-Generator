use super::*;

const CTX: Context = Context {
    version: (3, 0, 2),
    difficulty: 4,
    item_type: 1,
};
fn sample(g: usize, k: usize) -> Record {
    let mut r = [0; EQUIPMENT_RECORD_BYTES];
    r[48] = 5;
    accept(&mut r, k, CATALOG[g]);
    r[entry(k) + 14] = 2;
    r
}

#[test]
fn same_grace_different_roll() {
    // Synthetic seed chosen to exercise a two-state cycle.
    let mut r = sample(14, 5);
    r[32..36].copy_from_slice(&28536u32.to_le_bytes());
    r[entry(5) + 12] = 0;
    let original = r;
    let s = predict(&r, CTX).unwrap();
    assert_eq!(original, r);
    assert_eq!(
        s.end(),
        End::Cycle {
            start: 1,
            period: 2
        }
    );
    assert_eq!(
        s.steps.iter().map(|x| (x.high, x.roll)).collect::<Vec<_>>(),
        [(33763, 0), (28399, 99), (10629, 99)]
    );
    assert_eq!(s.at(3).unwrap().current, CATALOG[11]);
    assert_eq!(s.at(4).unwrap().current, CATALOG[14]);
    assert_eq!(s.first(CATALOG[14]), Reach::First(0));
    assert_eq!(s.first(CATALOG[11]), Reach::First(1));
}

#[test]
fn terminal_and_unknown() {
    for (id, &grace) in CATALOG.iter().enumerate().skip(POOL_LEN) {
        let s = predict(&sample(id, 0), CTX).unwrap();
        assert_eq!(s.end(), End::Restricted);
        assert_eq!(s.first(grace), Reach::First(0));
        assert!(s.at(1).is_none());
    }
    let mut r = sample(1, 3);
    r[entry(3) + 13] = 64;
    assert_eq!(predict(&r, CTX).unwrap().end(), End::Locked);
    let s = predict_limited(&sample(14, 3), CTX, 1).unwrap();
    assert_eq!(s.end(), End::Limit);
    assert_eq!(s.first(CATALOG[11]), Reach::First(1));
    assert_eq!(s.first(CATALOG[1]), Reach::Unknown);
    assert_eq!(predict(&r[..239], CTX).unwrap_err(), Error::WrongLength);
    assert_eq!(
        predict(
            &r,
            Context {
                difficulty: 3,
                ..CTX
            }
        )
        .unwrap_err(),
        Error::UnsupportedDifficulty
    );
    assert_eq!(
        predict(
            &r,
            Context {
                version: (3, 0, 1),
                ..CTX
            }
        )
        .unwrap_err(),
        Error::UnsupportedVersion
    );
    assert_eq!(
        predict(
            &r,
            Context {
                item_type: 9,
                ..CTX
            }
        )
        .unwrap_err(),
        Error::UnsupportedItem
    );
    r[12] = 1;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::UnverifiedCounter);
    r[12] = 0;
    r[entry(3)] = 0;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::InconsistentSlot);
    let mut r = sample(2, 4);
    accept(&mut r, 1, CATALOG[3]);
    r[entry(1) + 14] = 2;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::MultipleGraces);
}

#[test]
fn all_graces_and_slots() {
    for (i, g) in CATALOG.iter().enumerate() {
        let choices = pool(*g);
        assert_eq!(
            choices.len(),
            match i {
                11 | 12 => 30,
                14 | 15 => 1,
                32.. => 0,
                _ => 29,
            }
        );
        assert!(!choices.contains(g));
        for k in 0..EFFECT_ENTRY_COUNT {
            let mut r = sample(i, k);
            r[32..36].fill(255);
            let s = predict(&r, CTX).unwrap();
            assert_eq!(s.slot, k);
            assert!(s.steps.len() <= 33);
            if let End::Cycle { start, period } = s.end() {
                assert!(period >= 2);
                assert_eq!(
                    s.at(start + period).unwrap().current,
                    s.at(start).unwrap().current
                );
                assert_eq!(
                    s.at(usize::MAX).unwrap().current,
                    s.at(start + (usize::MAX - start) % period).unwrap().current
                );
            } else {
                assert_eq!(s.end(), End::Restricted);
            }
        }
    }
}

#[test]
fn ordinary_effect_changes_draw_and_three_grace_cycle() {
    // Synthetic record with a roll above the 100 cap in the first slot.
    let mut r = sample(0, 6);
    r[48] = 4;
    r[32..36].copy_from_slice(&11961u32.to_le_bytes());
    let ctx = Context {
        item_type: 3,
        ..CTX
    };
    let before = predict(&r, ctx).unwrap();
    r[56..60].copy_from_slice(&0x1234u32.to_le_bytes());
    r[64] = 125;
    let seq = predict(&r, ctx).unwrap();
    assert_ne!(before.steps()[0].candidate, seq.steps()[0].candidate);
    assert_eq!(
        seq.end(),
        End::Cycle {
            start: 2,
            period: 3
        }
    );
    assert_eq!(
        seq.steps()
            .iter()
            .map(|s| (s.seed, s.high, s.index, s.candidate.unwrap().effect))
            .collect::<Vec<_>>(),
        [
            (3050122, 3287, Some(1), 0xBABD),
            (5214856, 56497, Some(25), 0xB1E9),
            (4991116, 17303, Some(7), 0x47EC),
            (2304949, 4375, Some(1), 0xCE68),
            (5713321, 57546, Some(25), 0xB1E9),
        ]
    );
    assert_eq!(seq.first(CATALOG[1]), Reach::First(4));
    assert_eq!(seq.first(CATALOG[3]), Reach::Unreachable);
    assert_eq!(predict_limited(&r, ctx, 5).unwrap().end(), seq.end());
}

#[test]
fn paired_graces_and_locks() {
    for (special, partner) in [(14, 11), (15, 12)] {
        let mut r = sample(special, 0);
        let ctx = Context {
            item_type: 2,
            ..CTX
        };
        assert_eq!(
            predict(&r, ctx).unwrap().steps()[0].candidate,
            Some(CATALOG[partner])
        );
        for (i, &g) in CATALOG.iter().enumerate() {
            assert_eq!(pool(g).contains(&CATALOG[special]), i == partner);
        }
        for flags in [3, 6] {
            r[66] = flags;
            let seq = predict(&r, ctx).unwrap();
            assert_eq!(seq.end(), End::Locked);
            assert_eq!(seq.steps()[0].candidate, None);
        }
    }
}

#[test]
fn rejects_invalid_inputs() {
    let mut r = sample(0, 0);
    assert_eq!(predict_limited(&r, CTX, 0).unwrap_err(), Error::ZeroLimit);
    r[48] = 3;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::UnsupportedRarity);
    r[48] = 5;
    r[66] = 0;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::InconsistentSlot);
    r[56..60].fill(0);
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::MissingGrace);
    r[66] = 2;
    assert_eq!(predict(&r, CTX).unwrap_err(), Error::InconsistentSlot);
}
