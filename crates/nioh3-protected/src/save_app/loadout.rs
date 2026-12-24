//! A review owns only decoded recipes and opaque local choices. Re-read the
//! target and reconstruct every selected addition before admitting one plan.
use super::*;
use crate::loadout::{
    audit, decode_error, equivalent, fail, fits, invalid, ordinal, parse, project, recipe,
    references, role, selection, stale, status, unsupported,
};
use nioh3_domain::loadout::{
    resolve, Bank, Binding, Coverage, Demand, Payload, ReadOnlySnapshot, Role as ItemRole, BUILD,
};
use nioh3_save::transform::SaveTransformHost;
use std::collections::BTreeSet;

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
}

fn candidates(
    rec: &Value,
    role: ItemRole,
    inventory: &[nioh3_domain::loadout::Local],
) -> Result<(Vec<usize>, bool)> {
    let mut targets = Vec::new();
    let mut ineligible = false;
    for (j, local) in inventory.iter().enumerate() {
        if (local.bank == Bank::ScrollMain) == (role == ItemRole::Scroll)
            && rec["item_id"] == local.payload.id()
            && equivalent(rec, &recipe(&local.payload, role)?)
        {
            if local.payload.eligible(role) {
                targets.push(j)
            } else {
                ineligible = true;
            }
        }
    }
    Ok((targets, ineligible))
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
    fn equipment(&self, row: &Value, taken: &[usize]) -> Result<(CharacterEdit, &'static str)> {
        let pc = self.installed.equipment;
        let plain = self.inventory.decrypted().as_bytes();
        let (key, serial) = equipment_counters(plain).map_err(|_| unsupported())?;
        let advance = |n: u32| {
            n.checked_add(taken.len() as u32)
                .filter(|v| *v != 0 && *v != u32::MAX)
                .ok_or_else(capacity)
        };
        let (key, serial) = (advance(key)?, advance(serial)?);
        if self.view.inventory.iter().any(|x| {
            x.payload.identity().0 == u64::from(serial)
                || (x.bank != Bank::ScrollMain && x.payload.key() == key)
        }) {
            return Err(capacity());
        }
        let slot_index = next_free_equipment_slot(plain, taken).ok_or_else(capacity)?;
        let free = equipment_record(plain, slot_index).map_err(|_| capacity())?;
        let f = &row["fields"];
        let mut request = json!({
            "item_id":row["item_id"], "rarity":f["rarity"], "level":f["level"], "plus":f["plus"],
            "hell":f["hell"], "hell_skill":f["hell_skill"], "enhanced_skill":f["enhanced_skill"],
            "seed":f["seed"]
        });
        let exact = |record: &[u8]| -> Result<bool> {
            let fields = equipment_fields(record).map_err(|_| unsupported())?;
            let p = Payload(
                record[..RECORD_BYTES]
                    .try_into()
                    .map_err(|_| unsupported())?,
            );
            Ok(!fields.worn
                && !fields.locked
                && !fields.favorite
                && p.identity().0 == u64::from(serial)
                && p.key() == key
                && equivalent(row, &recipe(&p, role(row)?)?))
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
        let (record, verdict) = if let Some(record) = seeded().ok().filter(|r| exact(r) == Ok(true))
        {
            (record, "replayed")
        } else {
            request.as_object_mut().ok_or_else(invalid)?.remove("seed");
            let effects = row["effects"].as_array().ok_or_else(invalid)?;
            request["effects"] = Value::Array(effects.iter().enumerate()
                .filter(|(_, e)| !e.is_null())
                .map(|(i,e)|json!({
                    "index":i, "effect_id":e["effect_id"], "value":e["value"], "star":e["star"]
                })).collect());
            let new = crate::equipment_rules::new_equipment_for(self.data, &request, Some(pc))
                .map_err(|_| unsupported())?;
            let record =
                build_equipment_record(free, &new, key, serial).map_err(|_| unsupported())?;
            if !exact(&record)? {
                return Err(unsupported());
            }
            (record, "modded")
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
        ))
    }

    fn scroll(&mut self, row: &Value) -> Result<InstallRequest> {
        let f = &row["fields"];
        let seed = param_u64(f, "seed")?;
        let params = json!({
            "record_type": row["item_id"], "revision": f["revision"], "rarity": f["rarity"],
            "level": f["level"], "seed": seed, "playthrough": f["playthrough"],
            "calamity_extra": f["playthrough"]==5 && seed & 0x2000_0000!=0
        });
        let candidate = self.installed.preview(&params).map_err(|_| unsupported())?;
        if candidate["installable"] != true {
            return Err(unsupported());
        }
        let transfer_count = param_u64(f, "transfer_count")? as u32;
        let (candidate_record, _) = self
            .installed
            .install(
                self.inventory,
                &candidate,
                param_u64(f, "recommended_level")? as u16,
                transfer_count,
            )
            .map_err(|_| unsupported())?;
        let p = Payload(
            nioh3_save::codec::write_post_insertion_state(&candidate_record)
                .map_err(|_| unsupported())?,
        );
        if !equivalent(row, &recipe(&p, ItemRole::Scroll)?)
            || p.0[24] & 4 != 0
            || p.identity().0 > u64::from(u32::MAX)
        {
            return Err(unsupported());
        }
        Ok(InstallRequest {
            candidate_record,
            transfer_count,
        })
    }

    fn validate_scrolls(&self, requests: &[InstallRequest]) -> Result<()> {
        let host = SaveTransformHost::register(&self.inventory.save_path).map_err(|_| stale())?;
        if host.plaintext() != self.inventory.decrypted().as_bytes() {
            return Err(stale());
        }
        let staged = host.install_many(requests).map_err(|_| capacity())?;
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
                || recipe(&p, ItemRole::Scroll)?
                    != recipe(
                        &Payload(
                            nioh3_save::codec::write_post_insertion_state(
                                &request.candidate_record,
                            )
                            .map_err(|_| unsupported())?,
                        ),
                        ItemRole::Scroll,
                    )?
            {
                return Err(unsupported());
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

    fn review(&mut self, params: &Value, package: &Value) -> Result<Value> {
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
        for rec in records {
            let (targets, inactive) = candidates(rec, role(rec)?, &self.view.inventory)?;
            edges.push(targets);
            ineligible.push(inactive);
        }
        // Source digest pins all banks, including keys, high identity words and padding.
        let prefix = sha256_bytes(
            json!([
                BUILD,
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
            let binding = if let Demand::Assigned(j) = assigned[i] {
                let local = &self.view.inventory[j];
                verdict = audit(pc, &local.payload, r);
                if local.bank == Bank::Storage {
                    storage += 1;
                    Binding::StorageOnly
                } else {
                    matched += 1;
                    Binding::EquivalentLocalRecipe
                }
            } else if let Demand::Available(left) = &assigned[i] {
                ambiguous += 1;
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
                Binding::UnverifiedCoverage
            } else {
                missing += 1;
                if self.can_add(family, 1) {
                    let result = match family {
                        Family::Equipment => {
                            let batch = self.equipment(rec, &held_slots);
                            match batch {
                                Ok((CharacterEdit::AddEquipment { slot_index, .. }, label))
                                    if held_slots.len() < 16
                                        && self.can_add(family, held_slots.len() + 1) =>
                                {
                                    held_slots.push(slot_index);
                                    Ok(label)
                                }
                                _ if !held_slots.is_empty() => {
                                    self.equipment(rec, &[]).map(|(_, label)| label)
                                }
                                _ => Err(unsupported()),
                            }
                        }
                        Family::Scroll => self
                            .scroll(rec)
                            .and_then(|req| self.validate_scrolls(&[req]))
                            .map(|()| "replayed"),
                    };
                    if let Ok(label) = result {
                        verdict = label;
                        families.insert(family.name());
                        if params["scope"] == "all" || params["scope"] == family.name() {
                            create = Some(family.name());
                            eligible += 1
                        } else {
                            exclusion = Some("other_family");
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
                "exclusion": exclusion, "eligible": create, "choices": choices
            }));
        }
        Ok(json!({
            "rows": rows,
            "counts": {
                "matched": matched, "missing": missing, "storage": storage,
                "ambiguous": ambiguous, "eligible": eligible
            },
            "blocked": ambiguous > 0 || (eligible == 0 && matched + storage + inactive != records.len()),
            "unsupported": excluded, "unchanged": unchanged, "eligible_families": families
        }))
    }
}

impl SaveApplication {
    pub(super) fn loadout(&mut self, op: &str, params: &Value) -> Result<Value> {
        let id = param_str(params, "save_id")?;
        let installed = self
            .source
            .installed()
            .filter(|s| s.file_version == GameFileVersion(3, 0, 2, 0)
                && matches!(s.engine.context(), EngineContext::Production(p) if p.game_file_version == s.file_version))
            .ok_or_else(unsupported)?;
        let pc = installed.equipment;
        let exe = installed.executable.clone();
        let previous = self.loadout_review.take();
        let (hash, inventory) = self.current_inventory(&id)?;
        let decrypted = inventory.decrypted();
        let view = nioh3_save::loadout::inspect(decrypted.as_bytes(), selection(params)?)
            .map_err(decode_error)?;
        if matches!(op, "loadout_index" | "loadout_detail") {
            let snapshot = sha256_bytes(format!("{BUILD}/{id}/{hash}").as_bytes());
            return project(&view, params, &snapshot, Some(&hash), pc, &exe);
        }
        if params["source_sha256"] != hash {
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
        };
        if op == "loadout_review" {
            let package = parse(params["package"].as_str().ok_or_else(invalid)?)?;
            let mut result = target.review(params, &package)?;
            let token =
                sha256_bytes(format!("{BUILD}/{}/{params}/{result}", new_snapshot_id()).as_bytes());
            self.loadout_review = Some(Review {
                token: token.clone(),
                expires: Instant::now() + PLAN_TTL,
                params: params.clone(),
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
                    && r.params["source_sha256"] == hash
            })
            .ok_or_else(stale)?;
        target.installed.check_write().map_err(|_| unsupported())?;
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
                    let (edit, label) = target.equipment(&records[i], &taken)?;
                    let CharacterEdit::AddEquipment { slot_index, .. } = &edit else {
                        return Err(unsupported());
                    };
                    if review.result["rows"][i]["audit"] != label {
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
                    .map(|i| target.scroll(&records[i]))
                    .collect::<Result<Vec<_>>>()?;
                target.validate_scrolls(&requests)?;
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
