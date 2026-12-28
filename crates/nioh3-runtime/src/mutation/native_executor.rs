//! The concrete product live-add executor: the native transport that owns one
//! insertion and the adapter that inspects, waits and recovers around it.
//!
//! Port of `live_add_native_transport.NativeLiveAddTransport` and
//! `live_add_adapter.LiveAddAdapter`. The split is the shipped one: the
//! transport owns the durable receipt and the dispatch shim, the adapter owns
//! the identity, the plan and the wait.
//!
//! Every rule the shipped code states is kept:
//!
//! * admission refuses a second operation while a receipt is unresolved, and a
//!   missing file is never treated as proof that nothing was submitted;
//! * the receipt is durable before any native work, and it is immutable
//!   ownership evidence across restarts;
//! * a redirect that was not acknowledged is `uncertain`: the allocation and
//!   the debug ownership are retained, and nothing replays;
//! * a preview may retry only the explicit, fully released, zero-redirect idle
//!   miss; an insertion never retries;
//! * `recover` verifies, it never dispatches;
//! * a durable receipt is a claim, not a release proof: `pending` clears and a
//!   recovery reports success only when the transport also proves that no
//!   allocation or debug session is still retained.

use crate::error::RuntimeError;
use crate::mutation::count::{
    is_canonical_uuid, new_operation_id, read_bytes, read_json, sha256_hex,
};
use crate::mutation::descriptor::{
    assembly_descriptor_for, verify_assembly_preview, BUILDER_AMBIENT_IDENTITY_FIELD,
};
use crate::mutation::evidence::{
    preview_fingerprints_agree, preview_owner_fingerprint, preview_rejection_decided,
    verify_dispatch, verify_dispatch_evidence, PREVIEW_PHASE_AFTER, PREVIEW_PHASE_BEFORE,
    PREVIEW_PHASE_REJECTED_AFTER, PREVIEW_SETTLEMENT_REJECTED,
};
use crate::mutation::inventory::{
    capture_read_only, hex_decode, Inventory, InventoryLayout, InventoryProcess, NativeIndex,
    RECORD_SIZE, SERIAL_OFFSET,
};
use crate::mutation::live_add::{InstallationCandidate, LiveAddExecutor};
use crate::mutation::native_abi::{
    builder_identity_for, hex, BuilderIdentityLayout, InsertionArgs, LiveAddLayout,
    BUILDER_RESULT_OFFSET, CANDIDATE_DISPLAY_VERSION, DISPATCH_CANARIES,
    DISPATCH_DESCRIPTOR_OFFSET, DISPATCH_MARKER_OFFSET, DISPATCH_REMAINDER_OFFSET,
    DISPATCH_SLOT_OFFSET, DISPATCH_SOURCE_OFFSET, DISPATCH_STATUS_OFFSET, INSERTION_RESULT_OFFSET,
    PC_V201_LIVE_ADD, PC_V202_CANDIDATE_EXECUTABLE_SHA256, PC_V202_LIVE_ADD_CANDIDATE,
    PRODUCT_DISPLAY_VERSION, REMOTE_CODE_SIZE,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The three modes the shipped transport accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchMode {
    Preview,
    Insert,
    Noop,
}

impl DispatchMode {
    pub const fn value(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Insert => "insert",
            Self::Noop => "noop",
        }
    }

    /// The receipt's own `mode` field.
    pub const fn receipt_mode(self) -> &'static str {
        match self {
            Self::Insert => "single_native_insertion",
            Self::Preview => "preview",
            Self::Noop => "noop",
        }
    }
}

fn rejected(detail: impl Into<String>) -> RuntimeError {
    RuntimeError::LiveAddRejected {
        detail: detail.into(),
    }
}

/// The highest generation serial the save format can represent, mirroring
/// `nioh3_save::codec::SCROLL_GENERATION_SERIAL_MAX`.
///
/// The live record's `+0x28` is a qword and the native index hashes all eight
/// bytes, but the saved field is a u32 capped here. The insertion stamps the
/// planned serial into the new record and advances the live counter to
/// `serial + 1`, so a counter whose successor passes this cap cannot round-trip
/// into a save. The executor refuses such a plan instead of truncating the live
/// value or widening the save field.
pub const SAVE_GENERATION_SERIAL_MAX: u64 = 0xFFFF_FFFC;

fn dispatch_error(detail: impl Into<String>) -> RuntimeError {
    RuntimeError::NativeDispatch {
        detail: detail.into(),
    }
}

/// The stable refusal a recovery reports while a runtime owner is retained.
///
/// A receipt that records a resolved `business_outcome` while `released` is
/// false is evidence about the insertion and never about the cleanup owner, so
/// the refusal names both facts: an operator can tell "the write landed" from
/// "the debugger, the allocation or a thread owner is still ours", and the
/// wording stays stable enough for a test to key on.
fn retained_owner_error(operation_id: &str, receipt: &Value) -> RuntimeError {
    let business = receipt
        .get("business_outcome")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let allocation = receipt
        .get("allocation_state")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    dispatch_error(format!(
        "Native recovery refused: runtime owner still retained for {operation_id} \
         (business_outcome={business}, allocation_state={allocation}); a receipt is not \
         release proof, do not retry"
    ))
}

/// The per-thread cleanup states that mean "this record is finished".
///
/// A create-event handle leaves our ownership three ways: its debug registers
/// were restored (`original_restored`), the thread exited under our ownership
/// (`exited`), or the record was never armed (`not_armed`). A record Windows
/// closed, terminated, or handed the numeric value to another thread is retired
/// as `handle_reused` (`win_session.rs`): the owner is gone and the record is
/// never written through again, so it is exactly as complete as `exited` and
/// must release the same way. Retained (`armed`, `stopped`) and unresolved
/// (`restore_failed`, `unknown`) states are deliberately absent.
const COMPLETED_CLEANUP_STATES: [&str; 4] =
    ["original_restored", "exited", "not_armed", "handle_reused"];

/// Whether one per-thread cleanup state is a completed retirement.
///
/// The historical classification verifier reads the same set the settled
/// predicate does, so "terminal cleanup" has one definition.
pub fn cleanup_state_complete(state: &str) -> bool {
    COMPLETED_CLEANUP_STATES.contains(&state)
}

/// `released`, `inactive` and zero breakpoints: the shipped settled predicate.
pub fn settled(value: &Value) -> bool {
    value.get("released").and_then(Value::as_bool) == Some(true)
        && value.get("active").and_then(Value::as_bool) == Some(false)
        && value.get("breakpoint_count").and_then(Value::as_i64) == Some(0)
        && value
            .get("business_outcome")
            .and_then(Value::as_str)
            .is_some_and(|state| matches!(state, "committed" | "completed" | "rejected"))
        && value
            .get("remote_execution")
            .and_then(Value::as_str)
            .is_some_and(|state| matches!(state, "quiescent" | "not_started"))
        && value
            .get("allocation_state")
            .and_then(Value::as_str)
            .is_some_and(|state| matches!(state, "freed" | "not_allocated"))
        && value
            .get("debugger_state")
            .and_then(Value::as_str)
            .is_some_and(|state| matches!(state, "detached" | "not_attached"))
        && value
            .get("thread_cleanup")
            .and_then(Value::as_object)
            .is_some_and(|threads| {
                threads.values().all(|thread| {
                    thread
                        .get("cleanup_state")
                        .and_then(Value::as_str)
                        .is_some_and(|state| COMPLETED_CLEANUP_STATES.contains(&state))
                })
            })
}

/// The preview descriptor byte `assembly_descriptor(record, false)` writes: `1`
/// selects the non-allocating envelope, `0` would allocate an instance serial.
pub const PREVIEW_NO_ALLOCATE_DESCRIPTOR_OFFSET: usize = 0x21;

/// The preview intent one dispatch request carries, as durable evidence.
///
/// `builder_code_sha256` is the digest of the reviewed code bytes the
/// pre-redirect gate proved the target carries, and `preview_target` records the
/// digest the target itself produced, so the settlement can require the two to
/// be the same identity rather than trusting one string.
fn preview_intent(params: &Value, layout: &LiveAddLayout, builder_code_sha256: &str) -> Value {
    let text = |key: &str| params.get(key).and_then(Value::as_str).unwrap_or_default();
    json!({
        "mode": "preview",
        "profile_id": layout.profile_id,
        "descriptor_sha256": sha256_hex(text("descriptor_hex").as_bytes()),
        "expected_record_sha256": sha256_hex(text("expected_record_hex").as_bytes()),
        "builder_code_sha256": builder_code_sha256,
        "allocate_serial": false,
        "insertion_args_present": false,
        "expected_context_identity": {
            "process_creation_time": text("process_creation_time"),
            "parent_operation_id": params.get("parent_operation_id").cloned().unwrap_or(Value::Null),
            "candidate_id": params.get("candidate_id").cloned().unwrap_or(Value::Null),
        },
    })
}

/// `live_add_profile.live_add_profile((2, 0, 1, 0))` acceptance.
pub const REQUIRED_DISPLAY_VERSION: &str = PRODUCT_DISPLAY_VERSION;

/// One accepted `(layout, display version, exact executable)` binding.
///
/// The pair is the binding: a display version alone never authorizes a layout,
/// and a layout alone never authorizes a version. `executable_sha256` is `None`
/// where the accepted layout plus the verified dispatch-signature read is the
/// authority, and `Some` where the run must also prove the exact executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveAddBinding {
    pub layout: &'static LiveAddLayout,
    pub display_version: &'static str,
    pub executable_sha256: Option<&'static str>,
}

/// Exact version and layout pairs. PC 3.00.01+ always requires the pinned
/// executable hash, even when an older compatibility exception was requested.
pub const ACCEPTED_LIVE_ADD_BINDINGS: [LiveAddBinding; 5] = [
    LiveAddBinding {
        layout: &PC_V201_LIVE_ADD,
        display_version: PRODUCT_DISPLAY_VERSION,
        executable_sha256: None,
    },
    LiveAddBinding {
        layout: &PC_V202_LIVE_ADD_CANDIDATE,
        display_version: CANDIDATE_DISPLAY_VERSION,
        executable_sha256: Some(PC_V202_CANDIDATE_EXECUTABLE_SHA256),
    },
    LiveAddBinding {
        layout: &crate::mutation::native_abi::PC_V30001_LIVE_ADD,
        display_version: crate::pc30001::DISPLAY,
        executable_sha256: Some(crate::pc30001::SHA256),
    },
    LiveAddBinding {
        layout: &crate::mutation::native_abi::PC_V30002_LIVE_ADD,
        display_version: crate::pc30001::V30002_DISPLAY,
        executable_sha256: Some(crate::pc30001::V30002_SHA256),
    },
    LiveAddBinding {
        layout: &crate::mutation::native_abi::PC_V30101_LIVE_ADD,
        display_version: crate::pc30001::V30101_DISPLAY,
        executable_sha256: Some(crate::pc30001::V30101_SHA256),
    },
];

/// The accepted binding a `(layout, display version)` pair names, if any.
pub fn accepted_live_add_binding(
    layout: &LiveAddLayout,
    display_version: &str,
) -> Option<LiveAddBinding> {
    ACCEPTED_LIVE_ADD_BINDINGS
        .iter()
        .copied()
        .find(|binding| binding.layout == layout && binding.display_version == display_version)
}

/// The transport [crate::mutation::live_add::LiveAddExecutor] drives.
pub trait LiveAddTransport {
    fn pid(&self) -> u32;

    fn profile_id(&self) -> &'static str;

    fn module_base(&mut self) -> Result<u64, RuntimeError>;

    /// `ProcessReader.creation_time()` for the planned lifetime.
    fn creation_time(&mut self) -> Result<String, RuntimeError>;

    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError>;

    /// `ping`: the endpoint identity, whether any native work is owned, and the
    /// exact operation a durable unresolved receipt still names when the
    /// transport can prove one.
    fn ping(&mut self) -> Result<Value, RuntimeError>;

    /// `preview` / `insert` / `noop`. Admission happens here.
    fn dispatch(&mut self, mode: DispatchMode, params: &Value) -> Result<Value, RuntimeError>;

    /// `status`: read the durable receipt.
    fn status(&mut self, operation_id: &str) -> Result<Value, RuntimeError>;

    /// `release`: read the receipt, and settle it by observation when it can.
    fn release(&mut self, operation_id: &str) -> Result<Value, RuntimeError>;

    /// `operation_known`: local, provable submission ownership only.
    fn operation_known(&mut self, operation_id: &str) -> bool;

    /// No receipt may still own the target.
    fn safe_to_shutdown(&mut self) -> bool;

    /// Whether this transport still owns the allocation or the debug session
    /// of an admitted native operation.
    ///
    /// The adapter never treats a durable receipt as proof: a record can read
    /// `released` while the process that owns the target is still alive (its
    /// durable entry was deregistered before the owner finished). Only this
    /// answer, together with a settled receipt, releases `pending`, and a
    /// transport that cannot prove release must answer `true`.
    fn owner_retained(&mut self) -> bool;

    /// Exact SHA-256 of the attached executable, upper-case hex, when the
    /// transport can prove it.
    ///
    /// The shipped PC v2.01 binding never asks: its authority is the accepted
    /// layout plus the verified dispatch-signature read. A binding that names an
    /// exact executable refuses to read or dispatch until this matches, so a
    /// transport that cannot prove the identity fails closed with `None`.
    fn executable_sha256(&mut self) -> Result<Option<String>, RuntimeError> {
        Ok(None)
    }

    /// Every durable preview receipt this transport left for one parent
    /// operation. Read-only: it never dispatches and never writes.
    ///
    /// A preview may retry its own explicit zero-redirect idle miss under a fresh
    /// identity, so one parent can own more than one child. A transport without a
    /// durable receipt store returns none.
    fn preview_receipts(&mut self, _parent_operation_id: &str) -> Result<Vec<Value>, RuntimeError> {
        Ok(Vec::new())
    }
}

/// A view that lets the shipped inventory capture read through one transport.
pub struct TransportInventoryView<'a, T: LiveAddTransport + ?Sized> {
    transport: &'a mut T,
    module_base: u64,
    creation_time: String,
}

#[cfg(windows)]
pub(super) fn validate_equipment_index<T: LiveAddTransport>(
    transport: &mut T,
    module_base: u64,
    data: u64,
    context: super::inventory::IndexContext<'_>,
) -> Result<(), RuntimeError> {
    let creation_time = transport.creation_time()?;
    let mut view = TransportInventoryView {
        transport,
        module_base,
        creation_time,
    };
    crate::mutation::inventory::capture_index_with_context(
        &mut view,
        data,
        crate::mutation::inventory::SerialMap::Equipment,
        Some(context),
    )?;
    Ok(())
}

impl<T: LiveAddTransport + ?Sized> InventoryProcess for TransportInventoryView<'_, T> {
    fn pid(&self) -> u32 {
        self.transport.pid()
    }

    fn module_base(&self) -> u64 {
        self.module_base
    }

    fn creation_time(&mut self) -> Result<String, RuntimeError> {
        Ok(self.creation_time.clone())
    }

    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
        self.transport.read(address, size)
    }
}

/// The adapter: identity, plan, wait, recovery and the shutdown fact.
pub struct NativeLiveAddExecutor<T: LiveAddTransport> {
    transport: T,
    layout: LiveAddLayout,
    display_version: String,
    pending: Option<String>,
    pending_pid: Option<u32>,
    pending_creation_time: Option<String>,
    budget: DispatchBudget,
    compatible_executable: bool,
}

impl<T: LiveAddTransport> NativeLiveAddExecutor<T> {
    pub fn new(transport: T, layout: LiveAddLayout, display_version: &str) -> Self {
        Self {
            transport,
            layout,
            display_version: display_version.to_string(),
            pending: None,
            pending_pid: None,
            pending_creation_time: None,
            budget: DispatchBudget::PRODUCT,
            compatible_executable: false,
        }
    }

    /// Product consent is process-bound in the host; code/owner checks remain.
    pub fn with_compatible_executable(mut self) -> Self {
        self.compatible_executable = true;
        self
    }

    /// Research-only: the pinned PC v2.02 candidate binding.
    ///
    /// This is not product selection. The executor still refuses unless the
    /// transport advertises the candidate profile id and proves the exact pinned
    /// executable identity, and no product caller names it.
    pub fn candidate(transport: T) -> Self {
        Self::new(
            transport,
            PC_V202_LIVE_ADD_CANDIDATE,
            CANDIDATE_DISPLAY_VERSION,
        )
    }

    /// Override the wait budget; tests use a zero-poll budget.
    pub fn with_budget(mut self, budget: DispatchBudget) -> Self {
        self.budget = budget;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The transport, for a caller that must inspect or drive its own state.
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn layout(&self) -> &LiveAddLayout {
        &self.layout
    }

    /// `LiveAddAdapter.identity`: a typed refusal before anything is opened.
    ///
    /// The accepted binding is the authority. The shipped product pair keeps its
    /// exact message and behaviour; the candidate pair is accepted only when the
    /// transport advertises the candidate profile id and proves the pinned
    /// executable identity, so a v2.01 layout with the candidate version (or the
    /// inverse) is refused before any read or dispatch.
    fn require_accepted_binding(&mut self) -> Result<&'static str, RuntimeError> {
        let pc30001 = self.layout == crate::mutation::native_abi::PC_V30001_LIVE_ADD
            || self.layout == crate::mutation::native_abi::PC_V30002_LIVE_ADD
            || self.layout == crate::mutation::native_abi::PC_V30101_LIVE_ADD
            || crate::pc30001::is_pc3_display(&self.display_version);
        let candidate_run = self.layout == PC_V202_LIVE_ADD_CANDIDATE
            || self.display_version == CANDIDATE_DISPLAY_VERSION;
        let refusal = |detail: &'static str| dispatch_error(detail);
        let pc3_label = |display: &str| -> String {
            if display == crate::pc30001::DISPLAY {
                "PC 3.00.01".to_owned()
            } else if crate::pc30001::is_pc3_display(display) {
                display.to_owned()
            } else if self.layout == crate::mutation::native_abi::PC_V30002_LIVE_ADD {
                crate::pc30001::V30002_DISPLAY.to_owned()
            } else if self.layout == crate::mutation::native_abi::PC_V30101_LIVE_ADD {
                crate::pc30001::V30101_DISPLAY.to_owned()
            } else {
                "PC 3.00.01".to_owned()
            }
        };
        let Some(binding) = accepted_live_add_binding(&self.layout, &self.display_version) else {
            return Err(if pc30001 {
                dispatch_error(format!(
                    "{} live addition requires the pinned ABI and transport",
                    pc3_label(&self.display_version)
                ))
            } else if candidate_run {
                refusal("Candidate live addition requires the pinned PC v2.02 layout and version")
            } else {
                refusal("Live addition requires accepted PC v2.01")
            });
        };
        if self.transport.profile_id() != binding.layout.profile_id {
            return Err(if pc30001 {
                dispatch_error(format!(
                    "{} live addition requires the pinned ABI and transport",
                    pc3_label(binding.display_version)
                ))
            } else if candidate_run {
                refusal("Candidate live addition requires the pinned PC v2.02 executable")
            } else {
                refusal("Live addition requires accepted PC v2.01")
            });
        }
        if let Some(expected) = binding.executable_sha256.filter(|_| {
            !self.compatible_executable || crate::pc30001::is_pc3_display(binding.display_version)
        }) {
            // The pinned identity is a hex digest, so a transport may render it in
            // either case: the real one returns `sha256_hex` (lower case) while the
            // pinned constant is upper case. Absent proof and a different digest
            // both still refuse.
            let matches = self
                .transport
                .executable_sha256()?
                .as_deref()
                .is_some_and(|actual| actual.eq_ignore_ascii_case(expected));
            if !matches {
                if crate::pc30001::is_pc3_display(binding.display_version) {
                    return Err(dispatch_error(format!(
                        "{} executable hash mismatch",
                        pc3_label(binding.display_version)
                    )));
                }
                return Err(refusal(
                    "Candidate live addition requires the pinned PC v2.02 executable",
                ));
            }
        }
        Ok(binding.display_version)
    }

    /// `LiveAddAdapter._refresh_pending`.
    fn refresh_pending(&mut self) {
        let Some(pending) = self.pending.clone() else {
            return;
        };
        if let Ok(value) = self.transport.status(&pending) {
            if value.get("operation_id").and_then(Value::as_str) == Some(pending.as_str())
                && self.owner_released(&value)
            {
                self.clear_pending();
            }
        }
    }

    /// A proven terminal owner: the durable receipt settles *and* the transport
    /// proves it holds no allocation or debug session for it.
    ///
    /// A receipt is a claim on disk. A reaper that deregisters its entry before
    /// its window closes leaves a record that reads `released` while the target
    /// is still owned, so a receipt alone never clears `pending` and never lets
    /// a recovery report success.
    fn owner_released(&mut self, receipt: &Value) -> bool {
        // The same authoritative reading admission and the store use: a native
        // settled receipt, or the explicit historical classification.
        (settled(receipt)
            || crate::mutation::historical_preview::classification_is_terminal(receipt))
            && !self.transport.owner_retained()
    }

    /// The one existing operation this executor already owns, when one exists.
    ///
    /// The authority is the transport's durable unresolved receipt; the adapter's
    /// own pending marker is the fallback for an owner whose receipt the store no
    /// longer reports, because a receipt is never release proof. Both are bounded
    /// to a single, defined operation: the pending marker first, then the first
    /// unsettled receipt the store reports.
    fn unresolved_owner_id(&self, endpoint: &Value) -> Option<String> {
        self.pending.clone().or_else(|| {
            endpoint
                .get("unresolved_operation_id")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
    }

    /// Mark `operation_id` as the adapter's pending owner. The marker survives a
    /// refused recovery, so a failed resolution cannot re-open admission.
    fn retain_pending(
        &mut self,
        operation_id: &str,
        pid: u32,
        process_creation_time: Option<&str>,
    ) {
        self.pending = Some(operation_id.to_string());
        self.pending_pid = Some(pid);
        self.pending_creation_time = process_creation_time.map(str::to_string);
    }

    /// Drop the adapter's pending owner. Only a proven terminal release may
    /// reach this: every caller checks [`Self::owner_released`] first.
    fn clear_pending(&mut self) {
        self.pending = None;
        self.pending_pid = None;
        self.pending_creation_time = None;
    }

    /// `LiveAddAdapter.wait`: poll the durable receipt until it settles.
    fn wait(&mut self, operation_id: &str) -> Result<Value, RuntimeError> {
        if let Some(pending) = &self.pending {
            if pending != operation_id {
                return Err(rejected("Another native operation still owns the adapter"));
            }
        }
        for _ in 0..self.budget.polls.max(1) {
            let value = self.transport.status(operation_id)?;
            if value.get("operation_id").and_then(Value::as_str) != Some(operation_id) {
                return Err(dispatch_error("Native receipt operation identity differs"));
            }
            if settled(&value) {
                if self.owner_released(&value) {
                    self.clear_pending();
                    return Ok(normalize(value));
                }
                return Err(retained_owner_error(operation_id, &value));
            }
            let inactive = value.get("phase").and_then(Value::as_str) == Some("completed")
                || value.get("active").and_then(Value::as_bool) != Some(true);
            if inactive && value.get("redirect_count").and_then(Value::as_u64) == Some(0) {
                // A dispatch that never redirected is released, not uncertain.
                let released = self.transport.release(operation_id)?;
                if self.owner_released(&released) {
                    self.clear_pending();
                    return Ok(normalize(released));
                }
            }
            if inactive {
                return Err(dispatch_error(
                    "Native dispatch result is uncertain; allocation retained, do not retry",
                ));
            }
            (self.budget.pause)();
        }
        Err(dispatch_error(
            "Native dispatch did not settle; query its receipt before any further operation",
        ))
    }

    /// `LiveAddAdapter._submit`.
    fn submit(
        &mut self,
        mode: DispatchMode,
        operation_id: &str,
        owner_pid: u32,
        fields: &Map<String, Value>,
    ) -> Result<Value, RuntimeError> {
        self.refresh_pending();
        if self.pending.is_some() {
            return Err(rejected(
                "Another native operation still owns the adapter; recover it first",
            ));
        }
        // The binding is re-checked here so a dispatch can never outrun the
        // identity gate, even if a caller skipped inspection.
        self.require_accepted_binding()?;
        let mut params = fields.clone();
        params.insert(
            "operation_id".to_string(),
            Value::String(operation_id.to_string()),
        );
        params.insert("pid".to_string(), json!(owner_pid));
        params.insert(
            "profile_id".to_string(),
            Value::String(self.layout.profile_id.to_string()),
        );
        self.retain_pending(
            operation_id,
            owner_pid,
            fields.get("process_creation_time").and_then(Value::as_str),
        );
        match self.transport.dispatch(mode, &Value::Object(params)) {
            Ok(value) => Ok(value),
            Err(error) => {
                if !self.transport.operation_known(operation_id) && !self.transport.owner_retained()
                {
                    // A proven pre-dispatch refusal keeps no ownership. It only
                    // clears this submission's own marker: a transport that
                    // still owns an earlier operation keeps the adapter closed.
                    self.clear_pending();
                }
                Err(error)
            }
        }
    }

    /// Every fact `LiveAddAdapter.inspect` resolves, as the stored plan.
    pub fn inspect_plan(&mut self) -> Result<(Value, Inventory, NativeIndex), RuntimeError> {
        let game_version = self.require_accepted_binding()?;
        let pid = self.transport.pid();
        let endpoint = self.transport.ping()?;
        let busy = endpoint.get("busy").and_then(Value::as_bool) == Some(true);
        if endpoint.get("pid").and_then(Value::as_u64) != Some(u64::from(pid))
            || endpoint.get("profile_id").and_then(Value::as_str) != Some(self.layout.profile_id)
        {
            return Err(dispatch_error(
                "Live-add executor is busy or attached to a different process/profile",
            ));
        }
        if busy {
            // The owned operation is the authority, not a generic busy fact: name
            // the exact operation this executor still owns so the caller can
            // recover it. Nothing is released or unblocked here.
            return Err(match self.unresolved_owner_id(&endpoint) {
                Some(operation_id) => RuntimeError::LiveAddUncertain { operation_id },
                None => dispatch_error(
                    "Live-add executor is busy or attached to a different process/profile",
                ),
            });
        }
        let module_base = self.transport.module_base()?;
        let creation_time = self.transport.creation_time()?;
        let layout = inventory_layout(&self.layout);
        let (inventory, index) = {
            let mut view = TransportInventoryView {
                transport: &mut self.transport,
                module_base,
                creation_time: creation_time.clone(),
            };
            capture_read_only(&mut view, &layout, game_version)?
        };
        if inventory.pid != pid || index.pid != pid {
            return Err(dispatch_error("Process changed during inspection"));
        }
        if inventory.process_creation_time != creation_time
            || index.process_creation_time != creation_time
        {
            return Err(RuntimeError::ProcessInstanceChanged { pid });
        }
        if inventory.acquisition_order_counter == u32::MAX {
            return Err(rejected(
                "Acquisition-order counter cannot be advanced without overflow",
            ));
        }
        let dispatch = self
            .transport
            .read(module_base + self.layout.dispatch_rva, 7)?;
        if dispatch != self.layout.dispatch_signature {
            return Err(dispatch_error("Dispatch instructions differ"));
        }
        let manager = read_u64(
            &mut self.transport,
            module_base + self.layout.manager_pointer_rva,
        )?;
        let data = read_u64(&mut self.transport, manager)?;
        let container = self.transport.read(
            data + self.layout.container_offset,
            self.layout.capacity as usize * RECORD_SIZE,
        )?;
        if sha256_hex(&container) != inventory.container_sha256 {
            return Err(dispatch_error("Inventory changed during planning"));
        }
        let serial = read_u64(
            &mut self.transport,
            data + self.layout.serial_counter_offset,
        )?;
        if serial.to_string() != inventory.serial_counter || serial == 0 {
            return Err(rejected(
                "Serial changed or exceeds this executor ABI range",
            ));
        }
        // The live counter is a qword, the saved generation serial is not: the
        // insertion stamps this counter into record `+0x28` and advances it to
        // `serial + 1`, so both values must stay inside the save format's
        // representable domain. Refuse before dispatch rather than let a live
        // value that no save can hold reach the mutation.
        if serial >= SAVE_GENERATION_SERIAL_MAX {
            return Err(rejected("Serial cannot be advanced within the save format"));
        }
        let slot = (0..self.layout.capacity as usize)
            .find(|slot| {
                let start = slot * RECORD_SIZE;
                container[start] == 0 && container[start + 1] == 0
            })
            .ok_or_else(|| rejected("Scroll inventory is full"))?;
        let scheduler = read_u64(
            &mut self.transport,
            module_base + self.layout.scheduler_pointer_rva,
        )?;
        let insertion_code = self.transport.read(
            module_base + self.layout.insertion_rva,
            self.layout.insertion_size as usize,
        )?;
        let builder_code = self.transport.read(
            module_base + self.layout.builder_rva,
            self.layout.builder_size as usize,
        )?;
        let ambient = match builder_identity_for(&self.layout) {
            Some(identity) => Some(read_builder_ambient_identity(
                &mut |address, size| self.transport.read(address, size),
                module_base,
                identity,
            )?),
            None => None,
        };
        let mut plan = json!({
            "pid": pid,
            "profile_id": self.layout.profile_id,
            "manager": manager,
            "data": data,
            "process_creation_time": creation_time,
            "serial": serial,
            "slot": slot,
            "scheduler_owner": scheduler,
            "function_address": module_base + self.layout.insertion_rva,
            "container_hex": hex(&container),
            "insertion_code_hex": hex(&insertion_code),
            "builder_code_hex": hex(&builder_code),
        });
        if let (Some(ambient), Some(object)) = (ambient, plan.as_object_mut()) {
            object.insert(
                BUILDER_AMBIENT_IDENTITY_FIELD.to_string(),
                json!(ambient.to_string()),
            );
        }
        Ok((plan, inventory, index))
    }

    /// `LiveAddAdapter.require_process_instance`.
    pub fn require_instance(
        &mut self,
        pid: u32,
        process_creation_time: Option<&str>,
    ) -> Result<(), RuntimeError> {
        let expected = process_creation_time.ok_or_else(|| {
            rejected("PROCESS_INSTANCE_CHANGED: do not verify an old receipt against a new game")
        })?;
        let current = self.transport.creation_time()?;
        if self.transport.pid() != pid || current != expected {
            return Err(RuntimeError::ProcessInstanceChanged {
                pid: self.transport.pid(),
            });
        }
        Ok(())
    }
}

/// The plan-side facts one dispatch request carries.
fn plan_fields(plan: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut fields = Map::new();
    for key in keys {
        if let Some(value) = plan.get(*key) {
            fields.insert((*key).to_string(), value.clone());
        }
    }
    fields
}

impl<T: LiveAddTransport> LiveAddExecutor for NativeLiveAddExecutor<T> {
    fn inspect(&mut self) -> Result<(Value, Inventory, NativeIndex), RuntimeError> {
        self.inspect_plan()
    }

    /// `LiveAddAdapter.preview`: only the explicit, fully released,
    /// zero-redirect idle miss retries, and every attempt keeps its receipt.
    ///
    /// A caller that must own the child operation before the side effect pins
    /// `preview_operation_id` in the plan; attempt 0 uses it and the retries use
    /// fresh identities, so the pinned child is never replayed.
    fn preview(&mut self, plan: &Value, assembly_record: &[u8]) -> Result<Value, RuntimeError> {
        let expected_record = hex(assembly_record);
        let descriptor = hex(&assembly_descriptor_for(
            assembly_record,
            false,
            &self.display_version,
        )?);
        let pid = plan.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
        let pinned = plan
            .get("preview_operation_id")
            .and_then(Value::as_str)
            .filter(|value| is_canonical_uuid(value))
            .map(str::to_string);
        let mut last = None;
        for attempt in 0..3 {
            let operation_id = match (attempt, &pinned) {
                (0, Some(pinned)) => pinned.clone(),
                _ => new_operation_id()?,
            };
            let mut fields = plan_fields(
                plan,
                &[
                    "profile_id",
                    "process_creation_time",
                    "source_save_path",
                    "candidate_id",
                    "parent_operation_id",
                    "builder_code_hex",
                ],
            );
            fields.insert("descriptor_hex".to_string(), json!(descriptor));
            fields.insert("expected_record_hex".to_string(), json!(expected_record));
            self.submit(DispatchMode::Preview, &operation_id, pid, &fields)?;
            let result = self.wait(&operation_id)?;
            let idle_miss = result.get("redirect_count").and_then(Value::as_u64) == Some(0)
                && settled(&result)
                && result
                    .get("breakpoints")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    == Some(0)
                && result.get("error").and_then(Value::as_str)
                    == Some("No accepted idle dispatch before timeout");
            if idle_miss && attempt < 2 {
                last = Some(result);
                continue;
            }
            if result.get("settlement").and_then(Value::as_str) == Some(PREVIEW_SETTLEMENT_REJECTED)
            {
                // The dispatch, its return/register proof and its cleanup are
                // complete; the business result is the mismatch the assembly
                // comparison below reports. Verify the native proof itself
                // instead of a phase word rewritten to satisfy the gate.
                verify_dispatch_evidence(&result)?;
            } else {
                verify_dispatch(&result)?;
            }
            let source = hex_decode(
                result
                    .get("source_hex")
                    .and_then(Value::as_str)
                    .ok_or_else(|| rejected("Stored plan content changed"))?,
            )?;
            verify_assembly_preview(assembly_record, &source)?;
            return Ok(result);
        }
        last.ok_or_else(|| dispatch_error("Preview retry loop did not return"))
    }

    /// `LiveAddAdapter.insert`: one submission, no retry, ever.
    fn insert(&mut self, plan: &Value) -> Result<Value, RuntimeError> {
        let operation_id = plan
            .get("operation_id")
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Stored plan content changed"))?
            .to_string();
        let fields = plan_fields(
            plan,
            &[
                "profile_id",
                "manager",
                "data",
                "serial",
                "slot",
                "scheduler_owner",
                "function_address",
                "container_hex",
                "insertion_code_hex",
                "builder_code_hex",
                "descriptor_hex",
                "expected_record_hex",
                "process_creation_time",
                "source_save_path",
                "candidate_id",
                "parent_operation_id",
            ],
        );
        let pid = plan.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
        self.submit(DispatchMode::Insert, &operation_id, pid, &fields)?;
        self.wait(&operation_id)
    }

    /// `LiveAddAdapter.readback`.
    fn readback(&mut self) -> Result<(Inventory, NativeIndex), RuntimeError> {
        let game_version = self.require_accepted_binding()?;
        let module_base = self.transport.module_base()?;
        let creation_time = self.transport.creation_time()?;
        let layout = inventory_layout(&self.layout);
        let (inventory, index) = {
            let mut view = TransportInventoryView {
                transport: &mut self.transport,
                module_base,
                creation_time: creation_time.clone(),
            };
            capture_read_only(&mut view, &layout, game_version)?
        };
        if inventory.pid != index.pid
            || inventory.process_creation_time != index.process_creation_time
        {
            return Err(dispatch_error(
                "PROCESS_INSTANCE_CHANGED: readback snapshots span game lifetimes",
            ));
        }
        // The readback proves the same process instance the plan named.
        if inventory.pid == self.transport.pid() && inventory.process_creation_time != creation_time
        {
            return Err(RuntimeError::ProcessInstanceChanged { pid: inventory.pid });
        }
        Ok((inventory, index))
    }

    /// `LiveAddAdapter.recover`: read the receipt, verify, never dispatch.
    ///
    /// It reports success only together with a proven terminal owner. A receipt
    /// that settles while the transport still holds an allocation or a debug
    /// session is refused: the operation stays the adapter's pending owner, so
    /// the failure cannot admit a second dispatch.
    fn recover(
        &mut self,
        operation_id: &str,
        pid: u32,
        process_creation_time: Option<&str>,
    ) -> Result<Value, RuntimeError> {
        self.refresh_pending();
        if let Some(pending) = &self.pending {
            if pending != operation_id {
                return Err(rejected("Another native operation still owns the adapter"));
            }
        }
        self.require_instance(pid, process_creation_time)?;
        // The operation owns the adapter until the proof exists, not until a
        // verification attempt happens to return.
        self.retain_pending(operation_id, pid, process_creation_time);
        let receipt = self.transport.status(operation_id)?;
        if self.owner_released(&receipt) {
            self.clear_pending();
            // Only a native settled receipt takes the adapter's derived
            // `breakpoints` view; an authoritative historical classification is
            // returned exactly as it was recorded, under its own schema.
            return Ok(if settled(&receipt) {
                normalize(receipt)
            } else {
                receipt
            });
        }
        // Verification only: the transport re-reads the target and settles the
        // receipt when it can prove the outcome. It never dispatches again.
        let released = self.transport.release(operation_id)?;
        if self.owner_released(&released) {
            self.clear_pending();
            return Ok(if settled(&released) {
                normalize(released)
            } else {
                released
            });
        }
        // Business verification is useful evidence, but it cannot recreate or
        // release the old allocation/debugger/thread owner, and a settled
        // receipt that outlives its owner is not proof either.
        Err(retained_owner_error(operation_id, &released))
    }

    fn settled_receipt(&mut self, operation_id: &str) -> Result<Option<Value>, RuntimeError> {
        self.refresh_pending();
        if let Some(pending) = &self.pending {
            if pending != operation_id {
                return Err(rejected("Another native operation still owns the adapter"));
            }
        }
        let receipt = self.transport.status(operation_id)?;
        if self.owner_released(&receipt) {
            if self.pending.as_deref() == Some(operation_id) {
                self.clear_pending();
            }
            return Ok(Some(if settled(&receipt) {
                normalize(receipt)
            } else {
                receipt
            }));
        }
        Ok(None)
    }

    fn require_process_instance(
        &mut self,
        pid: u32,
        process_creation_time: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.require_instance(pid, process_creation_time)
    }

    /// `LiveAddAdapter.submission_absent`: local knowledge only.
    fn submission_absent(&mut self, operation_id: &str) -> bool {
        !self.transport.operation_known(operation_id)
    }

    /// Every durable preview child this parent operation owns, read-only.
    fn preview_children(&mut self, parent_operation_id: &str) -> Result<Vec<Value>, RuntimeError> {
        self.transport.preview_receipts(parent_operation_id)
    }

    fn safe_to_shutdown(&mut self) -> bool {
        self.refresh_pending();
        self.pending.is_none() && self.transport.safe_to_shutdown()
    }

    /// The display version this executor's binding was accepted with.
    fn display_version(&self) -> &str {
        &self.display_version
    }
}

/// A bounded wait budget, so tests never sleep and the product can.
#[derive(Debug, Clone, Copy)]
pub struct DispatchBudget {
    pub polls: u32,
    pub pause: fn(),
}

impl DispatchBudget {
    /// The shipped `wait`: 15 s at a 50 ms poll.
    pub const PRODUCT: Self = Self {
        polls: 300,
        pause: product_pause,
    };
}

fn product_pause() {
    std::thread::sleep(std::time::Duration::from_millis(50));
}

/// `LiveAddAdapter.normalize`: a zero breakpoint count becomes an empty list.
pub fn normalize(value: Value) -> Value {
    let mut value = value;
    if let Some(object) = value.as_object_mut() {
        let count = object
            .get("breakpoint_count")
            .and_then(|value| value.as_i64())
            .unwrap_or(-1);
        object.insert(
            "breakpoints".to_string(),
            if count == 0 {
                json!([])
            } else {
                json!(["unconfirmed"])
            },
        );
    }
    value
}

/// `live_add_profile` fields an inventory capture resolves addresses with.
pub fn inventory_layout(layout: &LiveAddLayout) -> InventoryLayout {
    InventoryLayout {
        insertion_rva: layout.insertion_rva,
        manager_pointer_rva: layout.manager_pointer_rva,
        container_offset: layout.container_offset,
        capacity_offset: layout.capacity_offset,
        serial_index_offset: layout.serial_index_offset,
        capacity: layout.capacity,
        record_size: layout.record_size,
        serial_counter_offset: layout.serial_counter_offset,
        // The executor is pinned to the PC v2.01 manager-object ABI; the
        // version gate and the dispatch-signature read refuse anything else
        // before this layout is used.
        inventory_global_mode: Some(
            crate::mutation::inventory::INVENTORY_GLOBAL_MODE_MANAGER_OBJECT,
        ),
    }
}

/// Read the builder's ambient identity `A` exactly as the reviewed chain
/// computes it, after proving every function on that chain is byte-identical
/// to the decoded image.
///
/// `A` is `0` without a session, outside session states 2 and 4, while the
/// online gate is clear, or for an identity of another kind or class. An
/// identity object the game has not initialized yet is refused rather than
/// guessed, since the builder would initialize it first.
pub(crate) fn read_builder_ambient_identity(
    read: &mut dyn FnMut(u64, usize) -> Result<Vec<u8>, RuntimeError>,
    module_base: u64,
    layout: &BuilderIdentityLayout,
) -> Result<u64, RuntimeError> {
    for (rva, code) in layout.code {
        let expected = hex_decode(code)?;
        if read(module_base + rva, expected.len())? != expected {
            return Err(dispatch_error("Builder identity code differs"));
        }
    }
    let u64_at = |raw: &[u8], offset: usize| -> Result<u64, RuntimeError> {
        raw.get(offset..offset + 8)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u64::from_le_bytes)
            .ok_or_else(|| dispatch_error("Partial builder identity read"))
    };
    let byte_at = |raw: Vec<u8>| -> Result<u8, RuntimeError> {
        raw.first()
            .copied()
            .ok_or_else(|| dispatch_error("Partial builder identity read"))
    };
    let session = u64_at(&read(module_base + layout.session_pointer_rva, 8)?, 0)?;
    if session == 0 {
        return Ok(0);
    }
    let state = byte_at(read(session + layout.session_state_offset, 1)?)?;
    if state != 2 && state != 4 {
        return Ok(0);
    }
    if byte_at(read(module_base + layout.online_gate_rva, 1)?)? == 0 {
        return Ok(0);
    }
    if byte_at(read(module_base + layout.identity_ready_rva, 1)?)? == 0 {
        return Err(rejected(
            "The game has not initialized its player identity yet; try again shortly",
        ));
    }
    let identity = read(module_base + layout.identity_rva, 0x13)?;
    if identity.len() != 0x13 {
        return Err(dispatch_error("Partial builder identity read"));
    }
    let kind = u16::from_le_bytes([identity[0x10], identity[0x11]]);
    if kind & 0xFF00 != 0x100 || !matches!(identity[0x12], 1 | 2) {
        return Ok(0);
    }
    u64_at(&identity, 0)
}

fn read_u64<T: LiveAddTransport + ?Sized>(
    transport: &mut T,
    address: u64,
) -> Result<u64, RuntimeError> {
    let raw = transport.read(address, 8)?;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&raw);
    Ok(u64::from_le_bytes(bytes))
}

/// Where [`ReceiptStore`] keeps receipts it did not write (research probes).
pub const FOREIGN_RECEIPT_DIRECTORY: &str = "foreign-receipts";

/// The durable receipt store: `<operation_id>.json`, written atomically.
pub struct ReceiptStore {
    pub directory: PathBuf,
}

impl ReceiptStore {
    pub fn new(directory: &Path) -> Result<Self, RuntimeError> {
        std::fs::create_dir_all(directory).map_err(|error| RuntimeError::Io {
            path: directory.display().to_string(),
            detail: error.to_string(),
        })?;
        let store = Self {
            directory: directory.to_path_buf(),
        };
        store.set_aside_foreign_receipts()?;
        Ok(store)
    }

    /// Move receipts this product never writes into [`FOREIGN_RECEIPT_DIRECTORY`].
    ///
    /// Every product receipt is `<canonical operation UUID>.json` (plus its
    /// `.classification.json` sidecar). A research probe run against the same
    /// state root leaves `v202-noop-<pid>.json` and the like, which no product
    /// path can classify or recover; left in place they would refuse every
    /// later live addition. They are kept, not deleted, and never read again.
    fn set_aside_foreign_receipts(&self) -> Result<(), RuntimeError> {
        let io = |path: &Path, error: std::io::Error| RuntimeError::Io {
            path: path.display().to_string(),
            detail: error.to_string(),
        };
        let entries =
            std::fs::read_dir(&self.directory).map_err(|error| io(&self.directory, error))?;
        for entry in entries {
            let path = entry.map_err(|error| io(&self.directory, error))?.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(stem) = name.strip_suffix(".json") else {
                continue;
            };
            let stem = stem.strip_suffix(".classification").unwrap_or(stem);
            if !path.is_file() || is_canonical_uuid(stem) {
                continue;
            }
            let aside = self.directory.join(FOREIGN_RECEIPT_DIRECTORY);
            std::fs::create_dir_all(&aside).map_err(|error| io(&aside, error))?;
            let target = aside.join(name);
            if target.exists() {
                return Err(rejected(format!(
                    "Foreign native receipt {} is not a live-add operation; \
                     move it out of {} and retry",
                    path.display(),
                    self.directory.display()
                )));
            }
            std::fs::rename(&path, &target).map_err(|error| io(&path, error))?;
        }
        Ok(())
    }

    pub fn path(&self, operation_id: &str) -> PathBuf {
        self.directory.join(format!("{operation_id}.json"))
    }

    /// `<directory>/<operation_id>.classification.json`.
    ///
    /// The one place the historical classification's file name is built, so a
    /// classification is a sidecar beside the receipt it classifies and never a
    /// second receipt.
    pub fn classification_path(&self, operation_id: &str) -> PathBuf {
        self.directory
            .join(format!("{operation_id}.classification.json"))
    }

    /// `NativeLiveAddTransport._save`: a temporary file, then a rename.
    pub fn save(&self, receipt: &Value) -> Result<(), RuntimeError> {
        let operation_id = receipt
            .get("operation_id")
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Native receipt has no operation identity"))?;
        let path = self.path(operation_id);
        let temporary = path.with_extension("json.tmp");
        let text = serde_json::to_string(receipt).map_err(|error| RuntimeError::Io {
            path: temporary.display().to_string(),
            detail: error.to_string(),
        })?;
        // Write, flush the bytes to the device, then rename: a receipt the caller
        // has been told is durable is on disk, not only in a cache.
        let mut file = std::fs::File::create(&temporary).map_err(|error| RuntimeError::Io {
            path: temporary.display().to_string(),
            detail: error.to_string(),
        })?;
        file.write_all(text.as_bytes())
            .map_err(|error| RuntimeError::Io {
                path: temporary.display().to_string(),
                detail: error.to_string(),
            })?;
        file.sync_all().map_err(|error| RuntimeError::Io {
            path: temporary.display().to_string(),
            detail: error.to_string(),
        })?;
        drop(file);
        std::fs::rename(&temporary, &path).map_err(|error| RuntimeError::Io {
            path: path.display().to_string(),
            detail: error.to_string(),
        })
    }

    pub fn read(&self, operation_id: &str) -> Result<Value, RuntimeError> {
        read_json(&self.path(operation_id))
    }

    pub fn exists(&self, operation_id: &str) -> bool {
        self.path(operation_id).is_file()
    }

    /// `_unresolved_owner`: every receipt that still owns the target.
    ///
    /// The one authoritative admission reading: a native settled receipt and an
    /// explicit historical classification whose binding still holds both mean the
    /// operation no longer owns the target. A sidecar that exists but does not
    /// bind is an error, never a silent "not classified".
    pub fn unresolved_owner(&self) -> Result<Option<String>, RuntimeError> {
        for value in self.all()? {
            let operation_id = value
                .get("operation_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if self.authoritative_state(&value)?.is_some() {
                continue;
            }
            return Ok(Some(operation_id));
        }
        Ok(None)
    }

    /// The unresolved receipt that still owns the process instance `pid`
    /// created at `creation` (`None` when no such process runs any more).
    ///
    /// A receipt dispatched into another process lifetime cannot own this one:
    /// its memory, debugger session and allocation ended with that process, and
    /// the durable record stays here for recovery either way. Receipts written
    /// by v0.7.0 to v0.7.2 name only a pid: another pid is another process, and
    /// the same pid without a creation time is still treated as an owner.
    pub fn unresolved_owner_of(
        &self,
        pid: u32,
        creation: Option<&str>,
    ) -> Result<Option<String>, RuntimeError> {
        let Some(creation) = creation else {
            return Ok(None);
        };
        for value in self.all()? {
            if self.authoritative_state(&value)?.is_some() {
                continue;
            }
            let other_pid = value
                .get("pid")
                .and_then(Value::as_u64)
                .is_some_and(|recorded| recorded != u64::from(pid));
            let other_lifetime = value
                .get("process_creation_time")
                .and_then(Value::as_str)
                .is_some_and(|recorded| recorded != creation);
            if other_pid || other_lifetime {
                continue;
            }
            return Ok(Some(
                value
                    .get("operation_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ));
        }
        Ok(None)
    }

    /// The one authoritative terminal reading of one durable receipt.
    ///
    /// `Ok(Some(value))` means this operation is finished: the native receipt
    /// itself when it is settled, or the explicit historical classification when
    /// that classification still binds to the exact bytes on disk. `Ok(None)` is
    /// an owner that is still open. The historical value is returned unchanged
    /// and stays a distinct schema: it never claims the native receipt settled.
    pub fn authoritative_state(&self, receipt: &Value) -> Result<Option<Value>, RuntimeError> {
        if settled(receipt) {
            return Ok(Some(receipt.clone()));
        }
        let Some(operation_id) = receipt.get("operation_id").and_then(Value::as_str) else {
            return Ok(None);
        };
        crate::mutation::historical_preview::valid_classification(self, operation_id)
    }

    /// Every receipt in the directory, in file-name order.
    pub fn all(&self) -> Result<Vec<Value>, RuntimeError> {
        let entries = std::fs::read_dir(&self.directory).map_err(|error| RuntimeError::Io {
            path: self.directory.display().to_string(),
            detail: error.to_string(),
        })?;
        let mut values = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| RuntimeError::Io {
                path: self.directory.display().to_string(),
                detail: error.to_string(),
            })?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".classification.json"))
            {
                // A classification is a sidecar, never a second receipt.
                continue;
            }
            // Every product receipt is `<canonical operation UUID>.json`. Anything
            // else (a research probe's receipt, say) can be neither classified
            // nor recovered here, so it is named and refused instead of failing
            // later with an anonymous identity error.
            if !path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(is_canonical_uuid)
            {
                return Err(rejected(format!(
                    "Foreign native receipt {} is not a live-add operation; \
                     move it out of {} and retry",
                    path.display(),
                    self.directory.display()
                )));
            }
            let value = read_json(&path)?;
            if value.get("pid").and_then(Value::as_u64).is_none() {
                return Err(rejected(format!(
                    "Unresolved native receipt {}: Missing receipt process identity",
                    path.display()
                )));
            }
            values.push(value);
        }
        Ok(values)
    }
}

/// `<directory>/admission.lock`, held only while one operation is admitted.
///
/// On Windows the lock is the open, unshared file handle rather than the
/// file's existence, so the operating system releases it when the holder
/// exits. A file left behind by a killed or crashed process (any earlier
/// version included) is therefore not a holder and never fences admission.
pub struct AdmissionLock {
    path: PathBuf,
    file: Option<std::fs::File>,
}

/// What [`AdmissionLock::reset`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionReset {
    /// No lock file existed.
    Absent,
    /// A lock file nobody held was removed.
    Cleared,
    /// A running executor holds the lock; nothing was changed.
    Held,
}

impl AdmissionReset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Cleared => "cleared",
            Self::Held => "held",
        }
    }
}

/// `ERROR_SHARING_VIOLATION`: another open handle refuses to share the file.
#[cfg(windows)]
const ERROR_SHARING_VIOLATION: i32 = 32;

impl AdmissionLock {
    pub fn acquire(directory: &Path) -> Result<Self, RuntimeError> {
        let path = directory.join("admission.lock");
        std::fs::create_dir_all(directory).map_err(|error| RuntimeError::Io {
            path: directory.display().to_string(),
            detail: error.to_string(),
        })?;
        match Self::open_exclusive(&path) {
            Ok(file) => Ok(Self {
                path,
                file: Some(file),
            }),
            Err(error) if Self::held_elsewhere(&error) => Err(rejected(
                "Another native executor is admitting an operation",
            )),
            Err(error) => Err(RuntimeError::Io {
                path: path.display().to_string(),
                detail: error.to_string(),
            }),
        }
    }

    /// Remove a lock file no live process holds, and report what was found.
    ///
    /// Runs at runtime start and when the player asks for a reset. It never
    /// reads or touches a receipt, so an unresolved operation stays fenced by
    /// its receipt exactly as before.
    pub fn reset(directory: &Path) -> Result<AdmissionReset, RuntimeError> {
        let path = directory.join("admission.lock");
        if !path.exists() {
            return Ok(AdmissionReset::Absent);
        }
        match Self::open_exclusive(&path) {
            Ok(file) => {
                drop(Self {
                    path,
                    file: Some(file),
                });
                Ok(AdmissionReset::Cleared)
            }
            Err(error) if Self::held_elsewhere(&error) => Ok(AdmissionReset::Held),
            Err(error) => Err(RuntimeError::Io {
                path: path.display().to_string(),
                detail: error.to_string(),
            }),
        }
    }

    #[cfg(windows)]
    fn open_exclusive(path: &Path) -> std::io::Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(path)
    }

    #[cfg(windows)]
    fn held_elsewhere(error: &std::io::Error) -> bool {
        error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)
    }

    #[cfg(not(windows))]
    fn open_exclusive(path: &Path) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    }

    #[cfg(not(windows))]
    fn held_elsewhere(error: &std::io::Error) -> bool {
        error.kind() == std::io::ErrorKind::AlreadyExists
    }
}

impl Drop for AdmissionLock {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            drop(file);
            // Best effort: an older build still treats the file's existence as
            // the lock, so leave none behind. A racing holder keeps it open.
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(all(test, windows))]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod admission_lock_tests {
    use super::{AdmissionLock, AdmissionReset};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nioh3-admission-lock-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn a_held_admission_refuses_a_second_one_until_released() {
        let directory = scratch("held");
        let first = AdmissionLock::acquire(&directory).expect("first admission");
        let refused = AdmissionLock::acquire(&directory)
            .err()
            .expect("a second admission is refused while the first is held");
        assert!(refused
            .message()
            .contains("Another native executor is admitting an operation"));
        drop(first);
        assert!(
            !directory.join("admission.lock").exists(),
            "a released admission leaves no file for older builds to trip on"
        );
        drop(AdmissionLock::acquire(&directory).expect("admission after release"));
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_lock_file_left_by_a_dead_process_does_not_fence_admission() {
        let directory = scratch("stale");
        let path = directory.join("admission.lock");
        std::fs::write(&path, b"").expect("stale lock file");
        let admission = AdmissionLock::acquire(&directory)
            .expect("a lock file nobody holds open is not an owner");
        drop(admission);
        assert!(!path.exists(), "the stale file is cleaned up on release");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_reset_clears_only_a_lock_nobody_holds_and_never_a_receipt() {
        let directory = scratch("reset");
        assert_eq!(
            AdmissionLock::reset(&directory).expect("reset"),
            AdmissionReset::Absent
        );
        let path = directory.join("admission.lock");
        let receipt = directory.join("3f2a8c1e-0d4b-4c6a-9f1e-5b7d2a9c4e10.json");
        std::fs::write(&receipt, b"{}").expect("receipt");
        std::fs::write(&path, b"").expect("stale lock file");
        assert_eq!(
            AdmissionLock::reset(&directory).expect("reset"),
            AdmissionReset::Cleared
        );
        assert!(!path.exists(), "the stale lock is gone");
        assert!(receipt.exists(), "a receipt is never touched");
        let held = AdmissionLock::acquire(&directory).expect("admission");
        assert_eq!(
            AdmissionLock::reset(&directory).expect("reset"),
            AdmissionReset::Held
        );
        assert!(path.exists(), "a held lock is left in place");
        drop(held);
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// `LiveAddApplication` persistence check against the decrypted save.
pub fn save_sha256(path: &Path) -> Result<String, RuntimeError> {
    Ok(sha256_hex(&read_bytes(path)?))
}

/// The candidate transfer type, re-exported for callers that build a plan
/// without the application.
pub type ExecutorCandidate = InstallationCandidate;

/// Stable ordering helper the batch uses when it reports receipts.
pub fn ordered_receipts(receipts: &BTreeMap<String, Value>) -> Vec<Value> {
    receipts.values().cloned().collect()
}

/// Unused imports that document the shim's own contract addresses.
#[allow(dead_code)]
fn _shim_offsets() -> [u64; 7] {
    [
        DISPATCH_MARKER_OFFSET,
        BUILDER_RESULT_OFFSET,
        DISPATCH_STATUS_OFFSET,
        DISPATCH_SLOT_OFFSET,
        INSERTION_RESULT_OFFSET,
        DISPATCH_DESCRIPTOR_OFFSET,
        DISPATCH_REMAINDER_OFFSET,
    ]
}

/// Local evidence about the current synchronous admission. A late observer
/// cannot construct a refusal from an absent or unreadable receipt.
#[cfg(windows)]
#[derive(Debug)]
pub(super) enum DispatchFailure {
    NotSubmitted(RuntimeError),
    CheckReceipt(RuntimeError),
}

#[cfg(windows)]
pub(super) mod windows_transport {
    use super::*;
    use crate::mutation::win_session::{
        DebugEvent, DebugSession, PostResumeVerifyOutcome, ResurrectedThread, RuntimeOwnerSession,
        RuntimeOwnerSnapshot, WindowsDebugSession, EXCEPTION_BREAKPOINT, EXCEPTION_SINGLE_STEP,
    };

    /// Maximum post-resume verification barrier passes before failing closed on
    /// persistent hardware-breakpoint resurrection (e.g. `NtContinue`).
    pub(in crate::mutation) const MAX_POST_RESUME_VERIFY_PASSES: u32 = 3;
    /// Maximum debug events drained while establishing a cleanup barrier.
    const CLEANUP_BARRIER_MAX_EVENTS: u64 = DISPATCH_EVENT_SAFETY_MAX;
    /// Maximum 100 ms wait timeouts while establishing a cleanup barrier (5 s).
    const CLEANUP_BARRIER_MAX_TIMEOUTS: u32 = 50;

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub(in crate::mutation) struct PostResumeVerification {
        pub passes: u32,
        pub resurrected: Vec<ResurrectedThread>,
    }

    #[derive(Debug)]
    pub(in crate::mutation) struct PostResumeVerifyFailure {
        pub error: RuntimeError,
        pub verification: PostResumeVerification,
    }

    /// How long the dispatch loop waits for the accepted idle window.
    ///
    /// This is real monotonic time before the redirect, matching the shipped
    /// `wait` of "15 s at a 50 ms poll" in spirit: an attach burst of thread and
    /// DLL events must not consume the observation period.
    pub(in crate::mutation) const DISPATCH_IDLE_DEADLINE_MS: u64 = 10_000;
    /// Hard safety cap on debug events for one dispatch.
    ///
    /// A runaway event stream must not keep the debugger attached forever, but
    /// this is a distinct condition with its own failure reason: an attach burst
    /// is not an idle miss.
    pub(in crate::mutation) const DISPATCH_EVENT_SAFETY_MAX: u64 = 10_000;
    /// Rounds allowed *after* the redirect, where the target already sits inside
    /// the shim. The round bound survives only here, so the unsafe window is
    /// never longer than the shipped 100-round bound it replaces.
    pub(in crate::mutation) const DISPATCH_POST_REDIRECT_ROUNDS: u64 = 100;

    /// The bounded window one dispatch may use before and after the redirect.
    #[derive(Debug, Clone, Copy)]
    pub(in crate::mutation) struct DispatchWindow {
        /// Pre-redirect acceptance deadline, measured with `Instant`.
        idle_deadline: std::time::Duration,
        /// Hard cap on loop iterations (one debug event or one wait timeout).
        event_safety_max: u64,
        /// Iterations allowed after the redirect, before acknowledgement.
        post_redirect_rounds: u64,
    }

    impl DispatchWindow {
        /// The shipped window: 10 s of idle observation before the redirect,
        /// then the unchanged 100-round post-redirect bound.
        pub(in crate::mutation) const PRODUCT: Self = Self {
            idle_deadline: std::time::Duration::from_millis(DISPATCH_IDLE_DEADLINE_MS),
            event_safety_max: DISPATCH_EVENT_SAFETY_MAX,
            post_redirect_rounds: DISPATCH_POST_REDIRECT_ROUNDS,
        };
    }

    /// Shared event budget. Only the idle phase uses an elapsed deadline.
    #[derive(Default)]
    pub(in crate::mutation) struct EventBudget {
        rounds: u64,
        post: u64,
    }
    impl EventBudget {
        pub(in crate::mutation) fn next(
            &mut self,
            window: DispatchWindow,
            elapsed: std::time::Duration,
            redirected: bool,
        ) -> Result<u64, (&'static str, RuntimeError)> {
            self.rounds += 1;
            if !redirected && elapsed >= window.idle_deadline {
                return Err((
                    STOP_IDLE_DEADLINE,
                    dispatch_error("No accepted idle dispatch before timeout"),
                ));
            }
            if self.rounds > window.event_safety_max {
                return Err((
                    STOP_EVENT_SAFETY_BOUND,
                    dispatch_error(
                        "Native dispatch event safety bound reached before the idle window",
                    ),
                ));
            }
            if redirected {
                self.post += 1;
                if self.post > window.post_redirect_rounds {
                    return Err((
                        STOP_POST_REDIRECT_BOUND,
                        dispatch_error(
                            "Native dispatch did not acknowledge before the post-redirect bound",
                        ),
                    ));
                }
            }
            Ok(self.rounds)
        }
    }

    /// Why the dispatch loop stopped.
    const STOP_ACCEPTED: &str = "accepted";
    const STOP_IDLE_DEADLINE: &str = "idle_deadline";
    const STOP_EVENT_SAFETY_BOUND: &str = "event_safety_bound";
    const STOP_POST_REDIRECT_BOUND: &str = "post_redirect_bound";
    const STOP_EXIT_PROCESS: &str = "exit_process";
    const STOP_OWNERSHIP_FAILURE: &str = "ownership_failure";
    const STOP_ERROR: &str = "error";

    /// Event-kind and acceptance counters for one dispatch attempt.
    ///
    /// They exist because a settled receipt alone cannot separate "the entry was
    /// never executed" from "the entry was executed and the ownership recheck
    /// rejected it": the rejected path is deliberately silent.
    #[derive(Debug, Clone, Copy, Default)]
    pub(in crate::mutation) struct DispatchDiagnostics {
        rounds: u64,
        wait_timeouts: u64,
        create_process: u64,
        create_thread: u64,
        load_dll: u64,
        exit_thread: u64,
        exit_process: u64,
        pub(in crate::mutation) breakpoint_exceptions: u64,
        single_steps: u64,
        pub(in crate::mutation) other_exceptions: u64,
        other_events: u64,
        entry_hits: u64,
        entry_hits_accepted: u64,
        entry_ownership_rejects: u64,
        entry_ownership_reject_manager: u64,
        entry_ownership_reject_data: u64,
        acknowledgement_hits: u64,
        foreign_target_hits: u64,
        threads_armed: u64,
        post_restore_verify_passes: u32,
        dr_resurrections: u64,
        stop_reason: &'static str,
    }

    /// The receipt shape of one attempt's diagnostics.
    fn diagnostics_json(diagnostics: &DispatchDiagnostics, elapsed: std::time::Duration) -> Value {
        json!({
            "rounds": diagnostics.rounds,
            "wait_timeouts": diagnostics.wait_timeouts,
            "create_process": diagnostics.create_process,
            "create_thread": diagnostics.create_thread,
            "load_dll": diagnostics.load_dll,
            "exit_thread": diagnostics.exit_thread,
            "exit_process": diagnostics.exit_process,
            "breakpoint_exceptions": diagnostics.breakpoint_exceptions,
            "single_steps": diagnostics.single_steps,
            "other_exceptions": diagnostics.other_exceptions,
            "other_events": diagnostics.other_events,
            "entry_hits": diagnostics.entry_hits,
            "entry_hits_accepted": diagnostics.entry_hits_accepted,
            "entry_ownership_rejects": diagnostics.entry_ownership_rejects,
            "entry_ownership_reject_manager": diagnostics.entry_ownership_reject_manager,
            "entry_ownership_reject_data": diagnostics.entry_ownership_reject_data,
            "acknowledgement_hits": diagnostics.acknowledgement_hits,
            "foreign_target_hits": diagnostics.foreign_target_hits,
            "threads_armed": diagnostics.threads_armed,
            "post_restore_verify_passes": diagnostics.post_restore_verify_passes,
            "dr_resurrections": diagnostics.dr_resurrections,
            "elapsed_ms": elapsed.as_millis().min(u128::from(u64::MAX)) as u64,
            "stop_reason": diagnostics.stop_reason,
        })
    }

    fn thread_cleanup_json(snapshot: &RuntimeOwnerSnapshot) -> Value {
        let mut threads = serde_json::Map::new();
        for thread in &snapshot.threads {
            threads.insert(
                format!("{}:{}", thread.tid, thread.instance),
                json!({
                    "tid": thread.tid,
                    "instance": thread.instance,
                    "handle": thread.handle,
                    "handle_provenance": thread.handle_provenance,
                    "run_state": thread.run_state,
                    "cleanup_state": thread.cleanup_state,
                    "error": thread.error,
                }),
            );
        }
        Value::Object(threads)
    }

    pub(in crate::mutation) fn thread_cleanup_complete(snapshot: &RuntimeOwnerSnapshot) -> bool {
        snapshot
            .threads
            .iter()
            .all(|thread| COMPLETED_CLEANUP_STATES.contains(&thread.cleanup_state))
    }

    /// Establish one debugger-owned stop barrier for cleanup. Every event that
    /// is not the barrier is continued according to its actual ownership; a
    /// foreign exception is never swallowed as handled.
    pub(in crate::mutation) fn cleanup_barrier<S: RuntimeOwnerSession>(
        session: &mut S,
        diagnostics: &mut DispatchDiagnostics,
    ) -> Result<DebugEvent, RuntimeError> {
        let mut ignored_resurrections = Vec::new();
        cleanup_barrier_with_resurrections(session, diagnostics, &mut ignored_resurrections)
    }

    fn cleanup_barrier_with_resurrections<S: RuntimeOwnerSession>(
        session: &mut S,
        diagnostics: &mut DispatchDiagnostics,
        resurrected_hits: &mut Vec<ResurrectedThread>,
    ) -> Result<DebugEvent, RuntimeError> {
        session.begin_cleanup_barrier()?;
        let mut events: u64 = 0;
        let mut timeouts: u32 = 0;
        while events < CLEANUP_BARRIER_MAX_EVENTS && timeouts < CLEANUP_BARRIER_MAX_TIMEOUTS {
            let Some(event) = session.wait(100)? else {
                timeouts += 1;
                continue;
            };
            events += 1;
            if event.is_create_thread() || event.is_create_process() {
                if event.is_create_process() {
                    diagnostics.create_process += 1;
                } else {
                    diagnostics.create_thread += 1;
                }
                if let Some(handle) = event.thread_handle {
                    session.adopt_thread(event.tid, handle)?;
                }
                session.resume(&event, true)?;
                continue;
            }
            if event.is_exit_thread() {
                diagnostics.exit_thread += 1;
                session.resume(&event, true)?;
                continue;
            }
            if event.is_exit_process() {
                diagnostics.exit_process += 1;
                session.resume(&event, true)?;
                return Err(dispatch_error("Process exited before cleanup barrier"));
            }
            if event.is_load_dll() || !event.is_exception() {
                if event.is_load_dll() {
                    diagnostics.load_dll += 1;
                }
                session.resume(&event, true)?;
                continue;
            }
            let code = event.exception_code.unwrap_or_default();
            if code == EXCEPTION_BREAKPOINT {
                if session.is_owned_breakpoint(&event) {
                    diagnostics.breakpoint_exceptions += 1;
                    return Ok(event);
                }
                diagnostics.other_exceptions += 1;
                session.resume(&event, false)?;
                continue;
            }
            if code == EXCEPTION_SINGLE_STEP {
                diagnostics.single_steps += 1;
                let mut context = session.context(event.tid)?;
                let currently_armed = session.is_owned_single_step(event.tid, &context);
                let resurrected_instance = if currently_armed {
                    None
                } else {
                    session.resurrected_or_owned_single_step_instance(event.tid, &context)
                };
                let owned = currently_armed || resurrected_instance.is_some();
                if owned {
                    let which = context.dr6 & 0xe00f;
                    let hit = resurrected_instance.map(|instance| ResurrectedThread {
                        tid: event.tid,
                        instance,
                        dr0: context.dr0,
                        dr1: context.dr1,
                        dr7: context.dr7,
                    });
                    context.dr6 &= !which;
                    context.eflags |= 0x10000;
                    session.set_context(event.tid, &context)?;
                    if let Some(hit) = hit {
                        resurrected_hits.push(hit);
                        session.clear_thread_debug_registers_now(event.tid)?;
                    }
                } else {
                    diagnostics.other_exceptions += 1;
                }
                session.resume(&event, owned)?;
                continue;
            }
            diagnostics.other_exceptions += 1;
            session.resume(&event, false)?;
        }
        Err(dispatch_error(
            "Debugger cleanup could not establish a stopped-event barrier",
        ))
    }

    /// Resume the process after restoration, pump a bounded quiescence window so
    /// in-flight user APCs (`KiInitializeUserApc -> NtContinue`) or SEH/VEH
    /// frames finish unwinding, establish a fresh owned stop barrier, and verify
    /// that every live previously armed thread still reads back clean debug
    /// registers before `detach()`.
    pub(in crate::mutation) fn verify_post_resume_debug_registers<S: RuntimeOwnerSession>(
        session: &mut S,
        diagnostics: &mut DispatchDiagnostics,
        initial_barrier: DebugEvent,
    ) -> Result<(DebugEvent, PostResumeVerification), PostResumeVerifyFailure> {
        if !session.has_any_armed_history() {
            return Ok((
                initial_barrier,
                PostResumeVerification {
                    passes: 0,
                    resurrected: Vec::new(),
                },
            ));
        }
        let mut current_barrier = initial_barrier;
        let mut all_resurrected = Vec::new();
        let fail = |error: RuntimeError,
                    passes: u32,
                    mut all_resurrected: Vec<ResurrectedThread>,
                    mut pass_resurrected: Vec<ResurrectedThread>,
                    diagnostics: &mut DispatchDiagnostics| {
            all_resurrected.append(&mut pass_resurrected);
            diagnostics.post_restore_verify_passes = passes;
            diagnostics.dr_resurrections = all_resurrected.len() as u64;
            PostResumeVerifyFailure {
                error,
                verification: PostResumeVerification {
                    passes,
                    resurrected: all_resurrected,
                },
            }
        };
        for pass in 1..=MAX_POST_RESUME_VERIFY_PASSES {
            diagnostics.post_restore_verify_passes = pass;
            let mut pass_resurrected = Vec::new();
            if let Err(error) = session.resume(&current_barrier, true) {
                return Err(fail(
                    error,
                    pass,
                    all_resurrected,
                    pass_resurrected,
                    diagnostics,
                ));
            }
            let window = session.post_restore_quiesce_window();
            if !window.is_zero() {
                let start = std::time::Instant::now();
                let mut pumped: u64 = 0;
                while pumped < CLEANUP_BARRIER_MAX_EVENTS {
                    let elapsed = start.elapsed();
                    if elapsed >= window {
                        break;
                    }
                    let remaining_ms = window
                        .saturating_sub(elapsed)
                        .as_millis()
                        .clamp(1, u128::from(u32::MAX))
                        as u32;
                    let event = match session.wait(remaining_ms) {
                        Ok(Some(event)) => event,
                        Ok(None) => break,
                        Err(error) => {
                            return Err(fail(
                                error,
                                pass,
                                all_resurrected,
                                pass_resurrected,
                                diagnostics,
                            ));
                        }
                    };
                    pumped += 1;
                    if event.is_create_thread() || event.is_create_process() {
                        if event.is_create_process() {
                            diagnostics.create_process += 1;
                        } else {
                            diagnostics.create_thread += 1;
                        }
                        if let Some(handle) = event.thread_handle {
                            if let Err(error) = session.adopt_thread(event.tid, handle) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        }
                        if let Err(error) = session.resume(&event, true) {
                            return Err(fail(
                                error,
                                pass,
                                all_resurrected,
                                pass_resurrected,
                                diagnostics,
                            ));
                        }
                        continue;
                    }
                    if event.is_exit_thread() {
                        diagnostics.exit_thread += 1;
                        if let Err(error) = session.resume(&event, true) {
                            return Err(fail(
                                error,
                                pass,
                                all_resurrected,
                                pass_resurrected,
                                diagnostics,
                            ));
                        }
                        continue;
                    }
                    if event.is_exit_process() {
                        diagnostics.exit_process += 1;
                        if let Err(error) = session.resume(&event, true) {
                            return Err(fail(
                                error,
                                pass,
                                all_resurrected,
                                pass_resurrected,
                                diagnostics,
                            ));
                        }
                        return Err(fail(
                            dispatch_error("Process exited during post-restore verification"),
                            pass,
                            all_resurrected,
                            pass_resurrected,
                            diagnostics,
                        ));
                    }
                    if !event.is_exception() {
                        if event.is_load_dll() {
                            diagnostics.load_dll += 1;
                        }
                        if let Err(error) = session.resume(&event, true) {
                            return Err(fail(
                                error,
                                pass,
                                all_resurrected,
                                pass_resurrected,
                                diagnostics,
                            ));
                        }
                        continue;
                    }
                    let code = event.exception_code.unwrap_or_default();
                    if code == EXCEPTION_BREAKPOINT {
                        if session.is_owned_breakpoint(&event) {
                            diagnostics.breakpoint_exceptions += 1;
                            if let Err(error) = session.resume(&event, true) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        } else {
                            diagnostics.other_exceptions += 1;
                            if let Err(error) = session.resume(&event, false) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        }
                        continue;
                    }
                    if code == EXCEPTION_SINGLE_STEP {
                        diagnostics.single_steps += 1;
                        let mut context = match session.context(event.tid) {
                            Ok(context) => context,
                            Err(error) => {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        };
                        if let Some(instance) =
                            session.resurrected_or_owned_single_step_instance(event.tid, &context)
                        {
                            let which = context.dr6 & 0xe00f;
                            let hit = ResurrectedThread {
                                tid: event.tid,
                                instance,
                                dr0: context.dr0,
                                dr1: context.dr1,
                                dr7: context.dr7,
                            };
                            context.dr6 &= !which;
                            context.eflags |= 0x10000;
                            if let Err(error) = session.set_context(event.tid, &context) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                            if let Err(error) = session.clear_thread_debug_registers_now(event.tid)
                            {
                                pass_resurrected.push(hit);
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                            pass_resurrected.push(hit);
                            if let Err(error) = session.resume(&event, true) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        } else {
                            diagnostics.other_exceptions += 1;
                            if let Err(error) = session.resume(&event, false) {
                                return Err(fail(
                                    error,
                                    pass,
                                    all_resurrected,
                                    pass_resurrected,
                                    diagnostics,
                                ));
                            }
                        }
                        continue;
                    }
                    diagnostics.other_exceptions += 1;
                    if let Err(error) = session.resume(&event, false) {
                        return Err(fail(
                            error,
                            pass,
                            all_resurrected,
                            pass_resurrected,
                            diagnostics,
                        ));
                    }
                }
            }
            let verify_barrier = match cleanup_barrier_with_resurrections(
                session,
                diagnostics,
                &mut pass_resurrected,
            ) {
                Ok(barrier) => barrier,
                Err(error) => {
                    return Err(fail(
                        error,
                        pass,
                        all_resurrected,
                        pass_resurrected,
                        diagnostics,
                    ));
                }
            };
            let final_pass = pass == MAX_POST_RESUME_VERIFY_PASSES;
            match session.verify_debug_registers_clean(final_pass) {
                Ok(PostResumeVerifyOutcome::Clean) => {
                    if pass_resurrected.is_empty() {
                        diagnostics.dr_resurrections = all_resurrected.len() as u64;
                        return Ok((
                            verify_barrier,
                            PostResumeVerification {
                                passes: pass,
                                resurrected: all_resurrected,
                            },
                        ));
                    }
                    all_resurrected.append(&mut pass_resurrected);
                    diagnostics.dr_resurrections = all_resurrected.len() as u64;
                    if final_pass {
                        return Err(fail(
                            RuntimeError::HookRestoreUnverified {
                                detail: "Resurrected hardware breakpoint fired during final post-resume verification pass".to_string(),
                            },
                            pass,
                            all_resurrected,
                            Vec::new(),
                            diagnostics,
                        ));
                    }
                    current_barrier = verify_barrier;
                }
                Ok(PostResumeVerifyOutcome::Repaired(mut hit)) => {
                    all_resurrected.append(&mut pass_resurrected);
                    all_resurrected.append(&mut hit);
                    diagnostics.dr_resurrections = all_resurrected.len() as u64;
                    current_barrier = verify_barrier;
                }
                Err(error) => {
                    return Err(fail(
                        error,
                        pass,
                        all_resurrected,
                        pass_resurrected,
                        diagnostics,
                    ));
                }
            }
        }
        Err(fail(
            RuntimeError::HookRestoreUnverified {
                detail: "Post-resume debug-register verification exhausted retry budget"
                    .to_string(),
            },
            MAX_POST_RESUME_VERIFY_PASSES,
            all_resurrected,
            Vec::new(),
            diagnostics,
        ))
    }

    /// The real transport: one `WindowsDebug` session per accepted dispatch.
    pub struct NativeDebugTransport {
        pid: u32,
        expected_creation: Option<u64>,
        layout: LiveAddLayout,
        module_name: String,
        store: ReceiptStore,
        /// The allocation an uncertain redirect still owns.
        retained: Option<u64>,
        /// The exact debugger/process owner for unresolved cleanup. A new
        /// process view cannot recreate its pending event or adopted handles.
        retained_session: Option<WindowsDebugSession>,
        /// The creation time of the live instance a pid names, `None` once it
        /// exits. Only that instance's unresolved receipts own this target.
        instance_probe: fn(u32) -> Result<Option<String>, RuntimeError>,
    }

    fn live_instance(pid: u32) -> Result<Option<String>, RuntimeError> {
        Ok(crate::platform::process_creation_filetime(pid)?.map(|time| time.to_string()))
    }

    impl NativeDebugTransport {
        pub fn new(
            pid: u32,
            layout: LiveAddLayout,
            module_name: &str,
            directory: &Path,
        ) -> Result<Self, RuntimeError> {
            Ok(Self {
                pid,
                expected_creation: None,
                layout,
                module_name: module_name.to_string(),
                store: ReceiptStore::new(directory)?,
                retained: None,
                retained_session: None,
                instance_probe: live_instance,
            })
        }

        pub fn receipts(&self) -> &ReceiptStore {
            &self.store
        }

        /// Pin fresh mutation admission to the process the host reviewed.
        /// Receipt-only recovery can retain the existing unbound constructor.
        pub fn with_expected_creation(mut self, creation: u64) -> Self {
            self.expected_creation = Some(creation);
            self
        }

        /// The unresolved receipt that still owns the running target instance.
        fn unresolved_target_owner(&self) -> Result<Option<String>, RuntimeError> {
            let instance = (self.instance_probe)(self.pid)?;
            self.store
                .unresolved_owner_of(self.pid, instance.as_deref())
        }

        fn open(&self) -> Result<WindowsDebugSession, RuntimeError> {
            let mut session = WindowsDebugSession::open(self.pid, &self.module_name)?;
            if let Some(expected) = self.expected_creation {
                let actual = session.creation_time()?;
                if actual != expected.to_string() {
                    return Err(dispatch_error(format!(
                        "COMPATIBILITY_IDENTITY_CHANGED: expected PID {} creation {expected}; actual creation {actual}. Reconnect and prepare a new operation; recover any uncertain receipt before retrying.", self.pid
                    )));
                }
            }
            Ok(session)
        }

        /// Verification-only settlement of a receipt that never acknowledged.
        fn verify_outcome(
            layout: LiveAddLayout,
            receipt: &mut Value,
            session: &mut WindowsDebugSession,
        ) -> Result<bool, RuntimeError> {
            let base = session.module_base()?;
            let manager = read_session_u64(session, base + layout.manager_pointer_rva)?;
            let data = read_session_u64(session, manager)?;
            if manager == 0 || data == 0 {
                return Ok(false);
            }
            let serial = read_session_u64(session, data + layout.serial_counter_offset)?;
            let slot = receipt.get("slot").and_then(Value::as_u64);
            let planned = receipt.get("serial").and_then(Value::as_u64);
            let source = receipt
                .get("source_hex")
                .and_then(Value::as_str)
                .map(hex_decode)
                .transpose()?;
            let container = data + layout.container_offset;
            if let (Some(slot), Some(planned), Some(source)) = (slot, planned, source) {
                let destination = session.read(
                    container + slot * layout.record_size as u64,
                    layout.record_size,
                )?;
                // A present destination record plus the advanced counter proves
                // the insertion happened; the shipment is resolved, not replayed.
                if destination[0] == source[0]
                    && destination[1] == source[1]
                    && destination[0x28..0x30] == source[0x28..0x30]
                    && serial > planned
                {
                    record_business_outcome(receipt, "completed", true);
                    return Ok(true);
                }
            }
            if let (Some(slot), Some(planned)) = (slot, planned) {
                let destination = session.read(
                    container + slot * layout.record_size as u64,
                    layout.record_size,
                )?;
                if destination[0] == 0 && destination[1] == 0 && serial == planned {
                    // The destination is still empty and the serial did not
                    // advance: the dispatch provably did not reach insertion.
                    record_business_outcome(receipt, "rejected", false);
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }

    fn record_business_outcome(receipt: &mut Value, phase: &str, completed: bool) {
        if let Some(object) = receipt.as_object_mut() {
            object.insert("phase".to_string(), json!(phase));
            object.insert("active".to_string(), json!(false));
            object.insert(
                "business_outcome".to_string(),
                json!(if completed { "committed" } else { "rejected" }),
            );
            if completed {
                object.insert(
                    "recovered_by".to_string(),
                    json!("destination_record_and_serial"),
                );
            } else {
                object.insert("recovered_by".to_string(), json!("proven_absence"));
            }
        }
    }

    fn read_session_u64<S: DebugSession>(
        session: &mut S,
        address: u64,
    ) -> Result<u64, RuntimeError> {
        let raw = session.read(address, 8)?;
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&raw);
        Ok(u64::from_le_bytes(bytes))
    }

    fn read_session_u32<S: DebugSession>(
        session: &mut S,
        address: u64,
    ) -> Result<u32, RuntimeError> {
        let raw = session.read(address, 4)?;
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&raw);
        Ok(u32::from_le_bytes(bytes))
    }

    /// The inventory reader over one debug session.
    ///
    /// The native index must be read through the shipped traversal, not derived
    /// from the container, so the preview baseline uses the same
    /// `capture_index`/`inspect_index` path the product's read-only capture does.
    struct SessionInventoryView<'a, S: RuntimeOwnerSession + ?Sized> {
        session: &'a mut S,
        module_base: u64,
        creation_time: String,
    }

    impl<S: RuntimeOwnerSession + ?Sized> InventoryProcess for SessionInventoryView<'_, S> {
        fn pid(&self) -> u32 {
            self.session.pid()
        }

        fn module_base(&self) -> u64 {
            self.module_base
        }

        fn creation_time(&mut self) -> Result<String, RuntimeError> {
            Ok(self.creation_time.clone())
        }

        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            self.session.read(address, size)
        }
    }

    /// One preview fingerprint read from the live owner over the given session.
    ///
    /// The container and both counters come from the same owner the dispatch is
    /// about to redirect, so a rejection can be decided against the actual
    /// manager/data object instead of a caller-supplied description of it.
    fn capture_preview_fingerprint<S: RuntimeOwnerSession>(
        session: &mut S,
        layout: &LiveAddLayout,
        module_base: u64,
        manager: u64,
        data: u64,
        process_creation_time: &str,
        capture_phase: &str,
    ) -> Result<Value, RuntimeError> {
        let container = session.read(
            data + layout.container_offset,
            layout.capacity as usize * layout.record_size,
        )?;
        let serial_counter = read_session_u64(session, data + layout.serial_counter_offset)?;
        let acquisition_order_counter = read_session_u32(session, data)?;
        // The *actual* native serial index, captured at the same stop through the
        // shipped traversal: the container and the index can disagree, so the
        // index is read here rather than derived from the records.
        let inventory_layout = inventory_layout(layout);
        let game_version = crate::mutation::inventory::accepted_inventory_version(
            &inventory_layout,
        )
        .ok_or_else(|| dispatch_error("Preview baseline has no accepted inventory version"))?;
        let native_index = {
            let mut view = SessionInventoryView {
                session,
                module_base,
                creation_time: process_creation_time.to_string(),
            };
            crate::mutation::inventory::capture_index(&mut view, &inventory_layout, game_version)?
                .to_json()
        };
        Ok(preview_owner_fingerprint(
            &container,
            serial_counter,
            acquisition_order_counter,
            &inventory_layout,
            layout.profile_id,
            session.pid(),
            process_creation_time,
            manager,
            data,
            module_base,
            &native_index,
            capture_phase,
        ))
    }

    // Equipment does not borrow the scroll serial-index contract. These facts
    // prove only unchanged equipment bytes/owner/counters across a nonallocating
    // builder whose code and no-serial descriptor were verified before redirect.
    fn equipment_fingerprint<S: RuntimeOwnerSession>(
        session: &mut S,
        layout: &LiveAddLayout,
        base: u64,
        manager: u64,
        data: u64,
    ) -> Result<Value, RuntimeError> {
        Ok(
            json!({"pid":session.pid(),"creation":session.creation_time()?,"module_base":base,
            "manager":manager,"data":data,"profile_id":layout.profile_id,
            "container_sha256":sha256_hex(&session.read(data+layout.container_offset,layout.capacity as usize*layout.record_size)?),
            "serial":read_session_u64(session,data+8)?,"acquisition_order":read_session_u32(session,data)?,
            "capacity":read_session_u64(session,data+layout.container_offset+layout.capacity_offset)?}),
        )
    }

    impl NativeDebugTransport {
        /// Only this synchronous call can attest to a refusal before submission.
        /// A missing receipt on a later status or recovery request proves nothing.
        pub(in crate::mutation) fn dispatch_with_evidence(
            &mut self,
            mode: DispatchMode,
            params: &Value,
        ) -> Result<Value, DispatchFailure> {
            let operation_id = params
                .get("operation_id")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    DispatchFailure::CheckReceipt(rejected(
                        "Native admission needs an operation identity",
                    ))
                })?
                .to_string();
            let occupied = || dispatch_error("Operation already submitted or executor is occupied");
            if self.store.exists(&operation_id) {
                return Err(DispatchFailure::CheckReceipt(occupied()));
            }
            let refused = |error| {
                // A duplicate, inaccessible receipt or historical classification
                // must still go through the existing reconciliation path.
                if matches!(self.store.path(&operation_id).try_exists(), Ok(false))
                    && matches!(
                        self.store.classification_path(&operation_id).try_exists(),
                        Ok(false)
                    )
                {
                    DispatchFailure::NotSubmitted(error)
                } else {
                    DispatchFailure::CheckReceipt(error)
                }
            };
            if self.retained.is_some() || self.retained_session.is_some() {
                return Err(refused(occupied()));
            }
            let _admission = AdmissionLock::acquire(&self.store.directory).map_err(refused)?;
            if let Some(unresolved) = self.unresolved_target_owner().map_err(refused)? {
                return Err(refused(dispatch_error(format!(
                    "Previous native operation {unresolved} is unresolved; recover it, never replay"
                ))));
            }
            if self.store.exists(&operation_id) {
                return Err(DispatchFailure::CheckReceipt(occupied()));
            }
            let mut session = self.open().map_err(refused)?;
            let creation = session.creation_time().map_err(refused)?;
            if params.get("process_creation_time").and_then(Value::as_str)
                != Some(creation.as_str())
            {
                return Err(refused(dispatch_error(
                    "PROCESS_INSTANCE_CHANGED: native admission refused",
                )));
            }
            // From the first persistence attempt onward, require receipt evidence
            // even if a subsequent read cannot find the file.
            self.submit_admitted(mode, params, operation_id, session, creation)
                .map_err(DispatchFailure::CheckReceipt)
        }

        fn submit_admitted(
            &mut self,
            mode: DispatchMode,
            params: &Value,
            operation_id: String,
            mut session: WindowsDebugSession,
            creation: String,
        ) -> Result<Value, RuntimeError> {
            let mut receipt = json!({
                "operation_id": operation_id,
                "pid": self.pid,
                "process_creation_time": creation,
                "phase": "preparing",
                "active": true,
                "released": false,
                "redirect_count": 0,
                "breakpoint_count": -1,
                "business_outcome": "pending",
                "remote_execution": "not_started",
                "allocation_state": "not_allocated",
                "debugger_state": "not_attached",
                "thread_cleanup": {},
                "executor": "windows-native",
                "mode": mode.receipt_mode(),
                "source_save_path": params.get("source_save_path").cloned().unwrap_or(Value::Null),
                "candidate_id": params.get("candidate_id").cloned().unwrap_or(Value::Null),
                "parent_operation_id": params.get("parent_operation_id").cloned().unwrap_or(Value::Null),
                "expected_record_hex": params.get("expected_record_hex").cloned().unwrap_or(Value::Null),
                "serial": params.get("serial").cloned().unwrap_or(Value::Null),
                "slot": params.get("slot").cloned().unwrap_or(Value::Null),
            });
            self.store.save(&receipt)?;
            let outcome = run_dispatch(
                &mut session,
                &self.store,
                &self.layout,
                DispatchWindow::PRODUCT,
                mode,
                params,
                &mut receipt,
            );
            match outcome {
                Ok(()) => {
                    // The shim always leaves a settled receipt behind.
                    let stored = self.store.read(receipt_operation_id(&receipt)?)?;
                    if settled(&stored) {
                        self.retained = None;
                        self.retained_session = None;
                        return Ok(stored);
                    }
                    self.retained = receipt.get("allocation").and_then(Value::as_u64);
                    self.retained_session = Some(session);
                    Err(dispatch_error(
                        "Native dispatch cleanup is unresolved; owner retained, do not retry",
                    ))
                }
                Err(error) => {
                    let stored = self.store.read(&operation_id)?;
                    if settled(&stored) {
                        self.retained_session = None;
                        return Err(error);
                    }
                    self.retained = stored.get("allocation").and_then(Value::as_u64);
                    self.retained_session = Some(session);
                    Err(error)
                }
            }
        }
    }

    impl LiveAddTransport for NativeDebugTransport {
        fn pid(&self) -> u32 {
            self.pid
        }

        fn profile_id(&self) -> &'static str {
            self.layout.profile_id
        }

        fn module_base(&mut self) -> Result<u64, RuntimeError> {
            let mut session = self.open()?;
            session.module_base()
        }

        fn creation_time(&mut self) -> Result<String, RuntimeError> {
            let mut session = self.open()?;
            session.creation_time()
        }

        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let mut session = self.open()?;
            session.read(address, size)
        }

        fn ping(&mut self) -> Result<Value, RuntimeError> {
            let unresolved_owner = self.unresolved_target_owner()?;
            Ok(json!({
                "pid": self.pid,
                "profile_id": self.layout.profile_id,
                "busy": self.retained.is_some()
                    || self.retained_session.is_some()
                    || unresolved_owner.is_some(),
                // The authoritative operation the target is still owned by, when
                // the durable record proves one. A caller refuses admission and
                // names this exact operation instead of a generic busy fact.
                "unresolved_operation_id": unresolved_owner,
            }))
        }

        /// The exact attached executable, hashed from the image path the target
        /// itself reports. Read-only file access: no target memory is read and
        /// no debugger is opened, so a candidate binding can refuse before any
        /// read or dispatch.
        fn executable_sha256(&mut self) -> Result<Option<String>, RuntimeError> {
            let executable = crate::platform::query_image_path(self.pid)?;
            Ok(Some(sha256_hex(&read_bytes(Path::new(&executable))?)))
        }

        fn dispatch(&mut self, mode: DispatchMode, params: &Value) -> Result<Value, RuntimeError> {
            self.dispatch_with_evidence(mode, params)
                .map_err(|failure| match failure {
                    DispatchFailure::NotSubmitted(error) | DispatchFailure::CheckReceipt(error) => {
                        error
                    }
                })
        }

        fn status(&mut self, operation_id: &str) -> Result<Value, RuntimeError> {
            if !self.store.exists(operation_id) {
                return Err(dispatch_error("Unknown native operation"));
            }
            let receipt = self.store.read(operation_id)?;
            // One authoritative reading: a classified historical receipt answers
            // with its own distinct terminal state, never the raw unsettled one.
            Ok(self.store.authoritative_state(&receipt)?.unwrap_or(receipt))
        }

        fn release(&mut self, operation_id: &str) -> Result<Value, RuntimeError> {
            let mut value = self.store.read(operation_id)?;
            if let Some(terminal) = self.store.authoritative_state(&value)? {
                // A settled native receipt, or the explicit historical
                // classification: both are already terminal, and neither is
                // re-observed or rewritten here.
                return Ok(terminal);
            }
            // Verification only: one read view decides the outcome, and the
            // receipt is rewritten in place. Nothing is dispatched.
            let mut session = match self.retained_session.take() {
                Some(session) => session,
                None => self.open()?,
            };
            let verified = Self::verify_outcome(self.layout, &mut value, &mut session);
            if !settled(&value) {
                self.retained_session = Some(session);
            }
            if verified? {
                self.store.save(&value)?;
                return Ok(value);
            }
            let phase = value
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            Err(dispatch_error(format!(
                "Previous executor ownership is unresolved for {}; never replay this operation",
                phase
            )))
        }

        fn operation_known(&mut self, operation_id: &str) -> bool {
            self.store.exists(operation_id)
        }

        /// Every durable preview receipt this parent owns, listed from the
        /// receipt directory. Verification only: nothing is dispatched.
        fn preview_receipts(
            &mut self,
            parent_operation_id: &str,
        ) -> Result<Vec<Value>, RuntimeError> {
            Ok(self
                .store
                .all()?
                .into_iter()
                .filter(|receipt| {
                    receipt.get("mode").and_then(Value::as_str) == Some("preview")
                        && receipt.get("parent_operation_id").and_then(Value::as_str)
                            == Some(parent_operation_id)
                })
                .collect())
        }

        /// The two owners this binding can still hold: the allocation an
        /// unresolved redirect retained, and the exact debugger/process session
        /// retained for unresolved cleanup. The durable half of the same fact is
        /// `ReceiptStore::unresolved_owner_of`, which admission already consults.
        fn owner_retained(&mut self) -> bool {
            self.retained.is_some() || self.retained_session.is_some()
        }

        /// Only what lives in this process fences shutdown. A durable unresolved
        /// receipt survives a restart unchanged and stays recoverable, so keeping
        /// the app open for it protects nothing.
        fn safe_to_shutdown(&mut self) -> bool {
            self.retained.is_none() && self.retained_session.is_none()
        }
    }

    fn receipt_operation_id(receipt: &Value) -> Result<&str, RuntimeError> {
        receipt
            .get("operation_id")
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Native receipt has no operation identity"))
    }

    /// Adopt the precise event handle before installing the two owned slots.
    pub(in crate::mutation) fn enroll<S: RuntimeOwnerSession>(
        session: &mut S,
        event: &DebugEvent,
        entry: u64,
        target: u64,
    ) -> Result<bool, RuntimeError> {
        let Some(handle) = event.thread_handle else {
            return Ok(false);
        };
        session.adopt_thread(event.tid, handle)?;
        session.arm_thread(event.tid, entry, target)?;
        Ok(true)
    }

    /// The shipped `_run` loop, in the synchronous shape this crate publishes:
    /// one dispatch, one durable receipt, no replay. It returns `Ok(())` when
    /// the receipt is settled either way and `Err` when ownership is retained.
    fn run_dispatch<S: RuntimeOwnerSession>(
        session: &mut S,
        store: &ReceiptStore,
        layout: &LiveAddLayout,
        window: DispatchWindow,
        mode: DispatchMode,
        params: &Value,
        receipt: &mut Value,
    ) -> Result<(), RuntimeError> {
        use crate::mutation::native_abi::{
            EquipmentAbi, PC_V30001_LIVE_ADD, PC_V30002_LIVE_ADD, PC_V30101_LIVE_ADD,
        };
        let equipment_abi = EquipmentAbi::for_layout(layout);
        let equipment = equipment_abi.is_some();
        let pc3_build = if *layout == PC_V30001_LIVE_ADD {
            Some(crate::pc30001::Pc3Build::V30001)
        } else if *layout == PC_V30002_LIVE_ADD {
            Some(crate::pc30001::Pc3Build::V30002)
        } else if *layout == PC_V30101_LIVE_ADD {
            Some(crate::pc30001::Pc3Build::V30101)
        } else {
            equipment_abi.and_then(EquipmentAbi::pc3_build)
        };
        let pc30001 = pc3_build.is_some();
        let mut allocation: Option<u64> = None;
        let mut allocated_once = false;
        let mut redirected = false;
        let mut acknowledged = false;
        let mut failure: Option<RuntimeError> = None;
        // The preview review result, known only after the acknowledgement.
        let mut preview_review: Option<&'static str> = None;
        // The reviewed builder bytes' digest, proved equal to the target's before
        // the redirect and recorded with the intent.
        let mut preview_builder_code_sha256: Option<String> = None;
        let started = std::time::Instant::now();
        let mut diagnostics = DispatchDiagnostics::default();

        let outcome: Result<(), RuntimeError> = (|| {
            let base = session.module_base()?;
            let entry = base + layout.dispatch_rva;
            let target = entry + 7;
            let original = layout.dispatch_signature.to_vec();
            if session.read(entry, original.len())? != original {
                return Err(dispatch_error(format!(
                    "Native precondition changed at {entry:#x}"
                )));
            }
            let manager = read_session_u64(session, base + layout.manager_pointer_rva)?;
            let data = read_session_u64(session, manager)?;
            if manager == 0 || data == 0 {
                return Err(dispatch_error("Inventory owner is not loaded"));
            }
            if pc30001
                && (read_session_u64(
                    session,
                    data + layout.container_offset + layout.capacity_offset,
                )? != u64::from(layout.capacity)
                    || session.read(
                        base + layout.insertion_rva + crate::pc30001::FIFTH_ARGUMENT_SITE,
                        6,
                    )? != crate::pc30001::FIFTH_ARGUMENT_COMPARE)
            {
                return Err(dispatch_error("PC 3.00.01 insertion ABI changed"));
            }
            let container = data + layout.container_offset;
            let mut expected_record = None;
            let descriptor = if mode == DispatchMode::Noop {
                None
            } else {
                let descriptor = hex_decode(
                    params
                        .get("descriptor_hex")
                        .and_then(Value::as_str)
                        .ok_or_else(|| rejected("Incomplete assembly input"))?,
                )?;
                let expected = params
                    .get("expected_record_hex")
                    .and_then(Value::as_str)
                    .map(hex_decode)
                    .transpose()?;
                if descriptor.len() != layout.descriptor_size
                    || expected
                        .as_ref()
                        .is_some_and(|raw| raw.len() != layout.record_size)
                    || (expected.is_none()
                        && !(equipment
                            && mode == DispatchMode::Preview
                            && params
                                .get("native_equipment_seed")
                                .and_then(Value::as_u64)
                                .is_some()))
                {
                    return Err(rejected("Incomplete assembly input"));
                }
                expected_record = expected;
                Some(descriptor)
            };
            if mode == DispatchMode::Insert {
                if params.get("manager").and_then(Value::as_u64) != Some(manager)
                    || params.get("data").and_then(Value::as_u64) != Some(data)
                    || params.get("function_address").and_then(Value::as_u64)
                        != Some(base + layout.insertion_rva)
                {
                    return Err(rejected("Insertion targets changed"));
                }
                let slot = params
                    .get("slot")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::MAX);
                if slot >= u64::from(layout.capacity) {
                    return Err(rejected("Invalid destination slot"));
                }
                let builder = hex_decode(
                    params
                        .get("builder_code_hex")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )?;
                if session.read(base + layout.builder_rva, builder.len())? != builder {
                    return Err(dispatch_error(format!(
                        "Native precondition changed at {:#x}",
                        base + layout.builder_rva
                    )));
                }
                let insertion = hex_decode(
                    params
                        .get("insertion_code_hex")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )?;
                if session.read(base + layout.insertion_rva, insertion.len())? != insertion {
                    return Err(dispatch_error(format!(
                        "Native precondition changed at {:#x}",
                        base + layout.insertion_rva
                    )));
                }
                let container_bytes = hex_decode(
                    params
                        .get("container_hex")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )?;
                if session.read(container, container_bytes.len())? != container_bytes {
                    return Err(dispatch_error(format!(
                        "Native precondition changed at {container:#x}"
                    )));
                }
            }
            if mode == DispatchMode::Preview {
                // The preview contract is the non-allocating envelope. The
                // descriptor must select it and the target builder bytes must be
                // the reviewed ones before anything is redirected: a preview
                // that could allocate a serial is not this contract.
                let descriptor = descriptor
                    .as_ref()
                    .ok_or_else(|| rejected("Incomplete assembly input"))?;
                if descriptor[if equipment {
                    0x13
                } else {
                    PREVIEW_NO_ALLOCATE_DESCRIPTOR_OFFSET
                }] != 1
                {
                    return Err(rejected(
                        "Preview requires the non-allocating descriptor envelope",
                    ));
                }
                let builder = hex_decode(
                    params
                        .get("builder_code_hex")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )?;
                if builder.is_empty()
                    || session.read(base + layout.builder_rva, builder.len())? != builder
                {
                    return Err(dispatch_error(format!(
                        "Native precondition changed at {:#x}",
                        base + layout.builder_rva
                    )));
                }
                preview_builder_code_sha256 = Some(sha256_hex(&builder));
            }
            let address = session.allocate(if equipment || pc30001 {
                4096
            } else {
                REMOTE_CODE_SIZE as usize
            })?;
            allocation = Some(address);
            allocated_once = true;
            let leaf = if mode == DispatchMode::Noop {
                None
            } else {
                Some(base + layout.builder_rva)
            };
            let insertion_args = if mode == DispatchMode::Insert {
                Some(InsertionArgs {
                    serial: params.get("serial").and_then(Value::as_u64).unwrap_or(0),
                    data,
                    manager,
                    function_address: base + layout.insertion_rva,
                    serial_counter_offset: layout.serial_counter_offset,
                })
            } else {
                None
            };
            let preserve_rarity5 = !equipment
                && expected_record
                    .as_ref()
                    .map(|expected| expected.get(0x30..0x32) == Some(&[0x05, 0x05][..]))
                    .unwrap_or(false);
            let prefix = if let Some(abi) = equipment_abi {
                params
                    .get("native_equipment_seed")
                    .and_then(Value::as_u64)
                    .map(|seed| {
                        let raw = descriptor.as_deref().unwrap_or_default();
                        crate::mutation::native_abi::equipment_generation_prefix_for(
                            abi,
                            address,
                            base,
                            u16::from_le_bytes([raw[0], raw[1]]),
                            raw[12],
                            seed as u16,
                        )
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let skill_override = if equipment && mode == DispatchMode::Insert {
                crate::mutation::equipment_add::requested_enhanced_skill(params)?
            } else {
                None
            };
            let code = crate::mutation::native_abi::build_dispatch_code_with_prefix(
                address,
                target,
                &original,
                leaf,
                address + DISPATCH_SOURCE_OFFSET,
                if mode == DispatchMode::Noop {
                    None
                } else {
                    Some(address + DISPATCH_DESCRIPTOR_OFFSET)
                },
                insertion_args,
                preserve_rarity5,
                &prefix,
                if equipment && mode == DispatchMode::Insert {
                    Some((address + 0xC00, skill_override))
                } else {
                    None
                },
            )?;
            session.write(address, &vec![0u8; 4096])?;
            session.write(address, &code)?;
            if equipment && mode == DispatchMode::Insert {
                session.write(
                    address + 0xC00,
                    expected_record
                        .as_deref()
                        .ok_or_else(|| rejected("Missing reviewed equipment record"))?,
                )?;
            }
            if let Some(descriptor) = &descriptor {
                session.write(address + DISPATCH_DESCRIPTOR_OFFSET, descriptor)?;
                for canary in if equipment {
                    [0x5F0, 0x6F0, 0x7F0, 0x8F0]
                } else {
                    DISPATCH_CANARIES
                } {
                    session.write(address + canary, &[0xA5u8; 16])?;
                }
                session.write(address + DISPATCH_SLOT_OFFSET, &[0xFFu8; 4])?;
            }
            if session.read(address, code.len())? != code {
                return Err(dispatch_error("Native allocation did not accept the shim"));
            }
            session.flush_instruction_cache(address, code.len())?;
            session.attach()?;
            let planned_creation = params
                .get("process_creation_time")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if session.creation_time()? != planned_creation {
                return Err(dispatch_error(
                    "PROCESS_INSTANCE_CHANGED: game changed during debugger attach",
                ));
            }
            let mut armed = false;
            let mut chosen = None;
            let mut budget = EventBudget::default();
            while chosen.is_none() {
                let next = budget.next(window, started.elapsed(), redirected);
                diagnostics.rounds = budget.rounds;
                let rounds = match next {
                    Ok(rounds) => rounds,
                    Err((reason, error)) => {
                        diagnostics.stop_reason = reason;
                        failure = Some(error);
                        break;
                    }
                };
                let Some(event) = session.wait(100)? else {
                    diagnostics.wait_timeouts += 1;
                    if rounds > 20 && !redirected {
                        // Nudge the mission thread once the idle window is late.
                        session.debug_break()?;
                    }
                    continue;
                };
                if event.is_exit_process() {
                    diagnostics.exit_process += 1;
                    diagnostics.stop_reason = STOP_EXIT_PROCESS;
                    allocation = None;
                    session.resume(&event, true)?;
                    return Err(dispatch_error("Game exited during native dispatch"));
                }
                if event.is_create_thread() || event.is_create_process() {
                    if event.is_create_process() {
                        diagnostics.create_process += 1;
                    } else {
                        diagnostics.create_thread += 1;
                    }
                    if enroll(session, &event, entry, target)? {
                        diagnostics.threads_armed += 1;
                    }
                    session.resume(&event, true)?;
                    continue;
                }
                if event.is_load_dll() {
                    diagnostics.load_dll += 1;
                    session.resume(&event, true)?;
                    continue;
                }
                if event.is_exit_thread() {
                    diagnostics.exit_thread += 1;
                    session.resume(&event, true)?;
                    continue;
                }
                if !event.is_exception() {
                    diagnostics.other_events += 1;
                    session.resume(&event, true)?;
                    continue;
                }
                let code = event.exception_code.unwrap_or_default();
                if code == EXCEPTION_BREAKPOINT {
                    if session.is_owned_breakpoint(&event) {
                        diagnostics.breakpoint_exceptions += 1;
                        session.resume(&event, true)?;
                        if !armed {
                            armed = true;
                            if let Some(object) = receipt.as_object_mut() {
                                object.insert("phase".to_string(), json!("armed"));
                            }
                            store.save(receipt)?;
                        }
                    } else {
                        diagnostics.other_exceptions += 1;
                        session.resume(&event, false)?;
                    }
                    continue;
                }
                if code != EXCEPTION_SINGLE_STEP {
                    diagnostics.other_exceptions += 1;
                    session.resume(&event, false)?;
                    continue;
                }
                diagnostics.single_steps += 1;
                let mut context = session.context(event.tid)?;
                if context.rip == entry && context.dr6 & 1 != 0 {
                    diagnostics.entry_hits += 1;
                    context.dr6 &= !1;
                    context.eflags |= 0x10000;
                    if !redirected {
                        if equipment || pc30001 {
                            let scheduler =
                                read_session_u64(session, base + layout.scheduler_pointer_rva)?;
                            let caller = read_session_u64(session, context.rsp)?;
                            // RCX is the dispatch's own pickup object; its queue
                            // is the one that must be empty. The scheduler is a
                            // separate global whose phase flags are checked here
                            // (as the 2026-09-26 live insertion and the legacy
                            // transport do).
                            let idle = scheduler != 0
                                && context.rcx != 0
                                && pc3_build.is_none_or(|build| {
                                    read_session_u64(session, base + build.dispatch_owner())
                                        .is_ok_and(|owner| owner == context.rcx)
                                })
                                && caller == base + layout.dispatch_return_rva
                                && read_session_u32(
                                    session,
                                    scheduler + layout.scheduler_pending_offset,
                                )? == 0
                                && session.read(scheduler + layout.scheduler_ready_offset, 1)?
                                    == [1]
                                && read_session_u64(
                                    session,
                                    context.rcx + layout.queue_begin_offset,
                                )? == read_session_u64(
                                    session,
                                    context.rcx + layout.queue_end_offset,
                                )?;
                            if !idle {
                                session.set_context(event.tid, &context)?;
                                session.resume(&event, true)?;
                                continue;
                            }
                            if let Some(abi) = equipment_abi {
                                let (global, vtable) = abi.player();
                                let player = read_session_u64(session, base + global)?;
                                if player == 0
                                    || read_session_u64(session, player)? != base + vtable
                                    || (abi == EquipmentAbi::Pc202
                                        && player + crate::character::EQUIPMENT_OFFSET != container)
                                {
                                    return Err(dispatch_error(
                                        "Equipment player ownership changed",
                                    ));
                                }
                                if let Some(build) = abi.pc3_build() {
                                    let pointer =
                                        read_session_u64(session, base + build.equipment_mode())?;
                                    let current = if pointer == 0 {
                                        0
                                    } else {
                                        read_session_u32(session, pointer + 0x30)?
                                    };
                                    if params["held_mode"] != current {
                                        return Err(dispatch_error("Equipment mode changed"));
                                    }
                                }
                            }
                        }
                        // The accepted idle window: recheck every owner before
                        // the claim becomes durable.
                        let manager_now =
                            read_session_u64(session, base + layout.manager_pointer_rva)?;
                        let data_now = read_session_u64(session, manager_now)?;
                        if manager_now != manager || data_now != data {
                            diagnostics.entry_ownership_rejects += 1;
                            if manager_now != manager {
                                diagnostics.entry_ownership_reject_manager += 1;
                            }
                            if data_now != data {
                                diagnostics.entry_ownership_reject_data += 1;
                            }
                            context.rip = entry;
                            session.set_context(event.tid, &context)?;
                            session.resume(&event, true)?;
                            continue;
                        }
                        if mode == DispatchMode::Insert {
                            let serial =
                                read_session_u64(session, data + layout.serial_counter_offset)?;
                            let scheduler =
                                read_session_u64(session, base + layout.scheduler_pointer_rva)?;
                            let serial_matches = params
                                .get("serial")
                                .and_then(Value::as_u64)
                                .map(|planned| planned == serial)
                                .unwrap_or(true);
                            let scheduler_matches = params
                                .get("scheduler_owner")
                                .and_then(Value::as_u64)
                                .map(|planned| planned == scheduler)
                                .unwrap_or(true);
                            if !serial_matches || !scheduler_matches {
                                diagnostics.stop_reason = STOP_OWNERSHIP_FAILURE;
                                failure =
                                    Some(dispatch_error("Serial or scheduler ownership changed"));
                                break;
                            }
                        }
                        diagnostics.entry_hits_accepted += 1;
                        if equipment && mode != DispatchMode::Noop {
                            if params
                                .get("acquisition_order")
                                .and_then(Value::as_u64)
                                .is_some_and(|planned| {
                                    read_session_u32(session, data).map(u64::from).ok()
                                        != Some(planned)
                                })
                            {
                                failure =
                                    Some(dispatch_error("Equipment acquisition counter changed"));
                                break;
                            }
                            let planned =
                                hex_decode(params["container_hex"].as_str().unwrap_or_default())?;
                            if !planned.is_empty()
                                && session.read(container, planned.len())? != planned
                            {
                                failure = Some(dispatch_error("Equipment changed before dispatch"));
                                break;
                            }
                            for (rva, key) in [
                                (layout.builder_rva, "builder_code_hex"),
                                (layout.insertion_rva, "insertion_code_hex"),
                            ] {
                                let planned = hex_decode(params[key].as_str().unwrap_or_default())?;
                                if !planned.is_empty()
                                    && session.read(base + rva, planned.len())? != planned
                                {
                                    return Err(dispatch_error(
                                        "Equipment code changed before dispatch",
                                    ));
                                }
                            }
                            if let Some(chain) =
                                params.get("native_chain").and_then(Value::as_array)
                            {
                                for site in chain {
                                    let rva = site["rva"]
                                        .as_u64()
                                        .ok_or_else(|| rejected("Missing native chain site"))?;
                                    let code =
                                        hex_decode(site["code_hex"].as_str().unwrap_or_default())?;
                                    if code.is_empty()
                                        || session.read(base + rva, code.len())? != code
                                    {
                                        return Err(dispatch_error(
                                            "Equipment native chain changed before dispatch",
                                        ));
                                    }
                                }
                            }
                        }
                        if mode != DispatchMode::Noop && equipment {
                            let baseline =
                                equipment_fingerprint(session, layout, base, manager, data)?;
                            receipt["equipment_preview_before"] = baseline;
                        }
                        if mode == DispatchMode::Preview && !equipment {
                            // The accepted idle window is the only owner that can
                            // see the true container: capture and persist the
                            // baseline here, before the redirect makes the run
                            // irreversible, and never after it.
                            let fingerprint = capture_preview_fingerprint(
                                session,
                                layout,
                                base,
                                manager,
                                data,
                                &planned_creation,
                                PREVIEW_PHASE_BEFORE,
                            )?;
                            let target_builder = session
                                .read(base + layout.builder_rva, layout.builder_size as usize)?;
                            let reviewed = preview_builder_code_sha256.clone().unwrap_or_default();
                            if let Some(object) = receipt.as_object_mut() {
                                object.insert(
                                    "preview_intent".to_string(),
                                    preview_intent(params, layout, &reviewed),
                                );
                                object.insert(
                                    "preview_target".to_string(),
                                    json!({
                                        "module_base": base,
                                        "builder_code_sha256": sha256_hex(&target_builder),
                                    }),
                                );
                                object.insert("preview_before".to_string(), fingerprint);
                            }
                        }
                        if let Some(object) = receipt.as_object_mut() {
                            object.insert("phase".to_string(), json!("redirected"));
                            object.insert("redirect_count".to_string(), json!(1));
                            object.insert("before".to_string(), json!(context.registers()));
                            object.insert("thread_id".to_string(), json!(event.tid));
                            object.insert("allocation".to_string(), json!(address));
                        }
                        store.save(receipt)?;
                        if mode == DispatchMode::Preview && !equipment {
                            // Confirm the baseline is durable and readable before
                            // the redirect makes the run irreversible.
                            let stored = store.read(receipt_operation_id(receipt)?)?;
                            let digest = |value: &Value| {
                                value
                                    .get("preview_before")
                                    .and_then(|entry| entry.get("canonical_index_digest"))
                                    .cloned()
                            };
                            if digest(&stored) != digest(receipt) {
                                return Err(dispatch_error(
                                    "Preview baseline did not persist before the redirect",
                                ));
                            }
                        }
                        redirected = true;
                        context.rip = address;
                    }
                    session.set_context(event.tid, &context)?;
                    session.resume(&event, true)?;
                    continue;
                }
                if context.rip == target && context.dr6 & 2 != 0 && !redirected {
                    // The game reached the target by its own path, e.g. after an
                    // entry hit outside the idle window was let through. It
                    // never ran the stub, so it acknowledges nothing.
                    diagnostics.foreign_target_hits += 1;
                    context.dr6 &= !2;
                    context.eflags |= 0x10000;
                    session.set_context(event.tid, &context)?;
                    session.resume(&event, true)?;
                    continue;
                }
                if context.rip == target && context.dr6 & 2 != 0 {
                    diagnostics.acknowledgement_hits += 1;
                    diagnostics.stop_reason = STOP_ACCEPTED;
                    context.dr6 &= !2;
                    context.eflags |= 0x10000;
                    let status = read_session_u32(session, address + DISPATCH_STATUS_OFFSET)?;
                    let source =
                        session.read(address + DISPATCH_SOURCE_OFFSET, layout.record_size)?;
                    let builder_result = if equipment {
                        read_session_u64(session, address + BUILDER_RESULT_OFFSET).ok()
                    } else {
                        None
                    };
                    if let Some(object) = receipt.as_object_mut() {
                        object.insert("after".to_string(), json!(context.registers()));
                        object.insert("source_hex".to_string(), json!(hex(&source)));
                        object.insert("status".to_string(), json!(status));
                        if let Some(pointer) = builder_result {
                            object.insert("builder_result".to_string(), json!(pointer));
                        }
                    }
                    let mut record_review: Option<&'static str> = None;
                    if let Some(expected) = &expected_record {
                        let planned_serial = params
                            .get("serial")
                            .and_then(Value::as_u64)
                            .unwrap_or(u64::MAX);
                        let wanted = if mode == DispatchMode::Insert {
                            planned_serial
                        } else {
                            u64::MAX
                        };
                        let actual_serial =
                            u64::from_le_bytes(source[0x28..0x30].try_into().unwrap_or_default());
                        let differs = if equipment && mode == DispatchMode::Insert {
                            !crate::mutation::equipment_add::equipment_matches(
                                &source,
                                expected,
                                skill_override,
                            )
                        } else {
                            let end = if equipment { layout.record_size } else { 0xE4 };
                            let header_end = if equipment { 0x28 } else { 0x24 };
                            source[..header_end] != expected[..header_end]
                                || source[0x30..end] != expected[0x30..end]
                        } || actual_serial != wanted;
                        record_review = Some(if differs { "mismatch" } else { "matched" });
                        if differs {
                            failure = Some(dispatch_error(
                                "Native builder output differs from reviewed record",
                            ));
                        }
                    }
                    if equipment {
                        let mut canaries = true;
                        for offset in [0x5F0, 0x6F0, 0x7F0, 0x8F0] {
                            canaries &= session.read(address + offset, 16)? == [0xA5; 16];
                        }
                        receipt["equipment_canaries_intact"] = json!(canaries);
                        if !canaries {
                            failure =
                                Some(dispatch_error("Equipment builder overran its owned record"));
                        }
                        receipt["equipment_preview_after"] =
                            equipment_fingerprint(session, layout, base, manager, data)?;
                    }
                    if mode == DispatchMode::Preview && equipment {
                        receipt["equipment_preview_after"] =
                            equipment_fingerprint(session, layout, base, manager, data)?;
                        receipt["descriptor_hex"] = json!(hex(&session
                            .read(address + DISPATCH_DESCRIPTOR_OFFSET, layout.descriptor_size)?));
                        if source[0x28..0x30] != [0xFF; 8]
                            || receipt["equipment_preview_before"]
                                != receipt["equipment_preview_after"]
                        {
                            failure = Some(dispatch_error(
                                "Equipment preview changed inventory or allocated a serial",
                            ));
                        }
                        preview_review = record_review;
                    }
                    if mode == DispatchMode::Preview && !equipment {
                        // The authoritative after read is taken on the
                        // acknowledgement path itself, for every preview, so a
                        // rejection is decided from the real post-run container
                        // and never from a caller-supplied field.
                        let fingerprint = capture_preview_fingerprint(
                            session,
                            layout,
                            base,
                            manager,
                            data,
                            &planned_creation,
                            PREVIEW_PHASE_AFTER,
                        )?;
                        let review = record_review.unwrap_or("not_observed");
                        preview_review = Some(review);
                        if let Some(object) = receipt.as_object_mut() {
                            object.insert("preview_after".to_string(), fingerprint);
                            object.insert(
                                "preview_review".to_string(),
                                json!({
                                    "outcome": review,
                                    "source_serial_sentinel": source[0x28..0x30] == [0xFFu8; 8],
                                    "status": status,
                                }),
                            );
                        }
                    }
                    if mode == DispatchMode::Insert {
                        let slot = read_session_u32(session, address + DISPATCH_SLOT_OFFSET)?;
                        let remainder = session
                            .read(address + DISPATCH_REMAINDER_OFFSET, layout.record_size)?;
                        let destination =
                            if (equipment || pc30001) && (status != 3 || slot >= layout.capacity) {
                                Vec::new()
                            } else {
                                session.read(
                                    container + u64::from(slot) * layout.record_size as u64,
                                    layout.record_size,
                                )?
                            };
                        if let Some(object) = receipt.as_object_mut() {
                            object.insert("slot".to_string(), json!(slot));
                            object.insert("remainder_hex".to_string(), json!(hex(&remainder)));
                            object.insert("destination_hex".to_string(), json!(hex(&destination)));
                        }
                    }
                    session.set_context(event.tid, &context)?;
                    acknowledged = true;
                    chosen = Some(event.tid);
                    session.resume(&event, true)?;
                    continue;
                }
                session.set_context(event.tid, &context)?;
                session.resume(&event, true)?;
            }
            Ok(())
        })();

        let mut cleanup_error: Option<RuntimeError> = None;
        if session.attached() {
            match cleanup_barrier(session, &mut diagnostics) {
                Ok(barrier) => match session.restore_threads() {
                    Ok(()) => {
                        if let Some(address) = allocation {
                            if !redirected || acknowledged {
                                if let Err(error) = session.free(address) {
                                    cleanup_error = Some(error);
                                } else {
                                    allocation = None;
                                }
                            }
                        }
                        match verify_post_resume_debug_registers(session, &mut diagnostics, barrier)
                        {
                            Ok((final_barrier, verification)) => {
                                diagnostics.post_restore_verify_passes = verification.passes;
                                diagnostics.dr_resurrections =
                                    verification.resurrected.len() as u64;
                                if let Err(error) = session.resume(&final_barrier, true) {
                                    cleanup_error.get_or_insert(error);
                                } else if let Err(error) = session.detach() {
                                    cleanup_error.get_or_insert(error);
                                }
                            }
                            Err(failure) => {
                                diagnostics.post_restore_verify_passes =
                                    failure.verification.passes;
                                diagnostics.dr_resurrections =
                                    failure.verification.resurrected.len() as u64;
                                cleanup_error.get_or_insert(failure.error);
                            }
                        }
                    }
                    Err(error) => {
                        // Keep the stopped barrier pending, the debugger owner
                        // alive and the allocation retained. Continuing here
                        // would run a thread whose original debug registers are
                        // only partially restored.
                        cleanup_error = Some(error);
                    }
                },
                Err(error) => cleanup_error = Some(error),
            }
        } else if let Some(address) = allocation {
            // No debug state was installed. A pre-attach failure may retire its
            // allocation immediately without inventing debugger cleanup.
            if !redirected {
                if let Err(error) = session.free(address) {
                    cleanup_error = Some(error);
                } else {
                    allocation = None;
                }
            }
        }

        // The first failure is the cause; the cleanup failure is what that cause
        // prevented. Both are recorded, so a receipt never hides a capture or read
        // error behind the generic cleanup wording.
        let primary_error = match (&outcome, &failure) {
            (Err(error), _) => Some(error.message()),
            (Ok(()), Some(error)) => Some(error.message()),
            (Ok(()), None) => None,
        };
        let cleanup_error_text = cleanup_error.as_ref().map(RuntimeError::message);
        let error_text = primary_error.clone().or_else(|| cleanup_error_text.clone());
        if diagnostics.stop_reason.is_empty() {
            // An error path that broke out of the loop without its own label.
            diagnostics.stop_reason = if outcome.is_err() {
                STOP_ERROR
            } else {
                STOP_ACCEPTED
            };
        }
        let elapsed = started.elapsed();
        let snapshot = session.runtime_owner_snapshot();
        let threads_clean = thread_cleanup_complete(&snapshot);
        let debugger_clean = matches!(snapshot.debugger_state, "detached" | "not_attached");
        let released = allocation.is_none() && threads_clean && debugger_clean;
        let remote_execution = if acknowledged {
            "quiescent"
        } else if redirected {
            "unknown"
        } else {
            "not_started"
        };
        let allocation_state = if allocation.is_some() {
            "retained"
        } else if allocated_once {
            "freed"
        } else {
            "not_allocated"
        };
        // Every fact a reader can re-derive goes into the receipt before the
        // settlement is decided from it, so a rejection is never claimed from a
        // field the settlement itself wrote.
        if let Some(object) = receipt.as_object_mut() {
            object.insert(
                "diagnostics".to_string(),
                diagnostics_json(&diagnostics, elapsed),
            );
            object.insert("error".to_string(), json!(error_text));
            object.insert(
                "cleanup_error".to_string(),
                json!(cleanup_error_text.clone()),
            );
            object.insert("active".to_string(), json!(false));
            object.insert("released".to_string(), json!(released));
            object.insert(
                "breakpoint_count".to_string(),
                json!(if threads_clean { 0 } else { -1 }),
            );
            object.insert("remote_execution".to_string(), json!(remote_execution));
            object.insert("allocation_state".to_string(), json!(allocation_state));
            object.insert("debugger_state".to_string(), json!(snapshot.debugger_state));
            object.insert("thread_cleanup".to_string(), thread_cleanup_json(&snapshot));
            object.insert(
                "allocation".to_string(),
                match allocation {
                    Some(address) => json!(address),
                    None => Value::Null,
                },
            );
        }

        // A preview mismatch is a formal rejection only with the complete proof:
        // the acknowledged dispatch's own return/register frame, the
        // non-allocating source sentinel, and two fingerprints that agree over
        // the same process, profile, inventory owner and layout. Anything
        // missing keeps the record an unknown.
        if mode == DispatchMode::Preview && !equipment && preview_review == Some("mismatch") {
            let return_and_register_verified = verify_dispatch_evidence(receipt).is_ok();
            let source_serial_sentinel = receipt
                .get("source_hex")
                .and_then(Value::as_str)
                .map(|text| {
                    hex_decode(text).is_ok_and(|raw| {
                        raw.len() == RECORD_SIZE
                            && raw[SERIAL_OFFSET..SERIAL_OFFSET + 8] == [0xFFu8; 8]
                    })
                })
                .unwrap_or(false);
            let inventory_fingerprints_agree = preview_fingerprints_agree(receipt);
            if let Some(object) = receipt.as_object_mut() {
                object.insert(
                    "preview_dispatch_proof".to_string(),
                    json!({
                        "return_and_register_verified": return_and_register_verified,
                        "source_serial_sentinel": source_serial_sentinel,
                        "inventory_fingerprints_agree": inventory_fingerprints_agree,
                    }),
                );
            }
        }
        let preview_rejected = if equipment {
            mode == DispatchMode::Preview
                && preview_review == Some("mismatch")
                && released
                && acknowledged
                && verify_dispatch_evidence(receipt).is_ok()
                && receipt["equipment_preview_before"].is_object()
                && receipt["equipment_preview_before"] == receipt["equipment_preview_after"]
                && receipt["equipment_canaries_intact"] == true
        } else {
            preview_rejection_decided(receipt)
        };
        let equipment_not_inserted = equipment
            && mode == DispatchMode::Insert
            && acknowledged
            && released
            && receipt["status"] == 1
            && verify_dispatch_evidence(receipt).is_ok()
            && receipt["equipment_canaries_intact"] == true
            && receipt["equipment_preview_before"]["container_sha256"].is_string()
            && receipt["equipment_preview_before"]["container_sha256"]
                == receipt["equipment_preview_after"]["container_sha256"];
        if equipment {
            receipt["equipment_guard_rejected_before_insertion"] = json!(equipment_not_inserted);
        }
        let business_outcome = if equipment_not_inserted {
            "rejected"
        } else if preview_rejected {
            // The dispatch and its cleanup are terminal and the container is
            // provably unchanged: the failure is the reviewed output, not the
            // dispatch, so the business result is the rejection it is.
            "rejected"
        } else if acknowledged && outcome.is_ok() && failure.is_none() {
            if mode == DispatchMode::Insert {
                "committed"
            } else {
                "completed"
            }
        } else if !redirected {
            "rejected"
        } else {
            "unknown"
        };
        let phase = if preview_rejected {
            PREVIEW_PHASE_REJECTED_AFTER
        } else if released && matches!(business_outcome, "committed" | "completed") {
            "completed"
        } else if released && business_outcome == "rejected" {
            "rejected"
        } else {
            "uncertain"
        };
        if let Some(object) = receipt.as_object_mut() {
            object.insert("phase".to_string(), json!(phase));
            object.insert("business_outcome".to_string(), json!(business_outcome));
            if preview_rejected {
                object.insert("settlement".to_string(), json!(PREVIEW_SETTLEMENT_REJECTED));
            }
        }
        store.save(receipt)?;
        if !released {
            // The retained owner is the fact; the cause and the cleanup failure
            // are both named, so the caller never has to guess which one it was.
            let mut detail = String::from(
                "Native dispatch cleanup is unresolved; retain ownership and do not retry",
            );
            if let Some(primary) = primary_error.as_deref() {
                detail.push_str(&format!("; primary error: {primary}"));
            }
            if let Some(cleanup) = cleanup_error_text.as_deref() {
                detail.push_str(&format!("; cleanup error: {cleanup}"));
            }
            return Err(dispatch_error(detail));
        }
        match (outcome, failure) {
            (Err(error), _) => Err(error),
            (Ok(()), Some(error)) => Err(error),
            (Ok(()), None) => Ok(()),
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
    mod dispatch_window_tests {
        use super::*;
        use crate::mutation::live_fakes::{
            ByteMemory, FIXTURE_BASE, FIXTURE_CREATION, FIXTURE_PID,
        };
        use crate::mutation::native_abi::PC_V202_LIVE_ADD_CANDIDATE;
        use crate::mutation::native_fakes::{FakeDebugSession, RuntimeOwnerFaults};
        use crate::mutation::win_session::{
            DebugEvent, OwnerThreadSnapshot, ThreadContext, EXCEPTION_SINGLE_STEP,
        };
        use std::path::PathBuf;
        use std::time::Duration;

        /// What the scripted debug stream delivers before the loop starts.
        #[derive(Debug, Clone, Copy)]
        enum Script {
            None,
            EntryOnly,
            BurstThenEntryThenAck(u32),
            ForeignThenEntryThenAck,
            RejectedEntryThenTarget,
        }

        fn scratch(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!(
                "nioh3-dispatch-window-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("scratch dir");
            dir
        }

        /// One synthetic image. `drift` makes the shim allocation land on the
        /// manager slot, so the ownership recheck reads a data pointer the shim
        /// write already changed.
        fn fake_session(drift: bool) -> FakeDebugSession {
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let base = FIXTURE_BASE;
            let mut memory = ByteMemory::default();
            memory.write(base + layout.dispatch_rva, &layout.dispatch_signature);
            let allocate = base + 0x1_0000_0000;
            let (manager, data) = if drift {
                (allocate, base + 0x3_0000)
            } else {
                (base + 0x1_0000, base + 0x2_0000)
            };
            memory.write(base + layout.manager_pointer_rva, &manager.to_le_bytes());
            memory.write(manager, &data.to_le_bytes());
            FakeDebugSession::from_parts(FIXTURE_PID, memory, base, FIXTURE_CREATION)
        }

        fn thread_event(index: u32) -> DebugEvent {
            DebugEvent {
                code: 2,
                tid: if index < 2 { index + 1 } else { 1_000 + index },
                thread_handle: Some(0x1000 + u64::from(index)),
                ..DebugEvent::default()
            }
        }

        fn step_event(tid: u32) -> DebugEvent {
            DebugEvent {
                code: 1,
                tid,
                exception_code: Some(EXCEPTION_SINGLE_STEP),
                ..DebugEvent::default()
            }
        }

        fn run(
            name: &str,
            window: DispatchWindow,
            script: Script,
            drift: bool,
        ) -> (Result<(), RuntimeError>, Value) {
            let (outcome, receipt, _) =
                run_with_faults(name, window, script, drift, RuntimeOwnerFaults::default());
            (outcome, receipt)
        }

        fn run_with_faults(
            name: &str,
            window: DispatchWindow,
            script: Script,
            drift: bool,
            faults: RuntimeOwnerFaults,
        ) -> (Result<(), RuntimeError>, Value, FakeDebugSession) {
            let directory = scratch(name);
            let store = ReceiptStore::new(&directory).expect("receipt store");
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let target = entry + 7;
            let mut session = fake_session(drift);
            session.owner.faults = faults;
            match script {
                Script::None => {}
                Script::EntryOnly => {
                    session.events.push_back(thread_event(0));
                    session.events.push_back(step_event(1));
                }
                Script::BurstThenEntryThenAck(count) => {
                    for index in 0..count {
                        session.events.push_back(thread_event(index));
                    }
                    session.events.push_back(step_event(1));
                    session.events.push_back(step_event(2));
                }
                Script::RejectedEntryThenTarget => {
                    session.events.push_back(thread_event(0));
                    session.events.push_back(thread_event(1));
                    session.events.push_back(step_event(1));
                    session.events.push_back(step_event(2));
                }
                Script::ForeignThenEntryThenAck => {
                    session.events.push_back(thread_event(0));
                    session.events.push_back(thread_event(1));
                    session.events.push_back(DebugEvent {
                        code: 1,
                        tid: 1,
                        exception_code: Some(0x4242_4242),
                        ..DebugEvent::default()
                    });
                    session.events.push_back(step_event(1));
                    session.events.push_back(step_event(2));
                }
            }
            session.contexts.insert(
                1,
                ThreadContext {
                    rip: entry,
                    dr6: 1,
                    ..ThreadContext::default()
                },
            );
            session.contexts.insert(
                2,
                ThreadContext {
                    rip: target,
                    dr6: 2,
                    ..ThreadContext::default()
                },
            );
            let params = json!({
                "operation_id": "test-dispatch-window",
                "process_creation_time": FIXTURE_CREATION.to_string(),
            });
            let mut receipt = json!({
                "operation_id": "test-dispatch-window",
                "pid": FIXTURE_PID,
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "phase": "preparing",
                "active": true,
                "released": false,
                "redirect_count": 0,
                "breakpoint_count": -1,
                "mode": "noop",
            });
            let outcome = run_dispatch(
                &mut session,
                &store,
                &layout,
                window,
                DispatchMode::Noop,
                &params,
                &mut receipt,
            );
            (outcome, receipt, session)
        }

        fn diagnostic(receipt: &Value, key: &str) -> u64 {
            receipt["diagnostics"][key].as_u64().unwrap_or(u64::MAX)
        }

        /// The shipped 10 s window is wall-clock time: a burst of attach events
        /// must not consume it, which the old 100-round proxy did.
        #[test]
        fn an_attach_event_burst_does_not_consume_the_idle_deadline() {
            let (outcome, receipt) = run(
                "burst",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(500),
                false,
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["phase"], "completed");
            assert_eq!(receipt["redirect_count"], 1);
            assert_eq!(diagnostic(&receipt, "create_thread"), 500);
            assert_eq!(diagnostic(&receipt, "entry_hits"), 1);
            assert_eq!(diagnostic(&receipt, "entry_hits_accepted"), 1);
            assert_eq!(diagnostic(&receipt, "acknowledgement_hits"), 1);
            assert_eq!(receipt["diagnostics"]["stop_reason"], "accepted");
            assert!(
                diagnostic(&receipt, "rounds") < DISPATCH_EVENT_SAFETY_MAX,
                "the burst must not reach the safety bound"
            );
        }

        /// One expired deadline rejects the attempt with the shipped idle-miss
        /// wording, releases everything and records why it stopped.
        #[test]
        fn the_idle_deadline_rejects_safely() {
            let window = DispatchWindow {
                idle_deadline: Duration::ZERO,
                event_safety_max: 10,
                post_redirect_rounds: DISPATCH_POST_REDIRECT_ROUNDS,
            };
            let (outcome, receipt) = run("deadline", window, Script::None, false);
            let error = outcome.expect_err("an expired deadline rejects the attempt");
            assert_eq!(error.message(), "No accepted idle dispatch before timeout");
            assert_eq!(receipt["phase"], "rejected");
            assert_eq!(receipt["redirect_count"], 0);
            assert_eq!(receipt["allocation"], Value::Null);
            assert_eq!(receipt["released"], true);
            assert_eq!(receipt["breakpoint_count"], 0);
            assert_eq!(receipt["diagnostics"]["stop_reason"], "idle_deadline");
            assert_eq!(diagnostic(&receipt, "rounds"), 1);
            assert_eq!(diagnostic(&receipt, "entry_hits"), 0);
        }

        /// An idle stream and a real entry hit rejected by the ownership recheck
        /// settle the same way, so only the diagnostics separate them.
        #[test]
        fn a_no_event_timeout_and_a_rejected_hit_are_distinguished() {
            let window = DispatchWindow {
                idle_deadline: Duration::from_secs(10),
                event_safety_max: 40,
                post_redirect_rounds: DISPATCH_POST_REDIRECT_ROUNDS,
            };
            let (no_event, no_event_receipt) = run("no-event", window, Script::None, false);
            assert!(no_event.is_err());
            assert_eq!(
                no_event_receipt["diagnostics"]["stop_reason"],
                "event_safety_bound"
            );
            assert_eq!(diagnostic(&no_event_receipt, "entry_hits"), 0);
            assert_eq!(diagnostic(&no_event_receipt, "entry_ownership_rejects"), 0);
            assert_eq!(diagnostic(&no_event_receipt, "wait_timeouts"), 40);

            let (rejected, rejected_receipt) = run("rejected-hit", window, Script::EntryOnly, true);
            assert!(rejected.is_err());
            assert_eq!(rejected_receipt["redirect_count"], 0);
            assert_eq!(diagnostic(&rejected_receipt, "entry_hits"), 1);
            assert_eq!(diagnostic(&rejected_receipt, "entry_hits_accepted"), 0);
            assert_eq!(diagnostic(&rejected_receipt, "entry_ownership_rejects"), 1);
            assert_eq!(
                diagnostic(&rejected_receipt, "entry_ownership_reject_data"),
                1
            );
            assert_eq!(
                diagnostic(&rejected_receipt, "entry_ownership_reject_manager"),
                0
            );
        }

        /// An entry hit that was let through (here by the ownership recheck;
        /// live, outside the idle window) runs the game's own code, which then
        /// reaches the target. That pass never ran the stub, so it must not be
        /// read as the stub's acknowledgement.
        #[test]
        fn a_target_hit_without_a_redirect_acknowledges_nothing() {
            let window = DispatchWindow {
                idle_deadline: Duration::from_secs(10),
                event_safety_max: 40,
                post_redirect_rounds: DISPATCH_POST_REDIRECT_ROUNDS,
            };
            let (outcome, receipt) = run(
                "natural-target",
                window,
                Script::RejectedEntryThenTarget,
                true,
            );
            assert!(outcome.is_err());
            assert_eq!(receipt["redirect_count"], 0);
            assert_eq!(diagnostic(&receipt, "entry_hits_accepted"), 0);
            assert_eq!(diagnostic(&receipt, "foreign_target_hits"), 1);
            assert_eq!(diagnostic(&receipt, "acknowledgement_hits"), 0);
            assert_eq!(receipt["diagnostics"]["stop_reason"], "event_safety_bound");
        }

        /// The post-redirect bound is unchanged: a redirect that never
        /// acknowledges settles uncertain and retains its allocation.
        #[test]
        fn the_post_redirect_bound_still_guards_the_unsafe_window() {
            let (outcome, receipt) = run(
                "post-redirect",
                DispatchWindow::PRODUCT,
                Script::EntryOnly,
                false,
            );
            let error = outcome.expect_err("an unacknowledged redirect is uncertain");
            assert!(
                error.message().contains("cleanup is unresolved"),
                "{error:?}"
            );
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(receipt["redirect_count"], 1);
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["breakpoint_count"], 0);
            assert_eq!(receipt["allocation_state"], "retained");
            assert_eq!(receipt["debugger_state"], "detached");
            assert_ne!(receipt["allocation"], Value::Null);
            assert_eq!(receipt["diagnostics"]["stop_reason"], "post_redirect_bound");
            let rounds = diagnostic(&receipt, "rounds");
            assert!(
                (DISPATCH_POST_REDIRECT_ROUNDS..=DISPATCH_POST_REDIRECT_ROUNDS + 3)
                    .contains(&rounds),
                "the post-redirect allowance stays at the shipped bound: {rounds}"
            );
        }

        #[test]
        fn partial_restore_retains_every_unresolved_owner_axis() {
            let (outcome, receipt, session) = run_with_faults(
                "partial-restore",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    restore_tid: Some(2),
                    detach: false,
                    ..RuntimeOwnerFaults::default()
                },
            );
            let error = outcome.expect_err("partial restore must fail closed");
            assert!(error.message().contains("cleanup is unresolved"));
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(receipt["business_outcome"], "completed");
            assert_eq!(receipt["remote_execution"], "quiescent");
            assert_eq!(receipt["allocation_state"], "retained");
            assert_eq!(receipt["debugger_state"], "attached");
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["breakpoint_count"], -1);
            assert_eq!(
                receipt["thread_cleanup"]["1:1"]["cleanup_state"],
                "original_restored"
            );
            assert_eq!(
                receipt["thread_cleanup"]["2:2"]["cleanup_state"],
                "restore_failed"
            );
            assert!(session.freed.is_empty());
            assert!(session.owner.current_event.is_some());
            assert_eq!(session.owner.detach_attempts, 0);
        }

        #[test]
        fn detach_failure_does_not_erase_successful_business_or_cleanup_facts() {
            let (outcome, receipt, session) = run_with_faults(
                "detach-failure",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    restore_tid: None,
                    detach: true,
                    ..RuntimeOwnerFaults::default()
                },
            );
            let error = outcome.expect_err("detach failure must retain debugger ownership");
            assert!(error.message().contains("cleanup is unresolved"));
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(receipt["business_outcome"], "completed");
            assert_eq!(receipt["remote_execution"], "quiescent");
            assert_eq!(receipt["allocation_state"], "freed");
            assert_eq!(receipt["debugger_state"], "detach_failed");
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["breakpoint_count"], 0);
            assert_eq!(
                receipt["thread_cleanup"]["1:1"]["cleanup_state"],
                "original_restored"
            );
            assert_eq!(
                receipt["thread_cleanup"]["2:2"]["cleanup_state"],
                "original_restored"
            );
            assert_eq!(session.freed.len(), 1);
            assert!(session.owner.current_event.is_none());
            assert_eq!(session.owner.detach_attempts, 1);
            assert!(session.owner.attached);
        }

        #[test]
        fn late_foreign_exception_is_continued_as_not_handled() {
            let (outcome, receipt, session) = run_with_faults(
                "foreign-exception",
                DispatchWindow::PRODUCT,
                Script::ForeignThenEntryThenAck,
                false,
                RuntimeOwnerFaults::default(),
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["business_outcome"], "completed");
            assert_eq!(receipt["released"], true);
            assert!(session
                .owner
                .resumes
                .iter()
                .any(|(event, handled)| { event.exception_code == Some(0x4242_4242) && !handled }));
        }

        /// The retired record's identity in the injected owner report.
        const RETIRED_TID: u32 = 77;
        const RETIRED_INSTANCE: u64 = 9;
        const RETIRED_HANDLE: u64 = 0x5000;

        /// A `FakeDebugSession` whose owner report carries one extra retired
        /// record with a chosen cleanup state.
        ///
        /// The offline owner maps every retired record to `exited`
        /// (`native_fakes.rs`), so nothing in the suite could put the production
        /// `handle_reused` string into a receipt. The real binding emits it from
        /// `retire_thread_at(index, "handle_reused")` whenever a create event
        /// adopts a numeric value whose earlier record Windows already closed,
        /// terminated, or handed on (`win_session.rs`). This wrapper is that
        /// report, driven through the shipped `run_dispatch` receipt path.
        struct RetiredRecordSession {
            inner: FakeDebugSession,
            state: &'static str,
        }

        impl DebugSession for RetiredRecordSession {
            fn pid(&self) -> u32 {
                self.inner.pid()
            }

            fn creation_time(&mut self) -> Result<String, RuntimeError> {
                self.inner.creation_time()
            }

            fn module_base(&mut self) -> Result<u64, RuntimeError> {
                self.inner.module_base()
            }

            fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
                self.inner.read(address, size)
            }

            fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError> {
                self.inner.write(address, data)
            }

            fn allocate(&mut self, size: usize) -> Result<u64, RuntimeError> {
                self.inner.allocate(size)
            }

            fn free(&mut self, address: u64) -> Result<(), RuntimeError> {
                self.inner.free(address)
            }

            fn flush_instruction_cache(
                &mut self,
                address: u64,
                size: usize,
            ) -> Result<(), RuntimeError> {
                self.inner.flush_instruction_cache(address, size)
            }

            fn attach(&mut self) -> Result<(), RuntimeError> {
                self.inner.attach()
            }

            fn attached(&self) -> bool {
                self.inner.attached()
            }

            fn detach(&mut self) -> Result<(), RuntimeError> {
                self.inner.detach()
            }

            fn wait(&mut self, milliseconds: u32) -> Result<Option<DebugEvent>, RuntimeError> {
                self.inner.wait(milliseconds)
            }

            fn resume(&mut self, event: &DebugEvent, handled: bool) -> Result<(), RuntimeError> {
                self.inner.resume(event, handled)
            }

            fn context(&mut self, tid: u32) -> Result<ThreadContext, RuntimeError> {
                self.inner.context(tid)
            }

            fn set_context(
                &mut self,
                tid: u32,
                context: &ThreadContext,
            ) -> Result<(), RuntimeError> {
                self.inner.set_context(tid, context)
            }

            fn adopt_thread(&mut self, tid: u32, handle: u64) -> Result<(), RuntimeError> {
                self.inner.adopt_thread(tid, handle)
            }

            fn arm_thread(
                &mut self,
                tid: u32,
                entry: u64,
                acknowledgement: u64,
            ) -> Result<(), RuntimeError> {
                self.inner.arm_thread(tid, entry, acknowledgement)
            }

            fn restore_threads(&mut self) -> Result<(), RuntimeError> {
                self.inner.restore_threads()
            }

            fn all_threads_exited(&mut self) -> Result<bool, RuntimeError> {
                self.inner.all_threads_exited()
            }

            fn thread_signalled(&mut self, tid: u32) -> Result<bool, RuntimeError> {
                self.inner.thread_signalled(tid)
            }

            fn debug_break(&mut self) -> Result<(), RuntimeError> {
                self.inner.debug_break()
            }
        }

        impl RuntimeOwnerSession for RetiredRecordSession {
            fn begin_cleanup_barrier(&mut self) -> Result<(), RuntimeError> {
                self.inner.begin_cleanup_barrier()
            }

            fn runtime_owner_snapshot(&self) -> RuntimeOwnerSnapshot {
                let mut snapshot = self.inner.runtime_owner_snapshot();
                // Only `cleanup_state` is authoritative; `run_state` is
                // diagnostic and mirrors the production taxonomy: a retired
                // record is `exited`, a retained or unknown one is stopped.
                let run_state = match self.state {
                    "handle_reused" | "unknown" => "exited",
                    _ => "stopped",
                };
                snapshot.threads.push(OwnerThreadSnapshot {
                    tid: RETIRED_TID,
                    instance: RETIRED_INSTANCE,
                    handle: RETIRED_HANDLE,
                    handle_provenance: "create_thread_event",
                    run_state,
                    cleanup_state: self.state,
                    was_armed: true,
                    error: None,
                });
                snapshot
            }

            fn has_writable_stack_headroom(
                &mut self,
                rsp: u64,
                required_below: u64,
                required_above: u64,
            ) -> Result<bool, RuntimeError> {
                self.inner
                    .has_writable_stack_headroom(rsp, required_below, required_above)
            }

            fn is_owned_breakpoint(&self, event: &DebugEvent) -> bool {
                self.inner.is_owned_breakpoint(event)
            }

            fn armed_breakpoints(&self) -> Option<(u64, u64)> {
                self.inner.armed_breakpoints()
            }

            fn pending_owned_barrier(&self) -> Option<DebugEvent> {
                self.inner.pending_owned_barrier()
            }

            fn has_any_armed_history(&self) -> bool {
                self.inner.has_any_armed_history()
            }

            fn post_restore_quiesce_window(&self) -> std::time::Duration {
                self.inner.post_restore_quiesce_window()
            }

            fn disarm_other_threads(&mut self, keep_tid: u32) -> Result<(), RuntimeError> {
                self.inner.disarm_other_threads(keep_tid)
            }

            fn verify_debug_registers_clean(
                &mut self,
                final_pass: bool,
            ) -> Result<PostResumeVerifyOutcome, RuntimeError> {
                self.inner.verify_debug_registers_clean(final_pass)
            }

            fn clear_thread_debug_registers_now(&mut self, tid: u32) -> Result<(), RuntimeError> {
                self.inner.clear_thread_debug_registers_now(tid)
            }
        }

        /// Drive the shipped dispatch loop over a session whose owner report
        /// carries one retired record with `state`
        /// (`win_session.rs` merges retired records into the same report).
        fn run_with_retired_record(
            name: &str,
            state: &'static str,
        ) -> (Result<(), RuntimeError>, Value) {
            let directory = scratch(name);
            let store = ReceiptStore::new(&directory).expect("receipt store");
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let target = entry + 7;
            let mut inner = fake_session(false);
            inner.events.push_back(thread_event(0));
            inner.events.push_back(thread_event(1));
            inner.events.push_back(step_event(1));
            inner.events.push_back(step_event(2));
            inner.contexts.insert(
                1,
                ThreadContext {
                    rip: entry,
                    dr6: 1,
                    ..ThreadContext::default()
                },
            );
            inner.contexts.insert(
                2,
                ThreadContext {
                    rip: target,
                    dr6: 2,
                    ..ThreadContext::default()
                },
            );
            let mut session = RetiredRecordSession { inner, state };
            let params = json!({
                "operation_id": "test-dispatch-window",
                "process_creation_time": FIXTURE_CREATION.to_string(),
            });
            let mut receipt = json!({
                "operation_id": "test-dispatch-window",
                "pid": FIXTURE_PID,
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "phase": "preparing",
                "active": true,
                "released": false,
                "redirect_count": 0,
                "breakpoint_count": -1,
                "mode": "noop",
            });
            let outcome = run_dispatch(
                &mut session,
                &store,
                &layout,
                DispatchWindow::PRODUCT,
                DispatchMode::Noop,
                &params,
                &mut receipt,
            );
            (outcome, receipt)
        }

        /// R2-A. A create-event record Windows closed, terminated, or handed to
        /// another thread is retired as `handle_reused`: the owner is gone, so
        /// the shipped loop must settle it and release. While the settled
        /// predicate rejected that state the exact dispatch R2 enables could
        /// never release its owner, and R1 then refused every recovery path on
        /// the unsettled record for good.
        #[test]
        fn a_handle_reused_retirement_settles_and_releases() {
            let (outcome, receipt) = run_with_retired_record("handle-reused", "handle_reused");
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["phase"], "completed");
            assert_eq!(receipt["released"], true);
            assert_eq!(receipt["active"], false);
            assert_eq!(receipt["breakpoint_count"], 0);
            assert!(settled(&receipt), "the shipped predicate accepts it");
            assert_eq!(
                receipt["thread_cleanup"]["77:9"]["cleanup_state"], "handle_reused",
                "the reuse evidence survives into the receipt"
            );
            assert_eq!(
                receipt["thread_cleanup"]["77:9"]["handle"], RETIRED_HANDLE,
                "the closed value is kept as provenance"
            );
        }

        /// The same retirement path stays fail-closed for every state that is
        /// not a completed retirement: still-armed (retained), restore-failed
        /// and genuinely unknown records keep the owner.
        #[test]
        fn a_non_completed_retirement_never_settles() {
            for state in ["armed", "restore_failed", "unknown"] {
                let (outcome, receipt) =
                    run_with_retired_record(&format!("retained-{state}"), state);
                let error = outcome.expect_err("an unresolved record must fail closed");
                assert!(
                    error.message().contains("cleanup is unresolved"),
                    "{state}: {error}"
                );
                assert_eq!(receipt["phase"], "uncertain", "{state}");
                assert_eq!(receipt["released"], false, "{state}");
                assert_eq!(receipt["breakpoint_count"], -1, "{state}");
                assert!(!settled(&receipt), "{state} is not a settled receipt");
                assert_eq!(
                    receipt["thread_cleanup"]["77:9"]["cleanup_state"], state,
                    "{state}"
                );
            }
        }

        use crate::mutation::evidence::preview_rejection_complete;
        use crate::mutation::live_fakes::InventoryFixture;
        use crate::mutation::native_fakes::FakeSessionScript;

        /// What the isolated builder leaves as the shim's own source output.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum SourceShape {
            /// The reviewed record with no serial allocated: a matched preview.
            Matched,
            /// A changed byte with the serial sentinel intact: a mismatch.
            Mismatch,
            /// A builder that allocated a serial: not this preview envelope.
            Allocated,
        }

        /// The arithmetic flags a `push/push/sub` replay of this stack leaves.
        fn arithmetic_eflags(before_rsp: u64) -> u64 {
            let left = before_rsp.wrapping_sub(16);
            let result = left.wrapping_sub(0x38);
            let low = (result & 0xFF) as u8;
            u64::from(left < 0x38)
                | u64::from(low.count_ones().is_multiple_of(2)) << 2
                | u64::from((left ^ 0x38 ^ result) & 16 != 0) << 4
                | u64::from(result == 0) << 6
                | ((result >> 63) & 1) << 7
                | u64::from((left ^ 0x38) & (left ^ result) & (1u64 << 63) != 0) << 11
        }

        /// One reviewed installation record, arbitrary but stable.
        fn reviewed_record() -> Vec<u8> {
            let mut record = vec![0x11u8; RECORD_SIZE];
            record[0] = 0x82;
            record[1] = 0x1E;
            record
        }

        /// The preview's non-allocating descriptor envelope.
        fn preview_descriptor(layout: &LiveAddLayout) -> Vec<u8> {
            let mut descriptor = vec![0u8; layout.descriptor_size];
            descriptor[PREVIEW_NO_ALLOCATE_DESCRIPTOR_OFFSET] = 1;
            descriptor
        }

        /// One preview over the shipped loop, with a scripted acknowledgement.
        fn run_preview(
            name: &str,
            shape: SourceShape,
            container_byte: Option<u8>,
            fail_container_read: bool,
            faults: RuntimeOwnerFaults,
        ) -> (Result<(), RuntimeError>, Value, FakeDebugSession) {
            run_preview_with_builder(
                name,
                shape,
                container_byte,
                fail_container_read,
                faults,
                None,
            )
        }

        /// The same run with a caller-chosen length for the committed builder
        /// bytes. A length shorter than `layout.builder_size` makes the accepted
        /// entry's own builder read fail, which is the mid-event failure class the
        /// real disposable helper hit.
        fn run_preview_with_builder(
            name: &str,
            shape: SourceShape,
            container_byte: Option<u8>,
            fail_container_read: bool,
            faults: RuntimeOwnerFaults,
            builder_len: Option<usize>,
        ) -> (Result<(), RuntimeError>, Value, FakeDebugSession) {
            let directory = scratch(name);
            let store = ReceiptStore::new(&directory).expect("receipt store");
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let target = entry + 7;
            let reviewed = reviewed_record();
            let mut source = reviewed.clone();
            source[0x28..0x30].copy_from_slice(&[0xFF; 8]);
            match shape {
                SourceShape::Matched => {}
                SourceShape::Mismatch => source[0x20] ^= 0xFF,
                SourceShape::Allocated => source[0x28..0x30].copy_from_slice(&7u64.to_le_bytes()),
            }
            // The reviewed builder bytes the target must carry: the whole region
            // the gate compares, not a prefix.
            let builder = vec![0xB8u8; builder_len.unwrap_or(layout.builder_size as usize)];
            let mut inventory = InventoryFixture::new_for_layout(
                crate::mutation::inventory::PC_V202_INVENTORY_LAYOUT_CANDIDATE,
                &[(4, 0x1234, 0xF00D), (5, 0x4321, 0xBEEF)],
                0x3345,
                11,
            );
            inventory.memory.write(
                FIXTURE_BASE + layout.dispatch_rva,
                &layout.dispatch_signature,
            );
            inventory
                .memory
                .write(FIXTURE_BASE + layout.builder_rva, &builder);
            let container_address = FIXTURE_BASE
                + 0x2_0000
                + layout.container_offset
                + 0x40 * layout.record_size as u64;
            let mut session = FakeDebugSession::new(&inventory);
            session.script = Some(FakeSessionScript {
                ack_tid: 2,
                source: Some(source),
                container_byte: container_byte.map(|value| (container_address, value)),
                fail_container_read,
                applied: false,
            });
            session.owner.faults = faults;
            session.events.push_back(thread_event(0));
            session.events.push_back(thread_event(1));
            session.events.push_back(step_event(1));
            session.events.push_back(step_event(2));
            let before_rsp = 0x1000_0008u64;
            session.contexts.insert(
                1,
                ThreadContext {
                    rip: entry,
                    dr6: 1,
                    rsp: before_rsp,
                    eflags: 0x202,
                    ..ThreadContext::default()
                },
            );
            session.contexts.insert(
                2,
                ThreadContext {
                    rip: target,
                    dr6: 2,
                    rsp: before_rsp - 0x48,
                    eflags: 0x202 | arithmetic_eflags(before_rsp),
                    ..ThreadContext::default()
                },
            );
            let params = json!({
                "operation_id": "test-preview",
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "descriptor_hex": hex(&preview_descriptor(&layout)),
                "expected_record_hex": hex(&reviewed),
                "builder_code_hex": hex(&builder),
            });
            let mut receipt = json!({
                "operation_id": "test-preview",
                "pid": FIXTURE_PID,
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "phase": "preparing",
                "active": true,
                "released": false,
                "redirect_count": 0,
                "breakpoint_count": -1,
                "mode": "preview",
            });
            let outcome = run_dispatch(
                &mut session,
                &store,
                &layout,
                DispatchWindow::PRODUCT,
                DispatchMode::Preview,
                &params,
                &mut receipt,
            );
            (outcome, receipt, session)
        }

        /// The matched control: the reviewed record is reproduced, the stopped
        /// owner is captured before the redirect, the acknowledgement re-reads it
        /// and nothing is written.
        #[test]
        fn a_matched_preview_settles_completed_over_the_real_loop() {
            let (outcome, receipt, _session) = run_preview(
                "preview-matched",
                SourceShape::Matched,
                None,
                false,
                RuntimeOwnerFaults::default(),
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["phase"], "completed");
            assert_eq!(receipt["business_outcome"], "completed");
            assert_eq!(receipt["redirect_count"], 1);
            assert!(settled(&receipt));
            assert_eq!(receipt["preview_review"]["outcome"], "matched");
            assert_eq!(
                receipt["preview_before"]["container_sha256"],
                receipt["preview_after"]["container_sha256"],
                "the acknowledgement reads the same container the baseline did"
            );
            assert_eq!(
                receipt["preview_before"]["canonical_index_digest"],
                receipt["preview_after"]["canonical_index_digest"]
            );
            assert_eq!(
                receipt["preview_before"]["manager"], receipt["preview_after"]["manager"],
                "both fingerprints name the same inventory owner"
            );
            assert!(!preview_rejection_complete(&receipt));
        }

        /// The bounded repair: a mismatch that left the complete proof settles as
        /// a formal rejection, never as a rejection-before-dispatch.
        #[test]
        fn a_preview_mismatch_settles_as_rejected_after_preview() {
            let (outcome, receipt, _session) = run_preview(
                "preview-mismatch",
                SourceShape::Mismatch,
                None,
                false,
                RuntimeOwnerFaults::default(),
            );
            let error = outcome.expect_err("the reviewed output is not reproduced");
            assert_eq!(
                error.message(),
                "Native builder output differs from reviewed record"
            );
            assert_eq!(receipt["phase"], "rejected_after_preview");
            assert_eq!(receipt["business_outcome"], "rejected");
            assert_eq!(receipt["settlement"], "rejected_after_preview");
            assert_eq!(receipt["redirect_count"], 1);
            assert_eq!(
                receipt["preview_dispatch_proof"]["return_and_register_verified"],
                true
            );
            assert_eq!(
                receipt["preview_dispatch_proof"]["source_serial_sentinel"],
                true
            );
            assert_eq!(
                receipt["preview_dispatch_proof"]["inventory_fingerprints_agree"],
                true
            );
            assert!(
                settled(&receipt),
                "the terminal rejection releases its owner"
            );
            assert!(preview_rejection_complete(&receipt));
        }

        /// Every incomplete proof keeps the same mismatch an unknown: a container
        /// change, a failed acknowledgement read, an allocated serial and an
        /// unresolved cleanup each block the settlement.
        #[test]
        fn an_incomplete_preview_mismatch_stays_unknown() {
            let (drifted, drifted_receipt, _fixed) = run_preview(
                "preview-drift",
                SourceShape::Mismatch,
                Some(1),
                false,
                RuntimeOwnerFaults::default(),
            );
            assert!(drifted.is_err());
            assert_ne!(
                drifted_receipt["preview_before"]["container_sha256"],
                drifted_receipt["preview_after"]["container_sha256"],
                "the container really changed"
            );
            assert_eq!(drifted_receipt["business_outcome"], "unknown");
            assert_eq!(drifted_receipt["phase"], "uncertain");
            assert!(!settled(&drifted_receipt));
            assert!(!preview_rejection_complete(&drifted_receipt));

            let (unreadable, unreadable_receipt, unreadable_session) = run_preview(
                "preview-unreadable",
                SourceShape::Mismatch,
                None,
                true,
                RuntimeOwnerFaults::default(),
            );
            let error = unreadable.expect_err("the after read failed");
            // The failed acknowledgement keeps the allocation, so the loop
            // reports the retained owner rather than a settled outcome.
            assert!(!error.message().is_empty(), "{error}");
            assert_eq!(unreadable_receipt["business_outcome"], "unknown");
            assert_eq!(unreadable_receipt["allocation_state"], "retained");
            assert!(!preview_rejection_complete(&unreadable_receipt));
            assert!(
                unreadable_session
                    .owner
                    .resumes
                    .contains(&(step_event(2), true)),
                "cleanup must continue the pending owned ack single-step as handled: {:?}",
                unreadable_session.owner.resumes
            );

            let (allocated, allocated_receipt, _fixed) = run_preview(
                "preview-allocated",
                SourceShape::Allocated,
                None,
                false,
                RuntimeOwnerFaults::default(),
            );
            assert!(allocated.is_err());
            assert_eq!(
                allocated_receipt["preview_dispatch_proof"]["source_serial_sentinel"], false,
                "an allocated serial is not this preview envelope"
            );
            assert!(!preview_rejection_complete(&allocated_receipt));

            let (unresolved, unresolved_receipt, _fixed) = run_preview(
                "preview-unresolved-cleanup",
                SourceShape::Mismatch,
                None,
                false,
                RuntimeOwnerFaults {
                    restore_tid: Some(2),
                    detach: false,
                    ..RuntimeOwnerFaults::default()
                },
            );
            assert!(unresolved.is_err());
            assert_eq!(unresolved_receipt["released"], false);
            assert_eq!(unresolved_receipt["business_outcome"], "unknown");
            assert!(!preview_rejection_complete(&unresolved_receipt));
        }

        /// The real disposable helper's failure class: a read fails inside the
        /// accepted entry's own handling, so one debug event is still pending when
        /// cleanup starts. The pending event is continued exactly as the loop
        /// would, the primary read error survives in the receipt, cleanup
        /// completes, and the session detaches instead of retaining a frozen owner
        /// whose drop could not finish.
        #[test]
        fn a_failure_inside_the_accepted_entry_is_reported_and_cleaned_up() {
            let (failed, receipt, session) = run_preview_with_builder(
                "preview-entry-read-failure",
                SourceShape::Mismatch,
                None,
                false,
                RuntimeOwnerFaults::default(),
                Some(16),
            );
            let error = failed.expect_err("the accepted entry's builder read failed");
            assert!(!error.message().is_empty(), "{error}");
            assert_eq!(diagnostic(&receipt, "entry_hits_accepted"), 1);
            assert_eq!(receipt["redirect_count"], 0, "the redirect never persisted");
            let primary = receipt["error"].as_str().unwrap_or_default().to_string();
            assert!(
                primary.contains("ReadProcessMemory") || primary.contains("read"),
                "the primary read error is preserved: {primary}"
            );
            assert_eq!(
                receipt["cleanup_error"],
                Value::Null,
                "cleanup completed instead of being refused for the pending event"
            );
            assert_eq!(receipt["released"], true);
            assert_eq!(receipt["allocation_state"], "freed");
            assert_eq!(receipt["debugger_state"], "detached");
            assert!(!session.owner.attached, "the session detached");
        }

        /// A durable-write failure cannot settle the operation: the loop keeps
        /// the owner and the stored record never becomes the rejection.
        #[test]
        fn a_failed_settlement_write_keeps_the_owner_fenced() {
            let directory = scratch("preview-write-failure");
            let store = ReceiptStore::new(&directory).expect("receipt store");
            // The store cannot accept any write from here on.
            std::fs::remove_dir_all(&directory).expect("remove store directory");
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let target = entry + 7;
            let reviewed = reviewed_record();
            let mut source = reviewed.clone();
            source[0x28..0x30].copy_from_slice(&[0xFF; 8]);
            source[0x20] ^= 0xFF;
            let builder = vec![0xB8u8; layout.builder_size as usize];
            let mut inventory = InventoryFixture::new_for_layout(
                crate::mutation::inventory::PC_V202_INVENTORY_LAYOUT_CANDIDATE,
                &[(4, 0x1234, 0xF00D)],
                0x3345,
                11,
            );
            inventory.memory.write(
                FIXTURE_BASE + layout.dispatch_rva,
                &layout.dispatch_signature,
            );
            inventory
                .memory
                .write(FIXTURE_BASE + layout.builder_rva, &builder);
            let mut session = FakeDebugSession::new(&inventory);
            session.events.push_back(thread_event(0));
            session.events.push_back(thread_event(1));
            session.events.push_back(step_event(1));
            session.events.push_back(step_event(2));
            let before_rsp = 0x1000_0008u64;
            session.contexts.insert(
                1,
                ThreadContext {
                    rip: entry,
                    dr6: 1,
                    rsp: before_rsp,
                    eflags: 0x202,
                    ..ThreadContext::default()
                },
            );
            session.contexts.insert(
                2,
                ThreadContext {
                    rip: target,
                    dr6: 2,
                    rsp: before_rsp - 0x48,
                    eflags: 0x202 | arithmetic_eflags(before_rsp),
                    ..ThreadContext::default()
                },
            );
            let params = json!({
                "operation_id": "test-preview",
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "descriptor_hex": hex(&preview_descriptor(&layout)),
                "expected_record_hex": hex(&reviewed),
                "builder_code_hex": hex(&builder),
            });
            let mut receipt = json!({
                "operation_id": "test-preview",
                "pid": FIXTURE_PID,
                "process_creation_time": FIXTURE_CREATION.to_string(),
                "phase": "preparing",
                "active": true,
                "released": false,
                "redirect_count": 0,
                "breakpoint_count": -1,
                "mode": "preview",
            });
            let outcome = run_dispatch(
                &mut session,
                &store,
                &layout,
                DispatchWindow::PRODUCT,
                DispatchMode::Preview,
                &params,
                &mut receipt,
            );
            assert!(outcome.is_err(), "a durable-write failure is an error");
            assert!(
                !store.exists("test-preview"),
                "no settlement reached the store"
            );
            assert!(
                store.unresolved_owner().is_err(),
                "an unusable receipt store keeps admission fenced"
            );
        }

        /// The real transport and its real receipt store: an unsettled preview
        /// receipt the target is still owned by must make admission refuse *and*
        /// name that exact child, instead of the generic busy fact. Nothing is
        /// released, and the durable owner is still the fence.
        #[test]
        fn an_unresolved_native_receipt_is_named_by_the_admission_refusal() {
            let directory = scratch("unnamed-busy-owner");
            let child = "3f2a8c1e-0d4b-4c6a-9f1e-5b7d2a9c4e10";
            let store = ReceiptStore::new(&directory).expect("receipt store");
            store
                .save(&json!({
                    "operation_id": child,
                    "pid": FIXTURE_PID,
                    "process_creation_time": FIXTURE_CREATION.to_string(),
                    "phase": "uncertain",
                    "active": false,
                    "released": false,
                    "redirect_count": 1,
                    "breakpoint_count": -1,
                    "business_outcome": "unknown",
                    "remote_execution": "unknown",
                    "allocation_state": "retained",
                    "debugger_state": "unknown",
                    "thread_cleanup": {},
                    "mode": "preview",
                }))
                .expect("durable receipt");
            let stored = store.read(child).expect("read back");
            assert!(!settled(&stored), "the receipt is still an owner");
            assert_eq!(
                store.unresolved_owner().expect("owner"),
                Some(child.to_string())
            );

            let mut transport =
                NativeDebugTransport::new(FIXTURE_PID, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                    .expect("transport");
            transport.instance_probe = |_| Ok(Some(FIXTURE_CREATION.to_string()));
            let endpoint = transport.ping().expect("ping");
            assert_eq!(endpoint["busy"], true);
            assert_eq!(endpoint["unresolved_operation_id"], child);

            let mut executor =
                NativeLiveAddExecutor::new(transport, PC_V201_LIVE_ADD, PRODUCT_DISPLAY_VERSION);
            let error = executor
                .inspect()
                .err()
                .unwrap_or(RuntimeError::RuntimeBusy);
            assert_eq!(error.code(), "LIVE_ADD_UNCERTAIN", "{error:?}");
            assert!(
                error.message().contains(child),
                "the refusal names the exact child: {error}"
            );
            assert_eq!(
                store.unresolved_owner().expect("owner"),
                Some(child.to_string()),
                "the refusal released nothing"
            );
        }

        /// An unresolved receipt from a game process that has since exited or
        /// restarted owns nothing in the running instance: it neither refuses
        /// the new instance nor fences shutdown, and it stays on disk unchanged.
        #[test]
        fn an_earlier_process_lifetime_neither_blocks_nor_fences_shutdown() {
            let directory = scratch("earlier-lifetime-owner");
            let child = "5d0c7e21-8b3f-4a96-9e14-2c6b8f0a7d35";
            let store = ReceiptStore::new(&directory).expect("receipt store");
            store
                .save(&json!({
                    "operation_id": child,
                    "pid": FIXTURE_PID,
                    "process_creation_time": FIXTURE_CREATION.to_string(),
                    "phase": "uncertain",
                    "active": false,
                    "released": false,
                    "redirect_count": 1,
                    "breakpoint_count": -1,
                    "business_outcome": "unknown",
                    "remote_execution": "unknown",
                    "allocation_state": "retained",
                    "debugger_state": "unknown",
                    "thread_cleanup": {},
                    "mode": "insert",
                }))
                .expect("durable receipt");

            let mut restarted =
                NativeDebugTransport::new(FIXTURE_PID, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                    .expect("transport");
            restarted.instance_probe = |_| Ok(Some((FIXTURE_CREATION + 1).to_string()));
            let endpoint = restarted.ping().expect("ping");
            assert_eq!(endpoint["busy"], false);
            assert!(endpoint["unresolved_operation_id"].is_null());
            assert!(restarted.safe_to_shutdown());

            let mut exited =
                NativeDebugTransport::new(FIXTURE_PID, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                    .expect("transport");
            exited.instance_probe = |_| Ok(None);
            assert_eq!(exited.ping().expect("ping")["busy"], false);

            let mut same =
                NativeDebugTransport::new(FIXTURE_PID, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                    .expect("transport");
            same.instance_probe = |_| Ok(Some(FIXTURE_CREATION.to_string()));
            assert_eq!(same.ping().expect("ping")["unresolved_operation_id"], child);
            assert!(
                same.safe_to_shutdown(),
                "a durable record alone never keeps the app open"
            );
            assert_eq!(
                store.unresolved_owner().expect("owner"),
                Some(child.to_string()),
                "the record stays for recovery"
            );
        }

        /// v0.7.0 to v0.7.2 receipts carry neither a creation time nor a business
        /// outcome, so they never read as settled. They must not own every later
        /// game process: recovery reports the operation verified, which left the
        /// player looping between recovery and a refused prepare.
        #[test]
        fn a_receipt_without_a_creation_time_owns_only_its_own_pid() {
            let directory = scratch("legacy-receipt-owner");
            let operation = "7b1e4d02-3c5a-4f68-8a90-6d2f1c7e5b34";
            let store = ReceiptStore::new(&directory).expect("receipt store");
            store
                .save(&json!({
                    "operation_id": operation,
                    "pid": FIXTURE_PID,
                    "phase": "completed",
                    "active": false,
                    "released": true,
                    "redirect_count": 1,
                    "breakpoint_count": 0,
                    "executor": "windows-native",
                    "mode": "single_native_insertion",
                    "slot": 5,
                    "error": null,
                }))
                .expect("durable receipt");
            let bytes = std::fs::read(store.path(operation)).expect("receipt bytes");
            let busy = |pid: u32| {
                let mut transport =
                    NativeDebugTransport::new(pid, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                        .expect("transport");
                transport.instance_probe = |_| Ok(Some(FIXTURE_CREATION.to_string()));
                transport.ping().expect("ping")["busy"].clone()
            };
            assert_eq!(busy(FIXTURE_PID + 4), false, "another process is free");
            assert_eq!(busy(FIXTURE_PID), true, "the same pid stays ambiguous");
            assert_eq!(
                std::fs::read(store.path(operation)).expect("receipt bytes"),
                bytes,
                "the old receipt is kept unchanged"
            );
        }

        /// The adapter's own pending marker is the fallback when the durable
        /// store cannot prove an owner: the retained target is still named by the
        /// operation the adapter is waiting on, and shutdown stays unsafe.
        #[test]
        fn the_adapter_pending_owner_is_named_when_no_receipt_proves_it() {
            let directory = scratch("pending-busy-owner");
            let child = "9c1f0b23-6a4d-4e58-8c37-1d2e4f6a8b90";
            let mut transport =
                NativeDebugTransport::new(FIXTURE_PID, PC_V201_LIVE_ADD, "Nioh3.exe", &directory)
                    .expect("transport");
            // The target instance is probed through the seam, never the host's
            // process table: the fixture pid can alias a live system process.
            // It is the same instance the pending marker records, so only the
            // missing receipt leaves the owner unproven.
            transport.instance_probe = |_| Ok(Some(FIXTURE_CREATION.to_string()));
            // The allocation is retained in this process; the durable record of it
            // is gone, exactly the case a receipt is not release proof for.
            transport.retained = Some(FIXTURE_BASE + 0x1_0000_0000);
            let mut executor =
                NativeLiveAddExecutor::new(transport, PC_V201_LIVE_ADD, PRODUCT_DISPLAY_VERSION);
            let creation = FIXTURE_CREATION.to_string();
            executor.retain_pending(child, FIXTURE_PID, Some(&creation));
            let error = executor
                .inspect()
                .err()
                .unwrap_or(RuntimeError::RuntimeBusy);
            assert_eq!(error.code(), "LIVE_ADD_UNCERTAIN", "{error:?}");
            assert!(error.message().contains(child), "{error}");
            assert!(
                !executor.safe_to_shutdown(),
                "the retained allocation still fences shutdown"
            );
        }

        /// Regression for Finding 1: if a caller clears `DR6` and commits
        /// `set_context` on an owned `EXCEPTION_SINGLE_STEP` acknowledgement and
        /// a subsequent memory read fails before `resume`, `begin_cleanup_barrier`
        /// must still continue that pending single-step with `handled = true`
        /// (never `DBG_EXCEPTION_NOT_HANDLED`), while foreign single-steps remain
        /// `handled = false`.
        #[test]
        fn post_ack_cleared_dr6_read_failure_resumes_single_step_as_handled() {
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let ack = entry + 7;
            let inventory = InventoryFixture::new_for_layout(
                crate::mutation::inventory::PC_V202_INVENTORY_LAYOUT_CANDIDATE,
                &[(4, 0x1234, 0xF00D)],
                0x3345,
                11,
            );
            let mut session = FakeDebugSession::new(&inventory);
            session.attach().expect("attach");
            session.contexts.insert(
                2,
                ThreadContext {
                    rip: ack,
                    rsp: 0x1000_0008,
                    eflags: 0x202,
                    ..ThreadContext::default()
                },
            );
            session.events.push_back(thread_event(1));
            let create = session.wait(0).expect("wait create").expect("create event");
            session
                .adopt_thread(2, create.thread_handle.expect("handle"))
                .expect("adopt");
            session.arm_thread(2, entry, ack).expect("arm");
            session.resume(&create, true).expect("resume create");

            // Deliver owned DR1 acknowledgement single-step.
            let ack_event = step_event(2);
            session.events.push_back(ack_event);
            let delivered = session.wait(0).expect("wait ack").expect("ack event");
            assert_eq!(delivered, ack_event);
            let mut ctx = session.context(2).expect("context");
            assert!(session.is_owned_single_step(2, &ctx));
            ctx.dr6 &= !2;
            ctx.eflags |= 0x10000;
            session
                .set_context(2, &ctx)
                .expect("set_context clears dr6");
            assert!(session.pending_owned_single_step_cleared);
            assert!(
                !session.is_owned_single_step(2, &ctx),
                "DR6 is now cleared so stateless check alone would return false"
            );

            // Inject memory read failure immediately after set_context, before resume.
            let fail_addr = FIXTURE_BASE + 0x1_0000_0000 + DISPATCH_STATUS_OFFSET;
            session.fail_read_address = Some(fail_addr);
            assert!(session.read(fail_addr, 4).is_err());

            // Cleanup barrier must continue the pending ack single-step as handled=true.
            let mut diag = DispatchDiagnostics::default();
            let barrier = cleanup_barrier(&mut session, &mut diag).expect("cleanup barrier");
            assert!(
                session.owner.resumes.contains(&(ack_event, true)),
                "cleared owned ack single-step must resume handled=true: {:?}",
                session.owner.resumes
            );
            assert!(!session.pending_owned_single_step_cleared);

            // Negative control: a later foreign single-step is still resumed handled=false.
            session.resume(&barrier, true).expect("resume barrier");
            let foreign_event = DebugEvent {
                code: 1,
                pid: FIXTURE_PID,
                tid: 2,
                exception_code: Some(EXCEPTION_SINGLE_STEP),
                exception_address: Some(FIXTURE_BASE + 0x9999),
                ..DebugEvent::default()
            };
            session.contexts.get_mut(&2).expect("ctx").rip = FIXTURE_BASE + 0x9999;
            session.contexts.get_mut(&2).expect("ctx").dr6 = 1;
            session.events.push_back(foreign_event);
            let _ = session
                .wait(0)
                .expect("wait foreign")
                .expect("foreign event");
            assert!(!session.pending_owned_single_step_cleared);
            let barrier2 = cleanup_barrier(&mut session, &mut diag).expect("cleanup barrier 2");
            assert!(
                session.owner.resumes.contains(&(foreign_event, false)),
                "foreign single-step must stay handled=false: {:?}",
                session.owner.resumes
            );
            session.restore_threads().expect("restore");
            session.resume(&barrier2, true).expect("resume barrier2");
            session.detach().expect("detach");
        }

        #[test]
        fn native_executor_fails_closed_on_immediate_dr_readback_mismatch() {
            let (outcome, receipt, session) = run_with_faults(
                "dr-readback-mismatch",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    readback_mismatch_tid: Some(2),
                    ..RuntimeOwnerFaults::default()
                },
            );
            let error = outcome.expect_err("readback mismatch must fail closed");
            assert!(
                error.message().contains("cleanup is unresolved"),
                "{error:?}"
            );
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(
                receipt["thread_cleanup"]["2:2"]["cleanup_state"],
                "restore_failed"
            );
            assert_eq!(session.owner.detach_attempts, 0);
            assert!(session.owner.attached);
        }

        #[test]
        fn native_executor_repairs_post_resume_dr7_resurrection_and_records_diagnostics() {
            let (outcome, receipt, session) = run_with_faults(
                "dr7-resurrection-repaired",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    resurrect_dr_on_resume: Some((2, 1)),
                    ..RuntimeOwnerFaults::default()
                },
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["released"], true);
            assert_eq!(receipt["phase"], "completed");
            assert_eq!(diagnostic(&receipt, "post_restore_verify_passes"), 2);
            assert_eq!(diagnostic(&receipt, "dr_resurrections"), 1);
            assert!(!session.owner.attached);
            assert_eq!(session.owner.detach_attempts, 1);
        }

        #[test]
        fn native_executor_fails_closed_on_persistent_dr7_resurrection() {
            let (outcome, receipt, session) = run_with_faults(
                "dr7-resurrection-persistent",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    resurrect_dr_on_resume: Some((2, 99)),
                    ..RuntimeOwnerFaults::default()
                },
            );
            let error = outcome.expect_err("persistent resurrection must fail closed");
            assert!(
                error.message().contains("cleanup is unresolved"),
                "{error:?}"
            );
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(
                receipt["thread_cleanup"]["2:2"]["cleanup_state"],
                "restore_failed"
            );
            assert_eq!(session.owner.detach_attempts, 0);
            assert!(session.owner.attached);
        }

        /// Regression for HIGH-1: both `"original_restored"` (resurrected via
        /// `NtContinue`) and `"restore_failed"` owned single-steps must set
        /// `pending_owned_single_step_cleared = true` in `set_context` so a
        /// subsequent failure in `clear_thread_debug_registers_now` still
        /// continues the pending single-step with `handled = true`
        /// (`DBG_CONTINUE`), never `DBG_EXCEPTION_NOT_HANDLED`.
        #[test]
        fn cleared_resurrected_and_restore_failed_single_step_resumes_handled_after_clear_failure()
        {
            use crate::mutation::win_session::clears_owned_single_step;

            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let ack = entry + 7;

            for cleanup_state in ["original_restored", "restore_failed"] {
                let inventory = InventoryFixture::new_for_layout(
                    crate::mutation::inventory::PC_V202_INVENTORY_LAYOUT_CANDIDATE,
                    &[(4, 0x1234, 0xF00D)],
                    0x3345,
                    11,
                );
                let mut session = FakeDebugSession::new(&inventory);
                session.attach().expect("attach");
                session.contexts.insert(
                    2,
                    ThreadContext {
                        rip: entry,
                        rsp: 0x1000_0008,
                        eflags: 0x202,
                        ..ThreadContext::default()
                    },
                );
                session.events.push_back(thread_event(1));
                let create = session.wait(0).expect("wait create").expect("create event");
                session
                    .adopt_thread(2, create.thread_handle.expect("handle"))
                    .expect("adopt");
                session.arm_thread(2, entry, ack).expect("arm");
                session.resume(&create, true).expect("resume create");

                // Simulate a thread that was either restored then resurrected
                // ("original_restored") or left armed after a restore failure
                // ("restore_failed") with active DR0/DR1/DR7 = 0x405.
                {
                    let live = session.owner.threads.get_mut(&2).expect("tid 2");
                    live.cleanup_state = cleanup_state;
                    live.restored = cleanup_state == "original_restored";
                    live.current_debug = [entry, ack, 0, 0, 0xFFFF_0FF0, 0x405];
                }
                {
                    let ctx = session.contexts.get_mut(&2).expect("ctx 2");
                    ctx.rip = entry;
                    ctx.dr0 = entry;
                    ctx.dr1 = ack;
                    ctx.dr6 = 0xFFFF_0FF0;
                    ctx.dr7 = 0x405;
                }

                let ss_event = step_event(2);
                session.events.push_back(ss_event);
                let delivered = session.wait(0).expect("wait ss").expect("ss event");
                assert_eq!(delivered, ss_event);

                let mut ctx = session.context(2).expect("context");
                assert!(
                    !session.is_owned_single_step(2, &ctx),
                    "{cleanup_state} thread is not currently armed"
                );
                assert_eq!(
                    session.resurrected_or_owned_single_step_instance(2, &ctx),
                    Some(1),
                    "{cleanup_state} thread must match resurrected_or_owned_single_step_instance"
                );

                // Negative control: foreign trap-flag single-step (BS = 0x4000)
                // at entry must NOT be accepted by clears_owned_single_step.
                let mut foreign_prev = ctx;
                foreign_prev.dr6 = 0x4000;
                let mut cleared_ctx = ctx;
                cleared_ctx.dr6 &= !1;
                cleared_ctx.eflags |= 0x10000;
                assert!(
                    !clears_owned_single_step(
                        &session,
                        Some(&ss_event),
                        2,
                        Some(&foreign_prev),
                        &cleared_ctx,
                    ),
                    "foreign trap-flag single-step must not satisfy clears_owned_single_step"
                );

                // Real clearing path: set_context clears DR6 + sets EFLAGS.RF,
                // then clear_thread_debug_registers_now fails with readback mismatch.
                ctx.dr6 &= !1;
                ctx.eflags |= 0x10000;
                session.set_context(2, &ctx).expect("set_context");
                assert!(
                    session.pending_owned_single_step_cleared,
                    "set_context must mark pending_owned_single_step_cleared for {cleanup_state}"
                );

                session.owner.faults.readback_mismatch_tid = Some(2);
                let clear_err = session
                    .clear_thread_debug_registers_now(2)
                    .expect_err("injected readback mismatch must fail");
                assert_eq!(clear_err.code(), "HOOK_RESTORE_UNVERIFIED");
                assert_eq!(session.owner.current_event, Some(ss_event));
                assert!(session.pending_owned_single_step_cleared);

                // Recovery retry via cleanup_barrier -> begin_cleanup_barrier
                // must resume the pending single-step with handled = true.
                session.owner.faults.readback_mismatch_tid = None;
                let mut diag = DispatchDiagnostics::default();
                let barrier = cleanup_barrier(&mut session, &mut diag).expect("cleanup barrier");
                assert!(
                    session.owner.resumes.contains(&(ss_event, true)),
                    "{cleanup_state} cleared single-step must resume handled=true: {:?}",
                    session.owner.resumes
                );
                assert!(!session.owner.resumes.contains(&(ss_event, false)));
                session.restore_threads().expect("restore");
                session.resume(&barrier, true).expect("resume barrier");
                session.detach().expect("detach");
            }
        }

        /// Regression for MEDIUM-1: a resurrected `EXCEPTION_SINGLE_STEP`
        /// caught and cleared inside `cleanup_barrier()` during
        /// `verify_post_resume_debug_registers()` must propagate back to
        /// `verify_post_resume_debug_registers()`, forcing an extra clean
        /// verification pass, failing closed on `final_pass`, and recording
        /// `dr_resurrections` accurately.
        #[test]
        fn verify_post_resume_propagates_resurrected_single_step_caught_inside_cleanup_barrier() {
            // 1. Single resurrection caught inside cleanup_barrier on pass 1:
            //    must run pass 2 clean verification and record dr_resurrections == 1.
            let (outcome, receipt, session) = run_with_faults(
                "dr7-ss-in-cleanup-barrier-repaired",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    resurrect_single_step_on_resume: Some((2, 1)),
                    ..RuntimeOwnerFaults::default()
                },
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(receipt["released"], true);
            assert_eq!(receipt["phase"], "completed");
            assert_eq!(diagnostic(&receipt, "post_restore_verify_passes"), 2);
            assert_eq!(diagnostic(&receipt, "dr_resurrections"), 1);
            assert!(!session.owner.attached);
            assert_eq!(session.owner.detach_attempts, 1);

            // 2. Persistent resurrection firing inside cleanup_barrier on every
            //    pass including final_pass (pass 3): must fail closed with
            //    HookRestoreUnverified, keep debugger attached, and record all 3 hits.
            let (outcome, receipt, session) = run_with_faults(
                "dr7-ss-in-cleanup-barrier-final-pass",
                DispatchWindow::PRODUCT,
                Script::BurstThenEntryThenAck(2),
                false,
                RuntimeOwnerFaults {
                    resurrect_single_step_on_resume: Some((2, 99)),
                    ..RuntimeOwnerFaults::default()
                },
            );
            let error = outcome.expect_err("final-pass resurrected single-step must fail closed");
            assert!(
                error.message().contains("cleanup is unresolved"),
                "{error:?}"
            );
            assert_eq!(receipt["released"], false);
            assert_eq!(receipt["phase"], "uncertain");
            assert_eq!(diagnostic(&receipt, "post_restore_verify_passes"), 3);
            assert_eq!(diagnostic(&receipt, "dr_resurrections"), 3);
            assert!(session.owner.attached);
            assert_eq!(session.owner.detach_attempts, 0);
            assert!(
                session.pending_owned_barrier().is_some(),
                "verify_barrier must remain pending on final-pass failure"
            );
        }

        /// Regression for NEW-LOW-1: if `clear_thread_debug_registers_now`
        /// returns `Err` for a resurrected single-step caught inside
        /// `cleanup_barrier_with_resurrections()`, the resurrection hit must
        /// still be recorded in `resurrected_hits` and propagated into
        /// `PostResumeVerifyFailure.resurrected` / `dr_resurrections`.
        #[test]
        fn cleanup_barrier_preserves_resurrection_hit_when_clear_now_fails() {
            let layout = PC_V202_LIVE_ADD_CANDIDATE;
            let entry = FIXTURE_BASE + layout.dispatch_rva;
            let ack = entry + 7;

            let expected_hit = ResurrectedThread {
                tid: 2,
                instance: 1,
                dr0: entry,
                dr1: ack,
                dr7: 0x405,
            };

            // 1. Direct `cleanup_barrier_with_resurrections()` call: clear failure
            //    must still leave the hit recorded in `resurrected_hits`.
            let inventory = InventoryFixture::new_for_layout(
                crate::mutation::inventory::PC_V202_INVENTORY_LAYOUT_CANDIDATE,
                &[(4, 0x1234, 0xF00D)],
                0x3345,
                11,
            );
            let mut session = FakeDebugSession::new(&inventory);
            session.attach().expect("attach");
            session.contexts.insert(
                2,
                ThreadContext {
                    rip: entry,
                    rsp: 0x1000_0008,
                    eflags: 0x202,
                    ..ThreadContext::default()
                },
            );
            session.events.push_back(thread_event(1));
            let create = session.wait(0).expect("wait create").expect("create event");
            session
                .adopt_thread(2, create.thread_handle.expect("handle"))
                .expect("adopt");
            session.arm_thread(2, entry, ack).expect("arm");
            session.resume(&create, true).expect("resume create");

            // Restore tid 2 cleanly, then resurrect its DR0/DR1/DR7 and queue
            // its EXCEPTION_SINGLE_STEP with an injected clear_now readback error.
            {
                let live = session.owner.threads.get_mut(&2).expect("tid 2");
                live.cleanup_state = "original_restored";
                live.restored = true;
                live.current_debug = [entry, ack, 0, 0, 0xFFFF_0FF0, 0x405];
            }
            {
                let ctx = session.contexts.get_mut(&2).expect("ctx 2");
                ctx.rip = entry;
                ctx.dr0 = entry;
                ctx.dr1 = ack;
                ctx.dr6 = 0xFFFF_0FF0;
                ctx.dr7 = 0x405;
            }
            session.events.push_back(step_event(2));
            session.owner.faults.readback_mismatch_tid = Some(2);

            let mut diag = DispatchDiagnostics::default();
            let mut resurrected_hits = Vec::new();
            let err =
                cleanup_barrier_with_resurrections(&mut session, &mut diag, &mut resurrected_hits)
                    .expect_err("clear_thread_debug_registers_now error must propagate");
            assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
            assert_eq!(resurrected_hits, vec![expected_hit]);
            assert!(session.pending_owned_single_step_cleared);

            // 2. End-to-end `verify_post_resume_debug_registers()`: the failing hit
            //    must propagate into `PostResumeVerifyFailure.resurrected` and
            //    `diagnostics.dr_resurrections`.
            let mut verify_session = FakeDebugSession::new(&inventory);
            verify_session.attach().expect("attach");
            verify_session.contexts.insert(
                2,
                ThreadContext {
                    rip: entry,
                    rsp: 0x1000_0008,
                    eflags: 0x202,
                    ..ThreadContext::default()
                },
            );
            verify_session.events.push_back(thread_event(1));
            let create = verify_session
                .wait(0)
                .expect("wait create")
                .expect("create event");
            verify_session
                .adopt_thread(2, create.thread_handle.expect("handle"))
                .expect("adopt");
            verify_session.arm_thread(2, entry, ack).expect("arm");
            verify_session.resume(&create, true).expect("resume create");

            let mut verify_diag = DispatchDiagnostics::default();
            let initial_barrier =
                cleanup_barrier(&mut verify_session, &mut verify_diag).expect("initial barrier");
            verify_session.restore_threads().expect("restore threads");
            verify_session.owner.faults.resurrect_single_step_on_resume = Some((2, 1));
            verify_session.owner.faults.readback_mismatch_tid = Some(2);

            let failure = verify_post_resume_debug_registers(
                &mut verify_session,
                &mut verify_diag,
                initial_barrier,
            )
            .expect_err("clear failure inside verify cleanup barrier must fail closed");
            assert_eq!(failure.error.code(), "HOOK_RESTORE_UNVERIFIED");
            assert_eq!(failure.verification.passes, 1);
            assert_eq!(failure.verification.resurrected, vec![expected_hit]);
            assert_eq!(verify_diag.dr_resurrections, 1);
            assert!(verify_session.pending_owned_single_step_cleared);
            assert!(verify_session.owner.attached);
            assert_eq!(verify_session.owner.detach_attempts, 0);
        }
    }
}

#[cfg(windows)]
pub use windows_transport::NativeDebugTransport;

/// Test-helper-only wrapper exposing the production post-resume verification
/// barrier to `tests/runtime_owner_helper.rs`. Never compiled in product builds.
#[cfg(all(windows, feature = "test-helper"))]
pub fn verify_post_resume_for_helper(
    session: &mut crate::mutation::win_session::WindowsDebugSession,
    initial_barrier: crate::mutation::win_session::DebugEvent,
) -> Result<
    (
        crate::mutation::win_session::DebugEvent,
        u32,
        Vec<crate::mutation::win_session::ResurrectedThread>,
    ),
    RuntimeError,
> {
    let mut diagnostics = windows_transport::DispatchDiagnostics::default();
    let (barrier, verification) = windows_transport::verify_post_resume_debug_registers(
        session,
        &mut diagnostics,
        initial_barrier,
    )
    .map_err(|failure| failure.error)?;
    Ok((barrier, verification.passes, verification.resurrected))
}

#[cfg(test)]
mod pc3_binding_error_tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::mutation::native_abi::{PC_V30001_LIVE_ADD, PC_V30002_LIVE_ADD, PC_V30101_LIVE_ADD};
    use crate::pc30001::{DISPLAY, V30002_DISPLAY, V30101_DISPLAY};

    struct StubTransport {
        profile: &'static str,
        sha256: Option<String>,
    }

    impl LiveAddTransport for StubTransport {
        fn pid(&self) -> u32 {
            1
        }
        fn profile_id(&self) -> &'static str {
            self.profile
        }
        fn module_base(&mut self) -> Result<u64, RuntimeError> {
            Ok(0x0001_4000_0000)
        }
        fn creation_time(&mut self) -> Result<String, RuntimeError> {
            Ok("1".into())
        }
        fn read(&mut self, _address: u64, _size: usize) -> Result<Vec<u8>, RuntimeError> {
            Ok(Vec::new())
        }
        fn ping(&mut self) -> Result<Value, RuntimeError> {
            Ok(json!({}))
        }
        fn dispatch(
            &mut self,
            _mode: DispatchMode,
            _params: &Value,
        ) -> Result<Value, RuntimeError> {
            Ok(json!({}))
        }
        fn status(&mut self, _operation_id: &str) -> Result<Value, RuntimeError> {
            Ok(json!({}))
        }
        fn release(&mut self, _operation_id: &str) -> Result<Value, RuntimeError> {
            Ok(json!({}))
        }
        fn operation_known(&mut self, _operation_id: &str) -> bool {
            false
        }
        fn safe_to_shutdown(&mut self) -> bool {
            true
        }
        fn owner_retained(&mut self) -> bool {
            false
        }
        fn executable_sha256(&mut self) -> Result<Option<String>, RuntimeError> {
            Ok(self.sha256.clone())
        }
    }

    #[test]
    fn pc3_binding_refusal_messages_report_exact_version() {
        for (layout, display, expected_label) in [
            (PC_V30001_LIVE_ADD, DISPLAY, "PC 3.00.01"),
            (PC_V30002_LIVE_ADD, V30002_DISPLAY, V30002_DISPLAY),
            (PC_V30101_LIVE_ADD, V30101_DISPLAY, V30101_DISPLAY),
        ] {
            let mut hash_exec = NativeLiveAddExecutor::new(
                StubTransport {
                    profile: layout.profile_id,
                    sha256: Some("0".repeat(64)),
                },
                layout,
                display,
            );
            let err = hash_exec.require_accepted_binding().unwrap_err();
            assert_eq!(
                err.to_string(),
                format!("{expected_label} executable hash mismatch")
            );

            let mut profile_exec = NativeLiveAddExecutor::new(
                StubTransport {
                    profile: "wrong-profile",
                    sha256: Some("0".repeat(64)),
                },
                layout,
                display,
            );
            let err = profile_exec.require_accepted_binding().unwrap_err();
            assert_eq!(
                err.to_string(),
                format!("{expected_label} live addition requires the pinned ABI and transport")
            );
        }
    }
}
