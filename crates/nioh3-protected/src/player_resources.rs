//! Persistent resource edit receipts; recovery only reads the recorded target module.
use crate::{
    player_receipts::{load, operation_id, store_for_id},
    HostError,
};
use nioh3_runtime::{
    character::LiveEditOutcome,
    player_resources::{ModuleSnapshot, ResourceModule},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BinaryHeap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub(crate) const NAMESPACE: &str = "player-resources";
pub(crate) const SEALS: &str = "player-resource-seals";
const ARCHIVE: &str = "player-resource-archive";
pub(crate) const MAX_HISTORY: usize = 8192;

fn fail(text: impl Into<String>) -> HostError {
    HostError::coded("PLAYER_RESOURCE_REFUSED", text)
}

fn stale(text: impl Into<String>) -> HostError {
    HostError::coded("PLAYER_RESOURCE_SNAPSHOT_STALE", text)
}

fn path(root: &Path, id: &str) -> PathBuf {
    root.join(NAMESPACE).join(format!("{id}.json"))
}

fn categorical_refusal(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|token| {
            matches!(
                token,
                "PLAYER_RESOURCE_REFUSED"
                    | "PLAYER_RESOURCE_NO_CHANGE"
                    | "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
                    | "PLAYER_RESOURCE_SNAPSHOT_STALE"
            )
        })
}

fn public(mut r: Value) -> Value {
    // Older pending receipts may contain a pre-write message after a short
    // write. Suppress it on replay as well as on new attempts.
    if r["state"] == "uncertain" && r["error"].as_str().is_some_and(categorical_refusal) {
        r["error"] = Value::Null;
    }
    json!({"player_edit":{
        "operation_id":r["operation_id"],"state":r["state"],"field":r["field"],"clan_id":r["clan_id"],
        "before":r["before"],"after":r["after"],"error":r["error"]
    }})
}

fn missing(id: Option<&str>, state: &str) -> Value {
    json!({"operation_id":id,"state":state,"field":null,"clan_id":0,"before":null,"after":null,"error":null})
}

fn seal(id: &str) -> Value {
    let mut value = missing(Some(id), "not_applied");
    value["scope"] = json!("not_admitted");
    value["request_digest"] = json!(format!(
        "{:x}",
        Sha256::digest(json!({"operation_id":id}).to_string())
    ));
    value
}

fn request_digest(params: &Value) -> String {
    format!("{:x}", Sha256::digest(params.to_string()))
}

// Only a known, exact code can be persisted in a fieldless terminal seal.
// Never use a prefix or text extracted from a runtime exception as evidence.
fn refusal_code(text: &str) -> Option<&'static str> {
    [
        "PLAYER_RESOURCE_UNSUPPORTED",
        "PLAYER_RESOURCE_PROCESS_ABSENT",
        "PLAYER_RESOURCE_AMBIGUOUS_PROCESS",
        "PLAYER_RESOURCE_OPEN_DENIED",
        "PLAYER_RESOURCE_CHARACTER_UNLOADED",
        "PLAYER_RESOURCE_LAYOUT_UNAVAILABLE",
        "PLAYER_RESOURCE_MODULE_UNAVAILABLE",
        "PLAYER_RESOURCE_INGOT_ABSENT",
        "PLAYER_RESOURCE_INGOT_UNAVAILABLE",
        "PLAYER_RESOURCE_GLORY_DESYNC",
        "PLAYER_RESOURCE_CLAN_RECORD_MISSING",
        "PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH",
        "PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE",
        "PLAYER_RESOURCE_CLAN_TENURE_BLOCKS_RANK",
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE",
        "PLAYER_RESOURCE_NO_CHANGE",
        "PLAYER_RESOURCE_SNAPSHOT_STALE",
        "PLAYER_RESOURCE_REFUSED",
    ]
    .into_iter()
    .find(|&code| text == code)
}

fn refused_seal(id: &str, digest: &str, code: &str) -> Value {
    let mut record = missing(Some(id), "not_applied");
    record["scope"] = json!("admission_refused");
    record["request_digest"] = json!(digest);
    record["error"] = json!(code);
    record["checksum"] = json!(request_digest(&record));
    record
}

fn invalid_receipt() -> HostError {
    fail("Invalid resource edit receipt")
}

fn canonical(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 20
            && s.bytes().all(|b| b.is_ascii_digit())
            && (*s == "0" || !s.starts_with('0'))
    })
}

fn decimal(value: &Value) -> Option<u64> {
    canonical(value)?.parse().ok()
}

fn hash(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Legacy,
    Module(ResourceModule),
    Sealed,
    Refused(&'static str),
}

impl Scope {
    fn is_seal(self) -> bool {
        matches!(self, Self::Sealed | Self::Refused(_))
    }
}

fn validate(file: &Path, requested: &str, record: &Value) -> Result<Scope, HostError> {
    if file.file_stem().and_then(|v| v.to_str()) != Some(requested)
        || operation_id(record).map_err(|_| invalid_receipt())? != requested
    {
        return Err(invalid_receipt());
    }
    if record["scope"] == "not_admitted" {
        return if *record == seal(requested) {
            Ok(Scope::Sealed)
        } else {
            Err(invalid_receipt())
        };
    }
    if record["scope"] == "admission_refused" {
        let code = record["error"]
            .as_str()
            .and_then(refusal_code)
            .ok_or_else(invalid_receipt)?;
        let digest = record["request_digest"]
            .as_str()
            .ok_or_else(invalid_receipt)?;
        return if hash(&record["request_digest"])
            && *record == refused_seal(requested, digest, code)
        {
            Ok(Scope::Refused(code))
        } else {
            Err(invalid_receipt())
        };
    }
    let module = record["field"]
        .as_str()
        .and_then(ResourceModule::for_field)
        .ok_or_else(invalid_receipt)?;
    let selector = record["clan_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(invalid_receipt)?;
    let in_range = |key: &str| decimal(&record[key]).is_some_and(|v| v <= module.max_value());
    if !module.valid_selector(selector)
        || !in_range("before")
        || !in_range("after")
        || record["before"] == record["after"]
        || !record["process_id"]
            .as_u64()
            .is_some_and(|v| v > 0 && u32::try_from(v).is_ok())
        || decimal(&record["process_birth"]).is_none_or(|v| v == 0)
        || !["request_digest", "before_id", "after_id"]
            .iter()
            .all(|&k| hash(&record[k]))
        || record["before_id"] == record["after_id"]
        || !matches!(
            record["state"].as_str(),
            Some("verified" | "uncertain" | "rejected" | "expired" | "not_applied")
        )
        || !record
            .get("error")
            .is_some_and(|v| v.is_null() || v.is_string())
        || !record["patches"].is_array()
    {
        return Err(invalid_receipt());
    }
    match record.get("scope") {
        None if record.get("module").is_none() && record.get("guard_version").is_none() => {
            Ok(Scope::Legacy)
        }
        Some(scope)
            if scope == "module"
                && record["module"] == module.as_str()
                && record
                    .get("guard_version")
                    .is_none_or(|version| version == 3) =>
        {
            Ok(Scope::Module(module))
        }
        None | Some(_) => Err(invalid_receipt()),
    }
}

fn validate_active(file: &Path, record: &Value) -> Result<(), HostError> {
    let stem = file
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or_else(invalid_receipt)?;
    if validate(file, stem, record)?.is_seal() {
        return Err(invalid_receipt());
    }
    Ok(())
}

fn lookup(root: &Path, id: &str) -> Result<Option<(Scope, Value)>, HostError> {
    let mut found = None;
    for namespace in [NAMESPACE, ARCHIVE, SEALS] {
        let file = root.join(namespace).join(format!("{id}.json"));
        if !file.try_exists().map_err(|_| invalid_receipt())? {
            continue;
        }
        let record = load(&file).map_err(|_| invalid_receipt())?;
        let scope = validate(&file, id, &record)?;
        if found.is_some()
            || scope.is_seal() != (namespace == SEALS)
            || (namespace == ARCHIVE && record["state"] == "uncertain")
        {
            return Err(invalid_receipt());
        }
        found = Some((scope, record));
    }
    Ok(found)
}

fn persist(root: &Path, id: &str, record: &Value) -> Result<(), HostError> {
    let namespace = if validate(&path(root, id), id, record)?.is_seal() {
        SEALS
    } else {
        NAMESPACE
    };
    store_for_id(root, namespace, id, record)
        .map_err(|_| fail("Could not persist resource edit receipt"))
}

// The scan streams the entire directory, retaining only the first fence and a
// bounded page of the oldest settled entries. Close the iterator before
// archiving each page and open a fresh one for the next page.
const ARCHIVE_PAGE: usize = MAX_HISTORY / 16;

#[derive(Debug, Default)]
pub(crate) struct ResourceHistory {
    pub(crate) pending: Option<Value>,
    active: usize,
    oldest: BinaryHeap<(Option<SystemTime>, PathBuf)>,
}

impl ResourceHistory {
    pub(crate) fn scan(root: &Path) -> Result<Self, HostError> {
        let mut history = Self::default();
        let active = root.join(NAMESPACE);
        let io = || fail("Could not inspect resource edit history");
        if !active.try_exists().map_err(|_| io())? {
            return Ok(history);
        }
        let archive = root.join(ARCHIVE);
        let seals = root.join(SEALS);
        let archived = archive.try_exists().map_err(|_| io())?;
        let sealed = seals.try_exists().map_err(|_| io())?;
        for entry in std::fs::read_dir(active).map_err(|_| io())? {
            let entry = entry.map_err(|_| io())?;
            let file = entry.path();
            if file.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let record = load(&file)?;
            validate_active(&file, &record)?;
            let name = entry.file_name();
            if (archived && archive.join(&name).try_exists().map_err(|_| io())?)
                || (sealed && seals.join(&name).try_exists().map_err(|_| io())?)
            {
                return Err(invalid_receipt());
            }
            history.active += 1;
            if record["state"] == "uncertain" {
                // Restored profiles may have several. Discovery reports one
                // at a time, but the rest of the directory is still verified.
                history.pending.get_or_insert(record);
                continue;
            }
            let modified = entry.metadata().and_then(|m| m.modified()).ok();
            history.oldest.push((modified, file));
            if history.oldest.len() > ARCHIVE_PAGE {
                history.oldest.pop();
            }
        }
        Ok(history)
    }

    // Only the admission owner may compact. Reserve staging and final slots,
    // amortizing future reservations without discarding any replay identity.
    fn reserve(mut self, root: &Path, limit: usize) -> Result<(), HostError> {
        let io = || fail("Could not reserve resource edit history");
        let headroom = limit.checked_sub(2).ok_or_else(io)?;
        if self.active <= headroom {
            return Ok(());
        }
        let target = limit.saturating_sub((limit / 16).max(2));
        let archive = root.join(ARCHIVE);
        std::fs::create_dir_all(&archive).map_err(|_| io())?;
        loop {
            let count = (self.active - target).min(self.oldest.len());
            if count == 0 {
                return if self.active <= headroom {
                    Ok(())
                } else {
                    Err(io())
                };
            }
            for (_, file) in self.oldest.into_sorted_vec().into_iter().take(count) {
                let record = load(&file)?;
                validate_active(&file, &record)?;
                let destination = archive.join(file.file_name().ok_or_else(io)?);
                if record["state"] == "uncertain" || destination.try_exists().map_err(|_| io())? {
                    return Err(invalid_receipt());
                }
                std::fs::rename(&file, &destination).map_err(|_| io())?;
                if load(&destination)? != record {
                    return Err(invalid_receipt());
                }
            }
            let remaining = self.active - count;
            if remaining <= target {
                return Ok(());
            }
            let next = Self::scan(root)?;
            if next.active != remaining || next.pending != self.pending {
                return Err(io());
            }
            self = next;
        }
    }
}

pub fn status(root: &Path, params: &Value) -> Result<Value, HostError> {
    if params.as_object().is_some_and(|p| p.is_empty()) {
        return Ok(public(
            crate::player_receipts::pending(root, NAMESPACE)?
                .unwrap_or_else(|| missing(None, "rejected")),
        ));
    }
    let id = operation_id(params)?;
    // A passive query can overtake a submission before it owns admission.
    Ok(public(
        lookup(root, id)?
            .map(|(_, value)| value)
            .unwrap_or_else(|| missing(Some(id), "uncertain")),
    ))
}

pub fn replay(root: &Path, params: &Value) -> Result<Option<Value>, HostError> {
    let id = operation_id(params)?;
    let Some((scope, r)) = lookup(root, id)? else {
        return Ok(None);
    };
    if scope == Scope::Sealed || r["request_digest"] != request_digest(params) {
        return Err(fail("Operation ID is sealed or belongs to another request"));
    }
    if let Scope::Refused(code) = scope {
        // A failed edit stays a failed job. Only status and recovery expose
        // the fieldless, terminal no-admission result.
        return Err(HostError::coded(
            code,
            "Player resource admission was refused",
        ));
    }
    Ok(Some(public(r)))
}

// Called only under admission, after replay has proved the UUID unused and
// before any intent receipt or write. Do not seal storage or dispatch errors.
fn refuse(root: &Path, params: &Value, error: HostError) -> Result<Value, HostError> {
    if let Some(code) = error.code.and_then(refusal_code) {
        let id = operation_id(params)?;
        persist(root, id, &refused_seal(id, &request_digest(params), code))?;
    }
    Err(error)
}

#[cfg(any(windows, test))]
pub(crate) fn refuse_admission(
    root: &Path,
    params: &Value,
    error: HostError,
) -> Result<Value, HostError> {
    // Process discovery and owner retirement run outside the lock. A concurrent
    // edit or explicit recovery may already have settled this UUID.
    let _lock = crate::player_receipts::admission(root)?;
    if let Some(saved) = replay(root, params)? {
        return Ok(saved);
    }
    refuse(root, params, error)
}

pub fn execute(
    root: &Path,
    params: &Value,
    read_module: impl FnOnce(ResourceModule, Option<u32>) -> Result<ModuleSnapshot, HostError>,
    write: impl FnOnce(&ModuleSnapshot, &str, u32, u64) -> LiveEditOutcome,
) -> Result<Value, HostError> {
    let _lock = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)?;
    if let Some(r) = replay(root, params)? {
        return Ok(r);
    }
    let history = crate::player_receipts::assert_no_pending(root)?;
    let id = operation_id(params)?;
    let edit = match review_request(params, read_module) {
        Ok(edit) => edit,
        Err(error) => return refuse(root, params, error),
    };
    history.reserve(root, MAX_HISTORY)?;
    let mut receipt = edit.receipt;
    persist(root, id, &receipt)?;
    match write(&edit.before, edit.field, edit.clan, edit.value) {
        LiveEditOutcome::Verified => receipt["state"] = json!("verified"),
        LiveEditOutcome::Rejected(error) => {
            receipt["state"] = json!("rejected");
            receipt["error"] = json!(error);
        }
        LiveEditOutcome::Uncertain(error) => {
            // A failed first system write may be short. A later failure can
            // also leave only the account-side Glory patch applied.
            if !categorical_refusal(&error) {
                receipt["error"] = json!(error);
            }
        }
    }
    persist(root, id, &receipt)?;
    Ok(public(receipt))
}

struct ReviewedEdit<'a> {
    field: &'a str,
    clan: u32,
    value: u64,
    before: ModuleSnapshot,
    receipt: Value,
}

fn review_request(
    params: &Value,
    read_module: impl FnOnce(ResourceModule, Option<u32>) -> Result<ModuleSnapshot, HostError>,
) -> Result<ReviewedEdit<'_>, HostError> {
    if params["confirmed"] != true {
        return Err(HostError::invalid_request());
    }
    let field = params["field"]
        .as_str()
        .ok_or_else(HostError::invalid_request)?;
    let target_module = ResourceModule::for_field(field).ok_or_else(HostError::invalid_request)?;
    let clan = params["clan_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(HostError::invalid_request)?;
    let out_of_range = || {
        HostError::from_runtime(nioh3_runtime::RuntimeError::PlayerResource(
            nioh3_runtime::player_resources::PlayerResourceError::ValueOutOfRange,
        ))
    };
    // A wire-valid twenty-digit decimal can exceed u64 before the native cap.
    let value = canonical(&params["value"])
        .ok_or_else(HostError::invalid_request)?
        .parse::<u64>()
        .map_err(|_| out_of_range())?;
    if value > target_module.max_value() || !target_module.valid_selector(clan) {
        return Err(out_of_range());
    }
    let before = read_module(target_module, Some(clan))?;
    if before.module() != target_module {
        return Err(fail("Loaded module scope does not match requested field"));
    }
    if !params["snapshot_id"]
        .as_str()
        .is_some_and(|id| before.matches_review(clan, id))
        || params["process_id"] != before.pid()
        || params["process_birth"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            != Some(before.birth())
    {
        return Err(stale(
            "Reload player resources before reviewing another change",
        ));
    }
    let (after, patches) = before
        .plan(field, clan, value)
        .map_err(HostError::from_runtime)?;
    let original = before.value(field, clan).map_err(HostError::from_runtime)?;
    let receipt = json!({
        "operation_id": params["operation_id"],
        "state": "uncertain",
        "scope": "module",
        "guard_version": 3,
        "module": target_module.as_str(),
        "request_digest": request_digest(params),
        "process_id": before.pid(),
        "process_birth": before.birth().to_string(),
        "field": field,
        "clan_id": clan,
        "before": original.to_string(),
        "after": value.to_string(),
        "before_id": before.receipt_id(clan),
        "after_id": after.receipt_id(clan),
        "patches": patches.iter().map(|p| json!({"before": p.before, "after": p.after})).collect::<Vec<_>>(),
        "error": null,
    });
    Ok(ReviewedEdit {
        field,
        clan,
        value,
        before,
        receipt,
    })
}

pub fn recover(
    root: &Path,
    params: &Value,
    read_module: impl FnOnce(ResourceModule, Option<u32>) -> Result<ModuleSnapshot, HostError>,
    read_legacy_id: impl FnOnce() -> Result<Option<(u32, u64, String)>, HostError>,
    process_gone: impl FnOnce(u32, u64) -> Result<bool, HostError>,
) -> Result<Value, HostError> {
    let _lock = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)?;
    let id = operation_id(params)?;
    let Some((scope, mut r)) = lookup(root, id)? else {
        // The serialized recovery job has retired the prior owner. The same
        // admission lock covers lookup, durable seal, readback and late edits.
        let sealed = seal(id);
        persist(root, id, &sealed)?;
        return Ok(public(sealed));
    };
    if r["state"] != "uncertain" {
        return Ok(public(r));
    }
    let pid = r["process_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(invalid_receipt)?;
    let birth = decimal(&r["process_birth"]).ok_or_else(invalid_receipt)?;
    if process_gone(pid, birth)? {
        r["state"] = json!("expired");
    } else {
        let observed = match scope {
            Scope::Sealed | Scope::Refused(_) => return Err(invalid_receipt()),
            Scope::Legacy => read_legacy_id()?,
            Scope::Module(module) => {
                let clan = r["clan_id"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(invalid_receipt)?;
                // A pre-v3 receipt used the entire old module, including the
                // clock. Never substitute a new table-only proof for that ID.
                let selector = r.get("guard_version").map(|_| clan);
                let current = read_module(module, selector)?;
                if current.module() != module {
                    return Err(fail("Recorded module differs"));
                }
                let digest = match selector {
                    Some(clan) => current.receipt_id(clan),
                    None => current.previous_receipt_id(),
                };
                Some((current.pid(), current.birth(), digest))
            }
        };
        if let Some((actual_pid, actual_birth, actual_id)) = observed {
            if actual_pid != pid || actual_birth != birth {
                return Err(stale("Recorded process differs"));
            }
            if r["after_id"] == actual_id {
                r["state"] = json!("verified");
            } else if r["before_id"] == actual_id {
                r["state"] = json!("not_applied");
            }
        }
    }
    persist(root, id, &r)?;
    Ok(public(r))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use nioh3_runtime::player_build::PlayerBuild;
    use nioh3_runtime::player_resources::{
        apply_module_at, legacy_snapshot_id_at, read_module_at,
        test_fixture::{Memory, Writer, ACCOUNT, BASE, NOW, OWNER},
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static ID: AtomicU64 = AtomicU64::new(0);

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "nioh3-resource-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path()) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn params_for(m: &Memory, field: &str, clan_id: u32, value: &str) -> Value {
        let module = ResourceModule::for_field(field).unwrap();
        let s = read_module_at(m, NOW, PlayerBuild::Pc202, module).unwrap();
        json!({
            "operation_id": "11111111-1111-4111-8111-111111111111",
            "confirmed": true,
            "process_id": s.pid(),
            "process_birth": s.birth().to_string(),
            "snapshot_id": s.id(),
            "field": field,
            "clan_id": clan_id,
            "value": value,
        })
    }

    fn params(m: &Memory) -> Value {
        params_for(m, "glory", 0, "100")
    }

    #[test]
    fn durable_before_write_exact_glory_mirrors_and_idempotent_replay() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let result = execute(
            &root.0,
            &p,
            |module, _| {
                assert_eq!(module, ResourceModule::Glory);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |before, field, clan, value| {
                let stored = load(&path(&root.0, p["operation_id"].as_str().unwrap())).unwrap();
                assert_eq!(stored["state"], "uncertain");
                assert_eq!(stored["scope"], "module");
                assert_eq!(stored["module"], "glory");
                let mut writer = Writer::new(&m);
                let r = apply_module_at(&m, &mut writer, before, field, clan, value, NOW);
                assert_eq!(writer.writes.len(), 2);
                r
            },
        )
        .unwrap();
        assert_eq!(result["player_edit"]["state"], "verified");
        assert_eq!(
            result,
            execute(
                &root.0,
                &p,
                |_, _| panic!("replay read"),
                |_, _, _, _| panic!("replay write")
            )
            .unwrap()
        );
        let mut changed = p;
        changed["value"] = json!("101");
        assert!(replay(&root.0, &changed).is_err());
    }

    #[test]
    fn uncertain_resource_edit_blocks_prestige_and_new_resource_edits_and_is_discovered() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        execute(
            &root.0,
            &p,
            |module, _| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |_, _, _, _| LiveEditOutcome::Uncertain("response loss".into()),
        )
        .unwrap();
        assert_eq!(
            status(&root.0, &json!({})).unwrap()["player_edit"]["operation_id"],
            p["operation_id"]
        );
        let mut fresh = p.clone();
        fresh["operation_id"] = json!("22222222-2222-4222-8222-222222222222");
        assert!(execute(
            &root.0,
            &fresh,
            |_, _| panic!("pending read"),
            |_, _, _, _| panic!("pending write")
        )
        .is_err());
        let prestige_memory = nioh3_runtime::prestige::test_fixture::Memory::fixture();
        let ps = nioh3_runtime::prestige::snapshot(&prestige_memory, PlayerBuild::Pc202).unwrap();
        let pp = json!({
            "operation_id": "33333333-3333-4333-8333-333333333333",
            "confirmed": true,
            "process_id": 42,
            "process_birth": "77",
            "snapshot_id": ps.id(),
            "category_id": 50152,
            "available": 123,
        });
        assert!(crate::prestige::execute(
            &root.0,
            &pp,
            || panic!("cross-scope read"),
            |_, _, _| panic!("cross-scope write")
        )
        .is_err());
        let recovered = recover(
            &root.0,
            &p,
            |module, _| {
                assert_eq!(module, ResourceModule::Glory);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            || panic!("legacy read not needed for module receipt"),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(recovered["player_edit"]["state"], "not_applied");
        crate::player_receipts::assert_no_pending(&root.0).unwrap();
    }

    #[test]
    fn changed_snapshot_value_types_caps_and_unconfirmed_requests_never_dispatch() {
        let m = Memory::fixture();
        let p = params(&m);
        for (key, value) in [
            ("value", json!("2000000001")),
            ("value", json!("18446744073709551616")),
            ("value", json!("01")),
            ("value", json!(99)),
            ("confirmed", json!(false)),
            ("snapshot_id", json!("0".repeat(64))),
            ("field", json!("address")),
            ("clan_id", json!(7)),
        ] {
            let root = Scratch::new();
            let mut bad = p.clone();
            bad[key] = value;
            assert!(execute(
                &root.0,
                &bad,
                |module, _| {
                    read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                        .map_err(HostError::from_runtime)
                },
                |_, _, _, _| panic!("invalid dispatched")
            )
            .is_err());
            assert!(!path(&root.0, operation_id(&p).unwrap()).exists());
        }
    }

    #[test]
    fn restart_preserves_closed_refusal_without_an_active_slot_or_a_fieldless_edit() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts");
        let contract = crate::Contract::load(&dir).unwrap();
        for code in [
            "PLAYER_RESOURCE_SNAPSHOT_STALE",
            "PLAYER_RESOURCE_OPEN_DENIED",
        ] {
            let root = Scratch::new();
            let m = Memory::fixture();
            let mut p = params(&m);
            p["snapshot_id"] = json!("0".repeat(64));
            let error = if code == "PLAYER_RESOURCE_SNAPSHOT_STALE" {
                execute(
                    &root.0,
                    &p,
                    |module, _| {
                        read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                            .map_err(HostError::from_runtime)
                    },
                    |_, _, _, _| panic!("stale write"),
                )
            } else {
                refuse_admission(&root.0, &p, HostError::coded(code, "private diagnostic"))
            };
            assert_eq!(error.unwrap_err().inline_code(), code);
            assert!(!root.0.join(NAMESPACE).exists());
            let id = operation_id(&p).unwrap();
            let query = json!({"operation_id":id});
            let file = root.0.join(SEALS).join(format!("{id}.json"));
            let record = load(&file).unwrap();
            assert!(!record.to_string().contains("private diagnostic"));
            assert_eq!(record["request_digest"], request_digest(&p));
            assert!(validate_active(&file, &record).is_err());
            // Reopen using just the UUID and the on-disk store.
            let observed = status(&root.0, &query).unwrap();
            let mut expected = missing(Some(id), "not_applied");
            expected["error"] = json!(code);
            assert_eq!(observed, public(expected));
            assert!(contract.response_valid(&json!({
                "protocol":1,"id":"status","ok":true,"result":observed
            })));
            assert_eq!(no_read_recovery(&root.0, &query).unwrap(), observed);
            assert_eq!(replay(&root.0, &p).unwrap_err().inline_code(), code);
            let replayed = execute(
                &root.0,
                &p,
                |_, _| panic!("sealed read"),
                |_, _, _, _| panic!("sealed write"),
            );
            assert_eq!(replayed.unwrap_err().inline_code(), code);
            let mut other = p.clone();
            other["value"] = json!("101");
            assert_eq!(
                replay(&root.0, &other).unwrap_err().inline_code(),
                "PLAYER_RESOURCE_REFUSED"
            );
            for (key, value) in [
                ("state", json!("uncertain")),
                ("error", json!("PLAYER_RESOURCE_OPEN_DENIED: detail")),
                ("request_digest", json!("a".repeat(64))),
                ("field", json!("glory")),
                ("extra", Value::Null),
            ] {
                let mut bad = record.clone();
                bad[key] = value;
                assert!(validate(&file, id, &bad).is_err());
            }
            crate::player_receipts::assert_no_pending(&root.0).unwrap();
        }
    }

    #[test]
    fn late_admission_refusal_cannot_replace_an_existing_attempt_or_seal_unknown_text() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let error = HostError::rejected("PLAYER_RESOURCE_SNAPSHOT_STALE");
        assert_eq!(refuse_admission(&root.0, &p, error.clone()), Err(error));
        assert!(!root.0.join(SEALS).exists());
        let pending = execute(
            &root.0,
            &p,
            |module, _| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |_, _, _, _| LiveEditOutcome::Uncertain("lost reply".into()),
        )
        .unwrap();
        assert_eq!(
            refuse_admission(&root.0, &p, stale("late")).unwrap(),
            pending
        );
        assert_eq!(status(&root.0, &p).unwrap(), pending);
        assert!(!root.0.join(SEALS).exists());
        assert!(crate::player_receipts::assert_no_pending(&root.0).is_err());
    }

    #[test]
    fn uncertain_receipts_never_claim_no_write_after_short_or_partial_glory_writes() {
        for failure in [1, 2] {
            let root = Scratch::new();
            let m = Memory::fixture();
            let p = params(&m);
            let mut writer = Writer::new(&m);
            writer.fail_at = Some(failure);
            let r = execute(
                &root.0,
                &p,
                |module, _| {
                    read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                        .map_err(HostError::from_runtime)
                },
                |s, f, c, v| apply_module_at(&m, &mut writer, s, f, c, v, NOW),
            )
            .unwrap();
            assert_eq!(writer.writes.len(), failure);
            assert_eq!(r["player_edit"]["state"], "uncertain");
            assert!(r["player_edit"]["error"].is_null());
            let file = path(&root.0, operation_id(&p).unwrap());
            let mut record = load(&file).unwrap();
            assert!(record["error"].is_null());
            assert_eq!(replay(&root.0, &p).unwrap(), Some(r.clone()));
            for code in [
                "PLAYER_RESOURCE_REFUSED",
                "PLAYER_RESOURCE_NO_CHANGE",
                "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE",
                "PLAYER_RESOURCE_SNAPSHOT_STALE",
            ] {
                record["error"] = json!(format!("{code}: old worker"));
                assert_eq!(public(record.clone()), r);
            }
            assert!(crate::player_receipts::assert_no_pending(&root.0).is_err());
        }
    }

    #[test]
    fn partial_glory_update_retains_durable_uncertainty_and_process_exit_can_resolve_it() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let r = execute(
            &root.0,
            &p,
            |module, _| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |s, f, c, v| {
                let mut w = Writer::new(&m);
                w.fail_at = Some(2);
                apply_module_at(&m, &mut w, s, f, c, v, NOW)
            },
        )
        .unwrap();
        assert_eq!(r["player_edit"]["state"], "uncertain");
        assert!(read_module_at(&m, NOW, PlayerBuild::Pc202, ResourceModule::Glory).is_err());
        assert!(recover(
            &root.0,
            &p,
            |_, _| Err(fail("unreadable")),
            || panic!("legacy read not needed"),
            |_, _| Ok(false),
        )
        .is_err());
        assert_eq!(
            status(&root.0, &p).unwrap()["player_edit"]["state"],
            "uncertain"
        );
        let expired = recover(
            &root.0,
            &p,
            |_, _| panic!("exited process read"),
            || panic!("exited process legacy read"),
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(expired["player_edit"]["state"], "expired");
    }

    // R12: Scoped recovery succeeds even when unrelated modules are broken/mutated,
    // and legacy pre-0.8.26 receipts without "scope" never falsely verify against module IDs.
    #[test]
    fn r12_module_recovery_ignores_unrelated_corruption_and_handles_legacy_receipts() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params_for(&m, "fragments", 0, "777");
        execute(
            &root.0,
            &p,
            |module, _| {
                assert_eq!(module, ResourceModule::Fragments);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |s, f, c, v| {
                let mut w = Writer::new(&m);
                assert_eq!(
                    apply_module_at(&m, &mut w, s, f, c, v, NOW),
                    LiveEditOutcome::Verified
                );
                LiveEditOutcome::Uncertain("injected response loss".into())
            },
        )
        .unwrap();

        // Corrupt unrelated modules (account pointer, clan mirror, ingot value) before recovery!
        m.put(BASE + 0x45b9e70, &0u64.to_le_bytes());
        m.put(ACCOUNT + 0x21220, &19u32.to_le_bytes());
        m.put(OWNER + 0x30, &9999u64.to_le_bytes());

        // Module-scoped recovery still verifies fragments cleanly!
        let r = recover(
            &root.0,
            &p,
            |module, _| {
                assert_eq!(module, ResourceModule::Fragments);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            || panic!("module receipt must not invoke legacy reader"),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(r["player_edit"]["state"], "verified");

        // Legacy pre-0.8.26 receipt (no "scope" field):
        let legacy_root = Scratch::new();
        let lm = Memory::fixture();
        let (_, _, legacy_before_id) = legacy_snapshot_id_at(&lm, NOW, PlayerBuild::Pc202)
            .unwrap()
            .unwrap();
        let legacy_op = "44444444-4444-4444-8444-444444444444";
        let legacy_receipt = json!({
            "operation_id": legacy_op,
            "state": "uncertain",
            "request_digest": "0".repeat(64),
            "process_id": 42,
            "process_birth": "77",
            "field": "fragments",
            "clan_id": 0,
            "before": "12345",
            "after": "777",
            "before_id": legacy_before_id,
            "after_id": "f".repeat(64),
            "patches": [],
            "error": "legacy crash",
        });
        persist(&legacy_root.0, legacy_op, &legacy_receipt).unwrap();

        // Legacy receipt recovers via legacy full-snapshot digest (never calling module reader).
        let rec_legacy = recover(
            &legacy_root.0,
            &json!({"operation_id": legacy_op}),
            |_, _| panic!("legacy receipt must not compare against module snapshot_id"),
            || legacy_snapshot_id_at(&lm, NOW, PlayerBuild::Pc202).map_err(HostError::from_runtime),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(rec_legacy["player_edit"]["state"], "not_applied");

        // Legacy receipt with mismatched scope (e.g. if current_clan record is missing so legacy ID is None)
        // stays uncertain while process is alive, and expires cleanly when process exits.
        let legacy_root2 = Scratch::new();
        persist(&legacy_root2.0, legacy_op, &legacy_receipt).unwrap();
        let stay_uncertain = recover(
            &legacy_root2.0,
            &json!({"operation_id": legacy_op}),
            |_, _| panic!("legacy receipt must not use module reader"),
            || Ok(None),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(stay_uncertain["player_edit"]["state"], "uncertain");
        let expired_legacy = recover(
            &legacy_root2.0,
            &json!({"operation_id": legacy_op}),
            |_, _| panic!("exited process must not read"),
            || panic!("exited process must not read legacy"),
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(expired_legacy["player_edit"]["state"], "expired");
    }

    #[test]
    fn canonical_overflow_and_each_field_cap_fail_the_actual_job() {
        use nioh3_runtime::player_resources::{FRAGMENTS_MAX, GLORY_MAX, INGOT_MAX, THRESHOLDS};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts");
        let contract = crate::Contract::load(&dir).unwrap();
        let admitted = |params: &Value| {
            contract.request_valid(&json!({
                "protocol": 1, "id": "value", "method": "runtime.player_edit", "params": params
            }))
        };
        for (field, clan, value) in [
            ("glory", 0, u64::MAX.to_string()),
            ("glory", 0, (u128::from(u64::MAX) + 1).to_string()),
            ("ingot", 0, (INGOT_MAX + 1).to_string()),
            ("fragments", 0, (FRAGMENTS_MAX + 1).to_string()),
            ("glory", 0, (GLORY_MAX + 1).to_string()),
            ("clan_rank", 3, THRESHOLDS.len().to_string()),
        ] {
            let root = Scratch::new();
            let p = params_for(&Memory::fixture(), field, clan, &value);
            assert!(admitted(&p));
            let jobs = crate::jobs::ProtectedJobs::new();
            let directory = root.0.clone();
            let initial = jobs
                .start("runtime.player_edit", false, move |_| {
                    execute(
                        &directory,
                        &p,
                        |_, _| panic!("over-cap read"),
                        |_, _, _, _| panic!("over-cap write"),
                    )
                })
                .unwrap();
            jobs.join();
            let job = jobs.snapshot(initial["job_id"].as_str().unwrap()).unwrap();
            assert_eq!(job["state"], "failed");
            assert_eq!(job["error"]["code"], "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE");
            assert!(!root.0.join(NAMESPACE).exists());
        }
        for value in [
            json!(""),
            json!("01"),
            json!("+1"),
            json!("184467440737095516160"),
            json!(1),
        ] {
            let root = Scratch::new();
            let mut p = params(&Memory::fixture());
            p["value"] = value;
            assert!(!admitted(&p));
            assert_eq!(
                execute(
                    &root.0,
                    &p,
                    |_, _| panic!("malformed read"),
                    |_, _, _, _| panic!("malformed write")
                ),
                Err(HostError::invalid_request())
            );
        }
        let mut malformed = params(&Memory::fixture());
        malformed["value"] = json!("18446744073709551616");
        malformed["confirmed"] = json!(false);
        assert!(!admitted(&malformed));
    }

    fn no_read_recovery(root: &Path, p: &Value) -> Result<Value, HostError> {
        recover(
            root,
            p,
            |_, _| panic!("unexpected resource read"),
            || panic!("legacy read"),
            |_, _| panic!("process probe"),
        )
    }

    #[test]
    fn delayed_submissions_and_seals_are_ordered_by_admission() {
        for recover_first in [true, false] {
            let root = Scratch::new();
            let p = params(&Memory::fixture());
            let id = operation_id(&p).unwrap();
            let query = json!({"operation_id":id});
            let (release, gate) = std::sync::mpsc::channel();
            let (ready, paused) = std::sync::mpsc::channel();
            let directory = root.0.clone();
            let submission = p.clone();
            let delayed = std::thread::spawn(move || {
                assert!(replay(&directory, &submission).unwrap().is_none());
                ready.send(()).unwrap();
                gate.recv().unwrap();
                let m = Memory::fixture();
                let mut writer = Writer::new(&m);
                let r = execute(
                    &directory,
                    &submission,
                    |module, _| {
                        read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                            .map_err(HostError::from_runtime)
                    },
                    |s, f, c, v| apply_module_at(&m, &mut writer, s, f, c, v, NOW),
                );
                (r, writer.writes.len())
            });
            paused.recv().unwrap();
            assert_eq!(
                status(&root.0, &query).unwrap(),
                public(missing(Some(id), "uncertain"))
            );
            assert!(!path(&root.0, id).exists());
            let held = crate::player_receipts::admission(&root.0).unwrap();
            assert!(no_read_recovery(&root.0, &query).is_err());
            assert_eq!(
                status(&root.0, &query).unwrap()["player_edit"]["state"],
                "uncertain"
            );
            drop(held);
            if recover_first {
                assert_eq!(
                    no_read_recovery(&root.0, &query).unwrap(),
                    public(missing(Some(id), "not_applied"))
                );
            }
            release.send(()).unwrap();
            let (result, writes) = delayed.join().unwrap();
            if recover_first {
                assert!(result.is_err());
                assert_eq!(writes, 0);
                assert!(replay(&root.0, &p).is_err());
                assert_eq!(
                    no_read_recovery(&root.0, &query).unwrap(),
                    public(missing(Some(id), "not_applied"))
                );
            } else {
                let verified = result.unwrap();
                assert_eq!(writes, 2);
                assert_eq!(verified["player_edit"]["state"], "verified");
                assert_eq!(no_read_recovery(&root.0, &query).unwrap(), verified);
            }
            assert_eq!(
                status(&root.0, &json!({})).unwrap(),
                public(missing(None, "rejected"))
            );
        }
    }

    #[test]
    fn receipt_corruption_cannot_expire_replay_or_overwrite_a_different_uuid() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let id = operation_id(&p).unwrap();
        execute(
            &root.0,
            &p,
            |module, _| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |_, _, _, _| LiveEditOutcome::Uncertain("lost".into()),
        )
        .unwrap();
        let active = path(&root.0, id);
        let good = load(&active).unwrap();
        let other = "22222222-2222-4222-8222-222222222222";
        for (key, bad) in [
            ("operation_id", json!(other)),
            ("request_digest", json!("g".repeat(64))),
            ("field", json!("unknown")),
            ("clan_id", json!(3)),
            ("clan_id", json!(-1)),
            ("process_id", json!(0)),
            ("process_birth", json!("01")),
            ("process_birth", json!("18446744073709551616")),
            ("scope", Value::Null),
            ("scope", json!(3)),
            ("scope", json!("bad")),
            ("guard_version", json!(42)),
            ("module", json!("ingot")),
            ("state", json!("other")),
            ("before_id", json!("a".repeat(63))),
            ("after_id", json!("F".repeat(64))),
            ("before", json!(12)),
            ("after", json!("9999999999")),
        ] {
            let mut record = good.clone();
            record[key] = bad;
            std::fs::write(&active, record.to_string()).unwrap();
            assert!(status(&root.0, &p).is_err(), "{key}");
            assert!(status(&root.0, &json!({})).is_err(), "{key}");
            assert!(replay(&root.0, &p).is_err(), "{key}");
            assert!(no_read_recovery(&root.0, &p).is_err(), "{key}");
            assert!(!path(&root.0, other).exists());
            assert_eq!(
                std::fs::read_to_string(&active).unwrap(),
                record.to_string()
            );
        }
        assert!(persist(&root.0, other, &good).is_err());
        assert!(!path(&root.0, other).exists());
    }

    #[test]
    fn pre_dispatch_changes_and_unreadable_first_target_persist_as_rejected() {
        for changed in [Some(11u32), Some(12), None] {
            let root = Scratch::new();
            let m = Memory::fixture();
            m.put(OWNER + 0x20, &10u32.to_le_bytes());
            let p = params_for(&m, "fragments", 0, "11");
            if let Some(value) = changed {
                *m.guard_change.borrow_mut() = Some((OWNER + 0x20, value.to_le_bytes().to_vec()));
            } else {
                m.guard_read_fault.set(Some(OWNER + 0x20));
            }
            let mut w = Writer::new(&m);
            let result = execute(
                &root.0,
                &p,
                |module, _| {
                    read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                        .map_err(HostError::from_runtime)
                },
                |s, f, c, v| apply_module_at(&m, &mut w, s, f, c, v, NOW),
            )
            .unwrap();
            assert!(w.writes.is_empty());
            assert_eq!(result["player_edit"]["state"], "rejected");
            let expected = if changed.is_some() {
                "PLAYER_RESOURCE_SNAPSHOT_STALE"
            } else {
                "PLAYER_RESOURCE_MODULE_UNAVAILABLE"
            };
            assert!(result["player_edit"]["error"]
                .as_str()
                .unwrap()
                .starts_with(expected));
            assert_eq!(replay(&root.0, &p).unwrap(), Some(result.clone()));
            assert_eq!(no_read_recovery(&root.0, &p).unwrap(), result);
            crate::player_receipts::assert_no_pending(&root.0).unwrap();
        }
    }

    #[test]
    fn non_current_write_and_recovery_never_read_clock_or_joined_time() {
        use nioh3_runtime::player_resources::read_for_edit;
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params_for(&m, "clan_rank", 3, "9");
        m.reads.borrow_mut().clear();
        m.read_fault.set(Some(ACCOUNT + 0x21280));
        let read = |module, selector: Option<u32>| {
            assert_eq!(selector, Some(3));
            read_for_edit(&m, PlayerBuild::Pc202, module, selector.unwrap())
                .map_err(HostError::from_runtime)
        };
        execute(&root.0, &p, read, |s, f, c, v| {
            let mut writer = Writer::new(&m);
            assert_eq!(
                apply_module_at(&m, &mut writer, s, f, c, v, NOW),
                LiveEditOutcome::Verified
            );
            assert_eq!(writer.writes.len(), 1);
            LiveEditOutcome::Uncertain("lost acknowledgement".into())
        })
        .unwrap();
        m.put(BASE + 0x45c84f8, &ACCOUNT.to_le_bytes());
        let recovered = recover(
            &root.0,
            &p,
            read,
            || panic!("legacy read"),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(recovered["player_edit"]["state"], "verified");
        assert!(m.reads.borrow().iter().all(|&(a, _)| a != ACCOUNT + 0x21280
            && ![0x45c84f8, 0x5a7064, 0x5a7009]
                .into_iter()
                .any(|rva| a == BASE + rva)));
    }

    #[test]
    fn history_reserves_staging_and_final_slots_without_losing_replay_or_fences() {
        // Include both the old writer overrun and a merged profile beyond it.
        assert_eq!(MAX_HISTORY, 8192);
        for count in [2, 3, 4, 5, 6] {
            let root = Scratch::new();
            let m = Memory::fixture();
            let p = params(&m);
            let sealed = json!({"operation_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"});
            let seal_result = no_read_recovery(&root.0, &sealed).unwrap();
            let mut requests = vec![];
            for i in 0..count {
                let mut request = p.clone();
                request["operation_id"] = json!(format!("00000000-0000-4000-8000-{i:012}"));
                let result = execute(
                    &root.0,
                    &request,
                    |module, _| {
                        read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                            .map_err(HostError::from_runtime)
                    },
                    |_, _, _, _| {
                        if i + 1 == count {
                            LiveEditOutcome::Uncertain("lost".into())
                        } else {
                            LiveEditOutcome::Verified
                        }
                    },
                )
                .unwrap();
                requests.push((request, result));
            }
            let pending = &requests.last().unwrap().0;
            let pending_file = path(&root.0, operation_id(pending).unwrap());
            let before = std::fs::read(&pending_file).unwrap();
            std::fs::write(pending_file.with_extension("tmp"), "crash").unwrap();
            std::fs::write(root.0.join(NAMESPACE).join("unrelated.txt"), "keep").unwrap();
            assert_eq!(
                status(&root.0, &json!({})).unwrap()["player_edit"]["operation_id"],
                pending["operation_id"]
            );
            let active = || {
                std::fs::read_dir(root.0.join(NAMESPACE))
                    .unwrap()
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
                    .count()
            };
            assert_eq!(active(), count);
            if count >= 4 {
                // Recovery must still replace a stale temp and persist the
                // existing fence at (or one past) the active limit.
                let observed = read_module_at(&m, NOW, PlayerBuild::Pc202, ResourceModule::Glory)
                    .unwrap()
                    .plan("glory", 0, 101)
                    .unwrap()
                    .0;
                let unresolved = recover(
                    &root.0,
                    pending,
                    |_, _| Ok(observed),
                    || panic!("legacy"),
                    |_, _| Ok(false),
                )
                .unwrap();
                assert_eq!(unresolved["player_edit"]["state"], "uncertain");
                assert_eq!(active(), count);
                assert!(!pending_file.with_extension("tmp").exists());
            }
            {
                let _lock = crate::player_receipts::admission(&root.0).unwrap();
                ResourceHistory::scan(&root.0)
                    .unwrap()
                    .reserve(&root.0, 4)
                    .unwrap();
            }
            assert_eq!(active(), 2);
            assert_eq!(std::fs::read(&pending_file).unwrap(), before);
            assert_eq!(status(&root.0, &sealed).unwrap(), seal_result);
            assert!(replay(&root.0, &sealed).is_err());
            for (request, result) in &requests {
                assert_eq!(replay(&root.0, request).unwrap().as_ref(), Some(result));
                assert_eq!(status(&root.0, request).unwrap(), *result);
            }
            assert_eq!(
                recover(
                    &root.0,
                    pending,
                    |_, _| panic!("expired"),
                    || panic!("legacy"),
                    |_, _| Ok(true)
                )
                .unwrap()["player_edit"]["state"],
                "expired"
            );
            assert!(!pending_file.with_extension("tmp").exists());
            crate::player_receipts::assert_no_pending(&root.0).unwrap();
            assert_eq!(
                execute(
                    &root.0,
                    &p,
                    |module, _| read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                        .map_err(HostError::from_runtime),
                    |_, _, _, _| LiveEditOutcome::Verified
                )
                .unwrap()["player_edit"]["state"],
                "verified"
            );
        }
    }

    #[test]
    fn restored_directory_8192_8193_8194_scans_the_tail_and_archives_across_pages() {
        use crate::player_receipts::{admission, assert_no_pending};
        use std::fs;

        let root = Scratch::new();
        let m = Memory::fixture();
        let mut p = params(&m);
        let id = |i: usize| format!("00000000-0000-4000-8000-{i:012}");
        p["operation_id"] = json!(id(1));
        execute(
            &root.0,
            &p,
            |module, _| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |_, _, _, _| LiveEditOutcome::Verified,
        )
        .unwrap();
        let mut record = load(&path(&root.0, &id(1))).unwrap();
        let tmp = path(&root.0, &id(8194)).with_extension("tmp");
        fs::write(&tmp, b"interrupted").unwrap();
        let sealed = json!({"operation_id":id(8195)});
        let seal_result = no_read_recovery(&root.0, &sealed).unwrap();
        let lock = admission(&root.0).unwrap();
        // Seed a restored directory directly. No per-fixture fsync, native
        // dispatch, or quadratic admission scans while constructing the case.
        for i in 2..=8194 {
            p["operation_id"] = json!(id(i));
            record["operation_id"] = p["operation_id"].clone();
            record["request_digest"] = json!(request_digest(&p));
            fs::write(path(&root.0, &id(i)), record.to_string()).unwrap();
            if i == 8192 || i == 8193 {
                let history = assert_no_pending(&root.0).unwrap();
                assert_eq!(history.active, i);
                assert_eq!(history.oldest.len(), ARCHIVE_PAGE);
            }
        }
        let tail = path(&root.0, &id(8194));
        record["state"] = json!("uncertain");
        fs::write(&tail, record.to_string()).unwrap();
        let pending = fs::read(&tail).unwrap();
        assert!(assert_no_pending(&root.0).is_err());
        assert_eq!(
            status(&root.0, &json!({})).unwrap()["player_edit"]["operation_id"],
            id(8194)
        );
        assert_eq!(fs::read(&tail).unwrap(), pending);
        record["state"] = json!("verified");
        fs::write(&tail, record.to_string()).unwrap();

        let archive = root.0.join(ARCHIVE);
        fs::create_dir_all(&archive).unwrap();
        let collision = archive.join(tail.file_name().unwrap());
        fs::write(&collision, b"keep").unwrap();
        assert!(assert_no_pending(&root.0).is_err());
        assert!(replay(&root.0, &p).is_err());
        assert_eq!(fs::read(&collision).unwrap(), b"keep");
        assert_eq!(load(&tail).unwrap(), record);
        fs::remove_file(collision).unwrap();

        let history = assert_no_pending(&root.0).unwrap();
        assert_eq!(history.active, 8194);
        assert_eq!(history.oldest.len(), ARCHIVE_PAGE);
        history.reserve(&root.0, MAX_HISTORY).unwrap();
        assert_eq!(fs::read_dir(&archive).unwrap().count(), 514);
        assert_eq!(assert_no_pending(&root.0).unwrap().active, 7680);
        assert_eq!(fs::read(&tmp).unwrap(), b"interrupted");
        drop(lock);
        assert_eq!(status(&root.0, &sealed).unwrap(), seal_result);
        assert_eq!(replay(&root.0, &p).unwrap(), Some(public(record)));
        let archived = fs::read_dir(&archive)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let moved = load(&archived).unwrap();
        p["operation_id"] = moved["operation_id"].clone();
        assert_eq!(replay(&root.0, &p).unwrap(), Some(public(moved)));
    }

    #[test]
    fn resource_contract_accepts_real_wire_shapes_and_rejects_contradictions_and_job_swaps() {
        use nioh3_runtime::player_resources::snapshot_at;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts");
        let mut contract = crate::Contract::load(&dir).unwrap();
        let id = "11111111-1111-4111-8111-111111111111";
        let build = PlayerBuild::Pc30101;
        let snapshot = snapshot_at(&Memory::for_build(build), NOW, build)
            .unwrap()
            .json();
        for installed in [false, true] {
            if installed {
                contract.enable_pc30001().unwrap();
            }
            let valid = |result: &Value| {
                contract.response_valid(
                    &json!({"protocol":1,"id":"resource","ok":true,"result":result}),
                )
            };
            assert!(valid(&snapshot));
            for (path, value) in [
                ("/glory/edit_block_reason", json!("mirror_mismatch")),
                ("/glory/editable", json!(false)),
                ("/ingot/ingot_owned", json!(false)),
                (
                    "/clans/clans/0/read_only_reason",
                    json!("tenure_clock_unavailable"),
                ),
                ("/clans/clans/0/tenure", Value::Null),
                ("/clans/clock_reason", json!("clock_pointer_invalid")),
            ] {
                let mut bad = snapshot.clone();
                *bad["player_resources"]["modules"]
                    .pointer_mut(path)
                    .unwrap() = value;
                assert!(!valid(&bad), "{path}");
            }
            for state in ["uncertain", "not_applied"] {
                let status = public(missing(Some(id), state));
                assert!(valid(&status));
                let mut job = json!({"job_id":"b".repeat(32),"sequence":2,"kind":"runtime.player_recover",
                    "state":"completed","result":status,"error":null,"progress":null,"cancellable":false});
                assert_eq!(valid(&job), state == "not_applied");
                job["kind"] = json!("runtime.player_edit");
                assert!(!valid(&job));
                let mut edited = public(missing(Some(id), "verified"));
                edited["player_edit"]["field"] = json!("glory");
                edited["player_edit"]["before"] = json!("100");
                edited["player_edit"]["after"] = json!("101");
                job["result"] = edited;
                assert!(valid(&job));
                job["result"] = json!({"cache_json":"wrong kind"});
                assert!(!valid(&job));
                job["result"] = snapshot.clone();
                assert!(!valid(&job));
            }
            let jade = json!({"owned":false,"quantity":null,"count_a":240,"unlocked":false,"count_b":231,"stat":"257"});
            let mut job = json!({"job_id":"b".repeat(32),"sequence":2,"kind":"save.shura_jade_snapshot",
                "state":"completed","result":{"save_id":"9".repeat(64),"source_sha256":"A".repeat(64),"shura_jade":jade},
                "error":null,"progress":null,"cancellable":false});
            assert!(valid(&job));
            job["kind"] = json!("save.shura_jade_prepare");
            job["result"] = json!({"save_id":"9".repeat(64),"plan_id":"p","kind":"edit","source_sha256":"A".repeat(64),
                "expires_in_seconds":600,"preview":{"shura_jade":{"before":jade,"after":jade,"intent":{"field":"stat","value":"257"}}}});
            assert!(valid(&job));
            job["result"]["preview"] = json!({"other":{}});
            assert!(!valid(&job));
            if installed {
                let presets: Vec<_> = (0..20).map(|i| json!({"index":i,"occupied":false,"level":0,"name":null,"utc_seconds":"0"})).collect();
                let mut index = json!({"loadout_index":{"source_kind":"runtime","source_sha256":null,
                    "snapshot_ref":"a".repeat(64),"build":"3.0.2.0","active":{"level":1,"attributes":[1,1,1,1,1,1,1]},
                    "presets":presets,"coverage":[],"capabilities":["inspect","export"]}});
                assert!(valid(&index));
                index["loadout_index"]["capabilities"] = json!(["inspect", "prepare_equip"]);
                assert!(!valid(&index));
                index["loadout_index"]["source_kind"] = json!("save");
                index["loadout_index"]["source_sha256"] = json!("a".repeat(64));
                assert!(valid(&index));
            }
        }
    }
}
