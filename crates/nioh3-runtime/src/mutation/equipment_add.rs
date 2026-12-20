//! Native equipment generation/confirmation/insertion on the game dispatch
//! thread, with durable at-most-once claims and the shared native admission lock.
//! Equipment has its own container/counter proof; no scroll-index proof is claimed.

use super::count::{exclusive_json, is_canonical_uuid, new_operation_id, read_json, sha256_hex};
use super::evidence::{verify_dispatch, verify_dispatch_evidence};
use super::inventory::hex_decode;
use super::native_abi::{hex, EquipmentAbi, DESCRIPTOR_SIZE, PC_V202_CANDIDATE_EXECUTABLE_SHA256};
use super::native_executor::{
    settled, DispatchMode, LiveAddTransport, NativeDebugTransport, SAVE_GENERATION_SERIAL_MAX,
};
use super::operations::LiveAddOperations;
use crate::RuntimeError;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The held equipment limit the game enforces and shows (`1558/2000`). The
/// container has 2500 slots, but an item placed past this count is not kept:
/// a player at 2000 lost an added item that the tool put in a further slot.
const HELD_EQUIPMENT_LIMIT: usize = 2000;

/// Refuse when the held inventory is at the game's limit.
fn require_held_room(container: &[u8]) -> Result<(), RuntimeError> {
    let held = container
        .as_chunks::<0xF0>()
        .0
        .iter()
        .filter(|record| record[0] != 0 || record[1] != 0)
        .count();
    if held >= HELD_EQUIPMENT_LIMIT {
        return Err(rejected(format!(
            "EQUIPMENT_INVENTORY_FULL: {held}/{HELD_EQUIPMENT_LIMIT}"
        )));
    }
    Ok(())
}

/// The held limit applies regardless of the captured insertion mode.
fn require_insertion_room(
    container: &[u8],
    _abi: EquipmentAbi,
    _mode: u64,
) -> Result<(), RuntimeError> {
    require_held_room(container)
}

fn rejected(text: impl Into<String>) -> RuntimeError {
    RuntimeError::LiveAddRejected {
        detail: text.into(),
    }
}
fn number(value: &Value, key: &str) -> Result<u64, RuntimeError> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| rejected(format!("Missing {key}")))
}
fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, RuntimeError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| rejected(format!("Missing {key}")))
}

/// Recheck the host-created checkpoint before any fresh native work.
/// This function only reads files and never discovers or opens a game process.
fn verify_equipment_checkpoint(id: &str, checkpoint: &Value) -> Result<(), RuntimeError> {
    let resume = "Cancel this equipment plan, select the current character save, and prepare again; do not replay an uncertain operation.";
    let field = |key: &str| {
        checkpoint
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                rejected(format!(
                    "Equipment save checkpoint is missing {key}. {resume}"
                ))
            })
    };
    if field("operation_id")? != id {
        return Err(rejected(format!(
            "Equipment save checkpoint belongs to another operation. {resume}"
        )));
    }
    let expected = field("source_save_sha256")?;
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(rejected(format!(
            "Equipment save checkpoint has an invalid source hash. {resume}"
        )));
    }
    let source = Path::new(field("source_save_path")?);
    let backup = Path::new(field("backup_path")?);
    let resolve = |path: &Path| {
        path.canonicalize().map_err(|error| {
            rejected(format!(
                "Equipment save checkpoint cannot read {}: {error}. {resume}",
                path.display()
            ))
        })
    };
    if resolve(source)? == resolve(backup)? {
        return Err(rejected(format!(
            "Equipment save checkpoint must be a separate backup file. {resume}"
        )));
    }
    for (label, path) in [("Source save", source), ("Verified backup", backup)] {
        let raw = std::fs::read(path).map_err(|error| {
            rejected(format!(
                "{label} cannot be read at {}: {error}. {resume}",
                path.display()
            ))
        })?;
        if !sha256_hex(&raw).eq_ignore_ascii_case(expected) {
            return Err(rejected(format!(
                "{label} changed after equipment preparation at {}. {resume}",
                path.display()
            )));
        }
    }
    Ok(())
}

const ENHANCED_SKILL_OFFSET: usize = 0x12;
const ENHANCED_SKILL_END: usize = ENHANCED_SKILL_OFFSET + 2;

const SET_BONUS_PLUS_DESCRIPTOR_OFFSET: usize = 0x11;

fn preview_descriptor(
    item: u16,
    level: u32,
    plus: u32,
    rarity: u8,
    set_bonus_plus: bool,
) -> [u8; DESCRIPTOR_SIZE] {
    let mut descriptor = [0; DESCRIPTOR_SIZE];
    descriptor[..2].copy_from_slice(&item.to_le_bytes());
    descriptor[4..8].copy_from_slice(&level.to_le_bytes());
    descriptor[8..12].copy_from_slice(&plus.to_le_bytes());
    descriptor[12] = rarity;
    descriptor[SET_BONUS_PLUS_DESCRIPTOR_OFFSET] = u8::from(set_bonus_plus);
    descriptor[0x13] = 1;
    descriptor
}

fn set_bonus_plus_matches(descriptor: &[u8], record: &[u8], enabled: bool) -> bool {
    descriptor.get(SET_BONUS_PLUS_DESCRIPTOR_OFFSET) == Some(&u8::from(enabled))
        && record.get(0x1A).is_some_and(|flags| (flags & 0x08 != 0) == enabled)
}

pub(super) fn equipment_matches(source: &[u8], expected: &[u8], skill: Option<u16>) -> bool {
    source.len() == 0xF0
        && expected.len() == 0xF0
        && match skill {
            None => source == expected,
            Some(_) => {
                source[..ENHANCED_SKILL_OFFSET] == expected[..ENHANCED_SKILL_OFFSET]
                    && source[ENHANCED_SKILL_END..] == expected[ENHANCED_SKILL_END..]
            }
        }
}

pub(super) fn requested_enhanced_skill(plan: &Value) -> Result<Option<u16>, RuntimeError> {
    plan.get("enhanced_skill")
        .map(|value| {
            value
                .as_u64()
                .and_then(|raw| u16::try_from(raw).ok())
                .ok_or_else(|| rejected("Invalid Enhanced Martial Art"))
        })
        .transpose()
}

fn with_enhanced_skill(record: &[u8], skill: u16) -> Result<Vec<u8>, RuntimeError> {
    if record.len() != 0xF0 {
        return Err(rejected("Invalid equipment record"));
    }
    if skill != 0 && (record[0x30] != 5 || record[0x1A] & 0x10 != 0) {
        return Err(rejected(
            "An Enhanced Martial Art requires an ordinary rarity 5 weapon",
        ));
    }
    let mut replacement = record.to_vec();
    replacement[ENHANCED_SKILL_OFFSET..ENHANCED_SKILL_END].copy_from_slice(&skill.to_le_bytes());
    Ok(replacement)
}

fn equipment_creation_time(plan: &Value) -> Result<u64, RuntimeError> {
    text(plan, "process_creation_time")?
        .parse()
        .map_err(|_| rejected("Invalid equipment process creation time"))
}

fn write_inserted_skill(
    pid: u32,
    creation: u64,
    build: crate::pc30001::Pc3Build,
    slot_index: usize,
    expected: &[u8],
    replacement: &[u8],
) -> Result<bool, RuntimeError> {
    use crate::{
        character::{apply_live_edits_with_layout, character_layout, LiveEdit, LiveEditOutcome},
        mutation::memory::WindowsProcess,
        ProcessInventoryMemory, ReadOnlyProcess, GAME_MODULE_NAME,
    };

    let version =
        character_layout(build.version()).ok_or_else(|| rejected("Invalid character layout"))?;
    let process = ReadOnlyProcess::open(pid, GAME_MODULE_NAME, Some(creation))?;
    let memory = ProcessInventoryMemory::new(&process);
    let mut writer = WindowsProcess::open_field_write(pid)?;
    let edit = LiveEdit::Equipment {
        slot_index,
        expected: expected.to_vec(),
        replacement: replacement.to_vec(),
    };
    Ok(
        apply_live_edits_with_layout(&memory, &mut writer, pid, &[edit], version)
            == LiveEditOutcome::Verified,
    )
}

fn verified_equipment_receipt(
    id: &str,
    slot: usize,
    native_receipt: &Value,
    mut container: Vec<u8>,
    verified_replacement: Option<&[u8]>,
) -> Value {
    if let Some(record) = verified_replacement {
        container[slot * 0xF0..(slot + 1) * 0xF0].copy_from_slice(record);
    }
    json!({"operation_id":id,"state":"verified","inserted_slot":slot,
        "equipment_container_and_counters_verified":true,"verified_scope":"inserted_slot","dispatch_and_cleanup_verified":true,
        "native_receipt":native_receipt,"container_sha256":sha256_hex(&container)})
}

pub struct EquipmentAddition {
    abi: EquipmentAbi,
    compatible_executable: bool,
    transport: NativeDebugTransport,
    operations: LiveAddOperations,
    requests: PathBuf,
    pending_preview: Option<String>,
    #[cfg(feature = "test-helper")]
    helper_binding: bool,
}
impl EquipmentAddition {
    pub fn new(pid: u32, state_root: &Path) -> Result<Self, RuntimeError> {
        Self::new_for_abi(pid, state_root, EquipmentAbi::Pc202)
    }

    pub fn new_for_abi(
        pid: u32,
        state_root: &Path,
        abi: EquipmentAbi,
    ) -> Result<Self, RuntimeError> {
        let root = state_root.join("equipment-add");
        let requests = root.join("requests");
        std::fs::create_dir_all(&requests).map_err(|e| rejected(e.to_string()))?;
        Ok(Self {
            abi,
            compatible_executable: false,
            transport: NativeDebugTransport::new(
                pid,
                abi.layout(),
                "Nioh3.exe",
                &state_root.join("live-add/native-executor"),
            )?,
            operations: LiveAddOperations::new(&root.join("operations"))?,
            requests,
            pending_preview: None,
            #[cfg(feature = "test-helper")]
            helper_binding: false,
        })
    }
    /// Use the host's operation-specific version admission; retain native site checks.
    pub fn with_compatible_executable(mut self) -> Self {
        self.compatible_executable = true;
        self
    }

    pub fn with_expected_creation(mut self, creation: u64) -> Self {
        self.transport = self.transport.with_expected_creation(creation);
        self
    }
    /// Test-only dispatch against the named disposable helper, never the game.
    #[cfg(feature = "test-helper")]
    pub fn for_owned_helper(pid: u32, state_root: &Path) -> Result<Self, RuntimeError> {
        let image = crate::platform::query_image_path(pid)?;
        if !Path::new(&image).file_name().is_some_and(|name| {
            name.to_string_lossy()
                .eq_ignore_ascii_case("runtime_mutation_helper.exe")
        }) {
            return Err(rejected(
                "The helper seam only accepts runtime_mutation_helper.exe",
            ));
        }
        let mut app = Self::new(pid, state_root)?;
        app.transport = NativeDebugTransport::new(
            pid,
            EquipmentAbi::Pc202.layout(),
            "runtime_mutation_helper.exe",
            &state_root.join("live-add/native-executor"),
        )?;
        app.helper_binding = true;
        Ok(app)
    }
    pub fn pid(&self) -> u32 {
        self.transport.pid()
    }
    pub fn safe_to_shutdown(&mut self) -> bool {
        self.transport.safe_to_shutdown()
    }
    pub fn pending_preview(&self) -> Option<&str> {
        self.pending_preview.as_deref()
    }
    fn request_path(&self, id: &str) -> Result<PathBuf, RuntimeError> {
        if !is_canonical_uuid(id) {
            return Err(rejected("Use a canonical operation UUID"));
        }
        Ok(self.requests.join(format!("{id}.json")))
    }
    fn dispatch_path(&self, id: &str) -> Result<PathBuf, RuntimeError> {
        if !is_canonical_uuid(id) {
            return Err(rejected("Use a canonical operation UUID"));
        }
        Ok(self.requests.join(format!("{id}.dispatch.json")))
    }
    fn enhanced_write_claim(&self, id: &str) -> Result<PathBuf, RuntimeError> {
        if !is_canonical_uuid(id) {
            return Err(rejected("Use a canonical operation UUID"));
        }
        Ok(self.requests.join(format!("{id}.enhanced-write.json")))
    }

    /// The reviewed plan with the counters, snapshot and slot it was
    /// dispatched with (equal to the plan for one dispatched before refresh).
    fn dispatched_plan(&self, id: &str) -> Result<Value, RuntimeError> {
        let (_, mut plan) = self.operations.plan(id)?;
        if let Ok(dispatch) = read_json(&self.dispatch_path(id)?) {
            for key in ["serial", "acquisition_order", "container_hex", "slot"] {
                plan[key] = dispatch[key].clone();
            }
        }
        Ok(plan)
    }
    pub fn operation_pid(state_root: &Path, id: &str) -> Result<u32, RuntimeError> {
        if !is_canonical_uuid(id) {
            return Err(rejected("Use a canonical operation UUID"));
        }
        let note = read_json(
            &state_root
                .join("equipment-add/requests")
                .join(format!("{id}.json")),
        )?;
        number(&note, "pid")
            .and_then(|v| u32::try_from(v).map_err(|_| rejected("Invalid process identity")))
    }
    /// A request is durable before native work. Absence proves this id never
    /// reached the coordinator; it does not require finding a running game.
    pub fn unregistered_status(state_root: &Path, id: &str) -> Result<Option<Value>, RuntimeError> {
        if !is_canonical_uuid(id) {
            return Err(rejected("Use a canonical operation UUID"));
        }
        let path = state_root
            .join("equipment-add/requests")
            .join(format!("{id}.json"));
        if path.try_exists().map_err(|e| rejected(e.to_string()))? {
            return Ok(None);
        }
        Ok(Some(
            json!({"operation_id":id,"plan_digest":Value::Null,"state":"rejected_before_dispatch",
            "process_id":Value::Null,"preview_record_hex":Value::Null,"slot_index":Value::Null,"error":Value::Null}),
        ))
    }
    fn require_checkpoint(
        &self,
        id: &str,
        checkpoint: Option<&Value>,
    ) -> Result<Value, RuntimeError> {
        // The disposable helper has no save. Its constructor verifies the helper
        // executable name; this exception is absent from production builds.
        #[cfg(feature = "test-helper")]
        if self.helper_binding && checkpoint.is_none_or(Value::is_null) {
            return Ok(Value::Null);
        }
        let checkpoint = checkpoint.ok_or_else(|| {
            rejected(
                "A verified save checkpoint is required before equipment preview. Select the current character save and prepare again.",
            )
        })?;
        verify_equipment_checkpoint(id, checkpoint)?;
        Ok(checkpoint.clone())
    }

    fn binding(&mut self) -> Result<(), RuntimeError> {
        #[cfg(feature = "test-helper")]
        if self.helper_binding {
            let image = crate::platform::query_image_path(self.pid())?;
            if Path::new(&image).file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .eq_ignore_ascii_case("runtime_mutation_helper.exe")
            }) {
                return Ok(());
            }
            return Err(rejected("The owned helper identity changed"));
        }
        let expected = match self.abi {
            EquipmentAbi::Pc202 => PC_V202_CANDIDATE_EXECUTABLE_SHA256,
            EquipmentAbi::Pc30001 => crate::pc30001::SHA256,
            EquipmentAbi::Pc30002 => crate::pc30001::V30002_SHA256,
        };
        if (!self.compatible_executable || self.abi.pc3_build().is_some())
            && !self
                .transport
                .executable_sha256()?
                .is_some_and(|hash| hash.eq_ignore_ascii_case(expected))
        {
            return Err(rejected(
                "Equipment addition requires the pinned executable",
            ));
        }
        Ok(())
    }
    fn read_u64(&mut self, address: u64) -> Result<u64, RuntimeError> {
        let raw = self.transport.read(address, 8)?;
        Ok(u64::from_le_bytes(
            raw.try_into()
                .map_err(|_| rejected("Short equipment owner read"))?,
        ))
    }
    fn capture_once(&mut self) -> Result<Value, RuntimeError> {
        let base = self.transport.module_base()?;
        let layout = self.abi.layout();
        let (player_global, vtable) = self.abi.player();
        let manager = self.read_u64(base + layout.manager_pointer_rva)?;
        if manager == 0 {
            return Err(rejected("No character is loaded"));
        }
        let data = self.read_u64(manager)?;
        let player = self.read_u64(base + player_global)?;
        if data == 0
            || player == 0
            || self.read_u64(player)? != base + vtable
            || (self.abi == EquipmentAbi::Pc202
                && player + crate::character::EQUIPMENT_OFFSET != data + layout.container_offset)
        {
            return Err(rejected(
                "Equipment player layout does not match this build",
            ));
        }
        if self.read_u64(data + 0x10 + layout.capacity_offset)? != 2500 {
            return Err(rejected("Equipment capacity changed"));
        }
        let serial = self.read_u64(data + 8)?;
        let acquisition_order = u32::from_le_bytes(
            self.transport
                .read(data, 4)?
                .try_into()
                .map_err(|_| rejected("Short acquisition counter"))?,
        );
        // No cap on the acquisition counter: the game's own setter 0x54C380
        // assigns `counter` and increments it unchecked for every natural
        // pickup, and the insertion runs that same setter.
        if serial >= SAVE_GENERATION_SERIAL_MAX {
            return Err(rejected("Equipment serial cannot round-trip into the save"));
        }
        let container = self.transport.read(data + 0x10, 2500 * 0xF0)?;
        let builder = self
            .transport
            .read(base + layout.builder_rva, layout.builder_size as usize)?;
        let insertion = self
            .transport
            .read(base + layout.insertion_rva, layout.insertion_size as usize)?;
        let mut native_chain = Vec::new();
        let mut held_mode = 1;
        match self.abi.pc3_build() {
            Some(build) => {
                let mode = self.read_u64(base + build.equipment_mode())?;
                held_mode = if mode == 0 {
                    0
                } else {
                    u32::from_le_bytes(
                        self.transport
                            .read(mode + 0x30, 4)?
                            .try_into()
                            .map_err(|_| rejected("Short mode"))?,
                    )
                };
                super::native_executor::validate_equipment_index(&mut self.transport, base, data)?;
                let sites: &[(u64, usize, &str)] = match build {
                    crate::pc30001::Pc3Build::V30001 => &[
                        (0x348918, 0x20, "4883ec2833c06689014889410488410c"),
                        (0x348A80, 0x48, "40534883ec20488bd966891144884102"),
                        (0x202288, 0xED9, "488bc448895820555657415441554156"),
                        (0x348550, 0x128, "0fb7026689010fb74202668941020fb7"),
                        (0x7210F0, 0x41, "4883ec284533d24c8bda4584c00f84dd"),
                        (0x3475DC, 0x27, "4883ec28f74118000020007515b8c800"),
                        (0xA4FCDC, 0x28F, "488bc455535657415441554156415748"),
                        (0x2043C8, 0xA4, "4883ec48488b055d2b5e044833c44889"),
                        (0x34762C, 0x264, "48895c240848896c2410488974241857"),
                        (0x582204, 0xF63, "40555356574154415541564157488dac"),
                        (0x25FFFD, 7, "488b0db440c504"),
                        (0x348800, 0x10, "8bc2483b81806a0100720333c0c34869"),
                    ],
                    crate::pc30001::Pc3Build::V30002 => &[
                        (0x348918, 0x20, "4883ec2833c06689014889410488410c"),
                        (0x348A80, 0x48, "40534883ec20488bd966891144884102"),
                        (0x202288, 0xED9, "488bc448895820555657415441554156"),
                        (0x348550, 0x128, "0fb7026689010fb74202668941020fb7"),
                        (0x7210F0, 0x41, "4883ec284533d24c8bda4584c00f845d"),
                        (0x3475DC, 0x27, "4883ec28f74118000020007515b8c800"),
                        (0xA4FCDC, 0x28F, "488bc455535657415441554156415748"),
                        (0x2043C8, 0xA4, "4883ec48488b055d3b5e044833c44889"),
                        (0x34762C, 0x264, "48895c240848896c2410488974241857"),
                        (0x582204, 0xF63, "40555356574154415541564157488dac"),
                        (0x25FFFD, 7, "488b0db450c504"),
                        (0x348800, 0x10, "8bc2483b81806a0100720333c0c34869"),
                    ],
                };
                for &(rva, size, signature) in sites {
                    let bytes = self.transport.read(base + rva, size)?;
                    if !bytes.starts_with(&hex_decode(signature)?) {
                        return Err(rejected("Equipment generation code identity changed"));
                    }
                    native_chain.push(json!({"rva":rva,"code_hex":hex(&bytes)}));
                }
            }
            None => {
                for (rva, size) in [
                    (0x551314, 0x26),
                    (0x5513C8, 0x234),
                    (0x557F34, 0x200),
                    (0x552DD0, 0x128),
                    (0x54C380, 0x41),
                ] {
                    native_chain.push(
                        json!({"rva":rva,"code_hex":hex(&self.transport.read(base+rva,size)?)}),
                    );
                }
                for (rva, signature) in [
                    (0x551314, "4883EC2833C0668901488941048841"),
                    (0x557F34, "488BC44889582055"),
                    (0x5515FC, "48895C240848896C2410488974241857"),
                    (0x54D324, "40555356574154415541564157488DAC"),
                ] {
                    #[cfg(feature = "test-helper")]
                    if self.helper_binding {
                        continue;
                    }
                    let bytes = hex_decode(signature)?;
                    if self.transport.read(base + rva, bytes.len())? != bytes {
                        return Err(rejected("Equipment generation code identity changed"));
                    }
                }
            }
        }
        Ok(
            json!({"held_mode":held_mode,"pid":self.pid(),"process_creation_time":self.transport.creation_time()?,"module_base":base,
            "manager":manager,"data":data,"serial":serial,"acquisition_order":acquisition_order,"scheduler_owner":self.read_u64(base+layout.scheduler_pointer_rva)?,
            "container_hex":hex(&container),"builder_code_hex":hex(&builder),"insertion_code_hex":hex(&insertion),
            "native_chain":native_chain,"function_address":base+layout.insertion_rva}),
        )
    }
    fn capture(&mut self) -> Result<Value, RuntimeError> {
        self.binding()?;
        let first = self.capture_once()?;
        if first != self.capture_once()? {
            return Err(rejected(
                "Equipment changed during the read; try when the game is idle",
            ));
        }
        Ok(first)
    }
    fn public(&self, id: &str) -> Result<Value, RuntimeError> {
        let (digest, plan) = self.operations.plan(id)?;
        let snapshot = self.operations.snapshot(id)?;
        let receipt = snapshot.receipt.as_ref();
        let slot = receipt
            .and_then(|r| r.get("inserted_slot"))
            .unwrap_or(&plan["slot"]);
        let preview = match requested_enhanced_skill(&plan)? {
            Some(skill) => {
                let raw = hex_decode(text(&plan, "preview_record_hex")?)?;
                json!(hex(&with_enhanced_skill(&raw, skill)?))
            }
            None => plan["preview_record_hex"].clone(),
        };
        let mut public = json!({"operation_id":id,"plan_digest":digest,"state":snapshot.state.as_str(),
            "process_id":plan["pid"],"preview_record_hex":preview,"slot_index":slot,"error":Value::Null});
        if receipt.is_some_and(|r| r["unverified_reason"] == "enhanced_skill_write_unconfirmed") {
            public["enhanced_skill_unverified"] = json!(true);
            public["error"] = json!(format!("Equipment was inserted at slot {slot}, but the Enhanced Martial Art was not confirmed."));
        }
        Ok(public)
    }
    pub fn prepare(&mut self, id: &str, input: &Value) -> Result<Value, RuntimeError> {
        let request_path = self.request_path(id)?;
        if request_path.exists() {
            return self.status(id);
        }
        let item =
            u16::try_from(number(input, "item_id")?).map_err(|_| rejected("Invalid item ID"))?;
        let level =
            u32::try_from(number(input, "level")?).map_err(|_| rejected("Invalid level"))?;
        let plus =
            u32::try_from(number(input, "plus")?).map_err(|_| rejected("Invalid plus level"))?;
        let rarity =
            u8::try_from(number(input, "rarity")?).map_err(|_| rejected("Invalid rarity"))?;
        let seed = u16::try_from(number(input, "seed")?)
            .map_err(|_| rejected("Invalid equipment seed"))?;
        if self.abi.pc3_build().is_some() && level > crate::pc30001::EQUIPMENT_LEVEL_CAP {
            return Err(rejected("Stored level exceeds 200"));
        }
        if level == 0 || level > 65535 || plus > 65535 || rarity > 5 {
            return Err(rejected("Invalid equipment generation inputs"));
        }
        let set_bonus_plus = input["set_bonus_plus"] == true;
        if set_bonus_plus && (self.abi.pc3_build().is_none() || rarity != 5) {
            return Err(rejected("Set Bonus+ requires PC 3.x and rarity 5"));
        }
        let enhanced_skill = requested_enhanced_skill(input)?;
        if enhanced_skill.is_some() && self.abi.pc3_build().is_none() {
            return Err(rejected("Enhanced Martial Arts require PC 3.x"));
        }
        let checkpoint = self.require_checkpoint(id, input.get("save_checkpoint"))?;
        let mut capture = self.capture()?;
        // An unresolved addition blocks only its own game process: one made in
        // a process that has since exited cannot own or race this inventory.
        for unresolved in self.operations.unresolved_ids()? {
            let same_process = self.operations.plan(&unresolved).map_or(true, |(_, plan)| {
                plan["pid"] == capture["pid"]
                    && plan["process_creation_time"] == capture["process_creation_time"]
            });
            if same_process {
                return Err(rejected(
                    "Recover the previous equipment addition before preparing another",
                ));
            }
        }
        let bytes = hex_decode(text(&capture, "container_hex")?)?;
        require_insertion_room(&bytes, self.abi, number(&capture, "held_mode")?)?;
        let slot = bytes
            .as_chunks::<0xF0>()
            .0
            .iter()
            .position(|record| record[0] == 0 && record[1] == 0)
            .ok_or_else(|| rejected("The equipment inventory is full"))?;
        let child = new_operation_id()?;
        exclusive_json(
            &request_path,
            &json!({"operation_id":id,"preview_operation_id":child,"pid":self.pid(),"input":input}),
        )?;
        let descriptor = preview_descriptor(item, level, plus, rarity, set_bonus_plus);
        let mut params = capture.clone();
        params["operation_id"] = json!(child);
        params["parent_operation_id"] = json!(id);
        params["descriptor_hex"] = json!(hex(&descriptor));
        params["native_equipment_seed"] = json!(seed);
        self.pending_preview = Some(child.clone());
        let dispatched = self.transport.dispatch(DispatchMode::Preview, &params);
        let receipt = match dispatched {
            Ok(value) => value,
            Err(error) => {
                let mut state = self.status(id)?;
                state["error"] = json!(error.message());
                return Ok(state);
            }
        };
        if settled(&receipt) {
            self.pending_preview = None;
        }
        if verify_dispatch(&receipt).is_err()
            || receipt["equipment_canaries_intact"] != true
            || receipt["equipment_preview_before"] != receipt["equipment_preview_after"]
        {
            return self.status(id);
        }
        let raw = hex_decode(text(&receipt, "source_hex")?)?;
        if raw.len() != 0xF0
            || raw[..2] != item.to_le_bytes()
            || raw[0x30] != rarity
            || raw[0x28..0x30] != [0xFF; 8]
            || u16::from_le_bytes([raw[0x22], raw[0x23]]) != seed
            || u16::from_le_bytes([raw[6], raw[7]]) != level as u16
            || u16::from_le_bytes([raw[10], raw[11]]) != plus as u16
        {
            return Err(rejected(
                "The native equipment preview returned a different item",
            ));
        }
        if self.abi.pc3_build().is_some()
            && !set_bonus_plus_matches(
                &hex_decode(text(&receipt, "descriptor_hex")?)?,
                &raw,
                set_bonus_plus,
            )
        {
            return Err(rejected("The native equipment preview failed Set Bonus+ parity"));
        }
        if raw[0x34..0xDC]
            .as_chunks::<0x18>()
            .0
            .iter()
            .all(|e| e[4..8] == [0xFF; 4])
        {
            return Err(rejected(
                "This seed produces no equipment effects; choose another seed",
            ));
        }
        // A prepared item is bound to the exact inventory the nonallocating
        // preview proved unchanged, not to a new post-preview inventory.
        if self.capture()? != capture {
            return Err(rejected(
                "Equipment changed during the preview; prepare again",
            ));
        }
        capture["operation_id"] = json!(id);
        capture["kind"] = json!("equipment_native_add");
        capture["preview_operation_id"] = json!(child);
        capture["preview_record_hex"] = receipt["source_hex"].clone();
        capture["descriptor_hex"] = receipt["descriptor_hex"].clone();
        if self.abi.pc3_build().is_some() {
            capture["set_bonus_plus"] = json!(set_bonus_plus);
        }
        capture["slot"] = json!(slot);
        capture["save_checkpoint"] = checkpoint;
        if let Some(skill) = enhanced_skill {
            with_enhanced_skill(&raw, skill)?;
            capture["enhanced_skill"] = json!(skill);
        }
        self.operations.prepare(id, &capture)?;
        self.public(id)
    }
    pub fn execute(&mut self, id: &str, digest: &str) -> Result<Value, RuntimeError> {
        let snapshot = self.operations.snapshot(id)?;
        if !snapshot.can_dispatch {
            return self.status(id);
        }
        let (stored, plan) = self.operations.plan(id)?;
        if stored != digest {
            return Err(rejected("Equipment plan digest changed"));
        }
        self.require_checkpoint(id, plan.get("save_checkpoint"))?;
        let current = self.capture()?;
        // Only the process and the game's code must be the ones reviewed. The
        // previewed item depends on its seed and descriptor alone, so pickups,
        // sales or auto-dismantling since the preview just refresh the counters,
        // the inventory snapshot and, when the planned slot was taken, the slot.
        for key in [
            "pid",
            "process_creation_time",
            "module_base",
            "manager",
            "data",
            "builder_code_hex",
            "insertion_code_hex",
            "native_chain",
        ] {
            if current[key] != plan[key] {
                return Err(rejected(
                    "Equipment changed after preview; cancel and prepare again",
                ));
            }
        }
        if self.abi.pc3_build().is_some() && current["held_mode"] != plan["held_mode"] {
            return Err(rejected("Equipment mode changed after preview"));
        }
        let bytes = hex_decode(text(&current, "container_hex")?)?;
        require_insertion_room(&bytes, self.abi, number(&current, "held_mode")?)?;
        let free = |slot: usize| bytes[slot * 0xF0] == 0 && bytes[slot * 0xF0 + 1] == 0;
        let planned_slot = number(&plan, "slot")? as usize;
        let slot = if free(planned_slot) {
            planned_slot
        } else {
            (0..bytes.len() / 0xF0)
                .find(|&slot| free(slot))
                .ok_or_else(|| rejected("The equipment inventory is full"))?
        };
        let mut params = plan.clone();
        for key in [
            "serial",
            "acquisition_order",
            "scheduler_owner",
            "container_hex",
        ] {
            params[key] = current[key].clone();
        }
        params["slot"] = json!(slot);
        // Recovery verifies against what was dispatched, durable before the claim.
        let dispatch = json!({"serial":params["serial"],"acquisition_order":params["acquisition_order"],
            "container_hex":params["container_hex"],"slot":slot});
        std::fs::write(self.dispatch_path(id)?, dispatch.to_string())
            .map_err(|e| rejected(e.to_string()))?;
        let plan = params.clone();
        let mut descriptor = hex_decode(text(&plan, "descriptor_hex")?)?;
        let mut expected = hex_decode(text(&plan, "preview_record_hex")?)?;
        if descriptor.len() != DESCRIPTOR_SIZE || expected.len() != 0xF0 {
            return Err(rejected("Invalid reviewed equipment descriptor or record"));
        }
        if self.abi.pc3_build().is_some() {
            // Old plans carry the flag in the reviewed bytes only.
            let set_bonus_plus = plan["set_bonus_plus"].as_bool().unwrap_or(expected[0x1A] & 0x08 != 0);
            if !set_bonus_plus_matches(&descriptor, &expected, set_bonus_plus) {
                return Err(rejected("The reviewed descriptor differs from the Set Bonus+ preview"));
            }
        }
        descriptor[0x13] = 0;
        expected[0x28..0x30].copy_from_slice(&number(&plan, "serial")?.to_le_bytes());
        params["descriptor_hex"] = json!(hex(&descriptor));
        params["expected_record_hex"] = json!(hex(&expected));
        self.operations.claim(id, digest)?; // durable before any inserting dispatch
        let outcome = self.transport.dispatch(DispatchMode::Insert, &params);
        match outcome {
            Ok(_) => self.recover(id),
            Err(error) => {
                let mut state = self.recover(id)?;
                if state["enhanced_skill_unverified"] != true {
                    state["error"] = json!(error.message());
                }
                Ok(state)
            }
        }
    }
    pub fn cancel(&mut self, id: &str) -> Result<Value, RuntimeError> {
        if self.operations.plan(id).is_err() {
            return self.recover(id);
        }
        if self.operations.snapshot(id)?.state.as_str() != "prepared" {
            return self.status(id);
        }
        self.operations.cancel(id)?;
        self.public(id)
    }
    pub fn status(&mut self, id: &str) -> Result<Value, RuntimeError> {
        if self.operations.plan(id).is_ok() {
            return self.public(id);
        }
        let note = read_json(&self.request_path(id)?)?;
        let child = text(&note, "preview_operation_id")?;
        let receipt = self.transport.status(child).ok();
        // The transport durably records a child before native work. A parent
        // left without that record never dispatched; status never retries it.
        let terminal =
            receipt.as_ref().is_some_and(settled) || !self.transport.operation_known(child);
        Ok(
            json!({"operation_id":id,"plan_digest":Value::Null,"state":if terminal {"rejected_before_dispatch"}else{"uncertain"},
            "process_id":note["pid"],"preview_record_hex":Value::Null,"slot_index":Value::Null,
            "error":receipt.as_ref().and_then(|r|r.get("error")).cloned().unwrap_or(Value::Null)}),
        )
    }
    pub fn recover(&mut self, id: &str) -> Result<Value, RuntimeError> {
        let Ok(plan) = self.dispatched_plan(id) else {
            let note = read_json(&self.request_path(id)?)?;
            let child = text(&note, "preview_operation_id")?;
            let _ = self.transport.release(child);
            if self.transport.status(child).is_ok_and(|r| settled(&r)) {
                self.pending_preview = None;
            }
            return self.status(id);
        };
        // Serialize recovery across hosts so a second observer cannot settle
        // the receipt while the first is between the field write and readback.
        let _recovery_guard = if requested_enhanced_skill(&plan)?.is_some() {
            let path = self.enhanced_write_claim(id)?.with_extension("lock");
            let guard = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)
                .map_err(|error| rejected(error.to_string()))?;
            if guard.try_lock().is_err() {
                return self.public(id);
            }
            Some(guard)
        } else {
            None
        };
        if self.operations.snapshot(id)?.can_dispatch {
            return self.public(id);
        }
        if self.operations.snapshot(id)?.state.as_str() != "uncertain" {
            return self.public(id);
        }
        let receipt = match self.transport.release(id) {
            Ok(r) => r,
            Err(_) => return self.public(id),
        };
        if !settled(&receipt) {
            return self.public(id);
        }
        if receipt["equipment_guard_rejected_before_insertion"] == true
            && verify_dispatch_evidence(&receipt).is_ok()
        {
            let current = match self.capture() {
                Ok(value) => value,
                Err(_) => return self.public(id),
            };
            // The guard refused before insertion; independently, the target slot
            // does not hold the item (or the process that could hold it is gone).
            let slot = number(&plan, "slot")? as usize;
            let bytes = hex_decode(text(&current, "container_hex")?)?;
            let source = hex_decode(text(&receipt, "source_hex").unwrap_or_default())?;
            let absent = current["process_creation_time"] != plan["process_creation_time"]
                || source.len() < 0x30
                || bytes
                    .get(slot * 0xF0..slot * 0xF0 + 0x30)
                    .is_none_or(|record| {
                        record[..0x18] != source[..0x18] || record[0x28..0x30] != source[0x28..0x30]
                    });
            if absent {
                self.operations.complete_equipment(id,&json!({"operation_id":id,"state":"rejected_before_insertion",
                    "equipment_container_unchanged_verified":true,"dispatch_and_cleanup_verified":true,"native_receipt":receipt}))?;
            }
            return self.public(id);
        }
        if receipt["redirect_count"] == 0 {
            self.operations.complete_equipment(id,&json!({"operation_id":id,"state":"rejected_before_dispatch","redirect_count":0,"native_receipt":receipt}))?;
            return self.public(id);
        }
        if verify_dispatch(&receipt).is_err() || receipt["status"] != 3 {
            return self.public(id);
        }
        let slot = number(&plan, "slot")? as usize;
        if receipt["slot"] != slot {
            return self.public(id);
        }
        let observed = match self.capture() {
            Ok(value) => value,
            Err(_) => return self.public(id),
        };
        // The game acknowledged the insertion, but the inventory moved on before
        // this readback (the item was sold, or the game restarted). Settle it as
        // done without byte proof, so it never blocks the player or replays.
        let unverified = |operations: &LiveAddOperations, reason: &str| {
            operations.complete_equipment(
                id,
                &json!({"operation_id":id,"state":"dispatched_unverified",
                "native_insertion_acknowledged":true,"dispatch_and_cleanup_verified":true,
                "unverified_reason":reason,"native_receipt":receipt}),
            )
        };
        if observed["pid"] != plan["pid"]
            || observed["process_creation_time"] != plan["process_creation_time"]
        {
            unverified(&self.operations, "game_process_changed")?;
            return self.public(id);
        }
        // Verify this one item in its slot; the rest of the inventory and the
        // counters may have moved on with ordinary play since the dispatch.
        let expected = hex_decode(text(&plan, "container_hex")?)?;
        let observed_bytes = hex_decode(text(&observed, "container_hex")?)?;
        let source = hex_decode(text(&receipt, "source_hex")?)?;
        let destination = &observed_bytes[slot * 0xF0..(slot + 1) * 0xF0];
        let free = &expected[slot * 0xF0..(slot + 1) * 0xF0];
        // Exact copy 0x552DD0 plus acquisition setter 0x54C380. Opaque ranges
        // stay byte-equal to the free slot; they are not ignored or guessed.
        let request = requested_enhanced_skill(&plan)?;
        let claim = self.enhanced_write_claim(id)?;
        // A previous attempt can change only this field. The rest of the native
        // record, including serial and acquisition key, must still match.
        let skill_matches = destination[ENHANCED_SKILL_OFFSET..ENHANCED_SKILL_END]
            == source[ENHANCED_SKILL_OFFSET..ENHANCED_SKILL_END]
            || request.is_some() && claim.is_file();
        let fields_match = skill_matches
            && destination[..ENHANCED_SKILL_OFFSET] == source[..ENHANCED_SKILL_OFFSET]
            && destination[ENHANCED_SKILL_END..0x18] == source[ENHANCED_SKILL_END..0x18]
            && destination[0x20..0x24] == source[0x20..0x24]
            && destination[0x28..0xE4] == source[0x28..0xE4]
            && destination[0x24..0x28] == free[0x24..0x28]
            && destination[0xE4..] == free[0xE4..]
            && u32::from_le_bytes(
                destination[0x1C..0x20]
                    .try_into()
                    .map_err(|_| rejected("Short key"))?,
            ) as u64
                == number(&plan, "acquisition_order")?
            && (u32::from_le_bytes(
                destination[0x18..0x1C]
                    .try_into()
                    .map_err(|_| rejected("Short record"))?,
            ) ^ u32::from_le_bytes(
                source[0x18..0x1C]
                    .try_into()
                    .map_err(|_| rejected("Short record"))?,
            )) & !0x80
                == 0;
        if !fields_match {
            unverified(&self.operations, "inventory_changed")?;
            return self.public(id);
        }
        let mut verified_replacement = None;
        if let Some(skill) = request {
            if destination[ENHANCED_SKILL_OFFSET..ENHANCED_SKILL_END] != skill.to_le_bytes() {
                // A crash after this durable claim may leave either value in the
                // slot. Recovery can verify the new value, but never writes twice.
                let outcome: Result<Option<Vec<u8>>, RuntimeError> = (|| {
                    let build = self
                        .abi
                        .pc3_build()
                        .ok_or_else(|| rejected("Invalid enhanced skill layout"))?;
                    let replacement = with_enhanced_skill(destination, skill)?;
                    let creation = equipment_creation_time(&plan)?;
                    exclusive_json(&claim, &json!({"operation_id":id,"slot_index":slot}))?;
                    let verified = write_inserted_skill(
                        self.pid(),
                        creation,
                        build,
                        slot,
                        destination,
                        &replacement,
                    )?;
                    Ok(verified.then_some(replacement))
                })();
                let Ok(Some(replacement)) = outcome else {
                    self.operations.complete_equipment(id, &json!({
                        "operation_id":id,"state":"dispatched_unverified","inserted_slot":slot,
                        "native_insertion_acknowledged":true,"dispatch_and_cleanup_verified":true,
                        "unverified_reason":"enhanced_skill_write_unconfirmed","native_receipt":receipt,
                    }))?;
                    return self.public(id);
                };
                verified_replacement = Some(replacement);
            }
        }
        self.operations.complete_equipment(
            id,
            &verified_equipment_receipt(
                id,
                slot,
                &receipt,
                observed_bytes,
                verified_replacement.as_deref(),
            ),
        )?;
        self.public(id)
    }
}

#[cfg(test)]
#[path = "equipment_checkpoint_tests.rs"]
mod equipment_checkpoint_tests;
