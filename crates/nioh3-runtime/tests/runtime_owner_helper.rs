//! Bounded Windows acceptance for the runtime-owner state protocol.
//!
//! The test owns and spawns `runtime_mutation_helper`; it never discovers,
//! starts or attaches to the game. Deterministic fake tests cover injected
//! partial-restore, detach and foreign-exception failures. This test adds the
//! real Win32 evidence that event handles may be retired and numerically
//! reused, contexts require a pending stop event, handled breakpoint events
//! resume the target, and detach leaves the helper alive.
#![cfg(all(feature = "test-helper", windows))]

use nioh3_runtime::mutation::win_session::{
    DebugSession, RemoteSession, WindowsDebugSession, WindowsRemoteSession, EXCEPTION_BREAKPOINT,
    WAIT_OBJECT_0,
};
use nioh3_runtime::RuntimeError;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

/// Serialize real-Windows debugger helper tests so process handle-count checks
/// never observe another parallel test's child or debug handles.
static LIVE_OWNER_TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_live_owner_test() -> std::sync::MutexGuard<'static, ()> {
    LIVE_OWNER_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn process_handle_count() -> u32 {
    let mut count = 0;
    assert_ne!(
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) },
        0
    );
    count
}

struct Helper {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pid: u32,
    page: u64,
}

impl Helper {
    fn spawn() -> Result<Self, RuntimeError> {
        let path = env!("CARGO_BIN_EXE_runtime_mutation_helper");
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| RuntimeError::Io {
                path: path.to_string(),
                detail: error.to_string(),
            })?;
        let stdin = child.stdin.take().ok_or(RuntimeError::SessionNotOpen)?;
        let stdout = child.stdout.take().ok_or(RuntimeError::SessionNotOpen)?;
        let mut helper = Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            pid: 0,
            page: 0,
        };
        let ready = helper.line()?;
        let fields = ready.trim().split('\t').collect::<Vec<_>>();
        if fields.first().copied() != Some("ready") {
            return Err(RuntimeError::SessionNotOpen);
        }
        helper.pid = fields
            .get(1)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        helper.page = fields
            .get(3)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        if helper.pid == 0 || helper.page == 0 {
            return Err(RuntimeError::SessionNotOpen);
        }
        Ok(helper)
    }

    fn line(&mut self) -> Result<String, RuntimeError> {
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .map_err(|error| RuntimeError::Io {
                path: "runtime-owner helper stdout".to_string(),
                detail: error.to_string(),
            })?;
        Ok(line)
    }

    fn command(&mut self, command: &str) -> Result<String, RuntimeError> {
        self.stdin
            .write_all(format!("{command}\n").as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|error| RuntimeError::Io {
                path: "runtime-owner helper stdin".to_string(),
                detail: error.to_string(),
            })?;
        self.line()
    }

    fn send_command_async(&mut self, command: &str) -> Result<(), RuntimeError> {
        self.stdin
            .write_all(format!("{command}\n").as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|error| RuntimeError::Io {
                path: "runtime-owner helper stdin".to_string(),
                detail: error.to_string(),
            })
    }

    fn quit(&mut self) {
        let _ = self.stdin.write_all(b"quit\n");
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn drain_to_initial_breakpoint(
    session: &mut WindowsDebugSession,
) -> Result<(u32, nioh3_runtime::mutation::win_session::DebugEvent), RuntimeError> {
    for _ in 0..64 {
        let Some(event) = session.wait(1_000)? else {
            continue;
        };
        if event.is_create_process() || event.is_create_thread() {
            if let Some(handle) = event.thread_handle {
                session.adopt_thread(event.tid, handle)?;
            }
            session.resume(&event, true)?;
            continue;
        }
        if event.exception_code == Some(EXCEPTION_BREAKPOINT) {
            return Ok((event.tid, event));
        }
        session.resume(&event, false)?;
    }
    Err(RuntimeError::SessionNotOpen)
}

#[test]
fn controlled_helper_accepts_runtime_owner_lifecycle() -> Result<(), RuntimeError> {
    let _test_guard = lock_live_owner_test();
    let mut helper = Helper::spawn()?;
    let handles_before_attach = process_handle_count();
    let image = std::path::Path::new(env!("CARGO_BIN_EXE_runtime_mutation_helper"))
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut session = WindowsDebugSession::open(helper.pid, &image)?;
    session.attach()?;

    let (main_tid, initial_breakpoint) = drain_to_initial_breakpoint(&mut session)?;
    assert_ne!(session.context(main_tid)?.rip, 0);
    session.resume(&initial_breakpoint, true)?;
    assert!(
        session.context(main_tid).is_err(),
        "a running thread has no stopped-event context authority"
    );

    let mut remote = WindowsRemoteSession::open(helper.pid)?;
    let mut event_handles = BTreeSet::new();
    let mut reused_handle = None;
    let mut retired = 0u32;
    for _ in 0..64 {
        let remote_handle = remote.create_remote_thread(helper.page)?;
        let mut created_tid = None;
        for _ in 0..64 {
            let Some(event) = session.wait(1_000)? else {
                continue;
            };
            if event.is_create_thread() || event.is_create_process() {
                if let Some(handle) = event.thread_handle {
                    if !event_handles.insert(handle) {
                        reused_handle = Some(handle);
                    }
                    session.adopt_thread(event.tid, handle)?;
                    assert!(
                        session.adopt_thread(event.tid, handle).is_err(),
                        "a live duplicate adoption of tid {} must be rejected",
                        event.tid
                    );
                    // The binding's identity probe must work on a real
                    // debug-event handle, or a stale record could never be
                    // reclaimed on the live path.
                    let observed_tid = unsafe {
                        windows_sys::Win32::System::Threading::GetThreadId(
                            handle as *mut std::ffi::c_void,
                        )
                    };
                    assert_eq!(
                        observed_tid, event.tid,
                        "GetThreadId must name the create event's own thread"
                    );
                    created_tid = Some(event.tid);
                }
                session.resume(&event, true)?;
                continue;
            }
            if event.is_exit_thread() && created_tid == Some(event.tid) {
                let tid = event.tid;
                session.resume(&event, true)?;
                assert!(
                    session.context(tid).is_err(),
                    "continued EXIT_THREAD retires the matching instance"
                );
                retired += 1;
                break;
            }
            if event.is_exception() {
                session.resume(&event, false)?;
            } else {
                session.resume(&event, true)?;
            }
        }
        assert_eq!(remote.wait_thread(remote_handle, 1_000)?, WAIT_OBJECT_0);
        remote.close_thread(remote_handle);
        if reused_handle.is_some() {
            break;
        }
    }
    assert!(retired >= 2, "at least two thread instances were retired");
    assert!(
        reused_handle.is_some(),
        "the bounded helper run must observe numeric debug-event handle reuse"
    );

    session.debug_break()?;
    let mut barrier = None;
    for _ in 0..64 {
        let Some(event) = session.wait(1_000)? else {
            continue;
        };
        if event.is_create_thread() || event.is_create_process() {
            if let Some(handle) = event.thread_handle {
                session.adopt_thread(event.tid, handle)?;
            }
            session.resume(&event, true)?;
            continue;
        }
        if event.is_exit_thread() {
            session.resume(&event, true)?;
            continue;
        }
        if event.exception_code == Some(EXCEPTION_BREAKPOINT) {
            assert_ne!(session.context(event.tid)?.rip, 0);
            barrier = Some(event);
            break;
        }
        session.resume(&event, event.exception_code.is_none())?;
    }
    let barrier = barrier.ok_or(RuntimeError::SessionNotOpen)?;
    session.restore_threads()?;
    session.resume(&barrier, true)?;
    assert!(session.context(barrier.tid).is_err());
    session.detach()?;
    drop(remote);
    drop(session);
    let warm_handles = process_handle_count();
    assert!(
        warm_handles <= handles_before_attach + 1,
        "first attach left excess handles: before={handles_before_attach}, after={warm_handles}"
    );
    // Windows can initialize a debugger handle on the calling thread's first
    // attach. Subsequent attach/detach cycles must leave no accumulated handles.
    for _ in 0..3 {
        let mut session = WindowsDebugSession::open(helper.pid, &image)?;
        session.attach()?;
        let (_, barrier) = drain_to_initial_breakpoint(&mut session)?;
        session.restore_threads()?;
        session.resume(&barrier, true)?;
        session.detach()?;
        drop(session);
        assert!(
            process_handle_count() <= warm_handles,
            "repeated attach leaked handles"
        );
    }

    assert!(
        helper.command("bytes")?.starts_with("bytes\t"),
        "handled breakpoint, cleanup and detach leave the target alive"
    );
    helper.quit();
    Ok(())
}

/// Real-Windows reproduction and clearing proof for Mechanism 1
/// (`KiInitializeUserApc -> NtContinue` hardware-breakpoint resurrection):
///
/// 1. Spawn a real alertable-wait thread (`SleepEx(..., TRUE)`) in the helper.
/// 2. Attach `WindowsDebugSession` and arm all threads (`DR7 = 0x405`).
/// 3. Queue a user-mode APC (`QueueUserAPC`) while armed so the Windows kernel
///    snapshots `DR0/DR1/DR7 = 0x405` onto the thread's user stack.
/// 4. Break while the thread is inside the APC callback (before `NtContinue`)
///    and run `restore_threads()`, verifying immediate readback `DR7 & 0xFF == 0`.
/// 5. Release the APC callback so `KiUserApcDispatcher -> NtContinue` executes
///    and resurrects `DR7 = 0x405`, then run `verify_post_resume_debug_registers`:
///    proves real Windows resurrection occurred AND that post-resume verification
///    detects, clears, and confirms `DR7 == 0` across a clean barrier before detach.
#[test]
fn apc_ntcontinue_dr7_resurrection_is_detected_and_cleared_before_detach(
) -> Result<(), RuntimeError> {
    use nioh3_runtime::mutation::native_executor::verify_post_resume_for_helper;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::{GetThreadContext, CONTEXT};
    use windows_sys::Win32::System::Threading::{OpenThread, THREAD_GET_CONTEXT};

    const CONTEXT_DEBUG_REGISTERS: u32 = 0x0010_0010;
    #[repr(align(64))]
    struct Aligned([u8; 1280]);

    let _test_guard = lock_live_owner_test();
    let mut helper = Helper::spawn()?;
    let reply = helper.command("apc-waiter")?;
    let fields: Vec<&str> = reply.trim().split('\t').collect();
    assert_eq!(
        fields.first().copied(),
        Some("apc-waiter"),
        "helper must start apc-waiter: {reply}"
    );
    let duplicate_reply = helper.command("apc-waiter")?;
    assert!(
        duplicate_reply.trim().starts_with("error\t"),
        "duplicate apc-waiter command must be rejected to prevent dropping live ApcShared: {duplicate_reply}"
    );
    let apc_tid: u32 = fields
        .get(1)
        .and_then(|v| v.parse().ok())
        .ok_or(RuntimeError::SessionNotOpen)?;
    let entered_addr = fields
        .get(2)
        .and_then(|v| u64::from_str_radix(v, 16).ok())
        .ok_or(RuntimeError::SessionNotOpen)?;
    let release_addr = fields
        .get(3)
        .and_then(|v| u64::from_str_radix(v, 16).ok())
        .ok_or(RuntimeError::SessionNotOpen)?;
    let done_addr = fields
        .get(4)
        .and_then(|v| u64::from_str_radix(v, 16).ok())
        .ok_or(RuntimeError::SessionNotOpen)?;
    let exit_addr = fields
        .get(5)
        .and_then(|v| u64::from_str_radix(v, 16).ok())
        .ok_or(RuntimeError::SessionNotOpen)?;

    // Let the waiter thread settle into SleepEx(..., TRUE) before attaching.
    std::thread::sleep(std::time::Duration::from_millis(20));

    let image = std::path::Path::new(env!("CARGO_BIN_EXE_runtime_mutation_helper"))
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut session = WindowsDebugSession::open(helper.pid, &image)?;
    session.attach()?;

    let mut adopted_tids = Vec::new();
    let mut initial_bp = None;
    for _ in 0..128 {
        let Some(event) = session.wait(1_000)? else {
            continue;
        };
        if event.is_create_process() || event.is_create_thread() {
            if let Some(handle) = event.thread_handle {
                session.adopt_thread(event.tid, handle)?;
                adopted_tids.push(event.tid);
            }
            session.resume(&event, true)?;
            continue;
        }
        if event.exception_code == Some(EXCEPTION_BREAKPOINT) {
            initial_bp = Some(event);
            break;
        }
        session.resume(&event, !event.is_exception())?;
    }
    let initial_bp = initial_bp.ok_or(RuntimeError::SessionNotOpen)?;
    assert!(
        adopted_tids.contains(&apc_tid),
        "apc waiter tid {apc_tid} must be adopted: {adopted_tids:?}"
    );

    // Arm all adopted threads (including apc_tid) while frozen at initial_bp.
    let entry = helper.page;
    let ack = helper.page + 7;
    for &tid in &adopted_tids {
        session.arm_thread(tid, entry, ack)?;
    }
    let armed_ctx = session.context(apc_tid)?;
    assert_eq!(armed_ctx.dr0, entry);
    assert_eq!(armed_ctx.dr1, ack);
    assert_eq!(armed_ctx.dr7 & 0xFF, 5);

    // Resume the helper and queue the user-mode APC while apc_tid is armed.
    session.resume(&initial_bp, true)?;
    helper.send_command_async("apc-queue")?;

    // Wait (while pumping any stray debug events) until apc_waiter_callback sets ENTERED=1.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut entered = false;
    while std::time::Instant::now() < deadline {
        if let Some(event) = session.wait(5)? {
            if event.is_create_thread() || event.is_create_process() {
                if let Some(handle) = event.thread_handle {
                    session.adopt_thread(event.tid, handle)?;
                }
            }
            session.resume(&event, !event.is_exception())?;
        }
        let raw = session.read(entered_addr, 4)?;
        let val = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
        if val == 1 {
            entered = true;
            break;
        }
    }
    assert!(
        entered,
        "apc_waiter_callback must enter while apc_tid is armed"
    );

    // Break the process while apc_tid is inside apc_waiter_callback (before NtContinue).
    session.debug_break()?;
    let mut barrier1 = None;
    for _ in 0..128 {
        let Some(event) = session.wait(1_000)? else {
            continue;
        };
        if event.is_create_thread() || event.is_create_process() {
            if let Some(handle) = event.thread_handle {
                session.adopt_thread(event.tid, handle)?;
            }
            session.resume(&event, true)?;
            continue;
        }
        if event.exception_code == Some(EXCEPTION_BREAKPOINT) {
            barrier1 = Some(event);
            break;
        }
        session.resume(&event, !event.is_exception())?;
    }
    let barrier1 = barrier1.ok_or(RuntimeError::SessionNotOpen)?;

    // Barrier #1 restore clears KTRAP_FRAME to DR7 == 0 (immediate readback confirms 0),
    // leaving UserStackContext snapshotted by KiInitializeUserApc untouched!
    session.restore_threads()?;
    let after_barrier1 = session.context(apc_tid)?;
    assert_eq!(after_barrier1.dr0, 0);
    assert_eq!(after_barrier1.dr1, 0);
    assert_eq!(after_barrier1.dr7 & 0xFF, 0);

    // Allow apc_waiter_callback to return into KiUserApcDispatcher -> NtContinue
    // as soon as verify_post_resume_debug_registers resumes Barrier #1.
    session.write(release_addr, &1u32.to_le_bytes())?;

    let (final_barrier, passes, resurrected) =
        verify_post_resume_for_helper(&mut session, barrier1)?;

    // Confirm NtContinue actually executed and returned SleepEx with WAIT_IO_COMPLETION.
    let done_raw = session.read(done_addr, 4)?;
    let done_val = u32::from_le_bytes([done_raw[0], done_raw[1], done_raw[2], done_raw[3]]);
    assert_eq!(
        done_val, 1,
        "SleepEx must have completed APC delivery via NtContinue"
    );
    assert!(
        passes >= 2,
        "expected >= 2 verification passes (repair + clean confirm), got {passes}"
    );
    assert!(
        resurrected
            .iter()
            .any(|hit| hit.tid == apc_tid && hit.dr0 == entry && hit.dr1 == ack && (hit.dr7 & 0xFF) == 5),
        "real Windows NtContinue must resurrect DR7=0x405 on apc_tid {apc_tid} and be caught by verify_post_resume_debug_registers: {resurrected:?}"
    );

    let after_verify = session.context(apc_tid)?;
    assert_eq!(after_verify.dr0, 0);
    assert_eq!(after_verify.dr1, 0);
    assert_eq!(after_verify.dr7 & 0xFF, 0);

    session.resume(&final_barrier, true)?;
    session.detach()?;

    // Independent post-detach Win32 GetThreadContext(CONTEXT_DEBUG_REGISTERS) check on apc_tid.
    let thread_handle = unsafe { OpenThread(THREAD_GET_CONTEXT, 0, apc_tid) };
    assert!(
        !thread_handle.is_null(),
        "OpenThread on live apc_tid must succeed"
    );
    let mut storage = Box::new(Aligned([0u8; 1280]));
    let raw = storage.0.as_mut_ptr() as *mut CONTEXT;
    unsafe { (*raw).ContextFlags = CONTEXT_DEBUG_REGISTERS };
    let ok = unsafe { GetThreadContext(thread_handle, raw) };
    let post_detach_ctx = unsafe { *raw };
    unsafe { CloseHandle(thread_handle) };
    assert_ne!(ok, 0, "post-detach GetThreadContext must succeed");
    assert_eq!(post_detach_ctx.Dr0, 0, "post-detach Dr0 must be 0");
    assert_eq!(post_detach_ctx.Dr1, 0, "post-detach Dr1 must be 0");
    assert_eq!(
        post_detach_ctx.Dr7 & 0xFF,
        0,
        "post-detach Dr7 enable bits must be 0"
    );

    // Signal waiter exit and cleanly quit helper.
    let _ = session.write(exit_addr, &1u32.to_le_bytes());
    drop(session);
    // Drain the queued line from "apc-queue" before quitting.
    let _ = helper.line();
    helper.quit();
    Ok(())
}
