//! PC 3.00.01 (Steam 27377563), PC 3.00.02 (Steam 27435997), and PC 3.01.01 (Steam 27649325) runtime constants.
pub const DISPLAY: &str = "PC v3.00.01";
pub const VERSION: &str = "3.0.1.0";
pub const SHA256: &str = "C1FF753823564C55EFF9C5615737488EC62873B7BEEA64414E8E4A89508E2890";
pub const MANAGER: u64 = 0x4EB3DA0;
pub const PLAYER: u64 = 0x4EB40C0;
pub const PLAYER_VTABLE: u64 = 0x4356FA8;
pub const DISPATCH_OWNER: u64 = 0x4EBC160;
pub const ENTITLEMENT: u64 = 0x4EBC970;
pub const EQUIPMENT_MODE: u64 = 0x4A3BB80;
pub const EQUIPMENT_INDEX: u64 = 0x23B4E8;
/// cmp byte ptr [rbp+0x180], bl at 0x582D4A. BL is zero.
pub const FIFTH_ARGUMENT_SITE: u64 = 0xB46;
pub const FIFTH_ARGUMENT_COMPARE: [u8; 6] = [0x38, 0x9D, 0x80, 1, 0, 0];
pub const EQUIPMENT_LEVEL_CAP: u32 = 200;
pub const CAPACITY_GETTER: u64 = 0x236E4E8;
pub const CAPACITY_SIGNATURE: [u8; 5] = [0x48, 0x89, 0x5C, 0x24, 0x18];
pub const MENU_METHODS: [u64; 8] = [
    0x1F1440C, 0x1F35250, 0xB23EF0, 0x1F2FA50, 0x1F6A578, 0x982C10, 0x7C6AD0, 0x1F283CC,
];

pub const V30002_DISPLAY: &str = "PC v3.00.02";
pub const V30002_VERSION: &str = "3.0.2.0";
pub const V30002_SHA256: &str = "1756A19A31BAD186C96E5E2FBEFD4513AEAAA83A428CCA127B1E742ADA4C19F2";
pub const V30002_MANAGER: u64 = 0x4EB4DA0;
pub const V30002_PLAYER: u64 = 0x4EB50C0;
pub const V30002_PLAYER_VTABLE: u64 = 0x4357FE8;
pub const V30002_DISPATCH_OWNER: u64 = 0x4EBD160;
pub const V30002_ENTITLEMENT: u64 = 0x4EBD970;
pub const V30002_EQUIPMENT_MODE: u64 = 0x4A3CB80;
pub const V30002_CAPACITY_GETTER: u64 = 0x236FA14;
pub const V30002_MENU_METHODS: [u64; 8] = [
    0x1F15698, 0x1F364DC, 0xB23EF0, 0x1F30CDC, 0x1F6B804, 0x982C10, 0x7C6AD0, 0x1F29658,
];

pub const V30101_DISPLAY: &str = "PC v3.01.01";
pub const V30101_VERSION: &str = "3.1.1.0";
pub const V30101_SHA256: &str = "0C72E515813D2DA37F52497D124803A3172E9D3B2829075795505C81C40A5F06";
pub const V30101_MANAGER: u64 = 0x4EB9DB0;
pub const V30101_PLAYER: u64 = 0x4EBA0D0;
pub const V30101_PLAYER_VTABLE: u64 = 0x435CFD8;
pub const V30101_DISPATCH_OWNER: u64 = 0x4EC2170;
pub const V30101_ENTITLEMENT: u64 = 0x4EC2980;
pub const V30101_EQUIPMENT_MODE: u64 = 0x4A41B90;
pub const V30101_CAPACITY_GETTER: u64 = 0x23735D8;
pub const V30101_MENU_METHODS: [u64; 8] = [
    0x1F19A18, 0x1F3A85C, 0xB240D0, 0x1F3505C, 0x1F6FB84, 0x9842E0, 0x7C88A0, 0x1F2D9D8,
];

/// Pinned PC 3.x executable build selected by version, tuple, or display string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pc3Build {
    V30001,
    V30002,
    V30101,
}

impl Pc3Build {
    pub fn from_version(version: &str) -> Option<Self> {
        match version {
            VERSION => Some(Self::V30001),
            V30002_VERSION => Some(Self::V30002),
            V30101_VERSION => Some(Self::V30101),
            _ => None,
        }
    }

    pub const fn from_tuple(version: (u16, u16, u16, u16)) -> Option<Self> {
        match version {
            (3, 0, 1, 0) => Some(Self::V30001),
            (3, 0, 2, 0) => Some(Self::V30002),
            (3, 1, 1, 0) => Some(Self::V30101),
            _ => None,
        }
    }

    pub fn from_display(display: &str) -> Option<Self> {
        match display {
            DISPLAY => Some(Self::V30001),
            V30002_DISPLAY => Some(Self::V30002),
            V30101_DISPLAY => Some(Self::V30101),
            _ => None,
        }
    }

    pub const fn version(self) -> &'static str {
        match self {
            Self::V30001 => VERSION,
            Self::V30002 => V30002_VERSION,
            Self::V30101 => V30101_VERSION,
        }
    }

    pub const fn display(self) -> &'static str {
        match self {
            Self::V30001 => DISPLAY,
            Self::V30002 => V30002_DISPLAY,
            Self::V30101 => V30101_DISPLAY,
        }
    }

    pub const fn profile_id(self) -> &'static str {
        match self {
            Self::V30001 => "pc_v3_00_01",
            Self::V30002 => "pc_v3_00_02",
            Self::V30101 => "pc_v3_01_01",
        }
    }

    pub const fn sha256(self) -> &'static str {
        match self {
            Self::V30001 => SHA256,
            Self::V30002 => V30002_SHA256,
            Self::V30101 => V30101_SHA256,
        }
    }

    pub const fn manager(self) -> u64 {
        match self {
            Self::V30001 => MANAGER,
            Self::V30002 => V30002_MANAGER,
            Self::V30101 => V30101_MANAGER,
        }
    }

    pub const fn player(self) -> u64 {
        match self {
            Self::V30001 => PLAYER,
            Self::V30002 => V30002_PLAYER,
            Self::V30101 => V30101_PLAYER,
        }
    }

    pub const fn player_vtable(self) -> u64 {
        match self {
            Self::V30001 => PLAYER_VTABLE,
            Self::V30002 => V30002_PLAYER_VTABLE,
            Self::V30101 => V30101_PLAYER_VTABLE,
        }
    }

    pub const fn dispatch_owner(self) -> u64 {
        match self {
            Self::V30001 => DISPATCH_OWNER,
            Self::V30002 => V30002_DISPATCH_OWNER,
            Self::V30101 => V30101_DISPATCH_OWNER,
        }
    }

    pub const fn entitlement(self) -> u64 {
        match self {
            Self::V30001 => ENTITLEMENT,
            Self::V30002 => V30002_ENTITLEMENT,
            Self::V30101 => V30101_ENTITLEMENT,
        }
    }

    pub const fn equipment_mode(self) -> u64 {
        match self {
            Self::V30001 => EQUIPMENT_MODE,
            Self::V30002 => V30002_EQUIPMENT_MODE,
            Self::V30101 => V30101_EQUIPMENT_MODE,
        }
    }

    pub const fn capacity_getter(self) -> u64 {
        match self {
            Self::V30001 => CAPACITY_GETTER,
            Self::V30002 => V30002_CAPACITY_GETTER,
            Self::V30101 => V30101_CAPACITY_GETTER,
        }
    }

    pub const fn menu_methods(self) -> [u64; 8] {
        match self {
            Self::V30001 => MENU_METHODS,
            Self::V30002 => V30002_MENU_METHODS,
            Self::V30101 => V30101_MENU_METHODS,
        }
    }

    pub const fn menu_detail_read(self) -> u64 {
        match self {
            Self::V30001 => 0x2525DC7,
            Self::V30002 => 0x25272F3,
            Self::V30101 => 0x252AFE7,
        }
    }

    pub const fn menu_owner_slot(self) -> u64 {
        match self {
            Self::V30001 => 0x48F9F90,
            Self::V30002 => 0x48FAFA0,
            Self::V30101 => 0x48FFFC0,
        }
    }

    pub const fn menu_registry(self) -> u64 {
        match self {
            Self::V30001 => 0x48FAC90,
            Self::V30002 => 0x48FBC90,
            Self::V30101 => 0x4900CB0,
        }
    }

    pub const fn menu_registry_vtable_slot(self) -> u64 {
        match self {
            Self::V30001 => 0x48FAC80,
            Self::V30002 => 0x48FBC80,
            Self::V30101 => 0x4900CA0,
        }
    }

    pub const fn menu_registry_vtable(self) -> u64 {
        match self {
            Self::V30001 => 0x435F978,
            Self::V30002 => 0x43609A8,
            Self::V30101 => 0x43659A0,
        }
    }

    pub const fn menu_vtable(self) -> u64 {
        match self {
            Self::V30001 => 0x4336230,
            Self::V30002 => 0x4336B80,
            Self::V30101 => 0x433C268,
        }
    }

    pub const fn menu_parent_vtable(self) -> u64 {
        match self {
            Self::V30001 => 0x434ABF8,
            Self::V30002 => 0x434BFB8,
            Self::V30101 => 0x4350FA8,
        }
    }

    pub const fn menu_parent_vt_128(self) -> u64 {
        match self {
            Self::V30001 | Self::V30002 => 0x325140,
            Self::V30101 => 0x3251E0,
        }
    }

    pub const fn menu_parent_vt_b0(self) -> u64 {
        match self {
            Self::V30001 => 0x21C50D4,
            Self::V30002 => 0x21C6600,
            Self::V30101 => 0x21CA1DC,
        }
    }
}

pub fn is_pc3_version(version: &str) -> bool {
    Pc3Build::from_version(version).is_some()
}

pub fn is_pc3_display(display: &str) -> bool {
    Pc3Build::from_display(display).is_some()
}

/// All five offsets are relative to D = **(module + MANAGER).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Equipment,
    Held,
    Storehouse,
    /// Stored consumables and materials. Kept under its historical name for
    /// callers; Storehouse is the distinct 4000-record equipment array.
    ScrollAux,
    ScrollMain,
}
impl Container {
    pub const fn layout(self) -> (u64, usize, usize) {
        match self {
            Self::Equipment => (0x10, 0xF0, 2500),
            Self::Held => (0x927D8, 0xE8, 1500),
            Self::Storehouse => (0xE7740, 0xE8, 4000),
            Self::ScrollAux => (0x1CA048, 0xE8, 400),
            Self::ScrollMain => (0x224A60, 0xE8, 400),
        }
    }
}
