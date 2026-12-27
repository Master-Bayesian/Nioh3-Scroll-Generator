//! Shared PC 3.0.2.0 loadout projections and pure preset-write invariants.
//! Native identity never enters a portable recipe.
use std::collections::BTreeSet;
use std::fmt;
pub const BUILD: &str = "3.0.2.0";
pub const BUILD_30101: &str = "3.1.1.0";
pub const SUPPORTED_BUILDS: [&str; 2] = [BUILD, BUILD_30101];

pub fn is_supported_build(build: &str) -> bool {
    SUPPORTED_BUILDS.contains(&build)
}
pub const STRIDE: usize = 0x80d0;
pub const PRESET_COUNT: usize = 20;
pub const PRESET_NAME_MAX_UTF16: usize = 32;
pub const PRESET_NAME_FIELD_UNITS: usize = 33;
pub const PRESET_UTC_OFFSET: usize = 0x2ee8;
pub const PRESET_NAME_OFFSET: usize = 0x2ef0;
pub const PRESET_VERSION_OFFSET: usize = 0x2f34;
pub const PRESET_VERSION_STAMP: u32 = 0x2506_1800;
pub const PRESET_HEADER_RESERVED_START: usize = 0x2f38;
pub const PRESET_HEADER_RESERVED_END: usize = 0x2fb8;
pub const PRESET_CORE_RESERVED_START: usize = 0x4d40;
pub const PRESET_CORE_RESERVED_END: usize = 0x4dc0;
pub const PRESET_TAIL_RESERVED_START: usize = 0x8050;
pub const PRESET_TAIL_RESERVED_END: usize = STRIDE;
pub const EMPTY: u32 = u32::MAX;
pub const MAX_BYTES: usize = 1 << 20;
pub const MAX_DEPTH: usize = 16;
pub const MAX_RECORDS: usize = 30;
pub const RECORD_LOCK_BIT: u32 = 0x0000_0004;
pub const UNPURIFIED_FLAG: u32 = 0x0000_0400;
pub const HELL_WEAPON_FLAG: u32 = 0x0010_0000;
pub const SCROLL_EQUIPPABLE_FLAG: u32 = 0x0100_0000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SlotCode {
    Melee1 = 0,
    Melee2 = 1,
    Ranged = 13,
    Head = 4,
    Torso,
    Arms,
    Legs,
    Feet,
    Accessory1,
    Accessory2,
    Scroll = 15,
}
use SlotCode::*;
pub const CODES: [SlotCode; 11] = [
    Melee1, Melee2, Ranged, Head, Torso, Arms, Legs, Feet, Accessory1, Accessory2, Scroll,
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PresetIndex(u8);
impl PresetIndex {
    pub fn new(i: u8) -> Option<Self> {
        (i < 20).then_some(Self(i))
    }
    pub fn get(self) -> usize {
        self.0.into()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SourceSelection {
    Active,
    Preset(PresetIndex),
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity64(pub u64);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Equipment,
    SoulCore,
    Scroll,
}
impl Role {
    pub fn at(i: usize) -> Self {
        match i {
            10 | 21 => Self::Scroll,
            22.. => Self::SoulCore,
            _ => Self::Equipment,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bank {
    Held,
    Storage,
    ScrollMain,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Binding {
    SameSourceIdentity,
    EquivalentLocalRecipe,
    Ambiguous,
    StorageOnly,
    Missing,
    UnverifiedCoverage,
    Unsupported,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coverage {
    Complete,
    /// Every record was scanned, but some existing serials are invalid or reused.
    IdentityConflicts,
    /// All banks were scanned. Active links are inconsistent, possibly in
    /// addition to a serial conflict. Recipe comparison is still exact.
    ActiveConflicts,
    /// A bank could not be enumerated. Unmatched does not prove missing.
    Partial,
}
impl Coverage {
    pub const fn all_banks_read(self) -> bool {
        match self {
            Self::Complete | Self::IdentityConflicts | Self::ActiveConflicts => true,
            Self::Partial => false,
        }
    }

    pub const fn active_links_verified(self) -> bool {
        match self {
            Self::Complete | Self::IdentityConflicts => true,
            Self::ActiveConflicts | Self::Partial => false,
        }
    }

    fn invalidate_active_links(&mut self) {
        if self.all_banks_read() {
            *self = Self::ActiveConflicts;
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Payload(pub [u8; 0xe8]);
impl Payload {
    pub fn id(&self) -> u16 {
        short(&self.0, 0)
    }
    pub fn identity(&self) -> Identity64 {
        Identity64(wide(&self.0, 40))
    }
    pub fn key(&self) -> u32 {
        word(&self.0, 28)
    }
    pub fn eligible(&self, role: Role) -> bool {
        let flags = word(&self.0, 24);
        match role {
            Role::Equipment => flags & UNPURIFIED_FLAG == 0,
            Role::SoulCore => true,
            Role::Scroll => flags & SCROLL_EQUIPPABLE_FLAG != 0,
        }
    }
    /// Strict preset-write eligibility matching PC 3.0.2.0 `0x2402AE0` / `0x1148428`:
    /// rejects unpurified (`flags & 0x400 != 0`) across every role and requires
    /// revealed/equippable (`flags & 0x0100_0000 != 0`) for scrolls.
    pub fn preset_eligible(&self, role: Role) -> bool {
        let flags = word(&self.0, 24);
        if flags & UNPURIFIED_FLAG != 0 {
            return false;
        }
        match role {
            Role::Equipment | Role::SoulCore => true,
            Role::Scroll => flags & SCROLL_EQUIPPABLE_FLAG != 0,
        }
    }
    pub fn is_locked(&self) -> bool {
        word(&self.0, 24) & RECORD_LOCK_BIT != 0
    }
    pub fn is_hell(&self) -> bool {
        word(&self.0, 24) & HELL_WEAPON_FLAG != 0
    }
    pub fn hell_skill(&self) -> u16 {
        short(&self.0, 0x10)
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Local {
    pub bank: Bank,
    pub index: usize,
    pub payload: Payload,
    pub worn: Option<[u32; 2]>,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Configuration {
    pub bindings: Vec<u16>,
    pub controls: Vec<[u16; 2]>,
    pub skills: Vec<[u16; 3]>,
    pub allocations: Vec<u32>,
    pub benefits: Vec<(u32, u16)>,
    pub prestige: Vec<[u16; 2]>,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Detail {
    pub level: u32,
    pub attributes: [u32; 7],
    pub guardians: [u32; 2],
    pub shortcuts: [u16; 32],
    pub quantities: Option<[u16; 32]>,
    pub config: Configuration,
    pub positions: [Option<Payload>; 30],
    pub incomplete: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Header {
    pub occupied: bool,
    pub level: u32,
    pub name: Option<String>,
    pub utc_seconds: u64,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ReadOnlySnapshot {
    pub headers: Vec<Header>,
    pub active: Detail,
    pub selected: Option<Detail>,
    pub inventory: Vec<Local>,
    pub coverage: Coverage,
    pub equipment: [[u32; 17]; 2],
    pub cores: [u32; 10],
    pub current_style: u32,
}
/// References are zero-based ordinals in traversal order, never native keys.
pub struct LoadoutV1<R> {
    pub positions: [Option<usize>; MAX_RECORDS],
    pub records: Vec<R>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Layout,
    Reference,
    Field,
    Ambiguous,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteError {
    Layout,
    Reference,
    Field,
    Ambiguous,
    Capacity,
    Unsupported,
    Stale,
    PresetOccupied,
    PresetNameInvalid,
    PresetFull,
    MissingItems,
    CoverageIncomplete,
    ItemsInStorage,
    EquipIncompatible,
    NoChanges,
}
impl WriteError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Layout => "LOADOUT_LAYOUT",
            Self::Reference => "LOADOUT_REFERENCE",
            Self::Field => "LOADOUT_FIELD",
            Self::Ambiguous => "LOADOUT_AMBIGUOUS",
            Self::Capacity => "LOADOUT_CAPACITY",
            Self::Unsupported => "LOADOUT_UNSUPPORTED",
            Self::Stale => "LOADOUT_STALE",
            Self::PresetOccupied => "LOADOUT_PRESET_OCCUPIED",
            Self::PresetNameInvalid => "LOADOUT_PRESET_NAME_INVALID",
            Self::PresetFull => "LOADOUT_PRESET_FULL",
            Self::MissingItems => "LOADOUT_MISSING_ITEMS",
            Self::CoverageIncomplete => "LOADOUT_COVERAGE_INCOMPLETE",
            Self::ItemsInStorage => "LOADOUT_ITEM_IN_STORAGE",
            Self::EquipIncompatible => "LOADOUT_EQUIP_INCOMPATIBLE",
            Self::NoChanges => "LOADOUT_EQUIP_NO_CHANGES",
        }
    }
}
impl fmt::Display for WriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}
impl std::error::Error for WriteError {}
impl From<Error> for WriteError {
    fn from(error: Error) -> Self {
        match error {
            Error::Layout => Self::Layout,
            Error::Reference => Self::Reference,
            Error::Field => Self::Field,
            Error::Ambiguous => Self::Ambiguous,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PresetBlocker {
    CoverageIncomplete,
    AmbiguousMatches,
    MissingItems,
    IneligibleItems,
    StorehouseCapacity,
    NoEmptyPresetSlot,
    EmptyLoadout,
    UnsupportedFeature,
}
impl PresetBlocker {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CoverageIncomplete => "coverage_incomplete",
            Self::AmbiguousMatches => "ambiguous_matches",
            Self::MissingItems => "missing_items",
            Self::IneligibleItems => "ineligible_items",
            Self::StorehouseCapacity => "storehouse_capacity",
            Self::NoEmptyPresetSlot => "no_empty_preset_slot",
            Self::EmptyLoadout => "empty_loadout",
            Self::UnsupportedFeature => "unsupported_feature",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EquipBlocker {
    CoverageIncomplete,
    AmbiguousMatches,
    MissingItems,
    IneligibleItems,
    ItemsInStorage,
    EquipIncompatible,
    NoChanges,
    UnsupportedFeature,
}
impl EquipBlocker {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CoverageIncomplete => "coverage_incomplete",
            Self::AmbiguousMatches => "ambiguous_matches",
            Self::MissingItems => "missing_items",
            Self::IneligibleItems => "ineligible_items",
            Self::ItemsInStorage => "items_in_storage",
            Self::EquipIncompatible => "equip_incompatible",
            Self::NoChanges => "no_changes",
            Self::UnsupportedFeature => "unsupported_feature",
        }
    }
}

/// Full-loadout review includes the original equipment vocabulary. Only the
/// combined comparison can produce NoChanges for this scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoreEquipBlocker {
    Equipment(EquipBlocker),
    UnsupportedRevision,
    UnsupportedTables,
    MalformedLayout,
    DuplicateIdentity,
    UnpurifiedCore,
    InvalidCore,
    InsufficientMagic,
    ZeroOutput,
    UnknownPassiveState,
    ContestedCap,
    SeenCapacityFull,
    SerialConflict,
    SerialOverflow,
    StaleReview,
}

impl CoreEquipBlocker {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equipment(reason) => reason.as_str(),
            Self::UnsupportedRevision => "unsupported_revision",
            Self::UnsupportedTables => "unsupported_tables",
            Self::MalformedLayout => "malformed_layout",
            Self::DuplicateIdentity => "duplicate_identity",
            Self::UnpurifiedCore => "unpurified_core",
            Self::InvalidCore => "invalid_core",
            Self::InsufficientMagic => "insufficient_magic",
            Self::ZeroOutput => "zero_output",
            Self::UnknownPassiveState => "unknown_passive_state",
            Self::ContestedCap => "contested_cap",
            Self::SeenCapacityFull => "seen_capacity_full",
            Self::SerialConflict => "serial_conflict",
            Self::SerialOverflow => "serial_overflow",
            Self::StaleReview => "stale_review",
        }
    }

    /// The closed host error vocabulary stays compatible. Review carries the
    /// more specific reason, including each independent rebuild refusal.
    pub const fn write_error(self) -> WriteError {
        match self {
            Self::Equipment(reason) => match reason {
                EquipBlocker::CoverageIncomplete => WriteError::CoverageIncomplete,
                EquipBlocker::AmbiguousMatches => WriteError::Ambiguous,
                EquipBlocker::MissingItems | EquipBlocker::IneligibleItems => {
                    WriteError::MissingItems
                }
                EquipBlocker::ItemsInStorage => WriteError::ItemsInStorage,
                EquipBlocker::EquipIncompatible => WriteError::EquipIncompatible,
                EquipBlocker::NoChanges => WriteError::NoChanges,
                EquipBlocker::UnsupportedFeature => WriteError::Unsupported,
            },
            Self::UnsupportedRevision | Self::UnsupportedTables => WriteError::Unsupported,
            Self::MalformedLayout => WriteError::Layout,
            Self::DuplicateIdentity | Self::SerialConflict => WriteError::Ambiguous,
            Self::UnpurifiedCore
            | Self::InvalidCore
            | Self::InsufficientMagic
            | Self::ZeroOutput
            | Self::UnknownPassiveState
            | Self::ContestedCap => WriteError::EquipIncompatible,
            Self::SeenCapacityFull | Self::SerialOverflow => WriteError::Capacity,
            Self::StaleReview => WriteError::Stale,
        }
    }
}

impl fmt::Display for CoreEquipBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::error::Error for CoreEquipBlocker {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteReadiness {
    pub empty_preset_slots: Vec<u8>,
    pub occupied_positions_count: usize,
    pub resolved_held_count: usize,
    pub resolved_storage_count: usize,
    pub resolved_scroll_count: usize,
    pub already_locked_count: usize,
    pub to_lock_count: usize,
    pub preset_ready: bool,
    pub preset_blockers: Vec<PresetBlocker>,
    pub equip_ready: bool,
    pub equip_blockers: Vec<EquipBlocker>,
    pub equip_all_ready: bool,
    pub equip_all_blockers: Vec<CoreEquipBlocker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetWriteSpec {
    pub preset_index: u8,
    pub preset_name: String,
    pub lock_referenced_items: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetWritePreview {
    pub preset_index: u8,
    pub preset_name: String,
    pub positions_written: usize,
    pub distinct_items: usize,
    pub held_items: usize,
    pub storage_items: usize,
    pub scroll_items: usize,
    pub items_newly_locked: usize,
    pub items_already_locked: usize,
    pub profile_source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipWritePreview {
    pub positions_written: usize,
    pub equipment_changed: usize,
    pub scrolls_changed: usize,
    pub hell_bindings_updated: usize,
    pub active_melee_clamped: bool,
    pub soul_cores_untouched: bool,
    pub soul_cores_changed: usize,
    pub prepared_onmyo_written: usize,
    pub serials_consumed: usize,
    pub seen_items_updated: usize,
}

/// Canonical `0x34885C` empty `0xE8` equipment/scroll/core snapshot with zeroed
/// `+0x02..+0x03` alignment padding in every effect slot.
pub fn empty_item_34885c() -> [u8; 0xe8] {
    let mut b = [0u8; 0xe8];
    b[0x0f] = 0x40;
    b[0x18] = 0x02;
    b[0x28..0x31].fill(0xff);
    for k in 0..7 {
        let base = 0x34 + 0x18 * k;
        b[base + 4..base + 8].fill(0xff);
    }
    b
}

/// Exact byte-copy semantics of PC 3.0.2.0 `0x348550`: copies `[0x00..0x24)` and
/// `[0x28..0xE4)` while leaving internal struct padding `+0x24..+0x27` and
/// `+0xE4..+0xE7` strictly zeroed.
pub fn copy_item_348550(dst: &mut [u8], src: &[u8]) -> std::result::Result<(), WriteError> {
    if dst.len() != 0xe8 || src.len() < 0xe4 {
        return Err(WriteError::Layout);
    }
    dst[0x00..0x24].copy_from_slice(&src[0x00..0x24]);
    dst[0x24..0x28].fill(0);
    dst[0x28..0xe4].copy_from_slice(&src[0x28..0xe4]);
    dst[0xe4..0xe8].fill(0);
    Ok(())
}

/// Strict all-zero emptiness check across all `0x80D0` bytes of a `0x7D6AB068` slot.
/// Partially populated or corrupt slots are treated as non-empty.
pub fn is_empty_slot(slot: &[u8]) -> bool {
    slot.len() == STRIDE && slot.iter().all(|&b| b == 0)
}

fn is_allowed_preset_name_char(ch: char) -> bool {
    let cp = ch as u32;
    if cp == 0
        || cp <= 0x1f
        || (0x7f..=0x9f).contains(&cp)
        || ch.is_control()
        || matches!(
            cp,
            0x061c | 0x200e | 0x200f | 0x2028 | 0x2029 | 0x202a..=0x202e | 0x2066..=0x2069 | 0xfeff
        )
        || cp > 0xffff
    {
        return false;
    }
    true
}

/// Validate and normalize a Shrine preset name into UTF-16LE code units.
/// Enforces `encode_utf16().count() <= 32` and rejects NUL, C0/C1/control,
/// bidi formatting characters, and non-BMP characters (surrogates).
pub fn encode_preset_name_utf16(raw: &str) -> std::result::Result<(String, Vec<u16>), WriteError> {
    let trimmed = raw.trim_matches(' ');
    let mut units = Vec::with_capacity(PRESET_NAME_MAX_UTF16);
    for ch in trimmed.chars() {
        if !is_allowed_preset_name_char(ch) {
            return Err(WriteError::PresetNameInvalid);
        }
        let mut buf = [0u16; 2];
        let encoded = ch.encode_utf16(&mut buf);
        if encoded.len() != 1 {
            return Err(WriteError::PresetNameInvalid);
        }
        if units.len() >= PRESET_NAME_MAX_UTF16 {
            return Err(WriteError::PresetNameInvalid);
        }
        units.push(encoded[0]);
    }
    Ok((trimmed.to_owned(), units))
}

/// Re-validate stored UTF-16LE code units before writing into `0x2EF0..0x2F32`.
pub fn validate_preset_name_units(units: &[u16]) -> std::result::Result<String, WriteError> {
    if units.len() > PRESET_NAME_MAX_UTF16 {
        return Err(WriteError::PresetNameInvalid);
    }
    let mut out = String::with_capacity(units.len());
    for &u in units {
        if (0xd800..=0xdfff).contains(&u) {
            return Err(WriteError::PresetNameInvalid);
        }
        let ch = char::from_u32(u32::from(u)).ok_or(WriteError::PresetNameInvalid)?;
        if !is_allowed_preset_name_char(ch) {
            return Err(WriteError::PresetNameInvalid);
        }
        out.push(ch);
    }
    Ok(out)
}

/// Verify structural invariants of a freshly synthesized `0x80D0` Shrine preset slot.
pub fn validate_synthesized_preset(b: &[u8]) -> std::result::Result<(), WriteError> {
    if b.len() != STRIDE || b[0] != 1 {
        return Err(WriteError::Layout);
    }
    if word(b, PRESET_VERSION_OFFSET) != PRESET_VERSION_STAMP {
        return Err(WriteError::Layout);
    }
    for range in [
        1..4,
        0x2f32..0x2f34,
        PRESET_HEADER_RESERVED_START..PRESET_HEADER_RESERVED_END,
        0x39b0..0x3a98,
        0x4490..0x4578,
        PRESET_CORE_RESERVED_START..PRESET_CORE_RESERVED_END,
        PRESET_TAIL_RESERVED_START..PRESET_TAIL_RESERVED_END,
    ] {
        if b[range].iter().any(|&v| v != 0) {
            return Err(WriteError::Layout);
        }
    }
    let detail = preset(b)?;
    if detail.incomplete {
        return Err(WriteError::Layout);
    }
    Ok(())
}
type Result<T> = std::result::Result<T, Error>;
fn short(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from(short(b, i)) | (u32::from(short(b, i + 2)) << 16)
}
fn wide(b: &[u8], i: usize) -> u64 {
    u64::from(word(b, i)) | (u64::from(word(b, i + 4)) << 32)
}
pub fn header(b: &[u8]) -> Result<Header> {
    if b.len() != STRIDE || b[0] > 1 {
        return Err(Error::Layout);
    }
    let units: Vec<_> = (0..33)
        .map(|i| short(b, 0x2ef0 + i * 2))
        .take_while(|&v| v != 0)
        .collect();
    Ok(Header {
        occupied: b[0] == 1,
        level: word(b, 0x4dc0),
        utc_seconds: wide(b, 0x2ee8),
        name: if units.len() < 33 {
            String::from_utf16(&units).ok()
        } else {
            None
        },
    })
}
pub fn preset(b: &[u8]) -> Result<Detail> {
    let meta = header(b)?;
    let n = word(b, 0x7cc0) as usize;
    let p = word(b, 0x804c) as usize;
    if !meta.occupied || n > 2000 || p > 200 {
        return Err(Error::Layout);
    }
    let skills: Vec<_> = (0..n)
        .map(|i| std::array::from_fn(|j| short(b, 0x4de0 + i * 6 + j * 2)))
        .collect();
    let prestige: Vec<_> = (0..p)
        .map(|i| std::array::from_fn(|j| short(b, 0x7d2c + i * 4 + j * 2)))
        .collect();
    let mut keys = BTreeSet::new();
    if skills
        .iter()
        .any(|r: &[u16; 3]| r[0] == 0 || !keys.insert(r[0]))
    {
        return Err(Error::Field);
    }
    keys.clear();
    if prestige
        .iter()
        .any(|r: &[u16; 2]| r.contains(&0) || !keys.insert(r[0]))
        || (p < 200 && short(b, 0x7d2c + p * 4) != 0)
    {
        return Err(Error::Field);
    }
    let mut positions: [Option<Payload>; 30] = Default::default();
    for (i, position) in positions.iter_mut().enumerate() {
        let at = if i < 22 {
            0x2fb8 + 0xe8 * (i + i / 11)
        } else {
            0x4600 + 0xe8 * (i - 22)
        };
        if short(b, at) != 0 {
            *position = Some(Payload(
                b[at..at + 0xe8].try_into().map_err(|_| Error::Layout)?,
            ));
        }
    }
    // Spare records, unknown header bytes, unused lanes and both tails are never projected.
    let incomplete = meta.name.is_none()
        || [
            1..4,
            0x2f32..0x2f34,
            PRESET_HEADER_RESERVED_START..PRESET_HEADER_RESERVED_END,
            0x39b0..0x3a98,
            0x4490..0x4578,
            PRESET_CORE_RESERVED_START..PRESET_CORE_RESERVED_END,
            PRESET_TAIL_RESERVED_START..PRESET_TAIL_RESERVED_END,
            0x4de0 + n * 6..0x7cc0,
            0x7d2c + p * 4..0x804c,
        ]
        .iter()
        .any(|r| b[r.clone()].iter().any(|v| *v != 0))
        || [0x7cfc, 0x7d1c]
            .iter()
            .any(|&i| b[i..i + 16].iter().any(|v| *v != 0));
    Ok(Detail {
        level: meta.level,
        positions,
        incomplete,
        attributes: std::array::from_fn(|i| word(b, 0x4dc4 + i * 4)),
        guardians: [word(b, 0x45f8), word(b, 0x45fc)],
        shortcuts: std::array::from_fn(|i| short(b, 0x4578 + 2 * i)),
        quantities: Some(std::array::from_fn(|i| short(b, 0x45b8 + 2 * i))),
        config: Configuration {
            bindings: (0..0x1706).map(|i| short(b, 4 + i * 2)).collect(),
            controls: (0..27)
                .map(|i| [short(b, 0x2e10 + 8 * i), short(b, 0x2e12 + 8 * i)])
                .collect(),
            skills,
            prestige,
            allocations: (0..10).map(|i| word(b, 0x7cc4 + 4 * i)).collect(),
            benefits: [0, 1, 4, 5]
                .map(|i| (word(b, 0x7cec + i * 8), short(b, 0x7cf0 + i * 8)))
                .to_vec(),
        },
    })
}
pub fn bank(rows: &[u8], kind: Bank) -> Result<Vec<Local>> {
    let (stride, count) = match kind {
        Bank::Held => (240, 2500),
        Bank::Storage => (232, 4000),
        Bank::ScrollMain => (232, 400),
    };
    if rows.len() != stride * count {
        return Err(Error::Layout);
    }
    rows.chunks_exact(stride)
        .enumerate()
        .filter(|(_, r)| short(r, 0) != 0)
        .map(|(index, r)| {
            Ok(Local {
                bank: kind,
                index,
                payload: Payload(r[..232].try_into().map_err(|_| Error::Layout)?),
                worn: (kind == Bank::Held).then(|| [word(r, 232), word(r, 236)]),
            })
        })
        .collect()
}
impl ReadOnlySnapshot {
    pub fn resolve_active(&mut self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for row in &self.inventory {
            let id = row.payload.identity();
            if (matches!(id.0, 0 | u64::MAX) || !ids.insert(id))
                && self.coverage == Coverage::Complete
            {
                self.coverage = Coverage::IdentityConflicts;
            }
            if let Some(w) = row.worn {
                for (s, c) in w.into_iter().enumerate() {
                    // ScrollMain has its own index space and no Held backpointer.
                    if c != 17
                        && (!CODES[..10].iter().any(|&code| code as u32 == c)
                            || self.equipment[s].get(c as usize) != Some(&(row.index as u32)))
                    {
                        self.coverage.invalidate_active_links();
                    }
                }
            }
        }
        if self.current_style > 1
            || self.cores[8..] != [EMPTY; 2]
            || self.equipment.iter().any(|set| {
                set.iter()
                    .enumerate()
                    .any(|(i, v)| *v != EMPTY && !CODES.iter().any(|c| *c as usize == i))
            })
        {
            self.coverage.invalidate_active_links();
        }
        for i in 0..30 {
            let role = Role::at(i);
            let code = CODES[i % 11] as usize;
            let index = if i >= 22 {
                self.cores[i - 22]
            } else {
                self.equipment[i / 11][code]
            };
            if index == EMPTY {
                continue;
            }
            let bank = if role == Role::Scroll {
                Bank::ScrollMain
            } else {
                Bank::Held
            };
            let row = self
                .inventory
                .iter()
                .find(|r| r.bank == bank && r.index == index as usize)
                .ok_or(Error::Reference)?;
            if !row.payload.eligible(role)
                || role == Role::Equipment && row.worn.map(|w| w[i / 11]) != Some(code as u32)
            {
                self.coverage.invalidate_active_links();
            }
            self.active.positions[i] = Some(row.payload.clone());
        }
        Ok(())
    }
    /// A recipe can be counted by physical position. Binding a preset or
    /// active position additionally requires a single local serial owner.
    pub fn owns_unique_identity(&self, serial: u64) -> bool {
        self.coverage.all_banks_read()
            && !matches!(serial, 0 | u64::MAX)
            && self
                .inventory
                .iter()
                .filter(|row| row.payload.identity().0 == serial)
                .take(2)
                .count()
                == 1
    }

    pub fn bind(&self, item: &Payload, role: Role) -> Binding {
        let mut matches = self.inventory.iter().filter(|r| {
            r.payload.identity() == item.identity()
                && (r.bank == Bank::ScrollMain) == (role == Role::Scroll)
        });
        if item.identity().0 == 0 {
            return Binding::Unsupported;
        }
        let Some(r) = matches.next() else {
            return self.absence();
        };
        if matches.next().is_some() {
            return Binding::Ambiguous;
        }
        if r.payload.id() != item.id() || !r.payload.eligible(role) || item.key() != r.payload.key()
        {
            return Binding::Unsupported;
        }
        if r.bank == Bank::Storage {
            Binding::StorageOnly
        } else {
            Binding::SameSourceIdentity
        }
    }
    pub fn absence(&self) -> Binding {
        if self.coverage.all_banks_read() {
            Binding::Missing
        } else {
            Binding::UnverifiedCoverage
        }
    }
}
/// Each equality class is a complete bipartite graph. Only a forced edge or a
/// validated explicit choice can consume a target. A deficit is not absence.
pub fn assign(edges: &[Vec<usize>], choices: &[(usize, usize)]) -> Result<Vec<Option<usize>>> {
    let mut used = BTreeSet::new();
    let mut result = vec![None; edges.len()];
    for &(i, j) in choices {
        if !edges.get(i).is_some_and(|e| e.contains(&j)) || result[i].is_some() || !used.insert(j) {
            return Err(Error::Ambiguous);
        }
        result[i] = Some(j);
    }
    for (i, e) in edges.iter().enumerate() {
        if result[i].is_some() {
            continue;
        }
        let mut left = e.iter().filter(|j| !used.contains(*j));
        if let Some(&j) = left.next() {
            if left.next().is_none()
                && !edges
                    .iter()
                    .enumerate()
                    .any(|(k, other)| k != i && result[k].is_none() && other.contains(&j))
            {
                result[i] = Some(j);
                used.insert(j);
            }
        }
    }
    Ok(result)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Demand {
    Assigned(usize),
    Available(Vec<usize>),
    Exhausted,
    Absent,
}

pub fn resolve(edges: &[Vec<usize>], choices: &[(usize, usize)]) -> Result<Vec<Demand>> {
    let assigned = assign(edges, choices)?;
    let reserved: BTreeSet<_> = assigned.iter().flatten().copied().collect();
    Ok(edges
        .iter()
        .zip(assigned)
        .map(|(row, selected)| {
            if let Some(target) = selected {
                return Demand::Assigned(target);
            }
            if row.is_empty() {
                return Demand::Absent;
            }
            let available: Vec<_> = row
                .iter()
                .copied()
                .filter(|j| !reserved.contains(j))
                .take(30)
                .collect();
            if available.is_empty() {
                Demand::Exhausted
            } else {
                Demand::Available(available)
            }
        })
        .collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_worn_code_cannot_link_to_the_same_scroll_index() -> Result<()> {
        let mut held = Payload([0; 0xe8]);
        held.0[0] = 1;
        held.0[28] = 1;
        held.0[40] = 1;
        let mut scroll = Payload([0; 0xe8]);
        scroll.0[0] = 2;
        scroll.0[28] = 2;
        scroll.0[40] = 2;
        scroll.0[24..28].copy_from_slice(&SCROLL_EQUIPPABLE_FLAG.to_le_bytes());
        let mut view = ReadOnlySnapshot {
            headers: Vec::new(),
            active: Detail::default(),
            selected: None,
            inventory: vec![
                Local {
                    bank: Bank::Held,
                    index: 7,
                    payload: held,
                    worn: Some([17, 17]),
                },
                Local {
                    bank: Bank::ScrollMain,
                    index: 7,
                    payload: scroll,
                    worn: None,
                },
            ],
            coverage: Coverage::Complete,
            equipment: [[EMPTY; 17]; 2],
            cores: [EMPTY; 10],
            current_style: 0,
        };
        for style in 0..2 {
            view.equipment[style][Scroll as usize] = 7;
            view.inventory[0].worn = Some([17, 17]);
            view.coverage = Coverage::Complete;
            view.resolve_active()?;
            assert_eq!(view.coverage, Coverage::Complete);
            let mut worn = [17, 17];
            worn[style] = Scroll as u32;
            view.inventory[0].worn = Some(worn);
            view.resolve_active()?;
            assert_eq!(view.coverage, Coverage::ActiveConflicts);
            assert_eq!(view.absence(), Binding::Missing);
            assert!(!view.coverage.active_links_verified());
        }
        Ok(())
    }

    #[test]
    fn loadout_distinct_refs_do_not_reuse_targets() {
        let edges = [vec![1, 2], vec![1, 2]];
        assert_eq!(assign(&edges, &[]), Ok(vec![None, None]));
        assert_eq!(assign(&edges, &[(1, 1)]), Ok(vec![Some(2), Some(1)]));
        assert!(assign(&edges, &[(0, 1), (1, 1)]).is_err());
        assert!(PresetIndex::new(20).is_none());
    }
    #[test]
    fn loadout_remaining_demand_never_reuses_or_infers_absence() {
        use Demand::*;
        let one = [vec![1], vec![1], vec![]];
        assert_eq!(
            resolve(&one, &[]),
            Ok(vec![Available(vec![1]), Available(vec![1]), Absent])
        );
        assert_eq!(
            resolve(&one, &[(0, 1)]),
            Ok(vec![Assigned(1), Exhausted, Absent])
        );
        assert_eq!(
            resolve(&[vec![1, 2], vec![1, 2]], &[(1, 1)]),
            Ok(vec![Assigned(2), Assigned(1)])
        );
        let wide = vec![(0..31).collect(); 2];
        assert_eq!(
            resolve(&wide, &[(0, 0)]),
            Ok(vec![Assigned(0), Available((1..31).collect())])
        );
    }
    #[test]
    fn loadout_preset_bounds() {
        let mut b = vec![0; STRIDE];
        b[0] = 1;
        assert!(preset(&b).is_ok());
        b[0x804c] = 1;
        assert!(preset(&b).is_err());
        b[0x804c] = 0;
        b[0x7cc1] = 8;
        assert!(preset(&b).is_err());
        assert!(preset(&b[..STRIDE - 1]).is_err());
    }
    #[test]
    fn loadout_canonical_empty_and_copy_helpers() {
        let empty = empty_item_34885c();
        assert_eq!(empty[0x0f], 0x40);
        assert_eq!(empty[0x18], 0x02);
        assert_eq!(&empty[0x28..0x31], &[0xff; 9]);
        for k in 0..7 {
            let base = 0x34 + 0x18 * k;
            assert_eq!(&empty[base..base + 4], &[0; 4]);
            assert_eq!(&empty[base + 4..base + 8], &[0xff; 4]);
            assert_eq!(&empty[base + 8..base + 0x18], &[0; 16]);
        }
        let mut src = [0xa5u8; 0xe8];
        src[0x24..0x28].fill(0xff);
        src[0xe4..0xe8].fill(0xee);
        let mut dst = [0x11u8; 0xe8];
        assert!(copy_item_348550(&mut dst, &src).is_ok());
        assert_eq!(&dst[0x00..0x24], &[0xa5; 0x24]);
        assert_eq!(&dst[0x24..0x28], &[0; 4]);
        assert_eq!(&dst[0x28..0xe4], &[0xa5; 0xe4 - 0x28]);
        assert_eq!(&dst[0xe4..0xe8], &[0; 4]);
    }
    #[test]
    fn loadout_preset_name_validation_and_empty_slot_guard() {
        assert_eq!(
            encode_preset_name_utf16("  战斗准备 6  "),
            Ok((
                "战斗准备 6".to_owned(),
                "战斗准备 6".encode_utf16().collect()
            ))
        );
        assert_eq!(encode_preset_name_utf16(""), Ok((String::new(), vec![])));
        assert!(encode_preset_name_utf16(&"a".repeat(32)).is_ok());
        assert_eq!(
            encode_preset_name_utf16(&"a".repeat(33)),
            Err(WriteError::PresetNameInvalid)
        );
        for bad in [
            "a\0b",
            "a\nb",
            "a\tb",
            "a\u{007f}b",
            "a\u{0085}b",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{200f}b",
            "a\u{061c}b",
            "a\u{feff}b",
            "a\u{1f525}b",
        ] {
            assert_eq!(
                encode_preset_name_utf16(bad),
                Err(WriteError::PresetNameInvalid),
                "expected rejection for {bad:?}"
            );
        }
        assert_eq!(
            validate_preset_name_units(&[0xd83d]),
            Err(WriteError::PresetNameInvalid)
        );
        let mut slot = vec![0u8; STRIDE];
        assert!(is_empty_slot(&slot));
        slot[0x1000] = 1;
        assert!(!is_empty_slot(&slot));
        slot[0x1000] = 0;
        slot[0] = 1;
        assert!(!is_empty_slot(&slot));
    }
}
