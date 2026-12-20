use crate::{
    pc30001::{lifecycle::DefilementState, Equipment},
    HostError,
};
use nioh3_domain::equipment::SlotRole;
use nioh3_save::character::{
    equipment_batch::*, equipment_is_worn, EQUIPMENT_EFFECT_COUNT, EQUIPMENT_EFFECT_ID_OFFSET,
    EQUIPMENT_EFFECT_STRIDE,
};
use serde_json::{json, Value};

pub fn reject(error: Error) -> HostError {
    HostError::coded(error.code(), error.code())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Selection {
    pub action: Action,
    pub policy: Policy,
    pub targets: Vec<Target>,
}
impl Selection {
    pub fn decode(params: &Value) -> Result<Self, HostError> {
        serde_json::from_value(params.clone()).map_err(|_| HostError::invalid_request())
    }
}

pub fn collection(records: &Records<'_>, pc: &'static Equipment, live: bool) -> Value {
    use crate::pc30001::{long, word};
    let mut items = Vec::new();
    for (target, r) in records.rows() {
        let id = target.item_id;
        let flags = long(r, 0x18);
        let hell = flags & (1 << 20) != 0;
        let stored = target.container == Container::Storehouse;
        // PC3 mode is authoritative even when the legacy type-class word
        // also carries high bits. Accessory status uses the native subtype.
        let class = match pc.r.item(id) {
            Ok(item) => match item[0x182] {
                1 => "melee",
                2 => "ranged",
                3 if nioh3_pc30001::equipment_rules::secondary(item) => "accessory",
                3 => "armor",
                9 => "soul_core",
                _ => "unknown",
            },
            Err(_) => "unknown",
        };
        let defiled = pc.r.item(id).is_ok_and(|t| {
            matches!(
                DefilementState::read(t, flags, r[14]),
                DefilementState::GearMarked { .. } | DefilementState::CorePendingClear
            )
        });
        // Use the held record's adjudicated roles, including tempering and
        // carried affixes. Generation positions are not stable identities.
        let audit = crate::pc30001::lifecycle::adjudicate(pc, r);
        let mut grace = None;
        let mut set = None;
        let mut star = false;
        let mut effects = vec![];
        for index in 0..EQUIPMENT_EFFECT_COUNT {
            let at = EQUIPMENT_EFFECT_ID_OFFSET + index * EQUIPMENT_EFFECT_STRIDE;
            let effect = long(r, at);
            if effect == u32::MAX || effect == 0 || effect == 0xffff0000 {
                continue;
            }
            // Entry +0x0E, relative to the effect ID at entry +4.
            let marked = r[at + 0x0a] & 4 != 0;
            star |= marked;
            match audit.roles.get(index).copied().flatten() {
                Some(SlotRole::Grace) => grace = Some(effect),
                Some(SlotRole::Set) => set = Some(effect),
                Some(SlotRole::Hell | SlotRole::Innate | SlotRole::Random) | None => {}
            }
            effects.push(json!({"effect_id":effect,"value":long(r,at+4),"star":marked}));
        }
        items.push(json!({"container":target.container,"slot":target.slot,"record_ref":target,"item_id":id,"class":class,"level":word(r,6),"plus":word(r,10),"rarity":r[0x30],
 "locked":flags&4!=0,"favorite":flags&0x20000!=0,"equipped":(!stored).then(||equipment_is_worn(r)),"set_bonus_plus":flags&(1<<19)!=0,"hell":hell,"enhanced_skill":word(r,18),"has_star":star,"defiled":defiled,"grace_id":grace,"set_id":set,"legality":audit.verdict(),"effects":effects}));
    }
    json!({"storehouse_available":records.storehouse.is_some(),"storehouse_unavailable_reason":records.storehouse.is_none().then_some(Error::StorehouseUnavailable.code()),"capabilities":{"unlock":true,"lock":!live,"favorite":!live,"unfavorite":!live},"items":items})
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Terminal {
    Rejected,
    Uncertain,
    Verified,
}

#[derive(serde::Serialize)]
pub struct Receipt {
    operation_id: String,
    pub state: Terminal,
    pub verified_unlocked: usize,
    pub remaining_locked: usize,
    pub first_failed_container: Option<&'static str>,
    pub first_failed_slot: Option<usize>,
    pub failure_code: Option<&'static str>,
}
impl Receipt {
    pub fn pending(id: &str, count: usize) -> Self {
        Self {
            operation_id: id.into(),
            state: Terminal::Uncertain,
            verified_unlocked: 0,
            remaining_locked: count,
            first_failed_container: None,
            first_failed_slot: None,
            failure_code: Some(Error::ReviewMismatch.code()),
        }
    }
}
pub struct Journal {
    pub id: String,
    path: std::path::PathBuf,
    digest: String,
}
impl Journal {
    pub fn new(root: &std::path::Path, params: &Value) -> Self {
        use sha2::{Digest, Sha256};
        let id = params["operation_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let path = root
            .join("equipment-batch")
            .join(format!("{:x}", Sha256::digest(id.as_bytes())));
        Self {
            id,
            path,
            digest: format!("{:x}", Sha256::digest(params.to_string())),
        }
    }
    pub fn lookup(&self, check: bool) -> Result<Option<Value>, HostError> {
        for suffix in ["final", "pending"] {
            let bytes = match std::fs::read(self.path.with_extension(suffix)) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err(reject(Error::ReviewMismatch)),
            };
            let Ok(saved) = serde_json::from_slice::<Value>(&bytes) else {
                if suffix == "final" {
                    continue;
                }
                return Err(reject(Error::ReviewMismatch));
            };
            if (check && saved["digest"] != self.digest)
                || saved["receipt"]["operation_id"] != self.id
            {
                return Err(reject(Error::ReviewMismatch));
            }
            return Ok(Some(json!({"equipment_batch":saved["receipt"]})));
        }
        Ok(None)
    }
    fn write(&self, suffix: &str, receipt: &Receipt) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create_new(self.path.with_extension(suffix))?;
        f.write_all(
            json!({"digest":self.digest,"receipt":receipt})
                .to_string()
                .as_bytes(),
        )?;
        f.sync_all()
    }
    pub fn begin(&self, receipt: &Receipt) -> Result<(), HostError> {
        std::fs::create_dir_all(
            self.path
                .parent()
                .ok_or_else(|| reject(Error::ReviewMismatch))?,
        )
        .and_then(|()| self.write("pending", receipt))
        .map_err(|_| reject(Error::ReviewMismatch))
    }
    pub fn finish(&self, receipt: &Receipt) -> Result<Value, HostError> {
        if self.write("final", receipt).is_err() {
            return self
                .lookup(true)?
                .ok_or_else(|| reject(Error::ReviewMismatch));
        }
        Ok(json!({"equipment_batch":receipt}))
    }
}

pub fn require_live_unlock(params: &Value) -> Result<(), HostError> {
    if params["action"] == "unlock" {
        Ok(())
    } else {
        Err(reject(Error::CapabilityUnsupported))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_capabilities_are_enforced_before_process_access() {
        assert!(require_live_unlock(&json!({"action":"unlock"})).is_ok());
        for action in ["lock", "favorite", "unfavorite"] {
            assert_eq!(
                require_live_unlock(&json!({"action":action}))
                    .err()
                    .and_then(|e| e.code),
                Some(Error::CapabilityUnsupported.code())
            );
        }
    }
    #[test]
    fn journal_prevents_replay_after_restart_and_rejects_digest_reuse() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!(
            "nioh3-batch-test-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
        ));
        let params = json!({"operation_id":"fixture","action":"unlock"});
        let journal = Journal::new(&root, &params);
        let mut receipt = Receipt::pending(&journal.id, 2);
        journal.begin(&receipt).map_err(|e| e.message)?;
        assert!(journal.begin(&receipt).is_err());
        let recovered = Journal::new(&root, &params)
            .lookup(true)
            .map_err(|e| e.message)?
            .ok_or("pending receipt missing")?;
        assert_eq!(recovered["equipment_batch"]["state"], "uncertain");
        receipt.state = Terminal::Verified;
        receipt.verified_unlocked = 2;
        receipt.remaining_locked = 0;
        receipt.failure_code = None;
        let result = journal.finish(&receipt).map_err(|e| e.message)?;
        assert_eq!(
            Journal::new(&root, &params)
                .lookup(true)
                .map_err(|e| e.message)?,
            Some(result)
        );
        let conflict = Journal::new(&root, &json!({"operation_id":"fixture","action":"lock"}));
        assert_eq!(
            conflict.lookup(true).err().and_then(|e| e.code),
            Some(Error::ReviewMismatch.code())
        );
        std::fs::remove_dir_all(root).map_err(|e| e.to_string())?;
        Ok(())
    }
}
