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
use crate::title_progress::{canonical_count, DefeatWitness, Guard, Review, MAX_DISPATCH_GUARDS};
use crate::{pc30001, player_build::PlayerBuild, RuntimeError};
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
    AbsentDefeat { key: u32, delta: u32 },
}
#[derive(Clone)]
struct Input {
    build: PlayerBuild,
    base: u64,
    roots: [u64; 4],
    map: Option<DefeatWitness>,
    checks: Vec<Guard>,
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
        let current = canonical_count(&p["current"])?;
        let target = canonical_count(&p["target"])?;
        if !r.sites_verified
            || !crate::title_progress::valid_plan_for_build(r.build, p)
            || current >= target
            || nonce == 0
            || r.expected.is_none()
        {
            return None;
        }
        let world = r.world.as_ref()?;
        let claims = r.claims.as_ref()?;
        let insertions = p["siblings"]
            .as_array()?
            .iter()
            .filter(|s| s["before"] == "absent" && s["after"] == "acquired")
            .map(|s| u32::try_from(s["id"].as_u64()?).ok())
            .collect::<Option<Vec<_>>>()?;
        if world.checks.is_empty() || claims.checks.is_empty() || insertions != claims.insertions {
            return None;
        }
        let mut checks = world.checks.clone();
        checks.extend_from_slice(&claims.checks);
        if let Some(witness) = &r.defeat {
            let rows = r.response["title_progress_review"]["titles"].as_array()?;
            let mut found = 0;
            for row in rows
                .iter()
                .filter(|row| row["kind"] == 2 && row["key"] == key)
            {
                let origin_matches = match witness {
                    DefeatWitness::Existing { .. } => {
                        row["availability"] == "present" && row["count"] == p["current"]
                    }
                    DefeatWitness::Absent { .. } => {
                        row["availability"] == "absent"
                            && row.get("count").is_some_and(serde_json::Value::is_null)
                            && row["max_target"] == row["max_delta"]
                            && canonical_count(&row["max_target"])
                                .is_some_and(|n| (target..=3).contains(&n))
                    }
                };
                if row["editable"] != true || !origin_matches {
                    return None;
                }
                found += 1;
            }
            if found == 0 || found != p["siblings"].as_array()?.len() {
                return None;
            }
        }
        let call = match (p["kind"].as_u64()?, r.defeat.as_ref()) {
            (0, None) if key < 900 && target <= 50_000_000 => TitleCall::Ordinary { key, target },
            (1, None) if key < 0x200 && current == 0 && target == 1 => {
                TitleCall::Event { key: key as u16 }
            }
            (
                2,
                Some(DefeatWitness::Existing {
                    key: found, checks, ..
                }),
            ) if key != 0
                && *found == key
                && !checks.is_empty()
                && target <= 999_999_999
                && target - current <= 3 =>
            {
                TitleCall::ExistingDefeat {
                    key,
                    delta: (target - current) as u32,
                }
            }
            (
                2,
                Some(DefeatWitness::Absent {
                    observation,
                    sentinel,
                    checks,
                }),
            ) if key != 0
                && observation.key == key
                && current == 0
                && target <= 3
                && observation.binds(r.build, r.roots[3], *sentinel, checks) =>
            {
                TitleCall::AbsentDefeat {
                    key,
                    delta: target as u32,
                }
            }
            _ => return None,
        };
        if targets_for(r.build).is_err()
            || checks.len() + r.defeat.as_ref().map_or(0, |d| d.checks().len())
                > MAX_DISPATCH_GUARDS
        {
            return None;
        }
        Some(Self {
            build: r.build,
            base: r.base,
            roots: r.roots,
            map: r.defeat.clone(),
            checks,
            call,
            current,
            nonce,
        })
    }
    fn increments(&self) -> u32 {
        match self.call {
            TitleCall::Ordinary { .. } | TitleCall::Event { .. } => 0,
            TitleCall::ExistingDefeat { delta, .. } | TitleCall::AbsentDefeat { delta, .. } => {
                delta
            }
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
// A local, read-only comparison routine is shared by every call site. RET
// preserves ZF from the first mismatch or the final successful comparison.
// The marker remains at +0x800 regardless of the verified path lengths.
fn require_review(c: &mut CodeBuilder, failure: &'static str) {
    c.jump32("E8", "review");
    c.jump32("0F 85", failure);
}

fn review_checks(input: &Input, t: TitleDispatchTargets) -> Result<Vec<Guard>, RuntimeError> {
    let [owner, wrapper, record, body] = input.roots;
    let base = input.base;
    let mut checks = vec![
        Guard::Qword(base + t.player_rva, owner),
        Guard::Qword(base + t.wrapper_rva, wrapper),
        Guard::Qword(wrapper, owner),
        Guard::Qword(base + t.stat_global_rva, record),
        Guard::Qword(record, body),
        Guard::Qword(
            base + t.eval_owner_ptr_rva,
            base + t.expected_eval_owner_rva,
        ),
        Guard::Qword(base + t.manager_ptr_rva, base + t.expected_manager_rva),
    ];
    checks.extend_from_slice(&input.checks);
    match (input.call, input.map.as_ref()) {
        (TitleCall::Ordinary { .. } | TitleCall::Event { .. }, None) => {}
        (
            TitleCall::ExistingDefeat { key, delta: 1..=3 },
            Some(DefeatWitness::Existing {
                key: found,
                checks: path,
                ..
            }),
        ) if *found == key && !path.is_empty() => checks.extend_from_slice(path),
        (
            TitleCall::AbsentDefeat { key, delta: 1..=3 },
            Some(DefeatWitness::Absent {
                observation,
                sentinel,
                checks: miss,
            }),
        ) if input.current == 0
            && key > 0
            && key == observation.key
            && !miss.is_empty()
            && observation.binds(input.build, input.roots[3], *sentinel, miss)
            && crate::title_progress::InsertionObservation::separates_vector(
                body, miss, &checks,
            ) =>
        {
            checks.extend_from_slice(miss)
        }
        _ => return Err(error()),
    }
    if checks.len() > MAX_DISPATCH_GUARDS + 7 {
        return Err(error());
    }
    Ok(checks)
}

fn emit_checks(c: &mut CodeBuilder, checks: &[Guard], done: &'static str) {
    for &check in checks {
        match check {
            Guard::Qword(at, value) => check64(c, at, value, done),
            Guard::Dword(at, value) => check32(c, at, value, done),
            Guard::Word(at, value) => {
                c.emit_imm64(0x49, 0xba, at);
                c.emit_hex("66 41 81 3A");
                c.code.extend(value.to_le_bytes());
                c.jump32("0F 85", done);
            }
            Guard::Byte(at, value) => check8(c, at, value, done),
        }
    }
    c.mark(done);
    c.emit_hex("C3");
}

// The extra 16 bytes keep the payload at [rsp+0x88] beyond the saved
// MXCSR and XMM area. No scratch state is written into the completion block.
fn check_inserted(c: &mut CodeBuilder, count: u32) {
    c.emit_hex("48 8B 84 24 88 00 00 00"); // mov rax, [rsp+0x88]
    c.jump32("E8", "inserted");
    c.jump32("0F 85", "mixed");
    c.emit_hex("81 38"); // cmp dword ptr [rax], count
    c.code.extend(count.to_le_bytes());
    c.jump32("0F 85", "mixed");
}

fn emit_inserted(c: &mut CodeBuilder, input: &Input, key: u32) -> Result<(), RuntimeError> {
    let Some(DefeatWitness::Absent {
        observation,
        sentinel,
        ..
    }) = &input.map
    else {
        return Err(error());
    };
    let at = input.roots[3] + crate::title_progress::DEFEAT_MAP_OFFSET;
    c.mark("inserted");
    // The shared prefix contains only roots, world, order and claim guards.
    // The initial miss suffix can reference retired storage and is never
    // executed again, even just before evaluation at delta one.
    c.jump32("E8", "common");
    c.jump32("0F 85", "post_checked");
    for (offset, value) in [
        (8, *sentinel),
        (0x10, observation.n_before + 1),
        (0x38, observation.b_after),
        (0x30, observation.b_after - 1),
    ] {
        check64(c, at + offset, value, "post_checked");
    }
    c.emit_hex("81 78 F8"); // key at payload - 8, skipping opaque padding
    c.code.extend(key.to_le_bytes());
    c.jump32("0F 85", "post_checked");
    for cmp in ["83 78 04 00", "48 83 78 08 00", "48 83 78 10 00"] {
        c.emit_hex(cmp);
        c.jump32("0F 85", "post_checked");
    }
    c.mark("post_checked");
    c.emit_hex("C3");
    Ok(())
}

fn image(input: &Input) -> Result<Vec<u8>, RuntimeError> {
    let t = targets_for(input.build)?;
    let [_, _, r, b] = input.roots;
    let checks = review_checks(input, t)?;
    let m = input.base;
    let e = m + t.expected_eval_owner_rva;
    let mut c = CodeBuilder::default();
    let frame = if matches!(input.call, TitleCall::AbsentDefeat { .. }) {
        0x98u32
    } else {
        0x88
    };
    c.emit_hex("9C 50 51 52 41 50 41 51 41 52 41 53 48 81 EC");
    c.code.extend(frame.to_le_bytes());
    save_xmm(&mut c.code, 0x7f, 32);
    c.emit_hex("0F AE 9C 24 80 00 00 00");
    // The concurrency boundary is one main-loop tick on the dispatch owner:
    // dispatch_entry_rva (layout.dispatch_rva), dispatch_owner and idle() at
    // entry, then require_review immediately before every native call. This
    // samples the world, not a lock on it. Never suspend unrelated threads
    // across claim allocation or rehash: they may hold CRT or game heap locks.
    require_review(&mut c, "stale");
    c.emit_call(m + t.gate_fn_rva);
    c.emit_hex("84 C0");
    c.jump32("0F 84", "blocked");
    marker(&mut c.code, 0x810, 1);
    match input.call {
        TitleCall::Ordinary { key, target } => {
            let cell = b + 16 + 8 * u64::from(key);
            require_review(&mut c, "stale");
            check64(&mut c, cell, input.current, "stale");
            receiver(&mut c, r, key);
            c.emit_imm64(0x49, 0xb8, target);
            c.emit_call(m + t.ordinary_fn_rva);
            check64(&mut c, cell, target, "mixed");
        }
        TitleCall::Event { key } => {
            let cell = b + 0x1c30 + u64::from(key);
            require_review(&mut c, "stale");
            check8(&mut c, cell, 0, "stale");
            receiver(&mut c, r, u32::from(key));
            c.emit_hex("41 B0 01");
            c.emit_call(m + t.event_fn_rva);
            check8(&mut c, cell, 1, "mixed");
        }
        TitleCall::ExistingDefeat { key, delta } => {
            let Some(DefeatWitness::Existing { node, .. }) = &input.map else {
                return Err(error());
            };
            let count = u32::try_from(input.current).map_err(|_| error())?;
            for i in 0..delta {
                let failure = if i == 0 { "stale" } else { "mixed" };
                require_review(&mut c, failure);
                check32(&mut c, node + 24, count + i, failure);
                receiver(&mut c, r, key);
                c.emit_call(m + t.defeat_fn_rva);
                require_review(&mut c, "mixed");
                check32(&mut c, node + 24, count + i + 1, "mixed");
                marker(&mut c.code, 0x808, i + 1);
            }
            // Evaluation performs another inserting lookup, even at delta one.
            require_review(&mut c, "mixed");
            check32(&mut c, node + 24, count + delta, "mixed");
            receiver(&mut c, e, key);
            c.emit_call(m + t.eval_fn_rva);
        }
        TitleCall::AbsentDefeat { key, delta } => {
            require_review(&mut c, "stale");
            for i in 0..delta {
                if i != 0 {
                    check_inserted(&mut c, i);
                }
                receiver(&mut c, r, key);
                c.emit_call(m + t.defeat_fn_rva);
                if i == 0 {
                    // Validate the entire 48-byte node extent before the
                    // first key or payload load. The updater returns node+24.
                    c.emit_hex("48 3D 18 00 01 00");
                    c.jump32("0F 82", "mixed");
                    c.emit_imm64(0x49, 0xba, 0x7fff_ffff_ffe8);
                    c.emit_hex("4C 39 D0");
                    c.jump32("0F 87", "mixed");
                    c.emit_hex("A8 07");
                    c.jump32("0F 85", "mixed");
                    c.emit_hex("48 89 84 24 88 00 00 00");
                } else {
                    c.emit_hex("48 3B 84 24 88 00 00 00");
                    c.jump32("0F 85", "mixed");
                }
                check_inserted(&mut c, i + 1);
                marker(&mut c.code, 0x808, i + 1);
            }
            check_inserted(&mut c, delta);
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
    c.emit_hex("48 81 C4");
    c.code.extend(frame.to_le_bytes());
    c.emit_hex("41 5B 41 5A 41 59 41 58 5A 59 58 9D");
    c.code.extend(t.layout.dispatch_signature);
    c.emit_hex("FF 25 00 00 00 00");
    c.code.extend((m + t.layout.dispatch_rva + 7).to_le_bytes());
    if c.code.len() >= 0x800 {
        return Err(error());
    }
    c.code.resize(0x820, 0);
    c.mark("review");
    if let TitleCall::AbsentDefeat { key, .. } = input.call {
        let (common, miss) = checks.split_at(7 + input.checks.len());
        c.jump32("E8", "common");
        c.jump32("0F 85", "checked");
        emit_checks(&mut c, miss, "checked");
        c.mark("common");
        emit_checks(&mut c, common, "common_checked");
        emit_inserted(&mut c, input, key)?;
    } else {
        emit_checks(&mut c, &checks, "checked");
    }
    let mut bytes = c.finish()?;
    bytes.resize(bytes.len().next_multiple_of(4096), 0);
    Ok(bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    IdleTimeout,
    Cancelled,
    Refused,
    NotInstalled,
    Blocked,
    Stale,
    // A nonce-bound stop before any increment or completion store. The
    // observation failed independently and needs explicit reconciliation.
    BlockedUnobserved,
    StaleUnobserved,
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
fn decode(bytes: &[u8], input: &Input) -> Option<Completion> {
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
        [1, 2, 0, 0, 0 | 1, 0] => Some(Completion::Stale),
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
    // No continuation disposition exists until this exact stop is classified.
    UnclassifiedStep(DebugEvent),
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

#[derive(Clone, Copy)]
enum Redirect {
    Ready,
    Intent(Attempt, ThreadContext),
    NotInstalled,
    Ambiguous(Attempt, ThreadContext),
    Installed(Attempt, ThreadContext),
}
impl Redirect {
    fn pending(self) -> Option<(Attempt, ThreadContext)> {
        match self {
            Self::Installed(a, c) | Self::Ambiguous(a, c) => Some((a, c)),
            Self::Ready | Self::Intent(..) | Self::NotInstalled => None,
        }
    }
    fn ready(self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[cfg(test)]
#[derive(Default)]
struct ContextFaults {
    read_failures: usize,
    install_failure: Option<&'static str>,
}

struct Flight {
    input: Input,
    allocation: Option<u64>,
    held: Option<HeldEvent>,
    redirect: Redirect,
    #[cfg(test)]
    context_faults: ContextFaults,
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
            redirect: Redirect::Ready,
            #[cfg(test)]
            context_faults: ContextFaults::default(),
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
        if matches!(self.redirect, Redirect::Intent(..)) {
            return Err(error());
        }
        if let Some(held) = self.held {
            let (e, handled) = match held {
                HeldEvent::UnclassifiedStep(_) => return Err(error()),
                HeldEvent::LoopEvent(e, handled) => (e, handled),
                HeldEvent::CleanupBarrier(e) => (e, true),
            };
            s.resume(&e, handled)?;
            self.held = None;
        }
        Ok(())
    }
    fn prepare(&mut self, s: &mut impl RuntimeOwnerSession) -> Result<(), RuntimeError> {
        let bytes = image(&self.input)?;
        let addr = s.allocate(bytes.len())?;
        self.allocation = Some(addr);
        if !ptr(addr) || addr.abs_diff(self.input.base) < 0x5000000 {
            return Err(error());
        }
        s.write(addr, &bytes)?;
        if s.read(addr, bytes.len())? != bytes {
            return Err(error());
        }
        s.flush_instruction_cache(addr, bytes.len())?;
        s.attach()
    }
    fn stopped_context(
        &mut self,
        s: &mut impl DebugSession,
        tid: u32,
    ) -> Result<ThreadContext, RuntimeError> {
        #[cfg(test)]
        if self.context_faults.read_failures != 0 {
            self.context_faults.read_failures -= 1;
            return Err(RuntimeError::ProcessQuery {
                pid: 0,
                code: 5,
                detail: "GetThreadContext",
            });
        }
        s.context(tid)
    }

    fn install(
        &mut self,
        s: &mut impl RuntimeOwnerSession,
        attempt: Attempt,
        original: ThreadContext,
        mut redirect: ThreadContext,
    ) -> Result<(), RuntimeError> {
        self.redirect = Redirect::Intent(attempt, original);
        self.completion = Completion::Unknown;
        redirect.rip = attempt.allocation;
        let mut set = || s.set_context(attempt.tid, &redirect);
        #[cfg(test)]
        let result = match self.context_faults.install_failure.take() {
            Some(detail) => Err(RuntimeError::ProcessQuery {
                pid: 0,
                code: 5,
                detail,
            }),
            None => set(),
        };
        #[cfg(not(test))]
        let result = set();
        match result {
            Ok(()) => {
                self.redirect = Redirect::Installed(attempt, original);
                self.resume(s)
            }
            // The Windows binding returns this precise API tag only before
            // calling the setter. Keep DR0 stopped for proof during release.
            Err(
                err @ RuntimeError::ProcessQuery {
                    detail: "GetThreadContext",
                    ..
                },
            ) => Err(err),
            Err(err) => {
                self.redirect = Redirect::Ambiguous(attempt, original);
                Err(err)
            }
        }
    }

    fn prove_uninstalled(&mut self, s: &mut impl RuntimeOwnerSession) -> Result<(), RuntimeError> {
        if let Redirect::Intent(attempt, original) = self.redirect {
            if !matches!(self.held, Some(HeldEvent::LoopEvent(e, true))
                if e.tid == attempt.tid && e.exception_code == Some(EXCEPTION_SINGLE_STEP))
                || s.stopped_instance(attempt.tid) != Some(attempt.instance)
                || s.context(attempt.tid)? != original
                || !s.is_owned_single_step(attempt.tid, &original)
            {
                return Err(error());
            }
            self.redirect = Redirect::NotInstalled;
            self.completion = Completion::NotInstalled;
        }
        Ok(())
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
        let retry = match self.held {
            None => false,
            Some(HeldEvent::UnclassifiedStep(held)) if held == event => true,
            Some(_) => return Err(error()),
        };
        self.held = Some(if event.exception_code == Some(EXCEPTION_SINGLE_STEP) {
            HeldEvent::UnclassifiedStep(event)
        } else {
            HeldEvent::LoopEvent(event, !event.is_exception())
        });
        if event.pid != 0 && event.pid != s.pid() {
            return Err(error());
        }
        if event.is_create_process() || event.is_create_thread() {
            if !self.redirect.ready() {
                // Once intent is latched and non-dispatch threads have been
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
            let original = self.stopped_context(s, tid)?;
            let mut c = original;
            let which = c.dr6 & 0xe00f;
            if !s.is_owned_single_step(tid, &c) {
                if let Some(instance) = s.resurrected_or_owned_single_step_instance(tid, &c) {
                    self.held = Some(HeldEvent::LoopEvent(event, true));
                    self.record_resurrected(tid, instance);
                    c.dr6 &= !which;
                    c.eflags |= 0x10000;
                    s.set_context(tid, &c)?;
                    s.clear_thread_debug_registers_now(tid)?;
                } else {
                    self.held = Some(HeldEvent::LoopEvent(event, false));
                }
                return self.resume(s);
            }
            let instance = s.stopped_instance(tid).ok_or_else(error)?;
            self.held = Some(HeldEvent::LoopEvent(event, true));
            c.dr6 &= !which;
            c.eflags |= 0x10000;
            if which == 1 && !retry && self.redirect.ready() && idle(s, b, c, t)? {
                let allocation = self.allocation.ok_or_else(error)?;
                // Disarm every non-dispatch thread BEFORE `hooks.recheck()` (~1 s
                // freeze) and `ContinueDebugEvent(DR0)` so alertable-wait threads
                // cannot wake into `KiInitializeUserApc` while still armed.
                s.disarm_other_threads(tid)?;
                let expected = image(&self.input)?;
                if s.module_base()? != b
                    || !h.recheck()
                    || s.read(allocation, expected.len())? != expected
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
                return self.install(s, a, original, c);
            } else if which == 2 {
                if let Some((a, original)) = self.redirect.pending() {
                    if a.tid == tid
                        && a.instance == instance
                        && c.rsp == a.stack - 0x48
                        && qword(s, a.stack)? == b + t.layout.dispatch_return_rva
                        && qword(s, a.stack - 8)? == original.rbx
                        && qword(s, a.stack - 16)? == original.rdi
                        && s.read(entry, 7)? == t.layout.dispatch_signature
                    {
                        let marker = s.read(a.allocation + 0x800, 32)?;
                        if let Some(done) = decode(&marker, &self.input) {
                            let base_matches = s.module_base()? == b;
                            s.set_context(tid, &c)?;
                            self.marker = marker.try_into().ok();
                            self.acknowledged = true;
                            self.completion = if !base_matches {
                                Completion::Mixed
                            } else if h.observe(done) {
                                done
                            } else {
                                match done {
                                    Completion::Blocked => Completion::BlockedUnobserved,
                                    Completion::Stale => Completion::StaleUnobserved,
                                    Completion::IdleTimeout
                                    | Completion::Cancelled
                                    | Completion::Refused
                                    | Completion::NotInstalled
                                    | Completion::BlockedUnobserved
                                    | Completion::StaleUnobserved
                                    | Completion::Returned
                                    | Completion::Mixed
                                    | Completion::Unknown => Completion::Mixed,
                                }
                            };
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
                self.redirect.pending().is_some(),
            )
            .is_ok()
        {
            if self.redirect.ready() && cancel.load(std::sync::atomic::Ordering::Acquire) {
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
        if self.redirect.ready() {
            self.completion = Completion::IdleTimeout
        }
        Err(error())
    }
    fn retry_retained(
        &mut self,
        s: &mut impl RuntimeOwnerSession,
        hooks: &mut impl Evidence,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(), RuntimeError> {
        if let Some(HeldEvent::UnclassifiedStep(event)) = self.held {
            // Re-enter only the classifier for this stop. A repeated DR0
            // classification can clear the event but cannot authorize an edit.
            self.step(s, hooks, event, cancel)?;
        }
        if self.redirect.pending().is_some() && !self.acknowledged {
            self.resume(s)?;
            self.pump(s, hooks, cancel)?;
        }
        self.release(s)
    }

    fn release(&mut self, s: &mut impl RuntimeOwnerSession) -> Result<(), RuntimeError> {
        self.prove_uninstalled(s)?;
        if matches!(self.held, Some(HeldEvent::UnclassifiedStep(_)))
            || self.redirect.pending().is_some() && !self.acknowledged
        {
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
                    Some(HeldEvent::UnclassifiedStep(_)) => return Err(error()),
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
            attempted: self.redirect.pending().is_some(),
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
/// Only failures that prove no owner thread was created may cross this boundary.
/// Losing the reply after spawn always retains the owner and an unknown report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotStarted {
    InvalidReview,
    SpawnFailed,
}

pub fn dispatch(
    review: &Review,
    mut hooks: impl Evidence,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Report, Option<Owner>), NotStarted> {
    use std::hash::BuildHasher;
    use std::sync::{mpsc, Arc};
    let identity = &review.response["title_progress_review"];
    let pid = identity["process_id"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .filter(|&id| id != 0)
        .ok_or(NotStarted::InvalidReview)?;
    let birth = identity["process_birth"]
        .as_str()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&birth| birth != 0)
        .ok_or(NotStarted::InvalidReview)?;
    let nonce =
        std::collections::hash_map::RandomState::new().hash_one((pid, birth, Instant::now()));
    let input = Input::reviewed(review, nonce).ok_or(NotStarted::InvalidReview)?;
    let (tx, rx) = mpsc::channel();
    let cancelled = cancel.clone();
    let clean = Arc::new(std::sync::OnceLock::new());
    let proof = clean.clone();
    let thread = std::thread::Builder::new()
        .name("title-owner".into())
        .spawn(move || {
            let expected_base = input.base;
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
                if actual_base != expected_base {
                    return Err(format!(
                        "module base mismatch: expected {:#x}, actual {:#x}",
                        expected_base, actual_base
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
                if flight
                    .retry_retained(&mut s, &mut hooks, &cancelled)
                    .is_ok()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = proof.set(flight.report(true, &cancelled));
        })
        .map_err(|_| NotStarted::SpawnFailed)?;
    let owner = Owner {
        thread,
        proof: clean,
    };
    Ok(worker_reply(rx.recv().ok(), owner, &cancel))
}

fn worker_reply(
    reply: Option<Report>,
    owner: Owner,
    cancel: &std::sync::atomic::AtomicBool,
) -> (Report, Option<Owner>) {
    match reply {
        Some(report) => {
            let retained = (!report.released).then_some(owner);
            (report, retained)
        }
        None => (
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
        ),
    }
}
