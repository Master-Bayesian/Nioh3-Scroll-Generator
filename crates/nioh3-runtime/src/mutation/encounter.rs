//! PC 3.1.1.0 scroll mission registration. Only the synchronous mission consumer
//! sees the replacement. Its own vector assignment performs both deep copies.
//! See docs/knowledge/versions/pc-v3.01.01/custom-encounters.md for field proofs.
use crate::RuntimeError;
use serde_json::Value;

pub(crate) const SITE: u64 = 0x24C0AF1;
pub(crate) const CALL: [u8; 5] = [0xE8, 0x4A, 0x4F, 0x98, 0xFF];
const REGISTER: u64 = 0x1E45A40;
const REVISION: u64 = 0x4EBFD56;
const GROUP: usize = 0x28;
const ENTRY: usize = 0x14;
const FIRST_TASK: u32 = 3000;

pub fn schema() -> Value {
    serde_json::from_str(include_str!(
        "../../../../packages/contracts/scroll-encounter.v1.schema.json"
    ))
    .unwrap_or(Value::Bool(false))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Occupant {
    pub key: u32,
    pub role: u8,
    pub position: u8,
    pub wraith: bool,
    /// Resolved from the requested display scale. None inherits the mission rank.
    pub combat_rank: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub enemies: Vec<Occupant>,
    pub selector: u16,
    pub payload: u32,
    pub delay: f32,
    pub spawn_interval: u32,
    pub flag: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    Native,
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Encounter {
    pub seed: u32,
    pub revision: u8,
    pub difficulty: u8,
    pub mode: u8,
    pub terrain: u8,
    /// None preserves the incoming vector, including every native occurrence.
    pub waves: Option<Vec<Wave>>,
    pub recommended: Option<u16>,
    pub growth: Growth,
}

fn invalid() -> RuntimeError {
    RuntimeError::InvalidOverrideProfile {
        detail: "SCROLL_ENCOUNTER_INVALID".into(),
    }
}

impl Encounter {
    fn occupants(&self) -> impl Iterator<Item = &Occupant> {
        self.waves.iter().flatten().flat_map(|wave| &wave.enemies)
    }

    pub(crate) fn custom_combatants(&self) -> bool {
        self.occupants().any(|e| e.combat_rank.is_some())
    }

    pub fn full_growth(&self) -> bool {
        self.growth == Growth::Full
            && self
                .occupants()
                .any(|e| e.combat_rank.is_some_and(|rank| rank > u32::from(u16::MAX)))
    }

    pub(crate) fn validate(&self) -> Result<(), RuntimeError> {
        let limits = schema();
        let props = &limits["properties"];
        if !matches!(self.revision, 1 | 2)
            || !(1..=4).contains(&self.difficulty)
            || (self.waves.is_none() && self.recommended.is_none())
        {
            return Err(invalid());
        }
        let max = props["enemy_levels"]["items"]["maximum"]
            .as_u64()
            .ok_or_else(invalid)?;
        if (self.growth == Growth::Full && !self.full_growth())
            || self
                .occupants()
                .filter_map(|e| e.combat_rank)
                .any(|rank| rank == 0 || u64::from(rank) > max + u64::from(RANK_OFFSET))
        {
            return Err(invalid());
        }
        if let Some(level) = self.recommended {
            let field = &props["recommended_level"];
            let range = field["minimum"].as_u64().ok_or_else(invalid)?
                ..=field["maximum"].as_u64().ok_or_else(invalid)?;
            if !range.contains(&u64::from(level)) || level < LAST_RECOMMENDED {
                return Err(invalid());
            }
        }
        if let Some(waves) = &self.waves {
            let field = &props["waves"];
            let max = field["maxItems"].as_u64().ok_or_else(invalid)? as usize;
            let width = field["items"]["maxItems"].as_u64().ok_or_else(invalid)? as usize;
            let intervals = props["spawn_interval"]["enum"]
                .as_array()
                .ok_or_else(invalid)?;
            if waves.is_empty()
                || waves.len() > max
                || waves.iter().any(|w| {
                    w.enemies.is_empty()
                        || w.enemies.len() > width
                        || w.flag > 1
                        || !intervals.iter().any(|value| value == w.spawn_interval)
                        || !w.delay.is_finite()
                        || w.delay < 0.0
                        || w.enemies
                            .iter()
                            .any(|e| e.key == 0 || e.role > 5 || !(1..=8).contains(&e.position))
                })
            {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

// Layout is [all group headers][all occurrences]. These spans are borrowed,
// never appended to or destroyed by the game. The caller's vectors stay intact.
fn roster(waves: &[Wave], address: u64) -> Vec<u8> {
    let mut groups = Vec::with_capacity(GROUP * waves.len());
    let mut entries = Vec::new();
    let mut task = FIRST_TASK;
    for wave in waves {
        let begin = address + (GROUP * waves.len() + entries.len()) as u64;
        let end = begin + (wave.enemies.len() * ENTRY) as u64;
        for ptr in [begin, end, end] {
            groups.extend_from_slice(&ptr.to_le_bytes());
        }
        groups.extend_from_slice(&wave.payload.to_le_bytes());
        groups.extend_from_slice(&wave.delay.to_le_bytes());
        groups.extend_from_slice(&wave.spawn_interval.to_le_bytes());
        groups.extend_from_slice(&[wave.flag, 0, 0, 0]); // final three bytes are padding
        for enemy in &wave.enemies {
            entries.extend_from_slice(&task.to_le_bytes());
            entries.extend_from_slice(&enemy.key.to_le_bytes());
            entries.extend_from_slice(&u32::from(enemy.role).to_le_bytes());
            entries.extend_from_slice(&wave.selector.to_le_bytes());
            entries.extend_from_slice(&[enemy.position, u8::from(enemy.wraith), 0, 0, 0, 0]); // base occurrence, padding
            task += 1;
        }
    }
    groups.extend(entries);
    groups
}

// The spawn allocation owns a one-way enable word immediately before its
// published vector. The host closes it before detaching any grouped sites.
// A late registration can publish a pointer, but can never reopen the group.
pub(crate) fn enable_address(binding: u64) -> Result<u64, RuntimeError> {
    binding.checked_sub(8).ok_or_else(invalid)
}

fn require_enabled(
    b: &mut super::CodeBuilder,
    binding: u64,
    miss: &str,
) -> Result<(), RuntimeError> {
    b.emit(&[0x48, 0xb8]);
    b.emit(&enable_address(binding)?.to_le_bytes());
    b.emit(&[0x48, 0x83, 0x38, 1]); // cmp qword ptr [rax],1
    b.branch(&[0x0f, 0x85], miss);
    Ok(())
}

// At 24C0AF1 the caller has already populated RCX (manager), RDX (descriptor)
// and R8D (mission). Keep the existing Windows session and restoration protocol.
// The private frame contains the 32-byte shadow space and a 56-byte descriptor.
// Each invocation owns its header even if another mission enters concurrently.
pub(crate) fn build(
    plan: &Encounter,
    base: u64,
    allocation: u64,
    counter: u64,
    binding: Option<u64>,
) -> Result<Vec<u8>, RuntimeError> {
    use super::CodeBuilder;
    plan.validate()?;
    let mut b = CodeBuilder::new();
    b.emit(&[0x48, 0x83, 0xec, 0x60]); // sub rsp,60h, preserve call alignment
    if binding.is_some() != plan.custom_combatants() {
        return Err(invalid());
    }
    if let Some(slot) = binding {
        b.emit(&[0x48, 0xc7, 0x44, 0x24, 0x58, 0, 0, 0, 0]); // saved holder
        require_enabled(&mut b, slot, "register")?;
        // Disarm the previous entry even on a revision or mission mismatch.
        b.emit(&[0x48, 0xb8]);
        b.emit(&slot.to_le_bytes());
        b.emit(&[0x48, 0xc7, 0x00, 0, 0, 0, 0]); // [slot] = null
        if plan.full_growth() {
            b.emit(&[0x49, 0xbb]);
            b.emit(&actors(slot)?.to_le_bytes());
            for index in 0..plan.occupants().count() {
                b.emit(&[0x49, 0xc7, 0x83]);
                b.emit(&((index * 8) as u32).to_le_bytes());
                b.emit(&[0; 4]);
            }
        }
    }
    b.emit(&[0x41, 0x81, 0xf8, 0x96, 0xcc, 0, 0]); // scroll mission
    b.branch(&[0x0f, 0x85], "register");
    b.emit(&[0x81, 0x7a, 0x34]);
    b.emit(&plan.seed.to_le_bytes());
    b.branch(&[0x0f, 0x85], "register");
    for (offset, value) in [
        (0x30, plan.difficulty),
        (0x1e, plan.mode),
        (0x1f, plan.terrain),
    ] {
        b.emit(&[0x80, 0x7a, offset, value]);
        b.branch(&[0x0f, 0x85], "register");
    }
    b.emit(&[0x48, 0xb8]); // revision byte of the same mission input used at 24C0AD3
    b.emit(&(base + REVISION).to_le_bytes());
    b.emit(&[0x80, 0x38, plan.revision]);
    b.branch(&[0x0f, 0x85], "register");
    // Copy 00..37, including original rules, terrain, seed and rank. RDX
    // points into the caller frame and need not be aligned.
    for offset in [0, 16, 32, 40] {
        b.emit(&[
            0x0f,
            0x10,
            0x42,
            offset,
            0x0f,
            0x11,
            0x44,
            0x24,
            0x20 + offset,
        ]);
    }
    b.emit(&[0x48, 0x8d, 0x54, 0x24, 0x20]); // lea rdx,[rsp+20h]
    if let Some(waves) = &plan.waves {
        b.branch(&[0x48, 0x8d, 0x05], "roster"); // lea rax,[rip+roster]
        b.emit(&[0x48, 0x89, 0x02, 0x48, 0x05]);
        b.emit(&((waves.len() * GROUP) as u32).to_le_bytes());
        b.emit(&[0x48, 0x89, 0x42, 8, 0x48, 0x89, 0x42, 16]);
    }
    if let Some(level) = plan.recommended {
        // Last native interval (1000,750)..(2600,2350) has unit slope.
        for (offset, v) in [(0x28, raw_rank(level)), (0x2c, u32::from(level))] {
            b.emit(&[0xc7, 0x42, offset]);
            b.emit(&v.to_le_bytes());
        }
    }
    b.emit(&[0x48, 0xb8]);
    b.emit(&counter.to_le_bytes());
    if binding.is_some() {
        b.emit(&[0x48, 0x89, 0x4c, 0x24, 0x58]); // matched holder, beyond the 56-byte header
    }
    b.emit(&[0xf0, 0x48, 0xff, 0x00]); // count matched dispatches only
    b.mark("register")?;
    b.emit(&[0x48, 0xb8]);
    b.emit(&(base + REGISTER).to_le_bytes());
    b.emit(&[0xff, 0xd0]); // original call exactly once
    if let Some(slot) = binding {
        // Publish the game's own group-vector identity after the deep copy.
        // Do not hold a reference into the caller's frame or the private roster.
        b.emit(&[0x4c, 0x8b, 0x54, 0x24, 0x58, 0x4d, 0x85, 0xd2]);
        b.branch(&[0x0f, 0x84], "registered");
        b.emit(&[0x4d, 0x8b, 0x12, 0x4d, 0x85, 0xd2]);
        b.branch(&[0x0f, 0x84], "registered");
        b.emit(&[0x4d, 0x8b, 0x92, 0xf0, 0x2b, 0, 0]); // r10 = [manager + 2bf0h]
        b.emit(&[0x49, 0xbb]);
        b.emit(&slot.to_le_bytes());
        b.emit(&[0x4d, 0x89, 0x13]); // [r11] = r10
        b.mark("registered")?;
    }
    b.emit(&[0x48, 0x83, 0xc4, 0x60]);
    b.emit(&[0xff, 0x25, 0, 0, 0, 0]);
    b.emit(&(base + SITE + CALL.len() as u64).to_le_bytes());
    if let Some(waves) = &plan.waves {
        while !b.code.len().is_multiple_of(8) {
            b.emit(&[0xcc]);
        }
        b.mark("roster")?;
        b.emit(&roster(waves, allocation + b.code.len() as u64));
    }
    b.finish()
}

// At DD3DCF, the ordinary lookup has written bytes 00..5F of its caller's
// result. EBX is the requested raw level, RBP is the source table, and R10
// owns the result. Both scratch registers and flags are overwritten by the
// native epilogue. Never modify the shared table or the other 140 bytes.
pub(crate) const RANK_SITE: u64 = 0xDD3DCF;
pub(crate) const RANK_STORE: [u8; 5] = [0x41, 0x0F, 0x29, 0x72, 0x60];
const PARAMS: u64 = 0x48F1630;
const MANAGER: u64 = 0x48F1640;
const LAST_RAW: u32 = 2600;
pub const LAST_RECOMMENDED: u16 = 2350;
pub const RANK_OFFSET: u32 = LAST_RAW - LAST_RECOMMENDED as u32;

fn raw_rank(level: u16) -> u32 {
    u32::from(level) + RANK_OFFSET
}

pub(crate) fn rank_result(plan: &Encounter, base: u64) -> Result<Vec<u8>, RuntimeError> {
    use super::CodeBuilder;
    plan.validate()?;
    let level = plan
        .recommended
        .filter(|&v| v > LAST_RECOMMENDED)
        .ok_or_else(invalid)?;
    let raw = raw_rank(level);
    let mut b = CodeBuilder::new();
    b.emit(&RANK_STORE);
    b.emit(&[0x81, 0xfb]); // cmp ebx, raw
    b.emit(&raw.to_le_bytes());
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x41, 0x81, 0x7a, 0x58]); // returned pair must be the native terminal knot
    b.emit(&(LAST_RAW | (u32::from(LAST_RECOMMENDED) << 16)).to_le_bytes());
    b.branch(&[0x0f, 0x85], "resume");

    // Only the installed rank table (the same holder as 237336A and 6F6211).
    b.emit(&[0x48, 0xa1]); // mov rax, [params]
    b.emit(&(base + PARAMS).to_le_bytes());
    b.emit(&[0x48, 0x85, 0xc0]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x48, 0x8b, 0x40, 8, 0x48, 0x85, 0xc0]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x48, 0x39, 0x28]); // cmp [rax], rbp
    b.branch(&[0x0f, 0x85], "resume");

    active_manager(&mut b, plan, base);
    for (offset, value) in [
        (0x2c18u32, raw),
        (0x2c1c, u32::from(level)),
        (0x2c24, plan.seed),
    ] {
        b.emit(&[0x81, 0xb8]);
        b.emit(&offset.to_le_bytes());
        b.emit(&value.to_le_bytes());
        b.branch(&[0x0f, 0x85], "resume");
    }
    b.emit(&[0x41, 0xc7, 0x42, 0x58]);
    b.emit(&(raw | (u32::from(level) << 16)).to_le_bytes());
    b.mark("resume")?;
    b.emit(&[0xff, 0x25, 0, 0, 0, 0]);
    b.emit(&(base + RANK_SITE + RANK_STORE.len() as u64).to_le_bytes());
    b.finish()
}

fn active_manager(b: &mut super::CodeBuilder, plan: &Encounter, base: u64) {
    // 5880CC's active scroll manager must still own this precise descriptor.
    b.emit(&[0x48, 0xa1]);
    b.emit(&(base + MANAGER).to_le_bytes());
    b.emit(&[0x48, 0x85, 0xc0]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x48, 0x8b, 0x00, 0x48, 0x85, 0xc0]);
    b.branch(&[0x0f, 0x84], "resume");
    for (offset, value) in [
        (0x2c38u32, 1),
        (0x2c0e, plan.mode),
        (0x2c0f, plan.terrain),
        (0x2c20, plan.difficulty),
    ] {
        b.emit(&[0x80, 0xb8]); // cmp byte ptr [rax+offset], value
        b.emit(&offset.to_le_bytes());
        b.emit(&[value]);
        b.branch(&[0x0f, 0x85], "resume");
    }
}

// At 1E2A5BB the ordinary scroll spawn calls 6F5790(actor, task, null, raw).
// This is not the separate auxiliary task path. Preserve the native Windows
// x64 caller frame, including its shadow space. Only R9D changes on a match.
pub(crate) const SPAWN_SITE: u64 = 0x1E2A5BB;
pub(crate) const SPAWN_CALL: [u8; 5] = [0xE8, 0xD0, 0xB1, 0x8C, 0xFE];
const INIT_ACTOR: u64 = 0x6F5790;

pub(crate) fn combatant(
    plan: &Encounter,
    base: u64,
    binding: u64,
) -> Result<Vec<u8>, RuntimeError> {
    use super::CodeBuilder;
    plan.validate()?;
    if !plan.custom_combatants() {
        return Err(invalid());
    }
    let count = plan.occupants().count();
    let mut b = CodeBuilder::new();
    require_enabled(&mut b, binding, "resume")?;
    active_manager(&mut b, plan, base);
    b.emit(&[0x81, 0xb8, 0x24, 0x2c, 0, 0]); // seed
    b.emit(&plan.seed.to_le_bytes());
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x44, 0x39, 0x88, 0x18, 0x2c, 0, 0]); // original raw in r9d
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x49, 0xba]);
    b.emit(&binding.to_le_bytes());
    b.emit(&[0x4d, 0x8b, 0x12, 0x4d, 0x85, 0xd2]); // r10 = published vector
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x4c, 0x39, 0x90, 0xf0, 0x2b, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");

    // The registrar stores the task ID both in the task header and its
    // own entry. Do not apply the level to another key reusing the ID.
    for test in [[0x48, 0x85, 0xc9], [0x48, 0x85, 0xd2]] {
        b.emit(&test);
        b.branch(&[0x0f, 0x84], "resume");
    }
    b.emit(&[0x4d, 0x85, 0xc0]); // third argument must be null
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x81, 0x7a, 0x24, 0x96, 0xcc, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x8b, 0x42, 0x20, 0x39, 0x82, 0x80, 0, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x2d]);
    b.emit(&FIRST_TASK.to_le_bytes());
    b.emit(&[0x83, 0xf8, count as u8]);
    b.branch(&[0x0f, 0x83], "resume"); // unsigned, including underflow
    b.branch(&[0x4c, 0x8d, 0x15], "keys");
    b.emit(&[0x45, 0x8b, 0x1c, 0xc2]); // r11d = entries[eax].key
    b.emit(&[0x44, 0x39, 0x9a, 0x84, 0, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x44, 0x8b, 0x11, 0x41, 0xc1, 0xea, 4, 0x45, 0x39, 0xd3]); // actor key
    b.branch(&[0x0f, 0x85], "resume");
    b.branch(&[0x4c, 0x8d, 0x15], "keys");
    b.emit(&[0x45, 0x8b, 0x5c, 0xc2, 4, 0x45, 0x85, 0xdb]); // zero means inherit
    b.branch(&[0x0f, 0x84], "resume");
    if plan.full_growth() {
        b.emit(&[0x49, 0xba]);
        b.emit(&actors(binding)?.to_le_bytes());
        b.emit(&[0x49, 0x89, 0x0c, 0xc2]); // bind this occurrence before initialization
    }
    b.emit(&[0x45, 0x89, 0xd9]); // mov r9d,r11d
    b.mark("resume")?;
    b.emit(&[0x48, 0xb8]);
    b.emit(&(base + INIT_ACTOR).to_le_bytes());
    b.emit(&[0xff, 0xd0, 0xff, 0x25, 0, 0, 0, 0]);
    b.emit(&(base + SPAWN_SITE + SPAWN_CALL.len() as u64).to_le_bytes());
    b.mark("keys")?;
    for enemy in plan.occupants() {
        b.emit(&enemy.key.to_le_bytes());
        b.emit(&enemy.combat_rank.unwrap_or_default().to_le_bytes());
    }
    if plan.full_growth() {
        if b.code.len() > ACTORS_OFFSET {
            return Err(invalid());
        }
        b.code.resize(ACTORS_OFFSET + count * 8, 0);
    }
    if b.code.len() > super::TRAMPOLINE_CAPACITY - 8 {
        return Err(invalid());
    }
    b.finish()
}

const ACTORS_OFFSET: usize = 0x400;

fn actors(binding: u64) -> Result<u64, RuntimeError> {
    binding
        .checked_sub((super::TRAMPOLINE_CAPACITY - ACTORS_OFFSET) as u64)
        .ok_or_else(invalid)
}

#[path = "encounter_growth.rs"]
mod growth;
pub(crate) use growth::{growth, GROWTH_LOAD, GROWTH_SITE};
