//! A review owns only decoded recipes and opaque local choices. Re-read the
//! target and reconstruct every selected addition before admitting one plan.
use super::*;
use crate::loadout::{
    audit, decode_error, equip_preview_json, equivalent, equivalent_build, fail, fits, invalid,
    ordinal, parse, preset_preview_json, project_for_build, recipe, record_markers_clean,
    references, role, selection, stale, status, unsupported, write_error, write_readiness_json,
};
use nioh3_domain::loadout::{
    encode_preset_name_utf16, resolve, Bank, Binding, Coverage, Demand, EquipBlocker, Payload,
    PresetBlocker, PresetIndex, ReadOnlySnapshot, Role as ItemRole, WriteError, WriteReadiness,
    BUILD, BUILD_30101, MAX_RECORDS,
};
use nioh3_save::loadout::{
    empty_preset_slots, prepare_loadout_equip, prepare_loadout_preset, tag_ranges,
    validate_equip_layout, validate_hell_destinations, LoadoutPresetWritePlan, LocalBank,
    ResolvedLocalRef, VerifiedEquipTables, EQUIP_POSITIONS_COUNT,
};
use nioh3_save::transform::SaveTransformHost;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, HostError>;
pub(super) struct Review {
    token: String,
    expires: Instant,
    params: Value,
    package: Value,
    result: Value,
}
fn capacity() -> HostError {
    fail("LOADOUT_CAPACITY")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CreateExclusion {
    CapacityFull,
    ScrollModifiedFromDrop,
    ScrollPreviewFailed,
    ScrollInstallMismatch,
    EquipmentBuilderRejected,
    EquipmentEquivalenceMismatch,
    UnsupportedItem,
}

impl CreateExclusion {
    const fn as_str(self) -> &'static str {
        match self {
            Self::CapacityFull => "capacity_full",
            Self::ScrollModifiedFromDrop => "scroll_modified_from_drop",
            Self::ScrollPreviewFailed => "scroll_preview_failed",
            Self::ScrollInstallMismatch => "scroll_install_mismatch",
            Self::EquipmentBuilderRejected => "equipment_builder_rejected",
            Self::EquipmentEquivalenceMismatch => "equipment_equivalence_mismatch",
            Self::UnsupportedItem => "unsupported_item",
        }
    }

    fn into_host_error(self) -> HostError {
        match self {
            Self::CapacityFull => capacity(),
            Self::ScrollModifiedFromDrop
            | Self::ScrollPreviewFailed
            | Self::ScrollInstallMismatch
            | Self::EquipmentBuilderRejected
            | Self::EquipmentEquivalenceMismatch
            | Self::UnsupportedItem => unsupported(),
        }
    }
}

fn scroll_install_exclusion(error: nioh3_save::SaveReadError) -> CreateExclusion {
    use nioh3_save::SaveReadError;
    match error {
        SaveReadError::AllocationExhausted { .. }
        | SaveReadError::InsufficientContiguousSlots { .. }
        | SaveReadError::SlotOccupied { .. } => CreateExclusion::CapacityFull,
        SaveReadError::SaveLength { .. }
        | SaveReadError::SaveMagic
        | SaveReadError::InventoryRegionTruncated { .. }
        | SaveReadError::SlotIndex { .. }
        | SaveReadError::EmptyRecord { .. }
        | SaveReadError::TemplateUnavailable { .. }
        | SaveReadError::Playthrough { .. }
        | SaveReadError::UnmappedRecord { .. }
        | SaveReadError::SlotDirectory { .. }
        | SaveReadError::AccountDirectory { .. }
        | SaveReadError::DiscoveryRoot { .. }
        | SaveReadError::ContainerLength { .. }
        | SaveReadError::Io { .. }
        | SaveReadError::SaveChanged { .. }
        | SaveReadError::IntegrityMismatch { .. }
        | SaveReadError::UnknownIdentifier { .. }
        | SaveReadError::CommitUncertain { .. }
        | SaveReadError::CommitCompletedWithWarning { .. }
        | SaveReadError::ContainerAlreadyClear
        | SaveReadError::ContainerAlreadyEncrypted
        | SaveReadError::DecryptedMagic { .. }
        | SaveReadError::Record(_)
        | SaveReadError::FieldOutOfRange { .. }
        | SaveReadError::RecordLength { .. }
        | SaveReadError::RecordTypeZero
        | SaveReadError::SlotNotZeroed { .. }
        | SaveReadError::AllocationValue { .. }
        | SaveReadError::InvalidTransform { .. }
        | SaveReadError::ShuraJadeGain(_)
        | SaveReadError::LoadoutWrite(_)
        | SaveReadError::TamperedRecord { .. }
        | SaveReadError::PlanTargetMismatch { .. }
        | SaveReadError::InjectedFault { .. }
        | SaveReadError::UnresolvedTargetOperation { .. }
        | SaveReadError::AppendOnlyRepairRequired => CreateExclusion::ScrollInstallMismatch,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Equipment,
    Scroll,
}
impl Family {
    fn name(self) -> &'static str {
        match self {
            Self::Equipment => "equipment",
            Self::Scroll => "scroll",
        }
    }
    fn of(r: ItemRole) -> Self {
        match r {
            ItemRole::Equipment | ItemRole::SoulCore => Self::Equipment,
            ItemRole::Scroll => Self::Scroll,
        }
    }
}
struct Target<'a> {
    inventory: &'a SaveInventory,
    view: &'a ReadOnlySnapshot,
    data: &'a Path,
    installed: &'a mut pc30001::Installed,
    build: &'static str,
}

fn initial_equip_blockers(plain: &[u8], coverage: Coverage) -> BTreeSet<EquipBlocker> {
    let mut blockers = BTreeSet::new();
    if coverage != Coverage::Complete || validate_equip_layout(plain).is_err() {
        blockers.insert(EquipBlocker::CoverageIncomplete);
    }
    blockers
}

fn candidates(
    rec: &Value,
    role: ItemRole,
    inventory: &[nioh3_domain::loadout::Local],
    pc: Option<&crate::pc30001::Equipment>,
) -> Result<(Vec<usize>, bool, bool)> {
    let mut targets = Vec::new();
    let mut ineligible = false;
    for (j, local) in inventory.iter().enumerate() {
        if (local.bank == Bank::ScrollMain) == (role == ItemRole::Scroll)
            && rec["item_id"] == local.payload.id()
            && equivalent(rec, &recipe(&local.payload, role)?)
        {
            if local.payload.preset_eligible(role) {
                targets.push(j)
            } else {
                ineligible = true;
            }
        }
    }
    if !targets.is_empty() {
        return Ok((targets, ineligible, false));
    }
    if role != ItemRole::Scroll {
        if let Some(pc) = pc.filter(|pc| !record_markers_clean(pc, rec)) {
            let mut clean_targets = Vec::new();
            for (j, local) in inventory.iter().enumerate() {
                if local.bank != Bank::ScrollMain && rec["item_id"] == local.payload.id() {
                    let local_recipe = recipe(&local.payload, role)?;
                    if equivalent_build(rec, &local_recipe)
                        && record_markers_clean(pc, &local_recipe)
                    {
                        if local.payload.preset_eligible(role) {
                            clean_targets.push(j);
                        } else {
                            ineligible = true;
                        }
                    }
                }
            }
            if !clean_targets.is_empty() {
                return Ok((clean_targets, ineligible, true));
            }
        }
    }
    Ok((targets, ineligible, false))
}

fn admit_review(review: &Value, scope: &Value, family: Family) -> Result<()> {
    if review["counts"]["ambiguous"] != 0 {
        return Err(fail("LOADOUT_AMBIGUOUS"));
    }
    if scope != "all" && scope != family.name() {
        return Err(unsupported());
    }
    Ok(())
}

impl Target<'_> {
    fn equipment(
        &self,
        row: &Value,
        taken: &[usize],
    ) -> std::result::Result<(CharacterEdit, &'static str, bool), CreateExclusion> {
        let pc = self.installed.equipment;
        let plain = self.inventory.decrypted().as_bytes();
        let (key, serial) =
            equipment_counters(plain).map_err(|_| CreateExclusion::UnsupportedItem)?;
        let advance = |n: u32| {
            n.checked_add(taken.len() as u32)
                .filter(|v| *v != 0 && *v != u32::MAX)
                .ok_or(CreateExclusion::CapacityFull)
        };
        let (key, serial) = (advance(key)?, advance(serial)?);
        if self.view.inventory.iter().any(|x| {
            x.payload.identity().0 == u64::from(serial)
                || (x.bank != Bank::ScrollMain && x.payload.key() == key)
        }) {
            return Err(CreateExclusion::CapacityFull);
        }
        let slot_index =
            next_free_equipment_slot(plain, taken).ok_or(CreateExclusion::CapacityFull)?;
        let free =
            equipment_record(plain, slot_index).map_err(|_| CreateExclusion::CapacityFull)?;
        let f = &row["fields"];
        let mut request = json!({
            "item_id":row["item_id"], "rarity":f["rarity"], "level":f["level"], "plus":f["plus"],
            "hell":f["hell"], "hell_skill":f["hell_skill"], "enhanced_skill":f["enhanced_skill"],
            "set_bonus_plus":f["set_bonus_plus"], "seed":f["seed"]
        });
        let evaluate = |record: &[u8]| -> std::result::Result<(bool, bool), CreateExclusion> {
            let fields = equipment_fields(record)
                .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?;
            let p = Payload(
                record[..RECORD_BYTES]
                    .try_into()
                    .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?,
            );
            let target_role = role(row).map_err(|_| CreateExclusion::UnsupportedItem)?;
            let built_recipe = recipe(&p, target_role)
                .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?;
            let base_ok = !fields.worn
                && !fields.locked
                && !fields.favorite
                && p.identity().0 == u64::from(serial)
                && p.key() == key;
            if !base_ok {
                return Ok((false, false));
            }
            if equivalent(row, &built_recipe) {
                return Ok((true, false));
            }
            if equivalent_build(row, &built_recipe) && record_markers_clean(pc, &built_recipe) {
                return Ok((true, true));
            }
            Ok((false, false))
        };
        let seeded = || -> Result<Vec<u8>> {
            let state = crate::equipment_seeds::state_from_save(
                nioh3_save::character::generation_progress(plain).as_ref(),
                &request,
            )?;
            let learned = nioh3_save::character::learned_skill_keys(plain)
                .map(|keys| keys.intersection(&pc.skills).copied().collect());
            let generated = crate::equipment_seeds::generated_record_with_skills_for(
                self.data,
                &request,
                state,
                learned.as_ref(),
                Some(pc),
            )?;
            let record = nioh3_save::character::build_generated_equipment_record(
                free, &generated, key, serial,
            )
            .map_err(|_| unsupported())?;
            crate::equipment_seeds::check_pc3_install_parity(
                &generated,
                record.as_slice().try_into().map_err(|_| unsupported())?,
            )?;
            Ok(record)
        };
        let (record, verdict, markers_repaired) = if let Some(record) =
            seeded().ok().filter(|r| evaluate(r) == Ok((true, false)))
        {
            (record, "replayed", false)
        } else {
            request
                .as_object_mut()
                .ok_or(CreateExclusion::UnsupportedItem)?
                .remove("seed");
            let effects = row["effects"]
                .as_array()
                .ok_or(CreateExclusion::UnsupportedItem)?;
            request["effects"] = Value::Array(
                    effects
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| !e.is_null())
                        .map(|(i, e)| {
                            json!({
                                "index":i, "effect_id":e["effect_id"], "value":e["value"], "star":e["star"]
                            })
                        })
                        .collect(),
                );
            let new = crate::equipment_rules::new_equipment_for(self.data, &request, Some(pc))
                .map_err(|_| CreateExclusion::EquipmentBuilderRejected)?;
            let record = build_equipment_record(free, &new, key, serial)
                .map_err(|_| CreateExclusion::EquipmentBuilderRejected)?;
            let (ok, repaired) = evaluate(&record)?;
            if !ok {
                return Err(CreateExclusion::EquipmentEquivalenceMismatch);
            }
            (record, "modded", repaired)
        };
        Ok((
            CharacterEdit::AddEquipment {
                slot_index,
                expected_free: free.to_vec(),
                record,
                key,
                serial,
            },
            verdict,
            markers_repaired,
        ))
    }

    fn scroll(&mut self, row: &Value) -> std::result::Result<InstallRequest, CreateExclusion> {
        let f = &row["fields"];
        let seed = param_u64(f, "seed").map_err(|_| CreateExclusion::UnsupportedItem)?;
        let modified_markers = f["finished"] == true
            || f["completion_salt"].as_u64().is_some_and(|salt| salt != 0)
            || f["mirror_rarity"] != f["rarity"];
        let params = json!({
            "record_type": row["item_id"], "revision": f["revision"], "rarity": f["rarity"],
            "level": f["level"], "seed": seed, "playthrough": f["playthrough"],
            "calamity_extra": f["playthrough"]==5 && seed & 0x2000_0000!=0
        });
        let candidate = match self.installed.preview(&params) {
            Ok(candidate) if candidate["installable"] == true => candidate,
            _ => {
                return Err(if modified_markers {
                    CreateExclusion::ScrollModifiedFromDrop
                } else {
                    CreateExclusion::ScrollPreviewFailed
                });
            }
        };
        let transfer_count =
            param_u64(f, "transfer_count").map_err(|_| CreateExclusion::UnsupportedItem)? as u32;
        let recommended_level =
            param_u64(f, "recommended_level").map_err(|_| CreateExclusion::UnsupportedItem)? as u16;
        let (candidate_record, _) = self
            .installed
            .install(
                self.inventory,
                &candidate,
                recommended_level,
                transfer_count,
            )
            .map_err(|_| {
                if modified_markers {
                    CreateExclusion::ScrollModifiedFromDrop
                } else {
                    CreateExclusion::ScrollInstallMismatch
                }
            })?;
        let p = Payload(
            nioh3_save::codec::write_post_insertion_state(&candidate_record)
                .map_err(|_| CreateExclusion::ScrollInstallMismatch)?,
        );
        let fresh =
            recipe(&p, ItemRole::Scroll).map_err(|_| CreateExclusion::ScrollInstallMismatch)?;
        if !equivalent(row, &fresh) {
            let modified = modified_markers
                || f["attempts"] != fresh["fields"]["attempts"]
                || f["recommended_level"] != fresh["fields"]["recommended_level"]
                || row["effects"] != fresh["effects"];
            return Err(if modified {
                CreateExclusion::ScrollModifiedFromDrop
            } else {
                CreateExclusion::ScrollInstallMismatch
            });
        }
        if p.0[24] & 4 != 0 || p.identity().0 > u64::from(u32::MAX) {
            return Err(CreateExclusion::ScrollInstallMismatch);
        }
        Ok(InstallRequest {
            candidate_record,
            transfer_count,
        })
    }

    fn validate_scrolls(
        &self,
        requests: &[InstallRequest],
    ) -> std::result::Result<(), CreateExclusion> {
        let host = SaveTransformHost::register(&self.inventory.save_path)
            .map_err(|_| CreateExclusion::ScrollInstallMismatch)?;
        if host.plaintext() != self.inventory.decrypted().as_bytes() {
            return Err(CreateExclusion::ScrollInstallMismatch);
        }
        let staged = host
            .install_many(requests)
            .map_err(scroll_install_exclusion)?;
        for (request, installed) in requests.iter().zip(&staged.installed_records) {
            let p = Payload(*installed);
            if self
                .view
                .inventory
                .iter()
                .any(|x| x.payload.identity() == p.identity())
                || p.identity().0 == 0
                || p.identity().0 > u64::from(u32::MAX)
                || p.0[24] & 4 != 0
                || recipe(&p, ItemRole::Scroll)
                    .map_err(|_| CreateExclusion::ScrollInstallMismatch)?
                    != recipe(
                        &Payload(
                            nioh3_save::codec::write_post_insertion_state(
                                &request.candidate_record,
                            )
                            .map_err(|_| CreateExclusion::ScrollInstallMismatch)?,
                        ),
                        ItemRole::Scroll,
                    )
                    .map_err(|_| CreateExclusion::ScrollInstallMismatch)?
            {
                return Err(CreateExclusion::ScrollInstallMismatch);
            }
        }
        Ok(())
    }

    fn can_add(&self, family: Family, count: usize) -> bool {
        let plain = self.inventory.decrypted().as_bytes();
        let offset = self.inventory.decrypted().layout().generation_serial();
        self.view.coverage == Coverage::Complete
            && plain[offset + 4..offset + 8] == [0; 4]
            && match family {
                Family::Equipment => {
                    self.view
                        .inventory
                        .iter()
                        .filter(|r| r.bank == Bank::Held)
                        .count()
                        + count
                        <= HELD_EQUIPMENT_LIMIT
                }
                Family::Scroll => self.inventory.next_slot_index.is_some_and(|i| {
                    (i..i + count).all(|j| self.inventory.empty_slots.contains(&j))
                }),
            }
    }

    fn review_with_readiness(
        &mut self,
        params: &Value,
        package: &Value,
    ) -> Result<(
        Value,
        WriteReadiness,
        [Option<ResolvedLocalRef>; MAX_RECORDS],
    )> {
        let records = package["records"].as_array().ok_or_else(invalid)?;
        let pc = self.installed.equipment;
        for i in 0..30 {
            let id = references(package, i);
            if id.is_null() {
                continue;
            }
            let rec = records
                .iter()
                .find(|r| r["ref"] == *id)
                .ok_or_else(invalid)?;
            if !fits(pc, param_u64(rec, "item_id")? as u16, i) {
                return Err(invalid());
            }
        }
        let mut edges = Vec::new();
        let mut ineligible = Vec::new();
        let mut candidate_repaired = Vec::new();
        for rec in records {
            let (targets, inactive, repaired) =
                candidates(rec, role(rec)?, &self.view.inventory, Some(pc))?;
            edges.push(targets);
            ineligible.push(inactive);
            candidate_repaired.push(repaired);
        }
        // Source digest pins all banks, including keys, high identity words and padding.
        let prefix = sha256_bytes(
            json!([
                self.build,
                params["save_id"],
                params["source_sha256"],
                params["package"]
            ])
            .to_string()
            .as_bytes(),
        );
        let choice = |i: usize, j: usize| sha256_bytes(format!("{prefix}/{i}/{j}").as_bytes());
        let mut chosen = Vec::new();
        for item in params["choices"].as_array().ok_or_else(invalid)? {
            let i = records
                .iter()
                .position(|r| r["ref"] == item["ref"])
                .ok_or_else(invalid)?;
            let j = edges[i]
                .iter()
                .find(|&&j| item["choice_ref"] == choice(i, j))
                .ok_or_else(stale)?;
            chosen.push((i, *j));
        }
        let assigned = resolve(&edges, &chosen).map_err(decode_error)?;
        // Manual additions derive their seed from the assigned serial. Simulate
        // the canonical batch in reference order and re-check the chosen subset.
        let mut inactive = 0;
        let mut held_slots = Vec::new();
        let mut families = BTreeSet::new();
        let mut rows = Vec::new();
        let mut excluded = Vec::new();
        let mut unchanged = Vec::new();
        let (mut matched, mut storage, mut missing, mut ambiguous, mut eligible) = (0, 0, 0, 0, 0);
        for (i, rec) in records.iter().enumerate() {
            let r = role(rec)?;
            let family = Family::of(r);
            let mut verdict = "unverified";
            let mut create = None;
            let mut choices = Vec::new();
            let mut exclusion = None;
            let mut markers_repaired = false;
            let binding = if let Demand::Assigned(j) = assigned[i] {
                let local = &self.view.inventory[j];
                verdict = audit(pc, &local.payload, r);
                markers_repaired = candidate_repaired[i];
                if local.bank == Bank::Storage {
                    storage += 1;
                    Binding::StorageOnly
                } else {
                    matched += 1;
                    Binding::EquivalentLocalRecipe
                }
            } else if let Demand::Available(left) = &assigned[i] {
                ambiguous += 1;
                markers_repaired = candidate_repaired[i];
                choices = left.iter().map(|&j| choice(i, j)).collect();
                Binding::Ambiguous
            } else if assigned[i] == Demand::Exhausted || ineligible[i] {
                exclusion = Some(if assigned[i] == Demand::Exhausted {
                    "reserved"
                } else {
                    inactive += 1;
                    "ineligible"
                });
                Binding::Unsupported
            } else if self.view.coverage != Coverage::Complete {
                exclusion = Some("unverified_coverage");
                Binding::UnverifiedCoverage
            } else {
                missing += 1;
                if !self.can_add(family, 1) {
                    exclusion = Some(CreateExclusion::CapacityFull.as_str());
                } else {
                    let result = match family {
                        Family::Equipment => {
                            let use_batch =
                                held_slots.len() < 16 && self.can_add(family, held_slots.len() + 1);
                            if use_batch {
                                match self.equipment(rec, &held_slots) {
                                    Ok((
                                        CharacterEdit::AddEquipment { slot_index, .. },
                                        label,
                                        repaired,
                                    )) => {
                                        held_slots.push(slot_index);
                                        Ok((label, repaired))
                                    }
                                    Ok(_) => Err(CreateExclusion::CapacityFull),
                                    Err(CreateExclusion::CapacityFull)
                                        if !held_slots.is_empty() =>
                                    {
                                        self.equipment(rec, &[])
                                            .map(|(_, label, repaired)| (label, repaired))
                                    }
                                    Err(err) => Err(err),
                                }
                            } else {
                                self.equipment(rec, &[])
                                    .map(|(_, label, repaired)| (label, repaired))
                            }
                        }
                        Family::Scroll => self
                            .scroll(rec)
                            .and_then(|req| self.validate_scrolls(&[req]))
                            .map(|()| ("replayed", false)),
                    };
                    match result {
                        Ok((label, repaired)) => {
                            verdict = label;
                            markers_repaired = repaired;
                            families.insert(family.name());
                            if params["scope"] == "all" || params["scope"] == family.name() {
                                create = Some(family.name());
                                eligible += 1
                            } else {
                                exclusion = Some("other_family");
                            }
                        }
                        Err(reason) => {
                            exclusion = Some(reason.as_str());
                        }
                    }
                }
                Binding::Missing
            };
            let id = ordinal(i);
            if create.is_none() {
                unchanged.push(id.clone());
                if matches!(
                    binding,
                    Binding::Missing | Binding::UnverifiedCoverage | Binding::Unsupported
                ) {
                    excluded.push(id.clone())
                }
            }
            rows.push(json!({
                "ref": id, "status": status(binding), "audit": verdict,
                "exclusion": exclusion, "eligible": create, "choices": choices,
                "markers_repaired": markers_repaired
            }));
        }

        let (readiness, resolved_positions) =
            self.compute_write_readiness(package, records, &assigned, &ineligible)?;
        let result = json!({
            "rows": rows,
            "counts": {
                "matched": matched, "missing": missing, "storage": storage,
                "ambiguous": ambiguous, "eligible": eligible
            },
            "blocked": ambiguous > 0 || (eligible == 0 && matched + storage + inactive != records.len()),
            "unsupported": excluded,
            "unchanged": unchanged,
            "eligible_families": families,
            "write_readiness": write_readiness_json(&readiness),
        });
        Ok((result, readiness, resolved_positions))
    }

    fn review(&mut self, params: &Value, package: &Value) -> Result<Value> {
        Ok(self.review_with_readiness(params, package)?.0)
    }

    fn compute_write_readiness(
        &self,
        package: &Value,
        records: &[Value],
        assigned: &[Demand],
        ineligible: &[bool],
    ) -> Result<(WriteReadiness, [Option<ResolvedLocalRef>; MAX_RECORDS])> {
        let plain = self.inventory.decrypted().as_bytes();
        let pc = self.installed.equipment;
        let empty_slots = empty_preset_slots(plain).map_err(write_error)?;
        let ranges = tag_ranges(plain).map_err(write_error)?;
        let bank_start = |tag: u32, expected_bytes: usize| -> Option<usize> {
            let r = ranges.get(&tag)?;
            if r.len() != 4 + expected_bytes {
                return None;
            }
            let cnt = u32::from_le_bytes(plain[r.start..r.start + 4].try_into().ok()?) as usize;
            (cnt == expected_bytes).then_some(r.start + 4)
        };
        let held_start = bank_start(0x938a61dd, 2500 * 240);
        let storage_start = bank_start(0xfe422a50, 4000 * 232);
        let scroll_start = bank_start(0xd73a7c7f, 400 * 232);

        let mut blockers: BTreeSet<PresetBlocker> = BTreeSet::new();
        let mut equip_blockers = initial_equip_blockers(plain, self.view.coverage);
        if self.view.coverage != Coverage::Complete {
            blockers.insert(PresetBlocker::CoverageIncomplete);
        }
        if empty_slots.is_empty() {
            blockers.insert(PresetBlocker::NoEmptyPresetSlot);
        }

        let mut occupied_positions_count = 0usize;
        let mut equip_occupied_count = 0usize;
        let mut distinct_resolved: BTreeMap<(LocalBank, usize), bool> = BTreeMap::new();
        let mut seen_core_ids: BTreeSet<u64> = BTreeSet::new();
        let mut seen_id_owners: BTreeMap<u64, (LocalBank, usize)> = BTreeMap::new();
        let mut equip_style_held: [BTreeSet<usize>; 2] = [BTreeSet::new(), BTreeSet::new()];
        let mut resolved_positions: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        let magic = self.view.active.attributes[6];
        let learned_skills: BTreeSet<u16> = self
            .view
            .active
            .config
            .skills
            .iter()
            .map(|row| row[0])
            .collect();
        let hell_bindings = pc.r.hell_skill_binding_map();

        for (pos, resolved_slot) in resolved_positions.iter_mut().enumerate() {
            let id = references(package, pos);
            if id.is_null() {
                continue;
            }
            occupied_positions_count += 1;
            let is_equip_pos = pos < EQUIP_POSITIONS_COUNT;
            if is_equip_pos {
                equip_occupied_count += 1;
            }
            let Some(rec_idx) = records.iter().position(|r| r["ref"] == *id) else {
                blockers.insert(PresetBlocker::MissingItems);
                if is_equip_pos {
                    equip_blockers.insert(EquipBlocker::MissingItems);
                }
                continue;
            };
            match &assigned[rec_idx] {
                Demand::Available(_) => {
                    blockers.insert(PresetBlocker::AmbiguousMatches);
                    if is_equip_pos {
                        equip_blockers.insert(EquipBlocker::AmbiguousMatches);
                    }
                }
                Demand::Exhausted => {
                    blockers.insert(PresetBlocker::MissingItems);
                    if is_equip_pos {
                        equip_blockers.insert(EquipBlocker::MissingItems);
                    }
                }
                Demand::Absent => {
                    if ineligible[rec_idx] {
                        blockers.insert(PresetBlocker::IneligibleItems);
                        if is_equip_pos {
                            equip_blockers.insert(EquipBlocker::IneligibleItems);
                        }
                    } else if self.view.coverage == Coverage::Complete {
                        blockers.insert(PresetBlocker::MissingItems);
                        if is_equip_pos {
                            equip_blockers.insert(EquipBlocker::MissingItems);
                        }
                    } else {
                        blockers.insert(PresetBlocker::CoverageIncomplete);
                        if is_equip_pos {
                            equip_blockers.insert(EquipBlocker::CoverageIncomplete);
                        }
                    }
                }
                Demand::Assigned(local_idx) => {
                    let local = &self.view.inventory[*local_idx];
                    let item_role = ItemRole::at(pos);
                    let bank_ok = match (item_role, local.bank) {
                        (ItemRole::Scroll, Bank::ScrollMain)
                        | (ItemRole::Equipment | ItemRole::SoulCore, Bank::Held | Bank::Storage) => {
                            true
                        }
                        (ItemRole::Scroll, Bank::Held | Bank::Storage)
                        | (ItemRole::Equipment | ItemRole::SoulCore, Bank::ScrollMain) => false,
                    };
                    let magic_ok = if pos >= 22 {
                        pc.r.soul_core_magic_threshold(pos - 22)
                            .is_some_and(|req| magic >= req)
                    } else {
                        true
                    };
                    let slot_style_ok = pc.r.item_fits_slot_and_style(local.payload.id(), pos);
                    let flag_ok = local.payload.preset_eligible(item_role);
                    let id64 = local.payload.identity().0;
                    let key = local.payload.key();
                    let local_bank = LocalBank::from_bank(local.bank);
                    let bank_slot = (local_bank, local.index);
                    let core_unique_ok = if pos >= 22 {
                        seen_core_ids.insert(id64)
                    } else {
                        true
                    };
                    let id_owner_ok = if id64 == 0 || key == 0 {
                        false
                    } else if let Some(&prev) = seen_id_owners.get(&id64) {
                        prev == bank_slot
                    } else {
                        seen_id_owners.insert(id64, bank_slot);
                        true
                    };

                    if is_equip_pos {
                        if local.bank == Bank::Storage {
                            equip_blockers.insert(EquipBlocker::ItemsInStorage);
                        } else if !bank_ok || !slot_style_ok {
                            equip_blockers.insert(EquipBlocker::EquipIncompatible);
                        }
                        if !flag_ok || !id_owner_ok {
                            equip_blockers.insert(EquipBlocker::IneligibleItems);
                        }
                        if item_role == ItemRole::Equipment && local.bank == Bank::Held {
                            if !equip_style_held[pos / 11].insert(local.index) {
                                equip_blockers.insert(EquipBlocker::EquipIncompatible);
                            }
                            if pos % 11 < 2 && local.payload.is_hell() {
                                let hell_sk = local.payload.hell_skill();
                                if hell_sk != 0
                                    && !learned_skills.contains(&hell_sk)
                                    && hell_bindings.get(&hell_sk).is_none_or(|indices| {
                                        validate_hell_destinations(indices).is_err()
                                    })
                                {
                                    equip_blockers.insert(EquipBlocker::EquipIncompatible);
                                }
                            }
                        }
                    }

                    if !bank_ok
                        || !flag_ok
                        || !slot_style_ok
                        || !magic_ok
                        || !core_unique_ok
                        || !id_owner_ok
                    {
                        blockers.insert(PresetBlocker::IneligibleItems);
                        continue;
                    }

                    let raw_slice = match local.bank {
                        Bank::Held => held_start.and_then(|base| {
                            let start = base + local.index * 240;
                            plain.get(start..start + 240)
                        }),
                        Bank::Storage => storage_start.and_then(|base| {
                            let start = base + local.index * 232;
                            plain.get(start..start + 232)
                        }),
                        Bank::ScrollMain => scroll_start.and_then(|base| {
                            let start = base + local.index * 232;
                            plain.get(start..start + 232)
                        }),
                    };
                    let Some(raw) = raw_slice.filter(|raw| raw[..0xe8] == local.payload.0) else {
                        blockers.insert(PresetBlocker::CoverageIncomplete);
                        if is_equip_pos {
                            equip_blockers.insert(EquipBlocker::CoverageIncomplete);
                        }
                        continue;
                    };

                    distinct_resolved.insert(bank_slot, local.payload.is_locked());
                    *resolved_slot = Some(ResolvedLocalRef {
                        bank: local_bank,
                        slot_index: local.index,
                        item_id: local.payload.id(),
                        inventory_key: key,
                        identity64: id64,
                        expected_record_sha256: nioh3_save::sha256_hex(raw),
                    });
                }
            }
        }

        if occupied_positions_count == 0 {
            blockers.insert(PresetBlocker::EmptyLoadout);
        }
        if equip_occupied_count == 0
            && (0..EQUIP_POSITIONS_COUNT).all(|pos| {
                let code = nioh3_domain::loadout::CODES[pos % 11] as usize;
                self.view.equipment[pos / 11][code] == nioh3_domain::loadout::EMPTY
            })
        {
            equip_blockers.insert(EquipBlocker::MissingItems);
        }
        if equip_blockers.is_empty()
            && (0..EQUIP_POSITIONS_COUNT).all(|pos| {
                let code = nioh3_domain::loadout::CODES[pos % 11] as usize;
                let target = resolved_positions[pos]
                    .as_ref()
                    .map(|r| r.slot_index as u32)
                    .unwrap_or(nioh3_domain::loadout::EMPTY);
                target == self.view.equipment[pos / 11][code]
            })
        {
            equip_blockers.insert(EquipBlocker::NoChanges);
        }

        let resolved_held_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::Held)
            .count();
        let resolved_storage_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::Storage)
            .count();
        let resolved_scroll_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::ScrollMain)
            .count();
        let already_locked_count = distinct_resolved.values().filter(|&&locked| locked).count();
        let to_lock_count = distinct_resolved.len().saturating_sub(already_locked_count);

        let occupied_held = self
            .view
            .inventory
            .iter()
            .filter(|r| r.bank == Bank::Held)
            .count();
        if resolved_storage_count > HELD_EQUIPMENT_LIMIT.saturating_sub(occupied_held) {
            blockers.insert(PresetBlocker::StorehouseCapacity);
        }

        let preset_blockers: Vec<PresetBlocker> = blockers.into_iter().collect();
        let preset_ready = preset_blockers.is_empty();
        let equip_blockers: Vec<EquipBlocker> = equip_blockers.into_iter().collect();
        let equip_ready = equip_blockers.is_empty();
        Ok((
            WriteReadiness {
                empty_preset_slots: empty_slots,
                occupied_positions_count,
                resolved_held_count,
                resolved_storage_count,
                resolved_scroll_count,
                already_locked_count,
                to_lock_count,
                preset_ready,
                preset_blockers,
                equip_ready,
                equip_blockers,
            },
            resolved_positions,
        ))
    }
}

impl SaveApplication {
    pub(super) fn loadout(&mut self, op: &str, params: &Value) -> Result<Value> {
        let id = param_str(params, "save_id")?;
        let installed = self
            .source
            .installed()
            .filter(|s| matches!(s.file_version, GameFileVersion(3, 0, 2, 0) | GameFileVersion(3, 1, 1, 0))
                && matches!(s.engine.context(), EngineContext::Production(p) if p.game_file_version == s.file_version))
            .ok_or_else(unsupported)?;
        let pc = installed.equipment;
        let exe = installed.executable.clone();
        let (hash, inventory) = self.current_inventory(&id)?;
        let decrypted = inventory.decrypted();
        let save_revision = decrypted
            .as_bytes()
            .get(8..12)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_le_bytes);
        let build = match save_revision {
            Some(nioh3_save::user_layout::PC30101_REVISION) => BUILD_30101,
            _ => BUILD,
        };
        let view = nioh3_save::loadout::inspect(decrypted.as_bytes(), selection(params)?)
            .map_err(decode_error)?;
        if matches!(op, "loadout_index" | "loadout_detail") {
            let snapshot = sha256_bytes(format!("{build}/{id}/{hash}").as_bytes());
            return project_for_build(&view, params, &snapshot, Some(&hash), pc, &exe, build);
        }
        let previous = self.loadout_review.take();
        // Only the source hash is case-insensitive. Preserve review and
        // choice tokens verbatim, including during a saved review replay.
        let source = params["source_sha256"]
            .as_str()
            .ok_or_else(stale)?
            .to_ascii_lowercase();
        if source != hash.to_ascii_lowercase() {
            return Err(stale());
        }
        let path = &inventory.save_path;
        let host = self.host();
        if host
            .unresolved_target_operation(path)
            .map_err(|_| stale())?
            .is_some()
            || self.pending_refresh.contains_key(&id)
        {
            return Err(stale());
        }
        self.source.layout_gate(decrypted.layout(), true)?;
        let SaveSource::Pc30001(installed) = &mut self.source else {
            return Err(unsupported());
        };
        let mut target = Target {
            inventory: &inventory,
            view: &view,
            data: &self.data_root,
            installed,
            build,
        };
        if op == "loadout_review" {
            let package = parse(params["package"].as_str().ok_or_else(invalid)?)?;
            let mut params = params.clone();
            params["source_sha256"] = json!(source);
            let mut result = target.review(&params, &package)?;
            let token =
                sha256_bytes(format!("{build}/{}/{params}/{result}", new_snapshot_id()).as_bytes());
            self.loadout_review = Some(Review {
                token: token.clone(),
                expires: Instant::now() + PLAN_TTL,
                params,
                package,
                result: result.clone(),
            });
            result["review_ref"] = json!(token);
            result["expires_in_seconds"] = json!(PLAN_TTL.as_secs());
            return Ok(json!({"loadout_review":result}));
        }
        let review = previous
            .filter(|r| {
                r.token == params["review_ref"]
                    && Instant::now() < r.expires
                    && r.params["save_id"] == id
                    && r.params["source_sha256"] == source
            })
            .ok_or_else(stale)?;
        target.installed.check_write().map_err(|_| unsupported())?;
        if op == "prepare_loadout_preset" {
            let (fresh_review, readiness, resolved_positions) =
                target.review_with_readiness(&review.params, &review.package)?;
            if fresh_review != review.result {
                return Err(stale());
            }
            if params["lock_referenced_items"] != Value::Bool(true) {
                return Err(unsupported());
            }
            let preset_index = params["preset_index"]
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .filter(|&i| PresetIndex::new(i).is_some())
                .ok_or_else(|| write_error(WriteError::Reference))?;
            let raw_name = params["preset_name"]
                .as_str()
                .ok_or_else(|| write_error(WriteError::PresetNameInvalid))?;
            let (_, preset_name_utf16) = encode_preset_name_utf16(raw_name).map_err(write_error)?;

            if readiness
                .preset_blockers
                .contains(&PresetBlocker::CoverageIncomplete)
            {
                return Err(write_error(WriteError::CoverageIncomplete));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::AmbiguousMatches)
            {
                return Err(write_error(WriteError::Ambiguous));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::NoEmptyPresetSlot)
            {
                return Err(write_error(WriteError::PresetFull));
            }
            if !readiness.empty_preset_slots.contains(&preset_index) {
                return Err(write_error(WriteError::PresetOccupied));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::EmptyLoadout)
                || readiness
                    .preset_blockers
                    .contains(&PresetBlocker::MissingItems)
                || readiness
                    .preset_blockers
                    .contains(&PresetBlocker::IneligibleItems)
            {
                return Err(write_error(WriteError::MissingItems));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::StorehouseCapacity)
            {
                return Err(write_error(WriteError::Capacity));
            }
            if !readiness.preset_ready {
                return Err(write_error(WriteError::Unsupported));
            }

            let plain = inventory.decrypted().as_bytes();
            let utc_seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| write_error(WriteError::Layout))?
                .as_secs();
            let raw_plan = LoadoutPresetWritePlan {
                expected_plaintext_sha256: nioh3_save::sha256_hex(plain),
                preset_index,
                preset_name_utf16,
                utc_seconds,
                positions: resolved_positions,
                lock_referenced_items: true,
                skill_order: Some(pc.r.skill_key_order()),
                prestige_order: Some(pc.r.prestige_key_order()),
                expected_preset_sha256: String::new(),
                expected_output_plaintext_sha256: String::new(),
            };
            let (frozen_plan, preview) =
                prepare_loadout_preset(plain, raw_plan).map_err(write_error)?;
            let save_plan = host
                .plan_loadout_preset(path, &hash, frozen_plan)
                .map_err(|err| {
                    if let nioh3_save::SaveReadError::LoadoutWrite(we) = err {
                        write_error(we)
                    } else {
                        stale()
                    }
                })?;
            return Ok(self.plan_payload(
                &id,
                &hash,
                "edit",
                save_plan,
                preset_preview_json(&preview),
            ));
        }
        if op == "prepare_loadout_equip" {
            let (fresh_review, readiness, resolved_positions) =
                target.review_with_readiness(&review.params, &review.package)?;
            if fresh_review != review.result {
                return Err(stale());
            }
            if readiness
                .equip_blockers
                .contains(&EquipBlocker::CoverageIncomplete)
            {
                return Err(write_error(WriteError::CoverageIncomplete));
            }
            if readiness
                .equip_blockers
                .contains(&EquipBlocker::AmbiguousMatches)
            {
                return Err(write_error(WriteError::Ambiguous));
            }
            if readiness
                .equip_blockers
                .contains(&EquipBlocker::ItemsInStorage)
            {
                return Err(write_error(WriteError::ItemsInStorage));
            }
            if readiness
                .equip_blockers
                .contains(&EquipBlocker::EquipIncompatible)
            {
                return Err(write_error(WriteError::EquipIncompatible));
            }
            if readiness
                .equip_blockers
                .contains(&EquipBlocker::MissingItems)
                || readiness
                    .equip_blockers
                    .contains(&EquipBlocker::IneligibleItems)
            {
                return Err(write_error(WriteError::MissingItems));
            }
            if readiness.equip_blockers.contains(&EquipBlocker::NoChanges) {
                return Err(write_error(WriteError::NoChanges));
            }
            if !readiness.equip_ready {
                return Err(write_error(WriteError::Unsupported));
            }

            let plain = inventory.decrypted().as_bytes();
            let equipment_positions: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] =
                std::array::from_fn(|i| resolved_positions[i].clone());
            let all_hell_bindings = pc.r.hell_skill_binding_map();
            let mut hell_skill_bindings = BTreeMap::new();
            for pos in [0usize, 1, 11, 12] {
                if let Some(r) = &equipment_positions[pos] {
                    if let Some(local) = view
                        .inventory
                        .iter()
                        .find(|l| l.bank == Bank::Held && l.index == r.slot_index)
                    {
                        if local.payload.is_hell() {
                            let sk = local.payload.hell_skill();
                            if sk != 0 && !view.active.config.skills.iter().any(|row| row[0] == sk)
                            {
                                let indices = all_hell_bindings
                                    .get(&sk)
                                    .ok_or_else(|| write_error(WriteError::EquipIncompatible))?;
                                hell_skill_bindings.insert(sk, indices.clone());
                            }
                        }
                    }
                }
            }
            let tables = VerifiedEquipTables::from_installed_rows(
                pc.r.item.rows(),
                pc.r.stone_table_130.rows(),
                pc.r.skill_commands.rows(),
            )
            .map_err(write_error)?;
            let (frozen_plan, preview) =
                prepare_loadout_equip(plain, equipment_positions, hell_skill_bindings, &tables)
                    .map_err(write_error)?;
            let save_plan = host
                .plan_loadout_equip(path, &hash, frozen_plan)
                .map_err(|err| {
                    if let nioh3_save::SaveReadError::LoadoutWrite(we) = err {
                        write_error(we)
                    } else {
                        stale()
                    }
                })?;
            return Ok(self.plan_payload(
                &id,
                &hash,
                "edit",
                save_plan,
                equip_preview_json(&preview),
            ));
        }
        if op != "prepare_loadout_items" {
            return Err(unsupported());
        }
        if target.review(&review.params, &review.package)? != review.result {
            return Err(stale());
        }
        let family = match params["family"].as_str() {
            Some("equipment") => Family::Equipment,
            Some("scroll") => Family::Scroll,
            _ => return Err(invalid()),
        };
        admit_review(&review.result, &review.params["scope"], family)?;
        let selected = params["selected_refs"]
            .as_array()
            .filter(|a| (1..=16).contains(&a.len()))
            .ok_or_else(invalid)?;
        let records = review.package["records"].as_array().ok_or_else(invalid)?;
        let mut indices = BTreeSet::new();
        for name in selected {
            let i = records
                .iter()
                .position(|r| r["ref"] == *name)
                .ok_or_else(invalid)?;
            if !indices.insert(i) || review.result["rows"][i]["eligible"] != family.name() {
                return Err(unsupported());
            }
        }
        if !target.can_add(family, indices.len()) {
            return Err(capacity());
        }
        let (kind, plan) = match family {
            Family::Equipment => {
                let mut taken = Vec::new();
                let mut edits = Vec::new();
                for i in indices {
                    let (edit, label, repaired) = target
                        .equipment(&records[i], &taken)
                        .map_err(CreateExclusion::into_host_error)?;
                    let CharacterEdit::AddEquipment { slot_index, .. } = &edit else {
                        return Err(unsupported());
                    };
                    if review.result["rows"][i]["audit"] != label
                        || review.result["rows"][i]["markers_repaired"] != repaired
                    {
                        return Err(stale());
                    }
                    taken.push(*slot_index);
                    edits.push(edit);
                }
                ("edit", host.plan_character_edit(path, &hash, edits))
            }
            Family::Scroll => {
                let requests = indices
                    .into_iter()
                    .map(|i| {
                        target
                            .scroll(&records[i])
                            .map_err(CreateExclusion::into_host_error)
                    })
                    .collect::<Result<Vec<_>>>()?;
                target
                    .validate_scrolls(&requests)
                    .map_err(CreateExclusion::into_host_error)?;
                (
                    "install_many",
                    host.plan_install_many(path, &hash, requests),
                )
            }
        };
        let plan = plan.map_err(|_| stale())?;
        Ok(self.plan_payload(&id,&hash,kind,plan,json!({"loadout":{"family":family.name(),"count":selected.len(),"selected_refs":selected}})))
    }
}

#[cfg(test)]
mod tests;
