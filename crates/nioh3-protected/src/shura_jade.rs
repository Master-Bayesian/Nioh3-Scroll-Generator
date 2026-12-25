//! Public Blood Jade values and durable live edit receipts.
use crate::{player_receipts, HostError};
use nioh3_domain::shura_jade::{GainError, BONUS_PER_TIER, MAX_DELTA, MIN_DELTA, THRESHOLDS};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) const NAMESPACE: &str = "shura-jade";

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
    Gain(u32),
}

#[derive(Clone, Copy)]
enum AbsoluteField {
    Quantity,
    CountA,
    CountB,
    Stat,
}

fn absolute_params(params: &Value) -> Result<(AbsoluteField, &str), HostError> {
    let value = params["value"]
        .as_str()
        .filter(|text| {
            !text.is_empty()
                && text.len() <= 20
                && text.bytes().all(|b| b.is_ascii_digit())
                && (*text == "0" || !text.starts_with('0'))
        })
        .ok_or_else(HostError::invalid_request)?;
    let field = match params["field"].as_str() {
        Some("quantity") => AbsoluteField::Quantity,
        Some("count_a") => AbsoluteField::CountA,
        Some("count_b") => AbsoluteField::CountB,
        Some("stat") => AbsoluteField::Stat,
        _ => return Err(HostError::invalid_request()),
    };
    Ok((field, value))
}

pub(crate) fn requested_edit(params: &Value) -> Result<Edit, HostError> {
    if params["kind"] == "gain" {
        let delta = params["delta"]
            .as_str()
            .filter(|value| {
                !value.starts_with('0') && value.bytes().all(|byte| byte.is_ascii_digit())
            })
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|delta| (MIN_DELTA..=MAX_DELTA).contains(delta))
            .ok_or_else(|| {
                HostError::coded(
                    GainError::DeltaInvalid.code(),
                    GainError::DeltaInvalid.to_string(),
                )
            })?;
        return Ok(Edit::Gain(delta));
    }
    let (field, value) = absolute_params(params)?;
    let overflow = || HostError::coded(GainError::Overflow.code(), GainError::Overflow.to_string());
    let value = value.parse::<u64>().map_err(|_| overflow())?;
    let small = || u32::try_from(value).map_err(|_| overflow());
    match field {
        AbsoluteField::Quantity => Ok(Edit::Quantity(small()?)),
        AbsoluteField::CountA => Ok(Edit::CountA(small()?)),
        AbsoluteField::CountB => Ok(Edit::CountB(small()?)),
        AbsoluteField::Stat => Ok(Edit::Stat(value)),
    }
}

impl Edit {
    pub(crate) fn intent(self) -> Value {
        match self {
            Self::Quantity(n) => json!({"field":"quantity","value":n.to_string()}),
            Self::CountA(n) => json!({"field":"count_a","value":n.to_string()}),
            Self::CountB(n) => json!({"field":"count_b","value":n.to_string()}),
            Self::Stat(n) => json!({"field":"stat","value":n.to_string()}),
            Self::Gain(n) => json!({"kind":"gain","delta":n.to_string()}),
        }
    }
}

impl From<Edit> for nioh3_save::shura_jade::Edit {
    fn from(edit: Edit) -> Self {
        match edit {
            Edit::Quantity(n) => Self::Quantity(n),
            Edit::CountA(n) => Self::CountA(n),
            Edit::CountB(n) => Self::CountB(n),
            Edit::Stat(n) => Self::Stat(n),
            Edit::Gain(n) => Self::Gain(n),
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
            Edit::Gain(n) => Self::Gain(n),
        }
    }
}

fn values(
    quantity: Option<u32>,
    count_a: u32,
    notification_pending: Option<bool>,
    paid: Option<u64>,
    merchant_spent: u32,
    count_b: u32,
    stat: Option<u64>,
) -> Value {
    let tier = THRESHOLDS.partition_point(|&threshold| threshold <= count_b);
    let available = paid
        .and_then(|amount| amount.checked_add(u64::from(merchant_spent)))
        .and_then(|spent| u64::from(count_a).checked_sub(spent));
    json!({
        "owned": quantity.is_some(), "quantity": quantity, "count_a": count_a,
        // Carry the historical key for persisted receipt compatibility.
        "unlocked": notification_pending.unwrap_or(false),
        "notification_pending": notification_pending, "count_b": count_b,
        "stat": stat.map(|n| n.to_string()), "paid": paid,
        "merchant_spent": merchant_spent,
        "available": available,
        "cumulative_tier": tier, "next_threshold": THRESHOLDS.get(tier),
        "attack_bonus": BONUS_PER_TIER as usize * tier.div_ceil(2), "defense_bonus": BONUS_PER_TIER as usize * (tier / 2),
    })
}

pub(crate) fn save_values(snapshot: nioh3_save::shura_jade::Snapshot) -> Value {
    values(
        snapshot.quantity,
        snapshot.count_a,
        snapshot.notification_pending,
        snapshot.paid,
        snapshot.merchant_spent,
        snapshot.count_b,
        snapshot.stat,
    )
}

fn receipt_path(root: &Path, id: &str) -> PathBuf {
    root.join(NAMESPACE).join(format!("{id}.json"))
}

fn public(receipt: Value) -> Value {
    let mut result = json!({"shura_jade_edit":{
        "operation_id": receipt["operation_id"], "state": receipt["state"],
        "before": receipt["before"], "after": receipt["after"], "error": receipt["error"],
    }});
    if let Some(intent) = receipt.get("intent") {
        result["shura_jade_edit"]["intent"] = intent.clone();
    }
    result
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
        mutation::native_abi::hex,
        shura_jade::{Edit, Snapshot, WriteProgress},
    };
    use sha2::{Digest, Sha256};

    fn request_digest(params: &Value) -> String {
        format!("{:x}", Sha256::digest(params.to_string()))
    }

    fn public_values(snapshot: &Snapshot) -> Value {
        values(
            snapshot.quantity,
            snapshot.count_a,
            snapshot.notification_pending,
            snapshot.paid(),
            snapshot.merchant_spent,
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
        write: impl FnOnce(
            &Snapshot,
            Edit,
            &mut dyn FnMut(WriteProgress) -> Result<(), String>,
        ) -> LiveEditOutcome,
    ) -> Result<Value, HostError> {
        let _lock = player_receipts::admission(root)?;
        if let Some(result) = replay(root, params)? {
            return Ok(result);
        }
        player_receipts::assert_no_pending(root)?;
        let id = player_receipts::operation_id(params)?;
        let intent = requested_edit(params)?;
        let edit = intent.into();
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
        let (after, patches) = before.plan(edit).map_err(HostError::from_runtime)?;
        let steps: Vec<_> = patches
            .iter()
            .map(|patch| {
                json!({
                    "field": patch.field.name(),
                    "before_hex": hex(&patch.before),
                    "after_hex": hex(&patch.after),
                })
            })
            .collect();
        let mut receipt = json!({
            "operation_id":id, "state":"uncertain", "request_digest":request_digest(params), "intent":intent.intent(),
            "process_id":before.pid, "process_birth":before.birth.to_string(),
            "before_id":before.id(), "after_id":after.id(), "before":public_values(&before),
            "after":public_values(&after), "error":null,
            "steps":steps, "attempted_count":0, "confirmed_count":0,
        });
        player_receipts::store(root, NAMESPACE, &receipt)?;
        let outcome = write(&before, edit, &mut |progress| {
            let (key, count) = match progress {
                WriteProgress::Attempting(count) => ("attempted_count", count),
                WriteProgress::Confirmed(count) => ("confirmed_count", count),
            };
            let mut updated = receipt.clone();
            updated[key] = json!(count);
            player_receipts::store(root, NAMESPACE, &updated)
                .map_err(|_| "Blood Jade write progress could not be recorded".to_owned())?;
            receipt = updated;
            Ok(())
        });
        match outcome {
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
        shura_jade::{apply, apply_with_progress, snapshot, test_fixture::fixture},
    };

    #[test]
    fn cumulative_progress_depends_only_on_acquired_jade() {
        for (count, tier, next, attack, defense) in [
            (0, 0, Some(1), 0, 0),
            (206, 20, Some(207), 30, 30),
            (207, 21, Some(231), 33, 30),
            (230, 21, Some(231), 33, 30),
            (231, 22, Some(257), 33, 33),
            (256, 22, Some(257), 33, 33),
            (257, 23, Some(285), 36, 33),
            (9998, 99, Some(9999), 150, 147),
            (9999, 100, None, 150, 150),
            (10000, 100, None, 150, 150),
        ] {
            let observed = values(Some(0), 210, Some(false), Some(210), 0, count, Some(257));
            assert_eq!(observed["cumulative_tier"], tier);
            assert_eq!(observed["next_threshold"], json!(next));
            assert_eq!(observed["attack_bonus"], attack);
            assert_eq!(observed["defense_bonus"], defense);
            assert_eq!(observed["stat"], "257");
            assert_eq!(observed["notification_pending"], false);
            assert_eq!(observed["available"], 0);
        }
    }

    #[test]
    #[ignore = "requires a local, already-decoded DLC2 tester fixture"]
    fn decoded_dlc2_shura_jade_fixture_readback() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::var("NIOH3_SHURA_JADE_PLAINTEXT")?;
        let plaintext = std::fs::read(path)?;
        let projection = save_values(nioh3_save::shura_jade::snapshot(&plaintext)?);
        assert_eq!(projection["quantity"], 120);
        assert_eq!(projection["count_a"], 240);
        assert_eq!(projection["paid"], 110);
        assert_eq!(projection["available"], 130);
        assert_eq!(projection["count_b"], 240);
        assert_eq!(projection["stat"], "240");
        assert_eq!(projection["cumulative_tier"], 22);
        assert_eq!(projection["next_threshold"], 257);
        assert_eq!(projection["attack_bonus"], 33);
        assert_eq!(projection["defense_bonus"], 33);
        println!("{projection}");
        Ok(())
    }

    #[test]
    fn missing_spend_and_budget_underflow_remain_distinct() {
        let missing = values(None, 209, None, None, 0, 231, None);
        assert!(missing["paid"].is_null());
        assert_eq!(missing["merchant_spent"], 0);
        assert!(missing["available"].is_null());
        let underflow = values(None, 209, None, Some(210), 0, 231, None);
        assert_eq!(underflow["paid"], 210);
        assert!(underflow["available"].is_null());
        let with_merchant = values(Some(50), 260, Some(false), Some(210), 30, 231, Some(257));
        assert_eq!(with_merchant["paid"], 210);
        assert_eq!(with_merchant["merchant_spent"], 30);
        assert_eq!(with_merchant["available"], 20);
        let merchant_underflow = values(Some(50), 239, Some(false), Some(210), 30, 231, Some(257));
        assert_eq!(merchant_underflow["merchant_spent"], 30);
        assert!(merchant_underflow["available"].is_null());
    }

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
        let response = live::execute(&root, &request, read, |before, edit, record| {
            let receipt = player_receipts::load(&receipt_path(&root, id)).unwrap();
            assert_eq!(receipt["state"], "uncertain");
            let mut writer = Writer::new(&m);
            writer.fail_at = Some(1);
            apply_with_progress(&m, &mut writer, before, edit, record)
        })
        .unwrap();
        assert_eq!(response["shura_jade_edit"]["state"], "uncertain");
        let before_values = &response["shura_jade_edit"]["before"];
        let after_values = &response["shura_jade_edit"]["after"];
        assert_eq!(before_values["paid"], 210);
        assert_eq!(before_values["available"], 50);
        assert_eq!(after_values["available"], 4450);
        assert_eq!(after_values["cumulative_tier"], 22);
        assert_eq!(after_values["notification_pending"], false);
        assert!(player_receipts::assert_no_pending(&root).is_err());
        assert_eq!(
            live::execute(
                &root,
                &request,
                || panic!("replay read"),
                |_, _, _| panic!("replay write")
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

#[cfg(test)]
#[test]
#[allow(clippy::unwrap_used, clippy::panic)]
fn shura_jade_gain_receipt_binds_digest_and_recovers_only_exact_images() {
    use nioh3_runtime::{
        character::LiveEditOutcome,
        player_build::PlayerBuild,
        player_resources::test_fixture::{Writer, OWNER},
        shura_jade::{apply_with_progress, snapshot, test_fixture::fixture},
    };
    let root = std::env::temp_dir().join(format!("nioh3-jade-gain-receipt-{}", std::process::id()));
    for (index, state) in [
        "before",
        "after",
        "acknowledged",
        "count_a",
        "stat",
        "legacy",
    ]
    .into_iter()
    .enumerate()
    {
        let root = root.join(state);
        let memory = fixture();
        let read = || snapshot(&memory, PlayerBuild::Pc30002).map_err(HostError::from_runtime);
        let before = read().unwrap();
        let id = format!("ab123456-1111-4111-8111-{:012}", index);
        let request = json!({"operation_id":id,"process_id":before.pid,"process_birth":before.birth.to_string(),
            "snapshot_id":before.id(),"kind":"gain","delta":"7","confirmed":true});
        let path = receipt_path(&root, &id);
        let fail_at = match state {
            "count_a" => Some(2),
            "stat" => Some(4),
            _ => None,
        };
        let steps = json!([
            {"field":"quantity","before_hex":"19000000","after_hex":"20000000"},
            {"field":"count_a","before_hex":"04010000","after_hex":"0b010000"},
            {"field":"count_b","before_hex":"e7000000","after_hex":"ee000000"},
            {"field":"stat","before_hex":"0101000000000000","after_hex":"0801000000000000"},
            {"field":"notification_pending","before_hex":"00","after_hex":"01"},
        ]);
        let receipt = live::execute(&root, &request, read, |reviewed, edit, record| {
            let durable = player_receipts::load(&path).unwrap();
            assert_eq!(durable["state"], "uncertain");
            assert_eq!(durable["intent"], json!({"kind":"gain","delta":"7"}));
            assert_eq!(durable["before_id"], reviewed.id());
            assert_eq!(durable["after_id"], reviewed.plan(edit).unwrap().0.id());
            assert!(durable["request_digest"].is_string());
            assert_eq!(durable["steps"], steps);
            assert_eq!(durable["attempted_count"], 0);
            assert_eq!(durable["confirmed_count"], 0);
            if matches!(state, "after" | "acknowledged" | "count_a" | "stat") {
                use nioh3_runtime::shura_jade::WriteProgress;
                let mut writer = Writer::new(&memory);
                writer.fail_at = fail_at;
                let outcome =
                    apply_with_progress(&memory, &mut writer, reviewed, edit, &mut |event| {
                        record(event)?;
                        let durable = player_receipts::load(&path).unwrap();
                        assert_eq!(durable["state"], "uncertain");
                        match event {
                            WriteProgress::Attempting(count) => {
                                assert_eq!(durable["attempted_count"], count);
                                assert_eq!(durable["confirmed_count"], count - 1);
                            }
                            WriteProgress::Confirmed(count) => {
                                assert_eq!(durable["attempted_count"], count);
                                assert_eq!(durable["confirmed_count"], count);
                            }
                        }
                        Ok(())
                    });
                if let Some(count) = fail_at {
                    assert_eq!(writer.writes.len(), count);
                    assert!(matches!(outcome, LiveEditOutcome::Uncertain(_)));
                    return outcome;
                }
                assert_eq!(outcome, LiveEditOutcome::Verified);
                if state == "acknowledged" {
                    memory.put(OWNER + 0x5e74, &[0]);
                }
            }
            LiveEditOutcome::Uncertain("Injected interruption".into())
        })
        .unwrap();
        assert_eq!(receipt["shura_jade_edit"]["state"], "uncertain");
        assert!(receipt["shura_jade_edit"].get("steps").is_none());
        let mut durable = player_receipts::load(&path).unwrap();
        assert_eq!(durable["steps"], steps);
        if let Some(count) = fail_at {
            assert_eq!(durable["attempted_count"], count);
            assert_eq!(durable["confirmed_count"], count - 1);
        }
        if state == "legacy" {
            let fields = durable.as_object_mut().unwrap();
            for key in ["steps", "attempted_count", "confirmed_count"] {
                fields.remove(key);
            }
            player_receipts::store(&root, NAMESPACE, &durable).unwrap();
            assert_eq!(player_receipts::load(&path).unwrap(), durable);
        }
        let mut mismatched = request.clone();
        mismatched["delta"] = json!("8");
        assert!(live::execute(
            &root,
            &mismatched,
            || panic!("duplicate read"),
            |_, _, _| panic!("duplicate write")
        )
        .is_err());
        assert_eq!(
            live::execute(
                &root,
                &request,
                || panic!("replay read"),
                |_, _, _| panic!("replay write")
            )
            .unwrap(),
            receipt
        );
        let actual = read().unwrap();
        let recovered =
            live::recover(&root, &json!({"operation_id":id}), read, |_, _| Ok(false)).unwrap();
        let expected = match state {
            "before" | "legacy" => "not_applied",
            "after" => "verified",
            _ => "uncertain",
        };
        assert_eq!(recovered["shura_jade_edit"]["state"], expected);
        assert_eq!(read().unwrap(), actual);
        durable["state"] = json!(expected);
        assert_eq!(player_receipts::load(&path).unwrap(), durable);
        assert_eq!(
            player_receipts::assert_no_pending(&root).is_err(),
            expected == "uncertain"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
