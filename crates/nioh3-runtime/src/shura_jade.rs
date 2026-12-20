//! PC 3.0.2.0 Blood Jade and cumulative boon reads and guarded field edits.
use crate::character::{
    locate_roots, read_item_array, LiveEditOutcome, LiveItemContainer, ITEM_RECORD_BYTES,
};
use crate::inventory::InventoryMemory;
use crate::mutation::memory::TargetProcess;
use crate::player_build::PlayerBuild;
use crate::player_resources::Patch;
use crate::RuntimeError;
use sha2::{Digest, Sha256};

const STAT_GLOBAL: u64 = 0x4eb50e8;
const STAT_COUNT: usize = 0x384;
const STAT_INDEX: usize = 0x330;
const MAX_QUANTITY: u32 = 9999;
const ITEM_ID: [u8; 2] = 0x6a7fu16.to_le_bytes();
const SITES: [(u64, [u8; 16]); 3] = [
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
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub pid: u32,
    pub birth: u64,
    pub quantity: Option<u32>,
    pub count_a: u32,
    pub unlocked: bool,
    pub count_b: u32,
    pub stat: u64,
    owner: u64,
    wrapper: u64,
    stat_address: u64,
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

fn read_once(memory: &dyn InventoryMemory) -> Result<Snapshot, RuntimeError> {
    let build = PlayerBuild::Pc30002;
    let base = memory.module_base();
    for (rva, signature) in SITES {
        if word::<16>(memory, base + rva)? != signature {
            return Err(RuntimeError::SignatureMismatch {
                site: "shura_jade".into(),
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
    let stat_table = pointer(memory, base + STAT_GLOBAL)?
        .checked_add(0x10)
        .filter(|start| start + (STAT_COUNT * 8) as u64 <= 0x8000_0000_0000)
        .ok_or_else(|| fail("invalid stat table bounds"))?;
    let stat_data = memory.read(stat_table, STAT_COUNT * 8)?;
    if stat_data.len() != STAT_COUNT * 8 {
        return Err(fail("stat table is truncated"));
    }
    let index = STAT_INDEX * 8;
    let stat = stat_data
        .get(index..index + 8)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u64::from_le_bytes)
        .ok_or_else(|| fail("stat table is truncated"))?;

    let held = LiveItemContainer::Held;
    let items =
        read_item_array(memory, roots, held).map_err(|_| fail("held item array unavailable"))?;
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

    let [flag] = word(memory, owner + 0x5e74)?;
    if flag > 1 {
        return Err(fail("unrecognized cumulative boon unlock flag"));
    }
    let process = memory.process();
    Ok(Snapshot {
        pid: process.pid,
        birth: process.creation_filetime,
        quantity: stack.map(|(quantity, _, _)| quantity),
        count_a: u32::from_le_bytes(word(memory, owner + 0x5e70)?),
        unlocked: flag == 1,
        count_b: u32::from_le_bytes(word(memory, owner + 0x5e78)?),
        stat,
        owner,
        wrapper,
        stat_address: stat_table + index as u64,
        stack_address: stack.map(|(_, address, _)| address),
        stack_record: stack.map(|(_, _, record)| record),
    })
}

pub fn snapshot(
    memory: &dyn InventoryMemory,
    build: PlayerBuild,
) -> Result<Snapshot, RuntimeError> {
    if build != PlayerBuild::Pc30002 {
        return Err(fail("verified PC 3.0.2.0 is required"));
    }
    let first = read_once(memory)?;
    if first != read_once(memory)? || memory.recheck_creation_filetime()? != first.birth {
        return Err(fail("process or Blood Jade fields changed during read"));
    }
    Ok(first)
}

impl Snapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-shura-jade/v1:{self:?}"))
        )
    }

    pub fn plan(&self, edit: Edit) -> Result<(Self, Vec<Patch>), RuntimeError> {
        let mut next = self.clone();
        let mut patches = Vec::new();
        let mut push = |address, before: &[u8], after: &[u8]| {
            if before != after {
                patches.push(Patch {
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
                push(address, &original.to_le_bytes(), &after);
                record[4..8].copy_from_slice(&after);
                next.quantity = Some(quantity);
                next.stack_record = Some(record);
            }
            Edit::Quantity(_) => return Err(fail("quantity exceeds 9999")),
            Edit::CountA(n) => {
                next.count_a = n;
                push(
                    self.owner + 0x5e70,
                    &self.count_a.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
            Edit::CountB(n) => {
                next.count_b = n;
                push(
                    self.owner + 0x5e78,
                    &self.count_b.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
            Edit::Stat(n) => {
                next.stat = n;
                push(
                    self.stat_address,
                    &self.stat.to_le_bytes(),
                    &n.to_le_bytes(),
                );
            }
        }
        next.unlocked |= next.count_a > 0;
        push(
            self.owner + 0x5e74,
            &[u8::from(self.unlocked)],
            &[u8::from(next.unlocked)],
        );
        if patches.is_empty() {
            return Err(fail("nothing to change"));
        }
        Ok((next, patches))
    }
}

fn target_still_matches(
    memory: &dyn InventoryMemory,
    reviewed: &Snapshot,
    patch: &Patch,
) -> Result<bool, RuntimeError> {
    let build = PlayerBuild::Pc30002;
    let base = memory.module_base();
    if memory.recheck_creation_filetime()? != reviewed.birth
        || pointer(memory, base + build.wrapper_rva())? != reviewed.wrapper
        || pointer(memory, reviewed.wrapper)? != reviewed.owner
        || pointer(memory, base + crate::pc30001::V30002_PLAYER)? != reviewed.owner
    {
        return Ok(false);
    }
    if patch.address == reviewed.stat_address
        && pointer(memory, base + STAT_GLOBAL)? + 0x10 + (STAT_INDEX * 8) as u64
            != reviewed.stat_address
    {
        return Ok(false);
    }
    if Some(patch.address) == reviewed.stack_address {
        let record = word::<ITEM_RECORD_BYTES>(memory, patch.address - 4)?;
        return Ok(reviewed.stack_record == Some(record));
    }
    Ok(memory.read(patch.address, patch.before.len())? == patch.before)
}

/// Write only the reviewed fields. Any failure after attempted dispatch is uncertain.
pub fn apply(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    reviewed: &Snapshot,
    edit: Edit,
) -> LiveEditOutcome {
    let prepared = (|| {
        if writer.pid() != reviewed.pid
            || writer.creation_filetime()? != Some(reviewed.birth)
            || writer.exited()?
            || snapshot(memory, PlayerBuild::Pc30002)? != *reviewed
        {
            return Err(fail("reviewed process or Blood Jade values changed"));
        }
        reviewed.plan(edit)
    })();
    let (next, patches) = match prepared {
        Ok(plan) => plan,
        Err(error) => return LiveEditOutcome::Rejected(error.to_string()),
    };
    for (index, patch) in patches.into_iter().enumerate() {
        if !target_still_matches(memory, reviewed, &patch).unwrap_or(false) {
            return if index == 0 {
                LiveEditOutcome::Rejected(
                    "Blood Jade targets changed before the first write".into(),
                )
            } else {
                LiveEditOutcome::Uncertain("Blood Jade targets changed during the write".into())
            };
        }
        if let Err(error) = writer.write(patch.address, &patch.after) {
            return LiveEditOutcome::Uncertain(error.to_string());
        }
    }
    match snapshot(memory, PlayerBuild::Pc30002) {
        Ok(actual) if actual == next => LiveEditOutcome::Verified,
        _ => LiveEditOutcome::Uncertain(
            "Blood Jade readback differs from the reviewed change".into(),
        ),
    }
}

#[cfg(any(test, feature = "test-fake"))]
#[path = "shura_jade/tests.rs"]
pub mod test_fixture;
