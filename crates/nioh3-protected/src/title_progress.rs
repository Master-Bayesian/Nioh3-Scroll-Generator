//! Durable one-shot intent. The outer state is shared with all player writers.
//! Only the public phase and projection leave the worker.
use crate::{player_receipts as receipts, HostError};
use nioh3_runtime::title_progress as tp;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
const NS: &str = "title-progress";
type Result<T> = std::result::Result<T, HostError>;
fn fail(code: &'static str) -> HostError {
    HostError::coded(code, "Title progress requires a fresh, verified review")
}
pub(crate) fn io() -> HostError {
    fail("TITLE_PROGRESS_RECEIPT_IO")
}
fn stale() -> HostError {
    fail("TITLE_PROGRESS_STALE")
}
fn hash(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}
fn decimal(v: &Value) -> Option<u64> {
    let s = v.as_str()?;
    let n = s.parse::<u64>().ok()?;
    (n > 0 && n.to_string() == s).then_some(n)
}
fn decimal_or_zero(v: &Value) -> Option<u64> {
    let s = v.as_str()?;
    let n = s.parse::<u64>().ok()?;
    (n.to_string() == s).then_some(n)
}
fn digest(p: &Value) -> String {
    let fields = [
        "operation_id",
        "process_id",
        "process_birth",
        "owner_binding",
        "snapshot_id",
        "prestige_snapshot_id",
        "kind",
        "key",
        "target",
        "review_id",
        "confirmed",
    ];
    let mut h = Sha256::new();
    h.update(b"runtime.title_progress_edit/v1");
    for k in fields {
        h.update(p[k].to_string());
        h.update([0]);
    }
    format!("{:x}", h.finalize())
}
// Revision 1 is the original existing-row receipt. Revision 2 is the
// not-admitted seal. Only revision 3 may carry a private insertion proof.
fn insertion(v: &Value) -> Result<Option<tp::InsertionObservation>> {
    match (v["revision"].as_u64(), v.get("insertion")) {
        (Some(1), None) => Ok(None),
        (Some(3), Some(raw)) if hash(&v["world_binding"]) => {
            tp::InsertionObservation::decode(raw, &v["plan"])
                .map(Some)
                .ok_or_else(io)
        }
        _ => Err(io()),
    }
}

fn request_digest(v: &Value, p: &Value) -> String {
    if v["revision"] != 3 {
        return digest(p);
    }
    // Binding both images and the descriptor here also prevents an accidental
    // downgrade to a zero-count legacy intent when re-sealing a record.
    let inputs = json!([
        "runtime.title_progress_edit/insertion/v3",
        digest(p),
        v["world_binding"],
        v["insertion"],
        v["before"],
        v["expected"]
    ]);
    format!("{:x}", Sha256::digest(inputs.to_string()))
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Phase {
    Prepared,
    Attempted,
    Uncertain,
    Verified,
    Rejected,
    Expired,
    Applied,
    NotApplied,
}
impl Phase {
    fn fields(self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::Prepared => ("uncertain", "prepared", None),
            Self::Attempted => ("uncertain", "attempted", None),
            Self::Uncertain => ("uncertain", "uncertain", None),
            Self::Verified => ("verified", "verified", Some("applied")),
            Self::Rejected => ("rejected", "rejected", Some("not_applied")),
            Self::Expired => ("expired", "expired", Some("unknown")),
            Self::Applied => ("verified", "recovered", Some("applied")),
            Self::NotApplied => ("not_applied", "recovered", Some("not_applied")),
        }
    }
    fn apply(self, v: &mut Value, error: Option<&str>) {
        let (outer, phase, outcome) = self.fields();
        v["state"] = json!(outer);
        v["phase"] = json!(phase);
        v["outcome"] = json!(outcome);
        v["error"] = json!(error);
    }
}
// Only the serialized recovery job can seal an unadmitted UUID. Like a
// prepared receipt, this record prevents any delayed edit from owning it.
fn seal(id: &str) -> Value {
    let mut record = json!({"namespace":NS,"revision":2,"operation_id":id,
        "request_digest":digest(&json!({"operation_id":id})),
        "state":"not_applied","phase":"not_admitted","outcome":"not_applied"});
    record["checksum"] = json!(checksum(&record));
    record
}
fn public(v: &Value) -> Value {
    if v["phase"] == "not_admitted" {
        return json!({"title_progress_edit":{"operation_id":v["operation_id"],"state":"not_admitted","outcome":"not_applied"}});
    }
    let mut result = json!({"state":v["phase"]});
    for key in [
        "operation_id",
        "process_id",
        "process_birth",
        "owner_binding",
        "snapshot_id",
        "prestige_snapshot_id",
        "plan",
        "outcome",
        "error",
    ] {
        result[key] = v[key].clone();
    }
    json!({"title_progress_edit":result})
}
fn request(v: &Value) -> Value {
    let mut p = json!({"confirmed":true});
    for key in [
        "operation_id",
        "process_id",
        "process_birth",
        "owner_binding",
        "snapshot_id",
        "prestige_snapshot_id",
    ] {
        p[key] = v[key].clone()
    }
    for key in ["kind", "key", "target", "review_id"] {
        p[key] = v["plan"][key].clone()
    }
    p
}
fn checksum(v: &Value) -> String {
    let mut copy = v.clone();
    copy["checksum"] = Value::Null;
    format!("{:x}", Sha256::digest(copy.to_string()))
}
fn valid_tid_instance_list(v: &Value) -> bool {
    v.as_array().is_some_and(|items| {
        items.len() <= 16
            && items.iter().all(|item| {
                item.as_str().is_some_and(|s| {
                    s.len() <= 32
                        && s.split_once(':').is_some_and(|(tid, inst)| {
                            !tid.is_empty()
                                && !inst.is_empty()
                                && tid.bytes().all(|b| b.is_ascii_digit())
                                && inst.bytes().all(|b| b.is_ascii_digit())
                                && tid.parse::<u32>().is_ok()
                                && inst.parse::<u64>().is_ok()
                        })
                })
            })
    })
}

fn valid_bounded_detail(v: &Value) -> bool {
    v.is_null() || v.as_str().is_some_and(|s| s.len() <= 256)
}

fn valid_dispatch_diagnostics(v: &Value) -> bool {
    let diag_keys = [
        "armed_count",
        "restored_count",
        "exited_count",
        "unresolved_tids",
        "verification_passes",
        "resurrected_tids",
        "failure_stage",
        "failure_detail",
        "cleanup_detail",
    ];
    v.as_object().is_some_and(|o| {
        o.len() == diag_keys.len()
            && diag_keys.iter().all(|k| o.contains_key(*k))
            && o["armed_count"].is_u64()
            && o["restored_count"].is_u64()
            && o["exited_count"].is_u64()
            && o["verification_passes"].is_u64()
            && valid_tid_instance_list(&o["unresolved_tids"])
            && valid_tid_instance_list(&o["resurrected_tids"])
            && (o["failure_stage"].is_null()
                || matches!(
                    o["failure_stage"].as_str(),
                    Some("open" | "same1" | "recheck" | "prepare" | "same2" | "pump" | "release")
                ))
            && valid_bounded_detail(&o["failure_detail"])
            && valid_bounded_detail(&o["cleanup_detail"])
    })
}

pub(crate) fn validate(path: &Path, v: &Value) -> Result<()> {
    let id = receipts::operation_id(v).map_err(|_| io())?;
    if v["phase"] == "not_admitted" {
        return if path.file_stem().and_then(|s| s.to_str()) == Some(id)
            && *v == seal(id)
            && crate::contract::valid_title_receipt(&public(v))
        {
            Ok(())
        } else {
            Err(io())
        };
    }
    let keys = [
        "namespace",
        "revision",
        "operation_id",
        "request_digest",
        "process_id",
        "process_birth",
        "owner_binding",
        "snapshot_id",
        "prestige_snapshot_id",
        "plan",
        "before",
        "expected",
        "state",
        "phase",
        "outcome",
        "error",
        "attempt",
        "released",
        "ack",
        "marker",
        "observed",
        "primary_error",
        "cleanup_error",
        "checksum",
    ];
    let ok = path.file_stem().and_then(|s| s.to_str()) == Some(id)
        && v["namespace"] == NS
        && insertion(v).is_ok()
        && v.as_object().is_some_and(|o| {
            let mut expected = keys.len() + usize::from(v["revision"] == 3);
            let cancel_ok = match o.get("cancel_requested") {
                Some(flag) => {
                    expected += 1;
                    flag.is_boolean()
                }
                None => true,
            };
            let diag_ok = match o.get("dispatch_diagnostics") {
                Some(diag) => {
                    expected += 1;
                    valid_dispatch_diagnostics(diag)
                }
                None => true,
            };
            let world_ok = match o.get("world_binding") {
                Some(binding) => {
                    expected += 1;
                    hash(binding)
                }
                None => true, // Legacy revision-1 receipts have no world witness.
            };
            let no_install_ok = match o.get("redirect_not_installed") {
                Some(flag) => {
                    expected += 1;
                    let diag = &v["dispatch_diagnostics"];
                    flag.as_bool() == Some(true)
                        && v["phase"] == "rejected"
                        && v["released"] == true
                        && !v["attempt"].is_null()
                        && v["ack"].is_null()
                        && v["marker"].is_null()
                        && diag["verification_passes"].as_u64().is_some_and(|n| n > 0)
                        && diag["unresolved_tids"]
                            .as_array()
                            .is_some_and(Vec::is_empty)
                        && diag["cleanup_detail"].is_null()
                        && v["primary_error"] == "TITLE_PROGRESS_REFUSED"
                        && v["cleanup_error"].is_null()
                        && v["error"] == "TITLE_PROGRESS_REFUSED"
                }
                None => true,
            };
            cancel_ok
                && diag_ok
                && world_ok
                && no_install_ok
                && o.len() == expected
                && keys.iter().all(|k| o.contains_key(*k))
        })
        && v["checksum"] == checksum(v)
        && v["request_digest"] == request_digest(v, &request(v))
        && [
            "owner_binding",
            "snapshot_id",
            "prestige_snapshot_id",
            "before",
            "expected",
        ]
        .iter()
        .all(|k| hash(&v[k]))
        && v["before"] != v["expected"]
        && hash(&v["plan"]["review_id"])
        && tp::valid_plan(&v["plan"])
        && v["process_id"]
            .as_u64()
            .is_some_and(|n| (1..=u32::MAX as u64).contains(&n))
        && decimal(&v["process_birth"]).is_some()
        && (v["observed"].is_null() || hash(&v["observed"]))
        && v["released"].is_boolean();
    if !ok {
        return Err(io());
    }
    let attempted = !v["attempt"].is_null();
    if attempted
        && (!v["attempt"].as_object().is_some_and(|o| o.len() == 5)
            || !["instance", "tid", "stack", "allocation", "nonce"]
                .iter()
                .all(|k| v["attempt"][k].as_u64().is_some_and(|n| n > 0)))
    {
        return Err(io());
    }
    if !v["primary_error"].is_null() && !v["primary_error"].is_string()
        || !v["cleanup_error"].is_null() && v["cleanup_error"] != "TITLE_PROGRESS_OWNER_PENDING"
    {
        return Err(io());
    }
    if !v["ack"].is_null() {
        let block: [u8; 32] = serde_json::from_value(v["marker"].clone()).map_err(|_| io())?;
        let mut cells = [0u32; 6];
        for (word, b) in cells.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*b)
        }
        let echo = u64::from_le_bytes(block[24..].try_into().map_err(|_| io())?);
        let delta = if v["plan"]["kind"] == 2 {
            decimal(&v["plan"]["target"])
                .and_then(|t| t.checked_sub(decimal_or_zero(&v["plan"]["current"])?))
                .ok_or_else(io)?
        } else {
            0
        };
        let ok = match cells {
            [1, 1, 0, 0, 0, 0] => v["ack"] == "blocked" || v["ack"] == "mixed",
            [1, 2, 0, 0, 0 | 1, 0] => v["ack"] == "stale" || v["ack"] == "mixed",
            [1, 3, n, 1, 1, 0] => {
                u64::from(n) == delta && (v["ack"] == "returned" || v["ack"] == "mixed")
            }
            [1, 4, n, 0, 1, 0] => u64::from(n) <= delta && v["ack"] == "mixed",
            _ => false,
        };
        if !ok || v["attempt"]["nonce"] != echo {
            return Err(io());
        }
    } else if !v["marker"].is_null() {
        return Err(io());
    }
    let released = v["released"] == true;
    let applied = attempted && released && v["ack"] == "returned" && v["observed"] == v["expected"];
    let unchanged = released
        && (!attempted
            || v["redirect_not_installed"] == true
            || matches!(v["ack"].as_str(), Some("blocked" | "stale"))
                && v["observed"] == v["before"]);
    let phase = [
        Phase::Prepared,
        Phase::Attempted,
        Phase::Uncertain,
        Phase::Verified,
        Phase::Rejected,
        Phase::Expired,
        Phase::Applied,
        Phase::NotApplied,
    ]
    .into_iter()
    .find(|p| {
        let (outer, name, outcome) = p.fields();
        v["state"] == outer && v["phase"] == name && v["outcome"] == json!(outcome)
    })
    .ok_or_else(io)?;
    let valid = match phase {
        Phase::Prepared => !attempted && !released,
        Phase::Attempted => attempted && !released && v["ack"].is_null() && v["observed"].is_null(),
        Phase::Verified | Phase::Applied => applied,
        Phase::Rejected => unchanged,
        Phase::NotApplied => unchanged && v["observed"] == v["before"],
        Phase::Expired => released,
        Phase::Uncertain => true,
    };
    let error = matches!(phase, Phase::Uncertain | Phase::Rejected);
    if !valid
        || error != v["error"].is_string()
        || (!error && !v["error"].is_null())
        || (!v["ack"].is_null()
            && (!attempted
                || !matches!(
                    v["ack"].as_str(),
                    Some("returned" | "mixed" | "blocked" | "stale")
                )))
        || !crate::contract::valid_title_receipt(&public(v))
    {
        return Err(io());
    }
    Ok(())
}
fn save(root: &Path, v: &mut Value) -> Result<()> {
    v["checksum"] = json!(checksum(v));
    receipts::store(root, NS, v).map_err(|_| io())
}
fn lookup(root: &Path, p: &Value) -> Result<Option<Value>> {
    let id = receipts::operation_id(p)?;
    let path = root.join(NS).join(format!("{id}.json"));
    if !path.try_exists().map_err(|_| io())? {
        return Ok(None);
    }
    let v = receipts::load(&path).map_err(|_| io())?;
    validate(&path, &v)?;
    Ok(Some(v))
}
pub fn status(root: &Path, p: &Value) -> Result<Value> {
    let v = if p.get("operation_id").is_some() {
        lookup(root, p)?
    } else {
        receipts::pending(root, NS).map_err(|_| io())?
    };
    Ok(v.as_ref().map_or_else(
        || json!({"title_progress_edit":{"operation_id":p["operation_id"],"state":"none"}}),
        public,
    ))
}
pub fn replay(root: &Path, p: &Value) -> Result<Option<Value>> {
    if let Some(v) = lookup(root, p)? {
        if v["phase"] == "not_admitted" || v["request_digest"] != request_digest(&v, p) {
            return Err(fail("TITLE_PROGRESS_ID_CONFLICT"));
        }
        return Ok(Some(public(&v)));
    }
    Ok(None)
}
#[cfg(any(windows, test))]
fn prepare(
    root: &Path,
    p: &Value,
    plan: &Value,
    before: &str,
    expected: &str,
    world_binding: &str,
    proof: Option<&tp::InsertionObservation>,
) -> Result<Value> {
    let mut v = json!({"revision":1,"namespace":NS,"request_digest":digest(p),"plan":plan,"before":before,"expected":expected,
        "attempt":null,"released":false,"ack":null,"marker":null,"observed":null,"primary_error":null,"cleanup_error":null});
    for k in [
        "process_id",
        "process_birth",
        "operation_id",
        "owner_binding",
        "snapshot_id",
        "prestige_snapshot_id",
    ] {
        v[k] = p[k].clone()
    }
    v["world_binding"] = json!(world_binding);
    if let Some(proof) = proof {
        v["revision"] = json!(3);
        v["insertion"] = proof.json();
        v["request_digest"] = json!(request_digest(&v, p));
        if insertion(&v)?.as_ref() != Some(proof) {
            return Err(stale());
        }
    }
    if !hash(&v["world_binding"]) || request(&v) != *p {
        return Err(stale());
    }
    Phase::Prepared.apply(&mut v, None);
    save(root, &mut v)?;
    Ok(v)
}
/// What the stopped dispatch already proved. Every thread was frozen, so this
/// stays true while the player keeps playing and unrelated counters move on.
/// A later read of the whole image must never overrule it.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StopProof {
    /// `returned` is stored only after the stopped read equalled `expected`.
    Applied,
    /// The nonce-bound marker ended at a guard ahead of the first game write.
    NotApplied,
}
#[cfg(any(windows, test))]
impl StopProof {
    fn of(v: &Value) -> Option<Self> {
        match v["ack"].as_str() {
            Some("returned") => Some(Self::Applied),
            Some("blocked" | "stale") => Some(Self::NotApplied),
            _ => None,
        }
    }
    /// The reviewed image this operation is settled against.
    fn image(self, v: &Value) -> Value {
        match self {
            Self::Applied => v["expected"].clone(),
            Self::NotApplied => v["before"].clone(),
        }
    }
}
#[cfg(any(windows, test))]
fn reconcile(
    root: &Path,
    p: &Value,
    gone: impl FnOnce(u32, u64) -> Result<bool>,
    observe: impl FnOnce(&Value) -> Result<String>,
) -> Result<Value> {
    let _lock = receipts::admission(root)?;
    let Some(mut v) = lookup(root, p)? else {
        // No edit job can race this lookup: recovery owns the runtime job
        // slot, retained ownership has retired, and admission spans the seal.
        let mut sealed = seal(receipts::operation_id(p)?);
        save(root, &mut sealed)?;
        return Ok(public(&sealed));
    };
    if v["state"] != "uncertain" {
        return Ok(public(&v));
    }
    let pid = u32::try_from(v["process_id"].as_u64().ok_or_else(io)?).map_err(|_| io())?;
    let birth = decimal(&v["process_birth"]).ok_or_else(io)?;
    if gone(pid, birth)? {
        v["released"] = json!(true);
        Phase::Expired.apply(&mut v, None);
    } else if v["released"] == true {
        // The attempt is durable before the redirect, so its absence after
        // release also proves that no game code ran for this operation.
        let proof =
            StopProof::of(&v).or_else(|| v["attempt"].is_null().then_some(StopProof::NotApplied));
        if let Some(proof) = proof {
            v["observed"] = proof.image(&v);
            match proof {
                StopProof::Applied => Phase::Applied,
                StopProof::NotApplied => Phase::NotApplied,
            }
            .apply(&mut v, None);
        } else {
            v["observed"] = json!(observe(&v)?);
            Phase::Uncertain.apply(&mut v, Some("TITLE_PROGRESS_READBACK_MISMATCH"))
        }
    } else {
        Phase::Uncertain.apply(&mut v, Some("TITLE_PROGRESS_OWNER_PENDING"))
    }
    save(root, &mut v)?;
    Ok(public(&v))
}

#[cfg(any(windows, test))]
fn matches_world(v: &Value, actual: Option<&str>) -> bool {
    match v.get("world_binding") {
        Some(binding) => actual.is_some_and(|id| binding == id),
        None => true, // Old receipts predate this comparison.
    }
}

// The reviewed world digest includes the module base and all four roots.
// A stopped marker proves disposition only. A later read must independently
// bind the world and the process instance before it can prove an image.
#[cfg(windows)]
fn bound_observation(
    v: &Value,
    actual: &Value,
    sites_verified: bool,
    world: Option<&str>,
    image: &str,
) -> Result<String> {
    if !sites_verified
        || !matches_world(v, world)
        || ["process_id", "process_birth", "owner_binding"]
            .iter()
            .any(|k| actual[k] != v[k])
    {
        return Err(stale());
    }
    Ok(image.to_owned())
}

#[cfg(windows)]
pub(crate) use live::*;
#[cfg(windows)]
mod live {
    use super::*;
    use crate::compatibility;
    use nioh3_runtime::mutation::{
        native_executor::{AdmissionLock, ReceiptStore},
        title_dispatch::{self as native, Completion},
    };
    use std::{path::PathBuf, sync::atomic::AtomicBool};

    pub fn fence(root: &Path) -> Result<AdmissionLock> {
        let lock = receipts::admission(root)?;
        receipts::assert_no_pending(root).map_err(|_| fail("TITLE_PROGRESS_RECOVERY_REQUIRED"))?;
        Ok(lock)
    }
    fn selection(p: &Value) -> Result<tp::Selection> {
        let decode = || {
            Some(tp::Selection {
                kind: u8::try_from(p["kind"].as_u64()?).ok()?,
                key: u32::try_from(p["key"].as_u64()?).ok()?,
                snapshot_id: p["snapshot_id"].as_str()?.into(),
                target: decimal(&p["target"])?,
            })
        };
        decode().ok_or_else(|| fail("TITLE_PROGRESS_REFUSED"))
    }
    fn inspect(id: Option<&str>, selected: Option<&tp::Selection>) -> Result<tp::Review> {
        inspect_bound(id, selected, None, None)
    }
    fn inspect_bound(
        id: Option<&str>,
        selected: Option<&tp::Selection>,
        receipt: Option<&Value>,
        approved: Option<&compatibility::ExecutableIdentity>,
    ) -> Result<tp::Review> {
        let identity = compatibility::running_identity()?;
        if approved.is_some_and(|expected| *expected != identity) {
            return Err(stale());
        }
        let capability = compatibility::title_writer(&identity)?;
        let build = identity
            .player_build()
            .filter(|build| build.is_pc3())
            .ok_or_else(|| fail("TITLE_PROGRESS_UNSUPPORTED"))?;
        let process = nioh3_runtime::ReadOnlyProcess::open(
            identity.pid,
            nioh3_runtime::GAME_MODULE_NAME,
            Some(identity.creation_filetime),
        )
        .map_err(|_| stale())?;
        if !process
            .image_path()
            .map_err(|_| stale())?
            .eq_ignore_ascii_case(&identity.path)
        {
            return Err(stale());
        }
        // The same validated read handle also queries mutable data protection,
        // including on the stopped owner's final review before dispatch.
        let review = if let Some(v) = receipt {
            match insertion(v)? {
                Some(proof) => tp::observe_insertion_for_build(
                    &process,
                    build,
                    &proof,
                    v["before"].as_str().ok_or_else(io)?,
                    v["expected"].as_str().ok_or_else(io)?,
                ),
                None => tp::inspect_for_build(
                    &process,
                    build,
                    None,
                    None,
                    tp::WriterCapability::OrdinaryExistingDefeatAndEvent,
                ),
            }
        } else {
            tp::inspect_for_build(&process, build, id, selected, capability)
        }
        .map_err(|e| {
            fail(match e {
                tp::ReviewError::Unavailable => "TITLE_PROGRESS_UNAVAILABLE",
                tp::ReviewError::ReadOnly => "TITLE_PROGRESS_READ_ONLY",
                tp::ReviewError::Stale => "TITLE_PROGRESS_STALE",
                tp::ReviewError::TargetLimit => "TITLE_PROGRESS_TARGET_LIMIT",
                tp::ReviewError::NotIncreasing => "TITLE_PROGRESS_NOT_INCREASING",
                tp::ReviewError::GateUnverified => "TITLE_PROGRESS_GATE_UNVERIFIED",
                tp::ReviewError::RewardInvalid => "TITLE_PROGRESS_REWARD_INVALID",
            })
        })?;
        if compatibility::running_identity()? != identity {
            return Err(stale());
        }
        Ok(review)
    }
    pub fn review(p: &Value) -> Result<Value> {
        if p["edit_version"] != 1 || !hash(&p["prestige_snapshot_id"]) {
            return Err(fail("TITLE_PROGRESS_REFUSED"));
        }
        let selected = p.get("review").map(selection).transpose()?;
        Ok(inspect(p["prestige_snapshot_id"].as_str(), selected.as_ref())?.response)
    }
    fn observe(v: &Value) -> Result<String> {
        let r = inspect_bound(None, None, Some(v), None)?;
        let actual = &r.response["title_progress_review"];
        bound_observation(v, actual, r.sites_verified, r.world_binding(), &r.before)
    }
    struct Hooks {
        approved: compatibility::ExecutableIdentity,
        root: PathBuf,
        record: Value,
        review: tp::Review,
        selection: tp::Selection,
    }
    impl native::Evidence for Hooks {
        fn recheck(&self) -> bool {
            inspect_bound(
                self.record["prestige_snapshot_id"].as_str(),
                Some(&self.selection),
                None,
                Some(&self.approved),
            )
            .is_ok_and(|r| {
                r == self.review
                    && insertion(&self.record).is_ok_and(|proof| proof.as_ref() == r.insertion())
            })
        }
        fn persist(&mut self, a: native::Attempt) -> bool {
            if !self.record["attempt"].is_null() {
                return false;
            }
            self.record["attempt"] = json!({"tid":a.tid,"instance":a.instance,"stack":a.stack,"allocation":a.allocation,"nonce":a.nonce});
            Phase::Attempted.apply(&mut self.record, None);
            save(&self.root, &mut self.record).is_ok()
        }
        fn observe(&mut self, c: Completion) -> bool {
            let Ok(actual) = observe(&self.record) else {
                return false;
            };
            match c {
                Completion::Returned => self.record["expected"] == actual,
                Completion::Blocked | Completion::Stale => self.record["before"] == actual,
                Completion::BlockedUnobserved
                | Completion::StaleUnobserved
                | Completion::Mixed
                | Completion::Unknown
                | Completion::IdleTimeout
                | Completion::Refused
                | Completion::NotInstalled
                | Completion::Cancelled => false,
            }
        }
    }
    fn truncate_detail(detail: &str) -> String {
        if detail.len() <= 256 {
            return detail.to_string();
        }
        let mut end = 256;
        while end > 0 && !detail.is_char_boundary(end) {
            end -= 1;
        }
        detail[..end].to_string()
    }
    fn dispatch_diagnostics_json(report: &native::Report) -> Value {
        let format_pairs = |pairs: &[(u32, u64)]| -> Vec<String> {
            pairs
                .iter()
                .take(16)
                .map(|(tid, instance)| format!("{tid}:{instance}"))
                .collect()
        };
        json!({
            "armed_count": report.thread_accounting.armed_tids.len() as u64,
            "restored_count": report.thread_accounting.restored_tids.len() as u64,
            "exited_count": report.thread_accounting.exited_tids.len() as u64,
            "unresolved_tids": format_pairs(&report.thread_accounting.unresolved_tids),
            "verification_passes": u64::from(report.diagnostics.verification_passes),
            "resurrected_tids": format_pairs(&report.diagnostics.resurrected_tids),
            "failure_stage": report.diagnostics.failure_stage,
            "failure_detail": report
                .diagnostics
                .failure_detail
                .as_deref()
                .map(truncate_detail),
            "cleanup_detail": report
                .diagnostics
                .cleanup_detail
                .as_deref()
                .map(truncate_detail),
        })
    }
    fn evidence(v: &mut Value, report: &native::Report) {
        let ownership_released = report.released && report.thread_accounting.is_complete();
        v["cancel_requested"] = json!(report.cancelled || v["cancel_requested"] == true);
        v["released"] = json!(ownership_released);
        v["marker"] = json!(report.marker);
        v["dispatch_diagnostics"] = dispatch_diagnostics_json(report);
        if report.acknowledged {
            v["ack"] = json!(match report.completion {
                Completion::Returned => "returned",
                // Keep the nonce-validated stop even when the stopped read
                // failed. The separate observed field remains empty until recovery.
                Completion::Blocked | Completion::BlockedUnobserved => "blocked",
                Completion::Stale | Completion::StaleUnobserved => "stale",
                Completion::Mixed
                | Completion::Unknown
                | Completion::IdleTimeout
                | Completion::Cancelled
                | Completion::Refused
                | Completion::NotInstalled => "mixed",
            })
        }
    }
    // Keep the durable intent and its UUID. Only the same stopped DR0 plus
    // completed restore, verification and detach can prove it never ran.
    fn reject_uninstalled(v: &mut Value, report: &native::Report) -> bool {
        if report.completion != Completion::NotInstalled
            || report.attempted
            || report.acknowledged
            || report.marker.is_some()
            || !report.released
            || !report.thread_accounting.is_complete()
            || report.diagnostics.verification_passes == 0
            || report.diagnostics.cleanup_detail.is_some()
            || v["attempt"].is_null()
            || !v["ack"].is_null()
        {
            return false;
        }
        v["redirect_not_installed"] = json!(true);
        v["cleanup_error"] = Value::Null;
        v["primary_error"] = json!("TITLE_PROGRESS_REFUSED");
        Phase::Rejected.apply(v, Some("TITLE_PROGRESS_REFUSED"));
        true
    }

    pub struct Retained {
        owner: native::Owner,
        id: String,
    }
    pub fn retire(root: &Path, retained: &mut Option<Retained>) -> bool {
        let Some(old) = retained.as_ref() else {
            return true;
        };
        let Some(report) = old.owner.released() else {
            return false;
        };
        let update = || -> Result<()> {
            let _lock = receipts::admission(root)?;
            let mut v = lookup(root, &json!({"operation_id":old.id}))?.ok_or_else(io)?;
            if v["state"] == "uncertain" {
                evidence(&mut v, &report);
                if !reject_uninstalled(&mut v, &report) {
                    Phase::Uncertain.apply(&mut v, Some("TITLE_PROGRESS_DISPATCH_UNCERTAIN"));
                }
                save(root, &mut v)?
            }
            Ok(())
        };
        // The durable fence survives I/O failure independently of physical release.
        if update().is_ok() {
            *retained = None;
        }
        true
    }
    pub(super) fn settle_report(
        v: &mut Value,
        report: &native::Report,
        observe_fn: impl FnOnce(&Value) -> Result<String>,
    ) {
        let c = report.completion;
        let code = match c {
            Completion::Returned | Completion::Mixed => "TITLE_PROGRESS_READBACK_MISMATCH",
            Completion::Blocked | Completion::BlockedUnobserved => "TITLE_PROGRESS_MODE_BLOCKED",
            Completion::Stale | Completion::StaleUnobserved => "TITLE_PROGRESS_STALE",
            Completion::Cancelled => "TITLE_PROGRESS_CANCELLED",
            Completion::IdleTimeout => "TITLE_PROGRESS_IDLE_TIMEOUT",
            Completion::Unknown => "TITLE_PROGRESS_DISPATCH_UNCERTAIN",
            Completion::Refused | Completion::NotInstalled => "TITLE_PROGRESS_REFUSED",
        };
        evidence(v, report);
        if reject_uninstalled(v, report) {
            return;
        }
        if report.cancelled && report.attempted {
            v["primary_error"] = json!("TITLE_PROGRESS_CANCELLED")
        } else if c != Completion::Returned {
            v["primary_error"] = json!(code)
        }
        let ownership_released = report.released && report.thread_accounting.is_complete();
        if !ownership_released {
            v["cleanup_error"] = json!("TITLE_PROGRESS_OWNER_PENDING");
            Phase::Uncertain.apply(v, Some("TITLE_PROGRESS_OWNER_PENDING"));
        } else {
            let proof = StopProof::of(v);
            v["observed"] = match proof {
                Some(proof) => proof.image(v),
                None => json!(observe_fn(v).ok()),
            };
            if report.cancelled && report.attempted {
                Phase::Uncertain.apply(v, Some("TITLE_PROGRESS_CANCELLED"))
            } else {
                match proof {
                    Some(StopProof::Applied) => Phase::Verified.apply(v, None),
                    Some(StopProof::NotApplied) => Phase::Rejected.apply(v, Some(code)),
                    None if !report.attempted && v["attempt"].is_null() => {
                        Phase::Rejected.apply(v, Some(code))
                    }
                    None => Phase::Uncertain.apply(v, Some(code)),
                }
            }
        }
    }
    // The caller holds both admission locks. Only a typed pre-worker failure
    // can take this path. A missing post-spawn reply carries a retained owner.
    pub(super) fn finish_dispatch(
        root: &Path,
        p: &Value,
        retained: &mut Option<Retained>,
        result: std::result::Result<(native::Report, Option<native::Owner>), native::NotStarted>,
    ) -> Result<Value> {
        let id = receipts::operation_id(p)?;
        let (report, owner) = match result {
            Ok(started) => started,
            Err(native::NotStarted::InvalidReview | native::NotStarted::SpawnFailed) => {
                let mut v = lookup(root, p)?.ok_or_else(io)?;
                if v["request_digest"] != request_digest(&v, p)
                    || v["phase"] != "prepared"
                    || !v["attempt"].is_null()
                    || retained.is_some()
                {
                    return Err(io());
                }
                v["released"] = json!(true);
                v["primary_error"] = json!("TITLE_PROGRESS_REFUSED");
                Phase::Rejected.apply(&mut v, Some("TITLE_PROGRESS_REFUSED"));
                save(root, &mut v)?;
                return Ok(public(&v));
            }
        };
        *retained = owner.map(|owner| Retained {
            owner,
            id: id.into(),
        });
        let mut v = lookup(root, p)?.ok_or_else(io)?;
        settle_report(&mut v, &report, observe);
        save(root, &mut v)?;
        Ok(public(&v))
    }

    pub fn execute(
        approved: compatibility::ExecutableIdentity,
        root: &Path,
        native_dir: &Path,
        p: &Value,
        cancel: std::sync::Arc<AtomicBool>,
        retained: &mut Option<Retained>,
    ) -> Result<Value> {
        let _admit = receipts::admission(root)?;
        if let Some(saved) = replay(root, p)? {
            return Ok(saved);
        }
        receipts::assert_no_pending(root).map_err(|_| fail("TITLE_PROGRESS_RECOVERY_REQUIRED"))?;
        receipts::operation_id(p)?;
        let pid = p["process_id"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n != 0)
            .ok_or_else(stale)?;
        if decimal(&p["process_birth"]).is_none()
            || p["confirmed"] != true
            || !hash(&p["prestige_snapshot_id"])
        {
            return Err(stale());
        }
        let selected = selection(p)?;
        let _native =
            AdmissionLock::acquire(native_dir).map_err(|_| fail("TITLE_PROGRESS_OWNER_PENDING"))?;
        let store = ReceiptStore {
            directory: native_dir.to_owned(),
        };
        if store
            .unresolved_owner_of(pid, p["process_birth"].as_str())
            .map_err(|_| io())?
            .is_some()
        {
            return Err(fail("TITLE_PROGRESS_OWNER_PENDING"));
        }
        let r = inspect_bound(
            p["prestige_snapshot_id"].as_str(),
            Some(&selected),
            None,
            Some(&approved),
        )?;
        let identity = &r.response["title_progress_review"];
        if [
            "process_id",
            "process_birth",
            "owner_binding",
            "snapshot_id",
            "prestige_snapshot_id",
        ]
        .iter()
        .any(|k| identity[k] != p[k])
        {
            return Err(stale());
        }
        let v = prepare(
            root,
            p,
            r.plan(),
            &r.before,
            r.expected.as_deref().ok_or_else(stale)?,
            r.world_binding().ok_or_else(stale)?,
            r.insertion(),
        )?;
        let hooks = Hooks {
            approved,
            root: root.to_owned(),
            record: v,
            review: r.clone(),
            selection: selected,
        };
        finish_dispatch(root, p, retained, native::dispatch(&r, hooks, cancel))
    }
    pub fn recover(root: &Path, p: &Value) -> Result<Value> {
        reconcile(
            root,
            p,
            |pid, birth| {
                nioh3_runtime::process_creation_filetime(pid)
                    .map(|now| now != Some(birth))
                    .map_err(|_| stale())
            },
            observe,
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> (std::path::PathBuf, Value, Value) {
        let root =
            std::env::temp_dir().join(format!("title-receipts-{}-{name}", std::process::id()));
        let p = json!({"operation_id":"12345678-1234-4321-1234-0123456789ab","kind":0,"key":805,"process_id":42,"process_birth":"77","confirmed":true,
            "target":"10","owner_binding":"a".repeat(64),"snapshot_id":"b".repeat(64),"prestige_snapshot_id":"c".repeat(64),"review_id":"d".repeat(64)});
        let plan = json!({"kind":0,"key":805,"review_id":p["review_id"],"category_id":41583,"current":"5","target":"10","fame_delta":30,"earned_delta":100,
            "before":{"fame":1185,"rank":23,"earned":1300,"spent":1270,"available":30},
            "expected":{"fame":1215,"rank":24,"earned":1400,"spent":1270,"available":130},
            "siblings":[{"id":59714,"threshold":10,"nominal_fame":30,"credited_fame":30,"before":"absent","after":"acquired"},
            {"id":13368,"threshold":30,"nominal_fame":35,"credited_fame":0,"before":"absent","after":"absent"}]});
        let record = prepare(
            &root,
            &p,
            &plan,
            &"e".repeat(64),
            &"f".repeat(64),
            &"9".repeat(64),
            None,
        )
        .unwrap();
        (root, p, record)
    }
    #[test]
    fn title_progress_refusal_seals_only_after_serialized_recovery() {
        let (root, mut p, _) = fixture("refusal");
        let real = p.clone();
        p["operation_id"] = json!("abcd1234-1234-4321-1234-0123456789ab");
        assert_eq!(
            status(&root, &p).unwrap()["title_progress_edit"]["state"],
            "none"
        );
        let recover = || reconcile(&root, &p, |_, _| unreachable!(), |_| unreachable!());
        let lock = receipts::admission(&root).unwrap();
        assert!(recover().is_err());
        drop(lock);
        let proof = recover().unwrap();
        assert_eq!(proof["title_progress_edit"]["state"], "not_admitted");
        assert_eq!(status(&root, &p).unwrap(), proof);
        assert_eq!(recover().unwrap(), proof);
        assert!(replay(&root, &p).is_err());
        assert_eq!(
            status(&root, &real).unwrap()["title_progress_edit"]["state"],
            "prepared"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn title_progress_observation_binds_the_reviewed_world_across_restart() {
        let (root, p, _) = fixture("world");
        let v = lookup(&root, &p).unwrap().unwrap();
        assert!(matches_world(&v, Some(&"9".repeat(64))));
        assert!(!matches_world(&v, Some(&"8".repeat(64))));
        assert!(!matches_world(&v, None));
        assert!(public(&v)["title_progress_edit"]
            .get("world_binding")
            .is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn title_progress_replay_and_exit_are_passive() {
        let (root, p, mut v) = fixture("replay");
        assert_eq!(replay(&root, &p).unwrap(), Some(public(&v)));
        assert_eq!(status(&root, &json!({})).unwrap(), public(&v));
        assert!(receipts::assert_no_pending(&root).is_err());
        let mut changed = p.clone();
        changed["target"] = json!("11");
        assert_eq!(
            replay(&root, &changed).unwrap_err().code,
            Some("TITLE_PROGRESS_ID_CONFLICT")
        );
        Phase::Attempted.apply(&mut v, None);
        v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
        save(&root, &mut v).unwrap();
        assert!(reconcile(&root, &p, |_, _| Err(stale()), |_| unreachable!()).is_err());
        let unknown = reconcile(&root, &p, |_, _| Ok(false), |_| unreachable!()).unwrap();
        assert_eq!(unknown["title_progress_edit"]["state"], "uncertain");
        let expired = reconcile(
            &root,
            &p,
            |pid, birth| Ok((pid, birth) == (42, 77)),
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(expired["title_progress_edit"]["state"], "expired");
        assert_eq!(replay(&root, &p).unwrap(), Some(expired));
        assert!(receipts::assert_no_pending(&root).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn title_progress_observation_needs_release_and_completion() {
        let (root, p, mut v) = fixture("recover");
        v["released"] = json!(true);
        v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
        Phase::Uncertain.apply(&mut v, Some("TITLE_PROGRESS_DISPATCH_UNCERTAIN"));
        save(&root, &mut v).unwrap();
        let observe = || reconcile(&root, &p, |_, _| Ok(false), |_| Ok("f".repeat(64))).unwrap();
        assert_eq!(observe()["title_progress_edit"]["state"], "uncertain");
        v["cancel_requested"] = json!(true);
        v["ack"] = json!("returned");
        let mut marker = [0u8; 32];
        marker[0] = 1;
        marker[4] = 3;
        marker[12] = 1;
        marker[16] = 1;
        marker[24] = 5;
        v["marker"] = json!(marker);
        save(&root, &mut v).unwrap();
        assert_eq!(observe()["title_progress_edit"]["outcome"], "applied");
        assert!(receipts::assert_no_pending(&root).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }
    // A player keeps playing after the stop. Unrelated counters then differ
    // from both reviewed images forever, which must not hold a proven result.
    #[cfg(windows)]
    #[test]
    fn title_progress_stopped_result_survives_later_gameplay() {
        use nioh3_runtime::mutation::title_dispatch::{Completion, Report};
        for (completion, status, settled, recovered, outcome) in [
            (Completion::Returned, 3, "verified", "recovered", "applied"),
            (
                Completion::Blocked,
                1,
                "rejected",
                "recovered",
                "not_applied",
            ),
            (
                Completion::BlockedUnobserved,
                1,
                "rejected",
                "recovered",
                "not_applied",
            ),
            (Completion::Stale, 2, "rejected", "recovered", "not_applied"),
            (
                Completion::StaleUnobserved,
                2,
                "rejected",
                "recovered",
                "not_applied",
            ),
        ] {
            for release_late in [false, true] {
                let name = format!("drift-{completion:?}-{release_late}");
                let (root, p, mut v) = fixture(&name);
                v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
                Phase::Attempted.apply(&mut v, None);
                let mut marker = [0u8; 32];
                marker[0] = 1;
                marker[4] = status;
                marker[12] = u8::from(status == 3);
                marker[16] = u8::from(status != 1);
                marker[24] = 5;
                let report = Report {
                    cancelled: false,
                    completion,
                    released: !release_late,
                    acknowledged: true,
                    attempted: true,
                    marker: Some(marker),
                    thread_accounting: Default::default(),
                    diagnostics: Default::default(),
                };
                let drifted = |_: &Value| Ok("1".repeat(64));
                live::settle_report(&mut v, &report, drifted);
                if release_late {
                    assert_eq!(v["state"], "uncertain", "{name}");
                    v["released"] = json!(true);
                }
                save(&root, &mut v).unwrap();
                let result = reconcile(&root, &p, |_, _| Ok(false), drifted).unwrap();
                let result = &result["title_progress_edit"];
                let state = if release_late { recovered } else { settled };
                assert_eq!(result["state"], state, "{name}");
                assert_eq!(result["outcome"], outcome, "{name}");
                receipts::assert_no_pending(&root).unwrap();
                std::fs::remove_dir_all(root).unwrap();
            }
        }
    }
    // A receipt left by 0.8.37 or earlier after the same drift.
    #[test]
    fn title_progress_recovers_receipt_stuck_on_drifted_readback() {
        let (root, p, mut v) = fixture("stuck");
        v["released"] = json!(true);
        v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
        v["ack"] = json!("returned");
        let mut marker = [0u8; 32];
        for (offset, value) in [(0, 1), (4, 3), (12, 1), (16, 1), (24, 5)] {
            marker[offset] = value;
        }
        v["marker"] = json!(marker);
        v["observed"] = json!("1".repeat(64));
        Phase::Uncertain.apply(&mut v, Some("TITLE_PROGRESS_READBACK_MISMATCH"));
        save(&root, &mut v).unwrap();
        let result = reconcile(&root, &p, |_, _| Ok(false), |_| Ok("2".repeat(64))).unwrap();
        assert_eq!(result["title_progress_edit"]["outcome"], "applied");
        receipts::assert_no_pending(&root).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn title_progress_unobserved_stop_settles_after_release_and_mixed_stays_pending() {
        use nioh3_runtime::mutation::title_dispatch::{Completion, Report};
        for (case, completion, status, ack) in [
            ("blocked", Completion::BlockedUnobserved, 1, "blocked"),
            ("stale", Completion::StaleUnobserved, 2, "stale"),
            ("mixed", Completion::Mixed, 4, "mixed"),
            ("changed-base", Completion::Mixed, 2, "mixed"),
        ] {
            let (root, p, mut v) = fixture(case);
            let file = root
                .join(NS)
                .join(format!("{}.json", receipts::operation_id(&p).unwrap()));
            v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
            Phase::Attempted.apply(&mut v, None);
            let mut marker = [0u8; 32];
            marker[0] = 1;
            marker[4] = status;
            marker[16] = u8::from(status != 1);
            marker[24] = 5;
            let mut report = Report {
                cancelled: false,
                completion,
                released: false,
                acknowledged: true,
                attempted: true,
                marker: Some(marker),
                thread_accounting: Default::default(),
                diagnostics: Default::default(),
            };
            let same = |pid, birth| {
                assert_eq!((pid, birth), (42, 77));
                Ok(false)
            };
            live::settle_report(&mut v, &report, |_| unreachable!());
            save(&root, &mut v).unwrap();
            let held = reconcile(&root, &p, same, |_| unreachable!()).unwrap();
            assert_eq!(held["title_progress_edit"]["state"], "uncertain");
            report.released = true;
            live::settle_report(&mut v, &report, |_| Err(stale()));
            assert_eq!(v["ack"], ack);
            save(&root, &mut v).unwrap();
            let saved = lookup(&root, &p).unwrap().unwrap();
            assert!(public(&saved)["title_progress_edit"].get("ack").is_none());
            for (offset, value) in [(24, 6), (8, 1), (12, 1)] {
                let mut bad = saved.clone();
                bad["marker"][offset] = json!(value);
                bad["checksum"] = json!(checksum(&bad));
                assert!(validate(&file, &bad).is_err());
            }
            if ack != "mixed" {
                // The marker proves no game write, whatever a later read shows.
                assert_eq!(v["phase"], "rejected");
                assert_eq!(v["outcome"], "not_applied");
                assert_eq!(v["observed"], v["before"]);
                receipts::assert_no_pending(&root).unwrap();
                std::fs::remove_dir_all(root).unwrap();
                continue;
            }
            assert!(v["observed"].is_null());
            for key in ["process_id", "process_birth", "owner_binding"] {
                let mut changed = p.clone();
                changed[key] = Value::Null;
                assert!(reconcile(&root, &p, same, |r| {
                    bound_observation(r, &changed, true, Some(&"9".repeat(64)), &"e".repeat(64))
                })
                .is_err());
            }
            let retry = |world: Option<&str>, image: &str| {
                reconcile(&root, &p, same, |r| {
                    bound_observation(r, &p, true, world, image)
                })
            };
            assert!(retry(None, &"e".repeat(64)).is_err());
            assert!(retry(Some(&"8".repeat(64)), &"e".repeat(64)).is_err());
            let world = "9".repeat(64);
            let mismatch = retry(Some(&world), &"f".repeat(64)).unwrap();
            assert_eq!(mismatch["title_progress_edit"]["state"], "uncertain");
            assert!(receipts::assert_no_pending(&root).is_err());
            let result = retry(Some(&world), &"e".repeat(64)).unwrap();
            assert_eq!(result["title_progress_edit"]["state"], "uncertain");
            assert!(receipts::assert_no_pending(&root).is_err());
            assert_eq!(super::status(&root, &p).unwrap(), result);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn title_progress_restart_fences_writes_but_never_calls_an_editor() {
        let (root, p, v) = fixture("fence");
        let lookup = super::status(&root, &p).unwrap();
        assert!(lookup["title_progress_edit"].get("attempt").is_none());
        assert!(lookup["title_progress_edit"].get("before").is_none());
        assert_eq!(replay(&root, &p).unwrap(), Some(public(&v)));
        assert_eq!(
            receipts::assert_no_pending(&root).unwrap_err().code,
            Some("TITLE_PROGRESS_RECOVERY_REQUIRED")
        );
        let lock = receipts::admission(&root).unwrap();
        assert!(receipts::admission(&root).is_err());
        drop(lock);
        let mut second = v.clone();
        second["operation_id"] = json!("11111111-1111-4111-8111-111111111111");
        second["request_digest"] = json!(digest(&request(&second)));
        save(&root, &mut second).unwrap();
        assert!(status(&root, &json!({})).is_err());
        assert_eq!(super::status(&root, &p).unwrap(), lookup);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn title_progress_corrupt_terminal_and_oversize_fence() {
        let (root, p, mut v) = fixture("corrupt");
        let path = root
            .join(NS)
            .join(format!("{}.json", receipts::operation_id(&p).unwrap()));
        v["state"] = json!("verified");
        v["checksum"] = json!(checksum(&v));
        std::fs::write(&path, v.to_string()).unwrap();
        assert!(receipts::assert_no_pending(&root).is_err());
        std::fs::write(&path, vec![0; 65537]).unwrap();
        assert!(lookup(&root, &p).is_err());
        std::fs::rename(&path, path.with_extension("tmp")).unwrap();
        assert!(lookup(&root, &p).unwrap().is_none());
        assert!(receipts::assert_no_pending(&root).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn title_progress_persists_bounded_dispatch_diagnostics_without_altering_public_wire_projection(
    ) {
        let (root, p, mut v) = fixture("diagnostics");
        let path = root
            .join(NS)
            .join(format!("{}.json", receipts::operation_id(&p).unwrap()));
        let public_before = public(&v);
        // Existing revision-1 receipt without dispatch_diagnostics validates cleanly.
        validate(&path, &v).unwrap();

        // Adding valid bounded dispatch_diagnostics persists cleanly, passes validate(),
        // stays far under the 65,536-byte limit, and keeps public(v) byte-identical.
        v["dispatch_diagnostics"] = json!({
            "armed_count": 328,
            "restored_count": 327,
            "exited_count": 1,
            "unresolved_tids": [],
            "verification_passes": 2,
            "resurrected_tids": ["7576:287"],
            "failure_stage": "pump",
            "failure_detail": "a thread already has active hardware breakpoints",
            "cleanup_detail": null,
        });
        save(&root, &mut v).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            bytes.len() < 8192,
            "bounded diagnostics receipt must stay far under 65,536 bytes: {}",
            bytes.len()
        );
        let reloaded = lookup(&root, &p).unwrap().unwrap();
        assert_eq!(public(&reloaded), public_before);
        assert!(public(&reloaded)["title_progress_edit"]
            .get("dispatch_diagnostics")
            .is_none());
        assert_eq!(reloaded["dispatch_diagnostics"]["armed_count"], 328);
        assert_eq!(reloaded["dispatch_diagnostics"]["verification_passes"], 2);
        assert_eq!(
            reloaded["dispatch_diagnostics"]["resurrected_tids"],
            json!(["7576:287"])
        );

        // Oversized failure_detail (> 256 bytes) is rejected by validate().
        let mut bad_detail = reloaded.clone();
        bad_detail["dispatch_diagnostics"]["failure_detail"] = json!("x".repeat(257));
        bad_detail["checksum"] = json!(checksum(&bad_detail));
        assert!(validate(&path, &bad_detail).is_err());

        // Oversized unresolved_tids (> 16 entries) is rejected by validate().
        let mut bad_tids = reloaded.clone();
        bad_tids["dispatch_diagnostics"]["unresolved_tids"] =
            json!((1..=17).map(|i| format!("{i}:{i}")).collect::<Vec<_>>());
        bad_tids["checksum"] = json!(checksum(&bad_tids));
        assert!(validate(&path, &bad_tids).is_err());

        // Invalid failure_stage is rejected by validate().
        let mut bad_stage = reloaded.clone();
        bad_stage["dispatch_diagnostics"]["failure_stage"] = json!("unknown_stage");
        bad_stage["checksum"] = json!(checksum(&bad_stage));
        assert!(validate(&path, &bad_stage).is_err());

        // Malformed tid:instance format is rejected by validate().
        let mut bad_pair = reloaded;
        bad_pair["dispatch_diagnostics"]["resurrected_tids"] = json!(["not-a-pair"]);
        bad_pair["checksum"] = json!(checksum(&bad_pair));
        assert!(validate(&path, &bad_pair).is_err());

        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn title_progress_no_worker_is_released_and_replay_safe_after_restart() {
        use nioh3_runtime::mutation::title_dispatch::NotStarted;
        for (name, failure) in [
            ("spawn-failed", NotStarted::SpawnFailed),
            ("invalid-input", NotStarted::InvalidReview),
        ] {
            let (root, p, _) = fixture(name);
            let mut retained = None;
            let lock = receipts::admission(&root).unwrap();
            let reply = live::finish_dispatch(&root, &p, &mut retained, Err(failure)).unwrap();
            drop(lock);
            assert!(retained.is_none());
            assert_eq!(reply["title_progress_edit"]["state"], "rejected");
            assert_eq!(reply["title_progress_edit"]["outcome"], "not_applied");
            let saved = lookup(&root, &p).unwrap().unwrap();
            assert!(saved["attempt"].is_null() && saved["released"] == true);
            assert_eq!(replay(&root, &p).unwrap(), Some(reply.clone()));
            assert_eq!(
                reconcile(&root, &p, |_, _| Ok(false), |_| unreachable!()).unwrap(),
                reply
            );
            assert!(receipts::assert_no_pending(&root).is_ok());
            let mut conflict = p.clone();
            conflict["target"] = json!("11");
            assert_eq!(
                replay(&root, &conflict).unwrap_err().code,
                Some("TITLE_PROGRESS_ID_CONFLICT")
            );
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn title_progress_uninstalled_intent_requires_verified_release_for_no_write() {
        use nioh3_runtime::mutation::title_dispatch::{
            Completion, DispatchDiagnosticSummary, Report,
        };
        let (root, p, mut v) = fixture("uninstalled");
        v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
        Phase::Attempted.apply(&mut v, None);
        let mut report = Report {
            cancelled: false,
            completion: Completion::NotInstalled,
            released: false,
            acknowledged: false,
            attempted: false,
            marker: None,
            thread_accounting: Default::default(),
            diagnostics: DispatchDiagnosticSummary {
                verification_passes: 1,
                ..Default::default()
            },
        };
        live::settle_report(&mut v, &report, |_| unreachable!());
        assert_eq!(v["state"], "uncertain");
        assert!(v.get("redirect_not_installed").is_none());
        report.released = true;
        live::settle_report(&mut v, &report, |_| unreachable!());
        save(&root, &mut v).unwrap();
        let saved = lookup(&root, &p).unwrap().unwrap();
        assert_eq!(saved["redirect_not_installed"], true);
        assert_eq!(saved["attempt"]["nonce"], 5);
        assert_eq!(saved["outcome"], "not_applied");
        assert!(public(&saved)["title_progress_edit"]
            .get("redirect_not_installed")
            .is_none());
        assert!(receipts::assert_no_pending(&root).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn title_progress_incomplete_thread_accounting_forces_released_false_and_uncertain() {
        use nioh3_runtime::mutation::{
            title_dispatch::{Completion, DispatchDiagnosticSummary, Report},
            win_session::ThreadRestoreAccounting,
        };

        let (root, p, mut v) = fixture("incomplete-accounting");
        let path = root
            .join(NS)
            .join(format!("{}.json", receipts::operation_id(&p).unwrap()));
        let expected = v["expected"].as_str().unwrap().to_string();
        let attempt = json!({"tid": 1, "instance": 2, "stack": 3, "allocation": 4, "nonce": 5});
        let mut marker = [0u8; 32];
        marker[0] = 1;
        marker[4] = 3;
        marker[12] = 1;
        marker[16] = 1;
        marker[24] = 5;
        v["attempt"] = attempt.clone();
        Phase::Attempted.apply(&mut v, None);

        // Even when report.released == true and completion == Returned, an
        // unresolved thread in thread_accounting must force released = false,
        // cleanup_error = TITLE_PROGRESS_OWNER_PENDING, and state = uncertain.
        let incomplete_report = Report {
            cancelled: false,
            completion: Completion::Returned,
            released: true,
            acknowledged: true,
            attempted: true,
            marker: Some(marker),
            thread_accounting: ThreadRestoreAccounting {
                armed_tids: vec![(100, 1), (7576, 287)],
                restored_tids: vec![(100, 1)],
                exited_tids: Vec::new(),
                unresolved_tids: vec![(7576, 287)],
            },
            diagnostics: DispatchDiagnosticSummary {
                failure_stage: None,
                failure_detail: None,
                cleanup_detail: Some("readback mismatch".to_string()),
                verification_passes: 3,
                resurrected_tids: vec![(7576, 287)],
            },
        };
        assert!(!incomplete_report.thread_accounting.is_complete());

        let mut observe_called = false;
        live::settle_report(&mut v, &incomplete_report, |_| {
            observe_called = true;
            Ok(expected.clone())
        });
        assert!(
            !observe_called,
            "observe_fn must not run when ownership is not cleanly released"
        );
        save(&root, &mut v).unwrap();
        validate(&path, &v).unwrap();
        assert_eq!(v["released"], false);
        assert_eq!(v["state"], "uncertain");
        assert_eq!(v["cleanup_error"], "TITLE_PROGRESS_OWNER_PENDING");
        assert_eq!(v["error"], "TITLE_PROGRESS_OWNER_PENDING");
        assert_eq!(
            v["dispatch_diagnostics"]["unresolved_tids"],
            json!(["7576:287"])
        );
        assert_eq!(
            v["dispatch_diagnostics"]["resurrected_tids"],
            json!(["7576:287"])
        );
        assert!(public(&v)["title_progress_edit"]
            .get("dispatch_diagnostics")
            .is_none());

        // Control: complete thread_accounting + released == true settles Verified.
        let (root_ok, p_ok, mut v_ok) = fixture("complete-accounting");
        let path_ok = root_ok
            .join(NS)
            .join(format!("{}.json", receipts::operation_id(&p_ok).unwrap()));
        v_ok["attempt"] = attempt;
        Phase::Attempted.apply(&mut v_ok, None);
        let complete_report = Report {
            cancelled: false,
            completion: Completion::Returned,
            released: true,
            acknowledged: true,
            attempted: true,
            marker: Some(marker),
            thread_accounting: ThreadRestoreAccounting {
                armed_tids: vec![(100, 1), (7576, 287)],
                restored_tids: vec![(100, 1), (7576, 287)],
                exited_tids: Vec::new(),
                unresolved_tids: Vec::new(),
            },
            diagnostics: DispatchDiagnosticSummary {
                failure_stage: None,
                failure_detail: None,
                cleanup_detail: None,
                verification_passes: 2,
                resurrected_tids: vec![(7576, 287)],
            },
        };
        assert!(complete_report.thread_accounting.is_complete());
        live::settle_report(&mut v_ok, &complete_report, |_| Ok(expected.clone()));
        save(&root_ok, &mut v_ok).unwrap();
        validate(&path_ok, &v_ok).unwrap();
        assert_eq!(v_ok["released"], true);
        assert_eq!(v_ok["state"], "verified");
        assert!(v_ok["cleanup_error"].is_null());

        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(root_ok).unwrap();
    }

    #[test]
    fn title_progress_validates_event_and_zero_count_defeat_receipts() {
        let root =
            std::env::temp_dir().join(format!("title-receipts-event-zero-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // 1. Event receipt (kind == 1, current "0" -> target "1", increments == 0).
        // Catalog event title: id=27265, category_id=60307, kind=1, key=101, threshold=1, fame=20.
        let p_ev = json!({
            "operation_id": "12345678-1234-4321-1234-0123456789cd",
            "kind": 1,
            "key": 101,
            "process_id": 42,
            "process_birth": "77",
            "confirmed": true,
            "target": "1",
            "owner_binding": "a".repeat(64),
            "snapshot_id": "b".repeat(64),
            "prestige_snapshot_id": "c".repeat(64),
            "review_id": "d".repeat(64)
        });
        let plan_ev = json!({
            "kind": 1,
            "key": 101,
            "review_id": p_ev["review_id"],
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
                "nominal_fame": 20,
                "credited_fame": 20,
                "before": "absent",
                "after": "acquired"
            }]
        });
        let mut v_ev = prepare(
            &root,
            &p_ev,
            &plan_ev,
            &"e".repeat(64),
            &"f".repeat(64),
            &"9".repeat(64),
            None,
        )
        .unwrap();
        v_ev["released"] = json!(true);
        v_ev["attempt"] = json!({"tid": 1, "instance": 2, "stack": 3, "allocation": 4, "nonce": 5});
        v_ev["ack"] = json!("returned");
        let mut marker_ev = [0u8; 32];
        marker_ev[0] = 1;
        marker_ev[4] = 3;
        marker_ev[8] = 0; // increments == 0 for event
        marker_ev[12] = 1;
        marker_ev[16] = 1;
        marker_ev[24] = 5;
        v_ev["marker"] = json!(marker_ev);
        v_ev["observed"] = json!("f".repeat(64));
        Phase::Verified.apply(&mut v_ev, None);
        save(&root, &mut v_ev).unwrap();
        let loaded_ev = lookup(&root, &p_ev).unwrap().unwrap();
        assert_eq!(loaded_ev["state"], "verified");

        // 2. Zero-count existing defeat receipt (kind == 2, current "0" -> target "1", delta == 1).
        // Catalog defeat title: id=52438, category_id=29207, kind=2, key=38347, threshold=20, fame=24.
        let p_zd = json!({
            "operation_id": "22345678-1234-4321-1234-0123456789cd",
            "kind": 2,
            "key": 38347,
            "process_id": 42,
            "process_birth": "77",
            "confirmed": true,
            "target": "1",
            "owner_binding": "a".repeat(64),
            "snapshot_id": "b".repeat(64),
            "prestige_snapshot_id": "c".repeat(64),
            "review_id": "d".repeat(64)
        });
        let plan_zd = json!({
            "kind": 2,
            "key": 38347,
            "review_id": p_zd["review_id"],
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
                "nominal_fame": 24,
                "credited_fame": 0,
                "before": "absent",
                "after": "absent"
            }]
        });
        let mut v_zd = prepare(
            &root,
            &p_zd,
            &plan_zd,
            &"e".repeat(64),
            &"f".repeat(64),
            &"9".repeat(64),
            None,
        )
        .unwrap();
        v_zd["released"] = json!(true);
        v_zd["attempt"] = json!({"tid": 1, "instance": 2, "stack": 3, "allocation": 4, "nonce": 5});
        v_zd["ack"] = json!("returned");
        let mut marker_zd = [0u8; 32];
        marker_zd[0] = 1;
        marker_zd[4] = 3;
        marker_zd[8] = 1; // delta == 1 - 0 == 1
        marker_zd[12] = 1;
        marker_zd[16] = 1;
        marker_zd[24] = 5;
        v_zd["marker"] = json!(marker_zd);
        v_zd["observed"] = json!("f".repeat(64));
        Phase::Verified.apply(&mut v_zd, None);
        save(&root, &mut v_zd).unwrap();
        let loaded_zd = lookup(&root, &p_zd).unwrap().unwrap();
        assert_eq!(loaded_zd["state"], "verified");

        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn absent_defeat_insertion_receipt_binds_geometry_and_settles_on_stopped_ack() {
        use nioh3_runtime::mutation::title_dispatch::{Completion, Report};
        for version in ["3.0.2.0", "3.1.1.0"] {
            for recover in [false, true] {
                let root = std::env::temp_dir().join(format!(
                    "title-insert-{}-{version}-{recover}",
                    std::process::id()
                ));
                let p = json!({"operation_id":"12345678-1234-4321-1234-0123456789ab","kind":2,
                    "key":61450,"target":"3","process_id":42,"process_birth":"77","confirmed":true,
                    "owner_binding":"a".repeat(64),"snapshot_id":"b".repeat(64),"prestige_snapshot_id":"c".repeat(64),
                    "review_id":"d".repeat(64)});
                let budget = json!({"fame":0,"rank":0,"earned":0,"spent":0,"available":0});
                let plan = json!({"kind":2,"key":61450,"current":"0","target":"3",
                    "category_id":29207,"review_id":p["review_id"],"before":budget,"expected":budget,
                    "fame_delta":0,"earned_delta":0,"siblings":[{"id":17017,"threshold":10,
                    "before":"absent","after":"absent","nominal_fame":24,"credited_fame":0}]});
                let raw = json!({"build":version,"key":61450,"n_before":8,"b_before":8,"b_after":64,
                    "load_bits":1.0f32.to_bits(),"head_digest":"7".repeat(64),"initial_geometry_digest":"8".repeat(64)});
                let proof = tp::InsertionObservation::decode(&raw, &plan).unwrap();
                let (before, after, world) = ("e".repeat(64), "f".repeat(64), "9".repeat(64));
                let mut v =
                    prepare(&root, &p, &plan, &before, &after, &world, Some(&proof)).unwrap();
                assert_eq!(v["revision"], 3);
                assert_eq!(insertion(&v).unwrap().as_ref(), Some(&proof));
                assert!(public(&v)["title_progress_edit"].get("insertion").is_none());
                assert_eq!(lookup(&root, &p).unwrap().unwrap(), v);
                let path = root
                    .join(NS)
                    .join(format!("{}.json", p["operation_id"].as_str().unwrap()));
                for (key, value) in [
                    ("build", json!("2.0.2.0")),
                    ("key", json!(0)),
                    ("n_before", json!(16384)),
                    ("b_before", json!(6)),
                    ("b_after", json!(8)),
                    ("load_bits", json!(0)),
                    ("address", json!(1234)),
                    ("head_digest", json!("6".repeat(64))),
                    ("initial_geometry_digest", json!("a".repeat(64))),
                ] {
                    let mut broken = v.clone();
                    broken["insertion"][key] = value;
                    broken["checksum"] = json!(checksum(&broken));
                    assert!(validate(&path, &broken).is_err(), "{key}");
                }
                for revision in [1, 3] {
                    let mut broken = v.clone();
                    broken.as_object_mut().unwrap().remove("insertion");
                    broken["revision"] = json!(revision);
                    broken["checksum"] = json!(checksum(&broken));
                    assert!(validate(&path, &broken).is_err());
                }
                let mut stale_request = p.clone();
                stale_request["snapshot_id"] = json!("2".repeat(64));
                assert!(replay(&root, &stale_request).is_err());
                v["attempt"] = json!({"tid":1,"instance":2,"stack":3,"allocation":4,"nonce":5});
                Phase::Attempted.apply(&mut v, None);
                save(&root, &mut v).unwrap();
                let observe = |record: &Value| {
                    assert_eq!(insertion(record)?.as_ref(), Some(&proof));
                    bound_observation(record, &p, true, Some(&world), &after)
                };
                // Stopped observation must agree before Returned can be acknowledged.
                assert_eq!(observe(&v).unwrap(), after);
                let mut marker = [0u8; 32];
                for (offset, value) in [(0, 1), (4, 3), (8, 3), (12, 1), (16, 1), (24, 5)] {
                    marker[offset] = value;
                }
                let report = Report {
                    cancelled: false,
                    completion: Completion::Returned,
                    released: !recover,
                    acknowledged: true,
                    attempted: true,
                    marker: Some(marker),
                    thread_accounting: Default::default(),
                    diagnostics: Default::default(),
                };
                live::settle_report(&mut v, &report, |_| unreachable!());
                if recover {
                    // Ownership retired later, after the player left the world.
                    v["released"] = json!(true);
                }
                save(&root, &mut v).unwrap();
                if recover {
                    assert!(receipts::assert_no_pending(&root).is_err());
                    let result =
                        reconcile(&root, &p, |_, _| Ok(false), |_| unreachable!()).unwrap();
                    assert_eq!(result["title_progress_edit"]["state"], "recovered");
                } else {
                    assert_eq!(v["phase"], "verified");
                }
                let final_receipt = super::status(&root, &p).unwrap();
                assert_eq!(final_receipt["title_progress_edit"]["outcome"], "applied");
                assert_eq!(replay(&root, &p).unwrap(), Some(final_receipt));
                receipts::assert_no_pending(&root).unwrap();
                std::fs::remove_dir_all(root).unwrap();
            }
        }
    }

    #[test]
    fn title_progress_five_strict_review_arms_and_absent_selection_binding() {
        let ext: Value = serde_json::from_str(include_str!(
            "../../../packages/contracts/player-editor-extension.json"
        ))
        .unwrap();
        let items = &ext["definitions"]["TitleProgressReview"]["properties"]
            ["title_progress_review"]["properties"]["titles"]["items"];
        assert_eq!(items["oneOf"].as_array().unwrap().len(), 5);
        let schema = jsonschema::validator_for(items).unwrap();
        let missing = json!({"id":17017,"category_id":29207,"kind":2,"key":61450,"count":null,
            "availability":"absent","threshold":10,"fame":24,"acquisition":"absent","editable":true,
            "read_only_reason":null,"max_target":"3","max_delta":"3"});
        let mut locked = missing.clone();
        locked["editable"] = json!(false);
        locked["read_only_reason"] = json!("absent_defeat_entry_unverified");
        locked["max_target"] = Value::Null;
        locked["max_delta"] = Value::Null;
        let mut all = vec![locked, missing.clone()];
        for (kind, key) in [(0, 805), (1, 101), (2, 61450)] {
            let mut row = missing.clone();
            row["availability"] = json!("present");
            row["kind"] = json!(kind);
            row["key"] = json!(key);
            row["count"] = json!("0");
            row["max_target"] = json!("1");
            row["max_delta"] = json!("1");
            all.push(row);
        }
        for mut row in all {
            assert!(schema.is_valid(&row), "{row}");
            row["unexpected"] = json!(true);
            assert!(!schema.is_valid(&row));
            row.as_object_mut().unwrap().remove("unexpected");
            row.as_object_mut().unwrap().remove("count");
            assert!(!schema.is_valid(&row));
        }
        for target in ["1", "2", "3", "4"] {
            for delta in ["1", "2", "3", "4"] {
                for kind in 0..=2 {
                    for count in [Value::Null, json!("0"), json!("1")] {
                        for state in ["absent", "unknown"] {
                            let mut row = missing.clone();
                            row["kind"] = json!(kind);
                            row["key"] = json!(42);
                            row["count"] = count.clone();
                            row["availability"] = json!(state);
                            row["max_target"] = json!(target);
                            row["max_delta"] = json!(delta);
                            assert_eq!(
                                schema.is_valid(&row),
                                state == "absent"
                                    && kind == 2
                                    && count.is_null()
                                    && target == delta
                                    && target != "4"
                            );
                        }
                    }
                }
            }
        }
        for (field, bad) in [
            ("key", json!(0)),
            ("threshold", json!(0)),
            ("fame", json!(-1)),
            ("category_id", json!(1)),
            ("acquisition", json!("unknown")),
            ("max_delta", json!("03")),
        ] {
            let mut row = missing.clone();
            row[field] = bad;
            assert!(!schema.is_valid(&row));
        }
        let budget = json!({"fame":0,"rank":0,"earned":0,"spent":0,"available":0});
        let request = json!({"method":"runtime.title_progress_snapshot","params":{"edit_version":1,
            "prestige_snapshot_id":"a".repeat(64),"review":{"kind":2,"key":61450,"target":"3","snapshot_id":"b".repeat(64)}}});
        let mut reply = json!({"title_progress_review":{"edit_version":1,"snapshot_id":"b".repeat(64),
            "prestige_snapshot_id":"a".repeat(64),"titles":[missing],"preview":{"kind":2,"key":61450,
            "current":"0","target":"3","category_id":29207,"review_id":"d".repeat(64),
            "before":budget,"expected":budget,"fame_delta":0,"earned_delta":0,
            "siblings":[{"id":17017,"threshold":10,"nominal_fame":24,"credited_fame":0,
            "before":"absent","after":"absent"}]}}});
        assert!(crate::contract::title_reply_matches(&request, &reply));
        for (field, bad) in [
            ("count", json!("0")),
            ("availability", json!("present")),
            ("max_target", json!("2")),
            ("max_delta", json!("2")),
            ("editable", json!(false)),
        ] {
            let mut broken = reply.clone();
            broken["title_progress_review"]["titles"][0][field] = bad;
            assert!(!crate::contract::title_reply_matches(&request, &broken));
        }
        reply["title_progress_review"]["titles"][0]["availability"] = json!("present");
        reply["title_progress_review"]["titles"][0]["count"] = json!("0");
        assert!(crate::contract::title_reply_matches(&request, &reply));
    }
}
