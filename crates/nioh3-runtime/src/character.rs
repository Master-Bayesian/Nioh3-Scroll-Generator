//! Live character currencies and owned equipment for PC v2.0.2.0.
//!
//! The player data object is reached through one module global and verified
//! by its vtable; owned equipment sits inside it at a fixed displacement, and
//! that address must also equal the container Codex's read-only inventory path
//! resolves, so the two independent roots cross-check each other. Evidence:
//! `docs/knowledge/V082_LIVE_CHARACTER_EQUIPMENT_RESEARCH_20260926.md`.
//!
//! Reads are taken twice and must agree. A write is a compare-and-swap: every
//! target is re-read and must still equal the value the caller reviewed, only
//! the changed bytes are written, and each target is read back. Nothing is
//! written when any check fails before the first write.

use crate::error::RuntimeError;
use crate::inventory::{InventoryMemory, CONTAINER_BIAS, GLOBAL_SLOT_RVA};
use crate::mutation::memory::TargetProcess;

pub mod equipment_unlock;

/// The only build this layout was observed on.
pub const CHARACTER_GAME_VERSION: &str = "2.0.2.0";
/// Module global holding the player data object.
pub const PLAYER_POINTER_RVA: u64 = 0x475_1850;
/// The player data object's vtable.
pub const PLAYER_VTABLE_RVA: u64 = 0x402_DA20;
/// Legacy CT globals plus the independently versioned inventory manager.
/// Older vtables are checked as game-owned tables of game-owned functions;
/// consent does not substitute a current-version vtable or memory address.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CharacterLayout {
    pub player_pointer_rva: u64,
    pub inventory_pointer_rva: u64,
    pub player_vtable_rva: Option<u64>,
}
pub const CURRENT_CHARACTER_LAYOUT: CharacterLayout = CharacterLayout {
    player_pointer_rva: PLAYER_POINTER_RVA,
    inventory_pointer_rva: GLOBAL_SLOT_RVA,
    player_vtable_rva: Some(PLAYER_VTABLE_RVA),
};
pub const PC_V30001_CHARACTER_LAYOUT: CharacterLayout = CharacterLayout {
    player_pointer_rva: crate::pc30001::PLAYER,
    inventory_pointer_rva: crate::pc30001::MANAGER,
    player_vtable_rva: Some(crate::pc30001::PLAYER_VTABLE),
};
pub const PC_V30002_CHARACTER_LAYOUT: CharacterLayout = CharacterLayout {
    player_pointer_rva: crate::pc30001::V30002_PLAYER,
    inventory_pointer_rva: crate::pc30001::V30002_MANAGER,
    player_vtable_rva: Some(crate::pc30001::V30002_PLAYER_VTABLE),
};
pub const PC_V30101_CHARACTER_LAYOUT: CharacterLayout = CharacterLayout {
    player_pointer_rva: crate::pc30001::V30101_PLAYER,
    inventory_pointer_rva: crate::pc30001::V30101_MANAGER,
    player_vtable_rva: Some(crate::pc30001::V30101_PLAYER_VTABLE),
};
fn pc3_build_for_layout(layout: CharacterLayout) -> Option<crate::pc30001::Pc3Build> {
    if layout == PC_V30001_CHARACTER_LAYOUT {
        Some(crate::pc30001::Pc3Build::V30001)
    } else if layout == PC_V30002_CHARACTER_LAYOUT {
        Some(crate::pc30001::Pc3Build::V30002)
    } else if layout == PC_V30101_CHARACTER_LAYOUT {
        Some(crate::pc30001::Pc3Build::V30101)
    } else {
        None
    }
}
pub fn character_layout(version: &str) -> Option<CharacterLayout> {
    match version {
        "2.0.2.0" => Some(CURRENT_CHARACTER_LAYOUT),
        crate::pc30001::VERSION => Some(PC_V30001_CHARACTER_LAYOUT),
        crate::pc30001::V30002_VERSION => Some(PC_V30002_CHARACTER_LAYOUT),
        crate::pc30001::V30101_VERSION => Some(PC_V30101_CHARACTER_LAYOUT),
        "2.0.0.2" => Some(CharacterLayout {
            player_pointer_rva: 0x4749820,
            inventory_pointer_rva: 0x4749500,
            player_vtable_rva: None,
        }),
        "2.0.1.0" => Some(CharacterLayout {
            player_pointer_rva: 0x474D800,
            inventory_pointer_rva: 0x474D4E0,
            player_vtable_rva: None,
        }),
        _ => None,
    }
}
/// Owned equipment inside the player data object.
pub const EQUIPMENT_OFFSET: u64 = 0x3_70E0;
/// Slots in the owned-equipment array.
pub const EQUIPMENT_SLOTS: usize = 2500;
/// One equipment record.
pub const EQUIPMENT_RECORD_BYTES: usize = 0xF0;

/// One item record (consumables, materials, books, key items).
pub const ITEM_RECORD_BYTES: usize = 0xE8;
/// Every record array is followed by a u64 that equals its capacity (observed
/// live: 2500 after the equipment, 1500 after held items, 4000 after the
/// storehouse equipment, 400 after stored items).
const ARRAY_COUNT_BYTES: u64 = 8;
/// Storehouse equipment between the held and the stored items (0xE8 records).
const STOREHOUSE_EQUIPMENT_SLOTS: usize = 4000;
/// Item flags recognized on occupied live item records:
/// - `0x20_0000`: stackable item carrying a u32 count at `+0x04`
/// - `0x80_0000`: record the game always counts as one
/// - `0x00_0080`: standard owned non-stackable `0xE8` record in `Held`
///   (observed live on PC 3.00.01 for class-6 items such as 0x2224/0x8DB5/0xD2A9)
const ITEM_RECORD_FLAGS: u32 = 0x20_0000 | 0x80_0000 | 0x80;

/// The held and stored item arrays inside the player object. Live order:
/// equipment, held items, storehouse equipment (4000), stored items. The live
/// offsets cannot be taken from the save layout. Item records are identical
/// to the save's (`nioh3_save::character::ItemContainer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveItemContainer {
    /// 持有.
    Held,
    /// 仓库.
    Storage,
}

impl LiveItemContainer {
    pub const ALL: [Self; 2] = [Self::Held, Self::Storage];

    pub const fn slots(self) -> usize {
        match self {
            Self::Held => 1500,
            Self::Storage => 400,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Storage => "storage",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|container| container.label() == label)
    }

    /// First record, relative to the player object.
    pub const fn offset(self) -> u64 {
        let held = EQUIPMENT_OFFSET
            + (EQUIPMENT_SLOTS * EQUIPMENT_RECORD_BYTES) as u64
            + ARRAY_COUNT_BYTES;
        match self {
            Self::Held => held,
            Self::Storage => {
                let storehouse_equipment =
                    held + (Self::Held.slots() * ITEM_RECORD_BYTES) as u64 + ARRAY_COUNT_BYTES;
                storehouse_equipment
                    + (STOREHOUSE_EQUIPMENT_SLOTS * ITEM_RECORD_BYTES) as u64
                    + ARRAY_COUNT_BYTES
            }
        }
    }

    /// The u64 in front of the array and the value it must hold: the capacity
    /// of the array before it.
    const fn preceding_capacity(self) -> u64 {
        match self {
            Self::Held => EQUIPMENT_SLOTS as u64,
            Self::Storage => STOREHOUSE_EQUIPMENT_SLOTS as u64,
        }
    }

    const fn bytes(self) -> usize {
        self.slots() * ITEM_RECORD_BYTES
    }
}

/// A currency the player object stores as a 64-bit value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveCurrency {
    Amrita,
    Gold,
}

impl LiveCurrency {
    pub const ALL: [Self; 2] = [Self::Amrita, Self::Gold];

    pub const fn offset(self) -> u64 {
        match self {
            Self::Amrita => 0x10,
            Self::Gold => 0x18,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Amrita => "amrita",
            Self::Gold => "gold",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.label() == label)
    }
}

fn layout(message: impl Into<String>) -> RuntimeError {
    RuntimeError::InventoryChain {
        detail: format!("character layout: {}", message.into()),
    }
}

fn u64_at(bytes: &[u8]) -> Result<u64, RuntimeError> {
    let window: [u8; 8] = bytes
        .get(..8)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| layout("short pointer read"))?;
    Ok(u64::from_le_bytes(window))
}

/// Resolve and verify the player data object.
pub fn locate_player(memory: &dyn InventoryMemory) -> Result<u64, RuntimeError> {
    locate_roots(memory, CURRENT_CHARACTER_LAYOUT).map(|r| r.player)
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Roots {
    pub(crate) player: u64,
    manager: u64,
    pub(crate) data: u64,
}
impl Roots {
    pub(crate) fn items(self, container: LiveItemContainer) -> u64 {
        use crate::pc30001::Container;
        self.data
            + match container {
                LiveItemContainer::Held => Container::Held,
                LiveItemContainer::Storage => Container::ScrollAux,
            }
            .layout()
            .0
    }
}
pub(crate) fn locate_roots(
    memory: &dyn InventoryMemory,
    version: CharacterLayout,
) -> Result<Roots, RuntimeError> {
    let base = memory.module_base();
    let global = base
        .checked_add(version.player_pointer_rva)
        .ok_or_else(|| layout("player global overflowed"))?;
    let player = u64_at(&memory.read(global, 8)?)?;
    if player == 0 {
        return Err(layout("no character is loaded"));
    }
    let slot = u64_at(&memory.read(base + version.inventory_pointer_rva, 8)?)?;
    let root = if slot == 0 {
        0
    } else {
        u64_at(&memory.read(slot, 8)?)?
    };
    if root == 0 {
        return Err(layout("no character is loaded"));
    }
    let vtable = u64_at(&memory.read(player, 8)?)?;
    let verified_vtable = if let Some(rva) = version.player_vtable_rva {
        vtable == base + rva
    } else {
        // PE SizeOfImage supplies the actual module bounds for the legacy
        // vtable and function pointers; no absolute vtable is guessed.
        let dos = memory.read(base + 0x3C, 4)?;
        let nt = u32::from_le_bytes(dos.try_into().map_err(|_| layout("short PE offset"))?) as u64;
        if !(0x40..=0x1000).contains(&nt) {
            return Err(layout("invalid PE header offset"));
        }
        let raw = memory.read(base + nt + 0x50, 4)?;
        let size =
            u32::from_le_bytes(raw.try_into().map_err(|_| layout("short PE image size"))?) as u64;
        if !(0x100000..=0x20000000).contains(&size) {
            return Err(layout("invalid PE image size"));
        }
        let end = base
            .checked_add(size)
            .ok_or_else(|| layout("module overflow"))?;
        if vtable < base || vtable.checked_add(24).is_none_or(|p| p > end) {
            false
        } else {
            memory
                .read(vtable, 24)?
                .as_chunks::<8>()
                .0
                .iter()
                .all(|raw| u64_at(raw).is_ok_and(|p| p >= base && p < end))
        }
    };
    if !verified_vtable {
        return Err(layout(
            "the player object's vtable does not match this build",
        ));
    }
    if root.checked_add(0x23B628).is_none() || player.checked_add(0x7930).is_none() {
        return Err(layout("Invalid character address"));
    }
    if pc3_build_for_layout(version).is_some() {
        use crate::pc30001::Container;
        for kind in [Container::Equipment, Container::ScrollMain] {
            let (offset, stride, count) = kind.layout();
            if u64_at(&memory.read(root + offset + (stride * count) as u64, 8)?)? != count as u64 {
                return Err(layout("Unexpected container capacity"));
            }
        }
    } else if root.checked_add(CONTAINER_BIAS) != player.checked_add(EQUIPMENT_OFFSET) {
        return Err(layout(
            "the equipment container does not sit inside the player object",
        ));
    }
    Ok(Roots {
        player,
        manager: slot,
        data: root,
    })
}

/// One consistent read of the character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterRead {
    pub pid: u32,
    pub creation_filetime: u64,
    pub player: u64,
    pub currencies: Vec<(LiveCurrency, u64)>,
    /// All `EQUIPMENT_SLOTS` records, occupied or not.
    pub equipment: Vec<u8>,
    /// The held and stored item arrays, or why they did not pass the layout
    /// check. Equipment and currencies stay usable either way.
    pub items: Result<[Vec<u8>; 2], String>,
}

impl CharacterRead {
    pub fn record(&self, slot_index: usize) -> Option<&[u8]> {
        let start = slot_index.checked_mul(EQUIPMENT_RECORD_BYTES)?;
        self.equipment.get(start..start + EQUIPMENT_RECORD_BYTES)
    }

    pub fn item(&self, container: LiveItemContainer, slot_index: usize) -> Option<&[u8]> {
        let arrays = self.items.as_ref().ok()?;
        let array = match container {
            LiveItemContainer::Held => &arrays[0],
            LiveItemContainer::Storage => &arrays[1],
        };
        let start = slot_index.checked_mul(ITEM_RECORD_BYTES)?;
        array.get(start..start + ITEM_RECORD_BYTES)
    }
}

/// Failure category when validating one live item container (`Held` or `Storage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemArrayErrorKind {
    ReadFailed,
    FramingMismatch,
    UnrecognizedItemFlags,
}

/// Structured error returned by [`read_item_array_typed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemArrayError {
    pub container: LiveItemContainer,
    pub kind: ItemArrayErrorKind,
    pub detail: String,
}

/// Read one item array and classify layout failures by explicit category.
pub(crate) fn read_item_array_typed(
    memory: &dyn InventoryMemory,
    roots: Roots,
    container: LiveItemContainer,
) -> Result<Vec<u8>, ItemArrayError> {
    let err = |kind: ItemArrayErrorKind, detail: String| ItemArrayError {
        container,
        kind,
        detail,
    };
    let start = roots.items(container);
    let array = memory
        .read(start, container.bytes())
        .map_err(|error| err(ItemArrayErrorKind::ReadFailed, error.to_string()))?;
    let word = |address: u64| {
        memory
            .read(address, 8)
            .map_err(|error| err(ItemArrayErrorKind::ReadFailed, error.to_string()))
            .and_then(|bytes| {
                u64_at(&bytes)
                    .map_err(|error| err(ItemArrayErrorKind::ReadFailed, error.to_string()))
            })
    };
    let before = word(start - ARRAY_COUNT_BYTES)?;
    let after = word(start + container.bytes() as u64)?;
    if before != container.preceding_capacity() || after != container.slots() as u64 {
        return Err(err(
            ItemArrayErrorKind::FramingMismatch,
            format!(
                "the {} item array is not framed by the expected capacities ({before}, {after})",
                container.label()
            ),
        ));
    }
    for (slot, record) in array.as_chunks::<ITEM_RECORD_BYTES>().0.iter().enumerate() {
        let item_id = u16::from_le_bytes([record[0], record[1]]);
        let flags = u32::from_le_bytes([record[0x18], record[0x19], record[0x1A], record[0x1B]]);
        if item_id != 0 && flags & ITEM_RECORD_FLAGS == 0 {
            return Err(err(
                ItemArrayErrorKind::UnrecognizedItemFlags,
                format!(
                    "the {} item array holds a record without recognized item flags (slot={slot}, item_id=0x{item_id:04X}, flags=0x{flags:08X})",
                    container.label()
                ),
            ));
        }
    }
    Ok(array)
}

/// Read one item array and check it looks like item records.
pub(crate) fn read_item_array(
    memory: &dyn InventoryMemory,
    roots: Roots,
    container: LiveItemContainer,
) -> Result<Vec<u8>, String> {
    read_item_array_typed(memory, roots, container).map_err(|error| error.detail)
}

fn read_once(memory: &dyn InventoryMemory, roots: Roots) -> Result<CharacterRead, RuntimeError> {
    let player = roots.player;
    let mut currencies = Vec::new();
    for currency in LiveCurrency::ALL {
        let value = u64_at(&memory.read(player + currency.offset(), 8)?)?;
        currencies.push((currency, value));
    }
    let equipment = memory.read(
        roots.data + CONTAINER_BIAS,
        EQUIPMENT_SLOTS * EQUIPMENT_RECORD_BYTES,
    )?;
    let items = read_item_array(memory, roots, LiveItemContainer::Held).and_then(|held| {
        read_item_array(memory, roots, LiveItemContainer::Storage).map(|stored| [held, stored])
    });
    let process = memory.process();
    Ok(CharacterRead {
        pid: process.pid,
        creation_filetime: process.creation_filetime,
        player,
        currencies,
        equipment,
        items,
    })
}

/// Read the character twice; publish only when both reads agree.
pub fn read_character(memory: &dyn InventoryMemory) -> Result<CharacterRead, RuntimeError> {
    read_character_with_layout(memory, CURRENT_CHARACTER_LAYOUT)
}
pub fn read_character_with_layout(
    memory: &dyn InventoryMemory,
    version: CharacterLayout,
) -> Result<CharacterRead, RuntimeError> {
    let roots = locate_roots(memory, version)?;
    let first = read_once(memory, roots)?;
    if locate_roots(memory, version)? != roots {
        return Err(layout("the player object moved during the read"));
    }
    let second = read_once(memory, roots)?;
    if first != second
        || (pc3_build_for_layout(version).is_some() && locate_roots(memory, version)? != roots)
    {
        return Err(layout(
            "the character changed during the read; try again when the game is idle",
        ));
    }
    if memory.recheck_creation_filetime()? != first.creation_filetime {
        return Err(RuntimeError::ProcessInstanceChanged { pid: first.pid });
    }
    Ok(first)
}

/// Module global holding the inventory ("持有物品") menu, which lives for the
/// whole session whether or not it is on screen.
pub const INVENTORY_MENU_RVA: u64 = 0x45C_91A0;
/// The inventory menu's vtable.
pub const INVENTORY_MENU_VTABLE_RVA: u64 = 0x401_1278;
/// The item-detail widget embedded in the inventory menu.
pub const DETAIL_WIDGET_OFFSET: u64 = 0x6850;
/// The widget's pointer to the item it displays, i.e. the item under the cursor.
pub const DETAIL_ITEM_OFFSET: u64 = 0x1B0;
/// Menu bytes observed as 0/1 while open and 1/0 while closed.
pub const MENU_CLOSED_FLAG_OFFSET: u64 = 0x1C;
pub const MENU_OPEN_FLAG_OFFSET: u64 = 0x60F8;
/// The widget refresh reads its item pointer here (`mov rax,[rcx+0x1B0]`);
/// checking the bytes pins the field offset to this build.
pub const DETAIL_READ_SITE_RVA: u64 = 0x22A_EB47;
pub const DETAIL_READ_SITE_BYTES: [u8; 7] = [0x48, 0x8B, 0x81, 0xB0, 0x01, 0x00, 0x00];

/// The actual observation that prevented inventory cursor following.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedMenuReason {
    MenuPointerNull,
    Flags { closed: u8, open: u8 },
}

/// What the inventory menu's cursor is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSelection {
    /// The inventory menu is not on screen.
    Closed { reason: ClosedMenuReason },
    /// The verified inventory menu is open, but its detail widget has no item yet.
    NoSelection,
    /// An owned equipment record.
    Equipment { slot_index: usize, item_id: u16 },
    /// An owned scroll record; `slot_index` is the save's scroll slot.
    Scroll { slot_index: usize, item_id: u16 },
    /// A held or stored item record.
    Item {
        container: LiveItemContainer,
        slot_index: usize,
        item_id: u16,
    },
    /// Something outside the known arrays.
    Other { item_id: u16 },
}

/// The owned-scroll array: 400 records of `0xE8` bytes, laid out like the
/// save's scroll slots (PC v2.02, 2026-10-11 capture: slots 36 and 37 matched
/// the save byte for byte, and the inventory cursor pointed into this array
/// on both the all-items and the scroll tab).
pub const SCROLL_OFFSET: u64 = 0x25_BB30;
/// Slots in the owned-scroll array.
pub const SCROLL_SLOTS: usize = 400;
/// Bytes per owned-scroll record.
pub const SCROLL_RECORD_BYTES: usize = 0xE8;

/// Read the item under the inventory menu's cursor without touching the game.
///
/// Evidence: `docs/knowledge/V082_LIVE_CHARACTER_EQUIPMENT_RESEARCH_20260926.md`
/// ("Following the in-game selection"). Any mismatch fails closed.
pub fn read_menu_selection(memory: &dyn InventoryMemory) -> Result<MenuSelection, RuntimeError> {
    let base = memory.module_base();
    if memory.read(base + DETAIL_READ_SITE_RVA, DETAIL_READ_SITE_BYTES.len())?
        != DETAIL_READ_SITE_BYTES
    {
        return Err(RuntimeError::SignatureMismatch {
            site: "inventory_detail_item_read".to_string(),
            rva: DETAIL_READ_SITE_RVA,
        });
    }
    let player = locate_player(memory)?;
    let menu = u64_at(&memory.read(base + INVENTORY_MENU_RVA, 8)?)?;
    if menu == 0 {
        return Ok(MenuSelection::Closed {
            reason: ClosedMenuReason::MenuPointerNull,
        });
    }
    if u64_at(&memory.read(menu, 8)?)? != base + INVENTORY_MENU_VTABLE_RVA {
        return Err(layout(
            "the inventory menu's vtable does not match this build",
        ));
    }
    let closed = memory.read(menu + MENU_CLOSED_FLAG_OFFSET, 1)?[0];
    let open = memory.read(menu + MENU_OPEN_FLAG_OFFSET, 1)?[0];
    if closed != 0 || open != 1 {
        return Ok(MenuSelection::Closed {
            reason: ClosedMenuReason::Flags { closed, open },
        });
    }
    let item = u64_at(&memory.read(menu + DETAIL_WIDGET_OFFSET + DETAIL_ITEM_OFFSET, 8)?)?;
    if item == 0 {
        return Ok(MenuSelection::NoSelection);
    }
    let item_id = u16::from_le_bytes(
        memory
            .read(item, 2)?
            .try_into()
            .map_err(|_| layout("short item read"))?,
    );
    let container = player + EQUIPMENT_OFFSET;
    let span = (EQUIPMENT_SLOTS * EQUIPMENT_RECORD_BYTES) as u64;
    if (container..container + span).contains(&item) {
        let offset = item - container;
        if !offset.is_multiple_of(EQUIPMENT_RECORD_BYTES as u64) {
            return Err(layout(
                "the selected item is not aligned to an equipment record",
            ));
        }
        return Ok(MenuSelection::Equipment {
            slot_index: (offset / EQUIPMENT_RECORD_BYTES as u64) as usize,
            item_id,
        });
    }
    let scrolls = player + SCROLL_OFFSET;
    let span = (SCROLL_SLOTS * SCROLL_RECORD_BYTES) as u64;
    if (scrolls..scrolls + span).contains(&item) {
        let offset = item - scrolls;
        if !offset.is_multiple_of(SCROLL_RECORD_BYTES as u64) {
            return Err(layout(
                "the selected item is not aligned to a scroll record",
            ));
        }
        return Ok(MenuSelection::Scroll {
            slot_index: (offset / SCROLL_RECORD_BYTES as u64) as usize,
            item_id,
        });
    }
    for container in LiveItemContainer::ALL {
        let start = player + container.offset();
        if (start..start + container.bytes() as u64).contains(&item) {
            let offset = item - start;
            if !offset.is_multiple_of(ITEM_RECORD_BYTES as u64) {
                return Err(layout("the selected item is not aligned to an item record"));
            }
            return Ok(MenuSelection::Item {
                container,
                slot_index: (offset / ITEM_RECORD_BYTES as u64) as usize,
                item_id,
            });
        }
    }
    Ok(MenuSelection::Other { item_id })
}

/// One reviewed change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveEdit {
    Currency {
        currency: LiveCurrency,
        expected: u64,
        replacement: u64,
    },
    Equipment {
        slot_index: usize,
        expected: Vec<u8>,
        replacement: Vec<u8>,
    },
    /// A count change of one item record; only bytes `+4..+8` may differ.
    Item {
        container: LiveItemContainer,
        slot_index: usize,
        expected: Vec<u8>,
        replacement: Vec<u8>,
    },
}

impl LiveEdit {
    fn target(&self, roots: Roots) -> Result<(u64, Vec<u8>), RuntimeError> {
        match self {
            Self::Currency {
                currency,
                replacement,
                ..
            } => Ok((
                roots.player + currency.offset(),
                replacement.to_le_bytes().to_vec(),
            )),
            Self::Equipment {
                slot_index,
                expected,
                replacement,
            } => {
                if *slot_index >= EQUIPMENT_SLOTS
                    || expected.len() != EQUIPMENT_RECORD_BYTES
                    || replacement.len() != EQUIPMENT_RECORD_BYTES
                {
                    return Err(layout("an equipment edit is out of range"));
                }
                let offset = CONTAINER_BIAS + (*slot_index * EQUIPMENT_RECORD_BYTES) as u64;
                Ok((roots.data + offset, replacement.clone()))
            }
            Self::Item {
                container,
                slot_index,
                expected,
                replacement,
            } => {
                let only_count = expected.len() == ITEM_RECORD_BYTES
                    && replacement.len() == ITEM_RECORD_BYTES
                    && expected[..4] == replacement[..4]
                    && expected[8..] == replacement[8..];
                if *slot_index >= container.slots() || !only_count {
                    return Err(layout("an item edit may change only one record's count"));
                }
                let offset = (*slot_index * ITEM_RECORD_BYTES) as u64;
                Ok((roots.items(*container) + offset, replacement.clone()))
            }
        }
    }

    fn expected_bytes(&self) -> Vec<u8> {
        match self {
            Self::Currency { expected, .. } => expected.to_le_bytes().to_vec(),
            Self::Equipment { expected, .. } | Self::Item { expected, .. } => expected.clone(),
        }
    }
}

/// How one live edit ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveEditOutcome {
    /// Every target read back as its replacement.
    Verified,
    /// A check failed before the first write; nothing was written.
    Rejected(String),
    /// A write was attempted and its result is not proven.
    Uncertain(String),
}

/// The inventory pair reviewed by the caller before a delayed field edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InventoryOwner {
    pub(crate) manager: u64,
    pub(crate) data: u64,
}

/// Apply `edits` as compare-and-swap writes.
///
/// `memory` is the verified read view and `writer` a minimal write handle on
/// the same process instance.
pub fn apply_live_edits(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    expected_pid: u32,
    edits: &[LiveEdit],
) -> LiveEditOutcome {
    apply_live_edits_with_layout(
        memory,
        writer,
        expected_pid,
        edits,
        CURRENT_CHARACTER_LAYOUT,
    )
}
pub fn apply_live_edits_with_layout(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    expected_pid: u32,
    edits: &[LiveEdit],
    version: CharacterLayout,
) -> LiveEditOutcome {
    apply_live_edits_for_owner(memory, writer, expected_pid, edits, version, None)
}

pub(crate) fn apply_live_edits_for_owner(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    expected_pid: u32,
    edits: &[LiveEdit],
    version: CharacterLayout,
    owner: Option<InventoryOwner>,
) -> LiveEditOutcome {
    let declared = memory.process();
    if declared.pid != expected_pid || writer.pid() != expected_pid {
        return LiveEditOutcome::Rejected(
            "the game process changed since the character was read".to_string(),
        );
    }
    match writer.creation_filetime() {
        Ok(Some(creation)) if creation == declared.creation_filetime => {}
        _ => {
            return LiveEditOutcome::Rejected(
                "the game process changed since the character was read".to_string(),
            )
        }
    }
    let roots = match locate_roots(memory, version) {
        Ok(player) => player,
        Err(error) => return LiveEditOutcome::Rejected(error.to_string()),
    };
    if owner
        .is_some_and(|expected| roots.manager != expected.manager || roots.data != expected.data)
    {
        return LiveEditOutcome::Rejected("Inventory owner changed".into());
    }
    let mut planned = Vec::new();
    for edit in edits {
        let (address, replacement) = match edit.target(roots) {
            Ok(target) => target,
            Err(error) => return LiveEditOutcome::Rejected(error.to_string()),
        };
        let expected = edit.expected_bytes();
        match memory.read(address, expected.len()) {
            Ok(current) if current == expected => {}
            Ok(_) => {
                return LiveEditOutcome::Rejected(
                    "the game changed a value since it was read; reload and try again".to_string(),
                )
            }
            Err(error) => return LiveEditOutcome::Rejected(error.to_string()),
        }
        planned.push((address, expected, replacement));
    }
    if pc3_build_for_layout(version).is_some() && locate_roots(memory, version).ok() != Some(roots)
    {
        return LiveEditOutcome::Rejected("Inventory owner changed".into());
    }
    for (address, expected, replacement) in &planned {
        let first = expected.iter().zip(replacement).position(|(a, b)| a != b);
        let last = expected.iter().zip(replacement).rposition(|(a, b)| a != b);
        let (Some(first), Some(last)) = (first, last) else {
            continue;
        };
        if let Err(error) = writer.write(address + first as u64, &replacement[first..=last]) {
            return LiveEditOutcome::Uncertain(error.to_string());
        }
        match memory.read(*address, replacement.len()) {
            Ok(readback) if readback == *replacement => {}
            Ok(_) => {
                return LiveEditOutcome::Uncertain(
                    "a written value did not read back as written".to_string(),
                )
            }
            Err(error) => return LiveEditOutcome::Uncertain(error.to_string()),
        }
    }
    LiveEditOutcome::Verified
}

/// Resolve the registered inventory parent twice, without following a cached
/// item pointer while slot 54 is hidden.
pub fn read_menu_selection_with_layout(
    memory: &dyn InventoryMemory,
    version: CharacterLayout,
) -> Result<MenuSelection, RuntimeError> {
    if version == CURRENT_CHARACTER_LAYOUT {
        return read_menu_selection(memory);
    }
    let Some(build) = pc3_build_for_layout(version) else {
        return Err(layout("Unsupported inventory menu ABI"));
    };
    let first = registry_selection(memory, build)?;
    if registry_selection(memory, build)? != first
        || memory.recheck_creation_filetime()? != memory.process().creation_filetime
    {
        return Err(layout("Inventory menu changed during capture"));
    }
    Ok(first.selection)
}

#[derive(PartialEq, Eq)]
struct RegistryRead {
    roots: Roots,
    menu: u64,
    parent: u64,
    item: u64,
    serial: u64,
    selection: MenuSelection,
}

fn registry_selection(
    memory: &dyn InventoryMemory,
    build: crate::pc30001::Pc3Build,
) -> Result<RegistryRead, RuntimeError> {
    let base = memory.module_base();
    let word = |address| u64_at(&memory.read(address, 8)?);
    let byte = |address| {
        memory
            .read(address, 1)?
            .first()
            .copied()
            .ok_or_else(|| layout("Short flag read"))
    };
    let detail_read = build.menu_detail_read();
    if memory.read(base + detail_read, 7)? != [0x48, 0x8B, 0x81, 0xB8, 1, 0, 0] {
        return Err(RuntimeError::SignatureMismatch {
            site: "inventory_detail_item_read".into(),
            rva: detail_read,
        });
    }
    let version = match build {
        crate::pc30001::Pc3Build::V30001 => PC_V30001_CHARACTER_LAYOUT,
        crate::pc30001::Pc3Build::V30002 => PC_V30002_CHARACTER_LAYOUT,
        crate::pc30001::Pc3Build::V30101 => PC_V30101_CHARACTER_LAYOUT,
    };
    let roots = locate_roots(memory, version)?;
    let registry = word(base + build.menu_owner_slot())?;
    if registry != base + build.menu_registry()
        || word(base + build.menu_registry_vtable_slot())? != base + build.menu_registry_vtable()
    {
        return Err(layout("Invalid UI registry"));
    }
    let menu = word(registry)?;
    let parent = word(registry + 54 * 8)?;
    let mut result = RegistryRead {
        roots,
        menu,
        parent,
        item: 0,
        serial: 0,
        selection: MenuSelection::Closed {
            reason: ClosedMenuReason::MenuPointerNull,
        },
    };
    if menu == 0 || parent == 0 {
        return Ok(result);
    }
    let vt = base + build.menu_parent_vtable();
    let menu_vt = build.menu_vtable();
    if menu.checked_add(0x3D0).is_none()
        || parent.checked_add(0xF80).is_none()
        || word(menu)? != base + menu_vt
        || memory.read(menu + 0x10, 4)? != 0i32.to_le_bytes()
        || word(parent)? != vt
        || memory.read(parent + 0x10, 4)? != 54i32.to_le_bytes()
        || word(vt + 0x128)? != base + build.menu_parent_vt_128()
        || word(vt + 0xB0)? != base + build.menu_parent_vt_b0()
    {
        return Err(layout("Invalid menu owner"));
    }
    for (i, rva) in build.menu_methods().iter().enumerate() {
        if word(base + menu_vt + (i * 8) as u64)? != base + rva {
            return Err(layout("Menu method mismatch"));
        }
    }
    let closed = byte(menu + 0x1C)?;
    let open = byte(parent + 0x1D)?;
    if closed != 0 || open != 1 {
        result.selection = MenuSelection::Closed {
            reason: ClosedMenuReason::Flags { closed, open },
        };
        return Ok(result);
    }
    let widget = parent + 0xDC0;
    result.selection = MenuSelection::NoSelection;
    if word(widget + 8)? == 0 {
        return Ok(result);
    }
    let item = word(widget + 0x1B8)?;
    result.item = item;
    if item == 0 {
        return Ok(result);
    }
    use crate::pc30001::Container;
    let item_id = u16::from_le_bytes(
        memory
            .read(item, 2)?
            .try_into()
            .map_err(|_| layout("Short item ID"))?,
    );
    for kind in [Container::Equipment, Container::ScrollMain] {
        let (offset, stride, count) = kind.layout();
        let Some(delta) = item.checked_sub(roots.data + offset) else {
            continue;
        };
        if delta >= (stride * count) as u64 {
            continue;
        }
        if !delta.is_multiple_of(stride as u64) {
            return Err(layout("Misaligned equipment or scroll selection"));
        }
        let slot_index = delta as usize / stride;
        if item_id == 0 {
            return Ok(result);
        }
        result.serial = word(item + 0x28)?;
        if matches!(result.serial, 0 | u64::MAX) {
            return Err(layout("Invalid selected serial"));
        }
        result.selection = if kind == Container::Equipment {
            MenuSelection::Equipment {
                slot_index,
                item_id,
            }
        } else {
            MenuSelection::Scroll {
                slot_index,
                item_id,
            }
        };
        return Ok(result);
    }
    for container in LiveItemContainer::ALL {
        let Some(delta) = item.checked_sub(roots.items(container)) else {
            continue;
        };
        if delta >= container.bytes() as u64 {
            continue;
        }
        if !delta.is_multiple_of(ITEM_RECORD_BYTES as u64) {
            return Err(layout("Misaligned item selection"));
        }
        if item_id != 0 {
            result.serial = word(item + 0x28)?;
            result.selection = MenuSelection::Item {
                container,
                slot_index: delta as usize / ITEM_RECORD_BYTES,
                item_id,
            };
        }
        return Ok(result);
    }
    if item_id != 0 {
        result.selection = MenuSelection::Other { item_id };
    }
    Ok(result)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::inventory::InventoryProcess;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const BASE: u64 = 0x7FF7_0000_0000;
    const PLAYER: u64 = 0x2_0000_0000;

    struct Fake {
        bytes: RefCell<BTreeMap<u64, u8>>,
        fail_field_write: std::cell::Cell<Option<u64>>,
        creation: u64,
    }

    impl Fake {
        fn new() -> Self {
            let fake = Self {
                bytes: RefCell::new(BTreeMap::new()),
                fail_field_write: std::cell::Cell::new(None),
                creation: 77,
            };
            fake.put(BASE + PLAYER_POINTER_RVA, &PLAYER.to_le_bytes());
            fake.put(PLAYER, &(BASE + PLAYER_VTABLE_RVA).to_le_bytes());
            let slot = 0x3_0000_0000u64;
            fake.put(BASE + GLOBAL_SLOT_RVA, &slot.to_le_bytes());
            fake.put(
                slot,
                &(PLAYER + EQUIPMENT_OFFSET - CONTAINER_BIAS).to_le_bytes(),
            );
            fake.put(PLAYER + 0x18, &19_072_714u64.to_le_bytes());
            let record = PLAYER + EQUIPMENT_OFFSET + 5 * EQUIPMENT_RECORD_BYTES as u64;
            fake.put(record, &0x8D5Bu16.to_le_bytes());
            // The capacity words that frame each live array.
            for container in LiveItemContainer::ALL {
                let start = PLAYER + container.offset();
                fake.put(start - 8, &container.preceding_capacity().to_le_bytes());
                fake.put(
                    start + container.bytes() as u64,
                    &(container.slots() as u64).to_le_bytes(),
                );
            }
            fake
        }

        fn put(&self, address: u64, data: &[u8]) {
            let mut bytes = self.bytes.borrow_mut();
            for (index, byte) in data.iter().enumerate() {
                bytes.insert(address + index as u64, *byte);
            }
        }
    }

    impl InventoryMemory for Fake {
        fn module_base(&self) -> u64 {
            BASE
        }
        fn process(&self) -> InventoryProcess {
            InventoryProcess {
                pid: 42,
                creation_filetime: self.creation,
            }
        }
        fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
            Ok(self.creation)
        }
        fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let bytes = self.bytes.borrow();
            Ok((0..size as u64)
                .map(|offset| *bytes.get(&(address + offset)).unwrap_or(&0))
                .collect())
        }
    }

    struct Writer<'a> {
        fake: &'a Fake,
        writes: Vec<(u64, Vec<u8>)>,
        creation: u64,
    }

    impl TargetProcess for Writer<'_> {
        fn pid(&self) -> u32 {
            42
        }
        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            self.fake.read(address, size)
        }
        fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError> {
            self.writes.push((address, data.to_vec()));
            if self.fake.fail_field_write.get() == Some(address) {
                return Err(layout("injected field write failure"));
            }
            self.fake.put(address, data);
            Ok(())
        }
        fn write_code(&mut self, _: u64, _: &[u8]) -> Result<(), RuntimeError> {
            Err(layout("not used"))
        }
        fn allocate_executable_near(&mut self, _: u64, _: usize) -> Result<u64, RuntimeError> {
            Err(layout("not used"))
        }
        fn free_allocation(&mut self, _: u64) -> Result<(), RuntimeError> {
            Ok(())
        }
        fn exited(&mut self) -> Result<bool, RuntimeError> {
            Ok(false)
        }
        fn creation_filetime(&mut self) -> Result<Option<u64>, RuntimeError> {
            Ok(Some(self.creation))
        }
        fn close(&mut self) {}
    }

    #[test]
    fn a_consistent_read_names_currencies_and_records() {
        let fake = Fake::new();
        let read = read_character(&fake).unwrap();
        assert_eq!(read.player, PLAYER);
        assert_eq!(read.currencies[1], (LiveCurrency::Gold, 19_072_714));
        assert_eq!(&read.record(5).unwrap()[..2], &0x8D5Bu16.to_le_bytes());
    }

    const MENU: u64 = 0x4_0000_0000;

    fn with_open_menu(item: u64) -> Fake {
        let fake = Fake::new();
        fake.put(BASE + DETAIL_READ_SITE_RVA, &DETAIL_READ_SITE_BYTES);
        fake.put(BASE + INVENTORY_MENU_RVA, &MENU.to_le_bytes());
        fake.put(MENU, &(BASE + INVENTORY_MENU_VTABLE_RVA).to_le_bytes());
        fake.put(MENU + MENU_OPEN_FLAG_OFFSET, &[1]);
        fake.put(
            MENU + DETAIL_WIDGET_OFFSET + DETAIL_ITEM_OFFSET,
            &item.to_le_bytes(),
        );
        fake
    }

    #[test]
    fn the_menu_cursor_resolves_to_an_equipment_slot() {
        let record = PLAYER + EQUIPMENT_OFFSET + 5 * EQUIPMENT_RECORD_BYTES as u64;
        assert_eq!(
            read_menu_selection(&with_open_menu(record)).unwrap(),
            MenuSelection::Equipment {
                slot_index: 5,
                item_id: 0x8D5B
            }
        );
        let elsewhere = 0x5_0000_0000u64;
        let fake = with_open_menu(elsewhere);
        fake.put(elsewhere, &0x24AFu16.to_le_bytes());
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::Other { item_id: 0x24AF }
        );
    }

    #[test]
    fn the_menu_cursor_resolves_to_a_scroll_slot() {
        // The owner's capture: the cursor on the newest scroll pointed at
        // scroll slot 37, the next one down at slot 36.
        for slot in [36usize, 37] {
            let record = PLAYER + SCROLL_OFFSET + (slot * SCROLL_RECORD_BYTES) as u64;
            let fake = with_open_menu(record);
            fake.put(record, &0xE604u16.to_le_bytes());
            assert_eq!(
                read_menu_selection(&fake).unwrap(),
                MenuSelection::Scroll {
                    slot_index: slot,
                    item_id: 0xE604
                }
            );
        }
        let misaligned = PLAYER + SCROLL_OFFSET + 0x10;
        let fake = with_open_menu(misaligned);
        fake.put(misaligned, &0u16.to_le_bytes());
        assert!(read_menu_selection(&fake).is_err());
    }

    #[test]
    fn an_open_inventory_without_a_cursor_is_not_a_closed_menu() {
        let fake = with_open_menu(0);
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::NoSelection
        );
        fake.put(MENU + MENU_CLOSED_FLAG_OFFSET, &[1]);
        fake.put(MENU + MENU_OPEN_FLAG_OFFSET, &[0]);
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::Closed {
                reason: ClosedMenuReason::Flags { closed: 1, open: 0 }
            }
        );
    }

    #[test]
    fn a_null_menu_pointer_has_a_distinct_closed_observation() {
        let fake = with_open_menu(0);
        fake.put(BASE + INVENTORY_MENU_RVA, &0u64.to_le_bytes());
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::Closed {
                reason: ClosedMenuReason::MenuPointerNull
            }
        );
        // The earlier signature gate is still mandatory, even without a menu.
        fake.put(BASE + DETAIL_READ_SITE_RVA, &[0x90]);
        assert!(matches!(
            read_menu_selection(&fake),
            Err(RuntimeError::SignatureMismatch { .. })
        ));
    }

    #[test]
    fn closed_menu_diagnostics_keep_the_exact_flag_bytes() {
        let fake = with_open_menu(0);
        for (closed, open) in [(1, 0), (0, 0), (1, 1), (2, 255)] {
            fake.put(MENU + MENU_CLOSED_FLAG_OFFSET, &[closed]);
            fake.put(MENU + MENU_OPEN_FLAG_OFFSET, &[open]);
            assert_eq!(
                read_menu_selection(&fake).unwrap(),
                MenuSelection::Closed {
                    reason: ClosedMenuReason::Flags { closed, open }
                }
            );
        }
        fake.put(MENU + MENU_CLOSED_FLAG_OFFSET, &[0]);
        fake.put(MENU + MENU_OPEN_FLAG_OFFSET, &[1]);
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::NoSelection
        );
    }

    #[test]
    fn a_closed_menu_or_foreign_build_does_not_follow() {
        let record = PLAYER + EQUIPMENT_OFFSET;
        let fake = with_open_menu(record);
        fake.put(MENU + MENU_CLOSED_FLAG_OFFSET, &[1]);
        fake.put(MENU + MENU_OPEN_FLAG_OFFSET, &[0]);
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::Closed {
                reason: ClosedMenuReason::Flags { closed: 1, open: 0 }
            }
        );
        let fake = with_open_menu(record);
        fake.put(MENU, &0u64.to_le_bytes());
        assert!(read_menu_selection(&fake).is_err());
        let fake = with_open_menu(record);
        fake.put(BASE + DETAIL_READ_SITE_RVA, &[0x90]);
        assert!(read_menu_selection(&fake).is_err());
        let fake = with_open_menu(record + 8);
        assert!(read_menu_selection(&fake).is_err());
    }

    fn put_item(
        fake: &Fake,
        container: LiveItemContainer,
        slot: usize,
        id: u16,
        count: u32,
    ) -> u64 {
        let at = PLAYER + container.offset() + (slot * ITEM_RECORD_BYTES) as u64;
        fake.put(at, &id.to_le_bytes());
        fake.put(at + 4, &count.to_le_bytes());
        fake.put(at + 0x18, &0x20_0000u32.to_le_bytes());
        at
    }

    #[test]
    fn item_arrays_are_read_after_the_equipment() {
        let fake = Fake::new();
        put_item(&fake, LiveItemContainer::Held, 161, 0x24AF, 3);
        put_item(&fake, LiveItemContainer::Storage, 2, 0x05E7, 6734);
        let read = read_character(&fake).unwrap();
        assert_eq!(
            &read.item(LiveItemContainer::Held, 161).unwrap()[..2],
            &0x24AFu16.to_le_bytes()
        );
        assert_eq!(
            &read.item(LiveItemContainer::Storage, 2).unwrap()[4..8],
            &6734u32.to_le_bytes()
        );
        // Held starts right after the equipment array and its count, as the
        // hovered 火男面具 did live (container + 0x927C8).
        assert_eq!(LiveItemContainer::Held.offset(), EQUIPMENT_OFFSET + 0x927C8);
        // Stored items sit after the 4000-slot storehouse equipment, where the
        // owner's 36 stored stacks were found live (player + 0x201118).
        assert_eq!(LiveItemContainer::Storage.offset(), 0x20_1118);

        let shifted = Fake::new();
        let start = PLAYER + LiveItemContainer::Storage.offset();
        shifted.put(start - 8, &0u64.to_le_bytes());
        assert!(read_character(&shifted).unwrap().items.is_err());

        let broken = Fake::new();
        let at = PLAYER + LiveItemContainer::Storage.offset();
        broken.put(at, &0x1234u16.to_le_bytes());
        let read = read_character(&broken).unwrap();
        assert!(read.items.is_err());
        assert!(read.record(5).is_some());
    }

    #[test]
    fn the_menu_cursor_resolves_to_an_item_slot() {
        let fake = with_open_menu(0);
        let at = put_item(&fake, LiveItemContainer::Held, 161, 0x24AF, 3);
        fake.put(
            MENU + DETAIL_WIDGET_OFFSET + DETAIL_ITEM_OFFSET,
            &at.to_le_bytes(),
        );
        assert_eq!(
            read_menu_selection(&fake).unwrap(),
            MenuSelection::Item {
                container: LiveItemContainer::Held,
                slot_index: 161,
                item_id: 0x24AF
            }
        );
    }

    #[test]
    fn equipment_batch_stops_after_first_failed_unlock_and_preserves_favorite() {
        use equipment_unlock::{apply, capture, EquipmentFlags, EquipmentFlagsEdit, UnlockOutcome};
        let fake = Fake::new();
        let bag = PLAYER + EQUIPMENT_OFFSET;
        for slot in 0..5 {
            fake.put(bag + slot * 240, &[1, 0]);
            fake.put(bag + slot * 240 + 0x18, &[0x85, 0x35, 0x32, 0x07]);
        }
        let reviewed = capture(&fake, CURRENT_CHARACTER_LAYOUT).unwrap();
        let edits = [1, 3, 4].map(|slot| EquipmentFlagsEdit {
            container: EquipmentFlags::Bag,
            slot,
        });
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: fake.creation,
        };
        fake.fail_field_write.set(Some(bag + 3 * 240 + 0x18));
        let outcome = apply(
            &fake,
            &mut writer,
            CURRENT_CHARACTER_LAYOUT,
            &reviewed,
            &edits,
            false,
        );
        let UnlockOutcome::Uncertain(partial) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(
            (
                partial.verified_unlocked,
                partial.remaining_locked,
                partial.first_failed_slot
            ),
            (1, 2, 3)
        );
        for slot in 0..5 {
            let flag = if slot == 1 { 0x81 } else { 0x85 };
            assert_eq!(
                fake.read(bag + slot * 240 + 0x18, 4).unwrap(),
                [flag, 0x35, 0x32, 0x07]
            );
        }
        writer.writes.clear();
        assert!(matches!(
            apply(
                &fake,
                &mut writer,
                CURRENT_CHARACTER_LAYOUT,
                &reviewed,
                &edits,
                false
            ),
            UnlockOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
    }

    #[test]
    fn equipment_unlock_reports_partial_failure_and_stops_before_next_slot() {
        use equipment_unlock::{apply, capture, EquipmentFlags, EquipmentFlagsEdit, UnlockOutcome};

        let fake = Fake::new();
        let bag = PLAYER + EQUIPMENT_OFFSET;
        let storehouse = bag - CONTAINER_BIAS + 0xE7740;
        for address in [bag, storehouse, storehouse + 0xE8] {
            fake.put(address, &[1, 0]);
            fake.put(address + 0x18, &[0x85, 0x35, 0x32, 0x07]);
        }
        let reviewed = capture(&fake, CURRENT_CHARACTER_LAYOUT).unwrap();
        let edits = [
            EquipmentFlagsEdit {
                container: EquipmentFlags::Bag,
                slot: 0,
            },
            EquipmentFlagsEdit {
                container: EquipmentFlags::Storehouse,
                slot: 0,
            },
            EquipmentFlagsEdit {
                container: EquipmentFlags::Storehouse,
                slot: 1,
            },
        ];
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: fake.creation,
        };
        fake.fail_field_write.set(Some(storehouse + 0x18));
        let outcome = apply(
            &fake,
            &mut writer,
            CURRENT_CHARACTER_LAYOUT,
            &reviewed,
            &edits,
            true,
        );
        let UnlockOutcome::Uncertain(partial) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(partial.verified_unlocked, 1);
        assert_eq!(partial.remaining_locked, 2);
        assert_eq!(partial.first_failed_container, EquipmentFlags::Storehouse);
        assert_eq!(partial.first_failed_slot, 0);
        assert_eq!(partial.failure_code.as_str(), "write_failed");
        assert_eq!(
            writer.writes,
            [
                (bag + 0x1A, vec![0x30]),
                (bag + 0x18, vec![0x81]),
                (storehouse + 0x1A, vec![0x30]),
                (storehouse + 0x18, vec![0x81]),
            ]
        );
        assert_eq!(fake.read(bag + 0x18, 4).unwrap(), [0x81, 0x35, 0x30, 0x07]);
        assert_eq!(
            fake.read(storehouse + 0x18, 4).unwrap(),
            [0x85, 0x35, 0x30, 0x07]
        );
        assert_eq!(
            fake.read(storehouse + 0xE8 + 0x18, 4).unwrap(),
            [0x85, 0x35, 0x32, 0x07]
        );
        writer.writes.clear();
        assert!(matches!(
            apply(
                &fake,
                &mut writer,
                CURRENT_CHARACTER_LAYOUT,
                &reviewed,
                &edits,
                true,
            ),
            UnlockOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
    }

    #[test]
    fn equipment_unlock_refuses_unverified_storehouse_and_allows_bag() {
        use equipment_unlock::{apply, capture, EquipmentFlags, EquipmentFlagsEdit, UnlockOutcome};

        let fake = Fake::new();
        let bag = PLAYER + EQUIPMENT_OFFSET;
        let capacity = bag - CONTAINER_BIAS + 0x1CA040;
        fake.put(bag, &[1, 0]);
        fake.put(bag + 0x18, &[0x04, 0x00, 0x02, 0x00]);
        fake.put(capacity, &3999u64.to_le_bytes());
        let reviewed = capture(&fake, CURRENT_CHARACTER_LAYOUT).unwrap();
        assert!(reviewed.storehouse.is_none());
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: fake.creation,
        };
        let storehouse = EquipmentFlagsEdit {
            container: EquipmentFlags::Storehouse,
            slot: 0,
        };
        assert!(matches!(
            apply(
                &fake,
                &mut writer,
                CURRENT_CHARACTER_LAYOUT,
                &reviewed,
                &[storehouse],
                false,
            ),
            UnlockOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
        let bag_edit = EquipmentFlagsEdit {
            container: EquipmentFlags::Bag,
            slot: 0,
        };
        assert_eq!(
            apply(
                &fake,
                &mut writer,
                CURRENT_CHARACTER_LAYOUT,
                &reviewed,
                &[bag_edit],
                false,
            ),
            UnlockOutcome::Verified { unlocked: 1 }
        );
        assert_eq!(writer.writes, [(bag + 0x18, vec![0])]);
        assert_eq!(fake.read(bag + 0x1A, 1).unwrap(), [0x02]);
    }

    #[test]
    fn an_item_edit_writes_only_the_count() {
        let fake = Fake::new();
        let at = put_item(&fake, LiveItemContainer::Storage, 2, 0x05E7, 6734);
        let read = read_character(&fake).unwrap();
        let original = read.item(LiveItemContainer::Storage, 2).unwrap().to_vec();
        let mut replacement = original.clone();
        replacement[4..8].copy_from_slice(&9999u32.to_le_bytes());
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: 77,
        };
        let edit = LiveEdit::Item {
            container: LiveItemContainer::Storage,
            slot_index: 2,
            expected: original.clone(),
            replacement: replacement.clone(),
        };
        assert_eq!(
            apply_live_edits(&fake, &mut writer, 42, &[edit]),
            LiveEditOutcome::Verified
        );
        assert_eq!(writer.writes, vec![(at + 4, vec![0x0F, 0x27])]);

        let mut sneaky = replacement;
        sneaky[0] = 0x99;
        let rejected = LiveEdit::Item {
            container: LiveItemContainer::Storage,
            slot_index: 2,
            expected: read_character(&fake)
                .unwrap()
                .item(LiveItemContainer::Storage, 2)
                .unwrap()
                .to_vec(),
            replacement: sneaky,
        };
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: 77,
        };
        assert!(matches!(
            apply_live_edits(&fake, &mut writer, 42, &[rejected]),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
    }

    #[test]
    fn a_foreign_vtable_or_container_fails_closed() {
        let fake = Fake::new();
        fake.put(PLAYER, &0u64.to_le_bytes());
        assert!(read_character(&fake).is_err());
        let fake = Fake::new();
        fake.put(0x3_0000_0000, &0x1234u64.to_le_bytes());
        assert!(read_character(&fake).is_err());
    }

    #[test]
    fn edits_write_only_changed_bytes_after_every_check_passes() {
        let fake = Fake::new();
        let read = read_character(&fake).unwrap();
        let original = read.record(5).unwrap().to_vec();
        let mut replacement = original.clone();
        replacement[0x0A] = 20;
        let edits = [
            LiveEdit::Currency {
                currency: LiveCurrency::Gold,
                expected: 19_072_714,
                replacement: 19_072_715,
            },
            LiveEdit::Equipment {
                slot_index: 5,
                expected: original,
                replacement: replacement.clone(),
            },
        ];
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: 77,
        };
        assert_eq!(
            apply_live_edits(&fake, &mut writer, 42, &edits),
            LiveEditOutcome::Verified
        );
        assert_eq!(writer.writes.len(), 2);
        assert_eq!(writer.writes[0], (PLAYER + 0x18, vec![0xCB]));
        let record = PLAYER + EQUIPMENT_OFFSET + 5 * EQUIPMENT_RECORD_BYTES as u64;
        assert_eq!(writer.writes[1], (record + 0x0A, vec![20]));
        let after = read_character(&fake).unwrap();
        assert_eq!(after.record(5).unwrap(), replacement.as_slice());
    }

    #[test]
    fn a_stale_value_or_another_process_writes_nothing() {
        let fake = Fake::new();
        let stale = [
            LiveEdit::Currency {
                currency: LiveCurrency::Amrita,
                expected: 1,
                replacement: 5,
            },
            LiveEdit::Currency {
                currency: LiveCurrency::Gold,
                expected: 19_072_714,
                replacement: 0,
            },
        ];
        let mut writer = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: 77,
        };
        assert!(matches!(
            apply_live_edits(&fake, &mut writer, 42, &stale),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
        let fresh = [stale[1].clone()];
        assert!(matches!(
            apply_live_edits(&fake, &mut writer, 43, &fresh),
            LiveEditOutcome::Rejected(_)
        ));
        let mut recycled = Writer {
            fake: &fake,
            writes: Vec::new(),
            creation: 78,
        };
        assert!(matches!(
            apply_live_edits(&fake, &mut recycled, 42, &fresh),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty() && recycled.writes.is_empty());
    }
    const DATA: u64 = 0x5_0000_0000;
    const PARENT: u64 = 0x6_0000_0000;
    const U: u64 = 0x7_0000_0000;
    fn pc30001_memory() -> Fake {
        let f = Fake::new();
        let ptr = |a: u64, v: u64| f.put(a, &v.to_le_bytes());
        ptr(BASE + 0x4EB40C0, PLAYER);
        ptr(PLAYER, BASE + 0x4356FA8);
        ptr(BASE + 0x4EB3DA0, BASE + 0x4800000);
        ptr(BASE + 0x4800000, DATA);
        for (offset, n) in [
            (0x927D0, 2500),
            (0xE7738, 1500),
            (0x1CA040, 4000),
            (0x1E0AC8, 400),
            (0x23B4E0, 400),
        ] {
            ptr(DATA + offset, n);
        }
        ptr(BASE + 0x48F9F90, BASE + 0x48FAC90);
        ptr(BASE + 0x48FAC80, BASE + 0x435F978);
        ptr(BASE + 0x48FAC90, U);
        ptr(BASE + 0x48FAC90 + 54 * 8, PARENT);
        ptr(U, BASE + 0x4336230);
        for (i, rva) in crate::pc30001::MENU_METHODS.iter().enumerate() {
            ptr(BASE + 0x4336230 + 8 * i as u64, BASE + rva);
        }
        ptr(PARENT, BASE + 0x434ABF8);
        ptr(PARENT + 0x10, 54);
        ptr(BASE + 0x434ABF8 + 0x128, BASE + 0x325140);
        ptr(BASE + 0x434ABF8 + 0xB0, BASE + 0x21C50D4);
        ptr(PARENT + 0xDC8, 1);
        f.put(BASE + 0x2525DC7, &[0x48, 0x8B, 0x81, 0xB8, 1, 0, 0]);
        f.put(PARENT + 0x1D, &[1]);
        f
    }

    #[test]
    fn pc30001_item_cursor_checks_alignment_and_serial() -> Result<(), RuntimeError> {
        let f = pc30001_memory();
        let cursor = PARENT + 0xDC0 + 0x1B8;
        let read = || read_menu_selection_with_layout(&f, PC_V30001_CHARACTER_LAYOUT);
        for (container, offset, slot_index) in [
            (LiveItemContainer::Held, 0x927D8, 1499),
            (LiveItemContainer::Storage, 0x1CA048, 399),
        ] {
            let item = DATA + offset + (slot_index * ITEM_RECORD_BYTES) as u64;
            f.put(cursor, &item.to_le_bytes());
            f.put(item, &0u16.to_le_bytes());
            assert_eq!(read()?, MenuSelection::NoSelection);
            f.put(item, &7u16.to_le_bytes());
            f.put(item + 0x28, &77u64.to_le_bytes());
            assert_eq!(
                registry_selection(&f, crate::pc30001::Pc3Build::V30001)?.serial,
                77
            );
            assert_eq!(
                read()?,
                MenuSelection::Item {
                    container,
                    slot_index,
                    item_id: 7,
                }
            );
            f.put(cursor, &(item + 1).to_le_bytes());
            f.put(item + 1, &7u16.to_le_bytes());
            assert!(read().is_err());
        }
        let other = DATA + 0x300000;
        f.put(cursor, &other.to_le_bytes());
        f.put(other, &7u16.to_le_bytes());
        assert_eq!(read()?, MenuSelection::Other { item_id: 7 });
        f.put(other, &0u16.to_le_bytes());
        assert_eq!(read()?, MenuSelection::NoSelection);
        Ok(())
    }

    #[test]
    fn pc30001_cursor_requires_visible_slot_54_and_exact_boundaries() -> Result<(), RuntimeError> {
        let f = pc30001_memory();
        let read = || read_menu_selection_with_layout(&f, PC_V30001_CHARACTER_LAYOUT);
        let cursor = PARENT + 0xDC0 + 0x1B8;
        for (address, expected) in [
            (
                DATA + 0x10 + 2499 * 0xF0,
                MenuSelection::Equipment {
                    slot_index: 2499,
                    item_id: 7,
                },
            ),
            (
                DATA + 0x224A60 + 399 * 0xE8,
                MenuSelection::Scroll {
                    slot_index: 399,
                    item_id: 7,
                },
            ),
        ] {
            f.put(cursor, &address.to_le_bytes());
            f.put(address, &7u16.to_le_bytes());
            f.put(address + 0x28, &77u64.to_le_bytes());
            assert_eq!(read()?, expected);
            f.put(cursor, &(address + 1).to_le_bytes());
            assert!(read().is_err());
        }
        f.put(cursor, &u64::MAX.to_le_bytes());
        for (closed, open) in [(0, 0), (1, 0), (1, 1)] {
            f.put(U + 0x1C, &[closed]);
            f.put(PARENT + 0x1D, &[open]);
            assert_eq!(
                read()?,
                MenuSelection::Closed {
                    reason: ClosedMenuReason::Flags { closed, open }
                }
            );
        }
        f.put(U + 0x1C, &[0]);
        f.put(PARENT + 0x1D, &[1]);
        f.put(PARENT + 0xDC8, &[0]);
        assert_eq!(read()?, MenuSelection::NoSelection);
        f.put(BASE + 0x434ABF8 + 0xB0, &[0]);
        assert!(read().is_err());
        Ok(())
    }

    #[test]
    fn pc30001_separate_player_and_inventory_roots() -> Result<(), RuntimeError> {
        let f = pc30001_memory();
        f.put(DATA + 0x10, &77u16.to_le_bytes());
        let version = character_layout("3.0.1.0").ok_or_else(|| layout("missing version"))?;
        let character = read_character_with_layout(&f, version)?;
        assert_eq!(character.player, PLAYER);
        assert_eq!(&character.equipment[..2], &77u16.to_le_bytes());
        assert!(character.items.is_ok());
        assert_eq!(
            LiveItemContainer::Held.offset() - EQUIPMENT_OFFSET + 0x10,
            0x927D8
        );
        f.put(DATA + 0x23B4E0, &0u64.to_le_bytes());
        assert!(read_character_with_layout(&f, version).is_err());
        Ok(())
    }

    #[test]
    fn pc30001_held_items_accept_non_stackable_owned_records_and_reject_unknown_flags(
    ) -> Result<(), RuntimeError> {
        let f = pc30001_memory();
        let version = character_layout("3.0.1.0").ok_or_else(|| layout("missing version"))?;
        let held_base = DATA + 0x927D8;
        let write_item = |slot: usize, item_id: u16, value_u32: u32, flags: u32| {
            let addr = held_base + (slot * ITEM_RECORD_BYTES) as u64;
            f.put(addr, &item_id.to_le_bytes());
            f.put(addr + 0x04, &value_u32.to_le_bytes());
            f.put(addr + 0x18, &flags.to_le_bytes());
        };
        write_item(0, 0x05E7, 15, 0x20_0000);
        write_item(2, 0x2224, 0, 0x00_0081);
        write_item(3, 0x8DB5, 0, 0x10_0080);
        write_item(4, 0xD2A9, 9010, 0x00_0080);

        let character = read_character_with_layout(&f, version)?;
        assert!(character.items.is_ok(), "{:?}", character.items.err());
        let slot0 = character.item(LiveItemContainer::Held, 0).expect("slot 0");
        assert_eq!(&slot0[..2], &0x05E7u16.to_le_bytes());
        assert_eq!(&slot0[0x18..0x1C], &0x20_0000u32.to_le_bytes());
        for (slot, expected_id, expected_flags) in [
            (2usize, 0x2224u16, 0x00_0081u32),
            (3, 0x8DB5, 0x10_0080),
            (4, 0xD2A9, 0x00_0080),
        ] {
            let record = character
                .item(LiveItemContainer::Held, slot)
                .expect("owned slot");
            assert_eq!(&record[..2], &expected_id.to_le_bytes());
            assert_eq!(&record[0x18..0x1C], &expected_flags.to_le_bytes());
        }

        let last = LiveItemContainer::Held.slots() - 1;
        write_item(last, 0x9999, 1, 0);
        write_item(0, 0x2224, 1, 0x40);
        let first = read_character_with_layout(&f, version)?.items.unwrap_err();
        assert_eq!(first, "the held item array holds a record without recognized item flags (slot=0, item_id=0x2224, flags=0x00000040)");

        write_item(0, 0x05E7, 15, 0x20_0040);
        let final_slot = read_character_with_layout(&f, version)?.items.unwrap_err();
        assert_eq!(final_slot, format!("the held item array holds a record without recognized item flags (slot={last}, item_id=0x9999, flags=0x00000000)"));

        write_item(last, 0x9999, 1, 0x80_0040);
        write_item(1, 0, 0, 0x40);
        assert!(read_character_with_layout(&f, version)?.items.is_ok());
        Ok(())
    }

    #[test]
    fn pc30101_new_item_updates_only_the_reviewed_slot_and_owner() {
        let f = pc30001_memory();
        let build = crate::pc30001::Pc3Build::V30101;
        let manager = BASE + 0x4800000;
        f.put(BASE + build.player(), &PLAYER.to_le_bytes());
        f.put(PLAYER, &(BASE + build.player_vtable()).to_le_bytes());
        f.put(BASE + build.manager(), &manager.to_le_bytes());
        f.put(manager, &DATA.to_le_bytes());
        let slot_index = 9;
        let at = DATA + CONTAINER_BIAS + (slot_index * EQUIPMENT_RECORD_BYTES) as u64;
        let mut expected = vec![0x45; EQUIPMENT_RECORD_BYTES];
        expected[0x18] = 0x84;
        f.put(at, &expected);
        let mut replacement = expected.clone();
        replacement[0x18] |= 2;
        let edits = [LiveEdit::Equipment {
            slot_index,
            expected: expected.clone(),
            replacement: replacement.clone(),
        }];
        let mut writer = Writer {
            fake: &f,
            writes: Vec::new(),
            creation: f.creation,
        };
        let apply = |w: &mut Writer<'_>, owner| {
            apply_live_edits_for_owner(&f, w, 42, &edits, PC_V30101_CHARACTER_LAYOUT, Some(owner))
        };
        let owner = InventoryOwner {
            manager,
            data: DATA,
        };
        for other in [
            InventoryOwner {
                manager: manager + 8,
                ..owner
            },
            InventoryOwner {
                data: DATA + 8,
                ..owner
            },
        ] {
            assert!(matches!(
                apply(&mut writer, other),
                LiveEditOutcome::Rejected(_)
            ));
        }
        f.put(at + 0x58, &[0x19]);
        assert!(matches!(
            apply(&mut writer, owner),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
        f.put(at, &expected);
        assert_eq!(apply(&mut writer, owner), LiveEditOutcome::Verified);
        assert_eq!(writer.writes, vec![(at + 0x18, vec![0x86])]);
        assert_eq!(f.read(at, EQUIPMENT_RECORD_BYTES).unwrap(), replacement);
        assert!(matches!(
            apply(&mut writer, owner),
            LiveEditOutcome::Rejected(_)
        ));
        assert_eq!(writer.writes.len(), 1);
    }

    #[test]
    fn pc30002_separate_roots_and_menu_selection() -> Result<(), RuntimeError> {
        let f = Fake::new();
        let build = crate::pc30001::Pc3Build::V30002;
        let ptr = |a: u64, v: u64| f.put(a, &v.to_le_bytes());
        ptr(BASE + build.player(), PLAYER);
        ptr(PLAYER, BASE + build.player_vtable());
        ptr(BASE + build.manager(), BASE + 0x4800000);
        ptr(BASE + 0x4800000, DATA);
        for (offset, n) in [
            (0x927D0, 2500),
            (0xE7738, 1500),
            (0x1CA040, 4000),
            (0x1E0AC8, 400),
            (0x23B4E0, 400),
        ] {
            ptr(DATA + offset, n);
        }
        ptr(BASE + build.menu_owner_slot(), BASE + build.menu_registry());
        ptr(
            BASE + build.menu_registry_vtable_slot(),
            BASE + build.menu_registry_vtable(),
        );
        ptr(BASE + build.menu_registry(), U);
        ptr(BASE + build.menu_registry() + 54 * 8, PARENT);
        ptr(U, BASE + build.menu_vtable());
        for (i, rva) in build.menu_methods().iter().enumerate() {
            ptr(BASE + build.menu_vtable() + 8 * i as u64, BASE + rva);
        }
        ptr(PARENT, BASE + build.menu_parent_vtable());
        ptr(PARENT + 0x10, 54);
        ptr(
            BASE + build.menu_parent_vtable() + 0x128,
            BASE + build.menu_parent_vt_128(),
        );
        ptr(
            BASE + build.menu_parent_vtable() + 0xB0,
            BASE + build.menu_parent_vt_b0(),
        );
        ptr(PARENT + 0xDC8, 1);
        f.put(
            BASE + build.menu_detail_read(),
            &[0x48, 0x8B, 0x81, 0xB8, 1, 0, 0],
        );
        f.put(PARENT + 0x1D, &[1]);
        f.put(DATA + 0x10, &88u16.to_le_bytes());

        let version = character_layout(crate::pc30001::V30002_VERSION)
            .ok_or_else(|| layout("missing version"))?;
        let character = read_character_with_layout(&f, version)?;
        assert_eq!(character.player, PLAYER);
        assert_eq!(&character.equipment[..2], &88u16.to_le_bytes());

        let item = DATA + 0x224A60 + 12 * 0xE8;
        f.put(PARENT + 0xDC0 + 0x1B8, &item.to_le_bytes());
        f.put(item, &9u16.to_le_bytes());
        f.put(item + 0x28, &99u64.to_le_bytes());
        assert_eq!(
            read_menu_selection_with_layout(&f, version)?,
            MenuSelection::Scroll {
                slot_index: 12,
                item_id: 9,
            }
        );
        Ok(())
    }
}
