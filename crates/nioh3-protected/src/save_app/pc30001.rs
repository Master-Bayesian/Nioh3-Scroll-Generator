//! PC 3.00.01 inventory and catalog capabilities for the existing save worker.
//! The protected install path regenerates the transfer through the search engine.
use super::*;
use nioh3_pc30001::Revision;
use nioh3_worker::{engine::Outcome, ContextSelection, Engine, Request};

pub(super) enum SaveSource {
    Generation {
        context: EngineContext,
        curve: RecommendedLevelCurve,
    },
    Pc30001(Box<Installed>),
}
pub(super) struct Installed {
    pub equipment: &'static crate::pc30001::Equipment,
    pub(super) executable: PathBuf,
    pub engine: Engine,
    pub(super) file_version: GameFileVersion,
}

const UNFINISHED_MASTERPIECE_ID: u32 = 1;
const EYE_FINISHED_FLAG: u32 = 1 << 28;

/// Held-scroll compatibility shapes produced by reviewed native PC 3.00.02
/// paths (see `double-grace-and-lifecycle-audit.md` §3.3). Fresh lottery
/// eligibility remains separate; these shapes must stay readable and round-trip
/// without truncating slot 7 or stripping `ID 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldScrollState {
    Standard,
    CarriedUnfinishedR5,
    LegacySevenSlotR4,
    CarriedUnfinishedSevenSlotR4,
    Rev1EyeDemotedR4,
}

impl HeldScrollState {
    pub(crate) fn classify(record: &[u8; RECORD_BYTES]) -> Self {
        Self::classify_with_finished(
            record,
            crate::pc30001::long(record, 0x18) & EYE_FINISHED_FLAG != 0,
        )
    }

    // Insertion normalizes the flag word. Portable imports retain the source bit separately.
    pub(super) fn classify_with_finished(record: &[u8; RECORD_BYTES], finished: bool) -> Self {
        let revision = record[15];
        let rarity = record[48];
        let mirror_rarity = record[49];
        let slots = record[52..220].as_chunks::<24>().0;
        let has_unfinished = slots.iter().any(|slot| {
            crate::pc30001::word(slot, 0) != 0
                && crate::pc30001::long(slot, 4) == UNFINISHED_MASTERPIECE_ID
        });
        let slot7_occupied = crate::pc30001::word(&slots[6], 0) != 0;
        if rarity == 5 && has_unfinished && !finished {
            Self::CarriedUnfinishedR5
        } else if rarity == 4 && slot7_occupied && has_unfinished && !finished {
            Self::CarriedUnfinishedSevenSlotR4
        } else if rarity == 4 && slot7_occupied {
            Self::LegacySevenSlotR4
        } else if revision == 1 && rarity == 4 && finished && mirror_rarity == 5 {
            Self::Rev1EyeDemotedR4
        } else {
            Self::Standard
        }
    }

    fn annotate(self, result: &mut Value) {
        if self.is_history_dependent() && result["matched"] == false {
            result["history_dependent"] = json!(true);
            result["context_note"] = json!("prior_scroll_history_unknown");
        }
    }

    pub(crate) const fn is_history_dependent(self) -> bool {
        !matches!(self, Self::Standard)
    }
}

/// Target grade computed by native Eye (`0x25007A4..BD`):
/// `min(old + 1, 4 + (revision > 1))`.
/// Rev 1 R5 demotes back to R4 on a confirmed Eye completion; Rev 2 preserves R5.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const fn eye_target_grade(old_grade: u8, revision: u8) -> u8 {
    let next = old_grade.saturating_add(1);
    let cap = 4 + (revision > 1) as u8;
    if next < cap {
        next
    } else {
        cap
    }
}

fn save_version_matches(selected: GameFileVersion, installed: GameFileVersion) -> bool {
    // The original selector remains valid across reviewed builds with this save layout.
    matches!(
        (selected, installed),
        (
            GameFileVersion(3, 0, 1, 0),
            GameFileVersion(3, 0, 1 | 2, 0) | GameFileVersion(3, 1, 1, 0)
        ) | (GameFileVersion(3, 0, 2, 0), GameFileVersion(3, 0, 2, 0))
            | (GameFileVersion(3, 1, 1, 0), GameFileVersion(3, 1, 1, 0))
    )
}

impl Installed {
    fn open(
        executable: PathBuf,
        version: GameFileVersion,
        data: &Path,
        contracts: &Path,
        accelerator: Option<PathBuf>,
    ) -> Result<Self, HostError> {
        nioh3_pc30001::verify_executable(&executable).map_err(HostError::rejected)?;
        let path = executable.to_str().ok_or_else(HostError::invalid_request)?;
        let installed = nioh3_runtime::file_version(path).map_err(HostError::from_runtime)?;
        let (a, b, c, d) = installed.tuple();
        if !save_version_matches(version, GameFileVersion(a, b, c, d)) {
            return Err(HostError::rejected(format!(
                "PC 3 save requires the matching installed build: selected {}, found {}",
                version.dotted(),
                installed.display(),
            )));
        }
        let equipment = crate::pc30001::installed()?;
        let mut engine = Engine::load(
            data,
            contracts,
            accelerator,
            ContextSelection::Production(version),
        )
        .map_err(|e| HostError::rejected(e.message))?;
        engine.dispatch(Request::Handshake {
            id: "protected".into(),
        });
        Ok(Self {
            executable,
            equipment,
            engine,
            file_version: GameFileVersion(a, b, c, d),
        })
    }

    pub(super) fn check_write(&self) -> Result<(), HostError> {
        nioh3_pc30001::verify_executable(&self.executable).map_err(HostError::rejected)?;
        Ok(())
    }
    pub(super) fn gear_patch(
        &self,
        original: &[u8],
        patch: &mut EquipmentPatch,
    ) -> Result<(), HostError> {
        self.equipment.patch(original, patch)
    }
    fn preview_result(&mut self, candidate: &Value) -> Result<Value, HostError> {
        let reply = self.engine.dispatch(Request::InstalledPreview {
            id: "verify".into(),
            params: candidate.clone(),
        });
        match reply {
            Outcome::Reply(frame) if frame["ok"] == true => Ok(frame["result"].clone()),
            Outcome::Reply(frame) => Err(HostError::rejected(format!(
                "PC3 preview failed: {}",
                frame["error"]
            ))),
            Outcome::Stop(_) => Err(HostError::rejected("Preview stopped")),
        }
    }

    pub(super) fn preview(&mut self, candidate: &Value) -> Result<Value, HostError> {
        Ok(self.preview_result(candidate)?["transfer"].take())
    }

    pub(super) fn auxiliary_preview(
        &mut self,
        seed: u32,
        playthrough: u8,
    ) -> Result<Value, HostError> {
        let result = self.preview_result(&json!({
            "seed":seed, "playthrough":playthrough, "rarity":4, "level":200, "revision":2,
            "calamity_extra":playthrough == 5 && seed & 0x2000_0000 != 0,
        }))?;
        let candidate = &result["candidate"];
        let auxiliary = &candidate["auxiliary"];
        let value = json!({
            "terrain": auxiliary["terrain"],
            "enemy_groups": auxiliary["enemy_groups"],
            "special_rules": auxiliary["special_rules"],
            "initial_challenge_capacity": candidate["initial_challenge_capacity"],
        });
        Ok(json!({"auxiliary_json": python_json(&value)}))
    }

    pub(super) fn install(
        &mut self,
        inventory: &SaveInventory,
        candidate: &Value,
        recommended: u16,
        count: u32,
    ) -> Result<([u8; RECORD_BYTES], Value), HostError> {
        if candidate["context_digest"].as_str() != Some(self.engine.context().digest()) {
            return Err(HostError::rejected("Candidate context mismatch"));
        }
        let math = &self.equipment.r.scroll_math;
        if !(math.min_level..=math.max_level).contains(&i32::from(recommended)) {
            return Err(HostError::rejected("Unsupported recommended level"));
        }
        if candidate["revision"]
            .as_u64()
            .is_none_or(|n| !matches!(n, 1 | 2))
            || candidate["level"]
                .as_u64()
                .is_none_or(|n| !(1..=200).contains(&n))
        {
            return Err(HostError::invalid_request());
        }
        if let Some(extra) = candidate.get("calamity_extra") {
            let expected =
                candidate["playthrough"] == 5 && param_u64(candidate, "seed")? & 0x2000_0000 != 0;
            if extra.as_bool() != Some(expected) {
                return Err(HostError::rejected(
                    "PC3 candidate mismatch: calamity_extra",
                ));
            }
        }
        let replay = self.preview(candidate)?;
        for key in [
            "candidate_id",
            "seed",
            "record_type",
            "revision",
            "rarity",
            "level",
            "playthrough",
            "record_stage",
            "record_hex",
            "installation_record_hex",
            "effects",
            "stage_one_effects",
            "mode_mask",
            "installable",
        ] {
            if replay.get(key).is_none() || candidate.get(key) != replay.get(key) {
                return Err(HostError::rejected(format!(
                    "PC3 candidate mismatch: {key}"
                )));
            }
        }
        let ng = param_u64(&replay, "playthrough")? as u8;
        let template = inventory
            .template_record_for_playthrough(ng)
            .map_err(HostError::from_save)?;
        if nioh3_save::inventory::account_id_from_record(&template) != inventory.account_id {
            return Err(HostError::rejected("Template account mismatch"));
        }
        let record = self.materialize(
            template.into_bytes(),
            &replay,
            recommended,
            count,
            inventory.next_generation_serial(),
        )?;
        let source = json!({"record_stage":"final_record","installation_record_hex":hex(&record)});
        install_record_from(candidate, &source, recommended, count)
    }

    pub(super) fn materialize_for_live(
        &mut self,
        inventory: &SaveInventory,
        candidate: &Value,
        recommended: u16,
        count: u32,
    ) -> Result<Value, HostError> {
        // The single-add broker sends zero when no level was selected. Reuse
        // the matching template's level and apply the same bounds as an install.
        let recommended = if recommended == 0 {
            let ng = u8::try_from(param_u64(candidate, "playthrough")?)
                .map_err(|_| HostError::invalid_request())?;
            inventory
                .template_record_for_playthrough(ng)
                .map_err(HostError::from_save)?
                .recommended_level()
        } else {
            recommended
        };
        let (installation, _) = self.install(inventory, candidate, recommended, count)?;
        let mut finalized = installation;
        if installation[48] == 4 {
            Self::write_effects(&mut finalized, &candidate["effects"])?;
        }
        let mut exported = export_candidate(
            self.engine.context().digest(),
            param_u64(candidate, "level")?,
            param_u64(candidate, "seed")? as u32,
            Some(param_u64(candidate, "playthrough")? as u8),
            installation[48],
            STAGE_FINAL_RECORD,
            &finalized,
            Some(&installation),
            &transferred_effects(candidate)?,
        );
        for key in [
            "revision",
            "record_type",
            "mode_mask",
            "installable",
            "stage_one_effects",
        ] {
            exported[key] = candidate[key].clone();
        }
        Ok(exported)
    }

    /// Replay an existing scroll against the fresh PC3 generator.
    /// Note: Grace selection (`0x2506370`) depends on the active preferred-Grace
    /// context (`0xB11A`) for the same seed (e.g., seed `16867` yields `0x09DD`
    /// without preference vs `0x1D82` with preference `0xEB61` and `0xB11A=150`).
    /// Compatible held states (`CarriedUnfinishedR5`, `LegacySevenSlotR4`,
    /// `CarriedUnfinishedSevenSlotR4`, `Rev1EyeDemotedR4`) are preserved and
    /// flagged as history-dependent rather than silently rewritten.
    pub(super) fn audit_replay(
        &mut self,
        entry: &ScrollInventoryEntry,
        observed: &Value,
    ) -> Result<Vec<Value>, String> {
        let record = entry.record_bytes();
        let held_state = HeldScrollState::classify(record);
        let playthrough = entry.playthrough().ok_or("Unknown scroll type")?;
        let seed = entry.seed();
        let params = json!({
            "record_type":entry.record_type(), "revision":record[15], "rarity":entry.rarity(),
            "level":entry.record().level(), "seed":seed, "playthrough":playthrough,
            "calamity_extra": playthrough == 5 && seed & 0x2000_0000 != 0,
        });
        let preview = self.preview_result(&params).map_err(|e| e.message)?;
        let transfer = &preview["transfer"];
        // A normalized seed, level or revision is not evidence for the saved input.
        for key in [
            "record_type",
            "revision",
            "rarity",
            "level",
            "seed",
            "playthrough",
        ] {
            if params[key] != transfer[key] {
                return Err(format!("Stored {key} changed during replay"));
            }
        }
        let phase = |name: &str, effects: &Value| -> Result<Value, String> {
            let mut expected = *record;
            Self::write_effects(&mut expected, effects).map_err(|e| e.message)?;
            let bytes = ScrollRecordBytes::from_slice(&expected).map_err(|e| format!("{e:?}"))?;
            let mut result =
                audit_phase_result(name, observed, &audit_projection(&bytes, playthrough)?);
            held_state.annotate(&mut result);
            Ok(result)
        };
        let mut phases = Vec::new();
        if entry.rarity() == 4 {
            phases.push(phase("stage_one", &transfer["stage_one_effects"])?);
        }
        // Do not accept projected effects on a fresh original. For records
        // with the completed reveal bit, compare both the unchanged and the
        // reveal-enabled paths. This remains advisory evidence only.
        let first = preview["candidate"]["first_clear"]
            .get("effects")
            .filter(|_| record[0x1b] & 8 != 0 && matches!(entry.rarity(), 3 | 5));
        if let Some(revealed) = first {
            phases.push(phase("stage_one", &transfer["effects"])?);
            phases.push(phase("final", revealed)?);
        } else {
            phases.push(phase(
                if entry.rarity() == 3 { "R3" } else { "final" },
                &transfer["effects"],
            )?);
        }
        Ok(phases)
    }

    fn materialize(
        &self,
        mut record: [u8; RECORD_BYTES],
        replay: &Value,
        recommended: u16,
        count: u32,
        serial: u32,
    ) -> Result<[u8; RECORD_BYTES], HostError> {
        let seed = param_u64(replay, "seed")? as u32;
        let g = param_u64(replay, "rarity")? as u8;
        let level = param_u64(replay, "level")? as u16;
        let revision = param_u64(replay, "revision")? as u8;
        let rev = Revision::read(revision).map_err(HostError::rejected)?;
        if param_u64(replay, "record_type")? != u64::from(crate::pc30001::word(&record, 0))
            || !(1..=200).contains(&level)
            || !(3..=5).contains(&g)
        {
            return Err(HostError::invalid_request());
        }
        Revision::read(record[15]).map_err(HostError::rejected)?;
        for (at, v) in [
            (6, level),
            (8, level),
            (12, 0),
            (16, recommended),
            (18, recommended),
        ] {
            record[at..at + 2].copy_from_slice(&v.to_le_bytes())
        }
        for (at, v) in [(32, seed), (40, serial), (220, count)] {
            record[at..at + 4].copy_from_slice(&v.to_le_bytes())
        }
        record[15] = revision;
        record[27] &= !0x20;
        record[48..52].copy_from_slice(&[
            g,
            g,
            0,
            self.equipment.r.scroll_math.attempts(rev, seed),
        ]);
        let effects = &replay[if g == 4 {
            "stage_one_effects"
        } else {
            "effects"
        }];
        Self::write_effects(&mut record, effects)?;
        Ok(record)
    }

    pub(super) fn write_effects(
        record: &mut [u8; RECORD_BYTES],
        effects: &Value,
    ) -> Result<(), HostError> {
        let effects = effects
            .as_array()
            .filter(|a| (1..=7).contains(&a.len()))
            .ok_or_else(HostError::invalid_request)?;
        for (i, s) in record[52..220]
            .as_chunks_mut::<24>()
            .0
            .iter_mut()
            .enumerate()
        {
            s.fill(0);
            s[4..8].fill(255);
            if let Some(effect) = effects.get(i) {
                if param_u64(effect, "slot")? != i as u64 + 1 {
                    return Err(HostError::invalid_request());
                }
                for (chunk, k) in s.as_chunks_mut::<4>().0.iter_mut().zip([
                    "prefix",
                    "effect_id",
                    "value",
                    "metadata",
                    "tail_0",
                    "tail_1",
                ]) {
                    let v = effect[k]
                        .as_i64()
                        .filter(|n| {
                            (if k == "value" { i64::from(i32::MIN) } else { 0 }
                                ..=i64::from(u32::MAX))
                                .contains(n)
                        })
                        .ok_or_else(HostError::invalid_request)? as u32;
                    chunk.copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        Ok(())
    }
}
impl SaveSource {
    pub(super) fn generation(&self) -> Result<&EngineContext, HostError> {
        match self {
            Self::Generation { context, .. } => Ok(context),
            Self::Pc30001(data) => Ok(data.engine.context()),
        }
    }
    pub(super) fn installed(&self) -> Option<&Installed> {
        match self {
            Self::Generation { .. } => None,
            Self::Pc30001(data) => Some(data),
        }
    }
    pub(super) fn handshake(&self) -> Value {
        match self {
            Self::Generation { context, .. } => crate::app::protected_context_payload(context),
            Self::Pc30001(data) => {
                let context = data.engine.context();
                let mut value = crate::app::protected_context_payload(context);
                if let EngineContext::Production(production) = context {
                    value["game_file_version"] = json!(production.game_file_version.dotted());
                }
                value
            }
        }
    }
    pub(super) fn derived(
        &self,
        record: &[u8],
        seed: u32,
        level: i32,
    ) -> Result<(i32, i32, i32), HostError> {
        match self {
            Self::Generation { curve, .. } => {
                let canonical = curve.canonical_internal_level(level);
                Ok((
                    canonical,
                    curve.displayed_level(canonical),
                    generate_challenge_attempt_count(seed),
                ))
            }
            Self::Pc30001(data) => {
                let math = &data.equipment.r.scroll_math;
                let revision =
                    Revision::read(*record.get(15).ok_or_else(HostError::invalid_request)?)
                        .map_err(HostError::rejected)?;
                let canonical = level.clamp(math.min_level, math.max_level);
                Ok((
                    canonical,
                    math.displayed(canonical),
                    i32::from(math.attempts(revision, seed)),
                ))
            }
        }
    }
    pub(super) fn authorize_operation(&self, op: &str) -> Result<(), HostError> {
        let Some(_) = self.installed() else {
            return Ok(());
        };
        match op {
            "register"
            | "discover"
            | "inventory"
            | "character"
            | "grace_search"
            | "soul_core_search"
            | "skill_capacity"
            | "backups"
            | "backup_location"
            | "operation"
            | "operations"
            | "discard"
            | "commit"
            | "data_directory"
            | "live_add_source"
            | "count_edit_source"
            | "materialize_live_many"
            | "auxiliary_preview"
            | "audit_scrolls" => Ok(()),
            "equipment_rules"
            | "equipment_selection"
            | "equipment_definitions"
            | "effect_values"
            | "equipment_affix_search"
            | "equipment_seeds"
            | "equipment_grace_seeds"
            | "scroll_completion_predict"
            | "scroll_completion_plan"
            | "prepare_install"
            | "prepare_install_many"
            | "template"
            | "prepare_edit"
            | "loadout_index"
            | "loadout_detail"
            | "loadout_review"
            | "prepare_loadout_items"
            | "prepare_loadout_preset"
            | "prepare_loadout_equip"
            | "equipment_collection"
            | "equipment_batch_review"
            | "prepare_equipment_batch"
            | "equipment_unlock_preview"
            | "prepare_equipment_unlock_all"
            | "shura_jade_snapshot"
            | "shura_jade_prepare"
            | "prepare_character_edit"
            | "prepare_resign"
            | "prepare_restore"
            | "prepare_delete"
            | "recycle_backups" => Ok(()),
            _ => Err(HostError::rejected(
                "UNVERIFIED_FOR_PC30001: operation is unavailable in this version",
            )),
        }
    }
    pub(super) fn layout_gate(
        &self,
        layout: nioh3_save::UserLayout,
        write: bool,
    ) -> Result<(), HostError> {
        match (self, layout, write) {
            (Self::Generation { .. }, nioh3_save::UserLayout::Pc30001, _) => Err(
                HostError::rejected("PC 3 save requires the matching installed build"),
            ),
            (Self::Pc30001(_), nioh3_save::UserLayout::Legacy, true) => Err(HostError::rejected(
                "PC30001_SAVE_REQUIRED: Save this character in PC 3.00.01 before editing",
            )),
            _ => Ok(()),
        }
    }
    pub(super) fn local_header(&self, record: &[u8; RECORD_BYTES]) -> Result<Value, HostError> {
        let _held_state = HeldScrollState::classify(record);
        super::local_header(record)
    }
    pub(super) fn edit_scroll(
        &self,
        original: &[u8; RECORD_BYTES],
        edit: &Value,
    ) -> Result<[u8; RECORD_BYTES], HostError> {
        let Some(install) = self.installed() else {
            return scroll_record_edit(original, edit);
        };
        pc30001_edit_scroll(install.equipment, original, edit)
    }
}

pub(crate) fn pc30001_edit_scroll(
    equipment: &crate::pc30001::Equipment,
    original: &[u8; RECORD_BYTES],
    edit: &Value,
) -> Result<[u8; RECORD_BYTES], HostError> {
    let math = &equipment.r.scroll_math;
    // The installed contract accepts both signed values and raw u32 words.
    let mut normalized = edit.clone();
    if let Some(effects) = normalized.get_mut("effects") {
        for effect in effects
            .as_array_mut()
            .ok_or_else(HostError::invalid_request)?
        {
            if let Some(value) = effect.get_mut("value") {
                let raw = value
                    .as_i64()
                    .filter(|n| (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(n))
                    .ok_or_else(HostError::invalid_request)?;
                *value = json!(raw as u32);
            }
        }
    }
    let edit = &normalized;
    let mut result = edit_existing_scroll(original, edit, math.min_level..=math.max_level)?;
    for patch in effect_patches(edit)? {
        let offset = 52 + 24 * patch.slot_index;
        // Untouched slots keep their authentic game-stored bytes verbatim:
        // real PC 3.00.01 saves carry prefix 0x0000 or legacy non-table
        // prefixes on genuine locked/Grace/growth slots.
        if result[offset..offset + 24] == original[offset..offset + 24] {
            continue;
        }
        let id = crate::pc30001::long(&result, offset + 4);
        if id != u32::MAX {
            let key = u16::try_from(id).map_err(|_| HostError::invalid_request())?;
            let x = equipment.r.effect(key).map_err(HostError::rejected)?;
            if key == 0 {
                return Err(HostError::rejected("Unknown or inconsistent scroll effect"));
            }
            let orig_id = crate::pc30001::long(original, offset + 4);
            let orig_prefix = crate::pc30001::word(original, offset);
            let new_prefix = crate::pc30001::word(&result, offset);
            let expected_prefix = crate::pc30001::word(x, 2);
            if new_prefix != expected_prefix {
                if id == orig_id && new_prefix == orig_prefix {
                    // Caller kept the original effect ID and its game-stored
                    // prefix intact while editing value or metadata.
                } else if id != orig_id && orig_id != u32::MAX && new_prefix == orig_prefix {
                    // Caller switched effect_id without an identity-table
                    // prefix (e.g., a PC 3.00.01-only effect absent from v2.02
                    // static tables): canonicalize to the installed prefix.
                    result[offset..offset + 2].copy_from_slice(&expected_prefix.to_le_bytes());
                } else if orig_id == u32::MAX && new_prefix == 0 {
                    // Filling an empty slot whose prefix defaulted to 0 when
                    // the effect is absent from static v2.02 editorIdentities.
                    result[offset..offset + 2].copy_from_slice(&expected_prefix.to_le_bytes());
                } else {
                    return Err(HostError::rejected("Unknown or inconsistent scroll effect"));
                }
            }
        }
    }
    Ok(result)
}

fn edit_existing_scroll(
    original: &[u8; RECORD_BYTES],
    edit: &Value,
    recommended: std::ops::RangeInclusive<i32>,
) -> Result<[u8; RECORD_BYTES], HostError> {
    Revision::read(original[15]).map_err(HostError::rejected)?;
    // Preserve held state (ID 1 unfinished entries, 7-slot R4 without DLC2,
    // rev1 Eye-demoted R4) without stripping slot 7 or placeholder ID 1.
    let _held_state = HeldScrollState::classify(original);
    let requested = header_patch(edit)?;
    if edit["header"] != header_json(&requested)
        || !(1..=5).contains(&requested.playthrough)
        || !(3..=5).contains(&requested.rarity)
        || (requested.level > 200 && requested.level.to_le_bytes() != original[6..8])
        || (requested.playthrough != 5 && requested.seed & 0x3000_0000 != 0)
    {
        return Err(HostError::invalid_request());
    }
    if original[16..18] != requested.recommended_level.to_le_bytes()
        && !recommended.contains(&i32::from(requested.recommended_level))
    {
        return Err(HostError::rejected("Unsupported recommended level"));
    }
    let mut result = scroll_record_edit(original, edit)?;
    // Each mirror is independent until its own primary is changed.
    for (primary, mirror, size) in [(6, 8, 2), (16, 18, 2), (48, 49, 1)] {
        if original[primary..primary + size] == result[primary..primary + size] {
            result[mirror..mirror + size].copy_from_slice(&original[mirror..mirror + size]);
        }
    }
    result[15] = original[15];
    Ok(result)
}

impl SaveApplication {
    pub fn from_pc30001(
        state_root: PathBuf,
        data_root: &Path,
        executable: PathBuf,
    ) -> Result<Self, HostError> {
        Self::from_pc30001_with_contract(
            state_root,
            data_root,
            executable,
            GameFileVersion(3, 0, 1, 0),
            &data_root.join("../packages/contracts"),
            None,
        )
    }
    pub fn from_pc30001_with_contract(
        state_root: PathBuf,
        data_root: &Path,
        executable: PathBuf,
        version: GameFileVersion,
        contracts: &Path,
        accelerator: Option<PathBuf>,
    ) -> Result<Self, HostError> {
        let installed = Installed::open(executable, version, data_root, contracts, accelerator)?;
        Ok(Self::with_source(
            state_root,
            data_root,
            SaveSource::Pc30001(Box::new(installed)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed_version(exe: &std::ffi::OsStr) -> Result<GameFileVersion, String> {
        let path = exe
            .to_str()
            .ok_or_else(|| "non-UTF-8 executable path".to_owned())?;
        let (a, b, c, d) = nioh3_runtime::file_version(path)
            .map_err(|e| e.to_string())?
            .tuple();
        Ok(GameFileVersion(a, b, c, d))
    }

    #[test]
    fn clear_keeps_high_bits_through_both_hosts() -> Result<(), String> {
        let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
            return Ok(());
        };
        let version = installed_version(&exe)?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let install = Installed::open(
            exe.into(),
            version,
            &root.join("data"),
            &root.join("packages/contracts"),
            None,
        )
        .map_err(|e| e.to_string())?;
        for high in (0u8..=248).step_by(8) {
            let mut raw = [0u8; 240];
            raw[..2].copy_from_slice(&0x8d5bu16.to_le_bytes());
            raw[6] = 200;
            raw[8] = 200;
            raw[48] = 5;
            raw[56..60].copy_from_slice(&0xEDDEu32.to_le_bytes());
            raw[65] = 0x93;
            raw[66] = high | 7;
            raw[67] = 0xA5;
            raw[76] = 0x5A;
            let request = json!({"effects":[{"index":0,"effect_id":u32::MAX,"value":0}]});
            let mut patch: EquipmentPatch =
                serde_json::from_value(request.clone()).map_err(|e| e.to_string())?;
            install
                .gear_patch(&raw, &mut patch)
                .map_err(|e| e.to_string())?;
            let save =
                nioh3_save::character::patch_equipment(&raw, &patch).map_err(|e| e.to_string())?;
            let live = crate::runtime_app::pc3_live_equipment_patch(
                &raw,
                serde_json::from_value(request).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            assert_eq!(save, live);
            assert_eq!(save[65], raw[65]);
            assert_eq!(save[66], high);
            assert_eq!(&save[67..], &raw[67..]);
            assert_eq!(&save[..52], &raw[..52]);
        }
        Ok(())
    }

    #[test]
    fn set_move_has_identical_save_and_live_bytes() -> Result<(), String> {
        let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
            return Ok(());
        };
        let version = installed_version(&exe)?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pc = Installed::open(
            exe.into(),
            version,
            &root.join("data"),
            &root.join("packages/contracts"),
            None,
        )
        .map_err(|e| e.to_string())?;
        let apply = |raw: &[u8], request: Value| -> Result<Vec<u8>, String> {
            let mut patch: EquipmentPatch =
                serde_json::from_value(request).map_err(|e| e.to_string())?;
            let live = crate::runtime_app::pc3_live_equipment_patch(raw, patch.clone())
                .map_err(|e| e.to_string())?;
            pc.gear_patch(raw, &mut patch).map_err(|e| e.to_string())?;
            let save = patch_equipment(raw, &patch).map_err(|e| e.to_string())?;
            assert_eq!(save, live);
            Ok(save)
        };
        for k in 0..6 {
            let mut raw = [0u8; 240];
            raw[..2].copy_from_slice(&64913u16.to_le_bytes());
            raw[6] = 200;
            raw[8] = 200;
            raw[48] = 4;
            for slot in raw[52..220].as_chunks_mut::<24>().0 {
                slot[4..8].fill(0xff);
            }
            let b = 52 + 24 * k;
            raw[b + 4..b + 8].copy_from_slice(&0xf6b6u32.to_le_bytes());
            raw[b + 13] = 0xc0;
            raw[b + 14] = 9;
            let moved = apply(
                &raw,
                json!({"rarity":5,"effects":[
                {"index":k,"effect_id":0x629d,"value":0,"roll":95,"star":true},
                {"index":k+1,"effect_id":0xf6b6,"value":0,"roll":0,"star":false}]}),
            )?;
            assert_eq!(moved[b + 13] & 0xc0, 0x80);
            assert_eq!(moved[b + 14] & 15, 12);
            assert_eq!(moved[b + 37] & 64, 64);
            assert_eq!(moved[b + 38] & 7, 1);
            for (at, id, roll) in [(b, 0x629d, 95), (b + 24, 0xf6b6, 0)] {
                let norm = pc.equipment.r.normalize_slot(id, roll, 210, false, false)?;
                assert_eq!(crate::pc30001::word(&moved, at), norm.group);
                assert_eq!(moved[at + 13] & 63, norm.category);
            }
            for i in 0..240 {
                if i != 48
                    && ![b, b + 24]
                        .iter()
                        .any(|&at| (at..at + 2).contains(&i) || (at + 4..at + 15).contains(&i))
                {
                    assert_eq!(moved[i], raw[i]);
                }
            }
            if k == 4 {
                let mut plain = super::installed_tests::fixture();
                plain[0x270306..0x270306 + 240].copy_from_slice(&moved);
                nioh3_save::patch_user_checksum(&mut plain).map_err(|e| e.to_string())?;
                let bytes = nioh3_save::encrypt_container(&plain).map_err(|e| e.to_string())?;
                let reopened = DecryptedSave::from_container(&bytes).map_err(|e| e.to_string())?;
                assert_eq!(&reopened.as_bytes()[0x270306..0x270306 + 240], &moved);
            }
            let audit = pc.equipment.audit(&moved, false);
            let unlocked = audit["unlocked_slots"].as_array().ok_or("unlocked")?;
            assert!(unlocked.contains(&json!(k)) && !unlocked.contains(&json!(k + 1)));
            let reverse = apply(
                &moved,
                json!({"rarity":4,"effects":[{"index":k,"effect_id":0xf6b6,"value":0,"star":false},{"index":k+1,"effect_id":u32::MAX,"value":0}]}),
            )?;
            assert_eq!(reverse[b + 13] & 0xc0, 0xc0);
            assert_eq!(reverse[b + 14] & 7, 1);
            assert_eq!(reverse[b + 37] & 64, 0);
            assert_eq!(reverse[b + 38] & 7, 0);
            assert_eq!(crate::pc30001::word(&reverse, b + 24), 0);
        }
        Ok(())
    }

    #[test]
    fn only_held_mismatches_receive_context() {
        use HeldScrollState::*;
        for state in [
            Standard,
            CarriedUnfinishedR5,
            LegacySevenSlotR4,
            CarriedUnfinishedSevenSlotR4,
            Rev1EyeDemotedR4,
        ] {
            for matched in [json!(true), json!(false), Value::Null] {
                let mut phase = json!({"matched":matched});
                state.annotate(&mut phase);
                let annotated = state != Standard && matched == false;
                assert_eq!(phase.get("history_dependent").is_some(), annotated);
                assert_eq!(phase.get("context_note").is_some(), annotated);
            }
        }
    }

    #[test]
    fn save_selector_admits_only_reviewed_installed_builds() {
        let v1 = GameFileVersion(3, 0, 1, 0);
        let v2 = GameFileVersion(3, 0, 2, 0);
        let v3 = GameFileVersion(3, 1, 1, 0);
        let unsupported = GameFileVersion(3, 0, 3, 0);
        for (selected, installed) in [(v1, v1), (v1, v2), (v1, v3), (v2, v2), (v3, v3)] {
            assert!(save_version_matches(selected, installed));
        }
        for (selected, installed) in [
            (v1, unsupported),
            (v2, unsupported),
            (v3, unsupported),
            (v2, v1),
            (v2, v3),
            (v3, v1),
            (v3, v2),
        ] {
            assert!(!save_version_matches(selected, installed));
        }
    }

    fn fixture(kind: u16, revision: u8) -> ([u8; RECORD_BYTES], HeaderPatch) {
        let mut bytes = [0; RECORD_BYTES];
        bytes[..2].copy_from_slice(&kind.to_le_bytes());
        bytes[6] = 180;
        bytes[8] = 130;
        bytes[15] = revision;
        bytes[16] = 170;
        bytes[18] = 166;
        let seed: u32 = if kind == 0xd523 { 0x3000_002a } else { 42 };
        bytes[32..36].copy_from_slice(&seed.to_le_bytes());
        bytes[48] = 4;
        bytes[49] = 3;
        let header = HeaderPatch {
            playthrough: if kind == 0xd523 { 5 } else { 4 },
            level: 180,
            recommended_level: 170,
            seed,
            rarity: 4,
            transfer_count: 0,
        };
        (bytes, header)
    }

    #[test]
    fn edit_preserves_both_kinds_revision_flags_and_unrelated_mirrors() {
        for kind in [0xdd82, 0xd523] {
            for revision in [1, 2] {
                let (bytes, mut header) = fixture(kind, revision);
                header.transfer_count = 3;
                let edit = json!({"header":header_json(&header)});
                let mut expected = bytes;
                expected[0xdc] = 3;
                assert_eq!(
                    edit_existing_scroll(&bytes, &edit, 0..=200).ok(),
                    Some(expected)
                );
                header.level = 200;
                let edit = json!({"header":header_json(&header)});
                expected[6] = 200;
                expected[8] = 200;
                assert_eq!(
                    edit_existing_scroll(&bytes, &edit, 0..=200).ok(),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn change_kind_rarity_seed_and_level_in_both_directions() -> Result<(), HostError> {
        for (from, to, ng, seed) in [
            (0xdd82, 0xd523_u16, 5, 0x3000_002b),
            (0xd523, 0xdd82, 4, 43),
        ] {
            let (bytes, mut header) = fixture(from, 1);
            header.playthrough = ng;
            header.rarity = 5;
            header.level = 200;
            header.seed = seed;
            let edit = json!({"header":header_json(&header)});
            let result = edit_existing_scroll(&bytes, &edit, 0..=200)?;
            assert_eq!(result[..2], to.to_le_bytes());
            assert_eq!(result[15], 1);
            assert_eq!(result[48..50], [5, 5]);
            assert_eq!(result[6..10], [200, 0, 200, 0]);
            assert_eq!(result[32..36], seed.to_le_bytes());
        }
        Ok(())
    }

    #[test]
    fn unsupported_transitions_cannot_reach_the_header_codec() {
        for field in [
            "playthrough",
            "rarity",
            "seed",
            "level",
            "revision",
            "recommended",
        ] {
            let (mut bytes, mut header) = fixture(0xd523, 2);
            match field {
                "playthrough" => header.playthrough = 6,
                "rarity" => header.rarity = 2,
                "seed" => header.playthrough = 4,
                "recommended" => header.recommended_level = 201,
                "level" => header.level = 201,
                _ => bytes[15] = 3,
            }
            let edit = json!({"header":header_json(&header)});
            assert!(
                edit_existing_scroll(&bytes, &edit, 0..=200).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn held_scroll_compatibility_preserves_unfinished_and_seven_slot_shapes(
    ) -> Result<(), HostError> {
        // Eye target grade matches native 0x25007A4..BD: min(old + 1, 4 + (rev > 1)).
        assert_eq!(eye_target_grade(4, 1), 4);
        assert_eq!(eye_target_grade(5, 1), 4);
        assert_eq!(eye_target_grade(4, 2), 5);
        assert_eq!(eye_target_grade(5, 2), 5);

        // R5 + ID 1 with bit 28 clear is classified as CarriedUnfinishedR5 and
        // preserves ID 1 across unrelated header edits.
        let (mut r5_unfinished, mut header) = fixture(0xd523, 2);
        r5_unfinished[48] = 5;
        r5_unfinished[49] = 5;
        header.rarity = 5;
        for slot in r5_unfinished[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }
        r5_unfinished[52] = 1;
        r5_unfinished[52 + 4..52 + 8].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(
            HeldScrollState::classify(&r5_unfinished),
            HeldScrollState::CarriedUnfinishedR5
        );
        header.transfer_count = 1;
        let edited = edit_existing_scroll(
            &r5_unfinished,
            &json!({"header": header_json(&header)}),
            0..=200,
        )?;
        assert_eq!(crate::pc30001::long(&edited, 52 + 4), 1);
        assert_eq!(edited[0xdc], 1);

        // With bit 28 set, R5 + ID 1 is no longer unfinished-pending.
        let mut r5_finished = r5_unfinished;
        r5_finished[0x18..0x1C].copy_from_slice(&(1u32 << 28).to_le_bytes());
        assert_eq!(
            HeldScrollState::classify(&r5_finished),
            HeldScrollState::Standard
        );

        // No-DLC2 7-slot R4 scroll round-trips all 7 slots unchanged.
        let (mut r4_seven, mut r4_header) = fixture(0xd523, 2);
        for (idx, slot) in r4_seven[52..220]
            .as_chunks_mut::<24>()
            .0
            .iter_mut()
            .enumerate()
        {
            slot[0] = 1;
            slot[4..8].copy_from_slice(&(0x1000u32 + idx as u32).to_le_bytes());
        }
        assert_eq!(
            HeldScrollState::classify(&r4_seven),
            HeldScrollState::LegacySevenSlotR4
        );
        r4_header.transfer_count = 2;
        let edited_r4 = edit_existing_scroll(
            &r4_seven,
            &json!({"header": header_json(&r4_header)}),
            0..=200,
        )?;
        assert_eq!(&edited_r4[52..220], &r4_seven[52..220]);

        // 7-slot R4 carrying ID 1 with bit 28 clear.
        r4_seven[52 + 6 * 24 + 4..52 + 6 * 24 + 8].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(
            HeldScrollState::classify(&r4_seven),
            HeldScrollState::CarriedUnfinishedSevenSlotR4
        );

        // Rev 1 R5 demoted back to R4 after Eye (bit 28 set, mirror rarity 5).
        let (mut demoted, _) = fixture(0xd523, 1);
        for slot in demoted[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }
        demoted[48] = 4;
        demoted[49] = 5;
        demoted[0x18..0x1C].copy_from_slice(&(1u32 << 28).to_le_bytes());
        assert_eq!(
            HeldScrollState::classify(&demoted),
            HeldScrollState::Rev1EyeDemotedR4
        );
        Ok(())
    }
}

#[cfg(test)]
mod installed_tests;

#[cfg(test)]
pub(super) fn loadout_fixture() -> Vec<u8> {
    installed_tests::fixture()
}
