//! PC 3.0.2.0 and PC 3.1.1.0 Blood Jade and cumulative boon reads and guarded field edits.
use crate::character::{
    locate_roots, read_item_array, LiveEditOutcome, LiveItemContainer, ITEM_RECORD_BYTES,
};
use crate::inventory::InventoryMemory;
use crate::mutation::memory::TargetProcess;
use crate::player_build::PlayerBuild;
use crate::RuntimeError;
use nioh3_domain::shura_jade::{Balances, HELD_CAP as MAX_QUANTITY};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const STAT_GLOBAL: u64 = 0x4eb50e8;
const PC30101_STAT_GLOBAL: u64 = 0x4eba0f8;
const STAT_COUNT: usize = 0x384;
const STAT_INDEX: usize = 0x330;
const MAX_CUMULATIVE: u32 = 9999;
const SPEND_MAP_OFFSET: u64 = 0x5e30;
const SPEND_LOOP_RVA: u64 = 0x1149199;
const PC30101_SPEND_LOOP_RVA: u64 = 0x114af1d;
const SPEND_LOOP: [u8; 23] = [
    0x48, 0x8b, 0x88, 0x38, 0x5e, 0, 0, 0x48, 0x8b, 0x01, 0x48, 0x3b, 0xc1, 0x74, 0x08, 0x03, 0x50,
    0x18, 0x48, 0x8b, 0x00, 0xeb, 0xf3,
];
const SPEND_NODE_LIMIT: u64 = 6;
const BOON_KEYS: [u32; 6] = [0x67f9, 0x5f35, 0x0360, 0xfd37, 0x3b1e, 0x59e5];
const ITEM_ID: [u8; 2] = 0x6a7fu16.to_le_bytes();
const SITES: [(u64, [u8; 16]); 5] = [
    (
        0x23e3318,
        [
            0x85, 0xd2, 0x74, 0x13, 0x48, 0x8b, 0x01, 0x01, 0x90, 0x70, 0x5e, 0, 0, 0x48, 0x8b,
            0x01,
        ],
    ),
    (
        0x23e3330,
        [
            0x85, 0xd2, 0x74, 0x09, 0x48, 0x8b, 0x01, 0x01, 0x90, 0x78, 0x5e, 0, 0, 0xc3, 0xcc,
            0xcc,
        ],
    ),
    (
        0x5824dc,
        [
            0xb9, 0x7f, 0x6a, 0, 0, 0x66, 0x3b, 0xc1, 0x75, 0x1f, 0x48, 0x8b, 0xcf, 0xe8, 0x66,
            0x38,
        ],
    ),
    (
        0x5824ee,
        [
            0x48, 0x8b, 0x0d, 0xf3, 0x2b, 0x93, 0x04, 0xba, 0x30, 0x03, 0, 0, 0x44, 0x8b, 0xc0,
            0xe8,
        ],
    ),
    (
        0x5810be,
        [
            0x48, 0x8b, 0x01, 0x44, 0x0f, 0xb7, 0xca, 0x4e, 0x8b, 0x54, 0xc8, 0x10, 0x49, 0x8b,
            0xc2, 0x48,
        ],
    ),
];
const PC30101_SITES: [(u64, [u8; 16]); 5] = [
    (
        0x23e6eec,
        [
            0x85, 0xd2, 0x74, 0x13, 0x48, 0x8b, 0x01, 0x01, 0x90, 0x70, 0x5e, 0, 0, 0x48, 0x8b,
            0x01,
        ],
    ),
    (
        0x23e6f04,
        [
            0x85, 0xd2, 0x74, 0x09, 0x48, 0x8b, 0x01, 0x01, 0x90, 0x78, 0x5e, 0, 0, 0xc3, 0xcc,
            0xcc,
        ],
    ),
    (
        0x58256c,
        [
            0xb9, 0x7f, 0x6a, 0, 0, 0x66, 0x3b, 0xc1, 0x75, 0x1f, 0x48, 0x8b, 0xcf, 0xe8, 0x36,
            0x41,
        ],
    ),
    (
        0x58257e,
        [
            0x48, 0x8b, 0x0d, 0x73, 0x7b, 0x93, 0x04, 0xba, 0x30, 0x03, 0, 0, 0x44, 0x8b, 0xc0,
            0xe8,
        ],
    ),
    (
        0x58114e,
        [
            0x48, 0x8b, 0x01, 0x44, 0x0f, 0xb7, 0xca, 0x4e, 0x8b, 0x54, 0xc8, 0x10, 0x49, 0x8b,
            0xc2, 0x48,
        ],
    ),
];
const PC30101_MERCHANT_SPENT_SITE: (u64, [u8; 16]) = (
    0x11495a0,
    [
        0x85, 0xd2, 0x74, 0x09, 0x48, 0x8b, 0x01, 0x01, 0x90, 0x7c, 0x5e, 0x00, 0x00, 0xc3, 0xcc,
        0xcc,
    ],
);

#[derive(Clone, Copy)]
struct ShuraOffsets {
    stat_global: u64,
    spend_loop_rva: u64,
    sites: &'static [(u64, [u8; 16])],
    merchant_spent_site: Option<(u64, [u8; 16])>,
    merchant_spent_offset: Option<u64>,
}

impl ShuraOffsets {
    fn for_build(build: PlayerBuild) -> Result<Self, RuntimeError> {
        match build {
            PlayerBuild::Pc30002 => Ok(Self {
                stat_global: STAT_GLOBAL,
                spend_loop_rva: SPEND_LOOP_RVA,
                sites: &SITES,
                merchant_spent_site: None,
                merchant_spent_offset: build.merchant_spent_offset(),
            }),
            PlayerBuild::Pc30101 => Ok(Self {
                stat_global: PC30101_STAT_GLOBAL,
                spend_loop_rva: PC30101_SPEND_LOOP_RVA,
                sites: &PC30101_SITES,
                merchant_spent_site: Some(PC30101_MERCHANT_SPENT_SITE),
                merchant_spent_offset: build.merchant_spent_offset(),
            }),
            PlayerBuild::Pc202 => Err(fail("verified PC 3.0.2.0 or 3.1.1.0 is required")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
    Gain(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Quantity,
    CountA,
    CountB,
    Stat,
    NotificationPending,
}

impl Field {
    pub fn name(self) -> &'static str {
        match self {
            Self::Quantity => "quantity",
            Self::CountA => "count_a",
            Self::CountB => "count_b",
            Self::Stat => "stat",
            Self::NotificationPending => "notification_pending",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub field: Field,
    address: u64,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteProgress {
    Attempting(usize),
    Confirmed(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub pid: u32,
    pub birth: u64,
    build: PlayerBuild,
    pub quantity: Option<u32>,
    pub count_a: u32,
    pub merchant_spent: u32,
    pub notification_pending: Option<bool>,
    pub count_b: u32,
    pub stat: u64,
    owner: u64,
    wrapper: u64,
    stat_target: StatTarget,
    spend_ledger: Option<SpendLedger>,
    stack_address: Option<u64>,
    stack_record: Option<[u8; ITEM_RECORD_BYTES]>,
}

fn fail(detail: &str) -> RuntimeError {
    RuntimeError::InventoryChain {
        detail: format!("Shura Blood Jade: {detail}"),
    }
}

fn word<const N: usize>(
    memory: &dyn InventoryMemory,
    address: u64,
) -> Result<[u8; N], RuntimeError> {
    memory
        .read(address, N)?
        .try_into()
        .map_err(|_| fail("short field read"))
}

fn pointer(memory: &dyn InventoryMemory, address: u64) -> Result<u64, RuntimeError> {
    let value = u64::from_le_bytes(word(memory, address)?);
    if !(0x10000..=0x7fff_ffff_fff8).contains(&value) || value % 8 != 0 {
        return Err(fail("invalid pointer"));
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StatTarget {
    manager: u64,
    table: u64,
}

impl StatTarget {
    fn address(self) -> u64 {
        self.table + 0x10 + (STAT_INDEX * 8) as u64
    }
}

fn resolve_stat(
    memory: &dyn InventoryMemory,
    offsets: ShuraOffsets,
) -> Result<(StatTarget, u64), RuntimeError> {
    let manager = pointer(memory, memory.module_base() + offsets.stat_global)?;
    let table = pointer(memory, manager)?;
    let byte_len = STAT_COUNT * 8;
    let start = table + 0x10;
    if start + byte_len as u64 > 0x8000_0000_0000 {
        return Err(fail("invalid stat table bounds"));
    }
    let data = memory.read(start, byte_len)?;
    if data.len() != byte_len {
        return Err(fail("stat table is truncated"));
    }
    let index = STAT_INDEX * 8;
    let value = data[index..index + 8]
        .try_into()
        .map(u64::from_le_bytes)
        .map_err(|_| fail("stat table is truncated"))?;
    Ok((StatTarget { manager, table }, value))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SpendLedger {
    sentinel: u64,
    entries: Vec<(u64, u32, u32)>,
    paid: u64,
}

fn read_spend_ledger(
    memory: &dyn InventoryMemory,
    owner: u64,
    offsets: ShuraOffsets,
) -> Result<SpendLedger, RuntimeError> {
    if word(memory, memory.module_base() + offsets.spend_loop_rva)? != SPEND_LOOP {
        return Err(RuntimeError::SignatureMismatch {
            site: "shura_jade_spend_loop".into(),
            rva: offsets.spend_loop_rva,
        });
    }
    let map = owner + SPEND_MAP_OFFSET;
    let sentinel = pointer(memory, map + 8)?;
    let count = u64::from_le_bytes(word(memory, map + 0x10)?);
    if count > SPEND_NODE_LIMIT {
        return Err(fail("spend map exceeds the verified bounds"));
    }
    let mut node = pointer(memory, sentinel)?;
    let mut previous = sentinel;
    let mut seen = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut entries = Vec::new();
    let mut paid = 0u64;
    for _ in 0..count {
        if node == sentinel || !seen.insert(node) || pointer(memory, node + 8)? != previous {
            return Err(fail("invalid spend map links"));
        }
        let key = u32::from_le_bytes(word(memory, node + 0x10)?);
        if !BOON_KEYS.contains(&key) || !keys.insert(key) {
            return Err(fail("unknown or duplicate War Realm Boon key"));
        }
        let amount = u32::from_le_bytes(word(memory, node + 0x18)?);
        paid = paid
            .checked_add(u64::from(amount))
            .ok_or_else(|| fail("spend subtotal exceeds the verified bounds"))?;
        entries.push((node, key, amount));
        previous = node;
        node = pointer(memory, node)?;
    }
    if node != sentinel || pointer(memory, sentinel + 8)? != previous {
        return Err(fail("spend map does not close at its sentinel"));
    }
    Ok(SpendLedger {
        sentinel,
        entries,
        paid,
    })
}

fn read_once(memory: &dyn InventoryMemory, build: PlayerBuild) -> Result<Snapshot, RuntimeError> {
    let offsets = ShuraOffsets::for_build(build)?;
    let base = memory.module_base();
    for &(rva, signature) in offsets.sites {
        if word::<16>(memory, base + rva)? != signature {
            return Err(RuntimeError::SignatureMismatch {
                site: "shura_jade".into(),
                rva,
            });
        }
    }
    if let Some((rva, signature)) = offsets.merchant_spent_site {
        if word::<16>(memory, base + rva)? != signature {
            return Err(RuntimeError::SignatureMismatch {
                site: "shura_jade_merchant_spent".into(),
                rva,
            });
        }
    }
    let roots = locate_roots(memory, build.character_layout())?;
    let owner = roots.player;
    let wrapper = pointer(memory, base + build.wrapper_rva())?;
    if pointer(memory, wrapper)? != owner {
        return Err(fail("player roots disagree"));
    }
    let (stat_target, stat) = resolve_stat(memory, offsets)?;

    let held = LiveItemContainer::Held;
    let items = read_item_array(memory, roots, held).map_err(|detail| fail(&detail))?;
    let mut stack = None;
    for (slot, record) in items.as_chunks::<ITEM_RECORD_BYTES>().0.iter().enumerate() {
        if record[..2] != ITEM_ID {
            continue;
        }
        let flags = u32::from_le_bytes([record[0x18], record[0x19], record[0x1a], record[0x1b]]);
        let quantity = u32::from_le_bytes([record[4], record[5], record[6], record[7]]);
        if flags & 0x20_0000 == 0 || flags & 0x80_0000 != 0 || quantity > MAX_QUANTITY {
            return Err(fail("unrecognized Blood Jade stack"));
        }
        let address = roots.items(held) + (slot * ITEM_RECORD_BYTES + 4) as u64;
        if stack.replace((quantity, address, *record)).is_some() {
            return Err(fail("multiple held Blood Jade stacks"));
        }
    }

    let notification_pending = word(memory, owner + 0x5e74)
        .ok()
        .and_then(|flag| match flag {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        });
    let merchant_spent = match offsets.merchant_spent_offset {
        Some(offset) => u32::from_le_bytes(word(memory, owner + offset)?),
        None => 0,
    };
    let spend_ledger = read_spend_ledger(memory, owner, offsets).ok();
    let process = memory.process();
    Ok(Snapshot {
        pid: process.pid,
        birth: process.creation_filetime,
        build,
        quantity: stack.map(|(quantity, _, _)| quantity),
        count_a: u32::from_le_bytes(word(memory, owner + 0x5e70)?),
        merchant_spent,
        notification_pending,
        count_b: u32::from_le_bytes(word(memory, owner + 0x5e78)?),
        stat,
        owner,
        wrapper,
        stat_target,
        spend_ledger,
        stack_address: stack.map(|(_, address, _)| address),
        stack_record: stack.map(|(_, _, record)| record),
    })
}

pub fn snapshot(
    memory: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<Snapshot, RuntimeError> {
    ShuraOffsets::for_build(build)?;
    let first = read_once(memory, build)?;
    if first != read_once(memory, build)? || memory.recheck_creation_filetime()? != first.birth {
        return Err(fail("process or Blood Jade fields changed during read"));
    }
    Ok(first)
}

impl Snapshot {
    pub fn build(&self) -> PlayerBuild {
        self.build
    }

    pub fn paid(&self) -> Option<u64> {
        self.spend_ledger.as_ref().map(|ledger| ledger.paid)
    }

    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-shura-jade/v2:{self:?}"))
        )
    }

    pub fn plan(&self, edit: Edit) -> Result<(Self, Vec<Patch>), RuntimeError> {
        let mut next = self.clone();
        let mut patches = Vec::new();
        let mut push = |field, address, before: &[u8], after: &[u8]| {
            if before != after {
                patches.push(Patch {
                    field,
                    address,
                    before: before.to_vec(),
                    after: after.to_vec(),
                });
            }
        };
        match edit {
            Edit::Quantity(quantity) if quantity <= MAX_QUANTITY => {
                let address = self
                    .stack_address
                    .ok_or_else(|| fail("held Blood Jade stack is absent"))?;
                let original = self
                    .quantity
                    .ok_or_else(|| fail("held Blood Jade stack is absent"))?;
                let mut record = self
                    .stack_record
                    .ok_or_else(|| fail("held Blood Jade record is absent"))?;
                let after = quantity.to_le_bytes();
                push(Field::Quantity, address, &original.to_le_bytes(), &after);
                record[4..8].copy_from_slice(&after);
                next.quantity = Some(quantity);
                next.stack_record = Some(record);
            }
            Edit::Quantity(_) => return Err(fail("quantity exceeds 9999")),
            Edit::CountA(n) => {
                let paid = self
                    .paid()
                    .ok_or_else(|| fail("War Realm Boon spend ledger unavailable"))?;
                let total_spent = paid
                    .checked_add(u64::from(self.merchant_spent))
                    .ok_or_else(|| fail("War Realm Boon spend subtotal exceeds bounds"))?;
                if u64::from(n) < total_spent {
                    return Err(fail("War Realm Boon budget is below the amount spent"));
                }
                next.count_a = n;
                push(
                    Field::CountA,
                    self.owner + 0x5e70,
                    &self.count_a.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
            Edit::CountB(n) if n <= MAX_CUMULATIVE => {
                next.count_b = n;
                push(
                    Field::CountB,
                    self.owner + 0x5e78,
                    &self.count_b.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
            Edit::CountB(_) => return Err(fail("cumulative acquisition exceeds 9999")),
            Edit::Stat(n) => {
                next.stat = n;
                push(
                    Field::Stat,
                    self.stat_target.address(),
                    &self.stat.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
            Edit::Gain(delta) => {
                let gain = Balances {
                    quantity: self.quantity,
                    count_a: self.count_a,
                    paid: self.paid(),
                    merchant_spent: self.merchant_spent,
                    count_b: self.count_b,
                    stat: Some(self.stat),
                    notification_pending: self.notification_pending,
                }
                .gain(delta)
                .map_err(RuntimeError::ShuraJadeGain)?;
                let address = self
                    .stack_address
                    .ok_or_else(|| fail("held Blood Jade stack is absent"))?;
                let mut record = self
                    .stack_record
                    .ok_or_else(|| fail("held Blood Jade record is absent"))?;
                let quantity = gain.quantity.to_le_bytes();
                push(Field::Quantity, address, &record[4..8], &quantity);
                record[4..8].copy_from_slice(&quantity);
                push(
                    Field::CountA,
                    self.owner + 0x5e70,
                    &self.count_a.to_le_bytes(),
                    &gain.count_a.to_le_bytes(),
                );
                push(
                    Field::CountB,
                    self.owner + 0x5e78,
                    &self.count_b.to_le_bytes(),
                    &gain.count_b.to_le_bytes(),
                );
                push(
                    Field::Stat,
                    self.stat_target.address(),
                    &self.stat.to_le_bytes(),
                    &gain.stat.to_le_bytes(),
                );
                push(
                    Field::NotificationPending,
                    self.owner + 0x5e74,
                    &[u8::from(gain.previous_notification)],
                    &[1],
                );
                next.quantity = Some(gain.quantity);
                next.stack_record = Some(record);
                next.count_a = gain.count_a;
                next.count_b = gain.count_b;
                next.stat = gain.stat;
                next.notification_pending = Some(true);
            }
        }
        if patches.is_empty() {
            return Err(fail("nothing to change"));
        }
        Ok((next, patches))
    }
}

fn target_still_matches(
    memory: &dyn InventoryMemory,
    reviewed: &Snapshot,
    next: &Snapshot,
    written: &[Patch],
    remaining: &[Patch],
    edit: Edit,
) -> Result<bool, RuntimeError> {
    let build = reviewed.build;
    let offsets = ShuraOffsets::for_build(build)?;
    let Some(pc3) = build.pc3_build() else {
        return Ok(false);
    };
    let base = memory.module_base();
    if memory.recheck_creation_filetime()? != reviewed.birth
        || pointer(memory, base + build.wrapper_rva())? != reviewed.wrapper
        || pointer(memory, reviewed.wrapper)? != reviewed.owner
        || pointer(memory, base + pc3.player())? != reviewed.owner
    {
        return Ok(false);
    }
    let roots = locate_roots(memory, build.character_layout())?;
    if roots.player != reviewed.owner || resolve_stat(memory, offsets)?.0 != reviewed.stat_target {
        return Ok(false);
    }
    if read_spend_ledger(memory, reviewed.owner, offsets).ok() != reviewed.spend_ledger {
        return Ok(false);
    }
    if let Some(offset) = offsets.merchant_spent_offset {
        if u32::from_le_bytes(word(memory, reviewed.owner + offset)?) != reviewed.merchant_spent {
            return Ok(false);
        }
    }
    if let Some(address) = reviewed.stack_address {
        let held = LiveItemContainer::Held;
        let Some(offset) = address.checked_sub(roots.items(held) + 4) else {
            return Ok(false);
        };
        if offset % ITEM_RECORD_BYTES as u64 != 0
            || offset / ITEM_RECORD_BYTES as u64 >= held.slots() as u64
        {
            return Ok(false);
        }
        let expected = if written.iter().any(|patch| patch.address == address) {
            next.stack_record
        } else {
            reviewed.stack_record
        };
        if expected != Some(word::<ITEM_RECORD_BYTES>(memory, address - 4)?) {
            return Ok(false);
        }
    }
    // An already-set notification has no patch but remains part of a gain's identity.
    if matches!(edit, Edit::Gain(_))
        && reviewed.notification_pending == Some(true)
        && word::<1>(memory, reviewed.owner + 0x5e74)? != [1]
    {
        return Ok(false);
    }
    for (patch, bytes) in written
        .iter()
        .map(|patch| (patch, &patch.after))
        .chain(remaining.iter().map(|patch| (patch, &patch.before)))
    {
        if Some(patch.address) != reviewed.stack_address
            && memory.read(patch.address, bytes.len())? != *bytes
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Write only the reviewed fields. Any failure after attempted dispatch is uncertain.
pub fn apply(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    reviewed: &Snapshot,
    edit: Edit,
) -> LiveEditOutcome {
    apply_with_progress(memory, writer, reviewed, edit, &mut |_| Ok(()))
}

/// Record each 1-based prefix before dispatch and after immediate exact readback.
pub fn apply_with_progress(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    reviewed: &Snapshot,
    edit: Edit,
    record: &mut dyn FnMut(WriteProgress) -> Result<(), String>,
) -> LiveEditOutcome {
    let prepared = (|| {
        if writer.pid() != reviewed.pid
            || writer.creation_filetime()? != Some(reviewed.birth)
            || writer.exited()?
            || snapshot(memory, reviewed.build)? != *reviewed
        {
            return Err(fail("reviewed process or Blood Jade values changed"));
        }
        reviewed.plan(edit)
    })();
    let (next, patches) = match prepared {
        Ok(plan) => plan,
        Err(error) => return LiveEditOutcome::Rejected(error.to_string()),
    };
    for (index, patch) in patches.iter().enumerate() {
        let (written, remaining) = patches.split_at(index);
        let check_targets = || {
            if target_still_matches(memory, reviewed, &next, written, remaining, edit)
                .unwrap_or(false)
            {
                Ok(())
            } else if index == 0 {
                Err(LiveEditOutcome::Rejected(
                    "Blood Jade targets changed before the first write".into(),
                ))
            } else {
                Err(LiveEditOutcome::Uncertain(
                    "Blood Jade targets changed during the write".into(),
                ))
            }
        };
        if let Err(outcome) = check_targets() {
            return outcome;
        }
        let count = index + 1;
        // If a crash falls between recording this intent and dispatch, the
        // attempted prefix conservatively includes this field.
        if let Err(error) = record(WriteProgress::Attempting(count)) {
            return if index == 0 {
                LiveEditOutcome::Rejected(error)
            } else {
                LiveEditOutcome::Uncertain(error)
            };
        }
        // Persisting intent can block while the game changes any part of the plan.
        // Keep the attempted upper bound, but never dispatch across observed drift.
        if let Err(outcome) = check_targets() {
            return outcome;
        }
        if let Err(error) = writer.write(patch.address, &patch.after) {
            return LiveEditOutcome::Uncertain(error.to_string());
        }
        if !memory
            .read(patch.address, patch.after.len())
            .is_ok_and(|bytes| bytes == patch.after)
        {
            return LiveEditOutcome::Uncertain("Blood Jade patch failed immediate readback".into());
        }
        if let Err(error) = record(WriteProgress::Confirmed(count)) {
            return LiveEditOutcome::Uncertain(error);
        }
    }
    match snapshot(memory, reviewed.build) {
        Ok(actual) if actual == next => LiveEditOutcome::Verified,
        _ => LiveEditOutcome::Uncertain(
            "Blood Jade readback differs from the reviewed change".into(),
        ),
    }
}

#[cfg(any(test, feature = "test-fake"))]
#[path = "shura_jade/tests.rs"]
pub mod test_fixture;
