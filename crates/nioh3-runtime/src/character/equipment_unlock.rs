//! Guarded live writes of equipment protection and favourite marks.

use sha2::{Digest, Sha256};

use super::{layout, locate_roots, u64_at, CharacterLayout, Roots, CURRENT_CHARACTER_LAYOUT};
use crate::error::RuntimeError;
use crate::inventory::{InventoryMemory, InventoryProcess};
use crate::mutation::memory::TargetProcess;
use crate::pc30001::Container;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentFlags {
    Bag,
    Storehouse,
}

impl EquipmentFlags {
    fn container(self) -> Container {
        match self {
            Self::Bag => Container::Equipment,
            Self::Storehouse => Container::Storehouse,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bag => "bag",
            Self::Storehouse => "storehouse",
        }
    }
}

fn verified_address(
    memory: &dyn InventoryMemory,
    roots: Roots,
    kind: EquipmentFlags,
) -> Result<(u64, usize, usize), RuntimeError> {
    let (offset, stride, slots) = kind.container().layout();
    let address = roots.data + offset;
    if u64_at(&memory.read(address + (stride * slots) as u64, 8)?)? != slots as u64 {
        return Err(layout("Unexpected equipment array capacity"));
    }
    Ok((address, stride, slots))
}

#[derive(PartialEq, Eq)]
pub struct EquipmentFlagSnapshot {
    owner: Roots,
    pub process: InventoryProcess,
    pub bag: Vec<u8>,
    pub storehouse: Option<Vec<u8>>,
}

impl EquipmentFlagSnapshot {
    pub fn digest(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.owner.data.to_le_bytes());
        hash.update(&self.bag);
        if let Some(storehouse) = &self.storehouse {
            hash.update(storehouse);
        }
        format!("{:x}", hash.finalize())
    }

    pub fn records(&self, kind: EquipmentFlags) -> Option<&[u8]> {
        match kind {
            EquipmentFlags::Bag => Some(&self.bag),
            EquipmentFlags::Storehouse => self.storehouse.as_deref(),
        }
    }
}

fn read_array(
    memory: &dyn InventoryMemory,
    roots: Roots,
    kind: EquipmentFlags,
) -> Result<Vec<u8>, RuntimeError> {
    let (address, stride, slots) = verified_address(memory, roots, kind)?;
    let data = memory.read(address, stride * slots)?;
    if data.len() != stride * slots {
        return Err(layout("Short equipment array read"));
    }
    Ok(data)
}

pub fn capture(
    memory: &dyn InventoryMemory,
    version: CharacterLayout,
) -> Result<EquipmentFlagSnapshot, RuntimeError> {
    if version != CURRENT_CHARACTER_LAYOUT && super::pc3_build_for_layout(version).is_none() {
        return Err(layout(
            "Equipment unlock layout is unsupported for this build",
        ));
    }
    let process = memory.process();
    let owner = locate_roots(memory, version)?;
    let read = || -> Result<EquipmentFlagSnapshot, RuntimeError> {
        Ok(EquipmentFlagSnapshot {
            owner,
            process,
            bag: read_array(memory, owner, EquipmentFlags::Bag)?,
            storehouse: read_array(memory, owner, EquipmentFlags::Storehouse).ok(),
        })
    };
    let reviewed = read()?;
    if locate_roots(memory, version)? != owner
        || read()? != reviewed
        || locate_roots(memory, version)? != owner
    {
        return Err(layout("Equipment changed during preview"));
    }
    if memory.recheck_creation_filetime()? != process.creation_filetime {
        return Err(RuntimeError::ProcessInstanceChanged { pid: process.pid });
    }
    Ok(reviewed)
}

/// A narrow live edit. Replacements are derived from the reviewed record, so
/// callers cannot supply other bytes or set either flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentFlagsEdit {
    pub container: EquipmentFlags,
    pub slot: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnlockFailureCode {
    OwnerCheckFailed,
    OwnerChanged,
    CapacityCheckFailed,
    RecordReadFailed,
    RecordChangedBeforeWrite,
    WriteFailed,
    ReadbackFailed,
    ReadbackMismatch,
}

impl UnlockFailureCode {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::OwnerCheckFailed => "owner_check_failed",
            Self::OwnerChanged => "owner_changed",
            Self::CapacityCheckFailed => "capacity_check_failed",
            Self::RecordReadFailed => "record_read_failed",
            Self::RecordChangedBeforeWrite => "record_changed_before_write",
            Self::WriteFailed => "write_failed",
            Self::ReadbackFailed => "readback_failed",
            Self::ReadbackMismatch => "readback_mismatch",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PartialUnlock {
    pub verified_unlocked: usize,
    /// Includes a failed slot whenever its lock state could not be verified.
    pub remaining_locked: usize,
    pub first_failed_container: EquipmentFlags,
    pub first_failed_slot: usize,
    pub failure_code: UnlockFailureCode,
    pub error: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnlockOutcome {
    Verified { unlocked: usize },
    Rejected(String),
    Uncertain(PartialUnlock),
}

/// Preflight every target, then compare immediately before each byte write
/// and read back the entire record after each byte. A favourite, when selected,
/// is cleared before the lock, so failure clearing it leaves protection set.
pub fn apply(
    memory: &dyn InventoryMemory,
    writer: &mut dyn TargetProcess,
    version: CharacterLayout,
    reviewed: &EquipmentFlagSnapshot,
    edits: &[EquipmentFlagsEdit],
    also_remove_favorite: bool,
) -> UnlockOutcome {
    if writer.pid() != reviewed.process.pid
        || writer.creation_filetime().ok().flatten() != Some(reviewed.process.creation_filetime)
        || !capture(memory, version).is_ok_and(|current| &current == reviewed)
    {
        return UnlockOutcome::Rejected("Equipment or process changed since preview".into());
    }

    let mut previous = None;
    let mut planned = Vec::with_capacity(edits.len());
    for &edit in edits {
        let container = edit.container;
        let (offset, stride, slots) = container.container().layout();
        let order = (offset, edit.slot);
        if edit.slot >= slots || previous.is_some_and(|last| last >= order) {
            return UnlockOutcome::Rejected("Invalid equipment flag targets".into());
        }
        let Some(bytes) = reviewed.records(container) else {
            return UnlockOutcome::Rejected("Storehouse layout is unverified".into());
        };
        let expected = &bytes[edit.slot * stride..(edit.slot + 1) * stride];
        if expected[..2] == [0, 0] || expected[0x18] & 0x04 == 0 {
            return UnlockOutcome::Rejected("Target is not protected equipment".into());
        }
        planned.push((
            edit,
            reviewed.owner.data + offset + (edit.slot * stride) as u64,
            expected,
        ));
        previous = Some(order);
    }

    use UnlockFailureCode as Code;

    let mut attempted = false;
    for (verified_unlocked, (edit, address, expected)) in planned.into_iter().enumerate() {
        let mut current = expected.to_vec();
        let mut verified_lock_clear = false;
        let result = (|| -> Result<(), (Code, RuntimeError)> {
            if locate_roots(memory, version).map_err(|error| (Code::OwnerCheckFailed, error))?
                != reviewed.owner
            {
                return Err((Code::OwnerChanged, layout("Equipment owner changed")));
            }
            verified_address(memory, reviewed.owner, edit.container)
                .map_err(|error| (Code::CapacityCheckFailed, error))?;
            for (offset, mask) in [(0x1A, 0x02), (0x18, 0x04)] {
                if (offset == 0x1A && !also_remove_favorite) || current[offset] & mask == 0 {
                    continue;
                }
                if memory
                    .read(address, current.len())
                    .map_err(|error| (Code::RecordReadFailed, error))?
                    != current
                {
                    return Err((
                        Code::RecordChangedBeforeWrite,
                        layout("Equipment changed before its flag write"),
                    ));
                }
                current[offset] &= !mask;
                attempted = true;
                let write = writer.write(address + offset as u64, &current[offset..=offset]);
                let readback = memory.read(address, current.len());
                verified_lock_clear =
                    offset == 0x18 && readback.as_ref().is_ok_and(|bytes| bytes == &current);
                write.map_err(|error| (Code::WriteFailed, error))?;
                if readback.map_err(|error| (Code::ReadbackFailed, error))? != current {
                    return Err((
                        Code::ReadbackMismatch,
                        layout("Equipment flag write did not read back as expected"),
                    ));
                }
            }
            Ok(())
        })();
        if let Err((failure_code, error)) = result {
            return if attempted {
                UnlockOutcome::Uncertain(PartialUnlock {
                    verified_unlocked: verified_unlocked + usize::from(verified_lock_clear),
                    remaining_locked: edits.len()
                        - verified_unlocked
                        - usize::from(verified_lock_clear),
                    first_failed_container: edit.container,
                    first_failed_slot: edit.slot,
                    failure_code,
                    error: error.to_string(),
                })
            } else {
                UnlockOutcome::Rejected(error.to_string())
            };
        }
    }
    UnlockOutcome::Verified {
        unlocked: edits.len(),
    }
}
