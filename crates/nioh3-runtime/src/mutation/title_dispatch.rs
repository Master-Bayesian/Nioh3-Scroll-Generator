//! PC 3.0.2.0 and PC 3.1.1.0 only. A review selects one fixed native path. There is no
//! address, machine code, receiver or function argument in the wire request.
#[cfg(test)]
#[path = "title_dispatch_tests.rs"]
mod tests;
use super::native_abi::{
    marker, save_xmm, CodeBuilder, LiveAddLayout, PC_V30002_LIVE_ADD, PC_V30101_LIVE_ADD,
};
use super::native_executor::windows_transport::{
    cleanup_barrier, enroll, thread_cleanup_complete, verify_post_resume_debug_registers,
    DispatchDiagnostics, DispatchWindow, EventBudget,
};
use super::win_session::{
    DebugEvent, DebugSession, RuntimeOwnerSession, ThreadContext, ThreadRestoreAccounting,
    WindowsDebugSession, EXCEPTION_BREAKPOINT, EXCEPTION_SINGLE_STEP,
};
use crate::{pc30001, player_build::PlayerBuild, title_progress::Review, RuntimeError};
use std::time::{Duration, Instant};

/// Minimum committed, writable, non-guard stack headroom required below RSP
/// before redirecting the dispatch thread into the private shim.
pub(crate) const STACK_HEADROOM_BELOW: u64 = 0x4000;

#[derive(Clone, Copy)]
struct TitleDispatchTargets {
    layout: LiveAddLayout,
    player_rva: u64,
    dispatch_owner_rva: u64,
    wrapper_rva: u64,
    stat_global_rva: u64,
    eval_owner_ptr_rva: u64,
    expected_eval_owner_rva: u64,
    manager_ptr_rva: u64,
    expected_manager_rva: u64,
    gate_fn_rva: u64,
    ordinary_fn_rva: u64,
    event_fn_rva: u64,
    defeat_fn_rva: u64,
    eval_fn_rva: u64,
}

fn targets_for(build: PlayerBuild) -> Result<TitleDispatchTargets, RuntimeError> {
    match build {
        PlayerBuild::Pc30002 => Ok(TitleDispatchTargets {
            layout: PC_V30002_LIVE_ADD,
            player_rva: pc30001::V30002_PLAYER,
            dispatch_owner_rva: pc30001::V30002_DISPATCH_OWNER,
            wrapper_rva: 0x4EB50D0,
            stat_global_rva: 0x4EB50E8,
            eval_owner_ptr_rva: 0x48FAF88,
            expected_eval_owner_rva: 0x4F1C5E0,
            manager_ptr_rva: 0x48EC640,
            expected_manager_rva: 0x4F12150,
            gate_fn_rva: 0x581910,
            ordinary_fn_rva: 0x5810E8,
            event_fn_rva: 0x735AFC,
            defeat_fn_rva: 0xAE78E0,
            eval_fn_rva: 0xA7F834,
        }),
        PlayerBuild::Pc30101 => Ok(TitleDispatchTargets {
            layout: PC_V30101_LIVE_ADD,
            player_rva: pc30001::V30101_PLAYER,
            dispatch_owner_rva: pc30001::V30101_DISPATCH_OWNER,
            wrapper_rva: 0x4EBA0E0,
            stat_global_rva: 0x4EBA0F8,
            eval_owner_ptr_rva: 0x48FFFA8,
            expected_eval_owner_rva: 0x4F21610,
            manager_ptr_rva: 0x48F1630,
            expected_manager_rva: 0x4F17160,
            gate_fn_rva: 0x5819A0,
            ordinary_fn_rva: 0x581178,
            event_fn_rva: 0x73659C,
            defeat_fn_rva: 0xAE79E0,
            eval_fn_rva: 0xA7FCD4,
        }),
        PlayerBuild::Pc202 => Err(error()),
    }
}

#[derive(Clone, Copy)]
enum TitleCall {
    Ordinary { key: u32, target: u64 },
    Event { key: u16 },
    ExistingDefeat { key: u32, delta: u32 },
}
#[derive(Clone, Copy)]
struct Input {
    build: PlayerBuild,
    base: u64,
    roots: [u64; 4],
    map: Option<[u64; 5]>,
    call: TitleCall,
    current: u64,
    nonce: u64,
}
fn error() -> RuntimeError {
    RuntimeError::NativeDispatch {
        detail: "Unverified title dispatch".into(),
    }
}
impl Input {
    fn reviewed(r: &Review, nonce: u64) -> Option<Self> {
        let p = r.plan();
        let key = u32::try_from(p["key"].as_u64()?).ok()?;
        let current = p["current"].as_str()?.parse::<u64>().ok()?;
        let target = p["target"].as_str()?.parse::<u64>().ok()?;
        if !r.sites_verified
            || !crate::title_progress::valid_plan_for_build(r.build, p)
            || current >= target
            || nonce == 0
            || r.expected.is_none()
        {
            return None;
        }
        let call = match p["kind"].as_u64()? {
            0 if key < 900 && target <= 50_000_000 => TitleCall::Ordinary { key, target },
            1 if key < 0x200 && current == 0 && target == 1 => TitleCall::Event { key: key as u16 },
            2 if current <= 999_999_998
                && target <= 999_999_999
                && target - current <= 3
                && r.defeat.is_some() =>
            {
                TitleCall::ExistingDefeat {
                    key,
                    delta: (target - current) as u32,
                }
            }
            _ => return None,
        };
        if targets_for(r.build).is_err() {
            return None;
        }
        Some(Self {
            build: r.build,
            base: r.base,
            roots: r.roots,
            map: r.defeat,
            call,
            current,
            nonce,
        })
    }
    fn increments(self) -> u32 {
        match self.call {
            TitleCall::Ordinary { .. } | TitleCall::Event { .. } => 0,
            TitleCall::ExistingDefeat { delta, .. } => delta,
        }
    }
}
fn check64(c: &mut CodeBuilder, p: u64, v: u64, label: &'static str) {
    c.emit_imm64(0x49, 0xba, p);
    c.emit_imm64(0x49, 0xbb, v);
    c.emit_hex("4D 39 1A");
    c.jump32("0F 85", label);
}
fn check32(c: &mut CodeBuilder, p: u64, v: u32, label: &'static str) {
    c.emit_imm64(0x49, 0xba, p);
    c.emit_hex("41 81 3A");
    c.code.extend(v.to_le_bytes());
    c.jump32("0F 85", label);
}
fn check8(c: &mut CodeBuilder, p: u64, v: u8, label: &'static str) {
    c.emit_imm64(0x49, 0xba, p);
    c.emit_hex("41 80 3A");
    c.code.push(v);
    c.jump32("0F 85", label);
}
fn receiver(c: &mut CodeBuilder, r: u64, key: u32) {
    c.emit_imm64(0x48, 0xb9, r);
    c.code.push(0xba);
    c.code.extend(key.to_le_bytes());
}
fn image(input: Input) -> Result<Vec<u8>, RuntimeError> {
    let t = targets_for(input.build)?;
    let [o, w, r, b] = input.roots;
    let m = input.base;
    let e = m + t.expected_eval_owner_rva;
    let mut c = CodeBuilder::default();
    c.emit_hex("9C 50 51 52 41 50 41 51 41 52 41 53 48 81 EC 88 00 00 00");
    save_xmm(&mut c.code, 0x7f, 32);
    c.emit_hex("0F AE 9C 24 80 00 00 00");
    c.emit_call(m + t.gate_fn_rva);
    c.emit_hex("84 C0");
    c.jump32("0F 84", "blocked");
    marker(&mut c.code, 0x810, 1);
    for (p, v) in [
        (m + t.player_rva, o),
        (m + t.wrapper_rva, w),
        (w, o),
        (m + t.stat_global_rva, r),
        (r, b),
        (m + t.eval_owner_ptr_rva, e),
        (m + t.manager_ptr_rva, m + t.expected_manager_rva),
    ] {
        check64(&mut c, p, v, "stale");
    }
    match input.call {
        TitleCall::Ordinary { key, target } => {
            let cell = b + 16 + 8 * u64::from(key);
            check64(&mut c, cell, input.current, "stale");
            receiver(&mut c, r, key);
            c.emit_imm64(0x49, 0xb8, target);
            c.emit_call(m + t.ordinary_fn_rva);
            check64(&mut c, cell, target, "mixed");
        }
        TitleCall::Event { key } => {
            let cell = b + 0x1c30 + u64::from(key);
            check8(&mut c, cell, 0, "stale");
            receiver(&mut c, r, u32::from(key));
            c.emit_hex("41 B0 01");
            c.emit_call(m + t.event_fn_rva);
            check8(&mut c, cell, 1, "mixed");
        }
        TitleCall::ExistingDefeat { key, delta } => {
            let [head, len, buckets, mask, node] = input.map.ok_or_else(error)?;
            let count = u32::try_from(input.current).map_err(|_| error())?;
            for i in 0..delta {
                let failure = if i == 0 { "stale" } else { "mixed" };
                for (off, value) in [
                    (0x1e38, head),
                    (0x1e40, len),
                    (0x1e48, buckets),
                    (0x1e60, mask),
                ] {
                    check64(&mut c, b + off, value, failure);
                }
                check32(&mut c, node + 16, key, failure);
                check32(&mut c, node + 24, count + i, failure);
                receiver(&mut c, r, key);
                c.emit_call(m + t.defeat_fn_rva);
                check32(&mut c, node + 24, count + i + 1, "mixed");
                marker(&mut c.code, 0x808, i + 1);
            }
            check64(&mut c, m + t.eval_owner_ptr_rva, e, "mixed");
            receiver(&mut c, e, key);
            c.emit_call(m + t.eval_fn_rva);
        }
    }
    marker(&mut c.code, 0x80c, 1);
    for (label, value) in [("returned", 3), ("blocked", 1), ("stale", 2), ("mixed", 4)] {
        c.mark(label);
        marker(&mut c.code, 0x804, value);
        if value != 4 {
            c.jump32("E9", "finish")
        }
    }
    c.mark("finish");
    c.emit_imm64(0x48, 0xb8, input.nonce);
    c.emit_hex("48 89 05");
    c.code
        .extend((0x818_i32 - c.code.len() as i32 - 4).to_le_bytes());
    marker(&mut c.code, 0x800, 1);
    c.emit_hex("0F AE 94 24 80 00 00 00");
    save_xmm(&mut c.code, 0x6f, 32);
    c.emit_hex("48 81 C4 88 00 00 00 41 5B 41 5A 41 59 41 58 5A 59 58 9D");
    c.code.extend(t.layout.dispatch_signature);
    c.emit_hex("FF 25 00 00 00 00");
    c.code.extend((m + t.layout.dispatch_rva + 7).to_le_bytes());
    let mut bytes = c.finish()?;
    if bytes.len() >= 0x800 {
        return Err(error());
    }
    bytes.resize(4096, 0);
    Ok(bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    IdleTimeout,
    Cancelled,
    Refused,
    Blocked,
    Stale,
    Returned,
    Mixed,
    Unknown,
}

const DIAGNOSTIC_DETAIL_MAX_BYTES: usize = 256;
const DIAGNOSTIC_RESURRECTED_MAX: usize = 16;

fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// Bounded diagnostic summary carried on [`Report`] for internal durable
/// receipts (no raw stack traces or secrets, strings <= 256 UTF-8 bytes,
/// `resurrected_tids` <= 16 entries).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispatchDiagnosticSummary {
    pub failure_stage: Option<&'static str>,
    pub failure_detail: Option<String>,
    pub cleanup_detail: Option<String>,
    pub verification_passes: u32,
    pub resurrected_tids: Vec<(u32, u64)>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub cancelled: bool,
    pub completion: Completion,
    pub released: bool,
    pub acknowledged: bool,
    pub attempted: bool,
    pub marker: Option<[u8; 32]>,
    pub thread_accounting: ThreadRestoreAccounting,
    pub diagnostics: DispatchDiagnosticSummary,
}
fn decode(bytes: &[u8], input: Input) -> Option<Completion> {
    let raw: [u8; 32] = bytes.try_into().ok()?;
    if u64::from_le_bytes(raw[24..].try_into().ok()?) != input.nonce {
        return None;
    }
    let mut words = [0; 6];
    for (word, b) in words.iter_mut().zip(raw.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*b)
    }
    match words {
        [1, 1, 0, 0, 0, 0] => Some(Completion::Blocked),
        [1, 2, 0, 0, 1, 0] => Some(Completion::Stale),
        [1, 3, n, 1, 1, 0] if n == input.increments() => Some(Completion::Returned),
        [1, 4, n, 0, 1, 0] if n <= input.increments() => Some(Completion::Mixed),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub struct Attempt {
    pub tid: u32,
    pub instance: u64,
    pub stack: u64,
    pub allocation: u64,
    pub nonce: u64,
}
pub trait Evidence: Send + 'static {
    fn recheck(&self) -> bool;
    fn persist(&mut self, attempt: Attempt) -> bool;
    fn observe(&mut self, completion: Completion) -> bool;
}
fn qword(s: &mut impl DebugSession, at: u64) -> Result<u64, RuntimeError> {
    Ok(u64::from_le_bytes(
        s.read(at, 8)?.try_into().map_err(|_| error())?,
    ))
}
fn ptr(at: u64) -> bool {
    (0x10000..=0x7fff_ffff_fff8).contains(&at) && at.is_multiple_of(8)
}
fn idle(
    s: &mut impl RuntimeOwnerSession,
    b: u64,
    c: ThreadContext,
    t: TitleDispatchTargets,
) -> Result<bool, RuntimeError> {
    if !ptr(c.rsp)
        || c.rsp % 16 != 8
        || !ptr(c.rcx)
        || !s.has_writable_stack_headroom(c.rsp, STACK_HEADROOM_BELOW, 8)?
        || qword(s, c.rsp)? != b + t.layout.dispatch_return_rva
        || qword(s, b + t.dispatch_owner_rva)? != c.rcx
    {
        return Ok(false);
    }
    let q = qword(s, b + t.layout.scheduler_pointer_rva)?;
    Ok(ptr(q)
        && qword(s, c.rcx + t.layout.queue_begin_offset)?
            == qword(s, c.rcx + t.layout.queue_end_offset)?
        && s.read(q + t.layout.scheduler_pending_offset, 4)? == [0; 4]
        && s.read(q + t.layout.scheduler_ready_offset, 1)? == [1])
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeldEvent {
    LoopEvent(DebugEvent, bool),
    CleanupBarrier(DebugEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleasePhase {
    PendingRestore,
    RestoredPendingVerify,
    VerifiedPendingDetach,
    Detached,
}

struct Flight {
    input: Input,
    allocation: Option<u64>,
    held: Option<HeldEvent>,
    entry: Option<(Attempt, ThreadContext)>,
    marker: Option<[u8; 32]>,
    acknowledged: bool,
    completion: Completion,
    initial_break: bool,
    release_phase: ReleasePhase,
    thread_accounting: ThreadRestoreAccounting,
    diagnostics: DispatchDiagnosticSummary,
}
impl Flight {
    fn new(input: Input) -> Self {
        Self {
            input,
            allocation: None,
            held: None,
            entry: None,
            marker: None,
            acknowledged: false,
            completion: Completion::Refused,
            initial_break: false,
            release_phase: ReleasePhase::PendingRestore,
            thread_accounting: ThreadRestoreAccounting::default(),
            diagnostics: DispatchDiagnosticSummary::default(),
        }
    }
    fn record_failure(&mut self, stage: &'static str, detail: &str) {
        if self.diagnostics.failure_stage.is_none() {
            self.diagnostics.failure_stage = Some(stage);
            self.diagnostics.failure_detail =
                Some(truncate_utf8_bytes(detail, DIAGNOSTIC_DETAIL_MAX_BYTES));
        }
    }
    fn record_cleanup_error(&mut self, detail: &str) {
        self.diagnostics.cleanup_detail =
            Some(truncate_utf8_bytes(detail, DIAGNOSTIC_DETAIL_MAX_BYTES));
    }
    fn record_resurrected(&mut self, tid: u32, instance: u64) {
        let pair = (tid, instance);
        if self.diagnostics.resurrected_tids.len() < DIAGNOSTIC_RESURRECTED_MAX
            && !self.diagnostics.resurrected_tids.contains(&pair)
        {
            self.diagnostics.resurrected_tids.push(pair);
        }
    }
    fn refresh_accounting(&mut self, s: &impl RuntimeOwnerSession) {
        let snapshot = s.runtime_owner_snapshot();
        self.thread_accounting = ThreadRestoreAccounting::from_snapshot(&snapshot);
    }
    fn resume(&mut self, s: &mut impl DebugSession) -> Result<(), RuntimeError> {
        if let Some(held) = self.held {
            let (e, handled) = match held {
                HeldEvent::LoopEvent(e, handled) => (e, handled),
                HeldEvent::CleanupBarrier(e) => (e, true),
            };
            s.resume(&e, handled)?;
            self.held = None;
        }
        Ok(())
    }
    fn prepare(&mut self, s: &mut impl RuntimeOwnerSession) -> Result<(), RuntimeError> {
        let bytes = image(self.input)?;
        let addr = s.allocate(bytes.len())?;
        self.allocation = Some(addr);
        if !ptr(addr) || addr.abs_diff(self.input.base) < 0x5000000 {
            return Err(error());
        }
        s.write(addr, &bytes)?;
        if s.read(addr, bytes.len())? != bytes {
            return Err(error());
        }
        s.flush_instruction_cache(addr, 0x800)?;
        s.attach()
    }
    fn step(
        &mut self,
        s: &mut impl RuntimeOwnerSession,
        h: &mut impl Evidence,
        event: DebugEvent,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(), RuntimeError> {
        let t = targets_for(self.input.build)?;
        let b = self.input.base;
        let entry = b + t.layout.dispatch_rva;
        let tid = event.tid;
        self.held = Some(HeldEvent::LoopEvent(event, !event.is_exception()));
        if event.pid != 0 && event.pid != s.pid() {
            return Err(error());
        }
        if event.is_create_process() || event.is_create_thread() {
            if self.entry.is_some() {
                // Once `entry` is latched and non-dispatch threads have been
                // disarmed, adopt newly created threads without arming them.
                let handle = event.thread_handle.ok_or_else(error)?;
                s.adopt_thread(event.tid, handle)?;
            } else if !enroll(s, &event, entry, entry + 7)? {
                return Err(error());
            }
        } else if event.is_exit_process() {
            self.allocation = None;
            return Err(RuntimeError::NativeDispatch {
                detail: "Process exited during title dispatch".into(),
            });
        } else if event.exception_code == Some(EXCEPTION_BREAKPOINT) {
            if !self.initial_break && s.is_owned_breakpoint(&event) {
                self.initial_break = true;
                self.held = Some(HeldEvent::LoopEvent(event, true));
            } else {
                // Foreign or unexpected breakpoint: do not consume initial_break or swallow it.
                self.held = Some(HeldEvent::LoopEvent(event, false));
            }
        } else if event.exception_code == Some(EXCEPTION_SINGLE_STEP) {
            let mut c = s.context(tid)?;
            let which = c.dr6 & 0xe00f;
            if !s.is_owned_single_step(tid, &c) {
                if let Some(instance) = s.resurrected_or_owned_single_step_instance(tid, &c) {
                    self.held = Some(HeldEvent::LoopEvent(event, true));
                    self.record_resurrected(tid, instance);
                    c.dr6 &= !which;
                    c.eflags |= 0x10000;
                    s.set_context(tid, &c)?;
                    s.clear_thread_debug_registers_now(tid)?;
                }
                return self.resume(s);
            }
            let Some(instance) = s.stopped_instance(tid) else {
                return self.resume(s);
            };
            self.held = Some(HeldEvent::LoopEvent(event, true));
            c.dr6 &= !which;
            c.eflags |= 0x10000;
            if which == 1 && self.entry.is_none() && idle(s, b, c, t)? {
                let allocation = self.allocation.ok_or_else(error)?;
                // Disarm every non-dispatch thread BEFORE `hooks.recheck()` (~1 s
                // freeze) and `ContinueDebugEvent(DR0)` so alertable-wait threads
                // cannot wake into `KiInitializeUserApc` while still armed.
                s.disarm_other_threads(tid)?;
                if s.module_base()? != b
                    || !h.recheck()
                    || s.read(allocation, 4096)? != image(self.input)?
                {
                    self.completion = Completion::Stale;
                    return Err(error());
                }
                let a = Attempt {
                    tid,
                    instance,
                    stack: c.rsp,
                    allocation,
                    nonce: self.input.nonce,
                };
                // Linearization point shared with job.cancel and shutdown. A later
                // cancellation is evidence only, never a substitute for completion.
                if cancel
                    .compare_exchange(
                        false,
                        false,
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                    )
                    .is_err()
                {
                    self.completion = Completion::Cancelled;
                    return Err(error());
                }
                if !h.persist(a) {
                    return Err(error());
                }
                self.entry = Some((a, c));
                self.completion = Completion::Unknown;
                c.rip = allocation;
            } else if which == 2 {
                if let Some((a, original)) = self.entry {
                    if a.tid == tid
                        && a.instance == instance
                        && c.rsp == a.stack - 0x48
                        && qword(s, a.stack)? == b + t.layout.dispatch_return_rva
                        && qword(s, a.stack - 8)? == original.rbx
                        && qword(s, a.stack - 16)? == original.rdi
                        && s.read(entry, 7)? == t.layout.dispatch_signature
                    {
                        let marker = s.read(a.allocation + 0x800, 32)?;
                        if let Some(done) = decode(&marker, self.input) {
                            let base_matches = s.module_base()? == b;
                            s.set_context(tid, &c)?;
                            self.marker = marker.try_into().ok();
                            self.acknowledged = true;
                            if base_matches && h.observe(done) {
                                self.completion = done
                            } else {
                                self.completion = Completion::Mixed
                            }
                            return Ok(());
                        }
                    }
                }
            }
            s.set_context(tid, &c)?;
        }
        self.resume(s)
    }
    fn pump(
        &mut self,
        s: &mut impl RuntimeOwnerSession,
        h: &mut impl Evidence,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(), RuntimeError> {
        let start = Instant::now();
        let mut budget = EventBudget::default();
        while budget
            .next(
                DispatchWindow::PRODUCT,
                start.elapsed(),
                self.entry.is_some(),
            )
            .is_ok()
        {
            if self.entry.is_none() && cancel.load(std::sync::atomic::Ordering::Acquire) {
                self.completion = Completion::Cancelled;
                return Err(error());
            }
            if let Some(event) = s.wait(100)? {
                self.step(s, h, event, cancel)?;
                if self.acknowledged {
                    return Ok(());
                }
            }
        }
        if self.entry.is_none() {
            self.completion = Completion::IdleTimeout
        }
        Err(error())
    }
    fn release(&mut self, s: &mut impl RuntimeOwnerSession) -> Result<(), RuntimeError> {
        if self.entry.is_some() && !self.acknowledged {
            let err = error();
            self.record_cleanup_error(&err.message());
            return Err(err);
        }
        let mut diag = DispatchDiagnostics::default();
        if self.release_phase == ReleasePhase::PendingRestore {
            if s.attached() {
                if !matches!(self.held, Some(HeldEvent::CleanupBarrier(_))) {
                    // Never treat a LoopEvent (ack_event, fake CREATE_THREAD, or LOAD_DLL)
                    // as a process-freezing restore barrier. Clear our local held wrapper
                    // so `cleanup_barrier` -> `begin_cleanup_barrier()` continues the
                    // pending event cleanly before raising an owned breakpoint barrier.
                    self.held = None;
                    let barrier = match cleanup_barrier(s, &mut diag) {
                        Ok(barrier) => barrier,
                        Err(err) => {
                            self.refresh_accounting(s);
                            self.record_cleanup_error(&err.message());
                            return Err(err);
                        }
                    };
                    self.held = Some(HeldEvent::CleanupBarrier(barrier));
                }
                if let Err(err) = s.restore_threads() {
                    self.refresh_accounting(s);
                    self.record_cleanup_error(&err.message());
                    return Err(err);
                }
                let snapshot = s.runtime_owner_snapshot();
                self.thread_accounting = ThreadRestoreAccounting::from_snapshot(&snapshot);
                if !thread_cleanup_complete(&snapshot) || !self.thread_accounting.is_complete() {
                    let err = RuntimeError::HookRestoreUnverified {
                        detail: "Thread cleanup accounting is incomplete after restore".to_string(),
                    };
                    self.record_cleanup_error(&err.message());
                    return Err(err);
                }
            } else {
                self.refresh_accounting(s);
            }
            self.release_phase = ReleasePhase::RestoredPendingVerify;
        }
        if self.release_phase == ReleasePhase::RestoredPendingVerify {
            if let Some(addr) = self.allocation {
                if let Err(err) = s.free(addr) {
                    self.record_cleanup_error(&err.message());
                    return Err(err);
                }
                self.allocation = None;
            }
            if s.attached() {
                let barrier = match self.held.take() {
                    Some(HeldEvent::CleanupBarrier(barrier)) => barrier,
                    Some(HeldEvent::LoopEvent(..)) | None => match cleanup_barrier(s, &mut diag) {
                        Ok(barrier) => barrier,
                        Err(err) => {
                            self.refresh_accounting(s);
                            self.record_cleanup_error(&err.message());
                            return Err(err);
                        }
                    },
                };
                let (final_barrier, verification) =
                    match verify_post_resume_debug_registers(s, &mut diag, barrier) {
                        Ok(result) => result,
                        Err(failure) => {
                            self.diagnostics.verification_passes = self
                                .diagnostics
                                .verification_passes
                                .saturating_add(failure.verification.passes);
                            for hit in failure.verification.resurrected {
                                self.record_resurrected(hit.tid, hit.instance);
                            }
                            self.held = s.pending_owned_barrier().map(HeldEvent::CleanupBarrier);
                            self.refresh_accounting(s);
                            self.release_phase = ReleasePhase::PendingRestore;
                            self.record_cleanup_error(&failure.error.message());
                            return Err(failure.error);
                        }
                    };
                self.diagnostics.verification_passes = self
                    .diagnostics
                    .verification_passes
                    .saturating_add(verification.passes);
                for hit in verification.resurrected {
                    self.record_resurrected(hit.tid, hit.instance);
                }
                self.held = Some(HeldEvent::CleanupBarrier(final_barrier));
                let snapshot = s.runtime_owner_snapshot();
                self.thread_accounting = ThreadRestoreAccounting::from_snapshot(&snapshot);
                if !thread_cleanup_complete(&snapshot) || !self.thread_accounting.is_complete() {
                    self.release_phase = ReleasePhase::PendingRestore;
                    let err = RuntimeError::HookRestoreUnverified {
                        detail:
                            "Thread cleanup accounting is incomplete after post-resume verification"
                                .to_string(),
                    };
                    self.record_cleanup_error(&err.message());
                    return Err(err);
                }
            }
            self.release_phase = ReleasePhase::VerifiedPendingDetach;
        }
        if self.release_phase == ReleasePhase::VerifiedPendingDetach {
            if let Err(err) = self.resume(s) {
                self.record_cleanup_error(&err.message());
                return Err(err);
            }
            if s.attached() {
                if let Err(err) = s.detach() {
                    self.refresh_accounting(s);
                    self.record_cleanup_error(&err.message());
                    return Err(err);
                }
            }
            let snapshot = s.runtime_owner_snapshot();
            self.thread_accounting = ThreadRestoreAccounting::from_snapshot(&snapshot);
            if s.attached()
                || !thread_cleanup_complete(&snapshot)
                || !self.thread_accounting.is_complete()
            {
                let err = RuntimeError::HookRestoreUnverified {
                    detail: "Debugger detach or thread cleanup is incomplete".to_string(),
                };
                self.record_cleanup_error(&err.message());
                return Err(err);
            }
            self.diagnostics.cleanup_detail = None;
            self.release_phase = ReleasePhase::Detached;
        }
        Ok(())
    }
    fn report(&self, released: bool, cancel: &std::sync::atomic::AtomicBool) -> Report {
        Report {
            cancelled: cancel.load(std::sync::atomic::Ordering::SeqCst),
            completion: self.completion,
            released,
            attempted: self.entry.is_some(),
            marker: self.marker,
            acknowledged: self.acknowledged,
            thread_accounting: self.thread_accounting.clone(),
            diagnostics: self.diagnostics.clone(),
        }
    }
}

/// A retained session stays on its creating OS thread. The host can observe
/// cleanup but cannot issue a second call through this handle.
pub struct Owner {
    thread: std::thread::JoinHandle<()>,
    proof: std::sync::Arc<std::sync::OnceLock<Report>>,
}
impl Owner {
    pub fn released(&self) -> Option<Report> {
        if self.thread.is_finished() {
            self.proof.get().cloned()
        } else {
            None
        }
    }
}
pub fn dispatch(
    review: &Review,
    mut hooks: impl Evidence,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Report, Option<Owner>), RuntimeError> {
    use std::hash::BuildHasher;
    use std::sync::{mpsc, Arc};
    let identity = &review.response["title_progress_review"];
    let pid =
        u32::try_from(identity["process_id"].as_u64().ok_or_else(error)?).map_err(|_| error())?;
    let birth = identity["process_birth"]
        .as_str()
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(error)?;
    let nonce =
        std::collections::hash_map::RandomState::new().hash_one((pid, birth, Instant::now()));
    let input = Input::reviewed(review, nonce).ok_or_else(error)?;
    let (tx, rx) = mpsc::channel();
    let cancelled = cancel.clone();
    let clean = Arc::new(std::sync::OnceLock::new());
    let proof = clean.clone();
    let thread = std::thread::Builder::new()
        .name("title-owner".into())
        .spawn(move || {
            let mut flight = Flight::new(input);
            let mut s = match WindowsDebugSession::open(pid, crate::GAME_MODULE_NAME) {
                Ok(session) => session,
                Err(err) => {
                    flight.record_failure("open", &err.message());
                    let report = flight.report(true, &cancelled);
                    let _ = proof.set(report.clone());
                    let _ = tx.send(report);
                    return;
                }
            };
            let check_same = |s: &mut WindowsDebugSession| -> Result<(), String> {
                let actual_base = s.module_base().map_err(|err| err.message())?;
                if actual_base != input.base {
                    return Err(format!(
                        "module base mismatch: expected {:#x}, actual {:#x}",
                        input.base, actual_base
                    ));
                }
                let actual_birth = s.creation_time().map_err(|err| err.message())?;
                if actual_birth != birth.to_string() {
                    return Err(format!(
                        "process birth mismatch: expected {birth}, actual {actual_birth}"
                    ));
                }
                Ok(())
            };
            if let Err(detail) = check_same(&mut s) {
                flight.record_failure("same1", &detail);
            } else if !hooks.recheck() {
                flight.record_failure("recheck", "review recheck failed before debugger attach");
            } else if let Err(err) = flight.prepare(&mut s) {
                flight.record_failure("prepare", &err.message());
            } else if let Err(detail) = check_same(&mut s) {
                flight.record_failure("same2", &detail);
            } else if let Err(err) = flight.pump(&mut s, &mut hooks, &cancelled) {
                flight.record_failure("pump", &err.message());
            }
            let released = match flight.release(&mut s) {
                Ok(()) => true,
                Err(err) => {
                    flight.record_failure("release", &err.message());
                    flight.record_cleanup_error(&err.message());
                    false
                }
            };
            if released {
                let _ = proof.set(flight.report(true, &cancelled));
            }
            let _ = tx.send(flight.report(released, &cancelled));
            if released {
                return;
            }
            loop {
                if crate::process_creation_filetime(pid).is_ok_and(|now| now != Some(birth)) {
                    break;
                }
                if flight.entry.is_some() && !flight.acknowledged && flight.resume(&mut s).is_ok() {
                    let _ = flight.pump(&mut s, &mut hooks, &cancelled);
                }
                if flight.release(&mut s).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = proof.set(flight.report(true, &cancelled));
        })
        .map_err(|_| error())?;
    let owner = Owner {
        thread,
        proof: clean,
    };
    match rx.recv() {
        Ok(report) => {
            let retained = (!report.released).then_some(owner);
            Ok((report, retained))
        }
        Err(_) => Ok((
            Report {
                cancelled: cancel.load(std::sync::atomic::Ordering::SeqCst),
                completion: Completion::Unknown,
                attempted: true,
                marker: None,
                released: false,
                acknowledged: false,
                thread_accounting: ThreadRestoreAccounting::default(),
                diagnostics: DispatchDiagnosticSummary::default(),
            },
            Some(owner),
        )),
    }
}
