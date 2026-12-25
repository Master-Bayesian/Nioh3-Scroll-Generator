//! Version-pinned access to the game's existing map marker data slots.

use std::collections::{BTreeMap, BTreeSet};

use crate::{ModuleRange, ProcessIdentity, RuntimeError};

const MARKER_ROOT: u64 = 0x4EB4D30;
const WORLD_WRAPPER: u64 = 0x4EB50B8;
const V30101_MARKER_ROOT: u64 = 0x4EB9D40;
const V30101_WORLD_WRAPPER: u64 = 0x4EBA0C8;
const LIST_HEAD: u64 = 0x23B8;
const SLOT_OFFSET: u64 = 0x14;
const SLOT_BYTES: usize = 12;
// Live nodes store a fixed array, unlike the counted save TLV groups.
const SLOT_COUNT: usize = 50;
const EMPTY: [u8; SLOT_BYTES] = [0; SLOT_BYTES];

pub const fn marker_globals_for(build: crate::pc30001::Pc3Build) -> Option<(u64, u64)> {
    match build {
        crate::pc30001::Pc3Build::V30001 => None,
        crate::pc30001::Pc3Build::V30002 => Some((MARKER_ROOT, WORLD_WRAPPER)),
        crate::pc30001::Pc3Build::V30101 => Some((V30101_MARKER_ROOT, V30101_WORLD_WRAPPER)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    process: ProcessIdentity,
    module_base: u64,
    world_wrapper: u64,
    marker_root: u64,
}

pub trait MarkerMemory {
    fn identity(&self) -> ProcessIdentity;
    fn module(&self) -> ModuleRange;
    fn marker_globals(&self) -> (u64, u64) {
        (MARKER_ROOT, WORLD_WRAPPER)
    }
    fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError>;
    fn write_slot(&self, address: u64, bytes: &[u8; SLOT_BYTES]) -> Result<(), RuntimeError>;
}

#[derive(Debug)]
pub enum MarkerError {
    Memory(RuntimeError),
    UnsupportedExecutable,
    InvalidList,
    EraNotInitialized,
    SlotUnavailable,
    SessionChanged,
    Uncertain,
}

impl MarkerError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Memory(_) => "SKILL_MARKER_MEMORY",
            Self::UnsupportedExecutable => "SKILL_MARKER_UNSUPPORTED_EXECUTABLE",
            Self::InvalidList => "SKILL_MARKER_INVALID_LIST",
            Self::EraNotInitialized => "SKILL_MARKER_ERA_NOT_INITIALIZED",
            Self::SlotUnavailable => "SKILL_MARKER_SLOT_UNAVAILABLE",
            Self::SessionChanged => "SKILL_MARKER_SESSION_CHANGED",
            Self::Uncertain => "SKILL_MARKER_UNCERTAIN",
        }
    }
}

impl std::fmt::Display for MarkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Memory(error) => write!(f, "{error}"),
            Self::UnsupportedExecutable => {
                f.write_str("Map markers require a verified PC 3.0.2.0 or 3.1.1.0 executable.")
            }
            Self::InvalidList => f.write_str("The game's marker list failed structural validation."),
            Self::EraNotInitialized => f.write_str("Place a marker in this era in the game to initialize its marker list."),
            Self::SlotUnavailable => f.write_str("The era has no empty marker slot for this point."),
            Self::SessionChanged => f.write_str("The game world or marker slot changed. Inspect the current markers again."),
            Self::Uncertain => f.write_str("A marker write could not be verified. Check the game map before restarting the game."),
        }
    }
}

impl From<RuntimeError> for MarkerError {
    fn from(error: RuntimeError) -> Self {
        Self::Memory(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    pub era: u8,
    pub icon_id: u32,
    pub x: u32,
    pub z: u32,
}

impl Marker {
    fn bytes(self) -> [u8; SLOT_BYTES] {
        let mut bytes = EMPTY;
        bytes[..4].copy_from_slice(&self.icon_id.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.x.to_le_bytes());
        bytes[8..].copy_from_slice(&self.z.to_le_bytes());
        bytes
    }
}

#[derive(Clone, Copy)]
struct Slot {
    address: u64,
    bytes: [u8; SLOT_BYTES],
}

struct Group {
    era: u8,
    slots: Vec<Slot>,
}

pub struct MarkerStatus {
    pub eras: Vec<u8>,
    pub markers: Vec<VisibleMarker>,
    pub uncertain: bool,
}

pub struct VisibleMarker {
    pub marker: Marker,
    pub owned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerOutcome {
    Placed,
    AlreadyPresent,
    Cleared,
    NotOwned,
}

impl MarkerOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Placed => "placed",
            Self::AlreadyPresent => "already_present",
            Self::Cleared => "cleared",
            Self::NotOwned => "not_owned",
        }
    }
}

/// One protected runtime worker owns only slots it has verified in the
/// current process and world. An ambiguous data write locks this process
/// instance against further writes until it exits.
#[derive(Default)]
pub struct MarkerSession {
    owner: Option<Owner>,
    owned: BTreeMap<u64, [u8; SLOT_BYTES]>,
    uncertain: Option<ProcessIdentity>,
}

fn is_user_address(address: u64) -> bool {
    (0x10000..=0x0000_7fff_ffff_ffff).contains(&address)
}

fn read<const N: usize>(memory: &impl MarkerMemory, address: u64) -> Result<[u8; N], MarkerError> {
    if !is_user_address(address)
        || !address
            .checked_add(N as u64 - 1)
            .is_some_and(is_user_address)
    {
        return Err(MarkerError::InvalidList);
    }
    memory
        .read(address, N)?
        .try_into()
        .map_err(|_| MarkerError::InvalidList)
}

fn pointer(memory: &impl MarkerMemory, address: u64) -> Result<u64, MarkerError> {
    let ptr = u64::from_le_bytes(read(memory, address)?);
    if !is_user_address(ptr) || !ptr.is_multiple_of(8) {
        return Err(MarkerError::InvalidList);
    }
    Ok(ptr)
}

fn owner(memory: &impl MarkerMemory) -> Result<Owner, MarkerError> {
    let module = memory.module();
    let (marker_root_rva, world_wrapper_rva) = memory.marker_globals();
    let address = |rva| {
        if !module.contains_offset(rva, 8) {
            return Err(MarkerError::InvalidList);
        }
        module.absolute(rva).ok_or(MarkerError::InvalidList)
    };
    Ok(Owner {
        process: memory.identity(),
        module_base: module.base,
        world_wrapper: pointer(memory, address(world_wrapper_rva)?)?,
        marker_root: pointer(memory, address(marker_root_rva)?)?,
    })
}

fn groups(memory: &impl MarkerMemory, owner: Owner) -> Result<Vec<Group>, MarkerError> {
    let head = pointer(memory, owner.marker_root + LIST_HEAD)?;
    let count = u64::from_le_bytes(read(memory, owner.marker_root + LIST_HEAD + 8)?);
    if count > 16 {
        return Err(MarkerError::InvalidList);
    }
    let mut seen = BTreeSet::from([head]);
    let mut eras = BTreeSet::new();
    let mut result = Vec::new();
    let mut previous = head;
    let mut node = pointer(memory, head)?;
    for _ in 0..count {
        if !seen.insert(node) || pointer(memory, node + 8)? != previous {
            return Err(MarkerError::InvalidList);
        }
        let [era] = read(memory, node + 0x10)?;
        if !eras.insert(era) {
            return Err(MarkerError::InvalidList);
        }
        let mut slots = Vec::with_capacity(SLOT_COUNT);
        for slot in 0..SLOT_COUNT {
            let address = node + SLOT_OFFSET + (slot * SLOT_BYTES) as u64;
            slots.push(Slot {
                address,
                bytes: read(memory, address)?,
            });
        }
        result.push(Group { era, slots });
        previous = node;
        node = pointer(memory, node)?;
    }
    if node != head || pointer(memory, head + 8)? != previous {
        return Err(MarkerError::InvalidList);
    }
    Ok(result)
}

fn decode_slot(slot: &Slot, era: u8) -> Marker {
    let [a, b, c, d, e, f, g, h, i, j, k, l] = slot.bytes;
    Marker {
        era,
        icon_id: u32::from_le_bytes([a, b, c, d]),
        x: u32::from_le_bytes([e, f, g, h]),
        z: u32::from_le_bytes([i, j, k, l]),
    }
}

impl MarkerSession {
    fn snapshot(&mut self, memory: &impl MarkerMemory) -> Result<(Owner, Vec<Group>), MarkerError> {
        let before = owner(memory)?;
        let list = groups(memory, before)?;
        if before != owner(memory)? {
            return Err(MarkerError::SessionChanged);
        }
        if self.owner != Some(before) {
            self.owned.clear();
            self.owner = Some(before);
        }
        if self.uncertain != Some(before.process) {
            self.uncertain = None;
        }
        self.owned.retain(|address, bytes| {
            list.iter()
                .flat_map(|g| &g.slots)
                .any(|slot| slot.address == *address && slot.bytes == *bytes)
        });
        Ok((before, list))
    }

    pub fn inspect(&mut self, memory: &impl MarkerMemory) -> Result<MarkerStatus, MarkerError> {
        let (_, groups) = self.snapshot(memory)?;
        let eras = groups.iter().map(|group| group.era).collect();
        let markers = groups
            .iter()
            .flat_map(|group| {
                group
                    .slots
                    .iter()
                    .filter(|slot| slot.bytes != EMPTY)
                    .map(|slot| VisibleMarker {
                        marker: decode_slot(slot, group.era),
                        owned: self.owned.contains_key(&slot.address),
                    })
            })
            .collect();
        Ok(MarkerStatus {
            eras,
            markers,
            uncertain: self.uncertain.is_some(),
        })
    }

    pub fn change(
        &mut self,
        memory: &impl MarkerMemory,
        marker: Marker,
        clear: bool,
    ) -> Result<MarkerOutcome, MarkerError> {
        let previous = self.owner;
        let (before, list) = self.snapshot(memory)?;
        if previous != Some(before) {
            self.owner = None;
            return Err(MarkerError::SessionChanged);
        }
        if self.uncertain.is_some() {
            return Err(MarkerError::Uncertain);
        }
        let group = list
            .iter()
            .find(|group| group.era == marker.era)
            .ok_or(MarkerError::EraNotInitialized)?;
        let bytes = marker.bytes();
        let (slot, after, outcome) = if clear {
            let Some(slot) = group
                .slots
                .iter()
                .find(|slot| slot.bytes == bytes && self.owned.contains_key(&slot.address))
            else {
                return Ok(MarkerOutcome::NotOwned);
            };
            (slot, EMPTY, MarkerOutcome::Cleared)
        } else {
            if group
                .slots
                .iter()
                .filter(|slot| slot.bytes != EMPTY)
                .any(|slot| {
                    let existing = decode_slot(slot, group.era);
                    existing.x.abs_diff(marker.x) <= 50 && existing.z.abs_diff(marker.z) <= 50
                })
            {
                return Ok(MarkerOutcome::AlreadyPresent);
            }
            let slot = group
                .slots
                .iter()
                .find(|slot| slot.bytes == EMPTY)
                .ok_or(MarkerError::SlotUnavailable)?;
            (slot, bytes, MarkerOutcome::Placed)
        };
        let current = owner(memory)?;
        let still_present = current == before
            && groups(memory, current)?
                .iter()
                .filter(|group| group.era == marker.era)
                .flat_map(|group| &group.slots)
                .any(|current_slot| {
                    current_slot.address == slot.address && current_slot.bytes == slot.bytes
                });
        if !still_present || read::<SLOT_BYTES>(memory, slot.address)? != slot.bytes {
            return Err(MarkerError::SessionChanged);
        }
        // Once issued, a write error can include a partial copy. Keep the
        // process blocked until both the slot and the session are verified.
        self.uncertain = Some(before.process);
        if memory.write_slot(slot.address, &after).is_err()
            || !matches!(read::<SLOT_BYTES>(memory, slot.address), Ok(found) if found == after)
            || !matches!(owner(memory), Ok(found) if found == before)
        {
            return Err(MarkerError::Uncertain);
        }
        self.uncertain = None;
        if clear {
            self.owned.remove(&slot.address);
        } else {
            self.owned.insert(slot.address, bytes);
        }
        Ok(outcome)
    }
}

#[cfg(windows)]
pub struct GameMarkerMemory {
    reader: crate::ReadOnlyProcess,
    writes: bool,
    globals: (u64, u64),
}

#[cfg(windows)]
impl GameMarkerMemory {
    pub fn open(pid: u32, creation: u64, writes: bool) -> Result<Self, MarkerError> {
        let reader = crate::ReadOnlyProcess::open(pid, crate::GAME_MODULE_NAME, Some(creation))?;
        let path = reader.image_path()?;
        let version = crate::file_version(&path)?.display();
        let sha = crate::file_sha256(&path)?;
        let build = match version.as_str() {
            crate::pc30001::V30002_VERSION
                if sha.eq_ignore_ascii_case(crate::pc30001::V30002_SHA256) =>
            {
                crate::pc30001::Pc3Build::V30002
            }
            crate::pc30001::V30101_VERSION
                if sha.eq_ignore_ascii_case(crate::pc30001::V30101_SHA256) =>
            {
                crate::pc30001::Pc3Build::V30101
            }
            _ => return Err(MarkerError::UnsupportedExecutable),
        };
        let globals = marker_globals_for(build).ok_or(MarkerError::UnsupportedExecutable)?;
        Ok(Self {
            reader,
            writes,
            globals,
        })
    }
}

#[cfg(windows)]
impl MarkerMemory for GameMarkerMemory {
    fn identity(&self) -> ProcessIdentity {
        self.reader.identity()
    }
    fn module(&self) -> ModuleRange {
        self.reader.module_range()
    }
    fn marker_globals(&self) -> (u64, u64) {
        self.globals
    }
    fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
        self.reader.read_bounded(address, size)
    }
    fn write_slot(&self, address: u64, bytes: &[u8; SLOT_BYTES]) -> Result<(), RuntimeError> {
        use crate::mutation::{TargetProcess, WindowsProcess};
        let identity = self.identity();
        if !self.writes {
            return Err(RuntimeError::RegionNotReadable {
                address,
                size: SLOT_BYTES,
            });
        }
        let mut writer = WindowsProcess::open_field_write(identity.pid)?;
        if writer.creation_filetime()? != Some(identity.creation_filetime) {
            return Err(RuntimeError::ProcessInstanceChanged { pid: identity.pid });
        }
        self.reader
            .require_private_writable_data(address, SLOT_BYTES)?;
        writer.write(address, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const BASE: u64 = 0x1400_0000;
    const ROOT: u64 = 0x40000;
    const HEAD: u64 = 0x48000;
    const NODE: u64 = 0x49000;
    const MARK: Marker = Marker {
        era: 0x96,
        icon_id: 21655,
        x: 30_000,
        z: 40_000,
    };

    struct Memory {
        bytes: RefCell<BTreeMap<u64, u8>>,
        process: Cell<ProcessIdentity>,
        writes: Cell<usize>,
        corrupt: Cell<bool>,
    }

    impl Memory {
        fn put(&self, address: u64, bytes: &[u8]) {
            for (offset, value) in bytes.iter().enumerate() {
                self.bytes
                    .borrow_mut()
                    .insert(address + offset as u64, *value);
            }
        }

        fn word(&self, address: u64, value: u64) {
            self.put(address, &value.to_le_bytes());
        }

        fn fixture() -> Self {
            let memory = Self {
                bytes: RefCell::new(BTreeMap::new()),
                process: Cell::new(ProcessIdentity {
                    pid: 42,
                    creation_filetime: 123,
                }),
                writes: Cell::new(0),
                corrupt: Cell::new(false),
            };
            memory.word(BASE + WORLD_WRAPPER, 0x30000);
            memory.word(BASE + MARKER_ROOT, ROOT);
            memory.word(ROOT + LIST_HEAD, HEAD);
            memory.word(ROOT + LIST_HEAD + 8, 1);
            memory.word(HEAD, NODE);
            memory.word(HEAD + 8, NODE);
            memory.word(NODE, HEAD);
            memory.word(NODE + 8, HEAD);
            memory.put(NODE + 0x10, &[MARK.era]);
            memory.put(NODE + SLOT_OFFSET, &[0; SLOT_COUNT * SLOT_BYTES]);
            memory
        }
    }

    impl MarkerMemory for Memory {
        fn identity(&self) -> ProcessIdentity {
            self.process.get()
        }
        fn module(&self) -> ModuleRange {
            ModuleRange {
                base: BASE,
                size: 0x500_0000,
            }
        }
        fn read(&self, addr: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let bytes = self.bytes.borrow();
            (0..size)
                .map(|i| bytes.get(&(addr + i as u64)).copied())
                .collect::<Option<Vec<_>>>()
                .ok_or(RuntimeError::RegionNotReadable {
                    address: addr,
                    size,
                })
        }
        fn write_slot(&self, address: u64, bytes: &[u8; SLOT_BYTES]) -> Result<(), RuntimeError> {
            self.writes.set(self.writes.get() + 1);
            let mut data = *bytes;
            if self.corrupt.get() {
                data[1] ^= 1;
            }
            self.put(address, &data);
            Ok(())
        }
    }

    #[test]
    fn validates_cycle_count_and_canonical_pointers_before_exposing_markers() {
        let mut session = MarkerSession::default();
        let memory = Memory::fixture();
        memory.word(NODE, NODE);
        assert!(matches!(
            session.inspect(&memory),
            Err(MarkerError::InvalidList)
        ));
        memory.word(NODE, HEAD);
        memory.word(ROOT + LIST_HEAD + 8, 17);
        assert!(matches!(
            session.inspect(&memory),
            Err(MarkerError::InvalidList)
        ));
        memory.word(ROOT + LIST_HEAD + 8, 1);
        memory.word(HEAD, 0xffff_8000_0000_0000);
        assert!(matches!(
            session.inspect(&memory),
            Err(MarkerError::InvalidList)
        ));
        assert_eq!(memory.writes.get(), 0);
    }

    #[test]
    fn places_once_and_clears_only_a_slot_owned_in_the_same_game_world() -> Result<(), MarkerError>
    {
        let memory = Memory::fixture();
        let mut session = MarkerSession::default();
        session.inspect(&memory)?;
        let missing = Marker { era: 0xea, ..MARK };
        assert!(matches!(
            session.change(&memory, missing, false),
            Err(MarkerError::EraNotInitialized)
        ));
        assert_eq!(session.change(&memory, MARK, false)?, MarkerOutcome::Placed);
        assert_eq!(
            session.change(&memory, MARK, false)?,
            MarkerOutcome::AlreadyPresent
        );
        assert_eq!(session.change(&memory, MARK, true)?, MarkerOutcome::Cleared);
        assert_eq!(session.change(&memory, MARK, false)?, MarkerOutcome::Placed);
        memory.word(BASE + WORLD_WRAPPER, 0x35000);
        assert!(matches!(
            session.change(&memory, MARK, true),
            Err(MarkerError::SessionChanged)
        ));
        session.inspect(&memory)?;
        assert_eq!(
            session.change(&memory, MARK, true)?,
            MarkerOutcome::NotOwned
        );
        assert_eq!(memory.writes.get(), 3);
        Ok(())
    }

    #[test]
    fn bad_readback_blocks_every_write_for_that_process_even_when_the_world_changes(
    ) -> Result<(), MarkerError> {
        let memory = Memory::fixture();
        let mut session = MarkerSession::default();
        session.inspect(&memory)?;
        memory.corrupt.set(true);
        assert!(matches!(
            session.change(&memory, MARK, false),
            Err(MarkerError::Uncertain)
        ));
        memory.word(BASE + WORLD_WRAPPER, 0x35000);
        assert!(session.inspect(&memory)?.uncertain);
        assert!(matches!(
            session.change(&memory, MARK, true),
            Err(MarkerError::Uncertain)
        ));
        assert_eq!(memory.writes.get(), 1);
        memory.process.set(ProcessIdentity {
            pid: 42,
            creation_filetime: 124,
        });
        assert!(!session.inspect(&memory)?.uncertain);
        Ok(())
    }

    #[test]
    fn marker_globals_resolve_relocated_v30101_pointers() {
        assert_eq!(marker_globals_for(crate::pc30001::Pc3Build::V30001), None);
        assert_eq!(
            marker_globals_for(crate::pc30001::Pc3Build::V30002),
            Some((0x4EB4D30, 0x4EB50B8))
        );
        assert_eq!(
            marker_globals_for(crate::pc30001::Pc3Build::V30101),
            Some((0x4EB9D40, 0x4EBA0C8))
        );
    }
}
