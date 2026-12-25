//! The two real Windows process views the native executor and the batch oracle
//! drive, behind neutral traits so the state machines stay portable.
//!
//! Port of `windows_debug_session.WindowsDebug` (the live-add path) and of the
//! `NativeBatchOracle` process surface (the batch path). Both open the target
//! with [`crate::mutation::native_abi::RUNTIME_ACCESS`], which is the exact mask
//! the shipped code uses for them: `PROCESS_CREATE_THREAD` is present only
//! because `DebugBreakProcess` and `CreateRemoteThread` need it, and neither
//! `PROCESS_ALL_ACCESS` nor any lifecycle right is ever requested.
//!
//! Nothing here decides *whether* to act. The executor and the oracle own the
//! admission, identity and receipt rules; this module is the syscall binding and
//! refuses to invent policy.

use crate::error::RuntimeError;

/// One neutral debug event, decoded from `DEBUG_EVENT`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DebugEvent {
    /// `dwDebugEventCode`.
    pub code: u32,
    pub pid: u32,
    pub tid: u32,
    /// `EXCEPTION_DEBUG_EVENT`: the exception code, e.g. `0x80000003`.
    pub exception_code: Option<i32>,
    /// `EXCEPTION_DEBUG_EVENT`: the faulting instruction address (`ExceptionAddress`).
    pub exception_address: Option<u64>,
    /// `CREATE_THREAD_DEBUG_EVENT` / `CREATE_PROCESS_DEBUG_EVENT`.
    pub thread_handle: Option<u64>,
    /// `CREATE_PROCESS_DEBUG_EVENT`.
    pub process_handle: Option<u64>,
    /// `EXIT_PROCESS_DEBUG_EVENT` / `EXIT_THREAD_DEBUG_EVENT`.
    pub exit_code: Option<u32>,
}

impl DebugEvent {
    /// `windows_debug_session`'s `event.code == 1`.
    pub fn is_exception(&self) -> bool {
        self.code == 1
    }

    pub fn is_create_thread(&self) -> bool {
        self.code == 2
    }

    pub fn is_create_process(&self) -> bool {
        self.code == 3
    }

    pub fn is_exit_thread(&self) -> bool {
        self.code == 4
    }

    pub fn is_exit_process(&self) -> bool {
        self.code == 5
    }

    pub fn is_load_dll(&self) -> bool {
        self.code == 6
    }
}

/// `STATUS_BREAKPOINT` / `STATUS_SINGLE_STEP`: the two hardware-breakpoint
/// stops the live-add shim arms and acknowledges.
pub const EXCEPTION_BREAKPOINT: i32 = 0x8000_0003u32 as i32;
pub const EXCEPTION_SINGLE_STEP: i32 = 0x8000_0004u32 as i32;
/// `DBG_CONTINUE`.
pub const DBG_CONTINUE: u32 = 0x0001_0002;
/// `DBG_EXCEPTION_NOT_HANDLED`.
pub const DBG_EXCEPTION_NOT_HANDLED: u32 = 0x8001_0001;

/// The general-purpose and debug state the shim reads and restores.
///
/// Field order and names follow the shipped `registers(context)` view so the
/// ported `dispatch_evidence.verify_dispatch` consumes exactly the same keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThreadContext {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub rsp: u64,
    pub rip: u64,
    pub eflags: u64,
    pub dr0: u64,
    pub dr1: u64,
    pub dr2: u64,
    pub dr3: u64,
    pub dr6: u64,
    pub dr7: u64,
}

impl ThreadContext {
    /// The `registers(context)` mapping the dispatch evidence verifier reads.
    pub fn registers(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut map = serde_json::Map::new();
        for (name, value) in [
            ("RAX", self.rax),
            ("RBX", self.rbx),
            ("RCX", self.rcx),
            ("RDX", self.rdx),
            ("RSI", self.rsi),
            ("RDI", self.rdi),
            ("RBP", self.rbp),
            ("R8", self.r8),
            ("R9", self.r9),
            ("R10", self.r10),
            ("R11", self.r11),
            ("R12", self.r12),
            ("R13", self.r13),
            ("R14", self.r14),
            ("R15", self.r15),
            ("RSP", self.rsp),
            ("RIP", self.rip),
            ("EFLAGS", self.eflags),
        ] {
            map.insert(name.to_string(), serde_json::json!(value));
        }
        map
    }
}

/// The live-add debugger view `NativeLiveAddTransport._run` drives.
///
/// `arm_thread` is the only place a hardware breakpoint is written, and it only
/// ever writes the entry/acknowledgement pair the caller already resolved.
pub trait DebugSession {
    fn pid(&self) -> u32;

    fn creation_time(&mut self) -> Result<String, RuntimeError>;

    fn module_base(&mut self) -> Result<u64, RuntimeError>;

    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError>;

    fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError>;

    fn allocate(&mut self, size: usize) -> Result<u64, RuntimeError>;

    fn free(&mut self, address: u64) -> Result<(), RuntimeError>;

    /// `FlushInstructionCache` over the bytes just written.
    fn flush_instruction_cache(&mut self, address: u64, size: usize) -> Result<(), RuntimeError>;

    /// `DebugActiveProcess` plus `DebugSetProcessKillOnExit(false)`.
    fn attach(&mut self) -> Result<(), RuntimeError>;

    fn attached(&self) -> bool;

    /// `DebugActiveProcessStop`; a no-op when this view is not attached.
    fn detach(&mut self) -> Result<(), RuntimeError>;

    fn wait(&mut self, milliseconds: u32) -> Result<Option<DebugEvent>, RuntimeError>;

    fn resume(&mut self, event: &DebugEvent, handled: bool) -> Result<(), RuntimeError>;

    fn context(&mut self, tid: u32) -> Result<ThreadContext, RuntimeError>;

    fn set_context(&mut self, tid: u32, context: &ThreadContext) -> Result<(), RuntimeError>;

    /// Register a thread handle delivered by a create event.
    fn adopt_thread(&mut self, tid: u32, handle: u64) -> Result<(), RuntimeError>;

    /// `arm_thread`: Dr0 = entry, Dr1 = acknowledgement, `Dr7 = (Dr7 &
    /// ~0xFFFF00FF) | 5`.
    fn arm_thread(
        &mut self,
        tid: u32,
        entry: u64,
        acknowledgement: u64,
    ) -> Result<(), RuntimeError>;

    /// Restore every adopted thread's debug registers and drop the record.
    fn restore_threads(&mut self) -> Result<(), RuntimeError>;

    /// `Ok(true)` only when every adopted thread handle is signalled.
    fn all_threads_exited(&mut self) -> Result<bool, RuntimeError>;

    /// A thread terminated without an exit event must not be written again.
    fn thread_signalled(&mut self, tid: u32) -> Result<bool, RuntimeError>;

    fn debug_break(&mut self) -> Result<(), RuntimeError>;
}

/// Win32 memory constants used for committed writable stack headroom verification.
pub const STACK_MEM_COMMIT: u32 = 0x1000;
pub const STACK_PAGE_READWRITE: u32 = 0x04;
pub const STACK_PAGE_GUARD: u32 = 0x100;
pub const STACK_PAGE_NOACCESS: u32 = 0x01;

/// Windows SDK `winnt.h` AMD64 `CONTEXT` flag constants.
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_AMD64: u32 = 0x0010_0000u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_CONTROL: u32 = CONTEXT_AMD64 | 0x0000_0001u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_INTEGER: u32 = CONTEXT_AMD64 | 0x0000_0002u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_SEGMENTS: u32 = CONTEXT_AMD64 | 0x0000_0004u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_FLOATING_POINT: u32 = CONTEXT_AMD64 | 0x0000_0008u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_DEBUG_REGISTERS: u32 = CONTEXT_AMD64 | 0x0000_0010u32;
#[cfg(any(windows, test))]
pub(crate) const CONTEXT_ALL_AMD64: u32 = CONTEXT_CONTROL
    | CONTEXT_INTEGER
    | CONTEXT_SEGMENTS
    | CONTEXT_FLOATING_POINT
    | CONTEXT_DEBUG_REGISTERS;

/// Verify that hardware debug registers read back after restoration match the
/// saved baseline, ignoring architectural reserved-1 bits in `DR6` and `DR7`
/// (`DR7` bit 10 `0x400`, `DR6` reserved bits outside `0xE00F`).
pub(crate) fn debug_registers_restored(saved: [u64; 6], actual: [u64; 6]) -> bool {
    actual[0] == saved[0]
        && actual[1] == saved[1]
        && actual[2] == saved[2]
        && actual[3] == saved[3]
        && (actual[4] & 0xE00F) == (saved[4] & 0xE00F)
        && (actual[5] & 0xFFFF_00FF) == (saved[5] & 0xFFFF_00FF)
}

/// One live thread whose hardware debug registers were observed active after a
/// post-restore resume (e.g. resurrected by `KiInitializeUserApc -> NtContinue`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResurrectedThread {
    pub tid: u32,
    pub instance: u64,
    pub dr0: u64,
    pub dr1: u64,
    pub dr7: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PostResumeVerifyOutcome {
    Clean,
    Repaired(Vec<ResurrectedThread>),
}

/// One virtual memory region returned by `VirtualQueryEx` (or an offline fixture)
/// for stack headroom and guard-page validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackRegionProbe {
    pub base: u64,
    pub size: u64,
    pub state: u32,
    pub protect: u32,
}

pub(crate) fn stack_region_is_committed_writable(region: StackRegionProbe) -> bool {
    region.size > 0
        && region.state == STACK_MEM_COMMIT
        && (region.protect & STACK_PAGE_GUARD) == 0
        && (region.protect & STACK_PAGE_NOACCESS) == 0
        && (region.protect & 0xFF) == STACK_PAGE_READWRITE
}

/// Verify that `[rsp - required_below, rsp + required_above)` is contiguously
/// covered by committed, writable, non-guard memory regions.
#[cfg(any(test, feature = "test-fake"))]
pub(crate) fn verify_stack_headroom_regions(
    rsp: u64,
    required_below: u64,
    required_above: u64,
    regions: &[StackRegionProbe],
) -> bool {
    let (Some(low), Some(high)) = (
        rsp.checked_sub(required_below),
        rsp.checked_add(required_above),
    ) else {
        return false;
    };
    if low >= high {
        return false;
    }
    let mut cursor = low;
    for _ in 0..64 {
        if cursor >= high {
            return true;
        }
        let Some(region) = regions.iter().copied().find(|r| {
            r.base <= cursor && r.base.checked_add(r.size).is_some_and(|end| end > cursor)
        }) else {
            return false;
        };
        if !stack_region_is_committed_writable(region) {
            return false;
        }
        let Some(end) = region.base.checked_add(region.size) else {
            return false;
        };
        if end <= cursor {
            return false;
        }
        cursor = end.min(high);
    }
    cursor >= high
}

/// Per-instance cleanup accounting for every armed `(tid, instance)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadRestoreAccounting {
    pub armed_tids: Vec<(u32, u64)>,
    pub restored_tids: Vec<(u32, u64)>,
    pub exited_tids: Vec<(u32, u64)>,
    pub unresolved_tids: Vec<(u32, u64)>,
}

impl ThreadRestoreAccounting {
    pub(crate) fn from_snapshot(snapshot: &RuntimeOwnerSnapshot) -> Self {
        let mut out = Self::default();
        for thread in &snapshot.threads {
            if !thread.was_armed {
                continue;
            }
            let id = (thread.tid, thread.instance);
            out.armed_tids.push(id);
            match thread.cleanup_state {
                "original_restored" => out.restored_tids.push(id),
                "exited" | "handle_reused" => out.exited_tids.push(id),
                _ => out.unresolved_tids.push(id),
            }
        }
        out.armed_tids.sort_unstable();
        out.restored_tids.sort_unstable();
        out.exited_tids.sort_unstable();
        out.unresolved_tids.sort_unstable();
        out
    }

    pub fn is_complete(&self) -> bool {
        self.unresolved_tids.is_empty()
            && self.restored_tids.len() + self.exited_tids.len() == self.armed_tids.len()
    }
}

/// One test/report view of a debugger-owned thread instance.
///
/// Crate-private so the public `DebugSession` ABI stays unchanged while the
/// executor and its injected fake share one explicit ownership protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerThreadSnapshot {
    pub tid: u32,
    pub instance: u64,
    pub handle: u64,
    pub handle_provenance: &'static str,
    pub run_state: &'static str,
    pub cleanup_state: &'static str,
    pub was_armed: bool,
    pub error: Option<String>,
}

/// Independent debugger and per-thread cleanup facts for one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuntimeOwnerSnapshot {
    pub debugger_state: &'static str,
    pub threads: Vec<OwnerThreadSnapshot>,
}

/// Internal extension implemented by the real Windows binding and strict fake.
/// It adds reporting only; event/context operations remain on the unchanged
/// public `DebugSession` trait.
pub(crate) trait RuntimeOwnerSession: DebugSession {
    /// Request the explicit stop event used by cleanup. This is separate from
    /// operational nudges so fakes can model both without inventing barriers.
    fn begin_cleanup_barrier(&mut self) -> Result<(), RuntimeError>;

    fn runtime_owner_snapshot(&self) -> RuntimeOwnerSnapshot;

    /// Check that `[rsp - required_below, rsp + required_above)` lies entirely
    /// in committed, writable, non-guard memory before redirecting execution.
    fn has_writable_stack_headroom(
        &mut self,
        rsp: u64,
        required_below: u64,
        required_above: u64,
    ) -> Result<bool, RuntimeError>;

    /// Return true only for a breakpoint exception whose process and faulting
    /// address belong to a debugger-owned break (e.g., `ntdll!DbgBreakPoint`).
    fn is_owned_breakpoint(&self, event: &DebugEvent) -> bool;

    /// The `(entry, acknowledgement)` hardware breakpoint pair armed by this session.
    fn armed_breakpoints(&self) -> Option<(u64, u64)>;

    /// Return true only when `event.tid` is a stopped, armed instance whose
    /// debug registers and RIP match the session's armed entry/ack breakpoints.
    fn is_owned_single_step(&self, tid: u32, context: &ThreadContext) -> bool {
        let which = context.dr6 & 0xe00f;
        self.stopped_instance(tid).is_some()
            && self.armed_breakpoints().is_some_and(|(entry, ack)| {
                context.dr0 == entry
                    && context.dr1 == ack
                    && context.dr7 & 0xffff_00ff == 5
                    && ((which == 1 && context.rip == entry) || (which == 2 && context.rip == ack))
            })
    }

    fn stopped_instance(&self, tid: u32) -> Option<u64> {
        let snapshot = self.runtime_owner_snapshot();
        let mut matching = snapshot
            .threads
            .iter()
            .filter(|t| t.tid == tid && t.run_state == "stopped" && t.cleanup_state == "armed");
        let id = matching.next()?.instance;
        matching.next().is_none().then_some(id)
    }

    fn stopped_armed_or_resurrected_instance(&self, tid: u32) -> Option<u64> {
        let snapshot = self.runtime_owner_snapshot();
        let mut matching = snapshot.threads.iter().filter(|t| {
            t.tid == tid
                && t.run_state == "stopped"
                && t.was_armed
                && matches!(
                    t.cleanup_state,
                    "armed" | "original_restored" | "restore_failed"
                )
        });
        let id = matching.next()?.instance;
        matching.next().is_none().then_some(id)
    }

    /// Return the stopped instance if `tid` was armed by this session and its
    /// debug registers and RIP match our armed entry/ack breakpoints (whether
    /// currently armed, resurrected via `NtContinue` after restore, or left
    /// armed after a failed restore).
    fn resurrected_or_owned_single_step_instance(
        &self,
        tid: u32,
        context: &ThreadContext,
    ) -> Option<u64> {
        let which = context.dr6 & 0xe00f;
        let matches_hw = self.armed_breakpoints().is_some_and(|(entry, ack)| {
            context.dr0 == entry
                && context.dr1 == ack
                && context.dr7 & 0xffff_00ff == 5
                && ((which == 1 && context.rip == entry) || (which == 2 && context.rip == ack))
        });
        if !matches_hw {
            return None;
        }
        self.stopped_armed_or_resurrected_instance(tid)
    }

    /// Return the currently pending debug event when the target is already
    /// frozen at a debugger-owned breakpoint barrier.
    fn pending_owned_barrier(&self) -> Option<DebugEvent>;

    /// True iff any owned or retired thread in this session was armed.
    fn has_any_armed_history(&self) -> bool;

    /// Quiescence duration pumped between post-restore resume and the next
    /// verification barrier (`20 ms` on Windows, `0` on deterministic fakes).
    fn post_restore_quiesce_window(&self) -> std::time::Duration;

    /// Disarm every armed thread other than `keep_tid` at the current stop
    /// using debug-register-only writes with immediate readback verification.
    fn disarm_other_threads(&mut self, keep_tid: u32) -> Result<(), RuntimeError>;

    /// Verify at an owned process-freezing barrier that every live previously
    /// armed thread still reads back its original debug registers. When
    /// `final_pass` is false, any resurrected thread is re-cleared and reported
    /// in `Repaired`; when `final_pass` is true, any dirty thread fails closed.
    fn verify_debug_registers_clean(
        &mut self,
        final_pass: bool,
    ) -> Result<PostResumeVerifyOutcome, RuntimeError>;

    /// Immediately restore `tid`'s saved debug registers at the current stop
    /// (used if a resurrected owned `EXCEPTION_SINGLE_STEP` fires during
    /// post-resume quiesce).
    fn clear_thread_debug_registers_now(&mut self, tid: u32) -> Result<(), RuntimeError>;
}

/// Return true when `set_context` clears the owned hardware-breakpoint `DR6`
/// status bits and sets `EFLAGS.RF` for the currently pending
/// `EXCEPTION_SINGLE_STEP` on `tid` (whether currently armed, resurrected via
/// `NtContinue`, or left armed after `restore_failed`).
pub(crate) fn clears_owned_single_step<S: RuntimeOwnerSession + ?Sized>(
    session: &S,
    pending_event: Option<&DebugEvent>,
    tid: u32,
    previous: Option<&ThreadContext>,
    context: &ThreadContext,
) -> bool {
    let pending_single_step = pending_event.is_some_and(|event| {
        event.tid == tid
            && event.is_exception()
            && event.exception_code == Some(EXCEPTION_SINGLE_STEP)
    });
    if !pending_single_step {
        return false;
    }
    let Some((entry, ack)) = session.armed_breakpoints() else {
        return false;
    };
    let hardware_cleared = context.dr0 == entry
        && context.dr1 == ack
        && context.dr7 & 0xffff_00ff == 5
        && context.dr6 & 0xe00f == 0
        && context.eflags & 0x10000 != 0;
    if !hardware_cleared {
        return false;
    }
    if let Some(prev) = previous {
        return session.is_owned_single_step(tid, prev)
            || session
                .resurrected_or_owned_single_step_instance(tid, prev)
                .is_some();
    }
    (context.rip == entry || context.rip == ack)
        && session.stopped_armed_or_resurrected_instance(tid).is_some()
}

/// Rebase local `ntdll.dll` breakpoint export addresses into the target
/// process's `ntdll.dll` module range, failing closed on invalid ranges,
/// underflow/overflow, out-of-range offsets, or an empty result.
#[cfg(any(windows, test))]
pub(crate) fn rebase_owned_break_addresses(
    local_base: u64,
    local_symbols: &[u64],
    target_base: u64,
    target_size: u64,
) -> Result<Vec<u64>, RuntimeError> {
    if local_base == 0 || target_base == 0 || target_size == 0 {
        return Err(RuntimeError::NativeDispatch {
            detail: "Invalid ntdll.dll module range for debugger breakpoint ownership".to_string(),
        });
    }
    let mut addresses = Vec::new();
    for &symbol in local_symbols {
        let Some(offset) = symbol.checked_sub(local_base) else {
            continue;
        };
        if offset >= target_size {
            continue;
        }
        let Some(rebased) = target_base.checked_add(offset) else {
            continue;
        };
        if !addresses.contains(&rebased) {
            addresses.push(rebased);
        }
    }
    if addresses.is_empty() {
        return Err(RuntimeError::NativeDispatch {
            detail: "Could not resolve any owned ntdll.dll breakpoint address in target process"
                .to_string(),
        });
    }
    Ok(addresses)
}

/// The batch-oracle process surface (`NativeBatchOracle`).
pub trait RemoteSession {
    fn pid(&self) -> u32;

    /// Process birth from the actual handle used for reads and native calls.
    /// Adapters without that evidence cannot enter the production bound oracle.
    fn creation_filetime(&self) -> Result<u64, RuntimeError> {
        Err(RuntimeError::OracleRejected {
            detail: "The remote session cannot prove its process creation identity".to_string(),
        })
    }

    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError>;

    fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError>;

    fn allocate(&mut self, size: usize) -> Result<u64, RuntimeError>;

    fn free(&mut self, address: u64) -> Result<(), RuntimeError>;

    /// `CreateRemoteThread` at `start`, returning the thread handle.
    fn create_remote_thread(&mut self, start: u64) -> Result<u64, RuntimeError>;

    /// `WaitForSingleObject(thread, milliseconds)`.
    fn wait_thread(&mut self, thread: u64, milliseconds: u32) -> Result<u32, RuntimeError>;

    fn thread_exit_code(&mut self, thread: u64) -> Result<u32, RuntimeError>;

    fn close_thread(&mut self, thread: u64);

    /// Release this view's own process handle without touching the target.
    fn close(&mut self);
}

/// `WAIT_OBJECT_0`.
pub const WAIT_OBJECT_0: u32 = 0;
/// `WAIT_INFINITE`.
pub const WAIT_INFINITE: u32 = 0xFFFF_FFFF;
/// `WAIT_FAILED`.
pub const WAIT_FAILED: u32 = 0xFFFF_FFFF;

/// The two OS observations that decide whether a recorded handle still owns
/// its thread instance.
///
/// A numeric Win32 handle value is not thread identity. The system closes the
/// handle it supplied with `EXIT_THREAD` once the debugger continues that
/// event, and it may hand the same value to a later thread, so nothing here may
/// be concluded from the value. Ownership is therefore decided from the
/// instance the value names now, and only from an observation that actually
/// succeeded.
///
/// A failed wait is an *observation* failure, not a lifecycle fact. Microsoft
/// documents `WAIT_FAILED` as the wait itself failing and requiring
/// `GetLastError`; it is explicitly not the thread terminated
/// (`WaitForSingleObject`, "Return value"). Because the wait failed there is no
/// signal evidence at all, so the caller may conclude neither "still owns" nor
/// "no longer owns" and the record must stay unresolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordedHandleObservation {
    /// `WaitForSingleObject(recorded_handle, 0)`.
    pub wait_result: u32,
    /// Whether the wait succeeded and produced a real signal observation. Only
    /// `WAIT_OBJECT_0` (signalled) and `WAIT_TIMEOUT` (still running) are
    /// observations; a failed wait carries none of the documented wait values
    /// and must never be compared as if one of them.
    pub wait_observed: bool,
    /// `GetThreadId(recorded_handle)` when it was queried, and `None` when the
    /// query failed or could not be run on this observation.
    pub handle_thread_id: Option<u32>,
    /// `GetLastError()` read immediately after a failed wait, and `0` for an
    /// observation that produced a real signal. The failure code is part of the
    /// evidence, and the thread's last-error slot is not stable: any later
    /// successful call may leave a different value there, so the code has to be
    /// captured at the observation rather than re-read when it is reported.
    pub wait_last_error: u32,
    /// `GetLastError()` read immediately after `GetThreadId` returned zero.
    /// A running wait result does not restore handle authority when this query
    /// fails: liveness and instance identity are separate facts.
    pub identity_last_error: u32,
}

/// Whether a recorded thread instance still owns its numeric handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordedInstanceState {
    /// The handle still names the recorded thread, which is still alive: a
    /// genuine duplicate adoption.
    Live,
    /// The handle is closed, the thread terminated, or the value now names a
    /// different thread. The record no longer owns the value and must never be
    /// written through it again.
    Stale,
    /// The OS could not be observed: the wait failed, so there is neither a
    /// signal nor a liveness answer. The record keeps ownership and stays
    /// unresolved: a failed observation is not a termination proof, is not
    /// evidence that the record no longer owns its value, and must never settle
    /// its cleanup obligation.
    Unobserved,
}

/// Decide whether one recorded instance still owns its numeric handle.
///
/// The numeric value is deliberately not an input: it can be reused, so only
/// the instance the handle names can prove ownership, and that proof exists
/// only for an observation the OS actually produced.
pub(crate) fn recorded_instance_state(
    recorded_tid: u32,
    observation: RecordedHandleObservation,
) -> RecordedInstanceState {
    if !observation.wait_observed {
        // `WAIT_FAILED`: the wait itself failed. This is an observation
        // failure, so the record is unresolved rather than retired.
        return RecordedInstanceState::Unobserved;
    }
    match observation.wait_result {
        // The thread terminated. A terminated thread has no live debug state
        // and the handle it left behind is not evidence of ownership.
        WAIT_OBJECT_0 => RecordedInstanceState::Stale,
        // `WAIT_TIMEOUT` (and any other documented running value): the thread
        // is still running. Only a *successful* `GetThreadId` adds identity:
        // the same thread keeps ownership, a different thread proves the value
        // was reused, and a failed query proves nothing either way.
        _ => match observation.handle_thread_id {
            None => RecordedInstanceState::Unobserved,
            Some(handle_tid) if handle_tid == recorded_tid => RecordedInstanceState::Live,
            // The numeric value was handed to a different thread.
            Some(_) => RecordedInstanceState::Stale,
        },
    }
}

/// One recorded instance as the create-event admission rule sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordedInstance {
    pub tid: u32,
    pub instance: u64,
    pub handle_value: u64,
    pub state: RecordedInstanceState,
}

/// The admission decision for one create event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Adoption {
    /// Adopt the event after retiring these record indexes.
    Adopt { stale: Vec<usize> },
    /// A live instance already owns the tid; the event is a duplicate.
    Duplicate { tid: u32, instance: u64 },
    /// A record the OS could not be observed for might still own the tid or the
    /// value. The event is refused and the record keeps its ownership, because
    /// retirement requires evidence and a failed wait is not evidence.
    Unresolved { tid: u32, instance: u64 },
}

/// Resolve one create event against the recorded instances.
///
/// A record only blocks the event when the OS still reports it as the live
/// thread that owns its tid. Every other conflicting record is stale: its
/// numeric value was closed or reused, so it is retired and the value is free
/// for the new instance.
pub(crate) fn resolve_adoption(records: &[RecordedInstance], tid: u32, handle: u64) -> Adoption {
    let mut stale = Vec::new();
    for (index, record) in records.iter().enumerate() {
        if record.tid != tid && record.handle_value != handle {
            continue;
        }
        if record.state == RecordedInstanceState::Live {
            return Adoption::Duplicate {
                tid: record.tid,
                instance: record.instance,
            };
        }
        if record.state == RecordedInstanceState::Unobserved {
            // A failed observation is not a stale value. The record's ownership
            // is unknown, so the new event may not take the value it might
            // still hold. The event is refused rather than the record retired,
            // which keeps every unresolved thread instance visible to the
            // caller instead of silently dropping a live one.
            return Adoption::Unresolved {
                tid: record.tid,
                instance: record.instance,
            };
        }
        stale.push(index);
    }
    Adoption::Adopt { stale }
}

#[cfg(windows)]
mod windows_impl {
    use super::{
        debug_registers_restored, recorded_instance_state, resolve_adoption,
        stack_region_is_committed_writable, Adoption, DebugEvent, DebugSession,
        OwnerThreadSnapshot, PostResumeVerifyOutcome, RecordedHandleObservation, RecordedInstance,
        RecordedInstanceState, RemoteSession, ResurrectedThread, RuntimeOwnerSession,
        RuntimeOwnerSnapshot, StackRegionProbe, ThreadContext, CONTEXT_ALL_AMD64,
        CONTEXT_DEBUG_REGISTERS, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, WAIT_FAILED,
    };
    use crate::error::RuntimeError;
    use crate::mutation::native_abi::{
        MEM_COMMIT_RESERVE, MEM_RELEASE, PAGE_EXECUTE_READWRITE, RUNTIME_ACCESS,
    };
    // The module-level access constant is imported so the audit can see which
    // module claims it, and re-exported for the executor's own use.
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{
        CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_SAME_ACCESS, FILETIME, HANDLE,
        INVALID_HANDLE_VALUE, NTSTATUS,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::{
        ContinueDebugEvent, DebugActiveProcess, DebugActiveProcessStop, DebugBreakProcess,
        DebugSetProcessKillOnExit, FlushInstructionCache, GetThreadContext, ReadProcessMemory,
        SetThreadContext, WaitForDebugEvent, CONTEXT, DEBUG_EVENT, EXCEPTION_DEBUG_EVENT,
    };
    use windows_sys::Win32::System::Memory::{
        VirtualAllocEx, VirtualFreeEx, VirtualQueryEx, MEMORY_BASIC_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::{
        CreateRemoteThread, GetCurrentProcess, GetExitCodeThread, GetProcessTimes, GetThreadId,
        OpenProcess, ResumeThread, SuspendThread, WaitForSingleObject,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(module_name: *const std::ffi::c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const std::ffi::c_char) -> *mut c_void;
    }

    fn resolve_owned_break_addresses(pid: u32, process: HANDLE) -> Result<Vec<u64>, RuntimeError> {
        let target_ntdll = crate::platform::module_range(pid, "ntdll.dll")?;
        let module = unsafe { GetModuleHandleA(c"ntdll.dll".as_ptr()) };
        if module.is_null() {
            return Err(RuntimeError::NativeDispatch {
                detail: "GetModuleHandleA(ntdll.dll) returned null".to_string(),
            });
        }
        let mut local_symbols = Vec::new();
        for symbol in [c"DbgBreakPoint", c"DbgUserBreakPoint"] {
            let ptr = unsafe { GetProcAddress(module, symbol.as_ptr()) };
            if !ptr.is_null() {
                local_symbols.push(ptr as u64);
            }
        }
        let candidates = super::rebase_owned_break_addresses(
            module as u64,
            &local_symbols,
            target_ntdll.base,
            target_ntdll.size,
        )?;
        let mut verified = Vec::new();
        for addr in candidates {
            let mut byte = [0u8; 1];
            let mut transferred: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(
                    process,
                    addr as *const c_void,
                    byte.as_mut_ptr() as *mut c_void,
                    1,
                    &mut transferred,
                )
            };
            if ok != 0 && transferred == 1 && byte[0] == 0xCC {
                verified.push(addr);
            }
        }
        if verified.is_empty() {
            return Err(RuntimeError::NativeDispatch {
                detail: "Resolved target ntdll.dll breakpoint addresses do not contain int3 (0xCC)"
                    .to_string(),
            });
        }
        Ok(verified)
    }

    /// `DebugActiveProcess` is not a right, but the mask the shipped debug view
    /// opens with is the same one the oracle uses.
    pub const LIVE_ADD_ACCESS: u32 = RUNTIME_ACCESS;

    fn last_error() -> u32 {
        unsafe { GetLastError() }
    }

    fn process_birth(pid: u32, process: HANDLE) -> Result<u64, RuntimeError> {
        let zero = || FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut created = zero();
        let mut exited = zero();
        let mut kernel = zero();
        let mut user = zero();
        if unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }
            == 0
        {
            return Err(RuntimeError::ProcessQuery {
                pid,
                code: last_error(),
                detail: "GetProcessTimes",
            });
        }
        Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    fn failed(detail: &'static str, code: u32) -> RuntimeError {
        RuntimeError::ProcessQuery {
            pid: 0,
            code,
            detail,
        }
    }

    /// The observation seam: which numeric handle value the wait must be made to
    /// fail for, so a test can create a genuine `WAIT_FAILED` from the real
    /// binding instead of injecting a finished snapshot.
    ///
    /// Empty in the product build and in every shipped test, so the real
    /// `WaitForSingleObject` result is the only input. Under `test-observation`
    /// exactly one handle value can have its wait redirected. The independent
    /// identity-query seam below can redirect `GetThreadId`; context calls and
    /// retire decisions still run on the real handle.
    #[cfg(feature = "test-observation")]
    static UNOBSERVABLE_HANDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    #[cfg(feature = "test-observation")]
    static UNIDENTIFIABLE_HANDLE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);

    #[cfg(feature = "test-observation")]
    static FORCE_STALE_DR_READBACK_HANDLE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);

    /// `WaitForSingleObject` as the binding observes it.
    fn wait_for_single_object(handle: HANDLE, milliseconds: u32) -> u32 {
        #[cfg(feature = "test-observation")]
        {
            let forced = UNOBSERVABLE_HANDLE.load(std::sync::atomic::Ordering::SeqCst);
            if forced != 0 && forced == handle as u64 {
                // A real failure result with a real error code. The mismatch is
                // exactly the shape the product must not read as a termination.
                unsafe {
                    windows_sys::Win32::Foundation::SetLastError(
                        windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE,
                    )
                };
                return WAIT_FAILED;
            }
        }
        unsafe { WaitForSingleObject(handle, milliseconds) }
    }

    /// `GetThreadId` as the binding observes it.
    fn get_thread_id(handle: HANDLE) -> u32 {
        #[cfg(feature = "test-observation")]
        {
            let forced = UNIDENTIFIABLE_HANDLE.load(std::sync::atomic::Ordering::SeqCst);
            if forced != 0 && forced == handle as u64 {
                unsafe {
                    windows_sys::Win32::Foundation::SetLastError(
                        windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE,
                    )
                };
                return 0;
            }
        }
        unsafe { GetThreadId(handle) }
    }

    /// A 64-byte aligned `CONTEXT` slot: Windows requires 16-byte alignment for
    /// `GetThreadContext`, which the natural `repr(C)` alignment does not give.
    #[repr(align(64))]
    struct AlignedContext([u8; 1280]);

    impl AlignedContext {
        fn new() -> Box<Self> {
            Box::new(Self([0u8; 1280]))
        }

        fn raw_ptr(&mut self) -> *mut CONTEXT {
            self.0.as_mut_ptr() as *mut CONTEXT
        }
    }

    /// RAII suspension guard around debug-register reads/writes on a duplicated
    /// debug-event thread handle so the target thread cannot execute concurrently
    /// even if a fake attach event did not invoke `PsSuspendProcess`.
    struct SuspendedThreadGuard {
        handle: HANDLE,
    }

    impl SuspendedThreadGuard {
        fn acquire(handle: HANDLE) -> Result<Self, u32> {
            let previous = unsafe { SuspendThread(handle) };
            if previous == u32::MAX {
                return Err(last_error());
            }
            Ok(Self { handle })
        }
    }

    impl Drop for SuspendedThreadGuard {
        fn drop(&mut self) {
            unsafe { ResumeThread(self.handle) };
        }
    }

    fn read_debug_registers(handle: HANDLE) -> Result<[u64; 6], RuntimeError> {
        let mut storage = AlignedContext::new();
        let raw = storage.raw_ptr();
        unsafe { (*raw).ContextFlags = CONTEXT_DEBUG_REGISTERS };
        if unsafe { GetThreadContext(handle, raw) } == 0 {
            return Err(failed(
                "GetThreadContext(CONTEXT_DEBUG_REGISTERS)",
                last_error(),
            ));
        }
        let context = unsafe { *raw };
        Ok([
            context.Dr0,
            context.Dr1,
            context.Dr2,
            context.Dr3,
            context.Dr6,
            context.Dr7,
        ])
    }

    fn write_debug_registers_verified_suspended(
        handle: HANDLE,
        expected: [u64; 6],
        verify_armed: bool,
    ) -> Result<[u64; 6], RuntimeError> {
        let mut storage = AlignedContext::new();
        let raw = storage.raw_ptr();
        unsafe {
            (*raw).ContextFlags = CONTEXT_DEBUG_REGISTERS;
            (*raw).Dr0 = expected[0];
            (*raw).Dr1 = expected[1];
            (*raw).Dr2 = expected[2];
            (*raw).Dr3 = expected[3];
            (*raw).Dr6 = expected[4];
            (*raw).Dr7 = expected[5];
        }
        if unsafe { SetThreadContext(handle, raw) } == 0 {
            return Err(failed(
                "SetThreadContext(CONTEXT_DEBUG_REGISTERS)",
                last_error(),
            ));
        }
        let actual = read_debug_registers(handle)?;
        #[cfg(feature = "test-observation")]
        let actual = if !verify_armed {
            let forced = FORCE_STALE_DR_READBACK_HANDLE.load(std::sync::atomic::Ordering::SeqCst);
            if forced != 0 && forced == handle as u64 {
                [0x1_0000, 0x1_0007, actual[2], actual[3], 0xFFFF_0FF0, 0x405]
            } else {
                actual
            }
        } else {
            actual
        };
        let verified = if verify_armed {
            actual[0] == expected[0]
                && actual[1] == expected[1]
                && (actual[5] & 0xFFFF_00FF) == (expected[5] & 0xFFFF_00FF)
        } else {
            debug_registers_restored(expected, actual)
        };
        if !verified {
            return Err(RuntimeError::HookRestoreUnverified {
                detail: format!(
                    "Debug register readback mismatch (expected dr0={:#x} dr1={:#x} dr6={:#x} dr7={:#x}; actual dr0={:#x} dr1={:#x} dr6={:#x} dr7={:#x})",
                    expected[0], expected[1], expected[4], expected[5],
                    actual[0], actual[1], actual[4], actual[5],
                ),
            });
        }
        Ok(actual)
    }

    fn write_debug_registers_verified(
        handle: HANDLE,
        expected: [u64; 6],
        verify_armed: bool,
    ) -> Result<[u64; 6], RuntimeError> {
        let _suspend =
            SuspendedThreadGuard::acquire(handle).map_err(|code| failed("SuspendThread", code))?;
        write_debug_registers_verified_suspended(handle, expected, verify_armed)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ThreadRunState {
        Running,
        Stopped,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum HandleProvenance {
        CreateProcessEvent,
        CreateThreadEvent,
    }

    impl HandleProvenance {
        fn label(self) -> &'static str {
            match self {
                Self::CreateProcessEvent => "create_process_event",
                Self::CreateThreadEvent => "create_thread_event",
            }
        }
    }

    struct OwnedThread {
        tid: u32,
        instance: u64,
        event_handle_value: u64,
        handle: HANDLE,
        provenance: HandleProvenance,
        run_state: ThreadRunState,
        original_debug: Option<[u64; 6]>,
        /// Retained baseline debug registers set once in `arm_thread()` so
        /// post-resume verification can check every live `was_armed` thread
        /// after `original_debug` has been cleared.
        saved_original_debug: Option<[u64; 6]>,
        cleanup_state: &'static str,
        was_armed: bool,
        /// Whether the OS observation behind this record still authorizes
        /// reading or writing through its numeric handle.
        ///
        /// A create event authorizes the handle. A failed observation withdraws
        /// that authorization, because the value may already name a different
        /// thread; only a later *successful* observation of the same instance
        /// restores it.
        handle_trusted: bool,
        error: Option<String>,
    }

    impl Drop for OwnedThread {
        fn drop(&mut self) {
            // This is our duplicate, independent of the debug event's lifetime.
            unsafe { CloseHandle(self.handle) };
        }
    }

    fn close_event_file(handle: HANDLE) {
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(handle) };
        }
    }

    fn duplicate_event_thread(handle: u64) -> Result<HANDLE, RuntimeError> {
        let process = unsafe { GetCurrentProcess() };
        let mut owned = std::ptr::null_mut();
        if unsafe {
            DuplicateHandle(
                process,
                handle as HANDLE,
                process,
                &mut owned,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        } == 0
        {
            return Err(failed(
                "DuplicateHandle for debug event thread",
                last_error(),
            ));
        }
        Ok(owned)
    }

    pub struct WindowsDebugSession {
        pid: u32,
        process: HANDLE,
        attached: bool,
        initial_break_seen: bool,
        owner_thread: Option<std::thread::ThreadId>,
        pending_event: Option<DebugEvent>,
        pending_owned_single_step_cleared: bool,
        next_thread_instance: u64,
        threads: Vec<OwnedThread>,
        retired_threads: Vec<OwnerThreadSnapshot>,
        debugger_state: &'static str,
        module_name: String,
        owned_break_addresses: Vec<u64>,
        armed_breakpoints: Option<(u64, u64)>,
    }

    // The handle is owned exclusively by this session and only passed to the
    // documented thread-safe Win32 calls.
    unsafe impl Send for WindowsDebugSession {}

    impl WindowsDebugSession {
        pub fn open(pid: u32, module_name: &str) -> Result<Self, RuntimeError> {
            let process = unsafe { OpenProcess(LIVE_ADD_ACCESS, 0, pid) };
            if process.is_null() || process == INVALID_HANDLE_VALUE {
                return Err(RuntimeError::OpenProcess {
                    pid,
                    code: last_error(),
                });
            }
            let owned_break_addresses = match resolve_owned_break_addresses(pid, process) {
                Ok(addresses) if !addresses.is_empty() => addresses,
                Ok(_) => {
                    unsafe { CloseHandle(process) };
                    return Err(RuntimeError::NativeDispatch {
                        detail: "Resolved owned breakpoint address list is empty".to_string(),
                    });
                }
                Err(error) => {
                    unsafe { CloseHandle(process) };
                    return Err(error);
                }
            };
            Ok(Self {
                pid,
                process,
                attached: false,
                initial_break_seen: false,
                owner_thread: None,
                pending_event: None,
                pending_owned_single_step_cleared: false,
                next_thread_instance: 0,
                threads: Vec::new(),
                retired_threads: Vec::new(),
                debugger_state: "not_attached",
                module_name: module_name.to_string(),
                owned_break_addresses,
                armed_breakpoints: None,
            })
        }

        pub(crate) fn is_process_frozen_barrier(&self, event: &DebugEvent) -> bool {
            <Self as RuntimeOwnerSession>::is_owned_breakpoint(self, event)
        }

        fn thread(&self, tid: u32) -> Option<&OwnedThread> {
            self.threads.iter().find(|thread| thread.tid == tid)
        }

        fn thread_mut(&mut self, tid: u32) -> Option<&mut OwnedThread> {
            self.threads.iter_mut().find(|thread| thread.tid == tid)
        }

        fn ensure_owner_thread(&self, operation: &str) -> Result<(), RuntimeError> {
            if let Some(owner) = self.owner_thread {
                if owner != std::thread::current().id() {
                    return Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "RuntimeOwner {operation} must run on the debugger owner thread"
                        ),
                    });
                }
            }
            Ok(())
        }

        fn require_stopped_thread(&self, tid: u32) -> Result<HANDLE, RuntimeError> {
            if self.pending_event.is_none() {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Thread context for tid {tid} requires a pending stopped debug event"
                    ),
                });
            }
            let thread = self.thread(tid).ok_or(RuntimeError::SessionNotOpen)?;
            if thread.run_state != ThreadRunState::Stopped {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Thread context for tid {tid} instance {} is not stopped",
                        thread.instance
                    ),
                });
            }
            if !thread.handle_trusted {
                // The record's OS observation failed, so this numeric value is
                // not proven to name this instance any more. Reading or writing
                // through it could reach a different thread, so the handle is
                // refused until a successful observation authorizes it again.
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Thread context for tid {tid} instance {} is refused: its handle is \
                         unverified after a failed OS observation",
                        thread.instance
                    ),
                });
            }
            Ok(thread.handle)
        }

        fn snapshot_thread(thread: &OwnedThread) -> OwnerThreadSnapshot {
            OwnerThreadSnapshot {
                tid: thread.tid,
                instance: thread.instance,
                handle: thread.handle as u64,
                handle_provenance: thread.provenance.label(),
                run_state: match thread.run_state {
                    ThreadRunState::Running => "running",
                    ThreadRunState::Stopped => "stopped",
                },
                cleanup_state: thread.cleanup_state,
                was_armed: thread.was_armed,
                error: thread.error.clone(),
            }
        }

        /// The OS facts that decide whether a recorded instance still owns its
        /// numeric handle. The value itself is never consulted.
        ///
        /// `WaitForSingleObject` returns `WAIT_FAILED` when the wait *failed*,
        /// which is an observation failure and not a thread-terminated result.
        /// The failure is therefore recorded as `wait_observed = false` with
        /// its `GetLastError`, and no signal conclusion is drawn. `GetThreadId`
        /// is only queried for a successful wait, because a failed wait has no
        /// handle authority to ask about.
        fn observe_recorded_handle(thread: &OwnedThread) -> RecordedHandleObservation {
            let wait_result = wait_for_single_object(thread.handle, 0);
            if wait_result == WAIT_FAILED {
                // Read the failure code here, at the observation, so the
                // recorded category belongs to this failed wait.
                let wait_last_error = last_error();
                return RecordedHandleObservation {
                    wait_result,
                    wait_observed: false,
                    handle_thread_id: None,
                    wait_last_error,
                    identity_last_error: 0,
                };
            }
            let (handle_thread_id, identity_last_error) = if wait_result != super::WAIT_OBJECT_0 {
                // A running thread still has a thread identity; only a genuine
                // query answers it, and a failed query stays `None`.
                match get_thread_id(thread.handle) {
                    0 => (None, last_error()),
                    tid => (Some(tid), 0),
                }
            } else {
                (None, 0)
            };
            RecordedHandleObservation {
                wait_result,
                wait_observed: true,
                handle_thread_id,
                wait_last_error: 0,
                identity_last_error,
            }
        }

        /// Move one record out of the live set and into the retired report.
        ///
        /// Record the private handle's last value for diagnostics.
        /// Dropping the retired record closes that duplicate.
        fn retire_thread_at(&mut self, index: usize, cleanup_state: &'static str) {
            let mut retired = self.threads.remove(index);
            retired.original_debug = None;
            retired.cleanup_state = cleanup_state;
            retired.error = None;
            let mut snapshot = Self::snapshot_thread(&retired);
            snapshot.run_state = "exited";
            self.retired_threads.push(snapshot);
        }

        /// Retire one record addressed by identity instead of by index.
        ///
        /// A stored index names a slot, not a record: removing an earlier
        /// record shifts every later one, so a decision list captured before
        /// the removals must be resolved again by `(tid, instance)`.
        fn retire_thread_named(&mut self, tid: u32, instance: u64, cleanup_state: &'static str) {
            if let Some(index) = self
                .threads
                .iter()
                .position(|thread| thread.tid == tid && thread.instance == instance)
            {
                self.retire_thread_at(index, cleanup_state);
            }
        }

        /// Keep one record whose OS observation failed without retiring it.
        ///
        /// `WAIT_FAILED` is not an exit and not proof that the value was reused,
        /// so the record keeps its live slot, its original debug state and its
        /// numeric handle, and is marked unresolved. The earlier error text and
        /// the failing `last_error` are preserved, and the record is never
        /// written through again because `recorded_instance_state` reports it as
        /// `Unobserved` until a real observation resolves it.
        ///
        /// The record is addressed by identity rather than by a stored index:
        /// retiring an earlier record shifts every later slot, so a captured
        /// index is not a stable name for the record it came from.
        fn retain_unobserved_thread_at(
            &mut self,
            tid: u32,
            instance: u64,
            failed_api: &'static str,
            last_error: u32,
        ) {
            if let Some(thread) = self
                .threads
                .iter_mut()
                .find(|thread| thread.tid == tid && thread.instance == instance)
            {
                // Ownership is retained: no debug registers are dropped, no
                // handle is closed, and the record stays in the live set.
                let retained_cleanup = thread.cleanup_state;
                thread.cleanup_state = "unknown";
                thread.handle_trusted = false;
                thread.error = Some(format!(
                    "{failed_api} could not establish the identity of tid {} instance {} handle {:#x}; \
                     last_error={last_error}; observation is unresolved, the retained \
                     structural cleanup state was {retained_cleanup}",
                    thread.tid, thread.instance, thread.handle as u64
                ));
            }
        }

        /// Restore one verified-live thread's original debug registers using
        /// `CONTEXT_DEBUG_REGISTERS` only with immediate readback verification.
        fn restore_live_thread(
            &mut self,
            tid: u32,
            instance: u64,
            saved: [u64; 6],
            pending_tid: u32,
        ) -> Result<(), RuntimeError> {
            let handle = {
                let Some(thread) = self
                    .threads
                    .iter_mut()
                    .find(|thread| thread.tid == tid && thread.instance == instance)
                else {
                    return Ok(());
                };
                // A fresh successful observation is the only evidence that
                // re-authorizes the handle of a record that lost trust.
                thread.handle_trusted = true;
                if thread.run_state != ThreadRunState::Stopped {
                    return Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "Thread tid {tid} instance {instance} is not stopped at barrier tid {pending_tid}"
                        ),
                    });
                }
                thread.handle
            };

            match write_debug_registers_verified(handle, saved, false) {
                Ok(_) => {
                    if let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    {
                        thread.original_debug = None;
                        thread.cleanup_state = "original_restored";
                        thread.error = None;
                    }
                    Ok(())
                }
                Err(error) => {
                    // If a Win32 call failed because the thread terminated between
                    // `observe_recorded_handle` and `SuspendThread`/`SetThreadContext`,
                    // re-observe once and retire if proven `Stale`. A real DR readback
                    // mismatch (`HookRestoreUnverified`) always fails closed.
                    if matches!(error, RuntimeError::ProcessQuery { .. }) {
                        let stale = self
                            .threads
                            .iter()
                            .find(|thread| thread.tid == tid && thread.instance == instance)
                            .is_some_and(|thread| {
                                recorded_instance_state(
                                    thread.tid,
                                    Self::observe_recorded_handle(thread),
                                ) == RecordedInstanceState::Stale
                            });
                        if stale {
                            self.retire_thread_named(tid, instance, "exited");
                            return Ok(());
                        }
                    }
                    if let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    {
                        thread.original_debug = Some(saved);
                        thread.cleanup_state = "restore_failed";
                        thread.error = Some(error.message());
                    }
                    Err(error)
                }
            }
        }

        /// Continue the one debug event a failed iteration left pending.
        ///
        /// The shipped dispatch loop continues every event it consumes. When a
        /// fallible step inside an event's handling fails, the event is still
        /// pending, and cleanup must perform the same continuation - including the
        /// owned single-step treatment - before it can establish its own stop
        /// barrier. Otherwise `DebugBreakProcess` is refused for a reason no
        /// caller can act on, and the verified detach cannot run either.
        ///
        /// This skips no verification: the continuation and the register
        /// treatment are exactly what the normal path performs for that event.
        fn continue_pending_event(&mut self) -> Result<Option<DebugEvent>, RuntimeError> {
            let Some(event) = self.pending_event else {
                return Ok(None);
            };
            let handled = if event.is_exception() {
                match event.exception_code {
                    Some(code) if code == super::EXCEPTION_SINGLE_STEP => {
                        if self.pending_owned_single_step_cleared {
                            true
                        } else {
                            let mut context = <Self as DebugSession>::context(self, event.tid)?;
                            let currently_armed =
                                <Self as RuntimeOwnerSession>::is_owned_single_step(
                                    self, event.tid, &context,
                                );
                            let resurrected = !currently_armed
                                && <Self as RuntimeOwnerSession>::resurrected_or_owned_single_step_instance(
                                    self, event.tid, &context,
                                )
                                .is_some();
                            let owned = currently_armed || resurrected;
                            if owned {
                                let which = context.dr6 & 0xe00f;
                                context.dr6 &= !which;
                                context.eflags |= 0x10000;
                                <Self as DebugSession>::set_context(self, event.tid, &context)?;
                                if resurrected {
                                    <Self as RuntimeOwnerSession>::clear_thread_debug_registers_now(
                                        self, event.tid,
                                    )?;
                                }
                            }
                            owned
                        }
                    }
                    // Only a breakpoint owned by this debugger session is
                    // continued as handled; foreign breakpoints pass through.
                    Some(code) if code == super::EXCEPTION_BREAKPOINT => {
                        <Self as RuntimeOwnerSession>::is_owned_breakpoint(self, &event)
                    }
                    _ => false,
                }
            } else {
                true
            };
            <Self as DebugSession>::resume(self, &event, handled)?;
            Ok(Some(event))
        }
    }

    impl Drop for WindowsDebugSession {
        fn drop(&mut self) {
            if <Self as DebugSession>::detach(self).is_err() {
                // The verified detach refused: a debug event is still pending or a
                // thread's debug registers are not confirmed restored. Drop cannot
                // report that, and leaving the target frozen inside a debug event
                // nobody will continue is worse than a bounded best-effort release.
                // Continue the pending event exactly as the shipped loop would,
                // then stop debugging. This claims no verification: the durable
                // receipt already recorded the retained owner.
                let _ = self.continue_pending_event();
                if self.attached {
                    unsafe { DebugActiveProcessStop(self.pid) };
                    self.attached = false;
                    self.debugger_state = "detached_unverified";
                }
            }
            self.threads.clear();
            if !self.process.is_null() && self.process != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.process) };
                self.process = std::ptr::null_mut();
            }
        }
    }

    impl DebugSession for WindowsDebugSession {
        fn pid(&self) -> u32 {
            self.pid
        }

        fn creation_time(&mut self) -> Result<String, RuntimeError> {
            process_birth(self.pid, self.process).map(|value| value.to_string())
        }

        fn module_base(&mut self) -> Result<u64, RuntimeError> {
            crate::platform::module_range(self.pid, &self.module_name).map(|range| range.base)
        }

        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let mut buffer = vec![0u8; size];
            let mut transferred: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(
                    self.process,
                    address as *const c_void,
                    buffer.as_mut_ptr() as *mut c_void,
                    size,
                    &mut transferred,
                )
            };
            if ok == 0 {
                return Err(RuntimeError::MemoryRead {
                    address,
                    size,
                    code: last_error(),
                });
            }
            if transferred != size {
                return Err(RuntimeError::ShortRead {
                    address,
                    expected: size,
                    actual: transferred,
                });
            }
            Ok(buffer)
        }

        fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError> {
            let mut transferred: usize = 0;
            let ok = unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory(
                    self.process,
                    address as *mut c_void,
                    data.as_ptr() as *const c_void,
                    data.len(),
                    &mut transferred,
                )
            };
            if ok == 0 {
                return Err(RuntimeError::MemoryWrite {
                    address,
                    size: data.len(),
                    code: last_error(),
                });
            }
            if transferred != data.len() {
                return Err(RuntimeError::ShortWrite {
                    address,
                    expected: data.len(),
                    actual: transferred,
                });
            }
            Ok(())
        }

        fn allocate(&mut self, size: usize) -> Result<u64, RuntimeError> {
            let allocation = unsafe {
                VirtualAllocEx(
                    self.process,
                    std::ptr::null(),
                    size,
                    MEM_COMMIT_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
            };
            if allocation.is_null() {
                return Err(RuntimeError::AllocationUnavailable {
                    address: 0,
                    size: size as u64,
                });
            }
            Ok(allocation as u64)
        }

        fn free(&mut self, address: u64) -> Result<(), RuntimeError> {
            let freed =
                unsafe { VirtualFreeEx(self.process, address as *mut c_void, 0, MEM_RELEASE) };
            if freed == 0 {
                return Err(RuntimeError::AllocationRelease {
                    address,
                    code: last_error(),
                });
            }
            Ok(())
        }

        fn flush_instruction_cache(
            &mut self,
            address: u64,
            size: usize,
        ) -> Result<(), RuntimeError> {
            let flushed =
                unsafe { FlushInstructionCache(self.process, address as *const c_void, size) };
            if flushed == 0 {
                return Err(RuntimeError::InstructionCacheFlush {
                    address,
                    size,
                    code: last_error(),
                });
            }
            Ok(())
        }

        fn attach(&mut self) -> Result<(), RuntimeError> {
            if let Some(owner) = self.owner_thread {
                if owner != std::thread::current().id() {
                    return Err(RuntimeError::NativeDispatch {
                        detail: "RuntimeOwner attach must run on its owner thread".to_string(),
                    });
                }
            } else {
                self.owner_thread = Some(std::thread::current().id());
            }
            if unsafe { DebugActiveProcess(self.pid) } == 0 {
                self.debugger_state = "attach_failed";
                return Err(failed("DebugActiveProcess", last_error()));
            }
            self.attached = true;
            self.initial_break_seen = false;
            self.debugger_state = "attached";
            if unsafe { DebugSetProcessKillOnExit(0) } == 0 {
                return Err(failed("DebugSetProcessKillOnExit", last_error()));
            }
            Ok(())
        }

        fn attached(&self) -> bool {
            self.attached
        }

        fn detach(&mut self) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("detach")?;
            if self.pending_event.is_some() {
                self.debugger_state = "detach_blocked_pending_event";
                return Err(RuntimeError::HookRestoreUnverified {
                    detail: "A debug event is still pending continuation".to_string(),
                });
            }
            if self
                .threads
                .iter()
                .any(|thread| thread.original_debug.is_some())
            {
                self.debugger_state = "detach_blocked_thread_cleanup";
                return Err(RuntimeError::HookRestoreUnverified {
                    detail: "Debug-register restoration is not confirmed".to_string(),
                });
            }
            if self.attached {
                if unsafe { DebugActiveProcessStop(self.pid) } == 0 {
                    self.debugger_state = "detach_failed";
                    return Err(failed("DebugActiveProcessStop", last_error()));
                }
                self.attached = false;
                self.initial_break_seen = false;
                self.debugger_state = "detached";
            }
            Ok(())
        }

        fn wait(&mut self, milliseconds: u32) -> Result<Option<DebugEvent>, RuntimeError> {
            self.ensure_owner_thread("wait")?;
            if self.pending_event.is_some() {
                return Err(RuntimeError::NativeDispatch {
                    detail: "RuntimeOwner cannot wait while a debug event is pending".to_string(),
                });
            }
            let mut event: DEBUG_EVENT = unsafe { std::mem::zeroed() };
            let ok = unsafe { WaitForDebugEvent(&mut event, milliseconds) };
            if ok == 0 {
                let code = last_error();
                if code == 121 || code == 258 {
                    return Ok(None);
                }
                return Err(failed("WaitForDebugEvent", code));
            }
            let mut decoded = DebugEvent {
                code: event.dwDebugEventCode,
                pid: event.dwProcessId,
                tid: event.dwThreadId,
                ..DebugEvent::default()
            };
            if event.dwDebugEventCode == EXCEPTION_DEBUG_EVENT {
                let record = unsafe { event.u.Exception.ExceptionRecord };
                decoded.exception_code = Some(record.ExceptionCode);
                decoded.exception_address = Some(record.ExceptionAddress as u64);
            } else if decoded.is_create_thread() {
                decoded.thread_handle = Some(unsafe { event.u.CreateThread.hThread as u64 });
            } else if decoded.is_create_process() {
                let info = unsafe { event.u.CreateProcessInfo };
                decoded.thread_handle = Some(info.hThread as u64);
                decoded.process_handle = Some(info.hProcess as u64);
                close_event_file(info.hFile);
            } else if decoded.is_exit_process() {
                decoded.exit_code = Some(unsafe { event.u.ExitProcess.dwExitCode });
            } else if decoded.is_exit_thread() {
                decoded.exit_code = Some(unsafe { event.u.ExitThread.dwExitCode });
            } else if decoded.is_load_dll() {
                close_event_file(unsafe { event.u.LoadDll.hFile });
            }
            if <Self as RuntimeOwnerSession>::is_owned_breakpoint(self, &decoded) {
                self.initial_break_seen = true;
            }
            if self.initial_break_seen || decoded.is_exception() {
                for thread in &mut self.threads {
                    thread.run_state = ThreadRunState::Stopped;
                }
            } else if let Some(thread) = self.thread_mut(decoded.tid) {
                thread.run_state = ThreadRunState::Stopped;
            }
            self.pending_event = Some(decoded);
            self.pending_owned_single_step_cleared = false;
            Ok(Some(decoded))
        }

        fn resume(&mut self, event: &DebugEvent, handled: bool) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("continue")?;
            if self.pending_event.as_ref() != Some(event) {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "RuntimeOwner continuation does not match pending event tid {} code {}",
                        event.tid, event.code
                    ),
                });
            }
            let status: NTSTATUS = if handled {
                DBG_CONTINUE as NTSTATUS
            } else {
                DBG_EXCEPTION_NOT_HANDLED as NTSTATUS
            };
            if unsafe { ContinueDebugEvent(event.pid, event.tid, status) } == 0 {
                return Err(failed("ContinueDebugEvent", last_error()));
            }
            self.pending_event = None;
            self.pending_owned_single_step_cleared = false;
            if event.is_exit_thread() {
                if let Some(index) = self
                    .threads
                    .iter()
                    .position(|thread| thread.tid == event.tid)
                {
                    // ContinueDebugEvent releases the event-supplied handle.
                    // Retirement releases only the session's separate duplicate.
                    self.retire_thread_at(index, "exited");
                }
            }
            for thread in &mut self.threads {
                thread.run_state = ThreadRunState::Running;
            }
            Ok(())
        }

        fn context(&mut self, tid: u32) -> Result<ThreadContext, RuntimeError> {
            self.ensure_owner_thread("GetThreadContext")?;
            let handle = self.require_stopped_thread(tid)?;
            let mut storage = AlignedContext::new();
            let raw = storage.raw_ptr();
            unsafe { (*raw).ContextFlags = CONTEXT_ALL_AMD64 };
            if unsafe { GetThreadContext(handle, raw) } == 0 {
                return Err(failed("GetThreadContext", last_error()));
            }
            let context = unsafe { *raw };
            Ok(ThreadContext {
                rax: context.Rax,
                rbx: context.Rbx,
                rcx: context.Rcx,
                rdx: context.Rdx,
                rsi: context.Rsi,
                rdi: context.Rdi,
                rbp: context.Rbp,
                r8: context.R8,
                r9: context.R9,
                r10: context.R10,
                r11: context.R11,
                r12: context.R12,
                r13: context.R13,
                r14: context.R14,
                r15: context.R15,
                rsp: context.Rsp,
                rip: context.Rip,
                eflags: u64::from(context.EFlags),
                dr0: context.Dr0,
                dr1: context.Dr1,
                dr2: context.Dr2,
                dr3: context.Dr3,
                dr6: context.Dr6,
                dr7: context.Dr7,
            })
        }

        fn set_context(&mut self, tid: u32, context: &ThreadContext) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("SetThreadContext")?;
            let handle = self.require_stopped_thread(tid)?;
            let mut storage = AlignedContext::new();
            let raw = storage.raw_ptr();
            // `GetThreadContext` populates only the groups its `ContextFlags`
            // selects. The buffer starts zeroed, so without this the fetch
            // below returns none of the groups this call then writes back and
            // every non-modelled register (XMM, floating point, control,
            // segment and debug state) would be written back as zeros.
            unsafe { (*raw).ContextFlags = CONTEXT_ALL_AMD64 };
            if unsafe { GetThreadContext(handle, raw) } == 0 {
                return Err(failed("GetThreadContext", last_error()));
            }
            let previous = unsafe {
                let current = *raw;
                ThreadContext {
                    rax: current.Rax,
                    rbx: current.Rbx,
                    rcx: current.Rcx,
                    rdx: current.Rdx,
                    rsi: current.Rsi,
                    rdi: current.Rdi,
                    rbp: current.Rbp,
                    r8: current.R8,
                    r9: current.R9,
                    r10: current.R10,
                    r11: current.R11,
                    r12: current.R12,
                    r13: current.R13,
                    r14: current.R14,
                    r15: current.R15,
                    rsp: current.Rsp,
                    rip: current.Rip,
                    eflags: u64::from(current.EFlags),
                    dr0: current.Dr0,
                    dr1: current.Dr1,
                    dr2: current.Dr2,
                    dr3: current.Dr3,
                    dr6: current.Dr6,
                    dr7: current.Dr7,
                }
            };
            unsafe {
                (*raw).Rax = context.rax;
                (*raw).Rbx = context.rbx;
                (*raw).Rcx = context.rcx;
                (*raw).Rdx = context.rdx;
                (*raw).Rsi = context.rsi;
                (*raw).Rdi = context.rdi;
                (*raw).Rbp = context.rbp;
                (*raw).R8 = context.r8;
                (*raw).R9 = context.r9;
                (*raw).R10 = context.r10;
                (*raw).R11 = context.r11;
                (*raw).R12 = context.r12;
                (*raw).R13 = context.r13;
                (*raw).R14 = context.r14;
                (*raw).R15 = context.r15;
                (*raw).Rsp = context.rsp;
                (*raw).Rip = context.rip;
                (*raw).EFlags = context.eflags as u32;
                (*raw).Dr0 = context.dr0;
                (*raw).Dr1 = context.dr1;
                (*raw).Dr2 = context.dr2;
                (*raw).Dr3 = context.dr3;
                (*raw).Dr6 = context.dr6;
                (*raw).Dr7 = context.dr7;
                (*raw).ContextFlags = CONTEXT_ALL_AMD64;
            }
            if unsafe { SetThreadContext(handle, raw) } == 0 {
                return Err(failed("SetThreadContext", last_error()));
            }
            if super::clears_owned_single_step(
                self,
                self.pending_event.as_ref(),
                tid,
                Some(&previous),
                context,
            ) {
                self.pending_owned_single_step_cleared = true;
            }
            Ok(())
        }

        fn adopt_thread(&mut self, tid: u32, handle: u64) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("adopt_thread")?;
            let event = self
                .pending_event
                .ok_or_else(|| RuntimeError::NativeDispatch {
                    detail: "Thread adoption requires its pending create event".to_string(),
                })?;
            let provenance = if event.is_create_process() {
                HandleProvenance::CreateProcessEvent
            } else if event.is_create_thread() {
                HandleProvenance::CreateThreadEvent
            } else {
                return Err(RuntimeError::NativeDispatch {
                    detail: "Only create events may supply an owned thread handle".to_string(),
                });
            };
            if event.tid != tid {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Create event tid {} cannot adopt thread tid {tid}",
                        event.tid
                    ),
                });
            }
            if event.thread_handle != Some(handle) {
                return Err(RuntimeError::NativeDispatch {
                    detail: "Thread adoption requires the pending event's handle".to_string(),
                });
            }
            // Conflict decisions use observations on our duplicates. Event handle
            // numbers are only compared as provenance, since Windows may reuse them.
            let recorded = self
                .threads
                .iter()
                .map(|thread| RecordedInstance {
                    tid: thread.tid,
                    instance: thread.instance,
                    handle_value: thread.event_handle_value,
                    state: recorded_instance_state(
                        thread.tid,
                        Self::observe_recorded_handle(thread),
                    ),
                })
                .collect::<Vec<_>>();
            match resolve_adoption(&recorded, tid, handle) {
                Adoption::Duplicate {
                    tid: owner_tid,
                    instance,
                } => {
                    return Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "Create event tid {tid} handle {handle:#x} conflicts with live owned \
                             thread tid {owner_tid} instance {instance}"
                        ),
                    });
                }
                Adoption::Unresolved {
                    tid: owner_tid,
                    instance,
                } => {
                    // A record whose observation failed may still own the tid or
                    // the value, and a failed wait proves neither death nor
                    // reuse. The new event is refused and the unresolved record
                    // keeps its ownership.
                    return Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "Create event tid {tid} handle {handle:#x} cannot be resolved against \
                             unresolved owned thread tid {owner_tid} instance {instance}: its OS \
                             observation failed and is not a termination proof"
                        ),
                    });
                }
                Adoption::Adopt { stale } => {
                    for index in stale.into_iter().rev() {
                        self.retire_thread_at(index, "handle_reused");
                    }
                }
            }
            let owned_handle = duplicate_event_thread(handle)?;
            self.next_thread_instance += 1;
            self.threads.push(OwnedThread {
                tid,
                instance: self.next_thread_instance,
                event_handle_value: handle,
                handle: owned_handle,
                provenance,
                run_state: ThreadRunState::Stopped,
                original_debug: None,
                saved_original_debug: None,
                cleanup_state: "not_armed",
                was_armed: false,
                handle_trusted: true,
                error: None,
            });
            Ok(())
        }

        fn arm_thread(
            &mut self,
            tid: u32,
            entry: u64,
            acknowledgement: u64,
        ) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("arm_thread")?;
            let handle = self.require_stopped_thread(tid)?;
            let _suspend = SuspendedThreadGuard::acquire(handle)
                .map_err(|code| failed("SuspendThread", code))?;
            let saved = read_debug_registers(handle)?;
            if saved[5] & 0xFF != 0 {
                return Err(failed(
                    "a thread already has active hardware breakpoints",
                    0,
                ));
            }
            let thread = self.thread_mut(tid).ok_or(RuntimeError::SessionNotOpen)?;
            thread.original_debug = Some(saved);
            thread.saved_original_debug = Some(saved);
            thread.cleanup_state = "armed";
            thread.was_armed = true;
            self.armed_breakpoints = Some((entry, acknowledgement));
            let armed = [
                entry,
                acknowledgement,
                saved[2],
                saved[3],
                0,
                (saved[5] & !0xFFFF_00FF) | 5,
            ];
            write_debug_registers_verified_suspended(handle, armed, true)?;
            Ok(())
        }

        fn restore_threads(&mut self) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("restore_threads")?;
            let pending = self
                .pending_event
                .ok_or_else(|| RuntimeError::NativeDispatch {
                    detail: "Debug-register restoration requires a stopped-event barrier"
                        .to_string(),
                })?;
            // One fresh observation per record decides that record's class for
            // this pass, and the three outcomes are never collapsed into one.
            // `Stale` is a termination or reuse proof, `Unobserved` is an
            // observation failure that keeps the owner, and `Live` is the only
            // class this loop may write debug registers through.
            //
            // A thread that terminated without a continued EXIT_THREAD has no
            // live debug state, and its numeric handle may already belong to a
            // different thread, so a stale record is retired instead of being
            // read or written through that value.
            let mut terminated = Vec::new();
            let mut unobserved = Vec::new();
            let mut restorable = Vec::new();
            for thread in self.threads.iter() {
                let Some(saved) = thread.original_debug else {
                    continue;
                };
                let observation = Self::observe_recorded_handle(thread);
                match recorded_instance_state(thread.tid, observation) {
                    RecordedInstanceState::Stale => {
                        terminated.push((thread.tid, thread.instance, "exited"))
                    }
                    RecordedInstanceState::Unobserved => {
                        let (failed_api, last_error) = if observation.wait_observed {
                            ("GetThreadId", observation.identity_last_error)
                        } else {
                            (
                                "WaitForSingleObject(WAIT_FAILED)",
                                observation.wait_last_error,
                            )
                        };
                        unobserved.push((thread.tid, thread.instance, failed_api, last_error))
                    }
                    RecordedInstanceState::Live => {
                        restorable.push((thread.tid, thread.instance, saved))
                    }
                }
            }
            for (tid, instance, cleanup_state) in terminated {
                self.retire_thread_named(tid, instance, cleanup_state);
            }
            // A record whose observation failed keeps its slot, its original
            // debug state and its numeric handle, and loses its handle trust:
            // the cleanup obligation stays owed and nothing may be read or
            // written through a value the OS did not confirm for this instance.
            for (tid, instance, failed_api, last_error) in &unobserved {
                self.retain_unobserved_thread_at(*tid, *instance, failed_api, *last_error);
            }
            let mut first_error: Option<RuntimeError> = None;
            for (tid, instance, saved) in restorable {
                if let Err(error) = self.restore_live_thread(tid, instance, saved, pending.tid) {
                    first_error.get_or_insert(error);
                }
            }
            if let Some(error) = first_error {
                return Err(error);
            }
            // Every unresolved record still owes its cleanup, so this pass can
            // only report success when none is left. Refusing here is what keeps
            // an observation failure out of the completed vocabulary: the owner
            // stays retained with its debug state, handle and error category
            // until a later observation actually resolves the instance.
            if let Some((tid, instance, failed_api, last_error)) = unobserved.first() {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Thread tid {tid} instance {instance} could not be identified during \
                         debug-register restoration because {failed_api} failed; \
                         last_error={last_error}; the owner is retained and unresolved"
                    ),
                });
            }
            Ok(())
        }

        fn all_threads_exited(&mut self) -> Result<bool, RuntimeError> {
            if self.threads.is_empty() {
                return Ok(false);
            }
            for thread in &self.threads {
                let result = wait_for_single_object(thread.handle, 0);
                match result {
                    super::WAIT_OBJECT_0 => {}
                    0xFFFF_FFFF => {
                        return Err(RuntimeError::NativeDispatch {
                            detail: format!(
                                "WaitForSingleObject returned WAIT_FAILED for tid {} instance {} handle {:#x}; last_error={}",
                                thread.tid,
                                thread.instance,
                                thread.handle as u64,
                                last_error()
                            ),
                        });
                    }
                    _ => return Ok(false),
                }
            }
            Ok(true)
        }

        fn thread_signalled(&mut self, tid: u32) -> Result<bool, RuntimeError> {
            match self.thread(tid) {
                Some(thread) => match wait_for_single_object(thread.handle, 0) {
                    super::WAIT_OBJECT_0 => Ok(true),
                    0xFFFF_FFFF => Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "WaitForSingleObject returned WAIT_FAILED for tid {} instance {} handle {:#x}; last_error={}",
                            thread.tid,
                            thread.instance,
                            thread.handle as u64,
                            last_error()
                        ),
                    }),
                    _ => Ok(false),
                },
                None => Ok(true),
            }
        }

        fn debug_break(&mut self) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("debug_break")?;
            if self.pending_event.is_some() {
                return Err(RuntimeError::NativeDispatch {
                    detail: "DebugBreakProcess requires no pending debug event".to_string(),
                });
            }
            if unsafe { DebugBreakProcess(self.process) } == 0 {
                return Err(failed("DebugBreakProcess", last_error()));
            }
            Ok(())
        }
    }

    impl RuntimeOwnerSession for WindowsDebugSession {
        fn begin_cleanup_barrier(&mut self) -> Result<(), RuntimeError> {
            // A fallible step can fail while one debug event is still pending;
            // continue it exactly as the loop would before asking for the barrier.
            self.continue_pending_event()?;
            <Self as DebugSession>::debug_break(self)
        }

        fn runtime_owner_snapshot(&self) -> RuntimeOwnerSnapshot {
            let mut threads = self.retired_threads.clone();
            threads.extend(self.threads.iter().map(Self::snapshot_thread));
            RuntimeOwnerSnapshot {
                debugger_state: self.debugger_state,
                threads,
            }
        }

        fn has_writable_stack_headroom(
            &mut self,
            rsp: u64,
            required_below: u64,
            required_above: u64,
        ) -> Result<bool, RuntimeError> {
            self.ensure_owner_thread("VirtualQueryEx")?;
            let (Some(low), Some(high)) = (
                rsp.checked_sub(required_below),
                rsp.checked_add(required_above),
            ) else {
                return Ok(false);
            };
            if low >= high {
                return Ok(false);
            }
            let mut cursor = low;
            for _ in 0..64 {
                if cursor >= high {
                    return Ok(true);
                }
                let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
                let queried = unsafe {
                    VirtualQueryEx(
                        self.process,
                        cursor as *const c_void,
                        &mut mbi,
                        std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                    )
                };
                if queried == 0 {
                    return Ok(false);
                }
                let probe = StackRegionProbe {
                    base: mbi.BaseAddress as u64,
                    size: mbi.RegionSize as u64,
                    state: mbi.State,
                    protect: mbi.Protect,
                };
                if !stack_region_is_committed_writable(probe) || probe.base > cursor {
                    return Ok(false);
                }
                let Some(end) = probe.base.checked_add(probe.size) else {
                    return Ok(false);
                };
                if end <= cursor {
                    return Ok(false);
                }
                cursor = end.min(high);
            }
            Ok(cursor >= high)
        }

        fn is_owned_breakpoint(&self, event: &DebugEvent) -> bool {
            event.is_exception()
                && event.exception_code == Some(super::EXCEPTION_BREAKPOINT)
                && event.pid == self.pid
                && event
                    .exception_address
                    .is_some_and(|addr| self.owned_break_addresses.contains(&addr))
        }

        fn armed_breakpoints(&self) -> Option<(u64, u64)> {
            self.armed_breakpoints
        }

        fn pending_owned_barrier(&self) -> Option<DebugEvent> {
            self.pending_event
                .filter(|event| self.is_process_frozen_barrier(event))
        }

        fn has_any_armed_history(&self) -> bool {
            self.threads.iter().any(|thread| thread.was_armed)
                || self.retired_threads.iter().any(|thread| thread.was_armed)
        }

        fn post_restore_quiesce_window(&self) -> std::time::Duration {
            std::time::Duration::from_millis(20)
        }

        fn disarm_other_threads(&mut self, keep_tid: u32) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("disarm_other_threads")?;
            let pending = self
                .pending_event
                .ok_or_else(|| RuntimeError::NativeDispatch {
                    detail: "Disarming non-dispatch threads requires a pending stopped debug event"
                        .to_string(),
                })?;
            let mut terminated = Vec::new();
            let mut unobserved = Vec::new();
            let mut restorable = Vec::new();
            for thread in self.threads.iter() {
                if thread.tid == keep_tid {
                    continue;
                }
                let Some(saved) = thread.original_debug else {
                    continue;
                };
                let observation = Self::observe_recorded_handle(thread);
                match recorded_instance_state(thread.tid, observation) {
                    RecordedInstanceState::Stale => {
                        terminated.push((thread.tid, thread.instance, "exited"))
                    }
                    RecordedInstanceState::Unobserved => {
                        let (failed_api, last_error) = if observation.wait_observed {
                            ("GetThreadId", observation.identity_last_error)
                        } else {
                            (
                                "WaitForSingleObject(WAIT_FAILED)",
                                observation.wait_last_error,
                            )
                        };
                        unobserved.push((thread.tid, thread.instance, failed_api, last_error))
                    }
                    RecordedInstanceState::Live => {
                        restorable.push((thread.tid, thread.instance, saved))
                    }
                }
            }
            for (tid, instance, cleanup_state) in terminated {
                self.retire_thread_named(tid, instance, cleanup_state);
            }
            for (tid, instance, failed_api, last_error) in &unobserved {
                self.retain_unobserved_thread_at(*tid, *instance, failed_api, *last_error);
            }
            let mut first_error: Option<RuntimeError> = None;
            for (tid, instance, saved) in restorable {
                if let Err(error) = self.restore_live_thread(tid, instance, saved, pending.tid) {
                    first_error.get_or_insert(error);
                }
            }
            if let Some(error) = first_error {
                return Err(error);
            }
            if let Some((tid, instance, failed_api, last_error)) = unobserved.first() {
                return Err(RuntimeError::NativeDispatch {
                    detail: format!(
                        "Thread tid {tid} instance {instance} could not be identified while \
                         disarming non-dispatch threads because {failed_api} failed; \
                         last_error={last_error}; the owner is retained and unresolved"
                    ),
                });
            }
            Ok(())
        }

        fn verify_debug_registers_clean(
            &mut self,
            final_pass: bool,
        ) -> Result<PostResumeVerifyOutcome, RuntimeError> {
            self.ensure_owner_thread("verify_debug_registers_clean")?;
            let pending = self
                .pending_event
                .ok_or_else(|| RuntimeError::NativeDispatch {
                    detail:
                        "Post-resume debug-register verification requires a stopped-event barrier"
                            .to_string(),
                })?;
            if !self.is_process_frozen_barrier(&pending) {
                return Err(RuntimeError::NativeDispatch {
                    detail: "Post-resume debug-register verification requires an owned breakpoint barrier"
                        .to_string(),
                });
            }
            let mut terminated = Vec::new();
            let mut unobserved = Vec::new();
            let mut live = Vec::new();
            for thread in self.threads.iter() {
                let Some(saved) = thread.saved_original_debug else {
                    continue;
                };
                let observation = Self::observe_recorded_handle(thread);
                match recorded_instance_state(thread.tid, observation) {
                    RecordedInstanceState::Stale => {
                        terminated.push((thread.tid, thread.instance, "exited"))
                    }
                    RecordedInstanceState::Unobserved => {
                        let (failed_api, last_error) = if observation.wait_observed {
                            ("GetThreadId", observation.identity_last_error)
                        } else {
                            (
                                "WaitForSingleObject(WAIT_FAILED)",
                                observation.wait_last_error,
                            )
                        };
                        unobserved.push((
                            thread.tid,
                            thread.instance,
                            failed_api,
                            last_error,
                            saved,
                        ))
                    }
                    RecordedInstanceState::Live => live.push((thread.tid, thread.instance, saved)),
                }
            }
            for (tid, instance, cleanup_state) in terminated {
                self.retire_thread_named(tid, instance, cleanup_state);
            }
            for (tid, instance, failed_api, last_error, saved) in &unobserved {
                if let Some(thread) = self
                    .threads
                    .iter_mut()
                    .find(|thread| thread.tid == *tid && thread.instance == *instance)
                {
                    thread.original_debug = Some(*saved);
                }
                self.retain_unobserved_thread_at(*tid, *instance, failed_api, *last_error);
            }

            let mut repaired = Vec::new();
            let mut first_error: Option<RuntimeError> = None;
            for (tid, instance, saved) in live {
                let handle = {
                    let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    else {
                        continue;
                    };
                    thread.handle_trusted = true;
                    thread.handle
                };
                let read_result = match SuspendedThreadGuard::acquire(handle) {
                    Ok(_suspend) => read_debug_registers(handle),
                    Err(code) => Err(failed("SuspendThread", code)),
                };
                let actual = match read_result {
                    Ok(actual) => actual,
                    Err(error) => {
                        if matches!(error, RuntimeError::ProcessQuery { .. }) {
                            let stale = self
                                .threads
                                .iter()
                                .find(|thread| thread.tid == tid && thread.instance == instance)
                                .is_some_and(|thread| {
                                    recorded_instance_state(
                                        thread.tid,
                                        Self::observe_recorded_handle(thread),
                                    ) == RecordedInstanceState::Stale
                                });
                            if stale {
                                self.retire_thread_named(tid, instance, "exited");
                                continue;
                            }
                        }
                        if let Some(thread) = self
                            .threads
                            .iter_mut()
                            .find(|thread| thread.tid == tid && thread.instance == instance)
                        {
                            thread.original_debug = Some(saved);
                            thread.cleanup_state = "restore_failed";
                            thread.error = Some(error.message());
                        }
                        first_error.get_or_insert(error);
                        continue;
                    }
                };
                if debug_registers_restored(saved, actual) {
                    continue;
                }
                let hit = ResurrectedThread {
                    tid,
                    instance,
                    dr0: actual[0],
                    dr1: actual[1],
                    dr7: actual[5],
                };
                if final_pass {
                    let detail = format!(
                        "Debug registers resurrected on tid {tid} instance {instance} on final verification pass (dr0={:#x} dr1={:#x} dr7={:#x})",
                        hit.dr0, hit.dr1, hit.dr7
                    );
                    if let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    {
                        thread.original_debug = Some(saved);
                        thread.cleanup_state = "restore_failed";
                        thread.error = Some(detail.clone());
                    }
                    first_error.get_or_insert(RuntimeError::HookRestoreUnverified { detail });
                } else {
                    if let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    {
                        thread.original_debug = Some(saved);
                    }
                    match self.restore_live_thread(tid, instance, saved, pending.tid) {
                        Ok(()) => repaired.push(hit),
                        Err(error) => {
                            first_error.get_or_insert(error);
                        }
                    }
                }
            }
            if let Some(error) = first_error {
                return Err(error);
            }
            if let Some((tid, instance, failed_api, last_error, _)) = unobserved.first() {
                return Err(RuntimeError::HookRestoreUnverified {
                    detail: format!(
                        "Thread tid {tid} instance {instance} could not be observed during \
                         post-resume verification because {failed_api} failed; last_error={last_error}"
                    ),
                });
            }
            if repaired.is_empty() {
                Ok(PostResumeVerifyOutcome::Clean)
            } else {
                Ok(PostResumeVerifyOutcome::Repaired(repaired))
            }
        }

        fn clear_thread_debug_registers_now(&mut self, tid: u32) -> Result<(), RuntimeError> {
            self.ensure_owner_thread("clear_thread_debug_registers_now")?;
            let pending = self
                .pending_event
                .ok_or_else(|| RuntimeError::NativeDispatch {
                    detail: "Clearing thread debug registers requires a pending stopped event"
                        .to_string(),
                })?;
            let observed = self
                .threads
                .iter()
                .find(|thread| thread.tid == tid)
                .and_then(|thread| {
                    let saved = thread.saved_original_debug.or(thread.original_debug)?;
                    let observation = Self::observe_recorded_handle(thread);
                    let state = recorded_instance_state(thread.tid, observation);
                    Some((thread.instance, saved, observation, state))
                });
            let Some((instance, saved, observation, state)) = observed else {
                return Ok(());
            };
            match state {
                RecordedInstanceState::Stale => {
                    self.retire_thread_named(tid, instance, "exited");
                    Ok(())
                }
                RecordedInstanceState::Unobserved => {
                    let (failed_api, last_error) = if observation.wait_observed {
                        ("GetThreadId", observation.identity_last_error)
                    } else {
                        (
                            "WaitForSingleObject(WAIT_FAILED)",
                            observation.wait_last_error,
                        )
                    };
                    if let Some(thread) = self
                        .threads
                        .iter_mut()
                        .find(|thread| thread.tid == tid && thread.instance == instance)
                    {
                        thread.original_debug = Some(saved);
                    }
                    self.retain_unobserved_thread_at(tid, instance, failed_api, last_error);
                    Err(RuntimeError::NativeDispatch {
                        detail: format!(
                            "Thread tid {tid} instance {instance} could not be identified while \
                             clearing resurrected debug registers because {failed_api} failed; \
                             last_error={last_error}; the owner is retained and unresolved"
                        ),
                    })
                }
                RecordedInstanceState::Live => {
                    self.restore_live_thread(tid, instance, saved, pending.tid)
                }
            }
        }
    }

    pub struct WindowsRemoteSession {
        pid: u32,
        process: HANDLE,
    }

    unsafe impl Send for WindowsRemoteSession {}

    impl WindowsRemoteSession {
        pub fn open(pid: u32) -> Result<Self, RuntimeError> {
            let process = unsafe { OpenProcess(RUNTIME_ACCESS, 0, pid) };
            if process.is_null() || process == INVALID_HANDLE_VALUE {
                return Err(RuntimeError::OpenProcess {
                    pid,
                    code: last_error(),
                });
            }
            Ok(Self { pid, process })
        }
    }

    impl Drop for WindowsRemoteSession {
        fn drop(&mut self) {
            self.close();
        }
    }

    impl RemoteSession for WindowsRemoteSession {
        fn pid(&self) -> u32 {
            self.pid
        }

        fn creation_filetime(&self) -> Result<u64, RuntimeError> {
            process_birth(self.pid, self.process)
        }

        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let mut buffer = vec![0u8; size];
            let mut transferred: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(
                    self.process,
                    address as *const c_void,
                    buffer.as_mut_ptr() as *mut c_void,
                    size,
                    &mut transferred,
                )
            };
            if ok == 0 {
                return Err(RuntimeError::MemoryRead {
                    address,
                    size,
                    code: last_error(),
                });
            }
            if transferred != size {
                return Err(RuntimeError::ShortRead {
                    address,
                    expected: size,
                    actual: transferred,
                });
            }
            Ok(buffer)
        }

        fn write(&mut self, address: u64, data: &[u8]) -> Result<(), RuntimeError> {
            let mut transferred: usize = 0;
            let ok = unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory(
                    self.process,
                    address as *mut c_void,
                    data.as_ptr() as *const c_void,
                    data.len(),
                    &mut transferred,
                )
            };
            if ok == 0 {
                return Err(RuntimeError::MemoryWrite {
                    address,
                    size: data.len(),
                    code: last_error(),
                });
            }
            if transferred != data.len() {
                return Err(RuntimeError::ShortWrite {
                    address,
                    expected: data.len(),
                    actual: transferred,
                });
            }
            Ok(())
        }

        fn allocate(&mut self, size: usize) -> Result<u64, RuntimeError> {
            let allocation = unsafe {
                VirtualAllocEx(
                    self.process,
                    std::ptr::null(),
                    size,
                    MEM_COMMIT_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
            };
            if allocation.is_null() {
                return Err(RuntimeError::AllocationUnavailable {
                    address: 0,
                    size: size as u64,
                });
            }
            Ok(allocation as u64)
        }

        fn free(&mut self, address: u64) -> Result<(), RuntimeError> {
            let freed =
                unsafe { VirtualFreeEx(self.process, address as *mut c_void, 0, MEM_RELEASE) };
            if freed == 0 {
                return Err(RuntimeError::AllocationRelease {
                    address,
                    code: last_error(),
                });
            }
            Ok(())
        }

        fn create_remote_thread(&mut self, start: u64) -> Result<u64, RuntimeError> {
            let mut thread_id: u32 = 0;
            let thread = unsafe {
                CreateRemoteThread(
                    self.process,
                    std::ptr::null(),
                    0,
                    Some(std::mem::transmute::<
                        u64,
                        unsafe extern "system" fn(*mut c_void) -> u32,
                    >(start)),
                    std::ptr::null(),
                    0,
                    &mut thread_id,
                )
            };
            if thread.is_null() || thread == INVALID_HANDLE_VALUE {
                return Err(failed("CreateRemoteThread", last_error()));
            }
            Ok(thread as u64)
        }

        fn wait_thread(&mut self, thread: u64, milliseconds: u32) -> Result<u32, RuntimeError> {
            Ok(unsafe { WaitForSingleObject(thread as HANDLE, milliseconds) })
        }

        fn thread_exit_code(&mut self, thread: u64) -> Result<u32, RuntimeError> {
            let mut code: u32 = 0;
            if unsafe { GetExitCodeThread(thread as HANDLE, &mut code) } == 0 {
                return Err(failed("GetExitCodeThread", last_error()));
            }
            Ok(code)
        }

        fn close_thread(&mut self, thread: u64) {
            unsafe { CloseHandle(thread as HANDLE) };
        }

        fn close(&mut self) {
            if !self.process.is_null() && self.process != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.process) };
                self.process = std::ptr::null_mut();
            }
        }
    }

    // `MEMORY_BASIC_INFORMATION` is imported for parity with the shipped query
    // path; the oracle allocates at a null base and needs no region walk.
    #[allow(dead_code)]
    fn _unused_signature_probe() -> usize {
        std::mem::size_of::<MEMORY_BASIC_INFORMATION>()
    }

    /// Test-only control over the observation seam.
    ///
    /// Compiled only under `test-observation`, so the shipped binding cannot
    /// select an unobservable handle. The selected value makes the *real*
    /// `WaitForSingleObject` fail on that one handle while every other call, and
    /// every other decision, still runs on the real OS handle.
    #[cfg(feature = "test-observation")]
    pub struct ObservationFault;

    #[cfg(feature = "test-observation")]
    impl ObservationFault {
        /// Make the wait fail for exactly this numeric handle value.
        #[cfg(feature = "test-observation")]
        pub fn make_unobservable(handle: u64) {
            UNOBSERVABLE_HANDLE.store(handle, std::sync::atomic::Ordering::SeqCst);
        }

        /// Make the identity query fail after a successful running wait.
        #[cfg(feature = "test-observation")]
        pub fn make_identity_unreadable(handle: u64) {
            UNIDENTIFIABLE_HANDLE.store(handle, std::sync::atomic::Ordering::SeqCst);
        }

        /// Inject a stale active DR7=0x405 readback after `SetThreadContext`
        /// during restore for this handle.
        #[cfg(feature = "test-observation")]
        pub fn make_stale_dr_readback(handle: u64) {
            FORCE_STALE_DR_READBACK_HANDLE.store(handle, std::sync::atomic::Ordering::SeqCst);
        }

        /// Clear the fault so a later observation runs against the real OS.
        #[cfg(feature = "test-observation")]
        pub fn clear() {
            UNOBSERVABLE_HANDLE.store(0, std::sync::atomic::Ordering::SeqCst);
            UNIDENTIFIABLE_HANDLE.store(0, std::sync::atomic::Ordering::SeqCst);
            FORCE_STALE_DR_READBACK_HANDLE.store(0, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// One public, read-only view of an owned thread record, published only for
    /// the `test-observation` acceptance build so an integration test can assert
    /// on the state the real binding recorded.
    #[cfg(feature = "test-observation")]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ObservedThreadRecord {
        pub tid: u32,
        pub instance: u64,
        pub handle: u64,
        pub run_state: &'static str,
        pub cleanup_state: &'static str,
        pub error: Option<String>,
    }

    impl WindowsDebugSession {
        /// The real owner report as a public, read-only view.
        ///
        /// Compiled only under `test-observation`; the product keeps the
        /// crate-private reporting trait.
        #[cfg(feature = "test-observation")]
        pub fn observed_threads(&self) -> Vec<ObservedThreadRecord> {
            self.runtime_owner_snapshot()
                .threads
                .into_iter()
                .map(|thread| ObservedThreadRecord {
                    tid: thread.tid,
                    instance: thread.instance,
                    handle: thread.handle,
                    run_state: thread.run_state,
                    cleanup_state: thread.cleanup_state,
                    error: thread.error,
                })
                .collect()
        }

        /// Invoke `clear_thread_debug_registers_now` directly in the
        /// `test-observation` acceptance suite to verify handle observation
        /// guards before `restore_live_thread`.
        #[cfg(feature = "test-observation")]
        pub fn clear_thread_debug_registers_for_observation_test(
            &mut self,
            tid: u32,
        ) -> Result<(), RuntimeError> {
            <Self as RuntimeOwnerSession>::clear_thread_debug_registers_now(self, tid)
        }
    }
}

#[cfg(windows)]
pub use windows_impl::{WindowsDebugSession, WindowsRemoteSession, LIVE_ADD_ACCESS};

/// The observation-failure seam, exported only for the `test-observation`
/// acceptance build. The product never compiles it.
#[cfg(all(windows, feature = "test-observation"))]
pub use windows_impl::{ObservationFault, ObservedThreadRecord};

#[cfg(test)]
mod identity_tests {
    use super::*;

    /// One observation whose `WaitForSingleObject` succeeded and produced a real
    /// signal value. `handle_thread_id` is `None` when the identity query
    /// failed, which is a different fact than the wait failing.
    fn observed(wait_result: u32, handle_thread_id: Option<u32>) -> RecordedHandleObservation {
        RecordedHandleObservation {
            wait_result,
            wait_observed: true,
            handle_thread_id,
            wait_last_error: 0,
            identity_last_error: 0,
        }
    }

    /// One observation whose `WaitForSingleObject` itself failed: `WAIT_FAILED`
    /// carries the failure code and no signal information at all.
    fn wait_failed() -> RecordedHandleObservation {
        // The code the seam raises. The oracle only needs a real, non-zero
        // category to be carried with the failure.
        const ERROR_INVALID_HANDLE: u32 = 6;
        RecordedHandleObservation {
            wait_result: WAIT_FAILED,
            wait_observed: false,
            handle_thread_id: None,
            wait_last_error: ERROR_INVALID_HANDLE,
            identity_last_error: 0,
        }
    }

    fn record(
        tid: u32,
        instance: u64,
        handle_value: u64,
        state: RecordedInstanceState,
    ) -> RecordedInstance {
        RecordedInstance {
            tid,
            instance,
            handle_value,
            state,
        }
    }

    #[test]
    fn a_terminated_thread_never_keeps_owning_its_numeric_handle() {
        assert_eq!(
            recorded_instance_state(10, observed(WAIT_OBJECT_0, None)),
            RecordedInstanceState::Stale,
            "WAIT_OBJECT_0 means the thread terminated; the handle is not ownership"
        );
    }

    #[test]
    fn a_failed_wait_is_an_observation_failure_not_a_termination_proof() {
        let failed = wait_failed();
        assert_ne!(
            failed.wait_last_error, 0,
            "the failing wait carries the GetLastError category it was observed with"
        );
        assert_eq!(
            recorded_instance_state(10, failed),
            RecordedInstanceState::Unobserved,
            "WAIT_FAILED is the wait failing, so the record stays unresolved and never settles"
        );
        assert_eq!(
            observed(WAIT_OBJECT_0, None).wait_last_error,
            0,
            "a successful observation carries no failure category"
        );
    }

    #[test]
    fn a_numeric_value_that_names_another_thread_is_not_this_instance() {
        assert_eq!(
            recorded_instance_state(10, observed(258, Some(11))),
            RecordedInstanceState::Stale,
            "the value was handed to tid 11, so instance (10) no longer owns it"
        );
    }

    #[test]
    fn only_a_matching_thread_identity_authorizes_the_handle() {
        assert_eq!(
            recorded_instance_state(10, observed(258, Some(10))),
            RecordedInstanceState::Live
        );
        assert_eq!(
            recorded_instance_state(10, observed(258, None)),
            RecordedInstanceState::Unobserved,
            "an unreadable id retains the owner but cannot authorize handle access"
        );
    }

    #[test]
    fn an_unobserved_record_is_never_retired_to_let_a_new_event_adopt() {
        // A wait failure is not a reuse proof. Retiring this record would let a
        // later create event take a value the record may still own, so the event
        // is refused and the unresolved record keeps its ownership instead.
        let records = [record(10, 1, 0x44, RecordedInstanceState::Unobserved)];
        assert_eq!(
            resolve_adoption(&records, 11, 0x44),
            Adoption::Unresolved {
                tid: 10,
                instance: 1
            },
            "an unobserved record blocks the numeric collision instead of being reclaimed"
        );
        assert_eq!(
            resolve_adoption(&records, 10, 0x44),
            Adoption::Unresolved {
                tid: 10,
                instance: 1
            },
            "the same tid is blocked by the unobserved record too"
        );
    }

    #[test]
    fn a_reused_numeric_handle_is_adopted_as_a_new_instance() {
        // The R2 sequence: instance 1 (tid 10, handle 0x44) terminated, so the
        // kernel may hand 0x44 to tid 11. The record must be retired rather
        // than blocking the adoption, and the value must never be identity.
        let records = [record(10, 1, 0x44, RecordedInstanceState::Stale)];
        assert_eq!(
            resolve_adoption(&records, 11, 0x44),
            Adoption::Adopt { stale: vec![0] }
        );
    }

    #[test]
    fn a_live_instance_still_refuses_a_duplicate_adoption() {
        let records = [record(10, 1, 0x44, RecordedInstanceState::Live)];
        assert_eq!(
            resolve_adoption(&records, 10, 0x44),
            Adoption::Duplicate {
                tid: 10,
                instance: 1
            }
        );
    }

    #[test]
    fn an_unrelated_live_record_is_never_retired() {
        let records = [record(7, 1, 0x99, RecordedInstanceState::Live)];
        assert_eq!(
            resolve_adoption(&records, 11, 0x44),
            Adoption::Adopt { stale: vec![] }
        );
    }

    #[test]
    fn a_collision_resolves_by_instance_liveness_not_by_the_numeric_value() {
        // Two records, one numeric collision each. Only the record the OS no
        // longer reports is reclaimed; a live record keeps blocking the event
        // instead of losing its value to the newer event.
        let records = [
            record(10, 1, 0x44, RecordedInstanceState::Stale),
            record(20, 2, 0x99, RecordedInstanceState::Live),
        ];
        assert_eq!(
            resolve_adoption(&records, 11, 0x44),
            Adoption::Adopt { stale: vec![0] },
            "a stale numeric collision is reclaimed, and the unrelated live record is kept"
        );
        assert_eq!(
            resolve_adoption(&records, 30, 0x99),
            Adoption::Duplicate {
                tid: 20,
                instance: 2
            },
            "a live record blocks any event that would share its tid"
        );
    }

    #[test]
    fn rebase_owned_break_addresses_rebases_deduplicates_and_fails_closed() {
        let rebased = rebase_owned_break_addresses(
            0x7ff8_0000_0000,
            &[
                0x7ff8_000a_1230,
                0x7ff8_000a_1240,
                0x7ff8_000a_1230, // duplicate
            ],
            0x7ff9_1000_0000,
            0x0020_0000,
        );
        assert_eq!(
            rebased,
            Ok(vec![0x7ff9_100a_1230, 0x7ff9_100a_1240]),
            "different target ntdll base rebases cleanly"
        );

        // Underflow (symbol below local_base) and out-of-range offset are ignored;
        // valid symbol in the same list still rebases.
        let filtered = rebase_owned_break_addresses(
            0x7ff8_0000_0000,
            &[
                0x7ff7_ffff_ff00, // underflow
                0x7ff8_0020_0000, // offset == target_size (out of range)
                0x7ff8_0005_0000, // valid
            ],
            0x7ff9_1000_0000,
            0x0020_0000,
        );
        assert_eq!(
            filtered,
            Ok(vec![0x7ff9_1005_0000]),
            "valid rebased symbol survives filtered invalid entries"
        );

        // All symbols out of range / overflow / empty fail closed with NativeDispatch.
        for (local_base, symbols, target_base, target_size) in [
            (0x7ff8_0000_0000, &[][..], 0x7ff9_1000_0000, 0x0020_0000),
            (
                0x7ff8_0000_0000,
                &[0x7ff7_0000_0000, 0x7ff8_0020_0000][..],
                0x7ff9_1000_0000,
                0x0020_0000,
            ),
            (
                0x7ff8_0000_0000,
                &[0x7ff8_0000_1000][..],
                u64::MAX - 0x100,
                0x2000,
            ),
            (0, &[0x1000][..], 0x7ff9_1000_0000, 0x0020_0000),
            (0x7ff8_0000_0000, &[0x7ff8_0000_1000][..], 0, 0x0020_0000),
            (
                0x7ff8_0000_0000,
                &[0x7ff8_0000_1000][..],
                0x7ff9_1000_0000,
                0,
            ),
        ] {
            let outcome =
                rebase_owned_break_addresses(local_base, symbols, target_base, target_size);
            assert!(
                matches!(outcome, Err(RuntimeError::NativeDispatch { .. })),
                "invalid or empty owned breakpoint addresses must fail closed: {outcome:?}"
            );
        }
    }

    #[test]
    fn debug_registers_restored_ignores_reserved_dr7_bit10_and_dr6_reserved_bits() {
        let saved = [0, 0, 0, 0, 0, 0];
        let clean_hw = [0, 0, 0, 0, 0xFFFF_0FF0, 0x400];
        assert!(debug_registers_restored(saved, clean_hw));
        assert!(debug_registers_restored(clean_hw, saved));

        // Active DR7=0x405 or L0=1 fails closed.
        assert!(!debug_registers_restored(
            saved,
            [0, 0, 0, 0, 0xFFFF_0FF0, 0x405]
        ));
        assert!(!debug_registers_restored(saved, [0, 0, 0, 0, 0, 0x1]));
        // Non-zero DR0..DR3 fails closed.
        assert!(!debug_registers_restored(
            saved,
            [0x7FF7_64D4_0B80, 0, 0, 0, 0, 0x400]
        ));
        // Non-zero R/W or LEN condition bits in upper DR7 word fail closed.
        assert!(!debug_registers_restored(
            saved,
            [0, 0, 0, 0, 0, 0x0001_0400]
        ));
        // Non-zero DR6 status bits (B0..B3 / BD / BS / BT) fail closed.
        assert!(!debug_registers_restored(saved, [0, 0, 0, 0, 0x1, 0x400]));
    }

    #[test]
    fn amd64_context_flag_constants_match_winnt_spec() {
        assert_eq!(CONTEXT_AMD64, 0x0010_0000);
        assert_eq!(CONTEXT_DEBUG_REGISTERS, 0x0010_0010);
        assert_eq!(CONTEXT_ALL_AMD64, 0x0010_001F);
        assert_ne!(
            CONTEXT_ALL_AMD64, 0x0010_003B,
            "regression guard against invalid x86 CONTEXT_EXTENDED_REGISTERS bit 0x20"
        );
    }
}
