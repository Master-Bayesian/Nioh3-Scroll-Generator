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
fn robe_three_draw_replay() {
    // Anonymized blacksmith trace fixture from docs/knowledge/versions/pc-v3.00.02/blacksmith-traces.md.
    let mut r = [0; EQUIPMENT_RECORD_BYTES];
    r[48] = 5;
    r[32..36].copy_from_slice(&0x5983_0001u32.to_le_bytes());
    let slots: [(u32, u8); 7] = [
        (0x1DEF, 100),
        (0x9F5C, 95),
        (0x72FB, 95),
        (0x0ADC, 93),
        (0x2C4E, 91),
        (0x47EC, 99),
        (u32::MAX, 0),
    ];
    for (i, (id, roll)) in slots.into_iter().enumerate() {
        let a = entry(i);
        r[a + 4..a + 8].copy_from_slice(&id.to_le_bytes());
        r[a + 12] = roll;
    }
    // Grace slot 5 = Watatsumi (0x47EC, group 0x752B).
    let watatsumi = CATALOG[7];
    let tsukuyomi = CATALOG[2];
    let omoikane = CATALOG[11];
    let marici = CATALOG[30];
    r[entry(5)..entry(5) + 2].copy_from_slice(&watatsumi.group.to_le_bytes());
    r[entry(5) + 14] = 2;

    let ctx = Context {
        item_type: 3,
        ..CTX
    };
    let step1 = predict_limited(&r, ctx, 1).unwrap().steps()[0].clone();
    assert_eq!(step1.seed, 0x5a24_0f3c);
    assert_eq!(step1.high, 4834);
    assert_eq!(step1.candidate, Some(tsukuyomi));

    // Replace slot 4 with Toughness (0xBA2C, roll 99).
    let a4 = entry(4);
    r[a4 + 4..a4 + 8].copy_from_slice(&0xBA2Cu32.to_le_bytes());
    r[a4 + 12] = 99;
    let step2 = predict_limited(&r, ctx, 1).unwrap().steps()[0].clone();
    assert_eq!(step2.seed, 0x5a5c_4e86);
    assert_eq!(step2.high, 23149);
    assert_eq!(step2.candidate, Some(omoikane));

    // Accept Omoikane (0xAE01, roll 99) in slot 5.
    accept(&mut r, 5, omoikane);
    let step3 = predict_limited(&r, ctx, 1).unwrap().steps()[0].clone();
    assert_eq!(step3.seed, 0x5a83_c8a5);
    assert_eq!(step3.high, 62813);
    assert_eq!(step3.candidate, Some(marici));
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

fn unhex_record(hex: &str) -> Record {
    let mut bytes: Vec<u8> = hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    if bytes.len() == 232 {
        bytes.resize(EQUIPMENT_RECORD_BYTES, 0);
    }
    bytes.try_into().unwrap()
}

#[test]
fn hell_saw_inari_predecessor_witness_and_blacksmith_eligibility() {
    // Exact 232-byte sample from hell-saw-3ace-lv190-plus46.json
    // (SHA-256 4f90841d5e8a7edb043574abffd190e2b19e1c22f0502b057f0e984693262b37).
    const HELL_SAW_HEX: &str = "ce3ace3a0100be00be002e0000000040000015783c86010085000200832e020001004b2800000000b6e6ad000000000005000000a58100006672000004000000644a00000000000000000000552d000013bb00000a0000005e9708000000000000000000e99a000027cb00005e0000005f920400000000000000000071580000a07600002d0000005c030000000000000000000067f200004b84000032000000631f00000000000000000000cf0d0000a34f000000000000630c0200000000000000000000000000ffffffff00000000000000000000000000000000000000000000000000000000";
    let record = unhex_record(HELL_SAW_HEX);
    let slot5 = entry(5);
    assert_eq!(word(&record, slot5), 0x0DCF);
    assert_eq!(dword(&record, slot5 + 4), 0x4FA3);
    assert_eq!(record[slot5 + 12], 99);
    assert_eq!(record[slot5 + 13], 0x0C);
    assert_eq!(record[slot5 + 14], 0x02);

    let input = BlacksmithGraceCheckInput {
        item_type: 1,
        family: 0x6E73,
        rarity: record[48],
        effect_id: dword(&record, slot5 + 4) as u16,
        group: word(&record, slot5),
        roll: record[slot5 + 12],
        byte_0d: record[slot5 + 13],
        byte_0e: record[slot5 + 14],
    };
    assert_eq!(
        check_blacksmith_grace_slot(input),
        Ok(Grace {
            effect: 0x4FA3,
            group: 0x0DCF
        })
    );

    // EB61 -> 4FA3 concrete predecessor witness round-trips byte-for-byte.
    let eb61 = CATALOG[19];
    assert_eq!(eb61.effect, 0xEB61);
    let witness = blacksmith_transition_roundtrip(&record, CTX, 5, eb61)
        .unwrap()
        .expect("EB61 -> 4FA3 witness");
    assert_eq!(witness.slot, 5);
    assert_eq!(witness.predecessor, eb61);
    assert_eq!(witness.target.effect, 0x4FA3);
    assert_eq!(witness.seed, 0x29C0_A2FC);
    assert_eq!(witness.high, 55941);
    assert_eq!(witness.pool_size, 29);
    assert_eq!(witness.index, 24);
    assert!(blacksmith_predecessor_witness(&record, CTX, 5)
        .unwrap()
        .is_some());

    // All 36 catalog rows: first 32 accepted, last 4 restricted.
    for (i, &g) in CATALOG.iter().enumerate() {
        let res = check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            effect_id: g.effect,
            group: g.group,
            ..input
        });
        if i < BLACKSMITH_POOL_LEN {
            assert_eq!(res, Ok(g), "catalog index {i} ({:#x})", g.effect);
        } else {
            assert_eq!(res, Err(BlacksmithGraceIneligibility::NotInCatalog));
        }
    }

    // Paired-only transitions: F20A <-> AE01 and 1B54 <-> E121.
    assert_eq!(blacksmith_predecessors(TAJIKARAO), vec![OMOIKANE]);
    assert!(blacksmith_predecessors(OMOIKANE).contains(&TAJIKARAO));
    assert_eq!(blacksmith_predecessors(SUKUNAHIKONA), vec![OKUNINUSHI]);
    assert!(blacksmith_predecessors(OKUNINUSHI).contains(&SUKUNAHIKONA));

    // Negative controls.
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            group: 0xCFA6,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::WrongRoleOrGroup)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            byte_0e: 0x00,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::WrongRoleOrGroup)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            byte_0d: 0x4C,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::Locked)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            byte_0e: 0x03,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::SetFlagged)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            byte_0e: 0x06,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::StarFlagged)
    );
    for roll in [0u8, 98, 100] {
        assert_eq!(
            check_blacksmith_grace_slot(BlacksmithGraceCheckInput { roll, ..input }),
            Err(BlacksmithGraceIneligibility::InvalidRoll)
        );
    }
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput { rarity: 3, ..input }),
        Err(BlacksmithGraceIneligibility::UnsupportedRarity)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            item_type: 3,
            family: 0x2D32,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::UnsupportedFamily)
    );
    assert_eq!(
        check_blacksmith_grace_slot(BlacksmithGraceCheckInput {
            item_type: 9,
            family: 0,
            ..input
        }),
        Err(BlacksmithGraceIneligibility::UnsupportedFamily)
    );
}
