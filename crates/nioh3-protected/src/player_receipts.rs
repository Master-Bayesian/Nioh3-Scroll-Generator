//! Shared durable receipts for narrowly scoped player edits.
use crate::HostError;
use serde_json::Value;
use std::io::{Read, Write};
use std::path::Path;
fn fail(detail: impl Into<String>) -> HostError {
    HostError::coded("PLAYER_EDIT_REFUSED", detail)
}
#[cfg(any(windows, test))]
pub(crate) fn admission(
    root: &Path,
) -> Result<nioh3_runtime::mutation::native_executor::AdmissionLock, HostError> {
    nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)
}

pub(crate) fn assert_no_pending(root: &Path) -> Result<(), HostError> {
    for namespace in [
        "prestige-points",
        "player-resources",
        crate::shura_jade::NAMESPACE,
        "title-progress",
    ] {
        if pending(root, namespace)?.is_some() {
            if namespace == "title-progress" {
                return Err(HostError::coded(
                    "TITLE_PROGRESS_RECOVERY_REQUIRED",
                    "Check the pending title operation",
                ));
            }
            return Err(fail("Check the previous player edit before another write"));
        }
    }
    Ok(())
}

pub(crate) fn pending(root: &Path, namespace: &str) -> Result<Option<Value>, HostError> {
    let directory = root.join(namespace);
    if !directory
        .try_exists()
        .map_err(|error| fail(error.to_string()))?
    {
        return Ok(None);
    }
    let mut found = None;
    let resources = namespace == crate::player_resources::NAMESPACE;
    let limit = if resources {
        crate::player_resources::MAX_HISTORY + 1
    } else {
        8192
    };
    let mut count = 0;
    for file in std::fs::read_dir(directory).map_err(|error| fail(error.to_string()))? {
        let path = file.map_err(|error| fail(error.to_string()))?.path();
        let receipt = path.extension().is_some_and(|ext| ext == "json");
        // The old resource writer could leave 8,193 committed files. Keep
        // discovery and recovery available while the next admission archives.
        if !resources || receipt {
            count += 1;
            if count > limit {
                return Err(fail("Player edit history exceeds bounds"));
            }
        }
        if receipt {
            let record = load(&path)?;
            if resources {
                crate::player_resources::validate_active(&path, &record)?;
            }
            if namespace == "title-progress" {
                crate::title_progress::validate(&path, &record)?;
            }
            if record["state"] == "uncertain" {
                if !resources && namespace != "title-progress" {
                    return Ok(Some(record));
                }
                if resources && found.is_some() {
                    // Keep discovery useful even for a restored profile with multiple fences.
                    continue;
                }
                if found.replace(record).is_some() {
                    return Err(crate::title_progress::io());
                }
            }
        }
    }
    Ok(found)
}
pub(crate) fn operation_id(params: &Value) -> Result<&str, HostError> {
    let id = params["operation_id"]
        .as_str()
        .ok_or_else(HostError::invalid_request)?;
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit() && !b.is_ascii_uppercase()
            }
        })
    {
        return Err(HostError::invalid_request());
    }
    Ok(id)
}
pub(crate) fn load(path: &Path) -> Result<Value, HostError> {
    let file = std::fs::File::open(path).map_err(|e| fail(e.to_string()))?;
    let mut data = Vec::new();
    file.take(65537)
        .read_to_end(&mut data)
        .map_err(|e| fail(e.to_string()))?;
    if data.len() > 65536 {
        return Err(fail("Oversized player edit receipt"));
    }
    let value: Value = serde_json::from_slice(&data).map_err(|e| fail(e.to_string()))?;
    if !matches!(
        value["state"].as_str(),
        Some("uncertain" | "verified" | "rejected" | "not_applied" | "expired")
    ) || value["operation_id"].as_str().is_none()
        || value["request_digest"].as_str().is_none()
    {
        return Err(fail("Invalid player edit receipt"));
    }
    Ok(value)
}
pub(crate) fn store(root: &Path, namespace: &str, value: &Value) -> Result<(), HostError> {
    store_for_id(root, namespace, operation_id(value)?, value)
}

pub(crate) fn store_for_id(
    root: &Path,
    namespace: &str,
    id: &str,
    value: &Value,
) -> Result<(), HostError> {
    if operation_id(value)? != id {
        return Err(fail("Player edit receipt identity changed"));
    }
    let directory = root.join(namespace);
    std::fs::create_dir_all(&directory).map_err(|e| fail(e.to_string()))?;
    let target = directory.join(format!("{id}.json"));
    let temporary = target.with_extension("tmp");
    // The exclusive admission lock covers every transition. A crash-left temp
    // is replaceable: only a synced/renamed JSON receipt admits a game write.
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| fail(e.to_string()))?;
    if bytes.len() > 65536 {
        return Err(fail("Oversized player edit receipt"));
    }
    if namespace == "title-progress" {
        crate::title_progress::validate(&target, value)?;
        let count = std::fs::read_dir(&directory)
            .map_err(|_| crate::title_progress::io())?
            .take(8193)
            .count();
        let fresh = !target
            .try_exists()
            .map_err(|_| crate::title_progress::io())?;
        let stale = temporary
            .try_exists()
            .map_err(|_| crate::title_progress::io())?;
        if count + usize::from(!stale) + usize::from(fresh) > 8192 {
            return Err(crate::title_progress::io());
        }
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temporary)
        .map_err(|e| fail(e.to_string()))?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| fail(e.to_string()))?;
    drop(file);
    std::fs::rename(temporary, &target).map_err(|e| fail(e.to_string()))?;
    if matches!(
        namespace,
        crate::player_resources::NAMESPACE | crate::player_resources::SEALS
    ) && load(&target)? != *value
    {
        return Err(fail("Resource receipt readback failed"));
    }
    if namespace == "title-progress" && load(&target)? != *value {
        return Err(crate::title_progress::io());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn assert_no_pending_blocks_on_all_four_namespaces_without_clearing() {
        let root = std::env::temp_dir().join(format!(
            "nioh3-player-receipts-union-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        for namespace in [
            "prestige-points",
            "player-resources",
            crate::shura_jade::NAMESPACE,
            "title-progress",
        ] {
            let dir = root.join(namespace);
            std::fs::create_dir_all(&dir).unwrap();
            let id = "11111111-1111-4111-8111-111111111111";
            let receipt = serde_json::json!({
                "operation_id": id,
                "request_digest": "a".repeat(64),
                "state": "uncertain",
            });
            std::fs::write(dir.join(format!("{id}.json")), receipt.to_string()).unwrap();
            let path = dir.join(format!("{id}.json"));
            assert!(
                assert_no_pending(&root).is_err(),
                "must block on {namespace}"
            );
            assert!(path.exists(), "must never silently clear {namespace}");
            std::fs::remove_file(&path).unwrap();
        }
        assert!(assert_no_pending(&root).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }
}
