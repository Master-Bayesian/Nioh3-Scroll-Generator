//! The protected read loop, ported from `protected_worker.main`.
//!
//! Framing is reused from the read-only worker crate (`nioh3_worker::transport`)
//! rather than reimplemented, so the protected process speaks the identical
//! four-byte little-endian length-prefixed UTF-8 JSON protocol.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::Duration;

use nioh3_worker::transport::{read_frame, write_frame};

use crate::app::{FinalizePlan, FinalizeStep, Role, RoleApplication};
use crate::contract::Contract;
use crate::error::HostError;
use crate::jobs::ProtectedJobs;

#[derive(Clone)]
struct ControlPlane {
    runtime_status: Arc<Mutex<Value>>,
}

impl ControlPlane {
    fn new() -> Self {
        Self {
            runtime_status: Arc::new(Mutex::new(Self::unavailable_status())),
        }
    }

    /// The degraded terminal state the bounded schedule publishes while the
    /// process stays retained: the runtime is gone, and the ownership reason is
    /// the explicit, observable record the operator otherwise has no way to
    /// read from a host whose read loop has already left.
    fn finalization_degraded_status(attempts: u32, reason: &str) -> Value {
        json!({
            "override_state": "unknown",
            "hit_count": 0,
            "pending_remote_calls": 1,
            "safe_to_shutdown": false,
            "finalization": {
                "state": "retained",
                "remaining_runtime_ownership": true,
                "attempts": attempts,
                "reason": reason,
            },
            "error": reason,
        })
    }

    fn unavailable_status() -> Value {
        json!({
            "override_state": "unknown",
            "hit_count": 0,
            "pending_remote_calls": 1,
            "safe_to_shutdown": false,
            "error": "Runtime ownership status is unavailable",
        })
    }

    fn publish(&self, status: Value) {
        match self.runtime_status.lock() {
            Ok(mut guard) => *guard = status,
            Err(poisoned) => *poisoned.into_inner() = status,
        }
    }

    fn mark_job_running(&self, title: bool) {
        let mut guard = match self.runtime_status.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(object) = guard.as_object_mut() {
            if title {
                let n = object
                    .get("pending_remote_calls")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                object.insert("pending_remote_calls".into(), json!(n + 1));
            }
            object.insert("safe_to_shutdown".to_string(), Value::Bool(false));
            object.insert(
                "error".to_string(),
                Value::String(
                    "Protected operation is running; ownership status is cached".to_string(),
                ),
            );
        } else {
            *guard = Self::unavailable_status();
        }
    }

    fn snapshot(&self) -> Value {
        match self.runtime_status.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

/// Serve the protected contract on one framed stdio pair until EOF or an agreed
/// shutdown.
///
/// Frame faults and contained application panics are returned only after the
/// closing sequence has cancelled/joined the job and proven final ownership
/// released. They are fatal rather than being answered on a compromised pipe.
pub fn serve<R: Read, W: Write>(
    application: Box<dyn RoleApplication>,
    contract: &Contract,
    source: &mut R,
    sink: &mut W,
) -> Result<(), String> {
    serve_with_plan(application, contract, source, sink, FinalizePlan::DEFAULT)
}

/// [`serve`] with an explicit bounded finalization schedule.
///
/// The schedule is the only seam between the process and its release policy, so
/// a test can drive an unresolvable owner into the degraded terminal state
/// without waiting out the shipped bound.
pub fn serve_with_plan<R: Read, W: Write>(
    application: Box<dyn RoleApplication>,
    contract: &Contract,
    source: &mut R,
    sink: &mut W,
    plan: FinalizePlan,
) -> Result<(), String> {
    serve_with_plan_and_degraded_poll(
        application,
        contract,
        source,
        sink,
        plan,
        crate::app::FINALIZE_DEGRADED_POLL,
    )
}

/// [`serve_with_plan`] with an explicit degraded-retained poll cadence.
///
/// The degraded cadence is the retained host's watch interval, so a test can
/// observe the retained state without waiting out the shipped one-second poll.
pub fn serve_with_plan_and_degraded_poll<R: Read, W: Write>(
    application: Box<dyn RoleApplication>,
    contract: &Contract,
    source: &mut R,
    sink: &mut W,
    plan: FinalizePlan,
    degraded_poll: Duration,
) -> Result<(), String> {
    let application = Arc::new(Mutex::new(application));
    let jobs = ProtectedJobs::new();
    let control = ControlPlane::new();
    let role = lock(&application).map(|guard| guard.role()).ok();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        serve_loop(&application, &jobs, &control, contract, source, sink)
    }));
    // Every exit, including a transport/application panic, enters the same
    // explicit closing sequence. No read/write `?` can bypass this block.
    jobs.begin_closing();
    jobs.request_cancel();
    jobs.join();
    let attempts =
        finalize_until_released(&application, plan, degraded_poll, |attempts, reason| {
            // The retained state is the degraded terminal record: the runtime is
            // gone and ownership is unresolved, so the host stays observable instead
            // of exiting. It is written once when the active phase ends.
            report_retained(role, attempts, reason);
            if let Some(role) = role {
                publish_retained_status(&control, role, attempts, reason);
            }
        });
    if let Some(role) = role {
        eprintln!(
            "protected {} host: finalization released ownership after {attempts} attempt(s)",
            role.label()
        );
    }

    match outcome {
        Ok(result) => result,
        Err(_) => Err("protected host panicked; ownership was finalized before exit".to_string()),
    }
}

fn serve_loop<R: Read, W: Write>(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    jobs: &ProtectedJobs,
    control: &ControlPlane,
    contract: &Contract,
    source: &mut R,
    sink: &mut W,
) -> Result<(), String> {
    let role = lock(application)?.role();
    if role == Role::Runtime {
        refresh_runtime_status(application, control);
    }
    let mut negotiated = false;

    loop {
        let payload = match read_frame(source) {
            Ok(Some(payload)) => payload,
            Ok(None) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        let (response, stop) = respond(
            application,
            jobs,
            control,
            contract,
            role,
            &mut negotiated,
            &payload,
        );
        if let Err(error) = write_frame(sink, &response) {
            return Err(error.to_string());
        }
        if stop {
            return Ok(());
        }
    }
}

/// One finalization cycle after the read loop has left.
///
/// The *active* phase is bounded by `plan.max_attempts`, and its job is to make
/// the reason observable: released wins immediately, an unrecoverable step ends
/// the phase at once, and an ordinary `Retained` ends it after the bound. A
/// bounded active phase is not permission to stop working, so once it ends the
/// host keeps polling at `degraded_poll` and keeps the retained state
/// published. Only a release proof returns; nothing here can approve an exit
/// while ownership is unresolved.
///
/// Returns the attempt count on which ownership was proven released.
fn finalize_until_released(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    plan: FinalizePlan,
    degraded_poll: Duration,
    publish_retained: impl Fn(u32, &str),
) -> u32 {
    let mut attempts: u32 = 0;
    let mut attempts_exhausted = false;
    loop {
        attempts += 1;
        let reason = match attempt_finalize(application) {
            FinishAttempt::Released => return attempts,
            FinishAttempt::Retained { reason } => reason,
            FinishAttempt::Terminal { reason } => {
                attempts_exhausted = true;
                reason
            }
        };
        if attempts_exhausted || attempts >= plan.max_attempts {
            // The active phase has ended without an exit proof. Report it once,
            // then keep the retained state published while polling slower.
            publish_retained(attempts, &reason);
            std::thread::sleep(degraded_poll);
            continue;
        }
        std::thread::sleep(plan.retry_interval);
    }
}

/// One panic-contained `finalize` call.
///
/// `Ok(Released)` is an exit proof; `Err(reason)` and `Ok(Terminal)` are not.
fn attempt_finalize(application: &Arc<Mutex<Box<dyn RoleApplication>>>) -> FinishAttempt {
    let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut guard = match application.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.finalize()
    }));
    match step {
        Ok(FinalizeStep::Released) => FinishAttempt::Released,
        Ok(FinalizeStep::Terminal { reason }) => FinishAttempt::Terminal { reason },
        Ok(FinalizeStep::Retained { reason }) => FinishAttempt::Retained { reason },
        Err(_) => FinishAttempt::Retained {
            reason: "protected finalization panicked; ownership is still unresolved".to_string(),
        },
    }
}

/// The internal, panic-flattened result of one `finalize` attempt.
enum FinishAttempt {
    Released,
    Retained { reason: String },
    Terminal { reason: String },
}

fn refresh_runtime_status(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    control: &ControlPlane,
) {
    let result = lock(application).and_then(|mut guard| {
        guard
            .direct("runtime.status", &Value::Null)
            .map_err(|error| error.message)
    });
    match result {
        Ok(status) => control.publish(status),
        Err(_) => control.publish(ControlPlane::unavailable_status()),
    }
}

fn try_refresh_runtime_status(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    control: &ControlPlane,
) {
    let result = match application.try_lock() {
        Ok(mut guard) => guard.direct("runtime.status", &Value::Null),
        Err(TryLockError::WouldBlock | TryLockError::Poisoned(_)) => return,
    };
    if let Ok(status) = result {
        control.publish(status);
    }
}

/// Report the retained outcome on the worker's only pre-exit channel.
///
/// The protected worker speaks framed JSON on stdout and diagnostics on stderr,
/// and the read loop has already left, so a line on stderr is the one thing an
/// operator or broker sees for a process that is still held open by an
/// unresolved owner.
fn report_retained(role: Option<Role>, attempts: u32, _reason: &str) {
    // Keep the detailed reason in the authoritative control plane only.
    let owner = role.map_or("unknown", |role| role.label());
    eprintln!("[protected-failure] protected {owner} host: bounded finalization ended after {attempts} attempt(s) with ownership unresolved");
}

/// Publish the retained outcome into the cached control plane.
///
/// The cache normally answers `runtime.status`; once the read loop has left it
/// is the host's own durable record of why the process is still alive.
fn publish_retained_status(control: &ControlPlane, role: Role, attempts: u32, reason: &str) {
    if role != Role::Runtime {
        return;
    }
    control.publish(ControlPlane::finalization_degraded_status(attempts, reason));
}

fn lock(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
) -> Result<std::sync::MutexGuard<'_, Box<dyn RoleApplication>>, String> {
    application
        .lock()
        .map_err(|_| "protected application lock poisoned".to_string())
}

fn respond(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    jobs: &ProtectedJobs,
    control: &ControlPlane,
    contract: &Contract,
    role: Role,
    negotiated: &mut bool,
    payload: &Value,
) -> (Value, bool) {
    let request_id = payload.get("id").cloned().unwrap_or(Value::Null);
    match dispatch(
        application,
        jobs,
        control,
        contract,
        role,
        negotiated,
        payload,
    ) {
        Ok((result, stop)) => {
            let response = json!({
                "protocol": 1,
                "id": &request_id,
                "ok": true,
                "result": result,
            });
            if contract.response_valid(&response)
                && reply_matches_request(role, payload, &response["result"])
                && crate::contract::title_reply_matches(payload, &response["result"])
            {
                (response, stop)
            } else {
                // The shipped worker raises here, which the outer handler turns
                // into an error frame with the default code.
                (
                    error_frame(&request_id, &HostError::invalid_result()),
                    false,
                )
            }
        }
        Err(error) => (error_frame(&request_id, &error), false),
    }
}

// Bind only IDs supplied by the request. Preparation methods that mint
// fresh receipts (including a live-add replacement) have no prior owner ID.
struct ReceiptBinding {
    path: &'static str,
    id: String,
}

impl ReceiptBinding {
    fn for_request(method: &str, params: &Value) -> Option<Self> {
        let (key, path) = match method {
            "save.commit" | "save.operation" => ("plan_id", "/operation_id"),
            "runtime.live_batch_execute"
            | "runtime.live_batch_status"
            | "runtime.live_batch_cancel" => ("batch_id", "/live_batch/batch_id"),
            "runtime.live_add_execute"
            | "runtime.live_add_status"
            | "runtime.live_add_recover"
            | "runtime.live_add_cancel" => ("operation_id", "/live_add/operation_id"),
            "runtime.count_execute" | "runtime.count_status" | "runtime.count_recover" => {
                ("operation_id", "/count_edit/operation_id")
            }
            "runtime.equipment_add_prepare"
            | "runtime.equipment_add_execute"
            | "runtime.equipment_add_status"
            | "runtime.equipment_add_recover"
            | "runtime.equipment_add_cancel" => ("operation_id", "/equipment_add/operation_id"),
            "runtime.apply_equipment_batch" | "runtime.equipment_batch_status" => {
                ("operation_id", "/equipment_batch/operation_id")
            }
            "runtime.player_edit" | "runtime.player_recover" | "runtime.player_status" => {
                ("operation_id", "/player_edit/operation_id")
            }
            "runtime.prestige_edit" | "runtime.prestige_recover" | "runtime.prestige_status" => {
                ("operation_id", "/prestige_edit/operation_id")
            }
            "runtime.shura_jade_edit"
            | "runtime.shura_jade_recover"
            | "runtime.shura_jade_status" => ("operation_id", "/shura_jade_edit/operation_id"),
            "runtime.title_progress_edit"
            | "runtime.title_progress_recover"
            | "runtime.title_progress_status" => {
                ("operation_id", "/title_progress_edit/operation_id")
            }
            _ => return None,
        };
        let id = if method == "save.operation" {
            params.get(key).or_else(|| params.get("operation_id"))?
        } else {
            params.get(key)?
        };
        Some(Self {
            path,
            id: id.as_str()?.to_owned(),
        })
    }

    fn matches(&self, result: &Value) -> bool {
        result.pointer(self.path).and_then(Value::as_str) == Some(self.id.as_str())
            && (self.path != "/equipment_add/operation_id"
                || result
                    .pointer("/equipment_add/comparison/operation_id")
                    .is_none_or(|id| id == self.id.as_str()))
    }
}

// The schema closes the payload. Only an unscoped discovery can report
// no pending operation, or discover a pending edit under a new UUID.
fn valid_player_status(params: &Value, receipt: &Value) -> bool {
    if let Some(id) = params.get("operation_id") {
        return id.is_string()
            && id == &receipt["operation_id"]
            && (receipt["field"].is_string()
                || matches!(receipt["state"].as_str(), Some("uncertain" | "not_applied")));
    }
    match receipt["state"].as_str() {
        Some("rejected") => receipt["operation_id"].is_null() && receipt["field"].is_null(),
        Some("uncertain") => receipt["operation_id"].is_string() && receipt["field"].is_string(),
        Some(_) | None => false,
    }
}

fn reply_matches_request(role: Role, request: &Value, result: &Value) -> bool {
    let params = &request["params"];
    let method = request["method"].as_str().unwrap_or_default();
    let job = if method == "job.current" {
        if result["job"].is_null() {
            return result.get("job").is_some();
        }
        &result["job"]
    } else {
        result
    };
    if let Some(id) = job.get("job_id") {
        let kind = job["kind"].as_str().unwrap_or_default();
        return kind.starts_with(role.prefix())
            && match method {
                "job.snapshot" | "job.cancel" => id == &request["params"]["job_id"],
                "job.current" => true,
                _ => {
                    kind == method
                        && (job["result"].is_null()
                            || ReceiptBinding::for_request(method, params)
                                .is_none_or(|binding| binding.matches(&job["result"])))
                }
            };
    }
    match method {
        "runtime.player_resources" => result["player_resources"].is_object(),
        "runtime.player_status" => valid_player_status(params, &result["player_edit"]),
        "runtime.prestige_status"
        | "runtime.shura_jade_status"
        | "runtime.title_progress_status" => ReceiptBinding::for_request(method, params)
            .is_none_or(|binding| binding.matches(result)),
        "runtime.player_edit"
        | "runtime.player_recover"
        | "job.current"
        | "job.snapshot"
        | "job.cancel" => false,
        _ => true,
    }
}

#[test]
fn save_receipts_are_bound_before_snapshot_and_current_publish_them() -> Result<(), String> {
    struct SaveFixture(Value);

    impl RoleApplication for SaveFixture {
        fn role(&self) -> Role {
            Role::Save
        }
        fn context_payload(&self) -> Value {
            Value::Null
        }
        fn direct(&mut self, _: &str, _: &Value) -> Result<Value, HostError> {
            Err(HostError::role_mismatch())
        }
        fn run(
            &mut self,
            _: &str,
            _: Value,
            _: &crate::jobs::JobContext,
        ) -> Result<Value, HostError> {
            Ok(self.0.clone())
        }
        fn shutdown(&mut self) -> Result<Value, HostError> {
            Ok(json!({"safe_to_shutdown":true}))
        }
    }

    let contract = Contract::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
    )?;
    let control = ControlPlane::new();
    for method in ["save.commit", "save.operation"] {
        for (id, expected) in [("a".repeat(32), "completed"), ("b".repeat(32), "failed")] {
            let receipt = json!({"operation_id":id,"commit_status":"committed",
                "save_id":"f".repeat(32),"warning":null,"details":{}});
            let application: Arc<Mutex<Box<dyn RoleApplication>>> =
                Arc::new(Mutex::new(Box::new(SaveFixture(receipt.clone()))));
            let jobs = ProtectedJobs::new();
            let mut negotiated = true;
            let mut request = json!({"protocol":1,"id":"submit","method":method,
                "params":{"plan_id":"a".repeat(32)}});
            let immediate = json!({"job_id":"c".repeat(32),"kind":method,"result":receipt});
            assert_eq!(
                reply_matches_request(Role::Save, &request, &immediate),
                expected == "completed"
            );
            let mut invoke = |payload: &Value| {
                respond(
                    &application,
                    &jobs,
                    &control,
                    &contract,
                    Role::Save,
                    &mut negotiated,
                    payload,
                )
                .0
            };
            let initial = invoke(&request);
            assert_eq!(initial["ok"], true);
            jobs.join();
            request["method"] = json!("job.snapshot");
            request["params"] = json!({"job_id":initial["result"]["job_id"]});
            let snapshot = invoke(&request);
            request["method"] = json!("job.current");
            request["params"] = json!({});
            let current = invoke(&request);
            assert_eq!(snapshot["result"]["state"], expected);
            assert_eq!(current["result"]["job"], snapshot["result"]);
            if expected == "completed" {
                assert_eq!(snapshot["result"]["result"], receipt);
            } else {
                assert!(snapshot["result"]["result"].is_null());
                assert_eq!(
                    snapshot["result"]["error"]["message"],
                    HostError::invalid_result().message
                );
            }
        }
    }
    Ok(())
}

#[test]
fn status_distinguishes_discovery_from_by_id_observation() {
    let discovery = json!({"method":"runtime.player_status","params":{}});
    let by_id = json!({"method":"runtime.player_status","params":{"operation_id":"a"}});
    for (id, state, field, discoverable, observable) in [
        (Value::Null, "rejected", Value::Null, true, false),
        (json!("a"), "uncertain", Value::Null, false, true),
        (json!("a"), "uncertain", json!("glory"), true, true),
        (json!("a"), "not_applied", Value::Null, false, true),
        (json!("a"), "rejected", json!("glory"), false, true),
        (json!("b"), "not_applied", Value::Null, false, false),
    ] {
        let result = json!({"player_edit":{"operation_id":id,"state":state,"field":field}});
        assert_eq!(
            reply_matches_request(Role::Runtime, &discovery, &result),
            discoverable
        );
        assert_eq!(
            reply_matches_request(Role::Runtime, &by_id, &result),
            observable
        );
    }
}

fn error_frame(request_id: &Value, error: &HostError) -> Value {
    json!({
        "protocol": 1,
        "id": request_id,
        "ok": false,
        "error": {"code": error.inline_code(), "message": error.message},
    })
}

fn dispatch(
    application: &Arc<Mutex<Box<dyn RoleApplication>>>,
    jobs: &ProtectedJobs,
    control: &ControlPlane,
    contract: &Contract,
    role: Role,
    negotiated: &mut bool,
    payload: &Value,
) -> Result<(Value, bool), HostError> {
    if !contract.request_valid(payload) {
        return Err(HostError::invalid_request());
    }
    let method = payload
        .get("method")
        .and_then(Value::as_str)
        .ok_or_else(HostError::invalid_request)?;
    let mut params = payload.get("params").cloned().unwrap_or(Value::Null);

    if method == "handshake" {
        *negotiated = true;
        let guard = lock(application).map_err(HostError::rejected)?;
        return Ok((
            json!({
                "role": role.label(),
                "protocol": 1,
                "contract_digest": contract.digest(),
                "context": guard.context_payload(),
                "kill_safe": false,
            }),
            false,
        ));
    }
    if !*negotiated {
        return Err(HostError::handshake_required());
    }

    // Local catalog import is a pure in-memory read. It is exposed through the
    // existing protected save host so the renderer gets the same framed,
    // schema-validated boundary, but it never touches SaveApplication state,
    // a save path, a game process, or the job/ownership machine.
    if method == "catalog.import_names" {
        if role != Role::Save {
            return Err(HostError::role_mismatch());
        }
        return Ok((crate::catalog::import_names(&params)?, false));
    }

    match method {
        "job.snapshot" => {
            let job_id = params
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?;
            Ok((jobs.snapshot(job_id)?, false))
        }
        "job.current" => Ok((jobs.current(), false)),
        "job.cancel" => {
            let job_id = params
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?;
            Ok((jobs.cancel(job_id)?, false))
        }
        "shutdown" => {
            if !jobs.idle() {
                return Ok((
                    json!({"safe_to_shutdown": false, "error": "Operation still running"}),
                    false,
                ));
            }
            let result = match role {
                Role::Runtime => lock(application).map_err(HostError::rejected)?.shutdown()?,
                Role::Save => json!({"safe_to_shutdown": true}),
            };
            let stop = result.get("safe_to_shutdown") == Some(&Value::Bool(true));
            Ok((result, stop))
        }
        _ => {
            if !method.starts_with(role.prefix()) {
                return Err(HostError::role_mismatch());
            }
            if method.contains("loadout")
                && !matches!(
                    (role, method),
                    (
                        Role::Save,
                        "save.loadout_index"
                            | "save.loadout_detail"
                            | "save.loadout_review"
                            | "save.prepare_loadout_items"
                            | "save.prepare_loadout_preset"
                            | "save.prepare_loadout_equip"
                    ) | (
                        Role::Runtime,
                        "runtime.loadout_index" | "runtime.loadout_detail"
                    )
                )
            {
                return Err(HostError::role_mismatch());
            }
            if method == "runtime.status" {
                if jobs.idle() {
                    try_refresh_runtime_status(application, control);
                }
                return Ok((control.snapshot(), false));
            }
            if method == "runtime.skill_capacity_markers" {
                // This bounded slot operation uses the protected runtime lock
                // once the job owner has released it.
                if !jobs.idle() {
                    return Err(HostError::rejected("SKILL_MARKER_RUNTIME_BUSY"));
                }
                let mut guard = lock(application).map_err(HostError::rejected)?;
                return Ok((guard.direct(method, &params)?, false));
            }
            // A read-only inventory page is answered inline like `runtime.status`:
            // it owns no native call and must not occupy the single-owner job
            // machine or block a running write.
            if matches!(
                method,
                "runtime.inventory_snapshot"
                    | "runtime.compatibility"
                    | "runtime.character_snapshot"
                    | "runtime.prestige_snapshot"
                    | "runtime.title_progress_snapshot"
                    | "runtime.title_progress_status"
                    | "runtime.prestige_status"
                    | "runtime.player_resources"
                    | "runtime.player_status"
                    | "runtime.shura_jade_snapshot"
                    | "runtime.shura_jade_status"
                    | "runtime.menu_selection"
                    | "runtime.reset_live_add_lock"
                    | "save.skill_capacity"
                    | "save.equipment_rules"
                    | "save.equipment_selection"
                    | "save.equipment_definitions"
                    | "save.effect_values"
                    | "save.equipment_seeds"
                    | "save.equipment_grace_seeds"
                    | "save.scroll_completion_predict"
                    | "runtime.equipment_rules"
                    | "runtime.equipment_selection"
                    | "runtime.equipment_definitions"
                    | "runtime.effect_values"
                    | "runtime.equipment_seeds"
                    | "runtime.equipment_grace_seeds"
                    | "runtime.scroll_completion_predict"
            ) {
                if role == Role::Save
                    && jobs.affix_running()
                    && matches!(
                        method,
                        "save.equipment_seeds"
                            | "save.equipment_grace_seeds"
                            | "save.scroll_completion_predict"
                    )
                {
                    return Err(HostError::coded("AFFIX_BUSY", "AFFIX_BUSY"));
                }
                let mut guard = if role == Role::Save {
                    application
                        .try_lock()
                        .map_err(|_| HostError::coded("AFFIX_BUSY", "AFFIX_BUSY"))?
                } else {
                    lock(application).map_err(HostError::rejected)?
                };
                return Ok((guard.direct(method, &params)?, false));
            }
            let operation = method
                .split_once('.')
                .map(|(_, suffix)| suffix.to_string())
                .unwrap_or_else(|| method.to_string());
            if let Some(object) = params.as_object_mut() {
                // The shipped host drops the UI acknowledgement before dispatch.
                object.remove("title_screen_confirmed");
            }
            let cancellable = matches!(
                method,
                "save.grace_search"
                    | "save.soul_core_search"
                    | "save.equipment_affix_search"
                    | "save.scroll_completion_plan"
                    | "save.loadout_detail"
                    | "runtime.scroll_completion_plan"
                    | "runtime.generate"
                    | "runtime.search"
                    | "runtime.capture_grace"
                    | "runtime.live_batch_execute"
                    | "runtime.title_progress_edit"
            );
            let shared = Arc::clone(application);
            let job_control = control.clone();
            if role == Role::Runtime {
                control.mark_job_running(jobs.idle() && method == "runtime.title_progress_edit");
            }
            // Validate before ProtectedJobs publishes the terminal result.
            // Snapshot, current and cancel requests carry no business ID.
            let receipt = ReceiptBinding::for_request(method, &params);
            let job = jobs.start(method, cancellable, move |context| {
                let mut guard = shared
                    .lock()
                    .map_err(|_| HostError::rejected("protected application lock poisoned"))?;
                if operation == "equipment_affix_search" {
                    let owned = guard.affix_job(params)?;
                    drop(guard);
                    return owned(context);
                }
                let outcome = guard.run(&operation, params, context);
                if role == Role::Runtime {
                    if let Ok(status) = guard.direct("runtime.status", &Value::Null) {
                        job_control.publish(status);
                    }
                }
                let result = outcome?;
                if receipt.is_some_and(|binding| !binding.matches(&result)) {
                    return Err(HostError::invalid_result());
                }
                Ok(result)
            });
            let job = match job {
                Ok(job) => job,
                Err(error) => {
                    if role == Role::Runtime {
                        try_refresh_runtime_status(application, control);
                    }
                    return Err(error);
                }
            };
            Ok((job, false))
        }
    }
}
