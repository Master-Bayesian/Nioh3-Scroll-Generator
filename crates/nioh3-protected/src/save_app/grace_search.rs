//! Read-only, snapshot-bound grace offers. No equipment bytes cross the bridge.
use super::*;
use crate::pc30001::{long, word};
use nioh3_domain::grace_seeker::{
    menu::{Menu, Tables},
    predict,
    search::{search, Action, Failure, Settings},
    Context, End, Record, CATALOG,
};

fn grace_error(code: &'static str) -> HostError {
    HostError::coded(code, code)
}

// Accessories share the armor item type, but use a separate smith pool.
pub(super) fn context(
    resources: &nioh3_pc30001::Resources,
    record: &[u8],
    difficulty: u8,
    version: GameFileVersion,
) -> Option<Context> {
    if equipment_slot_is_empty(record) {
        return None;
    }
    let item = resources.item(word(record, 0)).ok()?;
    nioh3_domain::grace_seeker::supported_family(item[386], long(item, 96)).then_some(Context {
        version: (version.0 as u8, version.1 as u8, version.2 as u8),
        difficulty,
        item_type: item[386],
    })
}

impl SaveApplication {
    pub(super) fn grace_search(
        &self,
        params: &Value,
        cancel: &AtomicBool,
    ) -> Result<Value, HostError> {
        let source = self
            .source
            .installed()
            .filter(|s| {
                matches!(
                    s.file_version,
                    GameFileVersion(3, 0, 2, 0) | GameFileVersion(3, 1, 1, 0)
                )
            })
            .ok_or_else(|| grace_error("GRACE_VERSION"))?;
        let save_id = param_str(params, "save_id")?;
        let path = self.save_path(&save_id)?;
        let digest = param_str(params, "source_sha256")?;
        let bytes = read_save_bytes(&path)?;
        let current = sha256_bytes(&bytes);
        if !current.eq_ignore_ascii_case(&digest) {
            return Err(grace_error("GRACE_STALE"));
        }
        let fresh;
        let save = match self.cached_read(&save_id, &current) {
            Some(cached) => cached,
            None => {
                fresh = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
                &fresh
            }
        };
        self.source.layout_gate(save.layout(), false)?;
        let plain = save.as_bytes();
        let difficulty = nioh3_save::character::generation_progress(plain)
            .filter(|p| p.difficulty == 4)
            .ok_or_else(|| grace_error("GRACE_DIFFICULTY"))?
            .difficulty;
        let slot = param_u64(params, "slot_index")? as usize;
        let record: &Record = equipment_record(plain, slot)
            .map_err(HostError::from_save)?
            .try_into()
            .map_err(|_| HostError::invalid_request())?;
        let resources = &source.equipment.r;
        let ctx = context(resources, record, difficulty, source.file_version)
            .ok_or_else(|| grace_error("GRACE_ITEM"))?;
        let tables = Tables {
            items: resources.item.rows(),
            effects: resources.effect.rows(),
            groups: resources.effect_group.rows(),
            categories: resources.category.rows(),
            levels: resources.level_curve.rows(),
            rarity: resources.rarity_roll.rows(),
        };
        let result = evaluate(
            record,
            ctx,
            &tables,
            param_u64(params, "target")? as u16,
            param_u64(params, "replace_mask")? as u8,
            cancel,
        )?;
        if !sha256_file(&path)?.eq_ignore_ascii_case(&digest) {
            return Err(grace_error("GRACE_STALE"));
        }
        Ok(result)
    }
}

// Target zero requests just the sequence. A set bit permits permanent
// replacement of that ordinary entry, never a locked or fixed effect.
fn evaluate(
    record: &Record,
    ctx: Context,
    tables: &Tables<'_>,
    target: u16,
    mask: u8,
    cancel: &AtomicBool,
) -> Result<Value, HostError> {
    let seq = predict(record, ctx).map_err(|_| grace_error("GRACE_ITEM"))?;
    let editable_mask = tables
        .editable_mask(record, seq.slot)
        .map_err(|_| grace_error("GRACE_ITEM"))?;
    if mask & !editable_mask != 0 {
        return Err(grace_error("GRACE_MASK"));
    }
    let mut moves = Vec::new();
    let mut status = match seq.end() {
        End::Locked => "locked",
        End::Restricted => "restricted",
        End::Cycle { .. } => "preview",
        End::Limit => return Err(grace_error("GRACE_ITEM")),
    };
    if target != 0 && status == "preview" {
        let goal = CATALOG
            .iter()
            .find(|g| g.effect == target)
            .copied()
            .ok_or_else(|| grace_error("GRACE_TARGET"))?;
        let allowed = mask & editable_mask;
        let settings = Settings {
            protected: std::array::from_fn(|i| allowed & (1 << i) == 0),
            ..Settings::default()
        };
        let menu = (allowed != 0)
            .then(|| Menu::prepare(tables, record, ctx))
            .transpose()
            .map_err(|_| grace_error("GRACE_MENU"))?;
        status = match search(record, ctx, goal, menu.as_ref(), &settings, cancel) {
            Ok(path) => {
                for step in path {
                    let (slot, effect, value) = match step.action {
                        Action::Grace(g) => (seq.slot, g.effect, 0),
                        Action::Ordinary { slot, choice } => (slot, choice.effect, choice.value),
                    };
                    moves.push(json!({"slot":slot,"effect":effect,"value":value,
                        "next":step.next.map_or(0,|g|g.effect)}));
                }
                "found"
            }
            Err(Failure::Cancelled) => "cancelled",
            Err(Failure::Unreachable) => "unreachable",
            Err(Failure::StateLimit) => "state_limit",
            Err(Failure::StepLimit) => "step_limit",
            Err(Failure::MissingMenu | Failure::Menu(_)) => "menu_unavailable",
            Err(Failure::InvalidTarget) => return Err(grace_error("GRACE_TARGET")),
            Err(Failure::Input(_) | Failure::NoCandidate) => return Err(grace_error("GRACE_ITEM")),
        };
    }
    let start = if let End::Cycle { start, .. } = seq.end() {
        start as i32
    } else {
        -1
    };
    Ok(json!({
        "status":status, "grace_slot":seq.slot,"editable_mask":editable_mask,
        "sequence": seq.steps().iter().map(|s|s.current.effect).collect::<Vec<_>>(),
        "cycle_start":start,"targets":CATALOG[..32].iter().map(|g|g.effect).collect::<Vec<_>>(),
        "moves":moves
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nioh3_domain::equipment::{EFFECT_ENTRY_OFFSET, EQUIPMENT_RECORD_BYTES};

    #[test]
    fn cached_read_is_bound_to_save_and_digest() -> Result<(), String> {
        use nioh3_worker::{ContextSelection, Engine, GameFileVersion};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let data = root.join("data");
        let engine = Engine::load(
            &data,
            &root.join("packages/contracts"),
            None,
            ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
        )
        .map_err(|e| format!("{e:?}"))?;
        let mut app = SaveApplication::new(PathBuf::new(), &data, engine.context().clone())
            .map_err(|e| format!("{e:?}"))?;
        let mut plain = vec![0; nioh3_save::USER_SAVE_BYTES];
        plain[..6].copy_from_slice(nioh3_save::USER_SAVE_MAGIC);
        nioh3_save::patch_user_checksum(&mut plain).map_err(|e| format!("{e:?}"))?;
        let bytes = nioh3_save::encrypt_container(&plain).map_err(|e| format!("{e:?}"))?;
        let digest = sha256_bytes(&bytes);
        let save = DecryptedSave::from_container(&bytes).map_err(|e| format!("{e:?}"))?;
        let check = |app: &SaveApplication| -> Result<(), String> {
            let cached = app.cached_read("a", &digest).ok_or("missing cached save")?;
            assert_eq!(cached.as_bytes(), plain);
            assert!(app.cached_read("b", &digest).is_none());
            assert!(app.cached_read("a", &"0".repeat(64)).is_none());
            assert!(app.cached_read("a", &digest.to_uppercase()).is_some());
            Ok(())
        };
        app.recent_read = Some(("a".into(), digest.clone(), save.clone()));
        check(&app)?;
        app.recent_read = None;
        let inventory = SaveInventory::load(Path::new("42/SAVEDATA00/SAVEDATA.BIN"), save, true)
            .map_err(|e| format!("{e:?}"))?;
        app.inventory_cache
            .insert("a".into(), (digest.clone(), inventory));
        check(&app)?;
        Ok(())
    }

    #[test]
    fn protected_search_handles_terminal_states_without_item_tables() -> Result<(), HostError> {
        let mut record = [0; EQUIPMENT_RECORD_BYTES];
        record[48] = 4;
        let offset = EFFECT_ENTRY_OFFSET + 5 * nioh3_domain::equipment::EFFECT_ENTRY_BYTES;
        let ctx = Context {
            version: (3, 0, 2),
            difficulty: 4,
            item_type: 3,
        };
        let tables = Tables {
            items: &[],
            effects: &[],
            groups: &[],
            categories: &[],
            levels: &[],
            rarity: &[],
        };
        let run = |record: &Record, target, mask, cancelled| {
            evaluate(
                record,
                ctx,
                &tables,
                target,
                mask,
                &AtomicBool::new(cancelled),
            )
        };
        for (index, flags, status) in [(14, 2, "preview"), (14, 3, "locked"), (32, 2, "restricted")]
        {
            let grace = CATALOG[index];
            record[offset..offset + 2].copy_from_slice(&grace.group.to_le_bytes());
            record[offset + 4..offset + 6].copy_from_slice(&grace.effect.to_le_bytes());
            record[offset + 14] = flags;
            let preview = run(&record, 0, 0, false)?;
            assert_eq!(preview["grace_slot"], 5);
            assert_eq!(preview["sequence"][0], grace.effect);
            assert_eq!(preview["editable_mask"], 0);
            assert_eq!(preview["status"], status);
            assert_eq!(preview["moves"], json!([]));
            if status == "preview" {
                let same = run(&record, grace.effect, 0, false)?;
                assert_eq!(same["status"], "found");
                assert_eq!(same["moves"], json!([]));
                let cancelled = run(&record, CATALOG[11].effect, 0, true)?;
                assert_eq!(cancelled["status"], "cancelled");
                assert_eq!(cancelled["moves"], json!([]));
                assert_eq!(
                    run(&record, CATALOG[32].effect, 0, false)?["status"],
                    "unreachable"
                );
                assert_eq!(
                    run(&record, 0xDEAD, 0, false).err().and_then(|e| e.code),
                    Some("GRACE_TARGET")
                );
                assert_eq!(
                    run(&record, CATALOG[11].effect, 1, false)
                        .err()
                        .and_then(|e| e.code),
                    Some("GRACE_MASK")
                );
            } else {
                assert_eq!(preview["cycle_start"], -1);
                assert_eq!(
                    run(&record, CATALOG[11].effect, 0, false)?["status"],
                    status
                );
            }
        }
        Ok(())
    }

    #[test]
    fn grace_job_round_trip() -> Result<(), String> {
        let mut record = [0; EQUIPMENT_RECORD_BYTES];
        record[48] = 5;
        let slot = &mut record[EFFECT_ENTRY_OFFSET..];
        slot[..2].copy_from_slice(&CATALOG[14].group.to_le_bytes());
        slot[4..6].copy_from_slice(&CATALOG[14].effect.to_le_bytes());
        slot[14] = 2;
        let before = record;
        // No game tables are needed when all ordinary entries are protected.
        let tables = Tables {
            items: &[],
            effects: &[],
            groups: &[],
            categories: &[],
            levels: &[],
            rarity: &[],
        };
        let target = CATALOG[11].effect;
        let mut contract = crate::Contract::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )
        .map_err(|e| format!("{e:?}"))?;
        contract.enable_pc30001().map_err(|e| format!("{e:?}"))?;
        let mut request = json!({"protocol":1,"id":"g","method":"save.grace_search",
            "params":{"save_id":"a".repeat(32),"source_sha256":"B".repeat(64),
                "slot_index":0,"target":target,"replace_mask":0}});
        assert!(contract.request_valid(&request));
        for (field, invalid) in [
            ("slot_index", json!(2500)),
            ("target", json!(65536)),
            ("source_sha256", json!("invalid")),
            ("record_hex", json!("00")),
        ] {
            let mut rejected = request.clone();
            rejected["params"][field] = invalid;
            assert!(!contract.request_valid(&rejected));
        }
        request["params"]["replace_mask"] = json!(128);
        assert!(!contract.request_valid(&request));
        for version in [(3, 0, 2), (3, 1, 1)] {
            let ctx = Context {
                version,
                difficulty: 4,
                item_type: 1,
            };
            let result = evaluate(&record, ctx, &tables, target, 0, &AtomicBool::new(false))
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(result["status"], "found");
            assert_eq!(result["moves"][0]["effect"], target);
            assert_eq!(record, before);
            assert!(
                contract.response_valid(&json!({"protocol":1,"id":"g","ok":true,"result":{
                    "job_id":"a".repeat(32),"kind":"save.grace_search","state":"completed",
                    "sequence":1,"cancellable":false,"progress":null,"result":result,"error":null
                }}))
            );
        }
        Ok(())
    }

    #[test]
    fn grace_search_rejects_non_pc3_version_before_reading_save() -> Result<(), String> {
        use nioh3_worker::{ContextSelection, Engine, GameFileVersion};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let data = root.join("data");
        let engine = Engine::load(
            &data,
            &root.join("packages/contracts"),
            None,
            ContextSelection::Production(GameFileVersion(2, 0, 2, 0)),
        )
        .map_err(|e| format!("{e:?}"))?;
        let app = SaveApplication::new(PathBuf::new(), &data, engine.context().clone())
            .map_err(|e| format!("{e:?}"))?;
        let err = app
            .grace_search(
                &json!({
                    "save_id": "a".repeat(32),
                    "source_sha256": "b".repeat(64),
                    "slot_index": 0,
                    "target": 0,
                    "replace_mask": 0
                }),
                &AtomicBool::new(false),
            )
            .err()
            .and_then(|e| e.code);
        assert_eq!(err, Some("GRACE_VERSION"));
        Ok(())
    }
}
