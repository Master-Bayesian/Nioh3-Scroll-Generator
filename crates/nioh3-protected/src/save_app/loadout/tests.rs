mod inventory_coverage;
use super::*;
use crate::loadout::project;
use crate::Contract;
use nioh3_domain::loadout::{preset, SourceSelection, STRIDE};
use nioh3_save::{loadout::inspect, UserLayout};
use std::fs;

#[allow(clippy::unwrap_used)]
fn installed_version(exe: &std::ffi::OsStr) -> GameFileVersion {
    let (a, b, c, d) = nioh3_runtime::file_version(exe.to_str().unwrap())
        .unwrap()
        .tuple();
    GameFileVersion(a, b, c, d)
}

#[test]
fn loadout_eligibility_precedes_assignment_and_revalidation() -> Result<()> {
    use nioh3_domain::loadout::Local;
    for (role, bank, good, bad) in [
        (ItemRole::Equipment, Bank::Storage, 0u32, 0x400u32),
        (ItemRole::Scroll, Bank::ScrollMain, 0x01000000, 0),
    ] {
        let local = |flags: u32| {
            let mut payload = Payload([0; 0xe8]);
            payload.0[0] = 1;
            payload.0[24..28].copy_from_slice(&flags.to_le_bytes());
            Local {
                bank,
                index: 0,
                payload,
                worn: None,
            }
        };
        let rec = recipe(&local(good).payload, role)?;
        let bad_only = candidates(&rec, role, &[local(bad)], None)?;
        assert!(bad_only.ineligible && bad_only.targets.is_empty() && !bad_only.repaired);
        assert!(resolve(&[bad_only.targets], &[(0, 0)]).is_err());
        let exact_count = usize::from(role == ItemRole::Scroll);
        assert_eq!(
            candidates(&rec, role, &[local(bad), local(good)], None)?,
            Candidates {
                targets: vec![1],
                exact_count,
                ineligible: true,
                repaired: false
            }
        );
        assert_eq!(
            candidates(&rec, role, &[local(good)], None)?,
            Candidates {
                targets: vec![0],
                exact_count,
                ineligible: false,
                repaired: false
            }
        );
        assert!(local(bad).payload.eligible(ItemRole::SoulCore));
    }
    Ok(())
}

#[test]
fn loadout_prepare_rejects_unresolved_demand_even_with_unrelated_selection() {
    let mut review = json!({"counts":{"ambiguous":2,"eligible":1}});
    assert!(
        matches!(admit_review(&review,&json!("all"),Family::Equipment),Err(e) if e.code==Some("LOADOUT_AMBIGUOUS"))
    );
    review["counts"]["ambiguous"] = json!(0);
    assert!(admit_review(&review, &json!("equipment"), Family::Equipment).is_ok());
    assert!(admit_review(&review, &json!("scroll"), Family::Equipment).is_err());
}

fn contract() -> std::result::Result<Contract, String> {
    let mut c =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    assert!(!c.request_valid(
        &json!({"protocol":1,"id":"q","method":"runtime.loadout_index","params":{}})
    ));
    c.enable_pc30001()?;
    assert_eq!(
        c.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    Ok(c)
}
fn check(c: &Contract, method: &str, params: &Value, result: &Value) {
    let mut req = json!({"protocol":1,"id":"q","method":method,"params":params});
    assert!(c.request_valid(&req), "{method} request");
    req["params"]["plan_id"] = json!("forged");
    assert!(!c.request_valid(&req));
    let mut reply = json!({"protocol":1,"id":"q","ok":true,"result":result});
    assert!(c.response_valid(&reply), "{method} direct");
    reply["result"] = json!({"job_id":"a".repeat(32),"kind":method,"sequence":2,"state":"completed","cancellable":false,"error":null,"progress":null,"result":result});
    assert!(c.response_valid(&reply), "{method} completed");
    reply["result"]["kind"] = if method == "save.loadout_review" {
        json!("save.loadout_detail")
    } else {
        json!("save.loadout_review")
    };
    assert!(!c.response_valid(&reply), "swapped {method}");
}

#[test]
fn loadout_disposable_copy_and_shrine_projection(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (Some(path), Some(slot), Some(exe)) = (
        std::env::var_os("LOADOUT_COPY"),
        std::env::var_os("LOADOUT_PRESET"),
        std::env::var_os("NIOH3_PC30001_EXECUTABLE"),
    ) else {
        return Ok(());
    };
    let bytes = fs::read(&path)?;
    let capture = fs::read(&slot)?;
    assert_eq!(
        nioh3_save::sha256_hex(&bytes),
        "2d2217d6a302389e9629b66f8e5cc2d21ffee2cbe24c066056b08e71788572a4"
    );
    assert_eq!(
        nioh3_save::sha256_hex(&capture),
        "b777ec82a799135a47d087ca7a84ea09589e6b3d9a25291134ed3d7ac0de1650"
    );
    let pc = crate::pc30001::installed()?;
    let mut view = inspect(&bytes, SourceSelection::Active).map_err(decode_error)?;
    let c = contract()?;
    let hash = "a".repeat(64);
    let exe = Path::new(&exe);
    check(
        &c,
        "runtime.loadout_index",
        &json!({}),
        &project(&view, &json!({}), &hash, None, pc, exe)?,
    );
    let params = json!({"selection":{"kind":"active"},"snapshot_ref":hash});
    let before = project(&view, &params, &hash, None, pc, exe)?;
    check(&c, "runtime.loadout_detail", &params, &before);
    let mut donor = preset(&capture).map_err(decode_error)?;
    for (i, item) in donor.positions.iter().enumerate() {
        if let Some(p) = item {
            let active = view.active.positions[i].as_ref().ok_or("missing active")?;
            assert!(
                active.id() == p.id()
                    && active.identity() == p.identity()
                    && active.key() == p.key()
            );
            if ItemRole::at(i) == ItemRole::Scroll {
                assert!(equivalent(
                    &recipe(p, ItemRole::Scroll)?,
                    &recipe(active, ItemRole::Scroll)?
                ))
            }
        }
    }
    assert_eq!(donor.config.skills.len(), 881);
    assert_eq!(donor.config.prestige.len(), 27);
    view.selected = Some(donor.clone());
    let params = json!({"save_id":"a".repeat(32),"selection":{"kind":"preset","index":5},"snapshot_ref":hash});
    let detail = project(&view, &params, &hash, Some(&hash), pc, exe)?;
    check(&c, "save.loadout_detail", &params, &detail);
    let summary = &detail["loadout_detail"]["summary"];
    assert_eq!(summary["default_branch_skills"], 552);
    assert_eq!(summary["prestige_cost"], 11598);
    let package = &detail["loadout_detail"]["package"];
    assert!(parse(&package.to_string())? == *package);
    for (pointer, value) in [
        ("/schema", json!("nioh3-loadout/v2")),
        ("/build", json!("3.0.1.0")),
        ("/styles/0/positions/0/ref", json!("r30")),
        ("/styles/1/positions/0/code", json!(15)),
        ("/cores/0/polarity", json!("yin")),
        ("/records/0/audit/status", json!("natural")),
        ("/records/0/ref", json!("r02")),
        ("/records/0/kind", json!("scroll")),
        ("/records/0/item_id", json!(65536)),
        ("/configuration/skills/0/0", json!(0)),
    ] {
        let mut bad = package.clone();
        *bad.pointer_mut(pointer).ok_or("invalid pointer")? = value;
        assert_eq!(parse(&bad.to_string()), Err(invalid()), "{pointer}");
    }
    for key in [
        "account",
        "serial",
        "path",
        "name",
        "utc_seconds",
        "inventory_key",
        "raw",
        "operation_id",
    ] {
        let mut bad = package.clone();
        bad["records"][0]["audit"][key] = json!("forbidden");
        assert_eq!(parse(&bad.to_string()), Err(invalid()));
    }
    let mut swapped = view.clone();
    let d = swapped.selected.as_mut().ok_or("no detail")?;
    d.positions.swap(0, 10);
    assert!(project(&swapped, &params, &hash, Some(&hash), pc, exe).is_err());
    for key in [
        "account",
        "serial",
        "path",
        "name",
        "utc_seconds",
        "inventory_key",
        "record_hex",
        "snapshot_ref",
        "source_sha256",
        "operation_id",
    ] {
        assert!(!package.to_string().contains(key))
    }
    for p in donor.positions.iter_mut().flatten() {
        p.0[28..32].fill(77);
        p.0[44..48].fill(82);
    }
    for index in [10, 21] {
        let p = donor.positions[index].as_mut().ok_or("scroll")?;
        p.0[2..6].fill(163);
        p.0[20..24].fill(212);
    }
    view.headers[5].name = Some("DO_NOT_EXPORT".into());
    view.headers[5].utc_seconds = u64::MAX;
    view.selected = Some(donor);
    assert!(
        project(&view, &params, &hash, Some(&hash), pc, exe)?["loadout_detail"]["package"]
            == *package
    );
    assert!(fs::read(path)? == bytes && fs::read(slot)? == capture);
    Ok(())
}

// Same 232-byte source as scroll_completion's feedback-627 parity test.
fn feedback_627() -> Result<ScrollBytes> {
    let record = crate::scroll_completion::decode_record_hex(concat!(
        "04e610010100b400b400000000000001b700b700415bf3118000800f1ed60000",
        "efc74f0f00000000612c26000000000004040003c5ec000013b6000096000000",
        "574d0400000000000000000011370000f0df000096000000570d040000000000",
        "00000000804c000047460000120000006403000000000000000000005bbe0000",
        "53ea00000f00000064110000000000000000000053a900007a3e000050000000",
        "6417000000000000000000000000000068ce000000000000000c020000000000",
        "0000000000000000ffffffff0000000000000000000000000000000000000000",
        "0000000000000000",
    ))?;
    Ok(*record.as_bytes())
}

fn completed_scroll() -> Result<Payload> {
    let mut bytes = feedback_627()?;
    bytes[27] |= 16;
    bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
    Ok(Payload(bytes))
}

#[test]
fn loadout_feedback_627_keeps_dormant_grace_and_repairs_live_prefixes(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let source = feedback_627()?;
    let row = recipe(&Payload(source), ItemRole::Scroll)?;
    let effects = row["effects"].as_array().ok_or("effects")?;
    assert_eq!(
        effects.iter().filter(|e| occupied_scroll_effect(e)).count(),
        5
    );
    assert_eq!(effects[5]["group"], 0);
    assert_eq!(effects[5]["effect_id"], 52840);
    assert_eq!(effects[5]["role"], 0);
    let mut empty = row.clone();
    empty["effects"][5] = Value::Null;
    assert!(equivalent(&row, &empty));
    assert!(!exact_scroll(&row, &empty));
    let mut active = source;
    active[172..174].copy_from_slice(&0xA953u16.to_le_bytes());
    let sixth = recipe(&Payload(active), ItemRole::Scroll)?;
    assert!(!equivalent(&row, &sixth));
    assert!(!same_slot(&slots(&source)[5], &slots(&active)[5]));
    if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
        return Ok(());
    }
    let r = &crate::pc30001::installed()?.r;
    let rebuilt = direct_scroll(r, [0; RECORD_BYTES], &row, 1).map_err(|e| e.as_str())?;
    assert_eq!(
        crate::scroll_completion::validate_scroll_state(r, &rebuilt, false)?.occupied,
        5
    );
    let residual = &slots(&rebuilt)[5];
    assert_eq!(word(residual, 0), 0);
    assert_eq!(long(residual, 4), 52840);
    assert_eq!(residual[12], slots(&source)[5][12]);
    assert_eq!(residual[14] & 2, 0);
    assert_eq!(word(&slots(&rebuilt)[2], 0), 0xB6A5);
    let round_trip = recipe(&Payload(rebuilt), ItemRole::Scroll)?;
    assert!(equivalent(&row, &round_trip));
    assert!(!equivalent(&sixth, &round_trip));
    let clean = direct_scroll(r, [0; RECORD_BYTES], &empty, 1).map_err(|e| e.as_str())?;
    let audit = assess_direct(r, &rebuilt, &row, false);
    let control = assess_direct(r, &clean, &empty, false);
    assert_eq!(audit.legality, control.legality);
    assert_eq!(audit.reasons, control.reasons);
    Ok(())
}

#[test]
fn loadout_competing_scroll_refs_keep_fallback_in_both_orders() -> Result<()> {
    use nioh3_domain::loadout::{Local, SCROLL_EQUIPPABLE_FLAG};
    let make_local = |index: usize| -> Result<Local> {
        let mut raw = feedback_627()?;
        u32_at(&mut raw, 24, SCROLL_EQUIPPABLE_FLAG);
        u32_at(&mut raw, 32, 42 + index as u32);
        u32_at(&mut raw, 40, 100 + index as u32);
        Ok(Local {
            bank: Bank::ScrollMain,
            index,
            payload: Payload(raw),
            worn: None,
        })
    };
    let locals = [make_local(0)?, make_local(1)?];
    let mut edges = Vec::new();
    let mut exact = Vec::new();
    for name in ["r01", "r02"] {
        let mut row = recipe(&locals[0].payload, ItemRole::Scroll)?;
        row["ref"] = json!(name);
        let found = candidates(&row, ItemRole::Scroll, &locals, None)?;
        assert_eq!(found.targets, [0, 1]);
        edges.push(found.targets);
        exact.push(found.exact_count);
    }
    assert_eq!(
        resolve_candidates(&edges, &exact, &[])?,
        [Demand::Available(vec![0, 1]), Demand::Available(vec![0, 1])]
    );
    for first in 0..2 {
        for local in 0..2 {
            let assignment = resolve_candidates(&edges, &exact, &[(first, local)])?;
            assert_eq!(assignment[first], Demand::Assigned(local));
            assert_eq!(assignment[1 - first], Demand::Assigned(1 - local));
            assert_eq!(
                resolve_candidates(&edges, &exact, &[(1 - first, 1 - local), (first, local)])?,
                assignment
            );
        }
    }
    assert!(resolve_candidates(&edges, &exact, &[(0, 0), (1, 0)]).is_err());
    // Both style positions sharing one reference consume just one target.
    assert_eq!(
        resolve_candidates(&edges[..1], &exact[..1], &[])?,
        [Demand::Assigned(0)]
    );
    Ok(())
}

fn assert_creatable_scroll(row: &Value) {
    assert_eq!(row["status"], "missing", "{row}");
    assert_eq!(row["eligible"], "scroll", "{row}");
    assert_eq!(row["exclusion"], Value::Null, "{row}");
    assert_eq!(row["legality"], "unknown_legality", "{row}");
    assert_eq!(
        row["legality_reasons"],
        json!(["scroll_legality_unverifiable"]),
        "{row}"
    );
}

fn u32_at(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes())
}
fn field(tag: u32, value: &[u8]) -> Vec<u8> {
    [
        tag.to_le_bytes().as_slice(),
        &(value.len() as u32).to_le_bytes(),
        value,
    ]
    .concat()
}
fn array(tag: u32, n: usize, rows: &[u8]) -> Vec<u8> {
    field(tag, &[&(n as u32).to_le_bytes()[..], rows].concat())
}
fn rows(tag: u32, count: usize, fields: &[(u32, usize)]) -> Vec<u8> {
    let row: Vec<u8> = fields
        .iter()
        .flat_map(|&(t, n)| field(t, &vec![0; n]))
        .collect();
    array(tag, count, &row.repeat(count))
}
fn synthetic() -> std::result::Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut b = vec![0; nioh3_save::USER_SAVE_BYTES];
    b[..6].copy_from_slice(nioh3_save::USER_SAVE_MAGIC);
    for (at, v) in [
        (8, 0x3000001),
        (0x15c, 0x3000001),
        (0x14, 0x01100001),
        (0x18, 0x158),
        (0x1c, 0x900058),
    ] {
        u32_at(&mut b, at, v)
    }
    let mut at = 0x190;
    for (start, tag, len) in [
        (0x176f6e, 0xd73a7c7f, 400 * 232),
        (0x18d9fa, 0xfe422a50, 4000 * 232),
        (0x270306, 0x938a61dd, 2500 * 240),
        (0x302ad2, 0xe255e585, 348000),
        (0x357a3e, 0x7e3d5d38, 92800),
        (0x36e4ca, 0, 0),
    ] {
        let end = start - 12;
        if end > at {
            u32_at(&mut b, at, start as u32);
            u32_at(&mut b, at + 4, (end - at - 8) as u32)
        }
        if tag == 0 {
            at = end;
            break;
        }
        let a = array(tag, len, &vec![0; len]);
        b[end..start + len].copy_from_slice(&a);
        at = start + len;
    }
    let shortcut = |i: u32| {
        [
            field(0xf3ef06e4, &i.to_le_bytes()),
            array(0x9b3f0b2c, 16, &[0; 32]),
        ]
        .concat()
    };
    for part in [
        field(0xad8691ab, &201u32.to_le_bytes()),
        field(0x7bf6f8b4, &9999u64.to_le_bytes()),
        array(0xbbfb81a6, 200 * 232, &vec![0; 200 * 232]),
        field(0xf39d4f09, &[0; 4]),
        array(0x6b52db66, 2, &array(0x54b78304, 17, &[255; 68]).repeat(2)),
        array(0xab0e9943, 10, &field(0x36bfe4b6, &[255; 4]).repeat(10)),
        array(0xb9ed21b2, 2, &[shortcut(0), shortcut(1)].concat()),
        array(
            0x607e11ff,
            7,
            &[10u32, 10, 10, 10, 10, 10, 40]
                .map(u32::to_le_bytes)
                .concat(),
        ),
        array(0x3520992b, 2, &[0; 8]),
        rows(
            0x9bb231a2,
            2000,
            &[
                (0xe6a3a9b0, 2),
                (0xcc03f7b1, 1),
                (0x5e296f9c, 1),
                (0xc573e184, 2),
                (0x5ea83962, 2),
                (0x0474b37d, 8),
            ],
        ),
        rows(
            0x5b7b8239,
            200,
            &[
                (0x36b39cc7, 2),
                (0x53310fc2, 1),
                (0xa4af439b, 4),
                (0x27d63d4f, 4),
            ],
        ),
        field(0x7e4e8121, &[0; 4]),
        rows(
            0x32af52f6,
            4,
            &[
                (0xba6279e7, 2),
                (0x9fbccab5, 4),
                (0x15c9a99d, 4),
                (0x512062d6, 4),
            ],
        ),
        rows(
            0x083c1325,
            10,
            &[(0xc95973d7, 4), (0x43720f86, 4), (0xf45a73bd, 4)],
        ),
        array(0x33966e95, 0x1700, &vec![0; 0x2e00]),
        array(0xbad30588, 0x1700, &vec![0; 0x2e00]),
        field(0xde252889, &0u32.to_le_bytes()),
        field(0x74a03954, &0u32.to_le_bytes()),
        array(0x7083601d, 6, &[0; 12]),
        array(0xe6de8251, 27, &array(0x601f2285, 4, &[0; 8]).repeat(27)),
        field(0x5f81d21b, &1u32.to_le_bytes()),
        array(0xfb0387e4, 20 * 0x2fb8, &vec![0; 20 * 0x2fb8]),
        array(0x7d6ab068, STRIDE * 20, &vec![0; STRIDE * 20]),
    ] {
        b[at..at + part.len()].copy_from_slice(&part);
        at += part.len();
    }
    let start = UserLayout::Pc30001.scroll_start();
    let s = &mut b[start..start + 232];
    s[..2].copy_from_slice(&0xe604u16.to_le_bytes());
    s[15] = 2;
    s[27] = 1;
    s[48] = 4;
    u32_at(s, 20, 123);
    u32_at(s, 28, 2);
    u32_at(s, 40, 100);
    nioh3_save::patch_user_checksum(&mut b)?;
    Ok(b)
}
#[test]
fn loadout_synthetic_framing() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut b = synthetic()?;
    let view = inspect(&b, SourceSelection::Active).map_err(decode_error)?;
    assert_eq!(view.coverage, Coverage::Complete);
    b[0x18d9fa - 12] ^= 1;
    assert_eq!(
        inspect(&b, SourceSelection::Active)
            .map_err(decode_error)?
            .coverage,
        Coverage::Partial
    );
    Ok(())
}

#[test]
fn loadout_scroll_format_and_finalized_r4_repeat_review_prepare(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use nioh3_save::transaction::ProductPlanData;
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-repeat-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let mut plain = synthetic()?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "e".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let (hash, inventory) = app.current_inventory(&id)?;
    let mut view = inspect(&plain, SourceSelection::Active).map_err(decode_error)?;
    let SaveSource::Pc30001(installed) = &mut app.source else {
        return Err("engine".into());
    };
    let pc = installed.equipment;
    let recommended = pc.r.scroll_math.min_level as u16;
    // The worker's R4 seed-42 control has distinct stage-one and finalized effects.
    let tx = installed.preview(&json!({"revision":2,"playthrough":4,"level":200,
        "rarity":4,"calamity_extra":false,"seed":42}))?;
    assert_ne!(tx["effects"], tx["stage_one_effects"]);
    let (stage, _) = installed.install(&inventory, &tx, recommended, 0)?;
    let mut root_record = nioh3_save::codec::write_post_insertion_state(&stage)?;
    pc30001::Installed::write_effects(&mut root_record, &tx["effects"])?;
    let plan = crate::scroll_completion::evaluate_step(
        &pc.r,
        None,
        &root_record,
        crate::scroll_route::DEFAULT_PRESERVATION_THRESHOLD,
    )?;
    let replayed = plan.branches.first().ok_or("keep branch")?.record;
    view.active.positions[10] = Some(Payload(replayed));
    let package = project(
        &view,
        &json!({"save_id":id,"snapshot_ref":hash,"selection":{"kind":"active"}}),
        &hash,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let review = |pkg: &Value| {
        json!({"save_id":id,"source_sha256":hash,
        "scope":"all","choices":[],"package":pkg.to_string()})
    };
    let prepare = |receipt: &Value| {
        json!({"save_id":id,"source_sha256":hash,
        "review_ref":receipt["loadout_review"]["review_ref"],"selected_refs":["r01"],"family":"scroll"})
    };
    let mut custom = package.clone();
    custom["records"][0]["fields"]["completion_salt"] = json!(30);
    custom["records"][0]["effects"][0]["value"] = json!(i32::MAX);
    for field in ["revision", "rarity"] {
        let mut invalid = custom.clone();
        invalid["records"][0]["fields"][field] = json!(255);
        let receipt = app.dispatch("loadout_review", review(&invalid))?;
        let row = &receipt["loadout_review"]["rows"][0];
        assert_eq!(row["eligible"], Value::Null, "{field}: {row}");
        assert_eq!(row["exclusion"], "unsupported_item", "{field}: {row}");
        assert_eq!(
            app.dispatch("prepare_loadout_items", prepare(&receipt)),
            Err(unsupported())
        );
    }
    let receipt = app.dispatch("loadout_review", review(&custom))?;
    let row = &receipt["loadout_review"]["rows"][0];
    assert_eq!(row["eligible"], "scroll", "{row}");
    assert_eq!(row["legality"], "illegal_modded", "{row}");
    assert!(row["legality_reasons"]
        .as_array()
        .ok_or("reasons")?
        .contains(&json!("scroll_value_out_of_range")));
    app.dispatch("prepare_loadout_items", prepare(&receipt))?;

    let mut previous = None;
    for _ in 0..2 {
        let receipt = app.dispatch("loadout_review", review(&package))?;
        let rows = &receipt["loadout_review"]["rows"];
        assert_eq!(rows[0]["legality"], "verified_native", "{rows}");
        assert_eq!(rows[0]["legality_reasons"], json!([]));
        let prepared = app.dispatch("prepare_loadout_items", prepare(&receipt))?;
        let product = app
            .plans
            .remove(prepared["plan_id"].as_str().ok_or("plan")?)
            .ok_or("stored plan")?
            .save_plan
            .product
            .ok_or("product")?;
        let ProductPlanData::InstallMany { requests } = product else {
            return Err("wrong plan".into());
        };
        assert_eq!(requests.len(), 1);
        assert_eq!(slots(&requests[0].candidate_record), slots(&replayed));
        let current = (rows.clone(), requests);
        if let Some(prior) = &previous {
            assert_eq!(&current, prior);
        }
        previous = Some(current);
    }
    let receipt = app.dispatch("loadout_review", review(&package))?;
    assert_eq!(sha256_file(&path)?, hash);
    u32_at(&mut plain, UserLayout::Pc30001.scroll_start() + 40, 101);
    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    assert_eq!(
        app.dispatch("prepare_loadout_items", prepare(&receipt)),
        Err(stale())
    );
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_review_prepare_commit_and_reimport(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use nioh3_save::transaction::ProductPlanData;
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let plain = synthetic()?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "b".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let c = contract()?;
    let pc = crate::pc30001::installed()?;
    for (family, slot) in [("equipment", 0), ("scroll", 10)] {
        let before = fs::read(&path)?;
        let hash = sha256_file(&path)?;
        let init = json!({"save_id":id});
        let index = app.dispatch("loadout_index", init.clone())?;
        check(&c, "save.loadout_index", &init, &index);
        let params = json!({"save_id":id,"snapshot_ref":index["loadout_index"]["snapshot_ref"],"selection":{"kind":"active"}});
        let detail = app.dispatch("loadout_detail", params.clone())?;
        check(&c, "save.loadout_detail", &params, &detail);
        let (_, inventory) = app.current_inventory(&id)?;
        let mut view = inspect(inventory.decrypted().as_bytes(), SourceSelection::Active)
            .map_err(decode_error)?;
        let expected;
        let donor = if slot != 10 {
            let item = {
                pc.r.item
                    .rows()
                    .iter()
                    .find(|r| {
                        r[386] == 1 && pc.rules().item(crate::pc30001::word(*r, 338)).is_some()
                    })
                    .map(|r| crate::pc30001::word(r, 338))
                    .ok_or("weapon")?
            };
            let add = json!({"item_id":item,"level":150,"rarity":4,"plus":0,"effects":[]});
            let core = json!({"item_id":48491,"level":150,"rarity":4,"plus":0,"effects":[]});
            let baseline = app.prepare_character_edit(
                &json!({"save_id":id,"source_sha256":hash,"add":[add,core]}),
            )?;
            let baseline_id = baseline["plan_id"].as_str().ok_or("plan")?;
            expected = app
                .plans
                .remove(baseline_id)
                .ok_or("baseline")?
                .save_plan
                .product
                .ok_or("product")?;
            let ProductPlanData::Character { edits } = &expected else {
                return Err("wrong plan".into());
            };
            let CharacterEdit::AddEquipment { record: core, .. } = &edits[1] else {
                return Err("wrong core edit".into());
            };
            view.active.positions[22] = Some(Payload(core[..232].try_into()?));
            let CharacterEdit::AddEquipment { record, .. } = &edits[0] else {
                return Err("wrong edit".into());
            };
            Payload(record[..232].try_into()?)
        } else {
            let SaveSource::Pc30001(installed) = &mut app.source else {
                return Err("install".into());
            };
            let candidate=installed.preview(&json!({"record_type":0xe604,"revision":2,"playthrough":3,"level":200,"rarity":4,"calamity_extra":false,"seed":16867}))?;
            let recommended = installed.equipment.r.scroll_math.min_level as u16;
            let (record, _) = installed.install(&inventory, &candidate, recommended, 2)?;
            let snap = app.inventory(&id)?;
            let baseline = app.prepare_install_many(
                &id,
                snap["snapshot_id"].as_str().ok_or("snapshot")?,
                &json!([candidate]),
                recommended,
                2,
            )?;
            expected = app
                .plans
                .remove(baseline["plan_id"].as_str().ok_or("plan")?)
                .ok_or("baseline")?
                .save_plan
                .product
                .ok_or("product")?;
            Payload(nioh3_save::codec::write_post_insertion_state(&record)?)
        };
        view.active.positions[slot] = Some(donor);
        let donor = project(
            &view,
            &params,
            params["snapshot_ref"].as_str().ok_or("ref")?,
            Some(&hash),
            pc,
            Path::new(&exe),
        )?;
        let package = &donor["loadout_detail"]["package"];
        let mut review = json!({"save_id":id,"source_sha256":hash,"scope":"all","choices":[],"package":package.to_string()});
        let mut forged = package.clone();
        forged["records"][0]["serial"] = json!("123");
        let mut bad = review.clone();
        bad["package"] = json!(forged.to_string());
        assert!(app.dispatch("loadout_review", bad).is_err());
        let selected = if slot == 0 {
            vec!["r01", "r02"]
        } else {
            vec!["r01"]
        };
        let first = app.dispatch("loadout_review", review.clone())?;
        check(&c, "save.loadout_review", &review, &first);
        let receipt = &first["loadout_review"];
        assert_eq!(
            receipt["counts"]["eligible"],
            selected.len(),
            "{family} slot {slot} {receipt}"
        );
        let mut prep = json!({"save_id":id,"source_sha256":hash,"review_ref":receipt["review_ref"],"selected_refs":selected,"family":if family=="equipment"{"scroll"}else{"equipment"}});
        assert!(app.dispatch("prepare_loadout_items", prep.clone()).is_err());
        prep["family"] = json!(family);
        assert!(app.dispatch("prepare_loadout_items", prep.clone()).is_err());
        prep["review_ref"] =
            app.dispatch("loadout_review", review.clone())?["loadout_review"]["review_ref"].clone();
        app.loadout_review.as_mut().ok_or("missing review")?.expires = Instant::now();
        assert_eq!(
            app.dispatch("prepare_loadout_items", prep.clone()),
            Err(stale())
        );
        if slot == 0 {
            // Include an owned scroll between the missing weapon and core.
            // Even an explicit mixed selection must never generate two plans.
            let mut mixed = view.clone();
            mixed.active.positions[10] = Some(
                mixed
                    .inventory
                    .iter()
                    .find(|r| r.bank == Bank::ScrollMain)
                    .ok_or("scroll")?
                    .payload
                    .clone(),
            );
            let detail = project(
                &mixed,
                &params,
                params["snapshot_ref"].as_str().ok_or("ref")?,
                Some(&hash),
                pc,
                Path::new(&exe),
            )?;
            // Two distinct references compete for the sole scroll. An unrelated
            // missing weapon cannot be prepared until that ambiguity is resolved.
            let mut competing = detail["loadout_detail"]["package"].clone();
            let mut duplicate = competing["records"][1].clone();
            duplicate["ref"] = json!("r03");
            competing["records"][2]["ref"] = json!("r04");
            competing["cores"][0]["ref"] = json!("r04");
            competing["styles"][1]["positions"][10]["ref"] = json!("r03");
            competing["records"]
                .as_array_mut()
                .ok_or("records")?
                .insert(2, duplicate);
            let mut demand = review.clone();
            demand["package"] = json!(competing.to_string());
            let unresolved = app.dispatch("loadout_review", demand.clone())?;
            let rows = &unresolved["loadout_review"]["rows"];
            assert_eq!(rows[0]["eligible"], "equipment");
            assert_eq!(unresolved["loadout_review"]["counts"]["ambiguous"], 2);
            assert_eq!(unresolved["loadout_review"]["blocked"], true);
            let mut weapon = prep.clone();
            weapon["review_ref"] = unresolved["loadout_review"]["review_ref"].clone();
            weapon["selected_refs"] = json!(["r01"]);
            assert_eq!(
                app.dispatch("prepare_loadout_items", weapon.clone()),
                Err(fail("LOADOUT_AMBIGUOUS"))
            );
            assert!(app.plans.is_empty());
            demand["choices"] = json!([{"ref":"r02","choice_ref":rows[1]["choices"][0]}]);
            demand["scope"] = json!("equipment");
            let resolved = app.dispatch("loadout_review", demand.clone())?;
            check(&c, "save.loadout_review", &demand, &resolved);
            let reviewed = &resolved["loadout_review"];
            assert_eq!(reviewed["rows"][2]["exclusion"], "reserved");
            assert_eq!(reviewed["rows"][2]["choices"], json!([]));
            assert_eq!(reviewed["counts"]["ambiguous"], 0);
            assert_eq!(reviewed["blocked"], false);
            demand["scope"] = json!("scroll");
            let other = app.dispatch("loadout_review", demand)?;
            assert_ne!(
                other["loadout_review"]["review_ref"],
                reviewed["review_ref"]
            );
            assert_eq!(
                other["loadout_review"]["rows"][0]["exclusion"],
                "other_family"
            );
            assert_eq!(other["loadout_review"]["rows"][0]["eligible"], Value::Null);
            weapon["review_ref"] = other["loadout_review"]["review_ref"].clone();
            assert_eq!(
                app.dispatch("prepare_loadout_items", weapon),
                Err(unsupported())
            );
            let mut mixed_review = review.clone();
            mixed_review["package"] = json!(detail["loadout_detail"]["package"].to_string());
            let result = app.dispatch("loadout_review", mixed_review)?;
            let mut mixed_prep = prep.clone();
            mixed_prep["review_ref"] = result["loadout_review"]["review_ref"].clone();
            mixed_prep["selected_refs"] = json!(["r01", "r02", "r03"]);
            assert_eq!(
                app.dispatch("prepare_loadout_items", mixed_prep),
                Err(unsupported())
            );
            assert!(app.plans.is_empty());
        }
        prep["review_ref"] =
            app.dispatch("loadout_review", review.clone())?["loadout_review"]["review_ref"].clone();
        let plan = app.dispatch("prepare_loadout_items", prep.clone())?;
        check(&c, "save.prepare_loadout_items", &prep, &plan);
        assert!(app.dispatch("prepare_loadout_items", prep).is_err());
        let plan_id = plan["plan_id"].as_str().ok_or("missing plan")?;
        let actual = &app.plans[plan_id].save_plan;
        assert!(actual.product.as_ref() == Some(&expected));

        let host = SaveTransformHost::register(&path)?;
        let staged = match &expected {
            ProductPlanData::Character { edits } => host.edit_character(edits)?,
            ProductPlanData::InstallMany { requests } => host.install_many(requests)?,
            ProductPlanData::Edit { .. }
            | ProductPlanData::Delete { .. }
            | ProductPlanData::Install { .. }
            | ProductPlanData::EquipmentBatch { .. }
            | ProductPlanData::EquipmentUnlock { .. }
            | ProductPlanData::ShuraJade { .. }
            | ProductPlanData::LoadoutPresetWrite { .. }
            | ProductPlanData::LoadoutActiveEquip { .. }
            | ProductPlanData::Resign { .. } => return Err("unexpected plan".into()),
        };
        assert!(fs::read(&path)? == before);
        let receipt = app.commit(plan_id)?;
        assert_eq!(receipt["commit_status"], "committed");
        let backup = app
            .host()
            .backup_dir(
                receipt["details"]["backup_id"]
                    .as_str()
                    .ok_or("missing backup")?,
            )
            .join("SAVEDATA.BIN");
        assert!(fs::read(&backup)? == before);
        let after = fs::read(&path)?;
        assert!(DecryptedSave::from_container(&after)?.as_bytes() == staged.plaintext);
        app.commit(plan_id)?;
        assert!(fs::read(&path)? == after);
        assert_eq!(app.dispatch("loadout_review", review.clone()), Err(stale()));
        review["source_sha256"] = json!(sha256_file(&path)?);
        let repeat = app.dispatch("loadout_review", review)?;
        let rechecked = &repeat["loadout_review"];
        if family == "scroll" {
            // Native post-insertion state is present but not yet eligible for binding.
            assert_eq!(nioh3_save::codec::POST_INSERTION_FLAG_WORD & 0x0100_0000, 0);
            assert_eq!(rechecked["counts"]["matched"], 0);
            assert_eq!(rechecked["counts"]["storage"], 0);
            assert_eq!(rechecked["counts"]["missing"], 0);
            assert_eq!(rechecked["rows"][0]["status"], "unsupported");
            assert_eq!(rechecked["rows"][0]["exclusion"], "ineligible");
            assert_eq!(rechecked["unsupported"], json!(["r01"]));
            assert_eq!(rechecked["unchanged"], json!(["r01"]));
            let refused = json!({"save_id":id,"source_sha256":sha256_file(&path)?,"review_ref":rechecked["review_ref"],"selected_refs":["r01"],"family":"scroll"});
            assert_eq!(
                app.dispatch("prepare_loadout_items", refused),
                Err(unsupported())
            );
            assert!(fs::read(&path)? == after);
        } else {
            assert_eq!(rechecked["counts"]["matched"], selected.len());
        }
        assert_eq!(repeat["loadout_review"]["counts"]["eligible"], 0);
        assert_eq!(repeat["loadout_review"]["blocked"], false);
    }
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_capacity_aliases_and_storage() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    let mut app = SaveApplication::from_pc30001_with_contract(
        std::env::temp_dir().join(new_snapshot_id()),
        &data,
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let SaveSource::Pc30001(installed) = &mut app.source else {
        return Err("missing install".into());
    };
    let pc = installed.equipment;
    let mut bytes = synthetic()?;
    let layout = UserLayout::Pc30001;
    for i in 0..1999 {
        let off = layout.equipment(i).ok_or("slot")?;
        let record = &mut bytes[off..off + 240];
        record[..2].copy_from_slice(&48491u16.to_le_bytes());
        u32_at(record, 40, 20000 + i as u32);
        u32_at(record, 232, 17);
        u32_at(record, 236, 17);
    }
    nioh3_save::patch_user_checksum(&mut bytes)?;
    let mut view = inspect(&bytes, SourceSelection::Active).map_err(decode_error)?;
    let path = std::env::temp_dir().join("123/SAVEDATA00/SAVEDATA.BIN");
    let inventory = SaveInventory::load(&path, DecryptedSave::new(bytes.clone())?, true)?;
    view.active.positions[22] = Some(view.inventory[0].payload.clone());
    let mut target = Target {
        inventory: &inventory,
        view: &view,
        data: &data,
        installed,
        build: BUILD,
    };
    assert!(target.can_add(Family::Equipment, 1));
    assert!(!target.can_add(Family::Equipment, 2));
    let original = view.inventory[0].clone();
    let mut p = original.payload.clone();
    p.0[44] = 1;
    assert_eq!(view.bind(&p, ItemRole::SoulCore), Binding::Missing);
    p.0[44] = 0;
    p.0[28] = 1;
    assert_eq!(view.bind(&p, ItemRole::SoulCore), Binding::Unsupported);

    let hash = "a".repeat(64);
    let params = json!({"selection":{"kind":"active"},"snapshot_ref":hash});
    let mut package = project(&view, &params, &hash, Some(&hash), pc, Path::new(&exe))?
        ["loadout_detail"]["package"]
        .take();
    let mut request = json!({"save_id":"fixture","source_sha256":hash,"package":package.to_string(),"scope":"all","choices":[]});
    target.view = &view;
    let review = target.review(&request, &package)?;
    assert_eq!(review["counts"]["ambiguous"], 1);
    let choice = review["rows"][0]["choices"][1].clone();
    request["choices"] = json!([{"ref":"r01","choice_ref":choice}]);
    assert_eq!(target.review(&request, &package)?["counts"]["matched"], 1);
    request["choices"][0]["choice_ref"] = json!("b".repeat(64));
    assert!(target.review(&request, &package).is_err());
    request["choices"] = json!([]);
    let mut storage = view.clone();
    storage.inventory = vec![original];
    storage.inventory[0].bank = Bank::Storage;
    storage.inventory[0].worn = None;
    target.view = &storage;
    assert_eq!(target.review(&request, &package)?["counts"]["storage"], 1);
    let mut deficit = package.clone();
    let mut second = deficit["records"][0].clone();
    second["ref"] = json!("r02");
    deficit["records"]
        .as_array_mut()
        .ok_or("records")?
        .push(second);
    deficit["cores"][1]["ref"] = json!("r02");
    request["package"] = json!(deficit.to_string());
    let shortage = target.review(&request, &deficit)?;
    assert_eq!(shortage["counts"]["ambiguous"], 2);
    request["choices"] = json!([{"ref":"r01","choice_ref":shortage["rows"][0]["choices"][0]}]);
    let reserved = target.review(&request, &deficit)?;
    assert_eq!(reserved["rows"][1]["exclusion"], "reserved");
    assert_eq!(reserved["rows"][1]["choices"], json!([]));
    assert_eq!(reserved["counts"]["missing"], 0);
    request["choices"] = json!([]);
    request["package"] = json!(package.to_string());
    package["records"][0]["fields"]["level"] = json!(150);
    let mut partial = storage.clone();
    partial.coverage = Coverage::Partial;
    target.view = &partial;
    assert_eq!(
        target.review(&request, &package)?["rows"][0]["status"],
        "unverified_coverage"
    );
    let mut full = view.clone();
    full.inventory.push(full.inventory[0].clone());
    target.view = &full;
    assert!(!target.can_add(Family::Equipment, 1));
    u32_at(&mut bytes, layout.generation_serial() + 4, 1);
    nioh3_save::patch_user_checksum(&mut bytes)?;
    let high = SaveInventory::load(&path, DecryptedSave::new(bytes)?, true)?;
    target.view = &view;
    target.inventory = &high;
    assert!(!target.can_add(Family::Equipment, 1));
    assert!(!target.can_add(Family::Scroll, 1));
    Ok(())
}

#[test]
fn loadout_build_relevant_matching_and_closed_exclusion_reasons(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-equiv-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let plain = synthetic()?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "c".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let c = contract()?;
    let pc = crate::pc30001::installed()?;
    let hash = sha256_file(&path)?;

    // FB-07: Save active snapshot carries shortcut item_ids and only omits counts.
    let index = app.dispatch("loadout_index", json!({"save_id":id}))?;
    check(&c, "save.loadout_index", &json!({"save_id":id}), &index);
    assert!(
        index["loadout_index"]["coverage"]
            .as_array()
            .is_some_and(|arr| arr.contains(&json!("shortcut_counts_unavailable"))
                && !arr.contains(&json!("unavailable_shortcuts"))),
        "{index}"
    );
    let detail_params = json!({"save_id":id,"snapshot_ref":index["loadout_index"]["snapshot_ref"],"selection":{"kind":"active"}});
    let detail = app.dispatch("loadout_detail", detail_params.clone())?;
    check(&c, "save.loadout_detail", &detail_params, &detail);
    assert!(
        detail["loadout_detail"]["coverage"]
            .as_array()
            .is_some_and(|arr| arr.contains(&json!("shortcut_counts_unavailable"))
                && !arr.contains(&json!("unavailable_shortcuts"))),
        "{detail}"
    );

    // Build an R5 weapon with custom instance history (familiarity, appearance_id, level_before_forge, seed, roll)
    // and verify build-relevant creation succeeds as modded, and closed reasons classify scroll & equipment failures.
    let (_, inventory) = app.current_inventory(&id)?;
    let mut view =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    let weapon_id =
        pc.r.item
            .rows()
            .iter()
            .find_map(|r| {
                let wid = crate::pc30001::word(r, 338);
                (r[386] == 1 && pc.rules().item(wid).is_some()).then_some(wid)
            })
            .ok_or("weapon")?;
    let add = json!({"item_id":weapon_id,"level":180,"rarity":5,"plus":20,"effects":[]});
    let baseline =
        app.prepare_character_edit(&json!({"save_id":id,"source_sha256":hash,"add":[add]}))?;
    let baseline_id = baseline["plan_id"].as_str().ok_or("plan")?;
    let product = app
        .plans
        .remove(baseline_id)
        .ok_or("baseline")?
        .save_plan
        .product
        .ok_or("product")?;
    let nioh3_save::transaction::ProductPlanData::Character { edits } = product else {
        return Err("wrong plan".into());
    };
    let CharacterEdit::AddEquipment { mut record, .. } = edits[0].clone() else {
        return Err("wrong edit".into());
    };
    // Perturb instance-history-only fields: appearance_id, level_before_forge, familiarity, seed.
    record[2..4].copy_from_slice(&0x1234u16.to_le_bytes());
    record[8..10].copy_from_slice(&150u16.to_le_bytes());
    record[20..24].copy_from_slice(&999u32.to_le_bytes());
    record[34..36].copy_from_slice(&55555u16.to_le_bytes());
    view.active.positions[0] = Some(Payload(record[..232].try_into()?));
    view.active.positions[10] = Some(completed_scroll()?);

    let donor = project(
        &view,
        &detail_params,
        detail_params["snapshot_ref"].as_str().ok_or("ref")?,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?;
    let pkg = &donor["loadout_detail"]["package"];
    let review_params = json!({
        "save_id": id,
        "source_sha256": hash,
        "scope": "all",
        "choices": [],
        "package": pkg.to_string(),
    });
    let reviewed = app.dispatch("loadout_review", review_params.clone())?;
    check(&c, "save.loadout_review", &review_params, &reviewed);
    let rows = reviewed["loadout_review"]["rows"]
        .as_array()
        .ok_or("rows")?;
    // r01 (weapon with perturbed instance history) is eligible via build-relevant equivalence.
    assert_eq!(rows[0]["eligible"], json!("equipment"), "{reviewed}");
    assert_eq!(rows[0]["exclusion"], Value::Null, "{reviewed}");
    assert_creatable_scroll(&rows[1]);
    let readiness = &reviewed["loadout_review"]["write_readiness"];
    assert_eq!(readiness["preset_blockers"], json!(["missing_items"]));
    assert_eq!(readiness["equip_blockers"], json!(["missing_items"]));

    // The stored level fits the record even though it exceeds the natural cap.
    let mut bad_pkg = pkg.clone();
    bad_pkg["records"][0]["fields"]["level"] = json!(201);
    let bad_params = json!({
        "save_id": id,
        "source_sha256": hash,
        "scope": "all",
        "choices": [],
        "package": bad_pkg.to_string(),
    });
    let bad_reviewed = app.dispatch("loadout_review", bad_params.clone())?;
    check(&c, "save.loadout_review", &bad_params, &bad_reviewed);
    let custom = &bad_reviewed["loadout_review"]["rows"][0];
    assert_eq!(custom["eligible"], "equipment", "{custom}");
    assert_eq!(custom["exclusion"], Value::Null);
    assert_eq!(custom["legality"], "illegal_modded");
    assert!(
        custom["legality_reasons"]
            .as_array()
            .ok_or("reasons")?
            .contains(&json!("equipment_field_out_of_range")),
        "{custom}"
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_five_sample_offline_regression() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (Some(sample_dir), Some(save_src), Some(exe)) = (
        std::env::var_os("NIOH3_LOADOUT_5SAMPLE_DIR"),
        std::env::var_os("NIOH3_LOADOUT_REFERENCE_SAVE"),
        std::env::var_os("NIOH3_PC30001_EXECUTABLE"),
    ) else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-5sample-{}", new_snapshot_id()));
    let copy_path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(copy_path.parent().ok_or("directory")?)?;
    fs::copy(&save_src, &copy_path)?;
    let hash = sha256_file(&copy_path)?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let save_id = "d".repeat(32);
    app.saves.insert(save_id.clone(), copy_path.clone());
    let c = contract()?;

    let mut entries: Vec<_> = fs::read_dir(&sample_dir)?
        .filter_map(std::result::Result::ok)
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    entries.sort_by_key(|e| e.file_name());
    assert_eq!(entries.len(), 5, "expected 5 real player JSON samples");

    let mut total_records = 0usize;
    let mut total_equipment = 0usize;
    let mut total_soul_cores = 0usize;
    let mut total_scrolls = 0usize;
    let mut total_matched = 0usize;
    let mut total_storage = 0usize;
    let mut total_ambiguous = 0usize;
    let mut total_eligible = 0usize;
    let mut total_unavailable = 0usize;
    let mut sample_reports = Vec::new();
    let mut reason_histogram: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();

    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let raw = fs::read_to_string(entry.path())?;
        let parsed = parse(&raw)?;
        let records = parsed["records"].as_array().ok_or("records")?;
        let review_params = json!({
            "save_id": save_id,
            "source_sha256": hash,
            "scope": "all",
            "choices": [],
            "package": raw,
        });
        let reviewed = app.dispatch("loadout_review", review_params.clone())?;
        check(&c, "save.loadout_review", &review_params, &reviewed);
        let lr = &reviewed["loadout_review"];
        let rows = lr["rows"].as_array().ok_or("rows")?;
        assert_eq!(rows.len(), records.len());

        let mut eq_count = 0usize;
        let mut core_count = 0usize;
        let mut scroll_count = 0usize;
        let mut unavailable_rows = Vec::new();
        let mut verdict_counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();

        for (rec, row) in records.iter().zip(rows.iter()) {
            let kind = rec["kind"].as_str().unwrap_or("unknown");
            match kind {
                "equipment" => eq_count += 1,
                "soul_core" => core_count += 1,
                "scroll" => scroll_count += 1,
                _ => {}
            }
            if let Some(audit) = row["audit"].as_str() {
                *verdict_counts.entry(audit.to_string()).or_default() += 1;
            }
            let status_str = row["status"].as_str().unwrap_or("unknown");
            let is_eligible = !row["eligible"].is_null();
            if !is_eligible
                && matches!(
                    status_str,
                    "missing" | "unverified_coverage" | "unsupported"
                )
            {
                let reason = row["exclusion"].as_str().unwrap_or("none").to_string();
                *reason_histogram.entry(reason.clone()).or_default() += 1;
                let mut detail = json!({
                    "ref": row["ref"],
                    "kind": kind,
                    "item_id": rec["item_id"],
                    "status": status_str,
                    "exclusion": row["exclusion"],
                    "audit": row["audit"],
                });
                if kind == "scroll" {
                    detail["scroll_state"] = json!({
                        "rarity": rec["fields"]["rarity"],
                        "mirror_rarity": rec["fields"]["mirror_rarity"],
                        "finished": rec["fields"]["finished"],
                        "completion_salt": rec["fields"]["completion_salt"],
                        "attempts": rec["fields"]["attempts"],
                        "effect_count": rec["effects"].as_array().map(|a| a.iter().filter(|e| !e.is_null()).count()).unwrap_or(0),
                    });
                }
                unavailable_rows.push(detail);
            }
        }
        let matched = lr["counts"]["matched"].as_u64().unwrap_or(0) as usize;
        let storage = lr["counts"]["storage"].as_u64().unwrap_or(0) as usize;
        let ambiguous = lr["counts"]["ambiguous"].as_u64().unwrap_or(0) as usize;
        let eligible = lr["counts"]["eligible"].as_u64().unwrap_or(0) as usize;
        let unavailable = unavailable_rows.len();

        total_records += records.len();
        total_equipment += eq_count;
        total_soul_cores += core_count;
        total_scrolls += scroll_count;
        total_matched += matched;
        total_storage += storage;
        total_ambiguous += ambiguous;
        total_eligible += eligible;
        total_unavailable += unavailable;

        sample_reports.push(json!({
            "sample": name,
            "total": records.len(),
            "breakdown": {
                "equipment": eq_count,
                "soul_core": core_count,
                "scroll": scroll_count,
            },
            "counts": {
                "matched": matched,
                "storage": storage,
                "ambiguous": ambiguous,
                "eligible": eligible,
                "unavailable": unavailable,
            },
            "audit_verdicts": verdict_counts,
            "unavailable_rows": unavailable_rows,
        }));
    }

    let report = json!({
        "reference_save_sha256": hash,
        "totals": {
            "records": total_records,
            "equipment": total_equipment,
            "soul_core": total_soul_cores,
            "scroll": total_scrolls,
            "matched": total_matched,
            "storage": total_storage,
            "ambiguous": total_ambiguous,
            "eligible": total_eligible,
            "unavailable": total_unavailable,
        },
        "v0822_player_report_baseline": {
            "note": "Player-reported v0.8.22 results against their own save (same 5 JSON files, 140 records total)",
            "matched": 32,
            "eligible": 17,
            "unavailable": 91,
        },
        "unavailable_reason_histogram": reason_histogram,
        "samples": sample_reports,
    });
    if let Some(out) = std::env::var_os("NIOH3_LOADOUT_REPORT_OUT") {
        let out_path = Path::new(&out);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(out_path, serde_json::to_string_pretty(&report)?)?;
    }
    // Every equipment and Soul Core across all 5 samples must either match locally or be eligible
    // (or have an explicit closed exclusion reason — never null exclusion on an unavailable row).
    assert_eq!(total_records, 140);
    assert_eq!(total_equipment, 90);
    assert_eq!(total_soul_cores, 40);
    assert_eq!(total_scrolls, 10);
    assert!(
        !reason_histogram.contains_key("none"),
        "unavailable row missing closed exclusion reason: {report}"
    );
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn scroll_install_exclusion_maps_capacity_vs_non_capacity_errors(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use nioh3_save::SaveReadError;

    // 1. Direct mapping: only true capacity variants map to CapacityFull.
    for err in [
        SaveReadError::AllocationExhausted {
            kind: "scroll slot",
        },
        SaveReadError::InsufficientContiguousSlots {
            first_slot: 399,
            needed: 2,
        },
        SaveReadError::SlotOccupied { slot_index: 5 },
    ] {
        assert_eq!(scroll_install_exclusion(err), CreateExclusion::CapacityFull);
    }
    for err in [
        SaveReadError::AppendOnlyRepairRequired,
        SaveReadError::RecordTypeZero,
        SaveReadError::InvalidTransform {
            message: "bad".into(),
        },
        SaveReadError::SlotIndex { index: 500 },
        SaveReadError::SaveMagic,
    ] {
        assert_eq!(
            scroll_install_exclusion(err),
            CreateExclusion::ScrollInstallMismatch
        );
    }

    // 2. End-to-end SaveTransformHost::install_many over synthetic saves:
    //    duplicate generation serials yield AppendOnlyRepairRequired -> ScrollInstallMismatch,
    //    whereas a full 400-slot scroll bank yields AllocationExhausted -> CapacityFull.
    let tmp = std::env::temp_dir().join(format!("loadout-scroll-err-{}", new_snapshot_id()));
    let dup_path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(dup_path.parent().ok_or("directory")?)?;

    let mut dup_plain = synthetic()?;
    let start = UserLayout::Pc30001.scroll_start();
    let second = start + 232;
    let first_copy = dup_plain[start..start + 232].to_vec();
    dup_plain[second..second + 232].copy_from_slice(&first_copy);
    nioh3_save::patch_user_checksum(&mut dup_plain)?;
    fs::write(
        &dup_path,
        nioh3_save::crypto::encrypt_container(&dup_plain)?,
    )?;

    let dup_host = SaveTransformHost::register(&dup_path)?;
    let mut candidate = [0u8; 232];
    candidate.copy_from_slice(&first_copy);
    let req = InstallRequest {
        candidate_record: candidate,
        transfer_count: 1,
    };
    let Err(dup_err) = dup_host.install_many(std::slice::from_ref(&req)) else {
        return Err("duplicate serials must trigger AppendOnlyRepairRequired".into());
    };
    assert_eq!(dup_err, SaveReadError::AppendOnlyRepairRequired);
    assert_eq!(
        scroll_install_exclusion(dup_err),
        CreateExclusion::ScrollInstallMismatch
    );

    let full_path = tmp.join("123/SAVEDATA01/SAVEDATA.BIN");
    fs::create_dir_all(full_path.parent().ok_or("directory")?)?;
    let mut full_plain = synthetic()?;
    for slot in 0..400usize {
        let off = start + slot * 232;
        full_plain[off..off + 232].copy_from_slice(&first_copy);
        u32_at(&mut full_plain[off..off + 232], 20, 1000 + slot as u32);
        u32_at(&mut full_plain[off..off + 232], 28, 2 + slot as u32);
        u32_at(&mut full_plain[off..off + 232], 40, 100 + slot as u32);
    }
    nioh3_save::patch_user_checksum(&mut full_plain)?;
    fs::write(
        &full_path,
        nioh3_save::crypto::encrypt_container(&full_plain)?,
    )?;
    let full_host = SaveTransformHost::register(&full_path)?;
    let Err(full_err) = full_host.install_many(&[req]) else {
        return Err("full scroll bank must trigger AllocationExhausted".into());
    };
    assert!(matches!(
        full_err,
        SaveReadError::AllocationExhausted { .. }
    ));
    assert_eq!(
        scroll_install_exclusion(full_err),
        CreateExclusion::CapacityFull
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_golden_preset5_exact_32948_of_32976_parity(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (Some(save_path), Some(preset_path), Some(exe)) = (
        std::env::var_os("LOADOUT_COPY"),
        std::env::var_os("LOADOUT_PRESET"),
        std::env::var_os("NIOH3_PC30001_EXECUTABLE"),
    ) else {
        return Ok(());
    };
    let plain = fs::read(&save_path)?;
    let actual = fs::read(&preset_path)?;
    assert_eq!(
        nioh3_save::sha256_hex(&plain),
        "2d2217d6a302389e9629b66f8e5cc2d21ffee2cbe24c066056b08e71788572a4"
    );
    assert_eq!(
        nioh3_save::sha256_hex(&actual),
        "b777ec82a799135a47d087ca7a84ea09589e6b3d9a25291134ed3d7ac0de1650"
    );
    let tables = nioh3_pc30001::resources::LoadoutTables::load(Path::new(&exe))?;
    let pc = crate::pc30001::installed()?;
    assert_eq!(pc.r.skill_key_order(), tables.skill_order());
    assert_eq!(pc.r.prestige_key_order(), tables.prestige_order());
    assert_eq!(tables.skill_order().len(), 1191);
    assert_eq!(tables.prestige_order().len(), 36);

    let ts = u64::from_le_bytes(actual[0x2ee8..0x2ef0].try_into()?);
    let synth = nioh3_save::loadout::synthesize_active_preset_slot(
        &plain,
        "战斗准备 6",
        ts,
        Some(tables.skill_order()),
        Some(tables.prestige_order()),
    )?;

    let diffs: Vec<usize> = (0..STRIDE).filter(|&i| synth[i] != actual[i]).collect();
    let matched = STRIDE - diffs.len();
    assert_eq!(
        matched, 32_948,
        "expected exact 32,948 / 32,976 byte parity; diffs={diffs:?}"
    );
    assert_eq!(diffs.len(), 28);

    // Exact 16B uninitialized stack pad (0xE2 0xBD) in 8 empty equipment slots.
    let expected_stack_pad: [usize; 16] = [
        0x3136, 0x3137, 0x3306, 0x3307, 0x33ee, 0x33ef, 0x34d6, 0x34d7, 0x35be, 0x35bf, 0x36a6,
        0x36a7, 0x3876, 0x3877, 0x3b2e, 0x3b2f,
    ];
    for pair in expected_stack_pad.as_chunks::<2>().0 {
        assert_eq!([synth[pair[0]], synth[pair[1]]], [0x00, 0x00]);
        assert_eq!([actual[pair[0]], actual[pair[1]]], [0xe2, 0xbd]);
    }
    // Exact 8B scroll Steam32 account ID (+0x14..+0x17 on both active scrolls).
    let expected_scroll_steam32: [usize; 8] = [
        0x38dc, 0x38dd, 0x38de, 0x38df, 0x43bc, 0x43bd, 0x43be, 0x43bf,
    ];
    // Exact 4B live clan benefit state delta (rows 2 & 3).
    let expected_clan_delta: [(usize, u8, u8); 4] = [
        (0x7d0c, 0x2a, 0x2f),
        (0x7d10, 0x01, 0x00),
        (0x7d14, 0x0e, 0x2f),
        (0x7d18, 0x00, 0x01),
    ];
    for &(off, exp_synth, exp_actual) in &expected_clan_delta {
        assert_eq!(synth[off], exp_synth);
        assert_eq!(actual[off], exp_actual);
    }

    let mut expected_all = Vec::with_capacity(28);
    expected_all.extend_from_slice(&expected_stack_pad);
    expected_all.extend_from_slice(&expected_scroll_steam32);
    expected_all.extend(expected_clan_delta.iter().map(|&(off, _, _)| off));
    expected_all.sort_unstable();
    assert_eq!(diffs, expected_all);
    Ok(())
}

#[test]
fn loadout_prepare_preset_end_to_end_and_guards(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-preset-e2e-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let pc = crate::pc30001::installed()?;

    // Pick a Samurai-only melee weapon, a Ninja-only melee weapon, and a Samurai-capable head armor.
    let samurai_weapon =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 1
                    && crate::pc30001::long(*r, 0x58) != 0
                    && crate::pc30001::long(*r, 0xb0) & 0x1800 == 0x800
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("samurai weapon")?;
    let ninja_weapon =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 1
                    && crate::pc30001::long(*r, 0x58) != 0
                    && crate::pc30001::long(*r, 0xb0) & 0x1800 == 0x1000
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("ninja weapon")?;
    let samurai_head =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 3
                    && crate::pc30001::long(*r, 0x60) == 0xdf9
                    && crate::pc30001::long(*r, 0xb0) & 0x800 != 0
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("samurai head")?;

    let mut plain = synthetic()?;
    let layout = UserLayout::Pc30001;
    // Held[0]: unlocked Samurai weapon
    let h0 = layout.equipment(0).ok_or("h0")?;
    plain[h0..h0 + 2].copy_from_slice(&samurai_weapon.to_le_bytes());
    u32_at(&mut plain, h0 + 0x18, 0x0000_0080);
    u32_at(&mut plain, h0 + 0x1c, 21);
    u32_at(&mut plain, h0 + 0x28, 5001);
    u32_at(&mut plain, h0 + 0xe8, 17);
    u32_at(&mut plain, h0 + 0xec, 17);

    // Held[1]: unlocked Ninja weapon
    let h1 = layout.equipment(1).ok_or("h1")?;
    plain[h1..h1 + 2].copy_from_slice(&ninja_weapon.to_le_bytes());
    u32_at(&mut plain, h1 + 0x18, 0x0000_0080);
    u32_at(&mut plain, h1 + 0x1c, 22);
    u32_at(&mut plain, h1 + 0x28, 5002);
    u32_at(&mut plain, h1 + 0xe8, 17);
    u32_at(&mut plain, h1 + 0xec, 17);

    // Held[2]: already-locked Soul Core 48491
    let h2 = layout.equipment(2).ok_or("h2")?;
    plain[h2..h2 + 2].copy_from_slice(&48491u16.to_le_bytes());
    u32_at(&mut plain, h2 + 0x18, nioh3_save::layout::RECORD_LOCK_FLAG);
    u32_at(&mut plain, h2 + 0x1c, 23);
    u32_at(&mut plain, h2 + 0x28, 5003);
    u32_at(&mut plain, h2 + 0xe8, 17);
    u32_at(&mut plain, h2 + 0xec, 17);

    // Storage[3]: unlocked Samurai Head armor
    let st_base = layout.storehouse_equipment(&plain).ok_or("storage")?.start;
    let st3 = st_base + 3 * 232;
    plain[st3..st3 + 2].copy_from_slice(&samurai_head.to_le_bytes());
    u32_at(&mut plain, st3 + 0x18, 0x0000_0080);
    u32_at(&mut plain, st3 + 0x1c, 24);
    u32_at(&mut plain, st3 + 0x28, 5004);

    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "e".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let c = contract()?;

    // Verify capabilities emit prepare_preset and prepare_equip in save mode.
    let index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    check(&c, "save.loadout_index", &json!({"save_id": id}), &index);
    assert_eq!(
        index["loadout_index"]["capabilities"],
        json!([
            "inspect",
            "export",
            "review",
            "prepare_items",
            "prepare_preset",
            "prepare_equip"
        ])
    );
    // Runtime stays strictly inspect + export.
    let hash = sha256_file(&path)?;
    let (_, inventory) = app.current_inventory(&id)?;
    let mut view =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    let rt_index = project(&view, &json!({}), &hash, None, pc, Path::new(&exe))?;
    assert_eq!(
        rt_index["loadout_index"]["capabilities"],
        json!(["inspect", "export"])
    );

    // Build a valid LoadoutV1 referencing Held weapon (pos 0), Storage head (pos 3),
    // ScrollMain scroll (pos 10), Ninja weapon (pos 11), and Yin 6 Soul Core (pos 29, Magic=40).
    let find =
        |bank: Bank, idx: usize| -> std::result::Result<Payload, Box<dyn std::error::Error>> {
            Ok(view
                .inventory
                .iter()
                .find(|r| r.bank == bank && r.index == idx)
                .ok_or("item")?
                .payload
                .clone())
        };
    view.active.positions[0] = Some(find(Bank::Held, 0)?);
    view.active.positions[3] = Some(find(Bank::Storage, 3)?);
    view.active.positions[10] = Some(find(Bank::ScrollMain, 0)?);
    view.active.positions[11] = Some(find(Bank::Held, 1)?);
    view.active.positions[29] = Some(find(Bank::Held, 2)?);

    let detail_params = json!({"save_id": id, "snapshot_ref": index["loadout_index"]["snapshot_ref"], "selection": {"kind": "active"}});
    let projected = project(
        &view,
        &detail_params,
        index["loadout_index"]["snapshot_ref"]
            .as_str()
            .ok_or("ref")?,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?;
    let pkg = &projected["loadout_detail"]["package"];

    let review_req = json!({
        "save_id": id,
        "source_sha256": hash,
        "scope": "all",
        "choices": [],
        "package": pkg.to_string(),
    });
    let reviewed = app.dispatch("loadout_review", review_req.clone())?;
    check(&c, "save.loadout_review", &review_req, &reviewed);
    let wr = &reviewed["loadout_review"]["write_readiness"];
    assert_eq!(wr["preset_ready"], json!(true));
    assert_eq!(wr["preset_blockers"], json!([]));
    assert_eq!(wr["equip_ready"], json!(false));
    assert_eq!(wr["equip_blockers"], json!(["items_in_storage"]));
    assert_eq!(wr["empty_preset_slots"].as_array().map(Vec::len), Some(20));
    assert_eq!(wr["occupied_positions_count"], json!(5));
    assert_eq!(wr["resolved_held_count"], json!(3));
    assert_eq!(wr["resolved_storage_count"], json!(1));
    assert_eq!(wr["resolved_scroll_count"], json!(1));
    assert_eq!(wr["already_locked_count"], json!(1));
    assert_eq!(wr["to_lock_count"], json!(4));

    // Invalid preset name rejected with LOADOUT_PRESET_NAME_INVALID (never invalid_request).
    let bad_name_req = json!({
        "save_id": id,
        "source_sha256": hash,
        "review_ref": reviewed["loadout_review"]["review_ref"],
        "preset_index": 2,
        "preset_name": "bad\u{202e}bidi",
        "lock_referenced_items": true,
    });
    assert_eq!(
        app.dispatch("prepare_loadout_preset", bad_name_req),
        Err(fail("LOADOUT_PRESET_NAME_INVALID"))
    );

    // Re-review and prepare into empty slot 2.
    let reviewed = app.dispatch("loadout_review", review_req.clone())?;
    let prep_req = json!({
        "save_id": id,
        "source_sha256": hash,
        "review_ref": reviewed["loadout_review"]["review_ref"],
        "preset_index": 2,
        "preset_name": "  我的预设 3  ",
        "lock_referenced_items": true,
    });
    let plan = app.dispatch("prepare_loadout_preset", prep_req.clone())?;
    check(&c, "save.prepare_loadout_preset", &prep_req, &plan);
    assert_eq!(plan["kind"], json!("edit"));
    let preview = &plan["preview"]["loadout_preset"];
    assert_eq!(preview["preset_index"], json!(2));
    assert_eq!(preview["preset_name"], json!("我的预设 3"));
    assert_eq!(preview["positions_written"], json!(5));
    assert_eq!(preview["distinct_items"], json!(5));
    assert_eq!(preview["held_items"], json!(3));
    assert_eq!(preview["storage_items"], json!(1));
    assert_eq!(preview["scroll_items"], json!(1));
    assert_eq!(preview["items_newly_locked"], json!(4));
    assert_eq!(preview["items_already_locked"], json!(1));
    assert_eq!(preview["profile_source"], json!("target_save"));

    // Single-use review_ref: second prepare must fail with LOADOUT_STALE.
    assert_eq!(
        app.dispatch("prepare_loadout_preset", prep_req),
        Err(stale())
    );

    // Commit atomically and verify index/detail round-trip + occupied refusal.
    let plan_id = plan["plan_id"].as_str().ok_or("plan_id")?;
    let receipt = app.commit(plan_id)?;
    assert_eq!(receipt["commit_status"], json!("committed"));

    let after_hash = sha256_file(&path)?;
    let after_index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    check(
        &c,
        "save.loadout_index",
        &json!({"save_id": id}),
        &after_index,
    );
    assert_eq!(
        after_index["loadout_index"]["presets"][2]["occupied"],
        json!(true)
    );
    assert_eq!(
        after_index["loadout_index"]["presets"][2]["name"],
        json!("我的预设 3")
    );
    let after_detail_req = json!({
        "save_id": id,
        "snapshot_ref": after_index["loadout_index"]["snapshot_ref"],
        "selection": {"kind": "preset", "index": 2},
    });
    let after_detail = app.dispatch("loadout_detail", after_detail_req.clone())?;
    check(&c, "save.loadout_detail", &after_detail_req, &after_detail);
    assert_eq!(
        after_detail["loadout_detail"]["bindings"]
            .as_array()
            .map(Vec::len),
        Some(5)
    );

    // Re-review on updated save: slot 2 no longer empty, all 5 items now locked (to_lock_count == 0).
    let mut after_review_req = review_req.clone();
    after_review_req["source_sha256"] = json!(after_hash);
    let after_reviewed = app.dispatch("loadout_review", after_review_req)?;
    let after_wr = &after_reviewed["loadout_review"]["write_readiness"];
    assert_eq!(after_wr["already_locked_count"], json!(5));
    assert_eq!(after_wr["to_lock_count"], json!(0));
    assert!(!after_wr["empty_preset_slots"]
        .as_array()
        .ok_or("empty slots")?
        .contains(&json!(2)));

    // Attempting to write into occupied slot 2 fails closed with LOADOUT_PRESET_OCCUPIED.
    let occ_req = json!({
        "save_id": id,
        "source_sha256": after_hash,
        "review_ref": after_reviewed["loadout_review"]["review_ref"],
        "preset_index": 2,
        "preset_name": "overwrite",
        "lock_referenced_items": true,
    });
    assert_eq!(
        app.dispatch("prepare_loadout_preset", occ_req),
        Err(fail("LOADOUT_PRESET_OCCUPIED"))
    );

    // Style mismatch (Samurai-only weapon in Ninja slot 11) sets ineligible_items and blocks prepare.
    let mut mismatch_view = view.clone();
    mismatch_view.active.positions = Default::default();
    mismatch_view.active.positions[11] = Some(find(Bank::Held, 0)?); // Samurai-only weapon in Ninja slot!
    let mismatch_pkg = project(
        &mismatch_view,
        &detail_params,
        index["loadout_index"]["snapshot_ref"]
            .as_str()
            .ok_or("ref")?,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let mismatch_review = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id,
            "source_sha256": after_hash,
            "scope": "all",
            "choices": [],
            "package": mismatch_pkg.to_string(),
        }),
    )?;
    assert_eq!(
        mismatch_review["loadout_review"]["write_readiness"]["preset_ready"],
        json!(false)
    );
    assert_eq!(
        mismatch_review["loadout_review"]["write_readiness"]["preset_blockers"],
        json!(["ineligible_items"])
    );
    assert_eq!(
        app.dispatch(
            "prepare_loadout_preset",
            json!({
                "save_id": id,
                "source_sha256": after_hash,
                "review_ref": mismatch_review["loadout_review"]["review_ref"],
                "preset_index": 4,
                "preset_name": "bad_style",
                "lock_referenced_items": true,
            }),
        ),
        Err(fail("LOADOUT_MISSING_ITEMS"))
    );

    // Contract accepts save.prepare_loadout_equip (Scope 1) and strictly rejects runtime write methods and extra fields.
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "q", "method": "save.prepare_loadout_preset",
        "params": {
            "save_id": id, "source_sha256": after_hash, "review_ref": "a".repeat(64),
            "preset_index": 0, "preset_name": "ok", "lock_referenced_items": false
        }
    })));
    assert!(c.request_valid(&json!({
        "protocol": 1, "id": "q", "method": "save.prepare_loadout_equip",
        "params": {
            "save_id": id, "source_sha256": after_hash, "review_ref": "a".repeat(64)
        }
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "q2", "method": "save.prepare_loadout_equip",
        "params": {
            "save_id": id, "source_sha256": after_hash, "review_ref": "a".repeat(64),
            "lock_equipped_items": true
        }
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "q", "method": "runtime.prepare_loadout_preset",
        "params": {}
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "q3", "method": "runtime.prepare_loadout_equip",
        "params": {}
    })));

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_candidates_unify_soul_core_and_scroll_preset_eligibility() -> Result<()> {
    use nioh3_domain::loadout::Local;
    for (role, bank, good, bad) in [
        (ItemRole::SoulCore, Bank::Held, 0x80u32, 0x480u32),
        (
            ItemRole::Scroll,
            Bank::ScrollMain,
            0x0100_0000u32,
            0x0100_0400u32,
        ),
    ] {
        let mk = |index: usize, flags: u32, key: u32, id64: u32| {
            let mut payload = Payload([0; 0xe8]);
            payload.0[0..2].copy_from_slice(&48491u16.to_le_bytes());
            payload.0[24..28].copy_from_slice(&flags.to_le_bytes());
            payload.0[28..32].copy_from_slice(&key.to_le_bytes());
            payload.0[40..44].copy_from_slice(&id64.to_le_bytes());
            Local {
                bank,
                index,
                payload,
                worn: None,
            }
        };
        let purified = mk(0, good, 10, 1001);
        let unpurified = mk(1, bad, 11, 1002);
        let rec = recipe(&purified.payload, role)?;

        // Unpurified + purified duplicate resolves unambiguously to the purified copy.
        let Candidates {
            targets: edges,
            ineligible: inactive,
            repaired,
            ..
        } = candidates(&rec, role, &[unpurified.clone(), purified.clone()], None)?;
        assert_eq!(edges, vec![1]);
        assert!(inactive);
        assert!(!repaired);
        let assigned = resolve(&[edges], &[]).map_err(decode_error)?;
        assert_eq!(assigned, vec![Demand::Assigned(1)]);

        // Unpurified alone is classified ineligible (never equivalent_local_recipe).
        let only_bad = candidates(&rec, role, &[unpurified], None)?;
        assert!(only_bad.targets.is_empty());
        assert!(only_bad.ineligible);
        assert!(!only_bad.repaired);
    }
    Ok(())
}

#[test]
fn loadout_readonly_index_and_detail_preserve_pending_review_token(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-h1-token-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let pc = crate::pc30001::installed()?;

    let mut plain = synthetic()?;
    let layout = UserLayout::Pc30001;
    let h0 = layout.equipment(0).ok_or("h0")?;
    plain[h0..h0 + 2].copy_from_slice(&48491u16.to_le_bytes());
    u32_at(&mut plain, h0 + 0x18, 0x0000_0080);
    u32_at(&mut plain, h0 + 0x1c, 31);
    u32_at(&mut plain, h0 + 0x28, 6001);
    u32_at(&mut plain, h0 + 0xe8, 17);
    u32_at(&mut plain, h0 + 0xec, 17);
    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "f".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let hash = sha256_file(&path)?;
    let index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let (_, inventory) = app.current_inventory(&id)?;
    let mut view =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    view.active.positions = Default::default();
    view.active.positions[22] = Some(
        view.inventory
            .iter()
            .find(|r| r.bank == Bank::Held && r.index == 0)
            .ok_or("core")?
            .payload
            .clone(),
    );
    let snap_ref = index["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snapshot_ref")?;
    let pkg = project(
        &view,
        &json!({"save_id": id, "snapshot_ref": snap_ref, "selection": {"kind": "active"}}),
        snap_ref,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();

    // H1 regression: loadout_review -> loadout_index -> loadout_detail -> prepare_loadout_preset must succeed.
    let reviewed = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id,
            "source_sha256": hash,
            "scope": "all",
            "choices": [],
            "package": pkg.to_string(),
        }),
    )?;
    let review_ref = reviewed["loadout_review"]["review_ref"]
        .as_str()
        .ok_or("review_ref")?
        .to_string();
    let idx2 = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let snap2 = idx2["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap2")?;
    let _detail2 = app.dispatch(
        "loadout_detail",
        json!({
            "save_id": id,
            "snapshot_ref": snap2,
            "selection": {"kind": "active"},
        }),
    )?;

    let prep_req = json!({
        "save_id": id,
        "source_sha256": hash,
        "review_ref": review_ref,
        "preset_index": 0,
        "preset_name": "H1 Keep Token",
        "lock_referenced_items": true,
    });
    let plan = app.dispatch("prepare_loadout_preset", prep_req.clone())?;
    assert_eq!(plan["kind"], json!("edit"));
    assert_eq!(
        plan["preview"]["loadout_preset"]["preset_name"],
        json!("H1 Keep Token")
    );

    // Single-use consumption still enforced: 2nd prepare with the same review_ref returns LOADOUT_STALE.
    assert_eq!(
        app.dispatch("prepare_loadout_preset", prep_req),
        Err(stale())
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_review_unpurified_soul_core_matches_preset_eligibility(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-m1-core-{}", new_snapshot_id()));
    let path_both = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    let path_only_unpurified = tmp.join("123/SAVEDATA01/SAVEDATA.BIN");
    fs::create_dir_all(path_both.parent().ok_or("dir")?)?;
    fs::create_dir_all(path_only_unpurified.parent().ok_or("dir")?)?;
    let pc = crate::pc30001::installed()?;
    let layout = UserLayout::Pc30001;

    // Build a template Soul Core record (48491) in Held[0] (unpurified) and Held[1] (purified).
    let mut plain_both = synthetic()?;
    let h0 = layout.equipment(0).ok_or("h0")?;
    let h1 = layout.equipment(1).ok_or("h1")?;
    let core = crate::equipment_rules::new_equipment_for(
        &root.join("data"),
        &json!({"item_id":48491,"level":150,"rarity":4,"plus":0,"effects":[]}),
        Some(pc),
    )?;
    for (off, flags, key, id64) in [
        (h0, 0x0000_0480u32, 41u32, 7001u32),
        (h1, 0x0000_0080, 42, 7002),
    ] {
        let mut record = build_equipment_record(&[0; 240], &core, key, id64)?;
        // Use an explicit custom level to make the legality finding deterministic.
        record[6..8].copy_from_slice(&201u16.to_le_bytes());
        plain_both[off..off + 240].copy_from_slice(&record);
        u32_at(&mut plain_both, off + 0x18, flags);
        u32_at(&mut plain_both, off + 0xe8, 17);
        u32_at(&mut plain_both, off + 0xec, 17);
    }
    nioh3_save::patch_user_checksum(&mut plain_both)?;
    fs::write(
        &path_both,
        nioh3_save::crypto::encrypt_container(&plain_both)?,
    )?;

    // Build a second save containing ONLY the unpurified Soul Core in Held[0].
    let mut plain_only = plain_both.clone();
    plain_only[h1..h1 + 240].fill(0);
    nioh3_save::patch_user_checksum(&mut plain_only)?;
    fs::write(
        &path_only_unpurified,
        nioh3_save::crypto::encrypt_container(&plain_only)?,
    )?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id_both = "1".repeat(32);
    let id_only = "2".repeat(32);
    app.saves.insert(id_both.clone(), path_both.clone());
    app.saves
        .insert(id_only.clone(), path_only_unpurified.clone());

    let hash_both = sha256_file(&path_both)?;
    let idx = app.dispatch("loadout_index", json!({"save_id": id_both}))?;
    let snap = idx["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap")?;
    let (_, inv_both) = app.current_inventory(&id_both)?;
    let mut view =
        inspect(inv_both.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    view.active.positions = Default::default();
    view.active.positions[22] = Some(
        view.inventory
            .iter()
            .find(|r| r.bank == Bank::Held && r.index == 1)
            .ok_or("purified core")?
            .payload
            .clone(),
    );
    let pkg = project(
        &view,
        &json!({"save_id": id_both, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash_both),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();

    // Case 1: 1 unpurified + 1 purified equivalent Soul Core -> auto-selects purified, zero ambiguity, preset_ready.
    let rev_both = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id_both,
            "source_sha256": hash_both,
            "scope": "all",
            "choices": [],
            "package": pkg.to_string(),
        }),
    )?;
    assert_eq!(rev_both["loadout_review"]["counts"]["ambiguous"], json!(0));
    assert_eq!(rev_both["loadout_review"]["counts"]["matched"], json!(1));
    assert_eq!(
        rev_both["loadout_review"]["rows"][0]["status"],
        json!("equivalent_local_recipe")
    );
    assert_eq!(
        rev_both["loadout_review"]["write_readiness"]["preset_ready"],
        json!(true)
    );
    assert_eq!(
        rev_both["loadout_review"]["write_readiness"]["preset_blockers"],
        json!([])
    );

    // A clean copy can be created, but the local core still cannot be bound.
    let hash_only = sha256_file(&path_only_unpurified)?;
    let rev_only = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id_only,
            "source_sha256": hash_only,
            "scope": "all",
            "choices": [],
            "package": pkg.to_string(),
        }),
    )?;
    assert_eq!(rev_only["loadout_review"]["counts"]["matched"], json!(0));
    let row = &rev_only["loadout_review"]["rows"][0];
    assert_eq!(row["status"], "missing", "{row}");
    assert_eq!(row["eligible"], "equipment", "{row}");
    assert_eq!(row["exclusion"], Value::Null);
    assert_eq!(row["legality"], "illegal_modded");
    let reasons = row["legality_reasons"].as_array().ok_or("reasons")?;
    assert!(reasons.contains(&json!("equipment_field_out_of_range")));
    assert!(reasons.contains(&json!("local_unpurified_skipped")));
    let readiness = &rev_only["loadout_review"]["write_readiness"];
    assert_eq!(readiness["equip_all_ready"], false);
    assert_eq!(readiness["equip_all_blockers"], json!(["ineligible_items"]));
    assert_eq!(readiness["equip_blockers"], json!(["missing_items"]));
    assert_eq!(
        rev_only["loadout_review"]["write_readiness"]["preset_ready"],
        json!(false)
    );
    assert_eq!(
        rev_only["loadout_review"]["write_readiness"]["preset_blockers"],
        json!(["ineligible_items"])
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_create_missing_two_star_soul_core_sets_reroll_count_and_audits_natural(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-2star-core-{}", new_snapshot_id()));
    let donor_path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    let target_path = tmp.join("123/SAVEDATA01/SAVEDATA.BIN");
    fs::create_dir_all(donor_path.parent().ok_or("dir")?)?;
    fs::create_dir_all(target_path.parent().ok_or("dir")?)?;

    let pc = crate::pc30001::installed()?;
    let layout = UserLayout::Pc30001;
    const CORE_ID: u16 = 0xD7A6;
    const LEVEL: u16 = 189;
    let tpl = pc.r.item(CORE_ID).map_err(HostError::rejected)?;
    let innates = nioh3_pc30001::equipment_rules::innate(tpl);
    let item = pc.rules().item(CORE_ID).ok_or("core rules item")?;

    let mut used_groups = vec![
        crate::pc30001::word(pc.r.effect(innates[0]).map_err(HostError::rejected)?, 2),
        crate::pc30001::word(pc.r.effect(innates[1]).map_err(HostError::rejected)?, 2),
    ];
    let mut used_cats: Vec<u16> = used_groups
        .iter()
        .map(|&g| {
            pc.r.group(g)
                .map(|r| crate::pc30001::word(r, 36) & 63)
                .map_err(HostError::rejected)
        })
        .collect::<Result<_>>()?;
    let mut pick = |want_star: bool| -> Result<u16> {
        for cand in pc.rules().random_pool(item, 5) {
            let row = pc.r.effect(cand.effect_id).map_err(HostError::rejected)?;
            let is_star = row[0x20] & 8 != 0;
            if is_star != want_star || crate::pc30001::long(row, 0x1C) & 0x200 != 0 {
                continue;
            }
            let g = crate::pc30001::word(row, 2);
            let c = crate::pc30001::word(pc.r.group(g).map_err(HostError::rejected)?, 36) & 63;
            if used_groups.contains(&g) || used_cats.contains(&c) {
                continue;
            }
            used_groups.push(g);
            used_cats.push(c);
            return Ok(cand.effect_id);
        }
        Err(unsupported())
    };
    let star1 = pick(true)?;
    let star2 = pick(true)?;
    let plain1 = pick(false)?;

    // Build a Shrine-rerolled 2-star R5 Soul Core (rc = 73) in donor Held[0].
    let mut donor_plain = synthetic()?;
    let h0 = layout.equipment(0).ok_or("h0")?;
    let mut core = [0u8; 240];
    core[..2].copy_from_slice(&CORE_ID.to_le_bytes());
    core[2..4].copy_from_slice(&CORE_ID.to_le_bytes());
    core[4..6].copy_from_slice(&1u16.to_le_bytes());
    core[6..8].copy_from_slice(&LEVEL.to_le_bytes());
    core[8..10].copy_from_slice(&LEVEL.to_le_bytes());
    core[0x0C..0x0E].copy_from_slice(&73u16.to_le_bytes());
    u32_at(&mut core, 0x18, 0x0000_0082);
    u32_at(&mut core, 0x1C, 50);
    u32_at(&mut core, 0x20, 0x1234_0001);
    u32_at(&mut core, 0x28, 7050);
    core[0x30] = 5;
    for entry in core[0x34..0xDC].as_chunks_mut::<24>().0 {
        entry[4..8].fill(0xFF);
    }
    let renorm_level = nioh3_pc30001::equipment_rules::Grade::new(5)
        .map_err(HostError::rejected)?
        .value_level(LEVEL);
    for (idx, (eff_id, roll, fixed, star)) in [
        (innates[0], 100u8, true, false),
        (innates[1], 100u8, true, false),
        (star1, 95u8, false, true),
        (star2, 96u8, false, true),
        (plain1, 97u8, false, false),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = &mut core[0x34 + 24 * idx..][..24];
        let norm =
            pc.r.normalize_slot(eff_id, roll, renorm_level, false, false)
                .map_err(HostError::rejected)?;
        slot[..2].copy_from_slice(&norm.group.to_le_bytes());
        slot[4..8].copy_from_slice(&u32::from(eff_id).to_le_bytes());
        slot[8..12].copy_from_slice(&(norm.value as u32).to_le_bytes());
        slot[12] = roll;
        slot[13] = (norm.category & 0x3F) | if fixed { 0x40 } else { 0 };
        slot[14] = if star { 4 } else { 0 };
    }
    u32_at(&mut core, 0xE8, 17);
    u32_at(&mut core, 0xEC, 17);
    assert_eq!(pc.audit(&core, false)["verdict"], "natural");
    donor_plain[h0..h0 + 240].copy_from_slice(&core);
    nioh3_save::patch_user_checksum(&mut donor_plain)?;
    fs::write(
        &donor_path,
        nioh3_save::crypto::encrypt_container(&donor_plain)?,
    )?;

    // Target save has an empty Held bank so Loadout must create the missing 2-star Soul Core.
    let target_plain = synthetic()?;
    fs::write(
        &target_path,
        nioh3_save::crypto::encrypt_container(&target_plain)?,
    )?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let donor_id = "3".repeat(32);
    let target_id = "4".repeat(32);
    app.saves.insert(donor_id.clone(), donor_path.clone());
    app.saves.insert(target_id.clone(), target_path.clone());

    let donor_hash = sha256_file(&donor_path)?;
    let idx = app.dispatch("loadout_index", json!({"save_id": donor_id}))?;
    let snap = idx["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap")?;
    let (_, donor_inv) = app.current_inventory(&donor_id)?;
    let mut donor_view =
        inspect(donor_inv.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    donor_view.active.positions = Default::default();
    donor_view.active.positions[22] = Some(
        donor_view
            .inventory
            .iter()
            .find(|r| r.bank == Bank::Held && r.index == 0)
            .ok_or("donor core")?
            .payload
            .clone(),
    );
    let pkg = project(
        &donor_view,
        &json!({"save_id": donor_id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&donor_hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();

    // Review on empty target -> missing & eligible for equipment creation.
    let target_hash = sha256_file(&target_path)?;
    let review = app.dispatch(
        "loadout_review",
        json!({
            "save_id": target_id,
            "source_sha256": target_hash,
            "scope": "all",
            "choices": [],
            "package": pkg.to_string(),
        }),
    )?;
    assert_eq!(review["loadout_review"]["counts"]["missing"], json!(1));
    assert_eq!(review["loadout_review"]["counts"]["eligible"], json!(1));
    assert_eq!(
        review["loadout_review"]["rows"][0]["eligible"],
        json!("equipment")
    );

    // Prepare & commit missing Soul Core creation via Loadout manual branch.
    let plan = app.dispatch(
        "prepare_loadout_items",
        json!({
            "save_id": target_id,
            "source_sha256": target_hash,
            "review_ref": review["loadout_review"]["review_ref"],
            "selected_refs": ["r01"],
            "family": "equipment",
        }),
    )?;
    let plan_id = plan["plan_id"].as_str().ok_or("plan_id")?;
    let receipt = app.commit(plan_id)?;
    assert_eq!(receipt["commit_status"], "committed");

    // Verify created Soul Core bytes: +0x0C == 1, equivalent() passes, and PC3 audit is natural!
    let after_bytes = DecryptedSave::from_container(&fs::read(&target_path)?)?;
    let created = equipment_record(after_bytes.as_bytes(), 0).map_err(HostError::from_save)?;
    assert_eq!(crate::pc30001::word(created, 0x0C), 1);
    let created_payload = Payload(created[..RECORD_BYTES].try_into()?);
    assert!(equivalent(
        &pkg["records"][0],
        &recipe(&created_payload, ItemRole::SoulCore)?
    ));
    let created_audit = pc.audit(created, false);
    assert_eq!(created_audit["verdict"], "natural", "{created_audit}");
    assert_eq!(created_audit["natural"], true);
    assert_eq!(created_audit["findings"], json!([]));
    assert_eq!(created_audit["unverified"], json!([]));

    // Re-reviewing target save now matches the newly created Soul Core as natural & preset-ready.
    let target_hash_after = sha256_file(&target_path)?;
    let rechecked = app.dispatch(
        "loadout_review",
        json!({
            "save_id": target_id,
            "source_sha256": target_hash_after,
            "scope": "all",
            "choices": [],
            "package": pkg.to_string(),
        }),
    )?;
    assert_eq!(rechecked["loadout_review"]["counts"]["matched"], json!(1));
    assert_eq!(rechecked["loadout_review"]["counts"]["missing"], json!(0));
    assert_eq!(
        rechecked["loadout_review"]["rows"][0]["status"],
        json!("equivalent_local_recipe")
    );
    assert_eq!(
        rechecked["loadout_review"]["rows"][0]["audit"],
        json!("natural")
    );
    assert_eq!(
        rechecked["loadout_review"]["write_readiness"]["preset_ready"],
        json!(true)
    );
    assert_eq!(
        rechecked["loadout_review"]["rows"][0]["markers_repaired"],
        json!(false)
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_dirty_marker_accessory_clean_rebuild_and_preset_chain(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-dirty-marker-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("dir")?)?;

    let pc = crate::pc30001::installed()?;
    let layout = UserLayout::Pc30001;
    let c = contract()?;

    // Pick a real non-set R5 accessory, a real Grace effect, and two ordinary effects with distinct groups/categories.
    let accessory_id =
        pc.r.item
            .rows()
            .iter()
            .find_map(|row| {
                let id = crate::pc30001::word(row, 338);
                (row[0x182] == 3
                    && crate::pc30001::long(row, 96) == 0x2d32
                    && crate::pc30001::word(row, 0x154) == 0
                    && pc.rules().item(id).is_some())
                .then_some(id)
            })
            .ok_or("accessory")?;
    let template = pc.r.item(accessory_id).map_err(HostError::rejected)?;
    let grace_id =
        pc.r.effect
            .rows()
            .iter()
            .find_map(|row| {
                let id = crate::pc30001::word(row, 0);
                (id != 0
                    && crate::pc30001::long(row, 0x1C) & 2 != 0
                    && pc
                        .classify_effect_role(template, id)
                        .is_ok_and(|(r, _)| r == nioh3_save::character::SlotRole::Grace))
                .then_some(id)
            })
            .ok_or("grace")?;
    let mut used_groups = vec![crate::pc30001::word(
        pc.r.effect(grace_id).map_err(HostError::rejected)?,
        2,
    )];
    let mut ordinary = Vec::new();
    for row in pc.r.effect.rows() {
        let id = crate::pc30001::word(row, 0);
        if id == 0 {
            continue;
        }
        let Ok((nioh3_save::character::SlotRole::Ordinary, false)) =
            pc.classify_effect_role(template, id)
        else {
            continue;
        };
        let g = crate::pc30001::word(row, 2);
        if pc.r.group(g).is_err() || used_groups.contains(&g) {
            continue;
        }
        let Ok(vals) = pc.values(id, Some(accessory_id), 5, 190, false) else {
            continue;
        };
        let Some(legal) = vals.first() else {
            continue;
        };
        used_groups.push(g);
        ordinary.push((id, legal.value as u32));
        if ordinary.len() == 2 {
            break;
        }
    }
    assert_eq!(ordinary.len(), 2, "need two ordinary effects");
    let (ord1_id, ord1_val) = ordinary[0];
    let (ord2_id, ord2_val) = ordinary[1];

    // Also include a dirty-marker Soul Core in slot 22 (Yang 1) to cover both equipment and Soul Core paths.
    let core_id: u16 = 0xD7A6;
    let core_tpl = pc.r.item(core_id).map_err(HostError::rejected)?;
    let core_innates = nioh3_pc30001::equipment_rules::innate(core_tpl);
    let core_innate_val = pc
        .values(core_innates[0], Some(core_id), 5, 190, false)?
        .first()
        .ok_or("core innate value")?
        .value as u32;

    let mut plain = synthetic()?;
    // Place a DIFFERENT dirty copy of the accessory in Held[1] (stale group 0xBEEF) to verify
    // Pass 2 NEVER matches another dirty item in local inventory.
    let clean_req = json!({
        "item_id": accessory_id, "rarity": 5, "level": 190, "plus": 30,
        "hell": false, "hell_skill": 0, "enhanced_skill": 0, "set_bonus_plus": false,
        "effects": [
            {"index": 0, "effect_id": ord1_id, "value": ord1_val, "star": false},
            {"index": 1, "effect_id": ord2_id, "value": ord2_val, "star": false},
            {"index": 2, "effect_id": grace_id, "value": 0, "star": false},
        ]
    });
    let clean_new =
        crate::equipment_rules::new_equipment_for(&root.join("data"), &clean_req, Some(pc))?;
    let free0 = equipment_record(&plain, 0)
        .map_err(HostError::from_save)?
        .to_vec();
    let clean_acc_bytes =
        build_equipment_record(&free0, &clean_new, 50, 7001).map_err(HostError::from_save)?;
    let clean_acc_recipe = recipe(
        &Payload(clean_acc_bytes[..RECORD_BYTES].try_into()?),
        ItemRole::Equipment,
    )?;
    assert!(record_markers_clean(pc, &clean_acc_recipe));

    // Corrupt a local copy with a DIFFERENT wrong group (0xBEEF) and store it at Held[1].
    let mut dirty_local = clean_acc_bytes.clone();
    dirty_local[0x34..0x36].copy_from_slice(&0xBEEFu16.to_le_bytes());
    u32_at(&mut dirty_local, 0x1C, 51);
    u32_at(&mut dirty_local, 0x28, 7002);
    let dirty_local_recipe = recipe(
        &Payload(dirty_local[..RECORD_BYTES].try_into()?),
        ItemRole::Equipment,
    )?;
    assert!(!record_markers_clean(pc, &dirty_local_recipe));
    let h0 = layout.equipment(0).ok_or("h0")?;
    plain[h0..h0 + 240].copy_from_slice(&dirty_local);
    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;

    // Build donor clean Soul Core too.
    let core_req = json!({
        "item_id": core_id, "rarity": 5, "level": 190, "plus": 0,
        "hell": false, "hell_skill": 0, "enhanced_skill": 0, "set_bonus_plus": false,
        "effects": [
            {"index": 0, "effect_id": core_innates[0], "value": core_innate_val, "star": false},
        ]
    });
    let core_new =
        crate::equipment_rules::new_equipment_for(&root.join("data"), &core_req, Some(pc))?;
    let clean_core_bytes =
        build_equipment_record(&free0, &core_new, 52, 7003).map_err(HostError::from_save)?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "9".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let hash = sha256_file(&path)?;

    let idx = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let snap = idx["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap")?;
    let (_, inv) = app.current_inventory(&id)?;
    let mut donor_view =
        inspect(inv.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    donor_view.active.positions = Default::default();
    donor_view.active.positions[8] = Some(Payload(clean_acc_bytes[..RECORD_BYTES].try_into()?));
    donor_view.active.positions[22] = Some(Payload(clean_core_bytes[..RECORD_BYTES].try_into()?));

    let mut pkg = project(
        &donor_view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();

    // Corrupt exported package markers:
    // - Accessory slot 0 (ord1): stray role=1
    // - Accessory slot 1 (ord2): stale group=0xDEAD
    // - Accessory slot 2 (grace): unmarked Grace role=0 + bogus category=63
    // - Soul Core slot 0: stale group=0xCAFE + stray role=2
    pkg["records"][0]["effects"][0]["role"] = json!(1);
    pkg["records"][0]["effects"][1]["group"] = json!(0xDEAD);
    pkg["records"][0]["effects"][2]["role"] = json!(0);
    pkg["records"][0]["effects"][2]["category"] = json!(63);
    pkg["records"][1]["effects"][0]["group"] = json!(0xCAFE);
    pkg["records"][1]["effects"][0]["role"] = json!(2);
    assert!(!record_markers_clean(pc, &pkg["records"][0]));
    assert!(!record_markers_clean(pc, &pkg["records"][1]));
    assert!(!equivalent(&pkg["records"][0], &clean_acc_recipe));
    assert!(equivalent_build(&pkg["records"][0], &clean_acc_recipe));

    // 1. Initial review: dirty local copy at Held[1] is NOT matched; both r01 & r02 are missing + eligible + markers_repaired=true.
    let review_params = json!({
        "save_id": id,
        "source_sha256": hash,
        "scope": "all",
        "choices": [],
        "package": pkg.to_string(),
    });
    let first = app.dispatch("loadout_review", review_params.clone())?;
    check(&c, "save.loadout_review", &review_params, &first);
    let lr = &first["loadout_review"];
    assert_eq!(lr["counts"]["matched"], json!(0), "{lr}");
    assert_eq!(lr["counts"]["missing"], json!(2), "{lr}");
    assert_eq!(lr["counts"]["eligible"], json!(2), "{lr}");
    for idx_row in [0, 1] {
        assert_eq!(lr["rows"][idx_row]["status"], json!("missing"), "{lr}");
        assert_eq!(lr["rows"][idx_row]["eligible"], json!("equipment"), "{lr}");
        assert_eq!(lr["rows"][idx_row]["audit"], json!("modded"), "{lr}");
        assert_eq!(lr["rows"][idx_row]["markers_repaired"], json!(true), "{lr}");
        assert_eq!(lr["rows"][idx_row]["exclusion"], Value::Null, "{lr}");
    }

    // 2. Prepare & commit clean rebuild for both r01 (accessory) and r02 (Soul Core).
    let plan = app.dispatch(
        "prepare_loadout_items",
        json!({
            "save_id": id,
            "source_sha256": hash,
            "review_ref": lr["review_ref"],
            "selected_refs": ["r01", "r02"],
            "family": "equipment",
        }),
    )?;
    let plan_id = plan["plan_id"].as_str().ok_or("plan_id")?;
    let receipt = app.commit(plan_id)?;
    assert_eq!(receipt["commit_status"], "committed");

    // Verify written clean accessory & Soul Core carry clean canonical markers (slot 0 still holds dirty copy).
    let after_items = DecryptedSave::from_container(&fs::read(&path)?)?;
    let find_written_slot = |expected_id: u16| -> Result<usize> {
        (1..16)
            .find(|&slot| {
                equipment_record(after_items.as_bytes(), slot)
                    .ok()
                    .is_some_and(|rec| crate::pc30001::word(rec, 0) == expected_id)
            })
            .ok_or_else(invalid)
    };
    let acc_slot = find_written_slot(accessory_id)?;
    let core_slot = find_written_slot(core_id)?;
    let written_acc =
        equipment_record(after_items.as_bytes(), acc_slot).map_err(HostError::from_save)?;
    let written_acc_recipe = recipe(
        &Payload(written_acc[..RECORD_BYTES].try_into()?),
        ItemRole::Equipment,
    )?;
    assert!(
        record_markers_clean(pc, &written_acc_recipe),
        "written accessory must have clean markers: {written_acc_recipe}"
    );
    assert_eq!(written_acc_recipe["effects"][0]["role"], json!(0));
    assert_eq!(
        written_acc_recipe["effects"][1]["group"],
        clean_acc_recipe["effects"][1]["group"]
    );
    assert_eq!(written_acc_recipe["effects"][2]["role"], json!(2));
    assert_eq!(
        written_acc_recipe["effects"][2]["category"],
        clean_acc_recipe["effects"][2]["category"]
    );

    let written_core =
        equipment_record(after_items.as_bytes(), core_slot).map_err(HostError::from_save)?;
    let written_core_recipe = recipe(
        &Payload(written_core[..RECORD_BYTES].try_into()?),
        ItemRole::SoulCore,
    )?;
    assert!(
        record_markers_clean(pc, &written_core_recipe),
        "written Soul Core must have clean markers: {written_core_recipe}"
    );

    // 3. Re-review the SAME dirty package -> matches clean newly created items with markers_repaired=true & preset_ready=true!
    let hash_after_items = sha256_file(&path)?;
    let re_params = json!({
        "save_id": id,
        "source_sha256": hash_after_items,
        "scope": "all",
        "choices": [],
        "package": pkg.to_string(),
    });
    let rechecked = app.dispatch("loadout_review", re_params.clone())?;
    check(&c, "save.loadout_review", &re_params, &rechecked);
    let r2 = &rechecked["loadout_review"];
    assert_eq!(r2["counts"]["matched"], json!(2), "{r2}");
    assert_eq!(r2["counts"]["missing"], json!(0), "{r2}");
    assert_eq!(r2["counts"]["ambiguous"], json!(0), "{r2}");
    for idx_row in [0, 1] {
        assert_eq!(
            r2["rows"][idx_row]["status"],
            json!("equivalent_local_recipe"),
            "{r2}"
        );
        assert_eq!(r2["rows"][idx_row]["markers_repaired"], json!(true), "{r2}");
    }
    assert_eq!(r2["write_readiness"]["preset_ready"], json!(true), "{r2}");
    assert_eq!(r2["write_readiness"]["preset_blockers"], json!([]), "{r2}");

    // 4. Chain into Module A Shrine preset write -> prepare_loadout_preset + commit succeeds!
    let preset_plan = app.dispatch(
        "prepare_loadout_preset",
        json!({
            "save_id": id,
            "source_sha256": hash_after_items,
            "review_ref": r2["review_ref"],
            "preset_index": 3,
            "preset_name": "Clean Rebuild",
            "lock_referenced_items": true,
        }),
    )?;
    let preset_plan_id = preset_plan["plan_id"].as_str().ok_or("preset_plan_id")?;
    let preset_receipt = app.commit(preset_plan_id)?;
    assert_eq!(preset_receipt["commit_status"], "committed");
    let after_preset = DecryptedSave::from_container(&fs::read(&path)?)?;
    // Both clean rebuilt items are now locked, while dirty Held[0] stays unlocked.
    assert!(
        !equipment_fields(
            equipment_record(after_preset.as_bytes(), 0).map_err(HostError::from_save)?
        )?
        .locked
    );
    assert!(
        equipment_fields(
            equipment_record(after_preset.as_bytes(), acc_slot).map_err(HostError::from_save)?
        )?
        .locked
    );
    assert!(
        equipment_fields(
            equipment_record(after_preset.as_bytes(), core_slot).map_err(HostError::from_save)?
        )?
        .locked
    );

    // 5. Negative fail-closed checks:
    // (a) Mismatched effect_id / value / star against clean local item does NOT match.
    let hash_final = sha256_file(&path)?;
    for (ptr, bad_val) in [
        ("/records/0/effects/0/value", json!(ord1_val + 77)),
        ("/records/0/effects/0/star", json!(true)),
    ] {
        let mut altered = pkg.clone();
        *altered.pointer_mut(ptr).ok_or("ptr")? = bad_val;
        let rev = app.dispatch(
            "loadout_review",
            json!({
                "save_id": id,
                "source_sha256": hash_final,
                "scope": "all",
                "choices": [],
                "package": altered.to_string(),
            }),
        )?;
        assert_eq!(
            rev["loadout_review"]["rows"][0]["status"],
            json!("missing"),
            "altered {ptr} must not match existing clean item"
        );
    }
    // (b) Unknown effect_id fails closed with equipment_builder_rejected & markers_repaired=false.
    let mut bad_eff = pkg.clone();
    bad_eff["records"][0]["effects"][0]["effect_id"] = json!(0xFFFE);
    let rev_bad_eff = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id,
            "source_sha256": hash_final,
            "scope": "all",
            "choices": [],
            "package": bad_eff.to_string(),
        }),
    )?;
    assert_eq!(
        rev_bad_eff["loadout_review"]["rows"][0]["exclusion"],
        json!("equipment_builder_rejected")
    );
    assert_eq!(
        rev_bad_eff["loadout_review"]["rows"][0]["markers_repaired"],
        json!(false)
    );
    // (c) A completed scroll remains creatable with an explicit history assessment.
    let mut scroll_view =
        inspect(after_preset.as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    scroll_view.active.positions = Default::default();
    scroll_view.active.positions[10] = Some(completed_scroll()?);
    let scroll_pkg = project(
        &scroll_view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash_final),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let rev_scroll = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id,
            "source_sha256": hash_final,
            "scope": "all",
            "choices": [],
            "package": scroll_pkg.to_string(),
        }),
    )?;
    assert_creatable_scroll(&rev_scroll["loadout_review"]["rows"][0]);
    assert_eq!(
        rev_scroll["loadout_review"]["rows"][0]["markers_repaired"],
        json!(false)
    );

    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_review_blocks_broken_selectors_and_missing_hell_table_only_for_equip(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let plain = synthetic()?;
    let ranges = tag_ranges(&plain).map_err(write_error)?;
    let selectors = [ranges[&0xde252889].start, ranges[&0x74a03954].start];
    let hell = ranges[&0xbad30588].start;
    let cases = [
        (selectors[0], 2),
        (selectors[1], 2),
        (hell - 8, 0x1234_5678),
        (hell, 0x16ff),
    ];
    let damage = |at: usize, value: u32| -> Result<Vec<u8>> {
        let mut bad = plain.clone();
        u32_at(&mut bad, at, value);
        nioh3_save::patch_user_checksum(&mut bad).map_err(HostError::from_save)?;
        Ok(bad)
    };
    assert!(initial_equip_blockers(&plain, Coverage::Complete).is_empty());
    for (at, value) in cases {
        let bad = damage(at, value)?;
        let view = inspect(&bad, SourceSelection::Active).map_err(decode_error)?;
        assert_eq!(view.coverage, Coverage::Complete);
        assert_eq!(
            initial_equip_blockers(&bad, view.coverage),
            BTreeSet::from([EquipBlocker::CoverageIncomplete])
        );
        assert_eq!(empty_preset_slots(&bad).map_err(write_error)?.len(), 20);
    }

    // Exercise the protected review itself when the installed catalog is available.
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        eprintln!("SKIP installed catalog review: NIOH3_PC30001_EXECUTABLE is unset");
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("nioh3-review-layout-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("save parent")?)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "e".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let pc = crate::pc30001::installed()?;
    let mut view = inspect(&plain, SourceSelection::Active).map_err(decode_error)?;
    view.active.positions[10] = Some(
        view.inventory
            .iter()
            .find(|row| row.bank == Bank::ScrollMain)
            .ok_or("scroll")?
            .payload
            .clone(),
    );
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    let source = sha256_file(&path)?;
    let index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let snap = index["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snapshot")?;
    let package = project(
        &view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&source),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .to_string();
    let control = app.dispatch("loadout_review", json!({
        "save_id": id, "source_sha256": source, "scope": "all", "choices": [], "package": package,
    }))?;
    assert_eq!(
        control["loadout_review"]["write_readiness"]["equip_ready"],
        true
    );
    for (at, value) in cases {
        let encrypted = nioh3_save::crypto::encrypt_container(&damage(at, value)?)?;
        fs::write(&path, &encrypted)?;
        let review = app.dispatch(
            "loadout_review",
            json!({
                "save_id": id, "source_sha256": sha256_file(&path)?, "scope": "all",
                "choices": [], "package": package,
            }),
        )?;
        let readiness = &review["loadout_review"]["write_readiness"];
        assert_eq!(readiness["equip_ready"], false);
        assert_eq!(readiness["equip_blockers"], json!(["coverage_incomplete"]));
        assert_eq!(readiness["preset_ready"], true);
        assert!(app.plans.is_empty());
        assert_eq!(fs::read(&path)?, encrypted);
    }
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_module_b_direct_equip_end_to_end_via_save_application(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        eprintln!("SKIP installed direct equip: NIOH3_PC30001_EXECUTABLE is unset");
        return Ok(());
    };
    let pc = crate::pc30001::installed()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let tmp = std::env::temp_dir().join(format!("nioh3-loadout-modb-{unique}"));
    let path = tmp.join("save/123456/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("parent")?)?;

    let samurai_weapon =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 1
                    && crate::pc30001::long(*r, 0x58) != 0
                    && crate::pc30001::long(*r, 0xb0) & 0x1800 == 0x800
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("samurai weapon")?;
    let ninja_weapon =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 1
                    && crate::pc30001::long(*r, 0x58) != 0
                    && crate::pc30001::long(*r, 0xb0) & 0x1800 == 0x1000
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("ninja weapon")?;
    let samurai_head =
        pc.r.item
            .rows()
            .iter()
            .find(|r| {
                r[0x182] == 3
                    && crate::pc30001::long(*r, 0x60) == 0xdf9
                    && crate::pc30001::long(*r, 0xb0) & 0x800 != 0
            })
            .map(|r| crate::pc30001::word(r, 338))
            .ok_or("samurai head")?;

    let mut plain = synthetic()?;
    let layout = UserLayout::Pc30001;
    let h0 = layout.equipment(0).ok_or("h0")?;
    plain[h0..h0 + 2].copy_from_slice(&samurai_weapon.to_le_bytes());
    u32_at(&mut plain, h0 + 0x18, 0x0000_0080);
    u32_at(&mut plain, h0 + 0x1c, 31);
    u32_at(&mut plain, h0 + 0x28, 6001);
    u32_at(&mut plain, h0 + 0xe8, 17);
    u32_at(&mut plain, h0 + 0xec, 17);

    let h1 = layout.equipment(1).ok_or("h1")?;
    plain[h1..h1 + 2].copy_from_slice(&ninja_weapon.to_le_bytes());
    u32_at(&mut plain, h1 + 0x18, 0x0000_0080);
    u32_at(&mut plain, h1 + 0x1c, 32);
    u32_at(&mut plain, h1 + 0x28, 6002);
    u32_at(&mut plain, h1 + 0xe8, 17);
    u32_at(&mut plain, h1 + 0xec, 17);

    let st_base = layout.storehouse_equipment(&plain).ok_or("storage")?.start;
    let st3 = st_base + 3 * 232;
    plain[st3..st3 + 2].copy_from_slice(&samurai_head.to_le_bytes());
    u32_at(&mut plain, st3 + 0x18, 0x0000_0080);
    u32_at(&mut plain, st3 + 0x1c, 33);
    u32_at(&mut plain, st3 + 0x28, 6003);

    // A second scroll that the player has not revealed yet.
    let worn_scroll = layout.scroll(0).ok_or("scroll")?;
    let sealed_scroll = layout.scroll(1).ok_or("scroll")?;
    plain.copy_within(worn_scroll..worn_scroll + 232, sealed_scroll);
    u32_at(&mut plain, sealed_scroll + 20, 456);
    u32_at(&mut plain, sealed_scroll + 28, 3);
    u32_at(&mut plain, sealed_scroll + 40, 101);
    plain[sealed_scroll + 27] = 0;
    // A different rarity keeps it from matching the worn scroll.
    plain[sealed_scroll + 48] = 5;

    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;

    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "f".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let c = contract()?;

    let index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let snap = index["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap")?;
    let hash = sha256_file(&path)?;
    let (_, inventory) = app.current_inventory(&id)?;
    let base_view =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    let find =
        |bank: Bank, idx: usize| -> std::result::Result<Payload, Box<dyn std::error::Error>> {
            Ok(base_view
                .inventory
                .iter()
                .find(|r| r.bank == bank && r.index == idx)
                .ok_or("item")?
                .payload
                .clone())
        };

    // 1. Storehouse item blocks direct equip with items_in_storage -> LOADOUT_ITEM_IN_STORAGE.
    let mut storage_view = base_view.clone();
    storage_view.active.positions[3] = Some(find(Bank::Storage, 3)?);
    let storage_pkg = project(
        &storage_view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let rev_st = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id, "source_sha256": hash, "scope": "all",
            "choices": [], "package": storage_pkg.to_string(),
        }),
    )?;
    assert_eq!(
        rev_st["loadout_review"]["write_readiness"]["equip_ready"],
        json!(false)
    );
    assert_eq!(
        rev_st["loadout_review"]["write_readiness"]["equip_blockers"],
        json!(["items_in_storage"])
    );
    assert_eq!(
        app.dispatch(
            "prepare_loadout_equip",
            json!({
                "save_id": id, "source_sha256": hash,
                "review_ref": rev_st["loadout_review"]["review_ref"],
            }),
        ),
        Err(fail("LOADOUT_ITEM_IN_STORAGE"))
    );

    // 2. Held-only gear (Samurai Melee2 -> triggers active melee clamp 0->1, Ninja Melee1)
    //    + ScrollMain[0] -> equip_ready: true, prepares & commits atomically.
    let mut held_view = base_view.clone();
    held_view.active.positions[1] = Some(find(Bank::Held, 0)?);
    held_view.active.positions[10] = Some(find(Bank::ScrollMain, 0)?);
    held_view.active.positions[11] = Some(find(Bank::Held, 1)?);
    let held_pkg = project(
        &held_view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let review_request = |source: &str| {
        json!({
            "save_id": id, "source_sha256": source, "scope": "all",
            "choices": [], "package": held_pkg.to_string(),
        })
    };
    let lower = hash.to_ascii_lowercase();
    let upper = hash.to_ascii_uppercase();
    assert_ne!(lower, upper);
    let review = app.dispatch("loadout_review", review_request(&upper))?;
    let token = review["loadout_review"]["review_ref"]
        .as_str()
        .ok_or("review")?;
    let changed_token = token.to_ascii_uppercase();
    assert_ne!(changed_token, token);
    assert_eq!(
        app.dispatch(
            "prepare_loadout_equip",
            json!({
                "save_id": id, "source_sha256": lower, "review_ref": changed_token,
            })
        ),
        Err(stale())
    );
    let mut executed = 0usize;
    let mut prepared = None;
    for (review_hash, prepare_hash) in [(&upper, &lower), (&lower, &upper)] {
        let rev_ok = app.dispatch("loadout_review", review_request(review_hash))?;
        assert_eq!(
            app.loadout_review.as_ref().ok_or("retained review")?.params["source_sha256"],
            lower
        );
        assert_eq!(
            rev_ok["loadout_review"]["write_readiness"]["equip_ready"],
            json!(true)
        );
        assert_eq!(
            rev_ok["loadout_review"]["write_readiness"]["equip_blockers"],
            json!([])
        );

        let prep_req = json!({
            "save_id": id,
            "source_sha256": prepare_hash,
            "review_ref": rev_ok["loadout_review"]["review_ref"],
        });
        let plan = app.dispatch("prepare_loadout_equip", prep_req.clone())?;
        check(&c, "save.prepare_loadout_equip", &prep_req, &plan);
        if let Some((previous, _)) = prepared.replace((plan, prep_req)) {
            app.discard(previous["plan_id"].as_str().ok_or("previous plan")?);
        }
        executed += 1;
    }
    assert_eq!(executed, 2);
    let (plan, prep_req) = prepared.ok_or("no installed equip case executed")?;
    assert_eq!(plan["kind"], json!("edit"));
    assert_eq!(
        plan["preview"]["loadout_equip"],
        json!({
            "positions_written": 3,
            "equipment_changed": 2,
            "scrolls_changed": 1,
            "hell_bindings_updated": 0,
            "active_melee_clamped": true,
            "soul_cores_untouched": true,
        })
    );
    // Single-use review_ref refused on replay.
    assert_eq!(
        app.dispatch("prepare_loadout_equip", prep_req),
        Err(stale())
    );

    let plan_id = plan["plan_id"].as_str().ok_or("plan_id")?;
    let committed = app.dispatch("commit", json!({"plan_id": plan_id}))?;
    assert_eq!(committed["commit_status"], json!("committed"));

    let after_bytes = fs::read(&path)?;
    let after_dec = DecryptedSave::from_container(&after_bytes)?;
    let after_view =
        inspect(after_dec.as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    assert_eq!(after_view.coverage, Coverage::Complete);
    assert_eq!(after_view.equipment[0][1], 0);
    assert_eq!(after_view.equipment[0][15], 0);
    assert_eq!(after_view.equipment[1][0], 1);
    let after_ranges = tag_ranges(after_dec.as_bytes()).map_err(write_error)?;
    let sam_melee =
        u32::from_le_bytes(after_dec.as_bytes()[after_ranges[&0xde252889].clone()].try_into()?);
    assert_eq!(sam_melee, 1);

    // Re-reviewing the exact same active 22-slot loadout reports equip_ready=false, no_changes.
    let hash_after = sha256_file(&path)?;
    let rev_noop = app.dispatch(
        "loadout_review",
        json!({
            "save_id": id, "source_sha256": hash_after, "scope": "all",
            "choices": [], "package": held_pkg.to_string(),
        }),
    )?;
    assert_eq!(
        rev_noop["loadout_review"]["write_readiness"]["equip_ready"],
        json!(false)
    );
    assert_eq!(
        rev_noop["loadout_review"]["write_readiness"]["equip_blockers"],
        json!(["no_changes"])
    );
    assert_eq!(
        app.dispatch(
            "prepare_loadout_equip",
            json!({
                "save_id": id,
                "source_sha256": hash_after,
                "review_ref": rev_noop["loadout_review"]["review_ref"],
            }),
        ),
        Err(write_error(WriteError::NoChanges))
    );
    // 3. A sealed scroll keeps the worn one and must not hold back the other gear.
    let mut sealed_view = base_view.clone();
    let mut revealed = find(Bank::ScrollMain, 1)?;
    revealed.0[27] = 1;
    sealed_view.active.positions[1] = Some(find(Bank::Held, 0)?);
    sealed_view.active.positions[10] = Some(revealed);
    let sealed_pkg = project(
        &sealed_view,
        &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
        snap,
        Some(&hash),
        pc,
        Path::new(&exe),
    )?["loadout_detail"]["package"]
        .take();
    let request = json!({
        "save_id": id, "source_sha256": hash_after, "scope": "all",
        "choices": [], "package": sealed_pkg.to_string(),
    });
    let sealed = app.dispatch("loadout_review", request.clone())?;
    check(&c, "save.loadout_review", &request, &sealed);
    let sealed = &sealed["loadout_review"];
    let readiness = &sealed["write_readiness"];
    assert_eq!(sealed["counts"]["eligible"], json!(0), "{sealed}");
    assert_eq!(readiness["equip_ready"], json!(true), "{sealed}");
    assert_eq!(readiness["preset_ready"], json!(false));
    assert_eq!(readiness["preset_blockers"], json!(["ineligible_items"]));
    let plan = app.dispatch(
        "prepare_loadout_equip",
        json!({
            "save_id": id, "source_sha256": hash_after, "review_ref": sealed["review_ref"],
        }),
    )?;
    let preview = &plan["preview"]["loadout_equip"];
    assert_eq!(preview["positions_written"], json!(2));
    assert_eq!(preview["scrolls_changed"], json!(0));
    app.dispatch("commit", json!({"plan_id": plan["plan_id"]}))?;
    let kept = DecryptedSave::from_container(&fs::read(&path)?)?;
    let kept = inspect(kept.as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    assert_eq!(kept.equipment[0][15], 0);
    assert_eq!(kept.equipment[1][0], nioh3_domain::loadout::EMPTY);
    eprintln!("installed direct equip digest cases executed={executed}, commit round trips=2");
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn loadout_yin_core_reuses_the_strongest_owned_core_with_the_same_talisman(
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        eprintln!("SKIP installed talisman reuse: NIOH3_PC30001_EXECUTABLE is unset");
        return Ok(());
    };
    const CORE: u16 = 48491;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-talisman-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("dir")?)?;
    let pc = crate::pc30001::installed()?;
    let layout = UserLayout::Pc30001;
    let tables = pc.r.verified_core_tables().ok_or("core tables")?;
    let other =
        pc.r.item
            .rows()
            .iter()
            .map(|row| crate::pc30001::word(row, 338))
            .find(|&id| tables.covers_yin(id, id) && !tables.covers_yin(CORE, id))
            .ok_or("core with another talisman")?;

    // Held: purified, stronger, strongest but not purified, another talisman.
    let mut plain = synthetic()?;
    for (slot, (item, level, flags)) in [
        (CORE, 120u16, 0x80u32),
        (CORE, 140, 0x80),
        (CORE, 160, 0x480),
        (other, 180, 0x80),
    ]
    .into_iter()
    .enumerate()
    {
        let core = crate::equipment_rules::new_equipment_for(
            &root.join("data"),
            &json!({"item_id":item,"level":level,"rarity":4,"plus":0,"effects":[]}),
            Some(pc),
        )?;
        let serial = slot as u32;
        let record = build_equipment_record(&[0; 240], &core, 41 + serial, 7001 + serial)?;
        let at = layout.equipment(slot).ok_or("held")?;
        plain[at..at + 240].copy_from_slice(&record);
        u32_at(&mut plain, at + 0x18, flags);
        u32_at(&mut plain, at + 0xe8, 17);
        u32_at(&mut plain, at + 0xec, 17);
    }
    nioh3_save::patch_user_checksum(&mut plain)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&plain)?)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        installed_version(&exe),
        &root.join("packages/contracts"),
        None,
    )?;
    let c = contract()?;
    let id = "8".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let hash = sha256_file(&path)?;
    let index = app.dispatch("loadout_index", json!({"save_id": id}))?;
    let snap = index["loadout_index"]["snapshot_ref"]
        .as_str()
        .ok_or("snap")?;
    let (_, inventory) = app.current_inventory(&id)?;
    let base =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    let owned = |slot: usize| base.inventory[slot].payload.clone();
    // The same core at a level the player does not own.
    let wanted = |level: u16| {
        let mut payload = owned(0);
        payload.0[6..8].copy_from_slice(&level.to_le_bytes());
        payload.0[8..10].copy_from_slice(&level.to_le_bytes());
        u32_at(&mut payload.0, 28, 900 + u32::from(level));
        u32_at(&mut payload.0, 40, 9000 + u32::from(level));
        payload
    };
    let mut review =
        |items: Vec<(usize, Payload)>| -> std::result::Result<Value, Box<dyn std::error::Error>> {
            let mut view = base.clone();
            view.active.positions = Default::default();
            for (position, payload) in items {
                view.active.positions[position] = Some(payload);
            }
            let package = project(
                &view,
                &json!({"save_id": id, "snapshot_ref": snap, "selection": {"kind": "active"}}),
                snap,
                Some(&hash),
                pc,
                Path::new(&exe),
            )?["loadout_detail"]["package"]
                .take();
            let request = json!({
                "save_id": id, "source_sha256": hash, "scope": "all",
                "choices": [], "package": package.to_string(),
            });
            let mut reply = app.dispatch("loadout_review", request.clone())?;
            check(&c, "save.loadout_review", &request, &reply);
            Ok(reply["loadout_review"].take())
        };
    let reused = |row: &Value| row["talisman_core"]["level"].clone();

    // The strongest purified core stands in. The unpurified one never does.
    let one = review(vec![(24, wanted(100)), (25, owned(3))])?;
    assert_eq!(reused(&one["rows"][0]), json!(140), "{one}");
    assert_eq!(one["rows"][0]["talisman_core"]["item_id"], json!(CORE));
    assert_eq!(one["rows"][0]["eligible"], Value::Null);
    assert_eq!(one["rows"][1].get("talisman_core"), None);
    assert_eq!(one["counts"]["missing"], json!(0));
    assert_eq!(one["write_readiness"]["preset_ready"], json!(true), "{one}");

    // Every core is used once. The third copy is still offered as missing.
    let three = review(vec![
        (24, wanted(100)),
        (25, wanted(101)),
        (26, wanted(102)),
    ])?;
    let levels: Vec<Value> = (0..3).map(|i| reused(&three["rows"][i])).collect();
    assert_eq!(levels, [json!(140), json!(120), Value::Null], "{three}");
    assert_eq!(three["counts"]["missing"], json!(1));

    // A listed exact match keeps its core.
    let exact = review(vec![(24, wanted(100)), (25, owned(1))])?;
    assert_eq!(reused(&exact["rows"][0]), json!(120), "{exact}");

    // A Yang core gives its passive effects, and a one-item code asks for that item.
    for items in [
        vec![(22, wanted(100)), (25, owned(3))],
        vec![(24, wanted(100))],
    ] {
        let kept = review(items)?;
        assert_eq!(reused(&kept["rows"][0]), Value::Null, "{kept}");
        assert_eq!(kept["counts"]["missing"], json!(1), "{kept}");
    }
    fs::remove_dir_all(tmp)?;
    Ok(())
}
