//! Version-bound player resources with per-module decoupling. No game function is invoked.
use crate::character::{locate_roots, LiveEditOutcome, Roots};
pub use crate::error::PlayerResourceError;
use crate::error::RuntimeError;
use crate::inventory::InventoryMemory;
use crate::mutation::memory::TargetProcess;
use crate::player_build::PlayerBuild;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const INGOT_MAX: u64 = 9_999_999_999_999;
pub const FRAGMENTS_MAX: u64 = 999_999_999;
pub const GLORY_MAX: u64 = 2_000_000_000;
pub const ACCOUNT_RVA: u64 = 0x45b9e70;
pub const THRESHOLDS: [u64; 10] = [
    0, 1000, 3000, 6000, 10000, 15000, 21000, 30000, 42500, 60000,
];

// Exact PC 2.0.2.0 native sites, partitioned by module.
const PC202_INGOT_SITES: &[(u64, &[u8])] = &[
    (
        0x217f330,
        &[0x49, 0xb8, 0xff, 0x9f, 0x72, 0x4e, 0x18, 0x09, 0, 0],
    ),
    (0x217f34b, &[0x48, 0x8b, 0x01, 0x4c, 0x89, 0x40, 0x30, 0xc3]),
    (0x1e3b84c, &[0x48, 0x8b, 0x5f, 0x30]),
];
const PC202_FRAGMENTS_SITES: &[(u64, &[u8])] = &[
    (0x2154031, &[0xb9, 0xff, 0xc9, 0x9a, 0x3b]),
    (0x2154048, &[0x89, 0x4a, 0x20, 0xc3]),
    (0x1e1322e, &[0x48, 0x8b, 0x10, 0x48, 0x63, 0x42, 0x20]),
];
const PC202_GLORY_SITES: &[(u64, &[u8])] = &[
    (0x220a15a, &[0xb8, 0, 0x94, 0x35, 0x77]),
    (
        0x220a1ec,
        &[
            0x41, 0x8b, 0x86, 0x74, 0x12, 0x02, 0, 0x89, 0x81, 0xdc, 0x62, 0, 0,
        ],
    ),
];
const PC202_CLANS_SITES: &[(u64, &[u8])] = &[
    (0x2935edd, &[0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0]),
    (0x2935f41, &[0x48, 0x8b, 0x87, 0x80, 0x12, 0x02, 0]),
    (0x2935f79, &[0x48, 0x8b, 0x46, 0x10, 0x48, 0x03, 0xc3]),
    (
        0x2935f50,
        &[0x48, 0xb8, 0xdb, 0x34, 0xb6, 0xd7, 0x82, 0xde, 0x1b, 0x43],
    ),
];
const PC202_CLOCK_SITES: &[(u64, &[u8])] = &[
    (0x5a7064, &[0x48, 0x8b, 0x05, 0x8d, 0x14, 0x02, 0x04]),
    (0x5a7009, &[0x48, 0x6b, 0xc8, 0x64, 0x48, 0x2b, 0x4b, 0x08]),
];

// Preserved flat PC 2.0.2.0 site list for legacy reference and tests.
pub const SITES: &[(u64, &[u8])] = &[
    (
        0x217f330,
        &[0x49, 0xb8, 0xff, 0x9f, 0x72, 0x4e, 0x18, 0x09, 0, 0],
    ),
    (0x217f34b, &[0x48, 0x8b, 0x01, 0x4c, 0x89, 0x40, 0x30, 0xc3]),
    (0x2154031, &[0xb9, 0xff, 0xc9, 0x9a, 0x3b]),
    (0x2154048, &[0x89, 0x4a, 0x20, 0xc3]),
    (0x220a15a, &[0xb8, 0, 0x94, 0x35, 0x77]),
    (
        0x220a1ec,
        &[
            0x41, 0x8b, 0x86, 0x74, 0x12, 0x02, 0, 0x89, 0x81, 0xdc, 0x62, 0, 0,
        ],
    ),
    (0x2935edd, &[0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0]),
    (0x2935f41, &[0x48, 0x8b, 0x87, 0x80, 0x12, 0x02, 0]),
    (0x2935f79, &[0x48, 0x8b, 0x46, 0x10, 0x48, 0x03, 0xc3]),
    (0x1e1322e, &[0x48, 0x8b, 0x10, 0x48, 0x63, 0x42, 0x20]),
    (0x1e3b84c, &[0x48, 0x8b, 0x5f, 0x30]),
    (0x5a7064, &[0x48, 0x8b, 0x05, 0x8d, 0x14, 0x02, 0x04]),
    (0x5a7009, &[0x48, 0x6b, 0xc8, 0x64, 0x48, 0x2b, 0x4b, 0x08]),
    (
        0x2935f50,
        &[0x48, 0xb8, 0xdb, 0x34, 0xb6, 0xd7, 0x82, 0xde, 0x1b, 0x43],
    ),
];

// Exact PC 3.0.2.0 native sites, partitioned by module.
const PC30002_INGOT_SITES: &[(u64, &[u8])] = &[
    (
        0x2410758,
        &[
            0x49, 0xb8, 0xff, 0x9f, 0x72, 0x4e, 0x18, 0x09, 0x00, 0x00, 0x49, 0x3b, 0xd0, 0x7f,
            0x0c, 0x33,
        ],
    ),
    (
        0x2410773,
        &[
            0x48, 0x8b, 0x01, 0x4c, 0x89, 0x40, 0x30, 0xc3, 0xcc, 0x66, 0x89, 0x54, 0x24, 0x10,
            0x53, 0x48,
        ],
    ),
];
const PC30002_FRAGMENTS_SITES: &[(u64, &[u8])] = &[
    (
        0x23E3D59,
        &[
            0xb9, 0xff, 0xc9, 0x9a, 0x3b, 0x8b, 0xc1, 0x41, 0x2b, 0xc1, 0x44, 0x8b, 0x42, 0x20,
            0x44, 0x3b,
        ],
    ),
    (
        0x23E3D70,
        &[
            0x89, 0x4a, 0x20, 0xc3, 0x45, 0x85, 0xc9, 0x79, 0x1a, 0x4c, 0x8b, 0x01, 0x41, 0x8b,
            0xc9, 0xf7,
        ],
    ),
];
const PC30002_GLORY_SITES: &[(u64, &[u8])] = &[
    (
        0x248A798,
        &[
            0x4c, 0x8b, 0x0d, 0xe1, 0x1e, 0x46, 0x02, 0x4d, 0x85, 0xc9, 0x74, 0x58, 0x41, 0x8b,
            0x91, 0x74,
        ],
    ),
    (
        0x248A7C1,
        &[
            0xb8, 0x00, 0x94, 0x35, 0x77, 0x48, 0x3b, 0xd0, 0x48, 0x0f, 0x47, 0xd0, 0x41, 0x89,
            0x91, 0x74,
        ],
    ),
    (
        0x248A857,
        &[
            0x41, 0x8b, 0x8e, 0x74, 0x12, 0x02, 0x00, 0x4d, 0x8b, 0xc7, 0x49, 0x03, 0xcf, 0x48,
            0x3b, 0xc8,
        ],
    ),
    (
        0x248A7DE,
        &[
            0x4c, 0x89, 0x81, 0x38, 0x63, 0x00, 0x00, 0x48, 0x8b, 0x05, 0xe4, 0xa8, 0xa2, 0x02,
            0x48, 0x8b,
        ],
    ),
    (
        0x248A7F0,
        &[
            0x8b, 0x81, 0x74, 0x12, 0x02, 0x00, 0x89, 0x81, 0x44, 0x63, 0x00, 0x00, 0xc3, 0xcc,
            0xcc, 0xcc,
        ],
    ),
];
const PC30002_CLANS_SITES: &[(u64, &[u8])] = &[
    (
        0x2B7EE4D,
        &[
            0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0x00, 0x41, 0x39, 0x10, 0x74, 0x12, 0xff, 0xc0,
            0x49, 0xff,
        ],
    ),
    (
        0x2B7EE85,
        &[
            0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0x00, 0x41, 0x39, 0x10, 0x74, 0x12, 0xff, 0xc0,
            0x49, 0xff,
        ],
    ),
    (
        0x2B7EEF8,
        &[
            0x48, 0xb8, 0xdb, 0x34, 0xb6, 0xd7, 0x82, 0xde, 0x1b, 0x43, 0x48, 0xf7, 0xe1, 0x48,
            0xb8, 0xb7,
        ],
    ),
    (
        0x2B7EF21,
        &[
            0x48, 0x8b, 0x46, 0x10, 0x48, 0x03, 0xc3, 0xeb, 0x02, 0x33, 0xc0, 0x48, 0x8b, 0x5c,
            0x24, 0x30,
        ],
    ),
];
const PC30002_CLOCK_SITES: &[(u64, &[u8])] = &[(
    0x346200,
    &[
        0x48, 0x8b, 0x05, 0xe9, 0x4d, 0x5b, 0x04, 0x48, 0x85, 0xc0, 0x74, 0x07, 0x48, 0x05, 0xb0,
        0x06,
    ],
)];

// Exact PC 3.1.1.0 native sites, partitioned by module.
const PC30101_INGOT_SITES: &[(u64, &[u8])] = &[
    (
        0x2414364,
        &[
            0x49, 0xb8, 0xff, 0x9f, 0x72, 0x4e, 0x18, 0x09, 0x00, 0x00, 0x49, 0x3b, 0xd0, 0x7f,
            0x0c, 0x33,
        ],
    ),
    (
        0x241437F,
        &[
            0x48, 0x8b, 0x01, 0x4c, 0x89, 0x40, 0x30, 0xc3, 0xcc, 0x66, 0x89, 0x54, 0x24, 0x10,
            0x53, 0x48,
        ],
    ),
];
const PC30101_FRAGMENTS_SITES: &[(u64, &[u8])] = &[
    (
        0x23E792D,
        &[
            0xb9, 0xff, 0xc9, 0x9a, 0x3b, 0x8b, 0xc1, 0x41, 0x2b, 0xc1, 0x44, 0x8b, 0x42, 0x20,
            0x44, 0x3b,
        ],
    ),
    (
        0x23E7944,
        &[
            0x89, 0x4a, 0x20, 0xc3, 0x45, 0x85, 0xc9, 0x79, 0x1a, 0x4c, 0x8b, 0x01, 0x41, 0x8b,
            0xc9, 0xf7,
        ],
    ),
];
const PC30101_GLORY_SITES: &[(u64, &[u8])] = &[
    (
        0x248E3E4,
        &[
            0x4c, 0x8b, 0x0d, 0x85, 0x32, 0x46, 0x02, 0x4d, 0x85, 0xc9, 0x74, 0x58, 0x41, 0x8b,
            0x91, 0x74,
        ],
    ),
    (
        0x248E40D,
        &[
            0xb8, 0x00, 0x94, 0x35, 0x77, 0x48, 0x3b, 0xd0, 0x48, 0x0f, 0x47, 0xd0, 0x41, 0x89,
            0x91, 0x74,
        ],
    ),
    (
        0x248E4A3,
        &[
            0x41, 0x8b, 0x8e, 0x74, 0x12, 0x02, 0x00, 0x4d, 0x8b, 0xc7, 0x49, 0x03, 0xcf, 0x48,
            0x3b, 0xc8,
        ],
    ),
    (
        0x248E42A,
        &[
            0x4c, 0x89, 0x81, 0x40, 0x63, 0x00, 0x00, 0x48, 0x8b, 0x05, 0xa8, 0xbc, 0xa2, 0x02,
            0x48, 0x8b,
        ],
    ),
    (
        0x248E43C,
        &[
            0x8b, 0x81, 0x74, 0x12, 0x02, 0x00, 0x89, 0x81, 0x4c, 0x63, 0x00, 0x00, 0xc3, 0xcc,
            0xcc, 0xcc,
        ],
    ),
];
const PC30101_CLANS_SITES: &[(u64, &[u8])] = &[
    (
        0x2B82FE9,
        &[
            0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0x00, 0x41, 0x39, 0x10, 0x74, 0x12, 0xff, 0xc0,
            0x49, 0xff,
        ],
    ),
    (
        0x2B83021,
        &[
            0x4c, 0x8d, 0x81, 0x80, 0x13, 0x02, 0x00, 0x41, 0x39, 0x10, 0x74, 0x12, 0xff, 0xc0,
            0x49, 0xff,
        ],
    ),
    (
        0x2B83094,
        &[
            0x48, 0xb8, 0xdb, 0x34, 0xb6, 0xd7, 0x82, 0xde, 0x1b, 0x43, 0x48, 0xf7, 0xe1, 0x48,
            0xb8, 0xb7,
        ],
    ),
    (
        0x2B830BD,
        &[
            0x48, 0x8b, 0x46, 0x10, 0x48, 0x03, 0xc3, 0xeb, 0x02, 0x33, 0xc0, 0x48, 0x8b, 0x5c,
            0x24, 0x30,
        ],
    ),
];
const PC30101_CLOCK_SITES: &[(u64, &[u8])] = &[(
    0x3462A0,
    &[
        0x48, 0x8b, 0x05, 0x69, 0x9d, 0x5b, 0x04, 0x48, 0x85, 0xc0, 0x74, 0x07, 0x48, 0x05, 0xb0,
        0x06,
    ],
)];

struct PlayerOffsets {
    account: u64,
    clock_root: u64,
    clock_field: u64,
    thresholds: u64,
    sequence: u64,
    glory: u64,
    clan: u64,
    ingot_sites: &'static [(u64, &'static [u8])],
    fragments_sites: &'static [(u64, &'static [u8])],
    glory_sites: &'static [(u64, &'static [u8])],
    clans_sites: &'static [(u64, &'static [u8])],
    clock_sites: &'static [(u64, &'static [u8])],
}

impl PlayerOffsets {
    fn for_build(build: PlayerBuild) -> Self {
        match build {
            PlayerBuild::Pc202 => Self {
                account: ACCOUNT_RVA,
                clock_root: 0x45c84f8,
                clock_field: 0x6a8,
                thresholds: 0x3bdcb30,
                sequence: 0x62d0,
                glory: 0x62dc,
                clan: 0x62e0,
                ingot_sites: PC202_INGOT_SITES,
                fragments_sites: PC202_FRAGMENTS_SITES,
                glory_sites: PC202_GLORY_SITES,
                clans_sites: PC202_CLANS_SITES,
                clock_sites: PC202_CLOCK_SITES,
            },
            PlayerBuild::Pc30002 => Self {
                account: 0x48ec680,
                clock_root: 0x48faff0,
                clock_field: 0x6b0,
                thresholds: 0x3f00000,
                sequence: build.sequence_offset(),
                glory: build.glory_offset(),
                clan: build.clan_offset(),
                ingot_sites: PC30002_INGOT_SITES,
                fragments_sites: PC30002_FRAGMENTS_SITES,
                glory_sites: PC30002_GLORY_SITES,
                clans_sites: PC30002_CLANS_SITES,
                clock_sites: PC30002_CLOCK_SITES,
            },
            PlayerBuild::Pc30101 => Self {
                account: 0x48f1670,
                clock_root: 0x4900010,
                clock_field: 0x6b0,
                thresholds: 0x3f05020,
                sequence: build.sequence_offset(),
                glory: build.glory_offset(),
                clan: build.clan_offset(),
                ingot_sites: PC30101_INGOT_SITES,
                fragments_sites: PC30101_FRAGMENTS_SITES,
                glory_sites: PC30101_GLORY_SITES,
                clans_sites: PC30101_CLANS_SITES,
                clock_sites: PC30101_CLOCK_SITES,
            },
        }
    }

    #[cfg(any(test, feature = "test-fake"))]
    fn all_sites(&self) -> impl Iterator<Item = &(u64, &'static [u8])> {
        self.ingot_sites
            .iter()
            .chain(self.fragments_sites)
            .chain(self.glory_sites)
            .chain(self.clans_sites)
            .chain(self.clock_sites)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceModule {
    Ingot,
    Fragments,
    Glory,
    Clans,
}

impl ResourceModule {
    pub const ALL: [Self; 4] = [Self::Ingot, Self::Fragments, Self::Glory, Self::Clans];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ingot => "ingot",
            Self::Fragments => "fragments",
            Self::Glory => "glory",
            Self::Clans => "clans",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "ingot" => Some(Self::Ingot),
            "fragments" => Some(Self::Fragments),
            "glory" => Some(Self::Glory),
            "clans" => Some(Self::Clans),
            _ => None,
        }
    }

    pub fn for_field(field: &str) -> Option<Self> {
        match field {
            "ingot" => Some(Self::Ingot),
            "fragments" => Some(Self::Fragments),
            "glory" => Some(Self::Glory),
            "clan_rank" => Some(Self::Clans),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerResourceModuleReason {
    SignatureMismatch,
    ThresholdsMismatch,
    WrapperMismatch,
    AccountPointerInvalid,
    MemoryReadFailed,
    ValueOutOfRange,
    MirrorOutOfRange,
    GloryMirrorMismatch,
    UnknownCurrentClan,
    CurrentClanMirrorMismatch,
    CorruptedClanTable,
    ContributionOverflow,
    StateChangedWhileReading,
}

impl PlayerResourceModuleReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SignatureMismatch => "signature_mismatch",
            Self::ThresholdsMismatch => "thresholds_mismatch",
            Self::WrapperMismatch => "wrapper_mismatch",
            Self::AccountPointerInvalid => "account_pointer_invalid",
            Self::MemoryReadFailed => "memory_read_failed",
            Self::ValueOutOfRange => "value_out_of_range",
            Self::MirrorOutOfRange => "mirror_out_of_range",
            Self::GloryMirrorMismatch => "glory_mirror_mismatch",
            Self::UnknownCurrentClan => "unknown_current_clan",
            Self::CurrentClanMirrorMismatch => "current_clan_mirror_mismatch",
            Self::CorruptedClanTable => "corrupted_clan_table",
            Self::ContributionOverflow => "contribution_overflow",
            Self::StateChangedWhileReading => "state_changed_while_reading",
        }
    }

    pub fn into_error(self, module: ResourceModule) -> RuntimeError {
        let error = match self {
            Self::CurrentClanMirrorMismatch => PlayerResourceError::ClanMirrorMismatch,
            Self::GloryMirrorMismatch => PlayerResourceError::GloryDesync,
            Self::SignatureMismatch
            | Self::ThresholdsMismatch
            | Self::WrapperMismatch
            | Self::AccountPointerInvalid
            | Self::MemoryReadFailed
            | Self::ValueOutOfRange
            | Self::MirrorOutOfRange
            | Self::UnknownCurrentClan
            | Self::CorruptedClanTable
            | Self::ContributionOverflow
            | Self::StateChangedWhileReading => PlayerResourceError::ModuleUnavailable {
                module: module.as_str(),
                reason: self.as_str(),
            },
        };
        RuntimeError::PlayerResource(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GloryEditBlockReason {
    SequenceMismatch,
    MirrorMismatch,
}

impl GloryEditBlockReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SequenceMismatch => "sequence_mismatch",
            Self::MirrorMismatch => "mirror_mismatch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentClanState {
    Unaffiliated,
    Synced,
    RecordMissing,
    TenureClockUnavailable,
}

impl CurrentClanState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unaffiliated => "unaffiliated",
            Self::Synced => "synced",
            Self::RecordMissing => "record_missing",
            Self::TenureClockUnavailable => "tenure_clock_unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClanRowReadOnlyReason {
    TenureClockUnavailable,
}

impl ClanRowReadOnlyReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TenureClockUnavailable => "tenure_clock_unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockUnavailableReason {
    ClockPointerInvalid,
    ClockChangedWhileReading,
    ClockFrequencyInvalid,
    ClockArithmeticOutOfBounds,
    ClockPlatformUnsupported,
}

impl ClockUnavailableReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClockPointerInvalid => "clock_pointer_invalid",
            Self::ClockChangedWhileReading => "clock_changed_while_reading",
            Self::ClockFrequencyInvalid => "clock_frequency_invalid",
            Self::ClockArithmeticOutOfBounds => "clock_arithmetic_out_of_bounds",
            Self::ClockPlatformUnsupported => "clock_platform_unsupported",
        }
    }
}

fn bytes_mod(
    m: &dyn InventoryMemory,
    at: u64,
    n: usize,
) -> Result<Vec<u8>, PlayerResourceModuleReason> {
    let data = m
        .read(at, n)
        .map_err(|_| PlayerResourceModuleReason::MemoryReadFailed)?;
    if data.len() != n {
        return Err(PlayerResourceModuleReason::MemoryReadFailed);
    }
    Ok(data)
}

fn u32_mod(m: &dyn InventoryMemory, at: u64) -> Result<u32, PlayerResourceModuleReason> {
    let raw: [u8; 4] = bytes_mod(m, at, 4)?
        .try_into()
        .map_err(|_| PlayerResourceModuleReason::MemoryReadFailed)?;
    Ok(u32::from_le_bytes(raw))
}

fn u64_mod(m: &dyn InventoryMemory, at: u64) -> Result<u64, PlayerResourceModuleReason> {
    let raw: [u8; 8] = bytes_mod(m, at, 8)?
        .try_into()
        .map_err(|_| PlayerResourceModuleReason::MemoryReadFailed)?;
    Ok(u64::from_le_bytes(raw))
}

fn valid_pointer(value: u64) -> bool {
    (0x10000..=0x7fff_ffff_fff8).contains(&value) && value.is_multiple_of(8)
}

fn pointer_mod(
    m: &dyn InventoryMemory,
    at: u64,
    invalid_reason: PlayerResourceModuleReason,
) -> Result<u64, PlayerResourceModuleReason> {
    let value = u64_mod(m, at)?;
    if !valid_pointer(value) {
        return Err(invalid_reason);
    }
    Ok(value)
}

fn check_sites(
    m: &dyn InventoryMemory,
    sites: &[(u64, &[u8])],
) -> Result<(), PlayerResourceModuleReason> {
    let base = m.module_base();
    for (rva, expected) in sites {
        if bytes_mod(m, base + rva, expected.len())? != *expected {
            return Err(PlayerResourceModuleReason::SignatureMismatch);
        }
    }
    Ok(())
}

fn check_wrapper(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    owner: u64,
) -> Result<u64, PlayerResourceModuleReason> {
    let wrapper = pointer_mod(
        m,
        m.module_base() + build.wrapper_rva(),
        PlayerResourceModuleReason::WrapperMismatch,
    )?;
    let target = pointer_mod(m, wrapper, PlayerResourceModuleReason::WrapperMismatch)?;
    if target != owner {
        return Err(PlayerResourceModuleReason::WrapperMismatch);
    }
    Ok(wrapper)
}

fn locate_player_roots(m: &dyn InventoryMemory, build: PlayerBuild) -> Result<Roots, RuntimeError> {
    locate_roots(m, build.character_layout()).map_err(|err| {
        if let RuntimeError::InventoryChain { detail } = &err {
            if detail.contains("no character is loaded") {
                return RuntimeError::PlayerResource(PlayerResourceError::CharacterUnloaded);
            }
        }
        RuntimeError::PlayerResource(PlayerResourceError::LayoutUnavailable {
            detail: err.to_string(),
        })
    })
}

pub fn rank(effective: u64) -> usize {
    THRESHOLDS
        .iter()
        .rposition(|v| effective >= *v)
        .unwrap_or(0)
}

// Mirrors 0x2935F0C / 0x2B83094 exactly; keep raw clock units rather than assume a duration.
pub fn tenure_credit(now: u64, joined: u64) -> Result<u64, RuntimeError> {
    let delta = now.saturating_sub(joined);
    let first = ((u128::from(delta) * 0x431bde82d7b634dbu128) >> 82) as u64;
    let second = ((u128::from(first) * 0xc22e450672894ab7u128) >> 80) as u64;
    second.checked_mul(200).ok_or_else(|| {
        RuntimeError::PlayerResource(PlayerResourceError::ModuleUnavailable {
            module: ResourceModule::Clans.as_str(),
            reason: PlayerResourceModuleReason::ContributionOverflow.as_str(),
        })
    })
}

/// Exact parity with PC 3.1.1.0 `0x346238` (10 MHz fast path) and `0x1B62CBA`
/// (general positive QPC frequency fallback).
pub fn compute_clock_seconds(
    counter: i64,
    frequency: i64,
    anchor: i64,
    base: u32,
) -> Result<u64, ClockUnavailableReason> {
    if frequency <= 0 {
        return Err(ClockUnavailableReason::ClockFrequencyInvalid);
    }
    if counter < 0 {
        return Err(ClockUnavailableReason::ClockArithmeticOutOfBounds);
    }
    let qpc_ns: i128 = if frequency == 10_000_000 {
        i128::from(counter) * 100
    } else {
        let q = i128::from(counter) / i128::from(frequency);
        let r = i128::from(counter) % i128::from(frequency);
        q * 1_000_000_000 + (r * 1_000_000_000) / i128::from(frequency)
    };
    let delta_ns = qpc_ns - i128::from(anchor);
    if i64::try_from(delta_ns).is_err() {
        return Err(ClockUnavailableReason::ClockArithmeticOutOfBounds);
    }
    let seconds = delta_ns / 1_000_000_000 + i128::from(base);
    u64::try_from(seconds).map_err(|_| ClockUnavailableReason::ClockArithmeticOutOfBounds)
}

#[cfg(windows)]
fn clock_result(
    m: &dyn InventoryMemory,
    offsets: &PlayerOffsets,
) -> Result<u64, ClockUnavailableReason> {
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    let root = pointer_mod(
        m,
        m.module_base() + offsets.clock_root,
        PlayerResourceModuleReason::MemoryReadFailed,
    )
    .map_err(|_| ClockUnavailableReason::ClockPointerInvalid)?;
    let clock = pointer_mod(
        m,
        root + offsets.clock_field,
        PlayerResourceModuleReason::MemoryReadFailed,
    )
    .map_err(|_| ClockUnavailableReason::ClockPointerInvalid)?;
    let before =
        bytes_mod(m, clock, 16).map_err(|_| ClockUnavailableReason::ClockPointerInvalid)?;
    let mut counter: i64 = 0;
    let mut frequency: i64 = 0;
    if unsafe { QueryPerformanceCounter(&mut counter) } == 0
        || unsafe { QueryPerformanceFrequency(&mut frequency) } == 0
        || frequency <= 0
    {
        return Err(ClockUnavailableReason::ClockFrequencyInvalid);
    }
    if bytes_mod(m, clock, 16).ok().as_ref() != Some(&before) {
        return Err(ClockUnavailableReason::ClockChangedWhileReading);
    }
    let anchor_bytes: [u8; 8] = before[8..16]
        .try_into()
        .map_err(|_| ClockUnavailableReason::ClockArithmeticOutOfBounds)?;
    let base_bytes: [u8; 4] = before[..4]
        .try_into()
        .map_err(|_| ClockUnavailableReason::ClockArithmeticOutOfBounds)?;
    compute_clock_seconds(
        counter,
        frequency,
        i64::from_le_bytes(anchor_bytes),
        u32::from_le_bytes(base_bytes),
    )
}

#[cfg(not(windows))]
fn clock_result(_: &dyn InventoryMemory, _: &PlayerOffsets) -> Result<u64, ClockUnavailableReason> {
    Err(ClockUnavailableReason::ClockPlatformUnsupported)
}

#[derive(Clone, Copy, Debug)]
enum ClockSource {
    Live,
    #[cfg(any(test, feature = "test-fake"))]
    Fixed(u64),
    #[cfg(any(test, feature = "test-fake"))]
    Fail(ClockUnavailableReason),
}

impl ClockSource {
    fn resolve(
        self,
        m: &dyn InventoryMemory,
        offsets: &PlayerOffsets,
    ) -> Result<u64, ClockUnavailableReason> {
        match self {
            Self::Live => clock_result(m, offsets),
            #[cfg(any(test, feature = "test-fake"))]
            Self::Fixed(now) => Ok(now),
            #[cfg(any(test, feature = "test-fake"))]
            Self::Fail(reason) => Err(reason),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IngotOwnershipState {
    Owned,
    Absent,
    Unavailable,
}

impl IngotOwnershipState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owned => "owned",
            Self::Absent => "absent",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IngotOwnershipReason {
    HeldReadFailed,
    HeldFramingMismatch,
    HeldUnrecognizedItemFlags,
    StorageReadFailed,
    StorageFramingMismatch,
    StorageUnrecognizedItemFlags,
}

impl IngotOwnershipReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HeldReadFailed => "held_read_failed",
            Self::HeldFramingMismatch => "held_framing_mismatch",
            Self::HeldUnrecognizedItemFlags => "held_unrecognized_item_flags",
            Self::StorageReadFailed => "storage_read_failed",
            Self::StorageFramingMismatch => "storage_framing_mismatch",
            Self::StorageUnrecognizedItemFlags => "storage_unrecognized_item_flags",
        }
    }

    fn from_error(err: &crate::character::ItemArrayError) -> Self {
        use crate::character::{ItemArrayErrorKind as Kind, LiveItemContainer as Container};
        match (err.container, err.kind) {
            (Container::Held, Kind::ReadFailed) => Self::HeldReadFailed,
            (Container::Held, Kind::FramingMismatch) => Self::HeldFramingMismatch,
            (Container::Held, Kind::UnrecognizedItemFlags) => Self::HeldUnrecognizedItemFlags,
            (Container::Storage, Kind::ReadFailed) => Self::StorageReadFailed,
            (Container::Storage, Kind::FramingMismatch) => Self::StorageFramingMismatch,
            (Container::Storage, Kind::UnrecognizedItemFlags) => Self::StorageUnrecognizedItemFlags,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub address: u64,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IngotSnapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub owner: u64,
    wrapper: u64,
    pub value: u64,
    pub ingot_owned: bool,
    pub ingot_ownership_state: IngotOwnershipState,
    pub ingot_ownership_reason: Option<IngotOwnershipReason>,
}

impl IngotSnapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-player-module-v2:ingot:{self:?}"))
        )
    }

    pub fn json_module(&self) -> Value {
        json!({
            "status": "available",
            "snapshot_id": self.id(),
            "value": self.value.to_string(),
            "max": INGOT_MAX.to_string(),
            "ingot_owned": self.ingot_owned,
            "ingot_ownership_state": self.ingot_ownership_state.as_str(),
            "ingot_ownership_reason": self.ingot_ownership_reason.map(IngotOwnershipReason::as_str),
        })
    }

    pub fn plan(&self, clan: u32, value: u64) -> Result<(Self, Vec<Patch>), RuntimeError> {
        if clan != 0 || value > INGOT_MAX {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        match self.ingot_ownership_state {
            IngotOwnershipState::Owned => {}
            IngotOwnershipState::Absent => {
                return Err(RuntimeError::PlayerResource(
                    PlayerResourceError::IngotAbsent,
                ));
            }
            IngotOwnershipState::Unavailable => {
                return Err(RuntimeError::PlayerResource(
                    PlayerResourceError::IngotUnavailable,
                ));
            }
        }
        if value == self.value {
            return Err(RuntimeError::PlayerResource(PlayerResourceError::NoChange));
        }
        let mut next = self.clone();
        next.value = value;
        let patch = Patch {
            address: self.owner + 0x30,
            before: self.value.to_le_bytes().to_vec(),
            after: value.to_le_bytes().to_vec(),
        };
        Ok((next, vec![patch]))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentsSnapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub owner: u64,
    wrapper: u64,
    pub value: u64,
}

impl FragmentsSnapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-player-module-v2:fragments:{self:?}"))
        )
    }

    pub fn json_module(&self) -> Value {
        json!({
            "status": "available",
            "snapshot_id": self.id(),
            "value": self.value.to_string(),
            "max": FRAGMENTS_MAX.to_string(),
        })
    }

    pub fn plan(&self, clan: u32, value: u64) -> Result<(Self, Vec<Patch>), RuntimeError> {
        if clan != 0 || value > FRAGMENTS_MAX {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        if value == self.value {
            return Err(RuntimeError::PlayerResource(PlayerResourceError::NoChange));
        }
        let mut next = self.clone();
        next.value = value;
        let patch = Patch {
            address: self.owner + 0x20,
            before: self.value.to_le_bytes()[..4].to_vec(),
            after: value.to_le_bytes()[..4].to_vec(),
        };
        Ok((next, vec![patch]))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlorySnapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub owner: u64,
    wrapper: u64,
    account: u64,
    pub value: u64,
    pub player_glory: u64,
    pub sequence: u64,
    pub player_sequence: u64,
    pub edit_block_reason: Option<GloryEditBlockReason>,
}

impl GlorySnapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-player-module-v2:glory:{self:?}"))
        )
    }

    pub fn editable(&self) -> bool {
        self.edit_block_reason.is_none()
    }

    pub fn json_module(&self) -> Value {
        json!({
            "status": "available",
            "snapshot_id": self.id(),
            "value": self.value.to_string(),
            "max": GLORY_MAX.to_string(),
            "editable": self.editable(),
            "edit_block_reason": self.edit_block_reason.map(GloryEditBlockReason::as_str),
        })
    }

    pub fn plan(&self, clan: u32, value: u64) -> Result<(Self, Vec<Patch>), RuntimeError> {
        if clan != 0 || value > GLORY_MAX {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        if !self.editable() {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::GloryDesync,
            ));
        }
        if value == self.value && value == self.player_glory {
            return Err(RuntimeError::PlayerResource(PlayerResourceError::NoChange));
        }
        let mut next = self.clone();
        next.value = value;
        next.player_glory = value;
        let patches = vec![
            Patch {
                address: self.account + 0x21274,
                before: self.value.to_le_bytes()[..4].to_vec(),
                after: value.to_le_bytes()[..4].to_vec(),
            },
            Patch {
                address: self.owner + PlayerOffsets::for_build(self.build).glory,
                before: self.player_glory.to_le_bytes()[..4].to_vec(),
                after: value.to_le_bytes()[..4].to_vec(),
            },
        ];
        Ok((next, patches))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClanRow {
    pub id: u32,
    pub node: u64,
    pub stored: u64,
    pub tenure: Option<u64>,
    pub editable: bool,
    pub read_only_reason: Option<ClanRowReadOnlyReason>,
}

impl ClanRow {
    pub fn rank(&self) -> Option<usize> {
        self.tenure.map(|t| rank(self.stored.saturating_add(t)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClansSnapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub owner: u64,
    wrapper: u64,
    account: u64,
    pub current_clan_id: u32,
    pub current_clan_state: CurrentClanState,
    pub clock_reason: Option<ClockUnavailableReason>,
    pub joined: u64,
    pub clans: Vec<ClanRow>,
}

impl ClansSnapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-player-module-v2:clans:{self:?}"))
        )
    }

    pub fn json_module(&self) -> Value {
        json!({
            "status": "available",
            "snapshot_id": self.id(),
            "current_clan_id": self.current_clan_id,
            "current_clan_state": self.current_clan_state.as_str(),
            "clock_reason": self.clock_reason.map(ClockUnavailableReason::as_str),
            "clans": self.clans.iter().map(|c| json!({
                "clan_id": c.id,
                "rank": c.rank(),
                "stored": c.stored.to_string(),
                "tenure": c.tenure.map(|t| t.to_string()),
                "editable": c.editable,
                "read_only_reason": c.read_only_reason.map(ClanRowReadOnlyReason::as_str),
            })).collect::<Vec<_>>(),
        })
    }

    pub fn plan(&self, clan: u32, value: u64) -> Result<(Self, Vec<Patch>), RuntimeError> {
        if clan == 0 || clan > 50 || value >= 10 {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        let mut next = self.clone();
        let row =
            next.clans
                .iter_mut()
                .find(|c| c.id == clan)
                .ok_or(RuntimeError::PlayerResource(
                    PlayerResourceError::ClanRecordMissing,
                ))?;
        if !row.editable {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ClanClockUnavailable,
            ));
        }
        let tenure = row.tenure.ok_or(RuntimeError::PlayerResource(
            PlayerResourceError::ClanClockUnavailable,
        ))?;
        let target = THRESHOLDS[value as usize].saturating_sub(tenure);
        if rank(target.saturating_add(tenure)) != value as usize {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ClanTenureBlocksRank,
            ));
        }
        if row.rank() == Some(value as usize) {
            return Err(RuntimeError::PlayerResource(PlayerResourceError::NoChange));
        }
        if target == row.stored {
            return Err(RuntimeError::PlayerResource(PlayerResourceError::NoChange));
        }
        let patch = Patch {
            address: row.node + 0x10,
            before: row.stored.to_le_bytes().to_vec(),
            after: target.to_le_bytes().to_vec(),
        };
        row.stored = target;
        Ok((next, vec![patch]))
    }

    pub fn value(&self, clan: u32) -> Result<u64, RuntimeError> {
        let row = self
            .clans
            .iter()
            .find(|c| c.id == clan)
            .ok_or(RuntimeError::PlayerResource(
                PlayerResourceError::ClanRecordMissing,
            ))?;
        row.rank()
            .map(|r| r as u64)
            .ok_or(RuntimeError::PlayerResource(
                PlayerResourceError::ClanClockUnavailable,
            ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleSnapshot {
    Ingot(IngotSnapshot),
    Fragments(FragmentsSnapshot),
    Glory(GlorySnapshot),
    Clans(ClansSnapshot),
}

impl ModuleSnapshot {
    pub fn module(&self) -> ResourceModule {
        match self {
            Self::Ingot(_) => ResourceModule::Ingot,
            Self::Fragments(_) => ResourceModule::Fragments,
            Self::Glory(_) => ResourceModule::Glory,
            Self::Clans(_) => ResourceModule::Clans,
        }
    }

    pub fn pid(&self) -> u32 {
        match self {
            Self::Ingot(s) => s.pid,
            Self::Fragments(s) => s.pid,
            Self::Glory(s) => s.pid,
            Self::Clans(s) => s.pid,
        }
    }

    pub fn birth(&self) -> u64 {
        match self {
            Self::Ingot(s) => s.birth,
            Self::Fragments(s) => s.birth,
            Self::Glory(s) => s.birth,
            Self::Clans(s) => s.birth,
        }
    }

    pub fn build(&self) -> PlayerBuild {
        match self {
            Self::Ingot(s) => s.build,
            Self::Fragments(s) => s.build,
            Self::Glory(s) => s.build,
            Self::Clans(s) => s.build,
        }
    }

    pub fn id(&self) -> String {
        match self {
            Self::Ingot(s) => s.id(),
            Self::Fragments(s) => s.id(),
            Self::Glory(s) => s.id(),
            Self::Clans(s) => s.id(),
        }
    }

    pub fn plan(
        &self,
        field: &str,
        clan: u32,
        value: u64,
    ) -> Result<(Self, Vec<Patch>), RuntimeError> {
        if ResourceModule::for_field(field) != Some(self.module()) {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        match self {
            Self::Ingot(s) => {
                let (next, patches) = s.plan(clan, value)?;
                Ok((Self::Ingot(next), patches))
            }
            Self::Fragments(s) => {
                let (next, patches) = s.plan(clan, value)?;
                Ok((Self::Fragments(next), patches))
            }
            Self::Glory(s) => {
                let (next, patches) = s.plan(clan, value)?;
                Ok((Self::Glory(next), patches))
            }
            Self::Clans(s) => {
                let (next, patches) = s.plan(clan, value)?;
                Ok((Self::Clans(next), patches))
            }
        }
    }

    pub fn value(&self, field: &str, clan: u32) -> Result<u64, RuntimeError> {
        if ResourceModule::for_field(field) != Some(self.module()) {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::ValueOutOfRange,
            ));
        }
        match self {
            Self::Ingot(s) => Ok(s.value),
            Self::Fragments(s) => Ok(s.value),
            Self::Glory(s) => Ok(s.value),
            Self::Clans(s) => s.value(clan),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleReadState<T> {
    NotRequested,
    Unavailable(PlayerResourceModuleReason),
    Available(T),
}

impl<T> ModuleReadState<T> {
    pub fn as_available(&self) -> Option<&T> {
        match self {
            Self::Available(v) => Some(v),
            Self::NotRequested | Self::Unavailable(_) => None,
        }
    }

    pub fn unavailable_reason(&self) -> Option<PlayerResourceModuleReason> {
        match self {
            Self::Unavailable(r) => Some(*r),
            Self::NotRequested | Self::Available(_) => None,
        }
    }

    pub fn is_requested(&self) -> bool {
        !matches!(self, Self::NotRequested)
    }

    fn json_with(&self, render: impl FnOnce(&T) -> Value) -> Value {
        match self {
            Self::NotRequested => json!({ "status": "not_requested" }),
            Self::Unavailable(reason) => json!({
                "status": "unavailable",
                "reason_code": reason.as_str(),
            }),
            Self::Available(value) => render(value),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialSnapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub ingot: ModuleReadState<IngotSnapshot>,
    pub fragments: ModuleReadState<FragmentsSnapshot>,
    pub glory: ModuleReadState<GlorySnapshot>,
    pub clans: ModuleReadState<ClansSnapshot>,
}

impl PartialSnapshot {
    pub fn build(&self) -> PlayerBuild {
        self.build
    }

    pub fn id(&self) -> String {
        let requested = [
            self.ingot.is_requested(),
            self.fragments.is_requested(),
            self.glory.is_requested(),
            self.clans.is_requested(),
        ]
        .into_iter()
        .filter(|&r| r)
        .count();
        if requested == 1 {
            if let Some(s) = self.ingot.as_available() {
                return s.id();
            }
            if let Some(s) = self.fragments.as_available() {
                return s.id();
            }
            if let Some(s) = self.glory.as_available() {
                return s.id();
            }
            if let Some(s) = self.clans.as_available() {
                return s.id();
            }
        }
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-player-partial-v2:{self:?}"))
        )
    }

    pub fn module_snapshot(&self, module: ResourceModule) -> Option<ModuleSnapshot> {
        match module {
            ResourceModule::Ingot => self
                .ingot
                .as_available()
                .cloned()
                .map(ModuleSnapshot::Ingot),
            ResourceModule::Fragments => self
                .fragments
                .as_available()
                .cloned()
                .map(ModuleSnapshot::Fragments),
            ResourceModule::Glory => self
                .glory
                .as_available()
                .cloned()
                .map(ModuleSnapshot::Glory),
            ResourceModule::Clans => self
                .clans
                .as_available()
                .cloned()
                .map(ModuleSnapshot::Clans),
        }
    }

    pub fn json(&self) -> Value {
        let (ingot_val, ingot_owned, ingot_state, ingot_reason) = match &self.ingot {
            ModuleReadState::Available(s) => (
                s.value.to_string(),
                s.ingot_owned,
                s.ingot_ownership_state.as_str(),
                s.ingot_ownership_reason.map(IngotOwnershipReason::as_str),
            ),
            ModuleReadState::Unavailable(_) | ModuleReadState::NotRequested => {
                ("0".to_string(), false, "unavailable", None)
            }
        };
        let fragments_val = match &self.fragments {
            ModuleReadState::Available(s) => s.value.to_string(),
            ModuleReadState::Unavailable(_) | ModuleReadState::NotRequested => "0".to_string(),
        };
        let (glory_val, glory_editable) = match &self.glory {
            ModuleReadState::Available(s) => (s.value.to_string(), s.editable()),
            ModuleReadState::Unavailable(_) | ModuleReadState::NotRequested => {
                ("0".to_string(), false)
            }
        };
        let (current_clan_id, legacy_clans) = match &self.clans {
            ModuleReadState::Available(s) => (
                s.current_clan_id,
                s.clans
                    .iter()
                    .filter(|c| c.editable && c.tenure.is_some())
                    .filter_map(|c| {
                        let rank = c.rank()?;
                        let tenure = c.tenure?;
                        Some(json!({
                            "clan_id": c.id,
                            "rank": rank,
                            "stored": c.stored.to_string(),
                            "tenure": tenure.to_string(),
                        }))
                    })
                    .collect::<Vec<_>>(),
            ),
            ModuleReadState::Unavailable(_) | ModuleReadState::NotRequested => (0, Vec::new()),
        };

        json!({
            "player_resources": {
                "process_id": self.pid,
                "process_birth": self.birth.to_string(),
                "snapshot_id": self.id(),
                "experimental": true,
                "ingot_owned": ingot_owned,
                "ingot_ownership_state": ingot_state,
                "ingot_ownership_reason": ingot_reason,
                "ingot": ingot_val,
                "ingot_max": INGOT_MAX.to_string(),
                "fragments": fragments_val,
                "fragments_max": FRAGMENTS_MAX.to_string(),
                "glory": glory_val,
                "glory_max": GLORY_MAX.to_string(),
                "glory_editable": glory_editable,
                "current_clan_id": current_clan_id,
                "clans": legacy_clans,
                "modules": {
                    "ingot": self.ingot.json_with(IngotSnapshot::json_module),
                    "fragments": self.fragments.json_with(FragmentsSnapshot::json_module),
                    "glory": self.glory.json_with(GlorySnapshot::json_module),
                    "clans": self.clans.json_with(ClansSnapshot::json_module),
                },
            }
        })
    }
}

fn once_ingot(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    roots: Roots,
) -> Result<IngotSnapshot, PlayerResourceModuleReason> {
    let offsets = PlayerOffsets::for_build(build);
    check_sites(m, offsets.ingot_sites)?;
    let owner = roots.player;
    let wrapper = check_wrapper(m, build, owner)?;
    let value = u64_mod(m, owner + 0x30)?;
    if value > INGOT_MAX {
        return Err(PlayerResourceModuleReason::ValueOutOfRange);
    }
    let mut ingot_owned_found = false;
    let mut ingot_ownership_reason = None;
    for container in crate::character::LiveItemContainer::ALL {
        match crate::character::read_item_array_typed(m, roots, container) {
            Ok(array) => {
                ingot_owned_found |= array
                    .as_chunks::<{ crate::character::ITEM_RECORD_BYTES }>()
                    .0
                    .iter()
                    .any(|r| r[..2] == [0x4d, 0xdf]);
            }
            Err(error) => {
                ingot_ownership_reason = Some(IngotOwnershipReason::from_error(&error));
                break;
            }
        }
    }
    let ingot_ownership_state = match (ingot_ownership_reason, ingot_owned_found) {
        (Some(_), _) => IngotOwnershipState::Unavailable,
        (None, true) => IngotOwnershipState::Owned,
        (None, false) => IngotOwnershipState::Absent,
    };
    let ingot_owned = ingot_ownership_state == IngotOwnershipState::Owned;
    Ok(IngotSnapshot {
        pid: m.process().pid,
        birth: m.process().creation_filetime,
        build,
        owner,
        wrapper,
        value,
        ingot_owned,
        ingot_ownership_state,
        ingot_ownership_reason,
    })
}

fn once_fragments(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    roots: Roots,
) -> Result<FragmentsSnapshot, PlayerResourceModuleReason> {
    let offsets = PlayerOffsets::for_build(build);
    check_sites(m, offsets.fragments_sites)?;
    let owner = roots.player;
    let wrapper = check_wrapper(m, build, owner)?;
    let value = u64::from(u32_mod(m, owner + 0x20)?);
    if value > FRAGMENTS_MAX {
        return Err(PlayerResourceModuleReason::ValueOutOfRange);
    }
    Ok(FragmentsSnapshot {
        pid: m.process().pid,
        birth: m.process().creation_filetime,
        build,
        owner,
        wrapper,
        value,
    })
}

fn once_glory(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    roots: Roots,
) -> Result<GlorySnapshot, PlayerResourceModuleReason> {
    let offsets = PlayerOffsets::for_build(build);
    check_sites(m, offsets.glory_sites)?;
    let owner = roots.player;
    let wrapper = check_wrapper(m, build, owner)?;
    let account = pointer_mod(
        m,
        m.module_base() + offsets.account,
        PlayerResourceModuleReason::AccountPointerInvalid,
    )?;
    let value = u64::from(u32_mod(m, account + 0x21274)?);
    if value > GLORY_MAX {
        return Err(PlayerResourceModuleReason::ValueOutOfRange);
    }
    let player_glory = u64::from(u32_mod(m, owner + offsets.glory)?);
    if player_glory > GLORY_MAX {
        return Err(PlayerResourceModuleReason::MirrorOutOfRange);
    }
    if build == PlayerBuild::Pc202 && player_glory != value {
        return Err(PlayerResourceModuleReason::GloryMirrorMismatch);
    }
    let sequence = u64_mod(m, account + 0x21268)?;
    let player_sequence = u64_mod(m, owner + offsets.sequence)?;
    let edit_block_reason = if value != player_glory {
        Some(GloryEditBlockReason::MirrorMismatch)
    } else if sequence != player_sequence {
        Some(GloryEditBlockReason::SequenceMismatch)
    } else {
        None
    };
    Ok(GlorySnapshot {
        pid: m.process().pid,
        birth: m.process().creation_filetime,
        build,
        owner,
        wrapper,
        account,
        value,
        player_glory,
        sequence,
        player_sequence,
        edit_block_reason,
    })
}

fn once_clans(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    roots: Roots,
    clock_source: ClockSource,
) -> Result<ClansSnapshot, PlayerResourceModuleReason> {
    let offsets = PlayerOffsets::for_build(build);
    check_sites(m, offsets.clans_sites)?;
    for (index, threshold) in THRESHOLDS.iter().enumerate() {
        if u64_mod(m, m.module_base() + offsets.thresholds + index as u64 * 8)? != *threshold {
            return Err(PlayerResourceModuleReason::ThresholdsMismatch);
        }
    }
    let owner = roots.player;
    let wrapper = check_wrapper(m, build, owner)?;
    let account = pointer_mod(
        m,
        m.module_base() + offsets.account,
        PlayerResourceModuleReason::AccountPointerInvalid,
    )?;
    let current_clan = u32_mod(m, account + 0x21220)?;
    let player_clan = u32_mod(m, owner + offsets.clan)?;
    if current_clan > 50 || player_clan > 50 {
        return Err(PlayerResourceModuleReason::UnknownCurrentClan);
    }
    if player_clan != current_clan {
        return Err(PlayerResourceModuleReason::CurrentClanMirrorMismatch);
    }
    let joined = u64_mod(m, account + 0x21280)?;

    let mut raw_slots: Vec<(u32, u64, u64)> = Vec::new();
    for i in 0..60 {
        let node = account + 0x21380 + i * 32;
        let id = u32_mod(m, node)?;
        if id == 0 {
            continue;
        }
        if id > 50 || raw_slots.iter().any(|(existing, _, _)| *existing == id) {
            return Err(PlayerResourceModuleReason::CorruptedClanTable);
        }
        let stored = u64_mod(m, node + 0x10)?;
        raw_slots.push((id, node, stored));
    }

    let has_current_slot =
        current_clan != 0 && raw_slots.iter().any(|(id, _, _)| *id == current_clan);
    let (current_clan_state, clock_reason, current_tenure) = if current_clan == 0 {
        (CurrentClanState::Unaffiliated, None, None)
    } else if !has_current_slot {
        // Native 0x2493878 joins/switches a clan without allocating a 0x21380 slot.
        // Do not call clock(); return valid Rank-0 state with other existing clans editable.
        (CurrentClanState::RecordMissing, None, None)
    } else {
        check_sites(m, offsets.clock_sites)?;
        match clock_source.resolve(m, &offsets) {
            Ok(now) => {
                let tenure = tenure_credit(now, joined)
                    .map_err(|_| PlayerResourceModuleReason::ContributionOverflow)?;
                (CurrentClanState::Synced, None, Some(tenure))
            }
            Err(reason) => (CurrentClanState::TenureClockUnavailable, Some(reason), None),
        }
    };

    let mut clans = Vec::with_capacity(raw_slots.len());
    for (id, node, stored) in raw_slots {
        if id == current_clan {
            match current_tenure {
                Some(tenure) => {
                    if stored.checked_add(tenure).is_none() {
                        return Err(PlayerResourceModuleReason::ContributionOverflow);
                    }
                    clans.push(ClanRow {
                        id,
                        node,
                        stored,
                        tenure: Some(tenure),
                        editable: true,
                        read_only_reason: None,
                    });
                }
                None => {
                    clans.push(ClanRow {
                        id,
                        node,
                        stored,
                        tenure: None,
                        editable: false,
                        read_only_reason: Some(ClanRowReadOnlyReason::TenureClockUnavailable),
                    });
                }
            }
        } else {
            clans.push(ClanRow {
                id,
                node,
                stored,
                tenure: Some(0),
                editable: true,
                read_only_reason: None,
            });
        }
    }

    Ok(ClansSnapshot {
        pid: m.process().pid,
        birth: m.process().creation_filetime,
        build,
        owner,
        wrapper,
        account,
        current_clan_id: current_clan,
        current_clan_state,
        clock_reason,
        joined,
        clans,
    })
}

fn double_read<T: PartialEq>(
    m: &dyn InventoryMemory,
    expected_birth: u64,
    mut read_once: impl FnMut() -> Result<T, PlayerResourceModuleReason>,
) -> Result<T, PlayerResourceModuleReason> {
    let first = read_once()?;
    let second = read_once()?;
    let rechecked_birth = m
        .recheck_creation_filetime()
        .map_err(|_| PlayerResourceModuleReason::StateChangedWhileReading)?;
    if first != second || rechecked_birth != expected_birth {
        return Err(PlayerResourceModuleReason::StateChangedWhileReading);
    }
    Ok(first)
}

pub fn read_ingot(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<IngotSnapshot, RuntimeError> {
    let roots = locate_player_roots(m, build)?;
    let birth = m.process().creation_filetime;
    double_read(m, birth, || once_ingot(m, build, roots))
        .map_err(|r| r.into_error(ResourceModule::Ingot))
}

pub fn read_fragments(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<FragmentsSnapshot, RuntimeError> {
    let roots = locate_player_roots(m, build)?;
    let birth = m.process().creation_filetime;
    double_read(m, birth, || once_fragments(m, build, roots))
        .map_err(|r| r.into_error(ResourceModule::Fragments))
}

pub fn read_glory(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<GlorySnapshot, RuntimeError> {
    let roots = locate_player_roots(m, build)?;
    let birth = m.process().creation_filetime;
    double_read(m, birth, || once_glory(m, build, roots))
        .map_err(|r| r.into_error(ResourceModule::Glory))
}

pub fn read_clans(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<ClansSnapshot, RuntimeError> {
    read_clans_with_clock(m, build, ClockSource::Live)
}

fn read_clans_with_clock(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    clock_source: ClockSource,
) -> Result<ClansSnapshot, RuntimeError> {
    let roots = locate_player_roots(m, build)?;
    let birth = m.process().creation_filetime;
    double_read(m, birth, || once_clans(m, build, roots, clock_source))
        .map_err(|r| r.into_error(ResourceModule::Clans))
}

fn read_module_with_clock(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    module: ResourceModule,
    clock_source: ClockSource,
) -> Result<ModuleSnapshot, RuntimeError> {
    match module {
        ResourceModule::Ingot => read_ingot(m, build).map(ModuleSnapshot::Ingot),
        ResourceModule::Fragments => read_fragments(m, build).map(ModuleSnapshot::Fragments),
        ResourceModule::Glory => read_glory(m, build).map(ModuleSnapshot::Glory),
        ResourceModule::Clans => {
            read_clans_with_clock(m, build, clock_source).map(ModuleSnapshot::Clans)
        }
    }
}

pub fn read_module(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    module: ResourceModule,
) -> Result<ModuleSnapshot, RuntimeError> {
    read_module_with_clock(m, build, module, ClockSource::Live)
}

fn snapshot_modules_with_clock(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    modules: &[ResourceModule],
    clock_source: ClockSource,
) -> Result<PartialSnapshot, RuntimeError> {
    let roots = locate_player_roots(m, build)?;
    let proc = m.process();
    let mut ingot = ModuleReadState::NotRequested;
    let mut fragments = ModuleReadState::NotRequested;
    let mut glory = ModuleReadState::NotRequested;
    let mut clans = ModuleReadState::NotRequested;

    for &module in modules {
        match module {
            ResourceModule::Ingot => {
                ingot = match double_read(m, proc.creation_filetime, || once_ingot(m, build, roots))
                {
                    Ok(s) => ModuleReadState::Available(s),
                    Err(r) => ModuleReadState::Unavailable(r),
                };
            }
            ResourceModule::Fragments => {
                fragments = match double_read(m, proc.creation_filetime, || {
                    once_fragments(m, build, roots)
                }) {
                    Ok(s) => ModuleReadState::Available(s),
                    Err(r) => ModuleReadState::Unavailable(r),
                };
            }
            ResourceModule::Glory => {
                glory = match double_read(m, proc.creation_filetime, || once_glory(m, build, roots))
                {
                    Ok(s) => ModuleReadState::Available(s),
                    Err(r) => ModuleReadState::Unavailable(r),
                };
            }
            ResourceModule::Clans => {
                clans = match double_read(m, proc.creation_filetime, || {
                    once_clans(m, build, roots, clock_source)
                }) {
                    Ok(s) => ModuleReadState::Available(s),
                    Err(r) => ModuleReadState::Unavailable(r),
                };
            }
        }
    }

    Ok(PartialSnapshot {
        pid: proc.pid,
        birth: proc.creation_filetime,
        build,
        ingot,
        fragments,
        glory,
        clans,
    })
}

pub fn snapshot_modules(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    modules: &[ResourceModule],
) -> Result<PartialSnapshot, RuntimeError> {
    snapshot_modules_with_clock(m, build, modules, ClockSource::Live)
}

pub fn apply_module(
    m: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    before: &ModuleSnapshot,
    field: &str,
    clan: u32,
    value: u64,
) -> LiveEditOutcome {
    apply_module_read(m, writer, before, field, clan, value, &|| {
        read_module(m, before.build(), before.module())
    })
}

fn apply_module_read(
    m: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    before: &ModuleSnapshot,
    field: &str,
    clan: u32,
    value: u64,
    read: &dyn Fn() -> Result<ModuleSnapshot, RuntimeError>,
) -> LiveEditOutcome {
    let prepared = (|| -> Result<(ModuleSnapshot, Vec<Patch>), RuntimeError> {
        let (next, patches) = before.plan(field, clan, value)?;
        if writer.pid() != before.pid()
            || writer.creation_filetime()? != Some(before.birth())
            || writer.exited()?
            || read()? != *before
        {
            return Err(RuntimeError::PlayerResource(
                PlayerResourceError::SnapshotStale,
            ));
        }
        Ok((next, patches))
    })();
    let (next, patches) = match prepared {
        Ok(p) => p,
        Err(RuntimeError::PlayerResource(pr)) => {
            return LiveEditOutcome::Rejected(format!("{}: {}", pr.code(), pr));
        }
        Err(e) => return LiveEditOutcome::Rejected(e.to_string()),
    };
    for patch in patches {
        // Recheck each target before dispatch; after any attempted write, every
        // failure is uncertain, including a partial multi-field Glory update.
        if bytes_mod(m, patch.address, patch.before.len())
            .ok()
            .as_ref()
            != Some(&patch.before)
        {
            return LiveEditOutcome::Uncertain("Resource target changed during write".into());
        }
        if let Err(e) = writer.write(patch.address, &patch.after) {
            return LiveEditOutcome::Uncertain(e.to_string());
        }
    }
    match read() {
        Ok(actual) if actual == next => LiveEditOutcome::Verified,
        _ => {
            LiveEditOutcome::Uncertain("Resource readback differs; check recorded operation".into())
        }
    }
}

/// Legacy pre-0.8.26 full-snapshot identity reconstruction for recovering
/// pre-0.8.26 receipts that lack `"scope": "module"`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LegacyClan {
    id: u32,
    node: u64,
    stored: u64,
    tenure: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LegacySnapshot {
    pid: u32,
    birth: u64,
    build: PlayerBuild,
    owner: u64,
    wrapper: u64,
    account: u64,
    ingot: u64,
    fragments: u64,
    glory: u64,
    current_clan: u32,
    joined: u64,
    sequence: u64,
    player_sequence: u64,
    player_glory: u64,
    clans: Vec<LegacyClan>,
    ingot_owned: bool,
    ingot_ownership_state: IngotOwnershipState,
    ingot_ownership_reason: Option<IngotOwnershipReason>,
}

/// Computes the exact pre-0.8.26 full-snapshot SHA-256 digest when all 4 modules
/// are available and every legacy invariant holds. Returns `None` if any legacy
/// invariant is unmet so legacy receipt recovery never falsely matches.
pub fn legacy_snapshot_id(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<Option<(u32, u64, String)>, RuntimeError> {
    let partial = snapshot_modules(m, build, &ResourceModule::ALL)?;
    Ok(partial_to_legacy_id(&partial))
}

fn partial_to_legacy_id(partial: &PartialSnapshot) -> Option<(u32, u64, String)> {
    let ingot = partial.ingot.as_available()?;
    let fragments = partial.fragments.as_available()?;
    let glory = partial.glory.as_available()?;
    let clans = partial.clans.as_available()?;
    if matches!(
        clans.current_clan_state,
        CurrentClanState::RecordMissing | CurrentClanState::TenureClockUnavailable
    ) {
        return None;
    }
    let mut legacy_clans = Vec::with_capacity(clans.clans.len());
    for row in &clans.clans {
        let tenure = row.tenure?;
        legacy_clans.push(LegacyClan {
            id: row.id,
            node: row.node,
            stored: row.stored,
            tenure,
        });
    }
    let legacy = LegacySnapshot {
        pid: partial.pid,
        birth: partial.birth,
        build: partial.build,
        owner: ingot.owner,
        wrapper: ingot.wrapper,
        account: glory.account,
        ingot: ingot.value,
        fragments: fragments.value,
        glory: glory.value,
        current_clan: clans.current_clan_id,
        joined: clans.joined,
        sequence: glory.sequence,
        player_sequence: glory.player_sequence,
        player_glory: glory.player_glory,
        clans: legacy_clans,
        ingot_owned: ingot.ingot_owned,
        ingot_ownership_state: ingot.ingot_ownership_state,
        ingot_ownership_reason: ingot.ingot_ownership_reason,
    };
    // Exact legacy Debug format matched `Snapshot { ... }` and `Clan { ... }`.
    let formatted = format!("{legacy:?}")
        .replacen("LegacySnapshot", "Snapshot", 1)
        .replace("LegacyClan", "Clan");
    Some((
        partial.pid,
        partial.birth,
        format!("{:x}", Sha256::digest(formatted)),
    ))
}

#[cfg(any(test, feature = "test-fake"))]
pub fn snapshot_modules_at(
    m: &dyn InventoryMemory,
    now: u64,
    build: PlayerBuild,
    modules: &[ResourceModule],
) -> Result<PartialSnapshot, RuntimeError> {
    snapshot_modules_with_clock(m, build, modules, ClockSource::Fixed(now))
}

#[cfg(any(test, feature = "test-fake"))]
pub fn snapshot_modules_with_clock_error(
    m: &dyn InventoryMemory,
    reason: ClockUnavailableReason,
    build: PlayerBuild,
    modules: &[ResourceModule],
) -> Result<PartialSnapshot, RuntimeError> {
    snapshot_modules_with_clock(m, build, modules, ClockSource::Fail(reason))
}

#[cfg(any(test, feature = "test-fake"))]
pub fn read_module_at(
    m: &dyn InventoryMemory,
    now: u64,
    build: PlayerBuild,
    module: ResourceModule,
) -> Result<ModuleSnapshot, RuntimeError> {
    read_module_with_clock(m, build, module, ClockSource::Fixed(now))
}

#[cfg(any(test, feature = "test-fake"))]
pub fn read_module_with_clock_error(
    m: &dyn InventoryMemory,
    reason: ClockUnavailableReason,
    build: PlayerBuild,
    module: ResourceModule,
) -> Result<ModuleSnapshot, RuntimeError> {
    read_module_with_clock(m, build, module, ClockSource::Fail(reason))
}

#[cfg(any(test, feature = "test-fake"))]
pub fn apply_module_at(
    m: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    before: &ModuleSnapshot,
    field: &str,
    clan: u32,
    value: u64,
    now: u64,
) -> LiveEditOutcome {
    apply_module_read(m, writer, before, field, clan, value, &|| {
        read_module_at(m, now, before.build(), before.module())
    })
}

#[cfg(any(test, feature = "test-fake"))]
pub fn apply_module_with_clock_error(
    m: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    before: &ModuleSnapshot,
    field: &str,
    clan: u32,
    value: u64,
    reason: ClockUnavailableReason,
) -> LiveEditOutcome {
    apply_module_read(m, writer, before, field, clan, value, &|| {
        read_module_with_clock_error(m, reason, before.build(), before.module())
    })
}

#[cfg(any(test, feature = "test-fake"))]
pub fn snapshot_at(
    m: &dyn InventoryMemory,
    now: u64,
    build: PlayerBuild,
) -> Result<PartialSnapshot, RuntimeError> {
    snapshot_modules_at(m, now, build, &ResourceModule::ALL)
}

#[cfg(any(test, feature = "test-fake"))]
pub fn legacy_snapshot_id_at(
    m: &dyn InventoryMemory,
    now: u64,
    build: PlayerBuild,
) -> Result<Option<(u32, u64, String)>, RuntimeError> {
    let partial = snapshot_modules_at(m, now, build, &ResourceModule::ALL)?;
    Ok(partial_to_legacy_id(&partial))
}

#[cfg(any(test, feature = "test-fake"))]
#[path = "player_resources/tests.rs"]
pub mod test_fixture;
