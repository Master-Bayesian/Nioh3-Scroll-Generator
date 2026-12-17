//! PC 3.00.01, Steam 27377563. B1/B3 sites confirmed by read-only session 20261217_01.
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

/// All five offsets are relative to D = **(module + MANAGER).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Equipment,
    Held,
    Storehouse,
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
