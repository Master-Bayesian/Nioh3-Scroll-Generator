//! One protected receipt per title write, with a separate native dispatch receipt.

use crate::player_receipts::{load, operation_id};
use crate::HostError;
use serde_json::{json, Value};
#[cfg(windows)]
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const NAMESPACE: &str = "title-progress";
fn refused(detail: impl Into<String>) -> HostError {
    HostError::coded("TITLE_PROGRESS_REFUSED", detail)
}
fn path(root: &Path, id: &str) -> PathBuf {
    root.join(NAMESPACE).join(format!("{id}.json"))
}
fn exists(path: &Path) -> Result<bool, HostError> {
    path.try_exists()
        .map_err(|error| refused(error.to_string()))
}
fn public(record: &Value) -> Value {
    json!({"title_progress_edit":{
        "operation_id":record["operation_id"], "state":record["state"], "title_id":record["title_id"],
        "before":record["before"],"after":record["after"],"acquired":record["acquired"],"error":record["error"],
    }})
}

pub(crate) fn status(root: &Path, params: &Value) -> Result<Value, HostError> {
    let id = if params.as_object().is_some_and(|object| object.is_empty()) {
        let directory = root.join(NAMESPACE);
        if exists(&directory)? {
            for (index, entry) in std::fs::read_dir(directory)
                .map_err(|error| refused(error.to_string()))?
                .enumerate()
            {
                if index >= 8192 {
                    return Err(refused("Title receipt history exceeds bounds"));
                }
                let file = entry.map_err(|error| refused(error.to_string()))?.path();
                if file.extension().is_some_and(|ext| ext == "json") {
                    let record = load(&file)?;
                    if record["state"] == "uncertain" {
                        return Ok(public(&record));
                    }
                }
            }
        }
        None
    } else {
        let id = operation_id(params)?;
        let file = path(root, id);
        if exists(&file)? {
            return Ok(public(&load(&file)?));
        }
        Some(id)
    };
    Ok(public(&json!({"operation_id":id,"state":"rejected"})))
}

#[cfg(windows)]
fn lock(root: &Path) -> Result<nioh3_runtime::mutation::native_executor::AdmissionLock, HostError> {
    nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)
}

#[cfg(windows)]
fn digest(params: &Value) -> String {
    format!("{:x}", Sha256::digest(params.to_string()))
}

#[cfg(windows)]
pub(crate) fn replay(root: &Path, params: &Value) -> Result<Option<Value>, HostError> {
    let id = operation_id(params)?;
    let file = path(root, id);
    if !exists(&file)? {
        return Ok(None);
    }
    let old = load(&file)?;
    if old["request_digest"] != digest(params) {
        return Err(refused("Operation id belongs to another request"));
    }
    Ok(Some(public(&old)))
}

#[cfg(windows)]
pub(crate) fn execute(
    root: &Path,
    params: &Value,
    snapshot: &nioh3_runtime::title_progress::Snapshot,
    dispatch: impl FnOnce(&Value) -> Result<Value, nioh3_runtime::RuntimeError>,
    receipt: impl FnOnce(&str) -> Result<Option<Value>, HostError>,
) -> Result<Value, HostError> {
    let _lock = lock(root)?;
    let id = operation_id(params)?;
    let request_digest = digest(params);
    if let Some(old) = replay(root, params)? {
        return Ok(old);
    }
    crate::player_receipts::assert_no_pending(root)?;
    if params["confirmed"] != true
        || params["snapshot_id"] != snapshot.id()
        || params["process_id"] != snapshot.pid
        || params["process_birth"].as_str() != Some(snapshot.birth.to_string().as_str())
    {
        return Err(refused(
            "Reload and review title progress before applying the edit",
        ));
    }
    let uint = |name: &str| {
        params[name]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(HostError::invalid_request)
    };
    let title_id = uint("title_id")?;
    let target = uint("target")?;
    let title = snapshot
        .prepare(title_id, target)
        .map_err(HostError::from_runtime)?;
    let mut record = json!({
        "operation_id":id, "state":"uncertain", "request_digest":request_digest,
        "process_id":snapshot.pid,"process_birth":snapshot.birth.to_string(),
        "owner":snapshot.owner,"record":snapshot.record,
        "title_id":title_id,"before":title.count.to_string(),"after":target.to_string(),
        "acquired":null,"error":null
    });
    crate::player_receipts::store(root, NAMESPACE, &record)?;
    let result = dispatch(&json!({
        "operation_id":id,"process_creation_time":snapshot.birth.to_string(),"snapshot_id":snapshot.id(),
        "title_id":title_id,"target":target
    }));
    match result {
        Ok(native) => adopt(&mut record, &native),
        Err(error) => {
            record["error"] = json!(error.message());
            // Only a missing native receipt, or an explicitly released
            // pre-write rejection, proves that the request did not dispatch.
            match receipt(id)? {
                Some(native) => adopt(&mut record, &native),
                None => record["state"] = json!("rejected"),
            }
        }
    }
    crate::player_receipts::store(root, NAMESPACE, &record)?;
    Ok(public(&record))
}

#[cfg(windows)]
fn adopt(record: &mut Value, native: &Value) {
    if native["mode"] != "title_progress"
        || native["pid"] != record["process_id"]
        || native["process_creation_time"] != record["process_birth"]
    {
        record["state"] = json!("rejected");
        return;
    }
    if native["released"] != true {
        return;
    }
    if native["title_readback"]["executed"] == true
        && native["title_readback"]["target_matched"] == true
    {
        record["state"] = json!("verified");
        record["acquired"] = native["title_readback"]["acquired"].clone();
        record["error"] = Value::Null;
    } else if native["redirect_count"] == 0 || native["title_readback"]["executed"] == false {
        record["state"] = json!("not_applied");
    }
}

#[cfg(windows)]
pub(crate) fn recover(
    root: &Path,
    params: &Value,
    receipt: impl FnOnce(&str) -> Result<Option<Value>, HostError>,
    same_process: impl FnOnce(u32, u64) -> Result<bool, HostError>,
    read: impl FnOnce() -> Result<nioh3_runtime::title_progress::Snapshot, HostError>,
) -> Result<Value, HostError> {
    let _lock = lock(root)?;
    let id = operation_id(params)?;
    let file = path(root, id);
    if !exists(&file)? {
        return status(root, params);
    }
    let mut record = load(&file)?;
    if record["state"] != "uncertain" {
        return Ok(public(&record));
    }
    let pid = record["process_id"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(HostError::invalid_request)?;
    let birth = record["process_birth"]
        .as_str()
        .and_then(|v| v.parse().ok())
        .ok_or_else(HostError::invalid_request)?;
    if !same_process(pid, birth)? {
        record["state"] = json!("expired");
    } else if let Some(native) = receipt(id)? {
        adopt(&mut record, &native);
        if record["state"] == "uncertain" && native["released"] == true {
            let snapshot = read()?;
            if record["owner"] == snapshot.owner
                && record["record"] == snapshot.record
                && snapshot.pid == pid
                && snapshot.birth == birth
            {
                let id = record["title_id"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(HostError::invalid_request)?;
                let row = snapshot.get(id).map_err(HostError::from_runtime)?;
                let count = row.count.to_string();
                if record["after"].as_str() == Some(count.as_str()) {
                    record["state"] = json!("verified");
                    record["acquired"] = json!(row.acquired);
                    record["error"] = Value::Null;
                } else if record["before"].as_str() == Some(count.as_str()) {
                    record["state"] = json!("not_applied");
                }
            }
        }
    } else {
        record["state"] = json!("not_applied");
    }
    crate::player_receipts::store(root, NAMESPACE, &record)?;
    Ok(public(&record))
}
