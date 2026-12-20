//! Public Blood Jade values and durable live edit receipts.
use crate::{player_receipts, HostError};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) const NAMESPACE: &str = "shura-jade";

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
}

pub(crate) fn requested_edit(params: &Value) -> Result<Edit, HostError> {
    let value = params["value"]
        .as_str()
        .filter(|text| {
            !text.is_empty()
                && text.len() <= 20
                && text.bytes().all(|b| b.is_ascii_digit())
                && (*text == "0" || !text.starts_with('0'))
        })
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or_else(HostError::invalid_request)?;
    let small = || u32::try_from(value).map_err(|_| HostError::invalid_request());
    match params["field"].as_str() {
        Some("quantity") => Ok(Edit::Quantity(small()?)),
        Some("count_a") => Ok(Edit::CountA(small()?)),
        Some("count_b") => Ok(Edit::CountB(small()?)),
        Some("stat") => Ok(Edit::Stat(value)),
        _ => Err(HostError::invalid_request()),
    }
}

impl From<Edit> for nioh3_save::shura_jade::Edit {
    fn from(edit: Edit) -> Self {
        match edit {
            Edit::Quantity(n) => Self::Quantity(n),
            Edit::CountA(n) => Self::CountA(n),
            Edit::CountB(n) => Self::CountB(n),
            Edit::Stat(n) => Self::Stat(n),
        }
    }
}

impl From<Edit> for nioh3_runtime::shura_jade::Edit {
    fn from(edit: Edit) -> Self {
        match edit {
            Edit::Quantity(n) => Self::Quantity(n),
            Edit::CountA(n) => Self::CountA(n),
            Edit::CountB(n) => Self::CountB(n),
            Edit::Stat(n) => Self::Stat(n),
        }
    }
}

fn values(
    quantity: Option<u32>,
    count_a: u32,
    unlocked: bool,
    count_b: u32,
    stat: Option<u64>,
) -> Value {
    json!({
        "owned": quantity.is_some(), "quantity": quantity, "count_a": count_a,
        "unlocked": unlocked, "count_b": count_b, "stat": stat.map(|n| n.to_string()),
    })
}

pub(crate) fn save_values(snapshot: nioh3_save::shura_jade::Snapshot) -> Value {
    values(
        snapshot.quantity,
        snapshot.count_a,
        snapshot.unlocked,
        snapshot.count_b,
        snapshot.stat,
    )
}

fn receipt_path(root: &Path, id: &str) -> PathBuf {
    root.join(NAMESPACE).join(format!("{id}.json"))
}

fn public(receipt: Value) -> Value {
    json!({"shura_jade_edit":{
        "operation_id": receipt["operation_id"], "state": receipt["state"],
        "before": receipt["before"], "after": receipt["after"], "error": receipt["error"],
    }})
}

pub(crate) fn status(root: &Path, params: &Value) -> Result<Value, HostError> {
    if params.as_object().is_some_and(|object| object.is_empty()) {
        return Ok(public(
            player_receipts::pending(root, NAMESPACE)?
                .unwrap_or_else(|| json!({"state":"rejected"})),
        ));
    }
    let id = player_receipts::operation_id(params)?;
    let path = receipt_path(root, id);
    if !path
        .try_exists()
        .map_err(|error| HostError::rejected(error.to_string()))?
    {
        return Ok(public(
            json!({"operation_id":id,"state":"rejected","error":"No recorded Blood Jade write"}),
        ));
    }
    Ok(public(player_receipts::load(&path)?))
}

#[cfg(any(windows, test))]
mod live {
    use super::*;
    use nioh3_runtime::{
        character::LiveEditOutcome,
        shura_jade::{Edit, Snapshot},
    };
    use sha2::{Digest, Sha256};

    fn request_digest(params: &Value) -> String {
        format!("{:x}", Sha256::digest(params.to_string()))
    }

    fn public_values(snapshot: &Snapshot) -> Value {
        values(
            snapshot.quantity,
            snapshot.count_a,
            snapshot.unlocked,
            snapshot.count_b,
            Some(snapshot.stat),
        )
    }

    #[cfg(windows)]
    pub(crate) fn snapshot_json(snapshot: Snapshot) -> Value {
        json!({
            "process_id": snapshot.pid, "process_birth": snapshot.birth.to_string(),
            "snapshot_id": snapshot.id(), "shura_jade": public_values(&snapshot),
        })
    }

    pub(crate) fn replay(root: &Path, params: &Value) -> Result<Option<Value>, HostError> {
        let id = player_receipts::operation_id(params)?;
        let path = receipt_path(root, id);
        if !path
            .try_exists()
            .map_err(|error| HostError::rejected(error.to_string()))?
        {
            return Ok(None);
        }
        let receipt = player_receipts::load(&path)?;
        if receipt["request_digest"] != request_digest(params) {
            return Err(HostError::rejected(
                "Operation ID belongs to another Blood Jade request",
            ));
        }
        Ok(Some(public(receipt)))
    }

    pub(crate) fn execute(
        root: &Path,
        params: &Value,
        read: impl FnOnce() -> Result<Snapshot, HostError>,
        write: impl FnOnce(&Snapshot, Edit) -> LiveEditOutcome,
    ) -> Result<Value, HostError> {
        let _lock = player_receipts::admission(root)?;
        if let Some(result) = replay(root, params)? {
            return Ok(result);
        }
        player_receipts::assert_no_pending(root)?;
        let id = player_receipts::operation_id(params)?;
        let edit = requested_edit(params)?.into();
        let before = read()?;
        if params["confirmed"] != true
            || params["process_id"] != before.pid
            || params["process_birth"]
                .as_str()
                .filter(|birth| !birth.starts_with('0'))
                .and_then(|birth| birth.parse::<u64>().ok())
                != Some(before.birth)
            || params["snapshot_id"] != before.id()
        {
            return Err(HostError::rejected(
                "Review Blood Jade again on the current process",
            ));
        }
        let (after, _) = before.plan(edit).map_err(HostError::from_runtime)?;
        let mut receipt = json!({
            "operation_id":id, "state":"uncertain", "request_digest":request_digest(params),
            "process_id":before.pid, "process_birth":before.birth.to_string(),
            "before_id":before.id(), "after_id":after.id(), "before":public_values(&before),
            "after":public_values(&after), "error":null,
        });
        player_receipts::store(root, NAMESPACE, &receipt)?;
        match write(&before, edit) {
            LiveEditOutcome::Verified => receipt["state"] = json!("verified"),
            LiveEditOutcome::Rejected(error) => {
                receipt["state"] = json!("rejected");
                receipt["error"] = json!(error);
            }
            LiveEditOutcome::Uncertain(error) => receipt["error"] = json!(error),
        }
        player_receipts::store(root, NAMESPACE, &receipt)?;
        Ok(public(receipt))
    }

    pub(crate) fn recover(
        root: &Path,
        params: &Value,
        read: impl FnOnce() -> Result<Snapshot, HostError>,
        process_gone: impl FnOnce(u32, u64) -> Result<bool, HostError>,
    ) -> Result<Value, HostError> {
        let _lock = player_receipts::admission(root)?;
        let id = player_receipts::operation_id(params)?;
        let path = receipt_path(root, id);
        if !path
            .try_exists()
            .map_err(|error| HostError::rejected(error.to_string()))?
        {
            return status(root, params);
        }
        let mut receipt = player_receipts::load(&path)?;
        if receipt["state"] != "uncertain" {
            return Ok(public(receipt));
        }
        let pid = receipt["process_id"]
            .as_u64()
            .and_then(|pid| u32::try_from(pid).ok())
            .ok_or_else(HostError::invalid_request)?;
        let birth = receipt["process_birth"]
            .as_str()
            .and_then(|birth| birth.parse::<u64>().ok())
            .ok_or_else(HostError::invalid_request)?;
        if process_gone(pid, birth)? {
            receipt["state"] = json!("expired");
        } else {
            let actual = read()?;
            if (pid, birth) != (actual.pid, actual.birth) {
                return Err(HostError::rejected("Recorded process differs"));
            }
            let actual_id = actual.id();
            if receipt["after_id"] == actual_id {
                receipt["state"] = json!("verified");
            } else if receipt["before_id"] == actual_id {
                receipt["state"] = json!("not_applied");
            }
        }
        player_receipts::store(root, NAMESPACE, &receipt)?;
        Ok(public(receipt))
    }
}

#[cfg(windows)]
pub(crate) use live::{execute, recover, replay, snapshot_json};

#[cfg(test)]
mod tests {
    use super::*;
    use nioh3_runtime::{
        character::LiveEditOutcome,
        player_build::PlayerBuild,
        player_resources::test_fixture::Writer,
        shura_jade::{apply, snapshot, test_fixture::fixture},
    };

    #[test]
    #[allow(clippy::unwrap_used, clippy::panic)]
    fn a_partial_write_remains_fenced_and_recovery_does_not_replay_it() {
        let root = std::env::temp_dir().join(format!("nioh3-shura-receipt-{}", std::process::id()));
        let m = fixture();
        let read = || snapshot(&m, PlayerBuild::Pc30002).map_err(HostError::from_runtime);
        let before = read().unwrap();
        let id = "ab123456-1111-4111-8111-111111111111";
        let request = json!({"operation_id":id,"process_id":before.pid,"process_birth":before.birth.to_string(),
            "snapshot_id":before.id(),"field":"count_a","value":"4660","confirmed":true});
        let response = live::execute(&root, &request, read, |before, edit| {
            let receipt = player_receipts::load(&receipt_path(&root, id)).unwrap();
            assert_eq!(receipt["state"], "uncertain");
            let mut writer = Writer::new(&m);
            writer.fail_at = Some(1);
            apply(&m, &mut writer, before, edit)
        })
        .unwrap();
        assert_eq!(response["shura_jade_edit"]["state"], "uncertain");
        assert!(player_receipts::assert_no_pending(&root).is_err());
        assert_eq!(
            live::execute(
                &root,
                &request,
                || panic!("replay read"),
                |_, _| panic!("replay write")
            )
            .unwrap(),
            response
        );
        let checked =
            live::recover(&root, &json!({"operation_id":id}), read, |_, _| Ok(false)).unwrap();
        assert_eq!(checked, response);
        let expired = live::recover(
            &root,
            &json!({"operation_id":id}),
            || panic!("process exited"),
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(expired["shura_jade_edit"]["state"], "expired");
        assert!(player_receipts::assert_no_pending(&root).is_ok());
        assert!(matches!(
            apply(
                &m,
                &mut Writer::new(&m),
                &before,
                nioh3_runtime::shura_jade::Edit::CountA(4660)
            ),
            LiveEditOutcome::Rejected(_)
        ));
        std::fs::remove_dir_all(root).unwrap();
    }
}
