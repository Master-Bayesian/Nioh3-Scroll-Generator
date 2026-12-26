#![allow(clippy::unwrap_used)]
use super::*;
use crate::mutation::native_abi::PC_V30002_LIVE_ADD as L;
use crate::mutation::{live_fakes::ByteMemory, native_fakes::FakeDebugSession};
use std::sync::atomic::AtomicBool;
const M: u64 = 0x140000000;
const SP: u64 = 0x112008;
const Q: u64 = 0x220000;
const RCX: u64 = 0x330000;
fn input() -> Input {
    Input {
        build: PlayerBuild::Pc30002,
        base: M,
        roots: [0x400000, 0x410000, 0x420000, 0x430000],
        map: Some(DefeatWitness::Existing {
            key: 38347,
            bucket: 5,
            node: 0x530000,
            checks: vec![
                Guard::Qword(0x431e38, 0x510000),
                Guard::Qword(0x431e40, 1),
                Guard::Qword(0x431e48, 0x520000),
                Guard::Qword(0x431e60, 7),
                Guard::Qword(0x520050, 0x530000),
                Guard::Qword(0x520058, 0x530000),
                Guard::Dword(0x530010, 38347),
            ],
        }),
        checks: vec![Guard::Dword(0x540028, 8915), Guard::Byte(0x5402f1, 1)],
        call: TitleCall::ExistingDefeat {
            key: 38347,
            delta: 3,
        },
        current: 17,
        nonce: 0x8877665544332211,
    }
}
struct Hooks {
    valid: bool,
    cancel: std::sync::Arc<AtomicBool>,
    cancel_in_review: bool,
    calls: usize,
    recheck_calls: std::sync::atomic::AtomicUsize,
}
impl Evidence for Hooks {
    fn recheck(&self) -> bool {
        self.recheck_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.cancel_in_review {
            self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        self.valid
    }
    fn persist(&mut self, _: Attempt) -> bool {
        self.calls += 1;
        true
    }
    fn observe(&mut self, _: Completion) -> bool {
        self.valid
    }
}
fn event(tid: u32) -> DebugEvent {
    DebugEvent {
        code: 1,
        tid,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        ..Default::default()
    }
}
fn fixture() -> (FakeDebugSession, Flight, Hooks) {
    fixture_for(input())
}
fn fixture_for(i: Input) -> (FakeDebugSession, Flight, Hooks) {
    let mut mem = ByteMemory::default();
    for (p, v) in [
        (SP, M + L.dispatch_return_rva),
        (M + L.scheduler_pointer_rva, Q),
        (M + pc30001::V30002_DISPATCH_OWNER, RCX),
        (RCX + 112, 0),
        (RCX + 120, 0),
        (SP - 8, 55),
        (SP - 16, 66),
    ] {
        mem.write(p, &v.to_le_bytes());
    }
    mem.write(M + L.dispatch_rva, &L.dispatch_signature);
    mem.write(Q + 0x1430, &[0; 4]);
    mem.write(Q + 0x16f2, &[1]);
    let mut s = FakeDebugSession::from_parts(42, mem, M, 77);
    let mut f = Flight::new(i);
    f.prepare(&mut s).unwrap();
    let mut h = Hooks {
        valid: true,
        cancel: Default::default(),
        cancel_in_review: false,
        calls: 0,
        recheck_calls: std::sync::atomic::AtomicUsize::new(0),
    };
    for tid in [1, 2] {
        s.contexts.insert(
            tid,
            ThreadContext {
                rcx: RCX,
                rip: M + L.dispatch_rva,
                rsp: SP,
                rbx: 55,
                rdi: 66,
                ..Default::default()
            },
        );
        s.events.push_back(DebugEvent {
            code: 2,
            tid,
            thread_handle: Some(100 + u64::from(tid)),
            ..Default::default()
        });
        let e = s.wait(0).unwrap().unwrap();
        f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    }
    (s, f, h)
}
fn hit(
    s: &mut FakeDebugSession,
    f: &mut Flight,
    h: &mut Hooks,
    tid: u32,
    ack: bool,
) -> Result<(), RuntimeError> {
    let c = s.contexts.get_mut(&tid).unwrap();
    c.rip = M + L.dispatch_rva + if ack { 7 } else { 0 };
    c.rsp = if ack { SP - 72 } else { SP };
    s.events.push_back(event(tid));
    let e = s.wait(0)?.unwrap();
    let cancel = h.cancel.clone();
    f.step(s, h, e, &cancel)
}
fn result(status: u32, n: u32, e: u32, g: u32) -> Vec<u8> {
    let mut v = [1, status, n, e, g, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    v.extend(input().nonce.to_le_bytes());
    v
}
#[test]
fn title_dispatch_pc30101_uses_relocated_targets_and_return_rva() {
    let t = targets_for(PlayerBuild::Pc30101).unwrap();
    assert_eq!(t.layout.dispatch_rva, 0x1394E40);
    assert_eq!(t.layout.dispatch_return_rva, 0x26005E);
    assert_eq!(t.gate_fn_rva, 0x5819A0);
    assert_eq!(t.ordinary_fn_rva, 0x581178);
    assert_eq!(t.event_fn_rva, 0x73659C);
    assert_eq!(t.defeat_fn_rva, 0xAE79E0);
    assert_eq!(t.eval_fn_rva, 0xA7FCD4);
    let mut i = input();
    i.build = PlayerBuild::Pc30101;
    let bytes = image(&i).unwrap();
    assert_eq!(bytes.len(), 4096);
    assert!(bytes[0x800..0x820].iter().all(|&b| b == 0));
    let hex_code = crate::mutation::native_abi::hex(&bytes[..0x800]);
    for expected in [M + 0x5819A0, M + 0xAE79E0, M + 0xA7FCD4, M + 0x1394E40 + 7] {
        assert!(
            hex_code.contains(&crate::mutation::native_abi::hex(&expected.to_le_bytes())),
            "missing relocated target {expected:#x}"
        );
    }
    let mut mem = ByteMemory::default();
    for (p, v) in [
        (SP, M + t.layout.dispatch_return_rva),
        (M + t.layout.scheduler_pointer_rva, Q),
        (M + t.dispatch_owner_rva, RCX),
        (RCX + 112, 0),
        (RCX + 120, 0),
        (SP - 8, 55),
        (SP - 16, 66),
    ] {
        mem.write(p, &v.to_le_bytes());
    }
    mem.write(M + t.layout.dispatch_rva, &t.layout.dispatch_signature);
    mem.write(Q + 0x1430, &[0; 4]);
    mem.write(Q + 0x16f2, &[1]);
    let mut s = FakeDebugSession::from_parts(42, mem, M, 77);
    let mut f = Flight::new(i);
    f.prepare(&mut s).unwrap();
    let mut h = Hooks {
        valid: true,
        cancel: Default::default(),
        cancel_in_review: false,
        calls: 0,
        recheck_calls: std::sync::atomic::AtomicUsize::new(0),
    };
    s.contexts.insert(
        1,
        ThreadContext {
            rcx: RCX,
            rip: M + t.layout.dispatch_rva,
            rsp: SP,
            rbx: 55,
            rdi: 66,
            ..Default::default()
        },
    );
    s.events.push_back(DebugEvent {
        code: 2,
        tid: 1,
        thread_handle: Some(101),
        ..Default::default()
    });
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    s.events.push_back(event(1));
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    assert!(f.redirect.pending().is_some());
    assert_eq!(h.calls, 1);
    let c = s.contexts.get_mut(&1).unwrap();
    c.rip = M + t.layout.dispatch_rva + 7;
    c.rsp = SP - 72;
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    s.events.push_back(event(1));
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    assert!(f.acknowledged);
    assert_eq!(f.completion, Completion::Returned);
    f.release(&mut s).unwrap();
    assert!(!s.attached());
}

#[test]
fn title_dispatch_ack_requires_instance_nonce_marker_and_replay() {
    for (block, done) in [
        (result(1, 0, 0, 0), Completion::Blocked),
        (result(2, 0, 0, 1), Completion::Stale),
        (result(4, 1, 0, 1), Completion::Mixed),
        (result(3, 3, 1, 1), Completion::Returned),
    ] {
        let (mut s, mut f, mut h) = fixture();
        hit(&mut s, &mut f, &mut h, 1, false).unwrap();
        let addr = f.allocation.unwrap() + 0x800;
        s.memory.write(addr, &block);
        hit(&mut s, &mut f, &mut h, 2, true).unwrap();
        assert!(!f.acknowledged);
        for off in [0, 24] {
            let mut wrong = block.clone();
            wrong[off] ^= 1;
            s.memory.write(addr, &wrong);
            hit(&mut s, &mut f, &mut h, 1, true).unwrap();
            assert!(!f.acknowledged);
        }
        s.memory.write(addr, &block);
        hit(&mut s, &mut f, &mut h, 1, true).unwrap();
        assert!(f.acknowledged);
        assert_eq!(f.completion, done);
        f.release(&mut s).unwrap();
        assert!(!s.attached());
        assert_eq!(h.calls, 1);
        assert_eq!(s.freed.len(), 1);
        assert_eq!(s.read(M + L.dispatch_rva, 7).unwrap(), L.dispatch_signature);
    }
}
#[test]
fn title_dispatch_failed_observation_preserves_only_bound_pre_write_stops() {
    for (block, expected) in [
        (result(1, 0, 0, 0), Completion::BlockedUnobserved),
        (result(2, 0, 0, 0), Completion::StaleUnobserved),
        (result(2, 0, 0, 1), Completion::StaleUnobserved),
        (result(4, 0, 0, 1), Completion::Mixed),
        (result(4, 1, 0, 1), Completion::Mixed),
        (result(3, 3, 1, 1), Completion::Mixed),
    ] {
        for same_base in [true, false] {
            let (mut s, mut f, mut h) = fixture();
            hit(&mut s, &mut f, &mut h, 1, false).unwrap();
            let at = f.allocation.unwrap() + 0x800;
            h.valid = false;
            if !same_base {
                s.base += 0x10000;
            }
            for bad in [result(2, 1, 0, 1), result(1, 0, 1, 0)] {
                s.memory.write(at, &bad);
                hit(&mut s, &mut f, &mut h, 1, true).unwrap();
                assert!(!f.acknowledged);
            }
            s.memory.write(at, &block);
            hit(&mut s, &mut f, &mut h, 1, true).unwrap();
            f.release(&mut s).unwrap();
            let report = f.report(true, &h.cancel);
            assert!(report.acknowledged && report.attempted && report.released);
            assert_eq!(report.marker.unwrap().as_slice(), block);
            assert_eq!(
                report.completion,
                if same_base {
                    expected
                } else {
                    Completion::Mixed
                }
            );
            assert_eq!(h.calls, 1);
        }
    }
}

#[test]
fn title_dispatch_dr1_context_retry_owns_the_same_stop_until_classified() {
    for failures in [1, 4] {
        let (mut s, mut f, mut h) = fixture();
        hit(&mut s, &mut f, &mut h, 1, false).unwrap();
        s.memory
            .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
        s.contexts.get_mut(&1).unwrap().dr6 = 2;
        f.context_faults.read_failures = failures;
        let cancel = h.cancel.clone();
        let prior = s.owner.resumes.len();
        assert!(hit(&mut s, &mut f, &mut h, 1, true).is_err());
        let pending = s.owner.current_event.unwrap();
        let original = s.contexts[&1];
        assert_eq!(original.dr6 & 0xe00f, 2);
        for i in 0..failures {
            assert_eq!(f.held, Some(HeldEvent::UnclassifiedStep(pending)));
            assert!(f.resume(&mut s).is_err());
            assert!(f.release(&mut s).is_err());
            assert_eq!(s.owner.current_event, Some(pending));
            assert_eq!(s.owner.resumes.len(), prior);
            assert_eq!(s.contexts[&1], original);
            assert!(s.freed.is_empty());
            assert!(s.attached());
            assert_eq!(
                f.retry_retained(&mut s, &mut h, &cancel).is_ok(),
                i + 1 == failures
            );
        }
        assert_eq!(s.owner.resumes[prior], (pending, true));
        assert_eq!(f.completion, Completion::Returned);
        assert!(f.acknowledged);
        assert!(!s.attached());
        assert_eq!(s.freed.len(), 1);
        assert_eq!(h.calls, 1);
    }
}

#[test]
fn title_dispatch_dr1_context_retry_preserves_proven_foreign_step() {
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    let cancel = h.cancel.clone();
    let foreign = DebugEvent {
        exception_address: Some(M + 0xbeef),
        ..event(1)
    };
    let ctx = s.contexts.get_mut(&1).unwrap();
    ctx.rip = M + 0xbeef;
    ctx.dr6 = 2;
    ctx.eflags &= !0x10000;
    s.events.push_back(foreign);
    let e = s.wait(0).unwrap().unwrap();
    let prior = s.owner.resumes.len();
    let original = s.contexts[&1];
    f.context_faults.read_failures = 1;
    assert!(f.step(&mut s, &mut h, e, &cancel).is_err());
    assert_eq!(s.owner.resumes.len(), prior);
    assert!(f.retry_retained(&mut s, &mut h, &cancel).is_err());
    assert_eq!(s.owner.resumes[prior], (e, false));
    assert_eq!(s.contexts[&1], original);
    assert!(s.freed.is_empty());
    assert!(!f.acknowledged);
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    f.release(&mut s).unwrap();
    assert_eq!(h.calls, 1);
}

#[test]
fn title_dispatch_failed_get_before_install_proves_no_redirect_while_stopped() {
    let (mut s, mut f, mut h) = fixture();
    f.context_faults.install_failure = Some("GetThreadContext");
    let prior = s.owner.resumes.len();
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert!(matches!(f.redirect, Redirect::Intent(..)));
    assert_eq!(s.owner.resumes.len(), prior);
    assert_eq!(s.contexts[&1].rip, M + L.dispatch_rva);
    // If the original stopped state cannot be proven, no continuation is safe.
    s.contexts.get_mut(&1).unwrap().rsp += 8;
    assert!(f.release(&mut s).is_err());
    assert_eq!(s.owner.resumes.len(), prior);
    s.contexts.get_mut(&1).unwrap().rsp -= 8;
    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert!(matches!(f.redirect, Redirect::NotInstalled));
    assert_eq!(report.completion, Completion::NotInstalled);
    assert!(!report.attempted && !report.acknowledged && report.released);
    assert!(report.thread_accounting.is_complete());
    assert!(report.diagnostics.verification_passes > 0);
    assert_eq!(s.owner.resumes[prior], (event(1), true));
    assert!(!s.attached());
    assert_eq!(s.freed.len(), 1);
    assert_eq!(h.calls, 1);
}

#[test]
fn title_dispatch_failed_set_retains_ambiguous_install_without_retry() {
    let (mut s, mut f, mut h) = fixture();
    f.context_faults.install_failure = Some("SetThreadContext");
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert!(matches!(f.redirect, Redirect::Ambiguous(..)));
    assert!(f.release(&mut s).is_err());
    assert!(f.report(false, &h.cancel).attempted);
    assert!(s.freed.is_empty());
    assert!(s.attached());
    let cancel = h.cancel.clone();
    assert!(f.retry_retained(&mut s, &mut h, &cancel).is_err());
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    assert_eq!(h.calls, 1);
    assert!(f.release(&mut s).is_err());
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    f.release(&mut s).unwrap();
    assert_eq!(h.calls, 1);
}

#[test]
fn title_dispatch_post_spawn_reply_loss_keeps_unresolved_owner() {
    let owner = Owner {
        thread: std::thread::spawn(|| {}),
        proof: Default::default(),
    };
    let (report, retained) = worker_reply(None, owner, &AtomicBool::new(false));
    assert!(report.attempted && !report.released && !report.acknowledged);
    assert_eq!(report.completion, Completion::Unknown);
    let owner = retained.unwrap();
    assert!(owner.released().is_none());
    owner.thread.join().unwrap();
}

#[test]
fn title_dispatch_idle_and_late_barriers() {
    let (mut s, mut f, mut h) = fixture();
    s.memory.write(Q + 0x16f2, &[0]);
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    hit(&mut s, &mut f, &mut h, 2, true).unwrap();
    assert_eq!(h.calls, 0);
    assert!(f.pump(&mut s, &mut h, &AtomicBool::new(false)).is_err());
    assert_eq!(f.completion, Completion::IdleTimeout);
    s.owner.faults.restore_tid = Some(1);
    assert!(f.release(&mut s).is_err());
    assert!(s.freed.is_empty());
    s.owner.faults.restore_tid = None;
    s.fail_free = true;
    assert!(f.release(&mut s).is_err());
    assert!(s.attached());
    s.fail_free = false;
    f.release(&mut s).unwrap();
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    hit(&mut s, &mut f, &mut h, 2, false).unwrap();
    assert!(f.pump(&mut s, &mut h, &AtomicBool::new(false)).is_err());
    assert!(f.release(&mut s).is_err());
    assert!(s.freed.is_empty());
    assert_eq!(h.calls, 1);
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    assert_eq!(f.completion, Completion::Returned);
    s.owner.faults.detach = true;
    assert!(f.release(&mut s).is_err());
    assert_eq!(s.freed.len(), 1);
    s.owner.faults.detach = false;
    f.release(&mut s).unwrap();
    assert_eq!(s.freed.len(), 1);
    assert_eq!(h.calls, 1);
}
#[test]
fn title_dispatch_stale_or_cancelled_never_latches() {
    let (mut s, mut f, mut h) = fixture();
    h.valid = false;
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert_eq!(h.calls, 0);
    f.release(&mut s).unwrap();
    let (mut s, mut f, mut h) = fixture();
    assert!(f.pump(&mut s, &mut h, &AtomicBool::new(true)).is_err());
    assert_eq!(f.completion, Completion::Cancelled);
    f.release(&mut s).unwrap();
}
#[test]
fn title_dispatch_cancellation_during_wait_or_stopped_review_wins() {
    for during_review in [false, true] {
        let (mut s, mut f, mut h) = fixture();
        h.cancel_in_review = during_review;
        s.events.push_back(event(1));
        let e = s.wait(100).unwrap().unwrap();
        let cancel = h.cancel.clone();
        // Cancel at wait return, after the pump's earlier sample.
        cancel.store(!during_review, std::sync::atomic::Ordering::SeqCst);
        assert!(f.step(&mut s, &mut h, e, &cancel).is_err());
        assert_eq!(f.completion, Completion::Cancelled);
        assert_eq!(h.calls, 0);
        assert!(f.redirect.ready());
        f.release(&mut s).unwrap();
    }
}
#[test]
fn title_dispatch_cancel_after_ack_preserves_original_marker() {
    for (block, completion) in [
        (result(3, 3, 1, 1), Completion::Returned),
        (result(4, 1, 0, 1), Completion::Mixed),
    ] {
        let (mut s, mut f, mut h) = fixture();
        hit(&mut s, &mut f, &mut h, 1, false).unwrap();
        s.memory.write(f.allocation.unwrap() + 0x800, &block);
        hit(&mut s, &mut f, &mut h, 1, true).unwrap();
        h.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        f.release(&mut s).unwrap();
        let report = f.report(true, &h.cancel);
        assert!(report.cancelled && report.acknowledged && report.released);
        assert_eq!(report.completion, completion);
        assert_eq!(report.marker.unwrap().as_slice(), block);
    }
}
#[test]
fn title_dispatch_checks_review_before_gate_writes_and_defeat_evaluation() {
    // Decode the local call targets and each conditional return. Every path
    // must perform a fresh comparison after the preceding native call.
    // This establishes guard ordering only. Other game threads can run
    // across a native call, so this test does not prove mutual exclusion.
    fn offsets(bytes: &[u8], address: u64) -> Vec<usize> {
        bytes
            .windows(8)
            .enumerate()
            .filter_map(|(at, bytes)| (bytes == address.to_le_bytes()).then_some(at))
            .collect()
    }
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        let t = targets_for(build).unwrap();
        for call in [
            TitleCall::Ordinary {
                key: 805,
                target: 30,
            },
            TitleCall::Event { key: 101 },
            TitleCall::ExistingDefeat {
                key: 38347,
                delta: 3,
            },
        ] {
            let mut i = input();
            i.build = build;
            i.call = call;
            if !matches!(call, TitleCall::ExistingDefeat { .. }) {
                i.map = None;
            }
            i.checks.push(Guard::Word(0x550010, 2));
            let bytes = image(&i).unwrap();
            let main = &bytes[..0x800];
            let comparisons = &bytes[0x820..];
            let sites = main
                .windows(11)
                .enumerate()
                .filter_map(|(at, window)| {
                    if window[0] != 0xe8 || window[5..7] != [0x0f, 0x85] {
                        return None;
                    }
                    let distance = i32::from_le_bytes(window[1..5].try_into().unwrap());
                    assert_eq!(at as i32 + 5 + distance, 0x820);
                    let fail = i32::from_le_bytes(window[7..11].try_into().unwrap());
                    assert!((0..0x800).contains(&(at as i32 + 11 + fail)));
                    Some(at)
                })
                .collect::<Vec<_>>();
            let mut calls = offsets(main, M + t.gate_fn_rva);
            assert_eq!(calls.len(), 1);
            match call {
                TitleCall::Ordinary { .. } => calls.extend(offsets(main, M + t.ordinary_fn_rva)),
                TitleCall::Event { .. } => calls.extend(offsets(main, M + t.event_fn_rva)),
                TitleCall::ExistingDefeat { .. } | TitleCall::AbsentDefeat { .. } => {
                    calls.extend(offsets(main, M + t.defeat_fn_rva));
                    calls.extend(offsets(main, M + t.eval_fn_rva));
                    for addr in [0x520050, 0x520058, 0x530010] {
                        assert_eq!(offsets(comparisons, addr).len(), 1);
                    }
                }
            }
            assert_eq!(calls.len(), 2 + i.increments() as usize);
            let mut start = 0;
            for at in calls {
                assert!(sites.iter().any(|&check| (start..at).contains(&check)));
                start = at + 8;
            }
            // Check each emitted guard's address, width and conditional exit
            // to the shared return, including both scene and feature bytes.
            let mut at = 0;
            let mut exits = Vec::new();
            for guard in review_checks(&i, t).unwrap() {
                let (address, cmp) = match guard {
                    Guard::Byte(addr, v) => (addr, vec![0x41, 0x80, 0x3a, v]),
                    Guard::Word(addr, v) => (
                        addr,
                        [vec![0x66, 0x41, 0x81, 0x3a], v.to_le_bytes().to_vec()].concat(),
                    ),
                    Guard::Dword(addr, v) => (
                        addr,
                        [vec![0x41, 0x81, 0x3a], v.to_le_bytes().to_vec()].concat(),
                    ),
                    Guard::Qword(addr, v) => (
                        addr,
                        [
                            vec![0x49, 0xbb],
                            v.to_le_bytes().to_vec(),
                            vec![0x4d, 0x39, 0x1a],
                        ]
                        .concat(),
                    ),
                };
                assert_eq!(&comparisons[at..at + 2], &[0x49, 0xba]);
                assert_eq!(comparisons[at + 2..at + 10], address.to_le_bytes());
                at += 10;
                assert_eq!(&comparisons[at..at + cmp.len()], cmp.as_slice());
                at += cmp.len();
                assert_eq!(comparisons[at..at + 2], [0x0f, 0x85]);
                let rel = i32::from_le_bytes(comparisons[at + 2..at + 6].try_into().unwrap());
                at += 6;
                exits.push(at as i32 + rel);
            }
            assert_eq!(comparisons[at], 0xc3);
            assert!(exits.iter().all(|&dst| dst == at as i32));
            assert_eq!(decode(&result(2, 0, 0, 0), &i), Some(Completion::Stale));
        }
    }
}

#[test]
fn title_dispatch_larger_review_is_read_back_in_full_before_intent() {
    let mut i = input();
    i.checks.resize(200, Guard::Byte(0x550000, 1));
    let bytes = image(&i).unwrap();
    assert!(bytes.len() > 4096);
    assert!(bytes[0x800..0x820].iter().all(|&b| b == 0));
    let (mut s, mut f, mut h) = fixture_for(i.clone());
    s.memory
        .write(f.allocation.unwrap() + 4096, &[bytes[4096] ^ 1]);
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert_eq!(f.completion, Completion::Stale);
    assert_eq!(h.calls, 0);
    f.release(&mut s).unwrap();
    i.checks
        .resize(MAX_DISPATCH_GUARDS + 1, Guard::Byte(0x550000, 1));
    assert!(image(&i).is_err());
}

#[test]
fn title_dispatch_offline_images() {
    for d in 0..=3 {
        let mut i = input();
        if d == 0 {
            i.call = TitleCall::Ordinary {
                key: 805,
                target: 30,
            };
            i.map = None;
            i.current = 5
        } else {
            i.call = TitleCall::ExistingDefeat {
                key: 38347,
                delta: d,
            }
        }
        let bytes = image(&i).unwrap();
        assert_eq!(bytes.len(), 4096);
        assert!(bytes[0x800..0x820].iter().all(|&b| b == 0));
        if let Some(dir) = std::env::var_os("NIOH3_TITLE_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("shim-{d}.bin")),
                bytes,
            )
            .unwrap()
        }
    }
}

#[test]
fn title_dispatch_event_and_zero_count_defeat_trampolines_and_reviewed_input() {
    for (build, expected_event_rva, expected_defeat_rva) in [
        (PlayerBuild::Pc30002, 0x735AFCu64, 0xAE78E0u64),
        (PlayerBuild::Pc30101, 0x73659Cu64, 0xAE79E0u64),
    ] {
        // 1. Event row (kind == 1) trampoline image + marker decoding (increments == 0).
        let mut ev = input();
        ev.build = build;
        ev.map = None;
        ev.current = 0;
        ev.call = TitleCall::Event { key: 101 };
        assert_eq!(ev.increments(), 0);
        let bytes = image(&ev).unwrap();
        assert_eq!(bytes.len(), 4096);
        assert!(bytes[0x800..0x820].iter().all(|&b| b == 0));
        let hex_code = crate::mutation::native_abi::hex(&bytes[..0x800]);
        let cell = ev.roots[3] + 0x1c30 + 101;
        assert!(hex_code.contains(&crate::mutation::native_abi::hex(&cell.to_le_bytes())));
        assert!(hex_code.contains("41803a00")); // cmp byte ptr [r10], 0
        assert!(hex_code.contains("41b001")); // mov r8b, 1
        assert!(hex_code.contains(&crate::mutation::native_abi::hex(
            &(M + expected_event_rva).to_le_bytes()
        )));
        assert!(hex_code.contains("41803a01")); // cmp byte ptr [r10], 1
        assert_eq!(decode(&result(3, 0, 1, 1), &ev), Some(Completion::Returned));
        assert_eq!(decode(&result(3, 1, 1, 1), &ev), None);

        // 2. Zero-count existing defeat (kind == 2, current == 0 -> target == 1).
        let mut zd = input();
        zd.build = build;
        zd.current = 0;
        zd.call = TitleCall::ExistingDefeat {
            key: 38347,
            delta: 1,
        };
        assert_eq!(zd.increments(), 1);
        let zd_bytes = image(&zd).unwrap();
        let zd_hex = crate::mutation::native_abi::hex(&zd_bytes[..0x800]);
        assert!(zd_hex.contains(&crate::mutation::native_abi::hex(
            &(M + expected_defeat_rva).to_le_bytes()
        )));
        assert_eq!(decode(&result(3, 1, 1, 1), &zd), Some(Completion::Returned));
    }

    // 3. Input::reviewed accepts kind == 1 (0 -> 1) and kind == 2 (0 -> 1 with present defeat).
    // Catalog event title: id=27265, category_id=60307, kind=1, key=101, threshold=1, fame=20.
    let event_review = Review {
        response: serde_json::json!({
            "title_progress_review": {
                "preview": {
                    "kind": 1,
                    "key": 101,
                    "review_id": "a".repeat(64),
                    "category_id": 60307,
                    "current": "0",
                    "target": "1",
                    "fame_delta": 20,
                    "earned_delta": 50,
                    "before": {"fame": 0, "rank": 0, "earned": 0, "spent": 0, "available": 0},
                    "expected": {"fame": 20, "rank": 1, "earned": 50, "spent": 0, "available": 50},
                    "siblings": [{
                        "id": 27265,
                        "threshold": 1,
                        "before": "absent",
                        "after": "acquired",
                        "nominal_fame": 20,
                        "credited_fame": 20
                    }]
                }
            }
        }),
        before: "b".repeat(64),
        expected: Some("c".repeat(64)),
        sites_verified: true,
        build: PlayerBuild::Pc30002,
        base: M,
        roots: [0x400000, 0x410000, 0x420000, 0x430000],
        defeat: None,
        world: Some(crate::title_progress::WorldWitness {
            binding: "d".repeat(64),
            checks: input().checks,
        }),
        claims: Some(crate::title_progress::ClaimWitness {
            insertions: vec![27265],
            checks: vec![Guard::Qword(0x405ea0, 0)],
        }),
    };
    let mut incomplete = event_review.clone();
    incomplete.claims = None;
    assert!(Input::reviewed(&incomplete, 99).is_none());
    incomplete.claims = event_review.claims.clone();
    incomplete.claims.as_mut().unwrap().insertions.clear();
    assert!(Input::reviewed(&incomplete, 99).is_none());
    incomplete.claims = event_review.claims.clone();
    incomplete.world = None;
    assert!(Input::reviewed(&incomplete, 99).is_none());
    let ev_input = Input::reviewed(&event_review, 99).unwrap();
    assert!(matches!(ev_input.call, TitleCall::Event { key: 101 }));

    // Catalog defeat title: id=52438, category_id=29207, kind=2, key=38347, threshold=20, fame=24.
    let zero_defeat_review = Review {
        response: serde_json::json!({
            "title_progress_review": {
                "titles":[{"kind":2,"key":38347,"count":"0","availability":"present","editable":true,"max_target":"3","max_delta":"3"}],
                "preview": {
                    "kind": 2,
                    "key": 38347,
                    "review_id": "a".repeat(64),
                    "category_id": 29207,
                    "current": "0",
                    "target": "1",
                    "fame_delta": 0,
                    "earned_delta": 0,
                    "before": {"fame": 0, "rank": 0, "earned": 0, "spent": 0, "available": 0},
                    "expected": {"fame": 0, "rank": 0, "earned": 0, "spent": 0, "available": 0},
                    "siblings": [{
                        "id": 52438,
                        "threshold": 20,
                        "before": "absent",
                        "after": "absent",
                        "nominal_fame": 24,
                        "credited_fame": 0
                    }]
                }
            }
        }),
        before: "b".repeat(64),
        expected: Some("c".repeat(64)),
        sites_verified: true,
        build: PlayerBuild::Pc30002,
        base: M,
        roots: [0x400000, 0x410000, 0x420000, 0x430000],
        defeat: input().map,
        world: event_review.world.clone(),
        claims: Some(crate::title_progress::ClaimWitness {
            insertions: Vec::new(),
            checks: vec![Guard::Qword(0x405ea0, 0)],
        }),
    };
    let zd_input = Input::reviewed(&zero_defeat_review, 99).unwrap();
    assert!(matches!(
        zd_input.call,
        TitleCall::ExistingDefeat {
            key: 38347,
            delta: 1
        }
    ));
    // Missing proof is never implicit insertion authority.
    let mut absent_defeat_review = zero_defeat_review;
    absent_defeat_review.defeat = None;
    assert!(Input::reviewed(&absent_defeat_review, 99).is_none());
}

#[test]
fn title_dispatch_rejects_non_idle_and_conflicting_dr_slots() {
    for address in [
        SP,
        Q + 0x1430,
        RCX + 0x78,
        M + pc30001::V30002_DISPATCH_OWNER,
    ] {
        let (mut s, mut flight, mut h) = fixture();
        s.memory.write(address, &17u64.to_le_bytes());
        hit(&mut s, &mut flight, &mut h, 1, false).unwrap();
        assert_eq!(h.calls, 0);
        assert!(flight.redirect.ready());
        flight.release(&mut s).unwrap();
    }
    let (mut s, mut f, mut h) = fixture();
    s.contexts.insert(
        7,
        ThreadContext {
            dr7: 1,
            ..Default::default()
        },
    );
    s.events.push_back(DebugEvent {
        code: 2,
        tid: 7,
        thread_handle: Some(777),
        ..Default::default()
    });
    let e = s.wait(0).unwrap().unwrap();
    assert!(f.step(&mut s, &mut h, e, &AtomicBool::new(false)).is_err());
    assert_eq!(h.calls, 0);
    f.release(&mut s).unwrap();
}

#[test]
fn title_dispatch_rejects_insufficient_stack_headroom_and_guard_pages() {
    use crate::mutation::win_session::{
        StackRegionProbe, STACK_MEM_COMMIT, STACK_PAGE_GUARD, STACK_PAGE_NOACCESS,
        STACK_PAGE_READWRITE,
    };

    // 1. Committed writable stack with < STACK_HEADROOM_BELOW bytes below RSP is rejected.
    for regions in [
        // Only 0x2000 bytes committed below SP (guard page below it).
        vec![
            StackRegionProbe {
                base: SP - 0x5000,
                size: 0x3000,
                state: STACK_MEM_COMMIT,
                protect: STACK_PAGE_READWRITE | STACK_PAGE_GUARD,
            },
            StackRegionProbe {
                base: SP - 0x2000,
                size: 0x4000,
                state: STACK_MEM_COMMIT,
                protect: STACK_PAGE_READWRITE,
            },
        ],
        // Read-only region covering stack.
        vec![StackRegionProbe {
            base: SP - 0x8000,
            size: 0x10000,
            state: STACK_MEM_COMMIT,
            protect: 0x02, // PAGE_READONLY
        }],
        // PAGE_NOACCESS region.
        vec![StackRegionProbe {
            base: SP - 0x8000,
            size: 0x10000,
            state: STACK_MEM_COMMIT,
            protect: STACK_PAGE_NOACCESS,
        }],
        // Reserved (not MEM_COMMIT) region.
        vec![StackRegionProbe {
            base: SP - 0x8000,
            size: 0x10000,
            state: 0x2000, // MEM_RESERVE
            protect: STACK_PAGE_READWRITE,
        }],
    ] {
        let (mut s, mut f, mut h) = fixture();
        s.stack_regions = Some(regions);
        hit(&mut s, &mut f, &mut h, 1, false).unwrap();
        assert_eq!(
            h.calls, 0,
            "must never latch without committed writable stack headroom"
        );
        assert!(f.redirect.ready());
        f.release(&mut s).unwrap();
    }

    // 2. Two contiguous committed writable regions covering [SP - 0x4000, SP + 8) succeed.
    let (mut s, mut f, mut h) = fixture();
    s.stack_regions = Some(vec![
        StackRegionProbe {
            base: SP - 0x5000,
            size: 0x3000,
            state: STACK_MEM_COMMIT,
            protect: STACK_PAGE_READWRITE,
        },
        StackRegionProbe {
            base: SP - 0x2000,
            size: 0x3000,
            state: STACK_MEM_COMMIT,
            protect: STACK_PAGE_READWRITE,
        },
    ]);
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    assert_eq!(h.calls, 1);
    assert!(f.redirect.pending().is_some());
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    f.release(&mut s).unwrap();
}

#[test]
fn title_dispatch_and_cleanup_barrier_discriminate_foreign_exceptions() {
    use crate::mutation::native_fakes::FAKE_OWNED_BREAKPOINT_ADDRESS;

    let (mut s, mut f, mut h) = fixture();
    // 1. Foreign breakpoint before initial_break MUST NOT consume initial_break or be handled.
    let foreign_bp = DebugEvent {
        code: 1,
        pid: 42,
        tid: 1,
        exception_code: Some(EXCEPTION_BREAKPOINT),
        exception_address: Some(M + 0x1234),
        ..Default::default()
    };
    s.events.push_back(foreign_bp);
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    assert!(
        !f.initial_break,
        "foreign breakpoint must not satisfy initial_break"
    );
    assert_eq!(s.owner.resumes.last(), Some(&(foreign_bp, false)));

    // 2. Genuine owned ntdll attach breakpoint IS accepted once.
    let owned_bp = DebugEvent {
        code: 1,
        pid: 42,
        tid: 1,
        exception_code: Some(EXCEPTION_BREAKPOINT),
        exception_address: Some(FAKE_OWNED_BREAKPOINT_ADDRESS),
        ..Default::default()
    };
    s.events.push_back(owned_bp);
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    assert!(f.initial_break);
    assert_eq!(s.owner.resumes.last(), Some(&(owned_bp, true)));

    // 3. A second owned-address breakpoint after initial_break is NOT silently swallowed.
    s.events.push_back(owned_bp);
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();
    assert_eq!(s.owner.resumes.last(), Some(&(owned_bp, false)));

    // 4. Inside cleanup_barrier, foreign breakpoints and foreign single-steps are continued
    //    unhandled (false), while only the debugger-owned barrier breakpoint ends the barrier.
    let foreign_cleanup_bp = DebugEvent {
        code: 1,
        pid: 42,
        tid: 1,
        exception_code: Some(EXCEPTION_BREAKPOINT),
        exception_address: Some(M + 0x5678),
        ..Default::default()
    };
    // Foreign single-step: dr6 bit 0 set on a mismatched RIP (not entry/ack).
    let foreign_ss = DebugEvent {
        code: 1,
        pid: 42,
        tid: 2,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        exception_address: Some(M + 0x9999),
        ..Default::default()
    };
    {
        let c2 = s.contexts.get_mut(&2).unwrap();
        c2.rip = M + 0x9999;
        c2.dr6 = 1;
    }
    s.events.push_back(foreign_cleanup_bp);
    s.events.push_back(foreign_ss);
    let mut diag = DispatchDiagnostics::default();
    let barrier = cleanup_barrier(&mut s, &mut diag).unwrap();
    assert_eq!(
        barrier.exception_address,
        Some(FAKE_OWNED_BREAKPOINT_ADDRESS)
    );
    assert_eq!(diag.breakpoint_exceptions, 1);
    assert_eq!(diag.other_exceptions, 2);
    assert!(s.owner.resumes.contains(&(foreign_cleanup_bp, false)));
    assert!(s.owner.resumes.contains(&(foreign_ss, false)));
    // Restore original context and finish release cleanly.
    f.held = Some(HeldEvent::CleanupBarrier(barrier));
    f.release(&mut s).unwrap();
}

#[test]
fn title_dispatch_tracks_per_thread_restore_exited_and_unresolved_tids() {
    // 1. Thread 2 exits normally before cleanup; Thread 1 is restored -> complete accounting.
    let (mut s, mut f, mut h) = fixture();
    let exit_tid2 = DebugEvent {
        code: 4,
        pid: 42,
        tid: 2,
        exit_code: Some(0),
        ..Default::default()
    };
    s.events.push_back(exit_tid2);
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();

    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.thread_accounting.armed_tids, vec![(1, 1), (2, 2)]);
    assert_eq!(report.thread_accounting.restored_tids, vec![(1, 1)]);
    assert_eq!(report.thread_accounting.exited_tids, vec![(2, 2)]);
    assert!(report.thread_accounting.unresolved_tids.is_empty());

    // 2. Restore failure on tid 2 keeps (2, 2) in unresolved_tids and blocks release.
    let (mut s, mut f, h) = fixture();
    s.owner.faults.restore_tid = Some(2);
    assert!(f.release(&mut s).is_err());
    let snap = s.runtime_owner_snapshot();
    let accounting = ThreadRestoreAccounting::from_snapshot(&snap);
    assert!(!accounting.is_complete());
    assert_eq!(accounting.armed_tids, vec![(1, 1), (2, 2)]);
    assert_eq!(accounting.restored_tids, vec![(1, 1)]);
    assert!(accounting.exited_tids.is_empty());
    assert_eq!(accounting.unresolved_tids, vec![(2, 2)]);
    // Clear fault and confirm release completes with both restored.
    s.owner.faults.restore_tid = None;
    f.release(&mut s).unwrap();
    let final_report = f.report(true, &h.cancel);
    assert!(final_report.thread_accounting.is_complete());
    assert_eq!(
        final_report.thread_accounting.restored_tids,
        vec![(1, 1), (2, 2)]
    );
    assert!(final_report.thread_accounting.unresolved_tids.is_empty());
}

#[test]
fn title_dispatch_handle_reused_retirement_completes_accounting_and_release() {
    let (mut s, mut f, mut h) = fixture();
    // Thread 2 was armed (instance 2), exited before EXIT_THREAD, and Windows
    // reused its numeric handle for a newer thread -> retired as "handle_reused".
    let retired = s.owner.retire_handle_reused(2).unwrap();
    assert!(retired.was_armed);
    assert_eq!(retired.cleanup_state, "handle_reused");

    // Reusing handle 102 for tid 3 creates an unarmed or newly armed instance.
    s.contexts.insert(
        3,
        ThreadContext {
            rcx: RCX,
            rip: M + L.dispatch_rva,
            rsp: SP,
            rbx: 55,
            rdi: 66,
            ..Default::default()
        },
    );
    s.events.push_back(DebugEvent {
        code: 2,
        tid: 3,
        thread_handle: Some(102),
        ..Default::default()
    });
    let e = s.wait(0).unwrap().unwrap();
    f.step(&mut s, &mut h, e, &AtomicBool::new(false)).unwrap();

    f.release(&mut s).unwrap();
    assert!(!s.attached());
    assert_eq!(s.freed.len(), 1);
    let report = f.report(true, &h.cancel);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(
        report.thread_accounting.armed_tids,
        vec![(1, 1), (2, 2), (3, 3)]
    );
    assert_eq!(report.thread_accounting.restored_tids, vec![(1, 1), (3, 3)]);
    assert_eq!(report.thread_accounting.exited_tids, vec![(2, 2)]);
    assert!(report.thread_accounting.unresolved_tids.is_empty());
}

#[test]
fn title_dispatch_post_ack_read_failure_and_cleared_dr6_continue_single_step_handled() {
    // 1. Failing marker read during Flight::step leaves the ack single-step pending;
    //    because set_context is deferred until after fallible reads, DR6 stays intact
    //    and begin_cleanup_barrier continues the pending single-step with handled=true.
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    let marker_addr = f.allocation.unwrap() + 0x800;
    s.fail_read_address = Some(marker_addr);
    let err = hit(&mut s, &mut f, &mut h, 1, true).unwrap_err();
    assert!(matches!(err, RuntimeError::MemoryRead { address, .. } if address == marker_addr));
    assert!(!f.acknowledged);
    let pending = s.owner.current_event.unwrap();
    assert_eq!(pending.exception_code, Some(EXCEPTION_SINGLE_STEP));
    let mut diag = DispatchDiagnostics::default();
    let barrier = cleanup_barrier(&mut s, &mut diag).unwrap();
    assert!(
        s.owner.resumes.contains(&(pending, true)),
        "pending ack single-step must resume handled=true: {:?}",
        s.owner.resumes
    );
    s.restore_threads().unwrap();
    s.resume(&barrier, true).unwrap();
    s.detach().unwrap();

    // 2. Even if set_context ALREADY cleared DR6 and set EFLAGS.RF before a
    //    subsequent read failure, begin_cleanup_barrier must still continue the
    //    pending owned single-step with handled=true (never DBG_EXCEPTION_NOT_HANDLED).
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    let marker_addr = f.allocation.unwrap() + 0x800;
    let c = s.contexts.get_mut(&1).unwrap();
    c.rip = M + L.dispatch_rva + 7;
    c.rsp = SP - 72;
    let ack_event = event(1);
    s.events.push_back(ack_event);
    let delivered = s.wait(0).unwrap().unwrap();
    assert_eq!(delivered, ack_event);
    let mut ctx = s.context(1).unwrap();
    assert!(s.is_owned_single_step(1, &ctx));
    ctx.dr6 &= !2;
    ctx.eflags |= 0x10000;
    s.set_context(1, &ctx).unwrap();
    assert!(s.pending_owned_single_step_cleared);
    assert!(!s.is_owned_single_step(1, &ctx));

    s.fail_read_address = Some(marker_addr);
    assert!(s.read(marker_addr, 32).is_err());

    let mut diag = DispatchDiagnostics::default();
    let barrier = cleanup_barrier(&mut s, &mut diag).unwrap();
    assert!(
        s.owner.resumes.contains(&(ack_event, true)),
        "cleared owned ack single-step must resume handled=true: {:?}",
        s.owner.resumes
    );
    assert!(!s.pending_owned_single_step_cleared);
    s.restore_threads().unwrap();
    s.resume(&barrier, true).unwrap();
    s.detach().unwrap();
}

#[test]
fn title_dispatch_always_uses_cleanup_barrier_after_ack_and_after_enroll_failure() {
    use crate::mutation::native_fakes::FAKE_OWNED_BREAKPOINT_ADDRESS;

    // 1. After ack_event, Flight::release() must resume ack_event via cleanup_barrier()
    //    and establish an owned breakpoint barrier BEFORE restoring threads (never restoring
    //    directly on LoopEvent(ack_event)).
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    assert!(matches!(f.held, Some(HeldEvent::LoopEvent(_, true))));
    let resumes_before = s.owner.resumes.len();
    f.release(&mut s).unwrap();
    let release_resumes = &s.owner.resumes[resumes_before..];
    // First resume in release is the held ack_event continued by begin_cleanup_barrier(),
    // followed by Barrier #1 and Verification Barrier #2 (both owned breakpoints).
    assert!(
        release_resumes.len() >= 3,
        "release must continue ack, Barrier #1, and post-resume Verification Barrier: {release_resumes:?}"
    );
    assert_eq!(
        release_resumes[0].0.exception_code,
        Some(EXCEPTION_SINGLE_STEP)
    );
    assert!(release_resumes[0].1);
    assert_eq!(
        release_resumes[1].0.exception_address,
        Some(FAKE_OWNED_BREAKPOINT_ADDRESS)
    );
    assert_eq!(
        release_resumes[2].0.exception_address,
        Some(FAKE_OWNED_BREAKPOINT_ADDRESS)
    );
    assert!(!s.attached());

    // 2. After an enroll() failure on a fake CREATE_THREAD event (active HWBP on tid 7),
    //    Flight::release() must NOT restore on LoopEvent(CREATE_THREAD); it must continue
    //    the create event and establish an owned breakpoint cleanup_barrier() first.
    let (mut s, mut f, mut h) = fixture();
    s.contexts.insert(
        7,
        ThreadContext {
            dr7: 0x405,
            ..Default::default()
        },
    );
    let create_bad = DebugEvent {
        code: 2,
        tid: 7,
        thread_handle: Some(777),
        ..Default::default()
    };
    s.events.push_back(create_bad);
    let e = s.wait(0).unwrap().unwrap();
    assert!(f.step(&mut s, &mut h, e, &AtomicBool::new(false)).is_err());
    assert!(matches!(f.held, Some(HeldEvent::LoopEvent(ev, true)) if ev == create_bad));
    let resumes_before = s.owner.resumes.len();
    f.release(&mut s).unwrap();
    let release_resumes = &s.owner.resumes[resumes_before..];
    assert!(release_resumes.len() >= 3, "{release_resumes:?}");
    assert_eq!(release_resumes[0], (create_bad, true));
    assert_eq!(
        release_resumes[1].0.exception_address,
        Some(FAKE_OWNED_BREAKPOINT_ADDRESS)
    );
    assert_eq!(
        release_resumes[2].0.exception_address,
        Some(FAKE_OWNED_BREAKPOINT_ADDRESS)
    );
    assert!(!s.attached());
}

#[test]
fn title_dispatch_disarms_other_threads_before_recheck_and_redirect() {
    // 1. Even when hooks.recheck() rejects, tid 2 was already disarmed before recheck() ran.
    let (mut s, mut f, mut h) = fixture();
    h.valid = false;
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 5);
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert_eq!(h.recheck_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 0);
    let snap = s.runtime_owner_snapshot();
    assert_eq!(
        snap.threads
            .iter()
            .find(|t| t.tid == 2)
            .map(|t| t.cleanup_state),
        Some("original_restored")
    );
    assert_eq!(
        snap.threads
            .iter()
            .find(|t| t.tid == 1)
            .map(|t| t.cleanup_state),
        Some("armed")
    );
    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert_eq!(report.thread_accounting.armed_tids, vec![(1, 1), (2, 2)]);
    assert_eq!(report.thread_accounting.restored_tids, vec![(1, 1), (2, 2)]);

    // 2. If disarm_other_threads fails on tid 2, step() aborts BEFORE hooks.recheck() runs.
    let (mut s, mut f, mut h) = fixture();
    s.owner.faults.disarm_other_tid_fault = Some(2);
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert_eq!(
        h.recheck_calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "disarm_other_threads must execute before hooks.recheck()"
    );
    assert_eq!(h.calls, 0);
    assert!(f.redirect.ready());
    s.owner.faults.disarm_other_tid_fault = None;
    f.release(&mut s).unwrap();

    // 3. Normal accepted redirect: tid 2 is disarmed before redirect and stays accounted in armed/restored.
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 0);
    assert_eq!(s.contexts[&1].dr7 & 0xFF, 5);
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.thread_accounting.armed_tids, vec![(1, 1), (2, 2)]);
    assert_eq!(report.thread_accounting.restored_tids, vec![(1, 1), (2, 2)]);
}

#[test]
fn title_dispatch_fails_closed_on_immediate_post_restore_readback_mismatch() {
    let (mut s, mut f, h) = fixture();
    s.owner.faults.readback_mismatch_tid = Some(2);
    let err = f.release(&mut s).unwrap_err();
    assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
    assert!(s.attached());
    assert!(s.freed.is_empty());
    let report = f.report(false, &h.cancel);
    assert!(!report.released);
    assert_eq!(report.thread_accounting.unresolved_tids, vec![(2, 2)]);
    assert!(
        report
            .diagnostics
            .cleanup_detail
            .as_deref()
            .is_some_and(|d| d.contains("readback mismatch")),
        "cleanup_detail should record readback mismatch: {:?}",
        report.diagnostics.cleanup_detail
    );
}

#[test]
fn title_dispatch_detects_and_repairs_ntcontinue_dr7_resurrection_before_detach() {
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    s.owner.faults.resurrect_dr_on_resume = Some((2, 1));
    f.release(&mut s).unwrap();
    assert!(!s.attached());
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 0);
    let report = f.report(true, &h.cancel);
    assert!(report.released);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.diagnostics.verification_passes, 2);
    assert_eq!(report.diagnostics.resurrected_tids, vec![(2, 2)]);
}

#[test]
fn title_dispatch_fails_closed_when_dr7_resurrection_exceeds_retry_budget() {
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    s.owner.faults.resurrect_dr_on_resume = Some((2, 99));
    let err = f.release(&mut s).unwrap_err();
    assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
    assert!(s.attached());
    let snap = s.runtime_owner_snapshot();
    assert_eq!(
        snap.threads
            .iter()
            .find(|t| t.tid == 2)
            .map(|t| t.cleanup_state),
        Some("restore_failed")
    );
    let report = f.report(false, &h.cancel);
    assert!(!report.released);
    assert_eq!(report.thread_accounting.unresolved_tids, vec![(2, 2)]);
    assert!(report.diagnostics.cleanup_detail.is_some());
}

#[test]
fn title_dispatch_cleanup_barrier_drains_large_attach_burst_after_early_enroll_refusal() {
    let mut mem = ByteMemory::default();
    mem.write(M + L.dispatch_rva, &L.dispatch_signature);
    let mut s = FakeDebugSession::from_parts(42, mem, M, 77);
    let mut f = Flight::new(input());
    f.prepare(&mut s).unwrap();
    let mut h = Hooks {
        valid: true,
        cancel: Default::default(),
        cancel_in_review: false,
        calls: 0,
        recheck_calls: std::sync::atomic::AtomicUsize::new(0),
    };

    // Queue 300 fake CREATE_THREAD + 150 LOAD_DLL events; thread #10 has active DR7=0x405.
    for tid in 1..=300u32 {
        let dr7 = if tid == 10 { 0x405 } else { 0 };
        s.contexts.insert(
            tid,
            ThreadContext {
                dr7,
                ..Default::default()
            },
        );
        s.events.push_back(DebugEvent {
            code: 2,
            pid: 42,
            tid,
            thread_handle: Some(1000 + u64::from(tid)),
            ..Default::default()
        });
    }
    for dll in 0..150u32 {
        s.events.push_back(DebugEvent {
            code: 6,
            pid: 42,
            tid: 1,
            exit_code: Some(dll),
            ..Default::default()
        });
    }

    // Threads 1..=9 enroll and arm cleanly; thread 10 refuses with active hardware breakpoints.
    for tid in 1..=9u32 {
        let ev = s.wait(0).unwrap().unwrap();
        assert_eq!(ev.tid, tid);
        f.step(&mut s, &mut h, ev, &AtomicBool::new(false)).unwrap();
    }
    let ev10 = s.wait(0).unwrap().unwrap();
    assert_eq!(ev10.tid, 10);
    assert!(f
        .step(&mut s, &mut h, ev10, &AtomicBool::new(false))
        .is_err());

    // cleanup_barrier() must drain all remaining 290 CREATE_THREAD + 150 LOAD_DLL = 440 events
    // (exceeding the old 100-round cap) and cleanly restore threads 1..=9.
    f.release(&mut s).unwrap();
    assert!(!s.attached());
    assert!(s.events.is_empty());
    let report = f.report(true, &h.cancel);
    assert!(report.released);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.thread_accounting.armed_tids.len(), 9);
    assert_eq!(report.thread_accounting.restored_tids.len(), 9);
    assert!(report.thread_accounting.unresolved_tids.is_empty());
}

#[test]
fn title_dispatch_cleanup_barrier_handles_restore_failed_single_step_as_handled() {
    // Trigger B of HIGH-1: disarm_other_threads fails on tid 2 -> tid 2 enters
    // cleanup_state == "restore_failed" with DR0/DR1/DR7=0x405 still active.
    // During cleanup_barrier(), tid 2 hits DR0 and DR1 before the owned
    // breakpoint arrives; both must be resumed handled=true (DBG_CONTINUE),
    // while a foreign single-step on tid 2 still resumes handled=false.
    let (mut s, mut f, mut h) = fixture();
    s.owner.faults.disarm_other_tid_fault = Some(2);
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    assert_eq!(
        s.runtime_owner_snapshot()
            .threads
            .iter()
            .find(|t| t.tid == 2)
            .map(|t| t.cleanup_state),
        Some("restore_failed")
    );
    s.owner.faults.disarm_other_tid_fault = None;

    let entry = M + L.dispatch_rva;
    let ack = entry + 7;
    {
        let c2 = s.contexts.get_mut(&2).unwrap();
        c2.rip = entry;
        c2.dr0 = entry;
        c2.dr1 = ack;
        c2.dr7 = 0x405;
    }
    let rf_entry_ss = DebugEvent {
        code: 1,
        pid: 42,
        tid: 2,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        exception_address: Some(entry),
        ..Default::default()
    };
    s.events.push_back(rf_entry_ss);

    f.release(&mut s).unwrap();
    assert!(!s.attached());
    assert!(
        s.owner.resumes.contains(&(rf_entry_ss, true)),
        "restore_failed owned single-step must resume handled=true: {:?}",
        s.owner.resumes
    );
    assert!(!s.owner.resumes.contains(&(rf_entry_ss, false)));
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 0);

    // Negative control: a genuinely foreign single-step on a restore_failed thread
    // (mismatched RIP) must still resume handled=false.
    let (mut s, mut f, mut h) = fixture();
    s.owner.faults.disarm_other_tid_fault = Some(2);
    assert!(hit(&mut s, &mut f, &mut h, 1, false).is_err());
    s.owner.faults.disarm_other_tid_fault = None;
    {
        let c2 = s.contexts.get_mut(&2).unwrap();
        c2.rip = M + 0x9999;
        c2.dr6 = 1;
    }
    let foreign_ss = DebugEvent {
        code: 1,
        pid: 42,
        tid: 2,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        exception_address: Some(M + 0x9999),
        ..Default::default()
    };
    s.events.push_back(foreign_ss);
    f.release(&mut s).unwrap();
    assert!(
        s.owner.resumes.contains(&(foreign_ss, false)),
        "foreign single-step on restore_failed thread must stay handled=false: {:?}",
        s.owner.resumes
    );
}

#[test]
fn title_dispatch_step_handles_resurrected_single_step_on_disarmed_and_restore_failed_thread() {
    let entry = M + L.dispatch_rva;
    let ack = entry + 7;

    // 1. Thread 1 latches DR0 -> disarm_other_threads(1) moves tid 2 to
    //    "original_restored". Before tid 1 reaches DR1, tid 2 resurrects
    //    DR0/DR1/DR7=0x405 and hits DR0 (then DR1). Flight::step() must handle
    //    both with handled=true, re-clear tid 2's DRs, record (2, 2), and still
    //    let tid 1 complete its DR1 acknowledgement cleanly.
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    assert!(f.redirect.pending().is_some());
    assert_eq!(
        s.runtime_owner_snapshot()
            .threads
            .iter()
            .find(|t| t.tid == 2)
            .map(|t| t.cleanup_state),
        Some("original_restored")
    );

    for (rip, label) in [(entry, "DR0"), (ack, "DR1")] {
        {
            let live = s.owner.threads.get_mut(&2).unwrap();
            live.current_debug = [entry, ack, 0, 0, 0xFFFF_0FF0, 0x405];
            let c2 = s.contexts.get_mut(&2).unwrap();
            c2.rip = rip;
            c2.dr0 = entry;
            c2.dr1 = ack;
            c2.dr6 = 0xFFFF_0FF0;
            c2.dr7 = 0x405;
        }
        let ss = DebugEvent {
            code: 1,
            pid: 42,
            tid: 2,
            exception_code: Some(EXCEPTION_SINGLE_STEP),
            exception_address: Some(rip),
            ..Default::default()
        };
        s.events.push_back(ss);
        let ev = s.wait(0).unwrap().unwrap();
        let cancel = h.cancel.clone();
        f.step(&mut s, &mut h, ev, &cancel).unwrap();
        assert_eq!(
            s.owner.resumes.last(),
            Some(&(ss, true)),
            "resurrected {label} single-step on disarmed tid 2 must resume handled=true"
        );
        assert_eq!(
            s.contexts[&2].dr7 & 0xFF,
            0,
            "resurrected {label} must re-clear tid 2 debug registers immediately"
        );
        assert!(!f.acknowledged);
    }

    // Negative control: foreign single-step on tid 2 still resumes handled=false.
    {
        let c2 = s.contexts.get_mut(&2).unwrap();
        c2.rip = M + 0xBEEF;
        c2.dr6 = 1;
    }
    let foreign = DebugEvent {
        code: 1,
        pid: 42,
        tid: 2,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        exception_address: Some(M + 0xBEEF),
        ..Default::default()
    };
    s.events.push_back(foreign);
    let ev = s.wait(0).unwrap().unwrap();
    let cancel = h.cancel.clone();
    f.step(&mut s, &mut h, ev, &cancel).unwrap();
    assert_eq!(s.owner.resumes.last(), Some(&(foreign, false)));

    // Thread 1 completes normally and report records tid 2 resurrection.
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    assert!(f.acknowledged);
    assert_eq!(f.completion, Completion::Returned);
    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert!(report.released);
    assert_eq!(report.diagnostics.resurrected_tids, vec![(2, 2)]);

    // 2. If clear_thread_debug_registers_now fails during Flight::step() on a
    //    resurrected single-step after set_context cleared DR6, cleanup must
    //    still continue that pending single-step with handled=true (HIGH-1 + MEDIUM-2).
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    {
        let live = s.owner.threads.get_mut(&2).unwrap();
        live.current_debug = [entry, ack, 0, 0, 0xFFFF_0FF0, 0x405];
        let c2 = s.contexts.get_mut(&2).unwrap();
        c2.rip = entry;
        c2.dr0 = entry;
        c2.dr1 = ack;
        c2.dr6 = 0xFFFF_0FF0;
        c2.dr7 = 0x405;
    }
    s.owner.faults.readback_mismatch_tid = Some(2);
    let ss = DebugEvent {
        code: 1,
        pid: 42,
        tid: 2,
        exception_code: Some(EXCEPTION_SINGLE_STEP),
        exception_address: Some(entry),
        ..Default::default()
    };
    s.events.push_back(ss);
    let ev = s.wait(0).unwrap().unwrap();
    let cancel = h.cancel.clone();
    let err = f.step(&mut s, &mut h, ev, &cancel).unwrap_err();
    assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
    assert!(s.pending_owned_single_step_cleared);
    assert_eq!(f.diagnostics.resurrected_tids, vec![(2, 2)]);
    s.owner.faults.readback_mismatch_tid = None;
    let mut diag = DispatchDiagnostics::default();
    let barrier = cleanup_barrier(&mut s, &mut diag).unwrap();
    assert!(
        s.owner.resumes.contains(&(ss, true)),
        "pending cleared resurrected single-step must resume handled=true: {:?}",
        s.owner.resumes
    );
    assert!(!s.owner.resumes.contains(&(ss, false)));
    s.restore_threads().unwrap();
    s.resume(&barrier, true).unwrap();
    s.detach().unwrap();
}

#[test]
fn title_dispatch_records_resurrection_caught_during_verify_cleanup_barrier() {
    // MEDIUM-1 through Flight::release(): single resurrection caught inside
    // cleanup_barrier() during verification forces pass 2 and records (2, 2).
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    s.owner.faults.resurrect_single_step_on_resume = Some((2, 1));
    f.release(&mut s).unwrap();
    assert!(!s.attached());
    let report = f.report(true, &h.cancel);
    assert!(report.released);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.diagnostics.verification_passes, 2);
    assert_eq!(report.diagnostics.resurrected_tids, vec![(2, 2)]);

    // Persistent resurrection inside cleanup_barrier() fails closed on pass 3,
    // retains the frozen verify_barrier, and records verification_passes == 3
    // and resurrected_tids == [(2, 2)].
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    s.owner.faults.resurrect_single_step_on_resume = Some((2, 99));
    let err = f.release(&mut s).unwrap_err();
    assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
    assert!(s.attached());
    let pending = s.pending_owned_barrier().unwrap();
    assert_eq!(f.held, Some(HeldEvent::CleanupBarrier(pending)));
    let report = f.report(false, &h.cancel);
    assert_eq!(report.diagnostics.verification_passes, 3);
    assert_eq!(report.diagnostics.resurrected_tids, vec![(2, 2)]);
}

#[test]
fn title_dispatch_release_retains_frozen_verify_barrier_across_retry_without_resuming_dirty_threads(
) {
    // LOW-1: when verify_post_resume_debug_registers fails on final_pass with
    // tid 2 still dirty (DR7=0x405), Flight::release() must retain the frozen
    // verify_barrier so retries restore tid 2 BEFORE resuming any threads.
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    s.owner.faults.resurrect_dr_on_resume = Some((2, 99));

    let err = f.release(&mut s).unwrap_err();
    assert_eq!(err.code(), "HOOK_RESTORE_UNVERIFIED");
    assert_eq!(f.release_phase, ReleasePhase::PendingRestore);
    let frozen_barrier = s.pending_owned_barrier().unwrap();
    assert_eq!(
        f.held,
        Some(HeldEvent::CleanupBarrier(frozen_barrier)),
        "Flight::release() must retain verify_barrier on failure"
    );
    assert_eq!(s.contexts[&2].dr7, 0x405);

    // Stop further resurrections so retry can verify clean after restoring tid 2.
    s.owner.faults.resurrect_dr_on_resume = None;

    // If restore fails on retry, ZERO resumes may occur (dirty tid 2 stays frozen).
    let resumes_before = s.owner.resumes.len();
    s.owner.faults.restore_tid = Some(2);
    assert!(f.release(&mut s).is_err());
    assert_eq!(
        s.owner.resumes.len(),
        resumes_before,
        "retry must restore at the already-frozen verify_barrier without resuming dirty threads"
    );
    assert_eq!(f.held, Some(HeldEvent::CleanupBarrier(frozen_barrier)));

    // Clear restore fault: retry restores tid 2 directly at frozen_barrier,
    // then resumes frozen_barrier for clean verification pass and detaches
    // with exactly 2 resumes (frozen_barrier + final clean verify barrier).
    s.owner.faults.restore_tid = None;
    let restores_before = s.owner.restore_attempts.len();
    f.release(&mut s).unwrap();
    assert!(!s.attached());
    assert_eq!(s.contexts[&2].dr7 & 0xFF, 0);
    assert_eq!(s.owner.restore_attempts.len(), restores_before + 1);
    assert_eq!(s.owner.restore_attempts.last(), Some(&(2, 2)));
    let retry_resumes = &s.owner.resumes[resumes_before..];
    assert_eq!(
        retry_resumes.len(),
        2,
        "retry must not run an extra cleanup_barrier resume before restoring: {retry_resumes:?}"
    );
    assert_eq!(retry_resumes[0], (frozen_barrier, true));
}

#[test]
fn title_dispatch_adopts_without_arming_new_threads_after_entry_latched() {
    // LOW-3.2: after entry is latched (and non-dispatch threads disarmed),
    // a newly arriving CREATE_THREAD event must be adopted without arming.
    let (mut s, mut f, mut h) = fixture();
    hit(&mut s, &mut f, &mut h, 1, false).unwrap();
    assert!(f.redirect.pending().is_some());

    s.contexts.insert(9, ThreadContext::default());
    let late_create = DebugEvent {
        code: 2,
        pid: 42,
        tid: 9,
        thread_handle: Some(909),
        ..Default::default()
    };
    s.events.push_back(late_create);
    let ev = s.wait(0).unwrap().unwrap();
    let cancel = h.cancel.clone();
    f.step(&mut s, &mut h, ev, &cancel).unwrap();

    assert_eq!(s.contexts[&9].dr0, 0);
    assert_eq!(s.contexts[&9].dr1, 0);
    assert_eq!(s.contexts[&9].dr7, 0);
    let snap = s.runtime_owner_snapshot();
    let late = snap.threads.iter().find(|t| t.tid == 9).unwrap();
    assert!(!late.was_armed);
    assert_eq!(late.cleanup_state, "not_armed");

    s.memory
        .write(f.allocation.unwrap() + 0x800, &result(3, 3, 1, 1));
    hit(&mut s, &mut f, &mut h, 1, true).unwrap();
    f.release(&mut s).unwrap();
    let report = f.report(true, &h.cancel);
    assert!(report.released);
    assert!(report.thread_accounting.is_complete());
    assert_eq!(report.thread_accounting.armed_tids, vec![(1, 1), (2, 2)]);
    assert_eq!(report.thread_accounting.restored_tids, vec![(1, 1), (2, 2)]);
}

fn insertion_review(build: PlayerBuild, count: u32, delta: u32) -> Review {
    use serde_json::json;
    let budget = json!({"fame":0,"rank":0,"earned":0,"spent":0,"available":0});
    Review {
        response: json!({"title_progress_review":{
            "titles":[{"id":17017,"kind":2,"key":61450,"count":null,"availability":"absent","editable":true,
                "max_target":"3","max_delta":"3"}],
            "preview":{"kind":2,"key":61450,"current":"0","target":delta.to_string(),
            "category_id":29207,"review_id":"d".repeat(64),"before":budget,"expected":budget,
            "fame_delta":0,"earned_delta":0,"siblings":[{"id":17017,"threshold":10,
            "before":"absent","after":"absent","nominal_fame":24,"credited_fame":0}]}}}),
        before: "b".repeat(64),
        expected: Some("c".repeat(64)),
        sites_verified: true,
        build,
        base: M,
        roots: [0x400000, 0x410000, 0x420000, 0x200300000],
        defeat: Some(crate::title_progress::insertion_fixture(build, count)),
        world: Some(crate::title_progress::WorldWitness {
            binding: "a".repeat(64),
            checks: input().checks,
        }),
        claims: Some(crate::title_progress::ClaimWitness {
            insertions: Vec::new(),
            checks: vec![Guard::Qword(0x405ea0, 0)],
        }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InsertFault {
    None,
    Block,
    Before,
    AfterGate,
    Null,
    Misaligned,
    Noncanonical,
    WrongPointer,
    BadKey,
    BadCount,
    BadTail,
    BadSize,
    BadMask,
    BadBuckets,
    BadHead,
    ChangedRoot,
    BeforeEvaluation,
}

// Only interpret the instructions emitted by this fixed title path. No
// process handles or executable pages. Calls to the three game functions
// are modeled by the fixture, while local calls follow real rel32 fixups.
fn run_insertion(input: &Input, code: &[u8], fault: InsertFault) -> (Vec<u8>, u32, u32) {
    use std::cmp::Ordering::{Equal, Greater, Less};
    use InsertFault::*;
    let t = targets_for(input.build).unwrap();
    let Some(DefeatWitness::Absent { observation, .. }) = &input.map else {
        unreachable!()
    };
    let map = input.roots[3] + crate::title_progress::DEFEAT_MAP_OFFSET;
    let payload = 0x400040018u64;
    let mut data = ByteMemory::default();
    for check in review_checks(input, t).unwrap() {
        match check {
            Guard::Byte(a, n) => data.write(a, &[n]),
            Guard::Word(a, n) => data.write(a, &n.to_le_bytes()),
            Guard::Dword(a, n) => data.write(a, &n.to_le_bytes()),
            Guard::Qword(a, n) => data.write(a, &n.to_le_bytes()),
        }
    }
    if fault == Before {
        data.write(map + 0x28, &[1]);
    }
    let mut marker = vec![0; 32];
    let (mut rax, mut rcx, mut rdx, mut r10, mut r11, mut slot) =
        (0u64, 0u64, 0u32, 0u64, 0u64, 0u64);
    let mut returns = Vec::new();
    let mut flags = Equal;
    let (mut gates, mut calls, mut evals) = (0u32, 0u32, 0u32);
    // Skip saved registers, six XMMs and MXCSR, verified separately.
    assert_eq!(&code[15..19], &0x98u32.to_le_bytes());
    let mut pc = 19 + 6 * 6 + 8;
    for _ in 0..20000 {
        let bytes = &code[pc..];
        let dword = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let qword = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let branch = |i: usize| {
            (pc + i + 4)
                .checked_add_signed(dword(i) as i32 as isize)
                .unwrap()
        };
        let read = |address: u64, size: usize| {
            if calls > 0 {
                assert!(
                    !(0x400000000..0x400000080).contains(&address),
                    "retired bucket read"
                );
            }
            let mut n = [0; 8];
            n[..size].copy_from_slice(&data.read(address, size).unwrap());
            u64::from_le_bytes(n)
        };
        pc = match bytes {
            [0xe8, ..] => {
                returns.push(pc + 5);
                branch(1)
            }
            [0xe9, ..] => branch(1),
            [0xc3, ..] => returns.pop().unwrap(),
            [0x0f, op @ (0x82 | 0x84 | 0x85 | 0x87), ..] => {
                let take = match *op {
                    0x82 => flags == Less,
                    0x84 => flags == Equal,
                    0x85 => flags != Equal,
                    0x87 => flags == Greater,
                    _ => unreachable!(),
                };
                if take {
                    branch(2)
                } else {
                    pc + 6
                }
            }
            [0x49, 0xba, ..] => {
                r10 = qword(2);
                pc + 10
            }
            [0x49, 0xbb, ..] => {
                r11 = qword(2);
                pc + 10
            }
            [0x4d, 0x39, 0x1a, ..] => {
                flags = read(r10, 8).cmp(&r11);
                pc + 3
            }
            [0x41, 0x81, 0x3a, ..] => {
                flags = read(r10, 4).cmp(&u64::from(dword(3)));
                pc + 7
            }
            [0x41, 0x80, 0x3a, n, ..] => {
                flags = read(r10, 1).cmp(&u64::from(*n));
                pc + 4
            }
            [0x48, 0xb9, ..] => {
                rcx = qword(2);
                pc + 10
            }
            [0xba, ..] => {
                rdx = dword(1);
                pc + 5
            }
            [0x48, 0xb8, ..] => {
                rax = qword(2);
                pc + 10
            }
            [0x84, 0xc0, ..] => {
                flags = (rax as u8).cmp(&0);
                pc + 2
            }
            [0x48, 0x3d, ..] => {
                flags = rax.cmp(&u64::from(dword(2)));
                pc + 6
            }
            [0x4c, 0x39, 0xd0, ..] => {
                flags = rax.cmp(&r10);
                pc + 3
            }
            [0xa8, 7, ..] => {
                flags = (rax & 7).cmp(&0);
                pc + 2
            }
            [0x48, op @ (0x89 | 0x8b | 0x3b), 0x84, 0x24, 0x88, 0, 0, 0, ..] => {
                match *op {
                    0x89 => slot = rax,
                    0x8b => rax = slot,
                    0x3b => flags = rax.cmp(&slot),
                    _ => unreachable!(),
                }
                pc + 8
            }
            [0x81, 0x78, 0xf8, ..] => {
                flags = read(rax - 8, 4).cmp(&u64::from(dword(3)));
                pc + 7
            }
            [0x83, 0x78, 4, 0, ..] => {
                flags = read(rax + 4, 4).cmp(&0);
                pc + 4
            }
            [0x48, 0x83, 0x78, off, 0, ..] => {
                flags = read(rax + u64::from(*off), 8).cmp(&0);
                pc + 5
            }
            [0x81, 0x38, ..] => {
                flags = read(rax, 4).cmp(&u64::from(dword(2)));
                pc + 6
            }
            [0xc7, 0x05, ..] => {
                let at = branch(2) + 4 - 0x800;
                marker[at..at + 4].copy_from_slice(&bytes[6..10]);
                if fault == BeforeEvaluation && at == 8 && calls == input.increments() {
                    data.write(payload, &[0]);
                }
                if at == 0 {
                    assert!(returns.is_empty());
                    assert!(gates <= 1);
                    return (marker, calls, evals);
                }
                pc + 10
            }
            [0x48, 0x89, 0x05, ..] => {
                assert_eq!(branch(3), 0x818);
                marker[24..].copy_from_slice(&rax.to_le_bytes());
                pc + 7
            }
            [0xff, 0xd0, ..] => {
                if rax == M + t.gate_fn_rva {
                    gates += 1;
                    rax = u64::from(fault != Block);
                    if fault == AfterGate {
                        data.write(0x400000000, &[1]);
                    }
                } else if rax == M + t.defeat_fn_rva {
                    assert_eq!((gates, rcx, rdx), (1, input.roots[2], 61450));
                    calls += 1;
                    rax = payload;
                    if calls == 1 {
                        let b = observation.b_after;
                        let f = if b == 8 { 0x400000000u64 } else { 0x410000000 };
                        data.write(map + 16, &(observation.n_before + 1).to_le_bytes());
                        data.write(map + 24, &f.to_le_bytes());
                        data.write(map + 32, &(f + 16 * b).to_le_bytes());
                        data.write(map + 40, &(f + 16 * b).to_le_bytes());
                        data.write(map + 48, &(b - 1).to_le_bytes());
                        data.write(map + 56, &b.to_le_bytes());
                        data.write(payload - 8, &rdx.to_le_bytes());
                        data.write(payload - 4, &[0xfe; 4]);
                        data.write(payload, &[0; 24]);
                        match fault {
                            Null => rax = 0,
                            Misaligned => rax += 1,
                            Noncanonical => rax = 0x800000000000,
                            BadKey => data.write(payload - 8, &[0]),
                            BadTail => data.write(payload + 23, &[1]),
                            BadSize => data.write(map + 16, &[0]),
                            BadMask => data.write(map + 48, &[0]),
                            BadBuckets => data.write(map + 56, &[0]),
                            BadHead => data.write(map + 8, &[1]),
                            ChangedRoot => data.write(input.roots[2], &[1]),
                            None | Block | Before | AfterGate | WrongPointer | BadCount
                            | BeforeEvaluation => {}
                        }
                    } else if fault == WrongPointer {
                        rax += 64;
                    }
                    data.write(
                        payload,
                        &(calls + u32::from(fault == BadCount)).to_le_bytes(),
                    );
                } else {
                    assert_eq!(
                        (rax, rcx, rdx, calls),
                        (
                            M + t.eval_fn_rva,
                            M + t.expected_eval_owner_rva,
                            61450,
                            input.increments()
                        )
                    );
                    evals += 1;
                }
                pc + 2
            }
            _ => unreachable!("unexpected instruction at {pc:x}"),
        };
    }
    unreachable!("unbounded fixture control flow")
}

#[test]
fn title_dispatch_absent_defeat_runs_guarded_first_insert_and_evaluation_in_memory() {
    use InsertFault::*;
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        for count in [0, 8] {
            for delta in 1..=3 {
                let mut review = insertion_review(build, count, delta);
                let i = Input::reviewed(&review, input().nonce).unwrap();
                assert!(
                    matches!(i.call, TitleCall::AbsentDefeat { key:61450, delta:d } if d==delta)
                );
                let bytes = image(&i).unwrap();
                assert_eq!(&bytes[0x800..0x820], &[0; 32]);
                if let Some(dir) = std::env::var_os("NIOH3_TITLE_EVIDENCE") {
                    std::fs::write(
                        std::path::PathBuf::from(dir)
                            .join(format!("absent-{build:?}-{count}-{delta}.bin")),
                        &bytes,
                    )
                    .unwrap();
                }
                for fault in [
                    None,
                    Block,
                    Before,
                    AfterGate,
                    Null,
                    Misaligned,
                    Noncanonical,
                    WrongPointer,
                    BadKey,
                    BadCount,
                    BadTail,
                    BadSize,
                    BadMask,
                    BadBuckets,
                    BadHead,
                    ChangedRoot,
                    BeforeEvaluation,
                ] {
                    let (marker, calls, evals) = run_insertion(&i, &bytes, fault);
                    let (expected, updates, evaluations) = match fault {
                        None => (result(3, delta, 1, 1), delta, 1),
                        Block => (result(1, 0, 0, 0), 0, 0),
                        Before | AfterGate => {
                            (result(2, 0, 0, u32::from(fault == AfterGate)), 0, 0)
                        }
                        WrongPointer if delta == 1 => (result(3, 1, 1, 1), 1, 1),
                        WrongPointer => (result(4, 1, 0, 1), 2, 0),
                        BeforeEvaluation => (result(4, delta, 0, 1), delta, 0),
                        Null | Misaligned | Noncanonical | BadKey | BadCount | BadTail
                        | BadSize | BadMask | BadBuckets | BadHead | ChangedRoot => {
                            (result(4, 0, 0, 1), 1, 0)
                        }
                    };
                    assert_eq!(
                        (marker.clone(), calls, evals),
                        (expected, updates, evaluations),
                        "{build:?} {count} {delta} {fault:?}"
                    );
                    assert!(decode(&marker, &i).is_some());
                }
                review.response["title_progress_review"]["titles"][0]["count"] =
                    serde_json::json!("0");
                assert!(Input::reviewed(&review, i.nonce).is_none());
            }
        }
    }
}

#[test]
fn title_dispatch_absent_rejects_mixed_proof_and_retired_vector_alias() {
    let mut review = insertion_review(PlayerBuild::Pc30002, 8, 2);
    let mut i = Input::reviewed(&review, 1).unwrap();
    i.checks.push(Guard::Byte(0x40000007f, 0));
    assert!(image(&i).is_err());
    review.build = PlayerBuild::Pc30101;
    assert!(Input::reviewed(&review, 1).is_none());
    review.build = PlayerBuild::Pc30002;
    review.defeat = Some(DefeatWitness::Existing {
        key: 61450,
        bucket: 0,
        node: 0x400030000,
        checks: input().checks,
    });
    assert!(Input::reviewed(&review, 1).is_none());
}
