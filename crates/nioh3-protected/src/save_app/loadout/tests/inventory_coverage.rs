//! Regression for a full import on a save with a pre-existing duplicated serial.
//! Only synthetic donor and recipient bytes are used. The installed game supplies
//! the read-only catalog and the real generation implementation.
use super::*;
use nioh3_save::transaction::ProductPlanData;

type TestResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn donor(app: &mut SaveApplication, id: &str, exe: &Path, build: &str) -> TestResult<Value> {
    let pc = crate::pc30001::installed()?;
    let (hash, inventory) = app.current_inventory(id)?;
    let mut view =
        inspect(inventory.decrypted().as_bytes(), SourceSelection::Active).map_err(decode_error)?;
    let mut used = BTreeSet::new();
    let slots: Vec<usize> = (0..MAX_RECORDS)
        .filter(|&i| ItemRole::at(i) != ItemRole::Scroll)
        .collect();
    for part in slots.chunks(16) {
        let mut adds = Vec::new();
        for &pos in part {
            let item =
                pc.r.item
                    .rows()
                    .iter()
                    .map(|row| word(row, 338))
                    .find(|&item| {
                        pc.r.item_fits_slot_and_style(item, pos)
                            && pc.rules().item(item).is_some()
                            && fits(pc, item, pos)
                            && used.insert(item)
                    })
                    .ok_or("catalog position")?;
            adds.push(json!({"item_id":item,"level":150,"rarity":4,"plus":0,"effects":[]}));
        }
        let plan =
            app.prepare_character_edit(&json!({"save_id":id,"source_sha256":hash,"add":adds}))?;
        let key = plan["plan_id"].as_str().ok_or("donor plan")?;
        let Some(ProductPlanData::Character { edits }) =
            app.plans.remove(key).ok_or("plan")?.save_plan.product
        else {
            return Err("missing donor edits".into());
        };
        assert_eq!(edits.len(), part.len());
        for (&pos, edit) in part.iter().zip(edits) {
            let CharacterEdit::AddEquipment { record, .. } = edit else {
                return Err("unexpected donor edit".into());
            };
            view.active.positions[pos] = Some(Payload(record[..232].try_into()?));
        }
    }
    let SaveSource::Pc30001(installed) = &mut app.source else {
        return Err("engine".into());
    };
    for (pos, seed) in [(10, 16867), (21, 42)] {
        let candidate = installed.preview(&json!({"record_type":0xe604,"revision":2,
            "playthrough":3,"level":200,"rarity":4,"calamity_extra":false,"seed":seed}))?;
        let (record, _) =
            installed.install(&inventory, &candidate, pc.r.scroll_math.min_level as u16, 2)?;
        view.active.positions[pos] = Some(Payload(nioh3_save::codec::write_post_insertion_state(
            &record,
        )?));
    }
    // The two discarded drafts use the same starting counter. Give each
    // synthetic donor position a distinct local identity before export.
    for (i, row) in view.active.positions.iter_mut().enumerate() {
        let record = &mut row.as_mut().ok_or("missing donor position")?.0;
        record[0x28..0x30].copy_from_slice(&(5000 + i as u64).to_le_bytes());
    }
    // Preserve the partial_inventory annotation already exported by
    // older versions. It describes the donor and cannot block a recipient.
    view.coverage = Coverage::Partial;
    let package = project_for_build(
        &view,
        &json!({"save_id":id,"snapshot_ref":hash,"selection":{"kind":"active"}}),
        &hash,
        Some(&hash),
        pc,
        exe,
        build,
    )?["loadout_detail"]["package"]
        .take();
    assert_eq!(
        package["records"].as_array().map(Vec::len),
        Some(MAX_RECORDS)
    );
    Ok(package)
}

// Complete the optional Soul Core groups for the separate equipped fixture.
// This mirrors the save crate's core_tests fixture without exposing any
// production helper that constructs game data.
fn with_core_groups(plain: &mut [u8]) -> TestResult<()> {
    const ACTIVATION_FIELDS: &[(u32, usize)] = &[
        (0x8d6a93f7, 2),
        (0x11969eeb, 1),
        (0xbf1b89dc, 1),
        (0x59bc4c5d, 1),
        (0xf45d0ede, 1),
        (0x8efdd15f, 1),
        (0xb3b2c7de, 1),
        (0xaa4990c1, 2),
        (0x5629771c, 2),
    ];
    const SEEN_FIELDS: &[(u32, usize)] = &[
        (0x08f3c003, 2),
        (0xd2e09428, 1),
        (0xacac991f, 1),
        (0xe765f774, 1),
        (0x30deb57f, 1),
        (0x6294717a, 1),
        (0x386e76a3, 1),
    ];

    let mut end = tag_ranges(plain)
        .map_err(write_error)?
        .values()
        .map(|r| r.end)
        .max()
        .ok_or("tags")?;
    for part in [
        rows(0x5368aec5, 256, ACTIVATION_FIELDS),
        rows(0xb4801375, 4096, SEEN_FIELDS),
    ] {
        plain[end..end + part.len()].copy_from_slice(&part);
        end += part.len();
    }
    Ok(())
}

fn publish_fixture(name: &str, bytes: &[u8]) -> TestResult<()> {
    if let Some(dir) = std::env::var_os("NIOH3_LOADOUT_COVERAGE_ARTIFACTS") {
        fs::create_dir_all(&dir)?;
        fs::write(Path::new(&dir).join(name), bytes)?;
    }
    Ok(())
}

#[test]
fn loadout_supply_thirty_despite_unrelated_collision() -> TestResult<()> {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        eprintln!("SKIP installed loadout inventory case: no installed catalog");
        return Ok(());
    };
    let version = installed_version(&exe);
    let build = if version == GameFileVersion(3, 1, 1, 0) {
        BUILD_30101
    } else {
        BUILD
    };
    let pc = crate::pc30001::installed()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("loadout-stock-{}", new_snapshot_id()));
    let path = tmp.join("123/SAVEDATA00/SAVEDATA.BIN");
    fs::create_dir_all(path.parent().ok_or("directory")?)?;
    let mut plain = synthetic()?;
    let layout = UserLayout::Pc30001;
    if build == BUILD_30101 {
        for offset in [8, 0x15c] {
            u32_at(
                &mut plain,
                offset,
                nioh3_save::user_layout::PC30101_REVISION,
            );
        }
    }
    // A previous item and a warehouse item share the next counter.
    // They are unrelated to the level-150 package, and must stay intact.
    let h = layout.equipment(0).ok_or("held")?;
    let st = layout
        .storehouse_equipment(&plain)
        .ok_or("storehouse")?
        .start;
    let weapon =
        pc.r.item
            .rows()
            .iter()
            .map(|r| word(r, 338))
            .find(|&id| pc.r.item_fits_slot_and_style(id, 0) && pc.rules().item(id).is_some())
            .ok_or("weapon")?;
    for (key, at) in [(41, h), (42, st)] {
        plain[at..at + 2].copy_from_slice(&weapon.to_le_bytes());
        plain[at + 6..at + 8].copy_from_slice(&190u16.to_le_bytes());
        u32_at(&mut plain, at + 0x1c, key);
        u32_at(&mut plain, at + 0x28, 9999);
    }
    u32_at(&mut plain, h + 0xe8, 17);
    u32_at(&mut plain, h + 0xec, 17);
    nioh3_save::patch_user_checksum(&mut plain)?;
    let original = nioh3_save::crypto::encrypt_container(&plain)?;
    fs::write(&path, &original)?;
    let mut app = SaveApplication::from_pc30001_with_contract(
        tmp.join("state"),
        &root.join("data"),
        exe.clone().into(),
        version,
        &root.join("packages/contracts"),
        None,
    )?;
    let id = "e".repeat(32);
    app.saves.insert(id.clone(), path.clone());
    let c = contract()?;
    let package = donor(&mut app, &id, Path::new(&exe), build)?;
    publish_fixture("recipient.bin", &original)?;
    publish_fixture("package.json", &serde_json::to_vec_pretty(&package)?)?;
    let review = |app: &mut SaveApplication| -> TestResult<Value> {
        let req = json!({"save_id":id,"source_sha256":sha256_file(&path)?,
            "scope":"all","choices":[],"package":package.to_string()});
        let result = app.dispatch("loadout_review", req.clone())?;
        check(&c, "save.loadout_review", &req, &result);
        Ok(result["loadout_review"].clone())
    };
    // Independent controls for each cause formerly reported as a partial
    // inventory. Neither control is ever submitted as a reviewed plan.
    let mut stale_link = plain.clone();
    u32_at(&mut stale_link, h + 0x28, 500);
    u32_at(&mut stale_link, h + 0xe8, 0);
    nioh3_save::patch_user_checksum(&mut stale_link)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&stale_link)?)?;
    let links = review(&mut app)?;
    assert_eq!(links["counts"]["eligible"], 30);
    publish_fixture("stale-link.json", &serde_json::to_vec_pretty(&links)?)?;

    let mut missing_bank = plain.clone();
    missing_bank[st - 12] ^= 1;
    nioh3_save::patch_user_checksum(&mut missing_bank)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&missing_bank)?)?;
    let unknown = review(&mut app)?;
    assert_eq!(unknown["counts"]["eligible"], 0);
    assert!(unknown["rows"]
        .as_array()
        .ok_or("rows")?
        .iter()
        .all(|row| row["status"] == "unverified_coverage"));
    publish_fixture("missing-bank.json", &serde_json::to_vec_pretty(&unknown)?)?;
    fs::write(&path, &original)?;
    let mut state = review(&mut app)?;
    publish_fixture("review.json", &serde_json::to_vec_pretty(&state)?)?;
    eprintln!(
        "build={build} counts={} first={}",
        state["counts"], state["rows"][0]
    );
    assert_eq!(state["counts"]["eligible"], 30);
    for (family, count) in [("equipment", 16), ("equipment", 12), ("scroll", 2)] {
        let before = fs::read(&path)?;
        let selected: Vec<_> = state["rows"]
            .as_array()
            .ok_or("rows")?
            .iter()
            .filter(|r| r["eligible"] == family)
            .take(16)
            .map(|r| r["ref"].clone())
            .collect();
        assert_eq!(selected.len(), count);
        let req = json!({"save_id":id,"source_sha256":sha256_file(&path)?,
            "review_ref":state["review_ref"],"selected_refs":selected,"family":family});
        let plan = app.dispatch("prepare_loadout_items", req.clone())?;
        check(&c, "save.prepare_loadout_items", &req, &plan);
        assert!(app.dispatch("prepare_loadout_items", req).is_err());
        assert!(fs::read(&path)? == before);
        let key = plan["plan_id"].as_str().ok_or("plan")?;
        let receipt = app.commit(key)?;
        assert_eq!(receipt["commit_status"], "committed");
        let backup = app
            .host()
            .backup_dir(receipt["details"]["backup_id"].as_str().ok_or("backup")?)
            .join("SAVEDATA.BIN");
        assert!(fs::read(backup)? == before);
        let bytes = fs::read(&path)?;
        app.commit(key)?;
        assert!(fs::read(&path)? == bytes);
        let reopened = DecryptedSave::from_container(&bytes)?;
        let after = reopened.as_bytes();
        assert!(after[h..h + 240] == plain[h..h + 240]);
        assert!(after[st..st + 232] == plain[st..st + 232]);
        let view = inspect(after, SourceSelection::Active).map_err(decode_error)?;
        let mut ids = BTreeSet::new();
        let mut old = 0;
        for row in &view.inventory {
            let serial = row.payload.identity().0;
            if serial == 9999 {
                old += 1;
            } else {
                assert!(serial != 0 && ids.insert(serial));
            }
        }
        assert_eq!(old, 2);
        state = review(&mut app)?;
        eprintln!(
            "{family} added={count} after={} occupied={}",
            state["counts"],
            view.inventory.len()
        );
        publish_fixture(
            &format!("after-{count}.json"),
            &serde_json::to_vec_pretty(&state)?,
        )?;
    }
    assert_eq!(state["counts"]["matched"], 28);
    assert_eq!(state["counts"]["eligible"], 0);
    assert_eq!(state["counts"]["missing"], 0);
    assert_eq!(
        state["rows"]
            .as_array()
            .ok_or("rows")?
            .iter()
            .filter(|row| row["exclusion"] == "ineligible")
            .count(),
        2
    );
    assert_eq!(
        state["write_readiness"]["preset_blockers"],
        json!(["ineligible_items"])
    );
    // Direct equip keeps the worn scrolls until the new ones are revealed.
    assert_eq!(state["write_readiness"]["equip_blockers"], json!([]));
    assert_eq!(state["write_readiness"]["equip_ready"], json!(true));
    let supplied = fs::read(&path)?;
    publish_fixture("supplied.bin", &supplied)?;
    // The next independent synthetic fixture starts with two eligible
    // ScrollMain records. Nothing in the application changes reveal flags.
    let mut ready = DecryptedSave::from_container(&supplied)?
        .as_bytes()
        .to_vec();
    for slot in [1, 2] {
        let at = layout.scroll(slot).ok_or("scroll")? + 0x18;
        let flags = long(&ready, at);
        assert_eq!(flags & nioh3_domain::loadout::SCROLL_EQUIPPABLE_FLAG, 0);
        u32_at(
            &mut ready,
            at,
            flags | nioh3_domain::loadout::SCROLL_EQUIPPABLE_FLAG,
        );
    }
    with_core_groups(&mut ready)?;
    nioh3_save::patch_user_checksum(&mut ready)?;
    publish_fixture(
        "revealed.bin",
        &nioh3_save::crypto::encrypt_container(&ready)?,
    )?;

    // A conflict can affect a requested identity. The item is still present
    // and must not be cloned, but the binding cannot choose a physical owner.
    let mut conflict = ready.clone();
    let target_id = long(&ready, layout.equipment(1).ok_or("first addition")? + 0x28);
    u32_at(&mut conflict, h + 0x28, target_id);
    nioh3_save::patch_user_checksum(&mut conflict)?;
    fs::write(&path, nioh3_save::crypto::encrypt_container(&conflict)?)?;
    let conflicted = review(&mut app)?;
    assert_eq!(conflicted["counts"]["matched"], 30);
    assert_eq!(conflicted["counts"]["eligible"], 0);
    assert_eq!(conflicted["write_readiness"]["preset_ready"], false);
    assert_eq!(conflicted["write_readiness"]["equip_ready"], false);
    publish_fixture(
        "target-conflict.json",
        &serde_json::to_vec_pretty(&conflicted)?,
    )?;

    fs::write(&path, nioh3_save::crypto::encrypt_container(&ready)?)?;
    let expected = review(&mut app)?;
    publish_fixture("owned.json", &serde_json::to_vec_pretty(&expected)?)?;
    assert_eq!(expected["counts"]["matched"], 30);
    for (action, cores) in [("preset", false), ("equip", false), ("equip", true)] {
        let before = fs::read(&path)?;
        let current = review(&mut app)?;
        let wr = &current["write_readiness"];
        eprintln!("owned {action} readiness={wr}");
        let readiness = if cores { "equip_all" } else { action };
        assert_eq!(wr[format!("{readiness}_ready")], true);
        let mut req = json!({"save_id":id, "source_sha256":sha256_file(&path)?,"review_ref":current["review_ref"]});
        if action == "preset" {
            req["preset_index"] = json!(0);
            req["preset_name"] = json!("Complete set");
            req["lock_referenced_items"] = json!(true);
        } else if cores {
            req["equip_scope"] = json!("equipment_scrolls_and_cores");
        }
        let op = format!("prepare_loadout_{action}");
        let plan = app.dispatch(&op, req.clone())?;
        check(&c, &format!("save.{op}"), &req, &plan);
        let key = plan["plan_id"].as_str().ok_or("plan")?;
        let receipt = app.commit(key)?;
        assert_eq!(receipt["commit_status"], "committed");
        let backup = app
            .host()
            .backup_dir(receipt["details"]["backup_id"].as_str().ok_or("backup")?)
            .join("SAVEDATA.BIN");
        assert!(fs::read(backup)? == before);
        let reopened = DecryptedSave::from_container(&fs::read(&path)?)?;
        let after = reopened.as_bytes();
        assert!(after[h..h + 240] == plain[h..h + 240]);
        assert!(after[st..st + 232] == plain[st..st + 232]);
        let selected = SourceSelection::Preset(PresetIndex::new(0).ok_or("slot zero")?);
        let view = inspect(after, selected).map_err(decode_error)?;
        assert_eq!(
            view.selected
                .ok_or("preset")?
                .positions
                .iter()
                .flatten()
                .count(),
            30
        );
        if action == "equip" {
            assert_eq!(
                view.active.positions.iter().flatten().count(),
                if cores { 30 } else { 22 }
            );
        }
    }
    publish_fixture("applied.bin", &fs::read(&path)?)?;
    let final_review = review(&mut app)?;
    assert_eq!(final_review["counts"]["matched"], 30);
    assert_eq!(final_review["counts"]["eligible"], 0);
    publish_fixture("equipped.json", &serde_json::to_vec_pretty(&final_review)?)?;
    fs::remove_dir_all(tmp)?;
    Ok(())
}
