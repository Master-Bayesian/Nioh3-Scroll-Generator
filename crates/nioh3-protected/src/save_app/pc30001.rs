//! PC 3.00.01 inventory and catalog capabilities for the existing save worker.
//! Generation-only calls cannot acquire an older materializer through this variant.
use super::*;
use nioh3_pc30001::{Catalog, Locale, Revision};

pub(super) enum SaveSource {
    Generation {
        context: EngineContext,
        curve: RecommendedLevelCurve,
    },
    Pc30001(Box<Installed>),
}
pub(super) struct Installed {
    pub catalog: Catalog,
    executable: PathBuf,
    identity: Value,
}

impl Installed {
    fn open(executable: PathBuf) -> Result<Self, HostError> {
        let catalog = Catalog::load(&executable, Locale::Chinese).map_err(HostError::rejected)?;
        let resources = nioh3_pc30001::source_digest();
        let mut identity = json!({
            "product_version":nioh3_worker::context::PRODUCT_VERSION,
            "game_profile":"pc-3.00.01-save",
            "resources_digest":resources,
            "algorithm_version":"inventory-pc30001-v1",
            "policy_version":"existing-records-v1",
            "seed_accelerator_abi":null,"seed_accelerator_build_id":null,
        });
        let canonical =
            serde_json::to_vec(&identity).map_err(|e| HostError::rejected(e.to_string()))?;
        identity["context_digest"] = json!(nioh3_save::sha256_hex(&canonical));
        Ok(Self {
            catalog,
            executable,
            identity,
        })
    }

    pub(super) fn check_write(&self) -> Result<(), HostError> {
        nioh3_pc30001::verify_executable(&self.executable).map_err(HostError::rejected)?;
        if !nioh3_runtime::discover_process_ids(nioh3_runtime::GAME_IMAGE_NAME)
            .map_err(|e| HostError::rejected(e.to_string()))?
            .is_empty()
        {
            return Err(HostError::rejected(
                "PC30001_GAME_RUNNING: close Nioh 3 before writing a save",
            ));
        }
        Ok(())
    }
    pub(super) fn gear_patch(
        &self,
        original: &[u8],
        patch: &mut EquipmentPatch,
    ) -> Result<(), HostError> {
        let current = equipment_fields(original).map_err(HostError::from_save)?;
        if patch.hell.is_some_and(|value| value != current.hell)
            || patch
                .hell_skill
                .is_some_and(|value| value != current.hell_skill)
        {
            return Err(HostError::rejected(
                "UNVERIFIED_FOR_PC30001: hell equipment conversion",
            ));
        }
        if !self.catalog.items.contains_key(&current.item_id) {
            return Err(HostError::rejected("Unknown PC 3 equipment record"));
        }
        for effect in &mut patch.effects {
            let Some(&(id, _)) = current.effects.get(effect.index) else {
                return Err(HostError::invalid_request());
            };
            if effect.effect_id == id || effect.effect_id == u32::MAX {
                continue;
            }
            let key = u16::try_from(effect.effect_id).map_err(|_| HostError::invalid_request())?;
            let r = self
                .catalog
                .effects
                .get(&key)
                .filter(|r| r.id != 0 && r.category < 64)
                .ok_or_else(|| {
                    HostError::rejected("Unknown effect or category in this game revision")
                })?;
            effect.group = Some(r.group);
            effect.category = Some(r.category as u8);
        }
        Ok(())
    }
}
impl SaveSource {
    pub(super) fn generation(&self) -> Result<&EngineContext, HostError> {
        match self {
            Self::Generation { context, .. } => Ok(context),
            Self::Pc30001(_) => Err(HostError::rejected("GENERATION_UNVERIFIED: PC 3.00.01")),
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
            Self::Pc30001(data) => data.identity.clone(),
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
                let math = &data.catalog.scrolls;
                let revision = Revision::read(record[15]).map_err(HostError::rejected)?;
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
            "register" | "discover" | "inventory" | "character" | "backups" | "backup_location"
            | "operation" | "operations" | "discard" | "commit" | "data_directory"
            | "live_add_source" => Ok(()),
            "prepare_edit"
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
        let mut header = super::local_header(record)?;
        if self.installed().is_some() {
            let kind = u16::from_le_bytes([record[0], record[1]]);
            let ng = nioh3_save::UserLayout::Pc30001
                .difficulty(kind)
                .ok_or_else(HostError::invalid_request)?;
            header["playthrough"] = json!(ng);
        }
        Ok(header)
    }
    pub(super) fn edit_scroll(
        &self,
        original: &[u8; RECORD_BYTES],
        edit: &Value,
    ) -> Result<[u8; RECORD_BYTES], HostError> {
        let Some(install) = self.installed() else {
            return scroll_record_edit(original, edit);
        };
        let math = &install.catalog.scrolls;
        let requested = header_patch(edit)?;
        if edit["header"] != header_json(&requested) {
            return Err(HostError::invalid_request());
        }
        let raw = i32::from(requested.recommended_level);
        if original[16..18] != requested.recommended_level.to_le_bytes()
            && !(math.min_level..=math.max_level).contains(&raw)
        {
            return Err(HostError::rejected("Unsupported recommended level"));
        }
        edit_existing_scroll(original, edit, &requested)
    }
}

/// Difficulty is a generator input, not a unique key for a stored scroll.
/// Changing the seed, kind, or rarity would need a new generation contract.
fn edit_existing_scroll(
    original: &[u8; RECORD_BYTES],
    edit: &Value,
    requested: &HeaderPatch,
) -> Result<[u8; RECORD_BYTES], HostError> {
    Revision::read(original[15]).map_err(HostError::rejected)?;
    let kind = u16::from_le_bytes([original[0], original[1]]);
    let ng = nioh3_save::UserLayout::Pc30001
        .difficulty(kind)
        .ok_or_else(HostError::invalid_request)?;
    if requested.playthrough != ng
        || requested.seed.to_le_bytes() != original[32..36]
        || requested.rarity != original[48]
        || (requested.level > 200 && requested.level.to_le_bytes() != original[6..8])
    {
        return Err(HostError::rejected(
            "UNVERIFIED_FOR_PC30001: scroll generation fields",
        ));
    }
    let mut normalized = edit.clone();
    normalized["header"]["playthrough"] = json!(nioh3_save::playthrough_of(kind));
    let mut result = scroll_record_edit(original, &normalized)?;
    // Keep independent mirrored fields exactly as read, unless their own
    // primary changed. In particular, never normalize a higher-kind ID.
    for (primary, mirror, size) in [(6, 8, 2), (16, 18, 2), (48, 49, 1)] {
        if original[primary..primary + size] == result[primary..primary + size] {
            result[mirror..mirror + size].copy_from_slice(&original[mirror..mirror + size]);
        }
    }
    if result[..2] != original[..2]
        || result[15] != original[15]
        || result[32..36] != original[32..36]
    {
        return Err(HostError::rejected("Scroll identity changed"));
    }
    Ok(result)
}

impl SaveApplication {
    pub fn from_pc30001(
        state_root: PathBuf,
        data_root: &Path,
        executable: PathBuf,
    ) -> Result<Self, HostError> {
        let installed = Installed::open(executable)?;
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

    fn fixture(kind: u16, revision: u8) -> ([u8; RECORD_BYTES], HeaderPatch) {
        let mut bytes = [0; RECORD_BYTES];
        bytes[..2].copy_from_slice(&kind.to_le_bytes());
        bytes[6] = 180;
        bytes[8] = 130;
        bytes[15] = revision;
        bytes[16] = 170;
        bytes[18] = 166;
        bytes[32..36].copy_from_slice(&0x3000_002au32.to_le_bytes());
        bytes[48] = 4;
        bytes[49] = 3;
        let header = HeaderPatch {
            playthrough: 4,
            level: 180,
            recommended_level: 170,
            seed: 0x3000_002a,
            rarity: 4,
            transfer_count: 0,
        };
        (bytes, header)
    }

    #[test]
    fn fourth_difficulty_preserves_both_kinds_revision_flags_and_unrelated_mirrors() {
        for kind in [0xdd82, 0xd523] {
            for revision in [1, 2] {
                let (bytes, mut header) = fixture(kind, revision);
                header.transfer_count = 3;
                let edit = json!({"header":header_json(&header)});
                let mut expected = bytes;
                expected[0xdc] = 3;
                assert_eq!(
                    edit_existing_scroll(&bytes, &edit, &header).ok(),
                    Some(expected)
                );
                header.level = 200;
                let edit = json!({"header":header_json(&header)});
                expected[6] = 200;
                expected[8] = 200;
                assert_eq!(
                    edit_existing_scroll(&bytes, &edit, &header).ok(),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn unsupported_transitions_cannot_reach_the_header_codec() {
        for field in ["playthrough", "rarity", "seed", "level", "revision"] {
            let (mut bytes, mut header) = fixture(0xd523, 2);
            match field {
                "playthrough" => header.playthrough = 5,
                "rarity" => header.rarity = 5,
                "seed" => header.seed = 42,
                "level" => header.level = 201,
                _ => bytes[15] = 3,
            }
            let edit = json!({"header":header_json(&header)});
            assert!(
                edit_existing_scroll(&bytes, &edit, &header).is_err(),
                "{field}"
            );
        }
    }
}
