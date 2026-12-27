//! Sequential reviewed batches; every native insertion keeps its own receipt.
//!
//! Port of `live_add_batch.LiveAddBatch`. No batch rollback is claimed, a
//! claimed batch is never replayed even after an error, and reconciliation reads
//! the durable child receipts instead of dispatching anything again.

use crate::error::RuntimeError;
use crate::mutation::count::{
    canonical_json, exclusive_json, is_canonical_uuid, new_operation_id, read_json, sha256_hex,
};
use crate::mutation::inventory::CAPACITY;
use crate::mutation::live_add::LiveAddApplication;
use crate::mutation::operations::{LiveAddOperations, OperationSnapshot, OperationState};
use serde_json::{json, Value};
use std::path::Path;

fn rejected(detail: &str) -> RuntimeError {
    RuntimeError::BatchRejected {
        detail: detail.to_string(),
    }
}

/// UI accounting is independent of the transport's terminal state. A durable
/// claim with no final receipt is not proof that an absent child never ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchItem {
    Verified,
    Rejected,
    NotStarted,
    Unresolved,
}

impl BatchItem {
    fn observed(state: OperationState) -> Self {
        match state {
            OperationState::Verified => Self::Verified,
            OperationState::Cancelled
            | OperationState::RejectedBeforeDispatch
            | OperationState::RejectedBeforeInsertion
            | OperationState::RejectedAfterPreview => Self::Rejected,
            OperationState::Uncertain
            | OperationState::Prepared
            | OperationState::PreparingPreview
            | OperationState::PreviewCompleted
            | OperationState::DispatchedUnverified => Self::Unresolved,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::NotStarted => "not_started",
            Self::Unresolved => "unresolved",
        }
    }
}

fn account_items(
    requested: usize,
    children: &[OperationSnapshot],
    claimed: bool,
    receipt: &Value,
    batch_id: &str,
) -> Result<Vec<BatchItem>, RuntimeError> {
    let invalid = || rejected("Inconsistent batch evidence");
    if !(1..=200).contains(&requested)
        || children.len() > requested
        || (!claimed && !children.is_empty())
    {
        return Err(invalid());
    }
    let mut items = Vec::with_capacity(requested);
    let mut ids = std::collections::HashSet::new();
    for child in children {
        // Execution stops at the first unverified child. Never shift a suffix
        // onto another requested index after corruption or incomplete reads.
        if !ids.insert(&child.operation_id)
            || items
                .last()
                .is_some_and(|item| *item != BatchItem::Verified)
        {
            return Err(invalid());
        }
        items.push(BatchItem::observed(child.state));
    }
    let finished = !receipt.is_null();
    if finished {
        let records = receipt["results"].as_array().ok_or_else(invalid)?;
        let coherent = match receipt["state"].as_str() {
            Some("cancelled") => children.is_empty(),
            Some("complete") => {
                children.len() == requested && items.iter().all(|item| *item == BatchItem::Verified)
            }
            Some("partial") => true,
            _ => false,
        };
        if !claimed
            || receipt["batch_id"] != batch_id
            || !coherent
            || records.len() != children.len()
            || records
                .iter()
                .zip(children)
                .any(|(row, child)| row["operation_id"] != child.operation_id)
        {
            return Err(invalid());
        }
    }
    let stopped = items.last() == Some(&BatchItem::Rejected);
    let suffix = if !claimed || finished || stopped {
        BatchItem::NotStarted
    } else {
        BatchItem::Unresolved
    };
    items.resize(requested, suffix);
    Ok(items)
}

/// `live_add_batch.LiveAddBatch`, expressed over the shared application.
pub struct LiveAddBatch;

impl LiveAddBatch {
    /// `application.operations.root / 'batches'`.
    pub fn root(application: &LiveAddApplication) -> std::path::PathBuf {
        application.operations().root().join("batches")
    }

    pub fn directory(
        application: &LiveAddApplication,
        batch_id: &str,
    ) -> Result<std::path::PathBuf, RuntimeError> {
        Self::directory_from_operations(application.operations(), batch_id)
    }

    fn directory_from_operations(
        operations: &LiveAddOperations,
        batch_id: &str,
    ) -> Result<std::path::PathBuf, RuntimeError> {
        if !is_canonical_uuid(batch_id) {
            return Err(rejected("Expected canonical batch UUID"));
        }
        Ok(operations.root().join("batches").join(batch_id))
    }

    /// `LiveAddBatch.prepare`.
    pub fn prepare(
        application: &mut LiveAddApplication,
        candidates: &[Value],
        save_path: &Path,
    ) -> Result<Value, RuntimeError> {
        if candidates.is_empty() || candidates.len() > 200 {
            return Err(rejected("Batch size must be 1-200"));
        }
        let mut ids = Vec::new();
        for candidate in candidates {
            let id = candidate
                .get("candidate_id")
                .and_then(Value::as_str)
                .ok_or_else(|| rejected("Duplicate candidate identity"))?;
            if ids.contains(&id.to_string()) {
                return Err(rejected("Duplicate candidate identity"));
            }
            ids.push(id.to_string());
        }
        for candidate in candidates {
            application.validate_candidate(candidate)?;
        }
        let first = application.prepare(&candidates[0], save_path, None)?;
        if first.count_before + candidates.len() > CAPACITY as usize {
            application.cancel(first.snapshot.operation_id.as_str())?;
            return Err(rejected("Insufficient scroll capacity"));
        }
        let batch_id = new_operation_id()?;
        let resolved = save_path.canonicalize().map_err(|error| RuntimeError::Io {
            path: save_path.display().to_string(),
            detail: error.to_string(),
        })?;
        let plan = json!({
            "batch_id": batch_id,
            "candidates": candidates,
            "save_path": resolved.display().to_string(),
            "first": first.to_json(),
        });
        let digest = sha256_hex(&canonical_json(&plan).into_bytes());
        std::fs::create_dir_all(Self::root(application)).map_err(|error| RuntimeError::Io {
            path: Self::root(application).display().to_string(),
            detail: error.to_string(),
        })?;
        let directory = Self::directory(application, &batch_id)?;
        std::fs::create_dir(&directory).map_err(|error| RuntimeError::Io {
            path: directory.display().to_string(),
            detail: error.to_string(),
        })?;
        exclusive_json(
            &directory.join("plan.json"),
            &json!({"plan": plan, "digest": digest}),
        )?;
        Ok(json!({
            "batch_id": batch_id,
            "plan_digest": digest,
            "count": candidates.len(),
            "state": "prepared",
        }))
    }

    /// `LiveAddBatch.execute`.
    ///
    /// `cancelled` is checked between items only; a claimed batch is never
    /// replayed, and the durable claim is the cross-process replay guard.
    pub fn execute(
        application: &mut LiveAddApplication,
        batch_id: &str,
        plan_digest: &str,
        cancelled: &mut dyn FnMut() -> bool,
        progress: &mut dyn FnMut(Value),
    ) -> Result<Value, RuntimeError> {
        let directory = Self::directory(application, batch_id)?;
        let stored = read_json(&directory.join("plan.json"))?;
        let plan = stored
            .get("plan")
            .cloned()
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        if stored.get("digest").and_then(Value::as_str) != Some(plan_digest)
            || sha256_hex(&canonical_json(&plan).into_bytes()) != plan_digest
        {
            return Err(rejected("Batch review digest differs"));
        }
        exclusive_json(
            &directory.join("claim.json"),
            &json!({"digest": plan_digest}),
        )?;
        let candidates = plan
            .get("candidates")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        let first = plan
            .get("first")
            .cloned()
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        let save_path = plan
            .get("save_path")
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        progress(json!({"completed": 0, "total": candidates.len()}));
        let mut results: Vec<OperationSnapshot> = Vec::new();
        let mut previous: Option<String> = None;
        for (index, candidate) in candidates.iter().enumerate() {
            if cancelled() {
                if index == 0 {
                    let first_id = first
                        .get("operation_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| rejected("Batch review digest differs"))?;
                    application.cancel(first_id)?;
                }
                break;
            }
            let mut child = if index == 0 {
                first.clone()
            } else {
                application
                    .prepare(candidate, Path::new(save_path), previous.as_deref())?
                    .to_json()
            };
            let ids = |child: &Value| -> Result<(String, String), RuntimeError> {
                Ok((
                    child
                        .get("operation_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| rejected("Batch review digest differs"))?
                        .to_string(),
                    child
                        .get("plan_digest")
                        .and_then(Value::as_str)
                        .ok_or_else(|| rejected("Batch review digest differs"))?
                        .to_string(),
                ))
            };
            let child_path = directory.join(format!("child-{index:03}.json"));
            exclusive_json(&child_path, &child)?;
            let (mut operation_id, mut child_digest) = ids(&child)?;
            let result = match application.execute_batch_child(&operation_id, &child_digest) {
                // Only inventory drift may refresh the first child. Both the
                // expiring observation and the fresh read must match its owner.
                Err(RuntimeError::LiveAddPlanExpired) if index == 0 => {
                    child = application
                        .refresh_batch_first(
                            candidate,
                            Path::new(save_path),
                            &operation_id,
                            &child_digest,
                        )?
                        .to_json();
                    let staged = child_path.with_extension("json.staged");
                    let _ = std::fs::remove_file(&staged);
                    exclusive_json(&staged, &child)?;
                    std::fs::rename(&staged, &child_path).map_err(|error| RuntimeError::Io {
                        path: child_path.display().to_string(),
                        detail: error.to_string(),
                    })?;
                    (operation_id, child_digest) = ids(&child)?;
                    application.execute_batch_child(&operation_id, &child_digest)?
                }
                other => other?,
            };
            let verified = result.state == OperationState::Verified;
            results.push(result);
            progress(json!({
                "completed": results
                    .iter()
                    .filter(|result| result.state == OperationState::Verified)
                    .count(),
                "total": candidates.len(),
            }));
            if !verified {
                break;
            }
            previous = Some(operation_id);
        }
        let verified_count = results
            .iter()
            .filter(|result| result.state == OperationState::Verified)
            .count();
        let complete = results.len() == candidates.len() && verified_count == candidates.len();
        let receipt = json!({
            "batch_id": batch_id,
            "state": if complete { "complete" } else { "partial" },
            "verified_count": verified_count,
            "results": results
                .iter()
                .map(OperationSnapshot::to_json)
                .collect::<Vec<_>>(),
        });
        exclusive_json(&directory.join("receipt.json"), &receipt)?;
        Ok(receipt)
    }

    /// `LiveAddBatch.cancel`.
    pub fn cancel(
        application: &mut LiveAddApplication,
        batch_id: &str,
    ) -> Result<Value, RuntimeError> {
        Self::cancel_from_operations(application.operations(), batch_id)
    }

    /// Cancel through the same exclusive batch and child claims without a native adapter.
    pub fn cancel_from_operations(
        operations: &LiveAddOperations,
        batch_id: &str,
    ) -> Result<Value, RuntimeError> {
        let directory = Self::directory_from_operations(operations, batch_id)?;
        let stored = read_json(&directory.join("plan.json"))?;
        let digest = stored
            .get("digest")
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Batch review digest differs"))?
            .to_string();
        exclusive_json(
            &directory.join("claim.json"),
            &json!({"digest": digest, "cancelled": true}),
        )?;
        let first_id = stored
            .get("plan")
            .and_then(|plan| plan.get("first"))
            .and_then(|first| first.get("operation_id"))
            .and_then(Value::as_str)
            .ok_or_else(|| rejected("Batch review digest differs"))?
            .to_string();
        operations.cancel(&first_id)?;
        exclusive_json(
            &directory.join("receipt.json"),
            &json!({
                "batch_id": batch_id,
                "state": "cancelled",
                "verified_count": 0,
                "results": [],
            }),
        )?;
        Self::status_from_operations(operations, batch_id)
    }

    /// `LiveAddBatch.status`: reconciliation only, never a replay.
    pub fn status(application: &LiveAddApplication, batch_id: &str) -> Result<Value, RuntimeError> {
        Self::status_from_operations(application.operations(), batch_id)
    }

    /// Reconcile only durable journals; no process or generation resources are needed.
    pub fn status_from_operations(
        operations: &LiveAddOperations,
        batch_id: &str,
    ) -> Result<Value, RuntimeError> {
        let directory = Self::directory_from_operations(operations, batch_id)?;
        let stored = read_json(&directory.join("plan.json"))?;
        let plan = stored
            .get("plan")
            .cloned()
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        if plan["batch_id"] != batch_id
            || stored["digest"] != sha256_hex(&canonical_json(&plan).into_bytes())
        {
            return Err(rejected("Batch review digest differs"));
        }
        let mut children: Vec<OperationSnapshot> = Vec::new();
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
            .map_err(|error| RuntimeError::Io {
                path: directory.display().to_string(),
                detail: error.to_string(),
            })?
            .map(|entry| entry.map(|value| value.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| RuntimeError::Io {
                path: directory.display().to_string(),
                detail: error.to_string(),
            })?
            .into_iter()
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("child-") && name.ends_with(".json"))
            })
            .collect();
        paths.sort();
        for (index, path) in paths.into_iter().enumerate() {
            if path != directory.join(format!("child-{index:03}.json")) {
                return Err(rejected("Missing or unordered batch child"));
            }
            let child = read_json(&path)?;
            let operation_id = child
                .get("operation_id")
                .and_then(Value::as_str)
                .ok_or_else(|| rejected("Batch review digest differs"))?;
            let snapshot = operations.snapshot(operation_id)?;
            if let Some(digest) = child.get("plan_digest") {
                if digest != &snapshot.plan_digest {
                    return Err(rejected("Batch child digest differs"));
                }
            }
            children.push(snapshot);
        }
        let receipt_path = directory.join("receipt.json");
        let receipt = if receipt_path
            .try_exists()
            .map_err(|error| RuntimeError::Io {
                path: receipt_path.display().to_string(),
                detail: error.to_string(),
            })? {
            read_json(&receipt_path)?
        } else {
            Value::Null
        };
        let claim_path = directory.join("claim.json");
        let claimed = claim_path.try_exists().map_err(|error| RuntimeError::Io {
            path: claim_path.display().to_string(),
            detail: error.to_string(),
        })?;
        if claimed && read_json(&claim_path)?["digest"] != stored["digest"] {
            return Err(rejected("Batch claim digest differs"));
        }
        let requested = plan
            .get("candidates")
            .and_then(Value::as_array)
            .map(Vec::len)
            .ok_or_else(|| rejected("Batch review digest differs"))?;
        let items = account_items(requested, &children, claimed, &receipt, batch_id)?;
        let mut state = receipt
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("prepared")
            .to_string();
        if claimed && receipt.is_null() {
            // A child plan can exist before its journal entry is written. No
            // recorded child is insufficient evidence to clear uncertainty.
            if children.is_empty()
                || children
                    .iter()
                    .any(|child| child.state == OperationState::Uncertain)
            {
                state = "uncertain".to_string();
            } else if children.len() == requested
                && children
                    .iter()
                    .all(|child| child.state == OperationState::Verified)
            {
                state = "complete".to_string();
            } else {
                state = "partial".to_string();
            }
        }
        Ok(json!({
            "batch_id": batch_id,
            "plan_digest": stored.get("digest").cloned().unwrap_or(Value::Null),
            "state": state,
            "claimed": claimed,
            "requested_count": requested,
            "item_states": items.iter().map(|item| item.as_str()).collect::<Vec<_>>(),
            "children": children
                .iter()
                .map(OperationSnapshot::to_json)
                .collect::<Vec<_>>(),
        }))
    }
}

#[cfg(test)]
mod accounting {
    use super::*;

    fn child(id: usize, state: OperationState) -> OperationSnapshot {
        OperationSnapshot {
            operation_id: format!("20000000-0000-4000-8000-{id:012}"),
            plan_digest: "a".repeat(64),
            state,
            can_dispatch: false,
            can_cancel: false,
            receipt: None,
        }
    }

    #[test]
    fn cancellation_never_converts_a_suffix_to_dispatch() -> Result<(), RuntimeError> {
        for size in [1, 3, 200] {
            for completed in 0..=size {
                let children = (0..completed)
                    .map(|i| child(i, OperationState::Verified))
                    .collect::<Vec<_>>();
                let receipt = json!({
                    "state": if completed == size {"complete"} else {"partial"},
                    "batch_id": "test",
                    "results": children.iter().map(OperationSnapshot::to_json).collect::<Vec<_>>(),
                });
                let items = account_items(size, &children, true, &receipt, "test")?;
                assert_eq!(items.len(), size);
                assert!(items[..completed]
                    .iter()
                    .all(|item| *item == BatchItem::Verified));
                assert!(items[completed..]
                    .iter()
                    .all(|item| *item == BatchItem::NotStarted));
                let interrupted = account_items(size, &children, true, &Value::Null, "test")?;
                assert!(interrupted[completed..]
                    .iter()
                    .all(|item| *item == BatchItem::Unresolved));
            }
        }
        Ok(())
    }

    #[test]
    fn only_proven_refusals_stop_the_batch_before_the_next_child() -> Result<(), RuntimeError> {
        use BatchItem::{NotStarted, Rejected, Unresolved, Verified};
        for state in [
            OperationState::RejectedBeforeDispatch,
            OperationState::RejectedBeforeInsertion,
            OperationState::RejectedAfterPreview,
            OperationState::Cancelled,
        ] {
            let children = [child(0, OperationState::Verified), child(1, state)];
            assert_eq!(
                account_items(3, &children, true, &Value::Null, "test")?,
                [Verified, Rejected, NotStarted]
            );
        }
        for state in [
            OperationState::Prepared,
            OperationState::Uncertain,
            OperationState::PreparingPreview,
            OperationState::PreviewCompleted,
            OperationState::DispatchedUnverified,
        ] {
            let pending = [child(0, state)];
            assert_eq!(
                account_items(2, &pending, true, &Value::Null, "test")?,
                [Unresolved, Unresolved]
            );
            let receipt =
                json!({"state":"partial","batch_id":"test","results":[pending[0].to_json()]});
            assert_eq!(
                account_items(2, &pending, true, &receipt, "test")?,
                [Unresolved, NotStarted]
            );
        }
        Ok(())
    }

    #[test]
    fn inconsistent_evidence_never_enables_a_retry() {
        let v = child(0, OperationState::Verified);
        let pending = child(1, OperationState::Uncertain);
        assert!(account_items(3, &[v.clone(), v.clone()], true, &Value::Null, "test").is_err());
        assert!(account_items(3, &[pending, v.clone()], true, &Value::Null, "test").is_err());
        let receipt = json!({"state":"partial","batch_id":"test","results":[]});
        assert!(account_items(3, &[v], true, &receipt, "test").is_err());
        assert!(account_items(3, &[], false, &receipt, "test").is_err());
        assert!(account_items(3, &[], true, &receipt, "another").is_err());
        assert!(account_items(201, &[], true, &receipt, "test").is_err());
    }
}
