use serde_json::Value;
use std::{
    collections::VecDeque,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const LOG_FILE_LIMIT: u64 = 4 * 1024 * 1024;
const LOG_ARCHIVE_COUNT: usize = 4;
static LOG_LOCK: Mutex<()> = Mutex::new(());
// One bounded capsule for the first actionable failure of this app session.
// Persistent operation/native receipts remain the restart recovery authority.
static SESSION_LOG: SessionLog = SessionLog {
    first: Mutex::new(Vec::new()),
};

// Independent app sessions must not evict each other when exercised in one process.
#[derive(Default)]
pub(super) struct SessionLog {
    first: Mutex<Vec<(PathBuf, String)>>,
}

pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
    file.write_all(value.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(temporary, path).map_err(|e| e.to_string())
}

fn rotate(directory: &Path) -> std::io::Result<()> {
    for index in (1..=LOG_ARCHIVE_COUNT).rev() {
        let source = directory.join(if index == 1 {
            "desktop.log".to_owned()
        } else {
            format!("desktop.{}.log", index - 1)
        });
        let target = directory.join(format!("desktop.{index}.log"));
        if index == LOG_ARCHIVE_COUNT && target.exists() {
            std::fs::remove_file(&target)?;
        }
        if source.exists() {
            std::fs::rename(source, target)?;
        }
    }
    Ok(())
}

fn append_line(directory: &Path, line: &str) -> std::io::Result<()> {
    let path = directory.join("desktop.log");
    // Include the LF in the file rotation budget.
    let size = match std::fs::metadata(&path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e),
    };
    if size.saturating_add(line.len() as u64) > LOG_FILE_LIMIT {
        rotate(directory)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(line.as_bytes())
}

const LINE_LIMIT: usize = 299; // Excludes the trailing LF.
const TIMESTAMP_BYTES: usize = 24;

pub(crate) fn safe_code(error: &str) -> Option<&str> {
    let code = error.split(':').next()?;
    matches!(
        code,
        "AFFIX_BOUNDS"
            | "AFFIX_BUSY"
            | "AFFIX_PREVIEW"
            | "AFFIX_QUERY_INVALID"
            | "AFFIX_WORKER_FAILED"
            | "BROKER_FAILED"
            | "CATALOG_UNAVAILABLE"
            | "CONTRACT_MISMATCH"
            | "COMPATIBILITY_FEATURE_UNSUPPORTED"
            | "CURSOR_STALE"
            | "EQUIPMENT_ADDITION_RESULT_EXPECTED"
            | "EQUIPMENT_BACKUP_SOURCE_REQUIRED"
            | "EQUIPMENT_INVENTORY_FULL"
            | "EQUIPMENT_ADD_PENDING"
            | "EQUIPMENT_ADD_NATIVE_PENDING"
            | "EQUIPMENT_ADD_BUSY"
            | "EQUIPMENT_ADD_BUILD"
            | "EQUIPMENT_ADD_PREVIEW_CHANGED"
            | "EQUIPMENT_ADD_SOURCE_CHANGED"
            | "EQUIPMENT_ADD_BACKUP_CHANGED"
            | "EQUIPMENT_ADD_CHECKPOINT"
            | "EQUIPMENT_ADD_INVENTORY_CHANGED"
            | "EQUIPMENT_ADD_SKILL_UNVERIFIED"
            | "EQUIPMENT_ADD_UNCERTAIN"
            | "EQUIPMENT_ADD_UNVERIFIED"
            | "EQUIPMENT_ADD_REJECTED"
            | "EXPORTED_LOADOUT_NOT_FOUND"
            | "FILE_VERSION_UNREADABLE"
            | "FRAME_TOO_LARGE"
            | "GAME_EXECUTABLE_AMBIGUOUS"
            | "GAME_EXECUTABLE_INVALID"
            | "GAME_EXECUTABLE_NOT_FOUND"
            | "GAME_EXECUTABLE_SELECTION_INVALID"
            | "GAME_EXECUTABLE_UNREADABLE"
            | "GAME_EXECUTABLE_UNSUPPORTED"
            | "GAME_INSTALL_CONFIG_INVALID"
            | "GAME_INSTALL_INSPECTION_FAILED"
            | "GAME_RUNNING"
            | "GAME_RUNNING_CLOSE_REQUIRED"
            | "GAME_VERSION_MALFORMED"
            | "GAME_VERSION_MISMATCH"
            | "GAME_VERSION_UNAVAILABLE"
            | "GAME_VERSION_UNREADABLE"
            | "GAME_VERSION_UNSUPPORTED"
            | "GAME_VERSION_UNSUPPORTED_PLATFORM"
            | "HANDSHAKE_REQUIRED"
            | "INVALID_BUDGET"
            | "INVALID_FRAME_SIZE"
            | "INVALID_LOADOUT_EXPORT"
            | "INVALID_LOADOUT_RESULT"
            | "INVALID_REQUEST"
            | "INVALID_ROLE"
            | "INVALID_TITLE_PROGRESS_RESULT"
            | "INVALID_WORKER_RESPONSE"
            | "JADE_BUDGET_UNDERFLOW"
            | "JADE_GAIN_DELTA_INVALID"
            | "JADE_HELD_CAPACITY"
            | "JADE_LEDGER_UNAVAILABLE"
            | "JADE_NOTIFICATION_UNAVAILABLE"
            | "JADE_OVERFLOW"
            | "JADE_READ_DENIED"
            | "JADE_STACK_ABSENT"
            | "JADE_STAT_UNAVAILABLE"
            | "JOB_OBSERVE_FAILED"
            | "LOADOUT_AMBIGUOUS"
            | "LOADOUT_CAPACITY"
            | "LOADOUT_COVERAGE_INCOMPLETE"
            | "LOADOUT_EQUIP_INCOMPATIBLE"
            | "LOADOUT_EQUIP_NO_CHANGES"
            | "LOADOUT_EXPORT_FAILED"
            | "LOADOUT_FAILED"
            | "LOADOUT_FIELD"
            | "LOADOUT_ITEM_IN_STORAGE"
            | "LOADOUT_LAYOUT"
            | "LOADOUT_MISSING_ITEMS"
            | "LOADOUT_OPT_ACTOR"
            | "LOADOUT_OPT_ITEM"
            | "LOADOUT_OPT_GROWTH"
            | "LOADOUT_OPT_EFFECT"
            | "LOADOUT_OPT_REPLAY"
            | "LOADOUT_OPT_ACTION"
            | "LOADOUT_OPT_MOTIONS"
            | "LOADOUT_OPT_ACTIVE"
            | "LOADOUT_OPT_ALIAS"
            | "LOADOUT_OPT_BANKS"
            | "LOADOUT_OPT_CATALOG"
            | "LOADOUT_OPT_GAME"
            | "LOADOUT_OPT_LAYOUT"
            | "LOADOUT_OPT_LINKS"
            | "LOADOUT_OPT_POOL"
            | "LOADOUT_OPT_RECORD"
            | "LOADOUT_OPT_REVISION"
            | "LOADOUT_OPT_ROLE"
            | "LOADOUT_OPT_SEARCH"
            | "LOADOUT_OPT_SELECTION"
            | "LOADOUT_OPT_STAGE"
            | "LOADOUT_OPT_TABLES"
            | "LOADOUT_READ_CONTEXT"
            | "LOADOUT_READ_INSTALL"
            | "LOADOUT_PACKAGE"
            | "LOADOUT_PRESET_FULL"
            | "LOADOUT_PRESET_NAME_INVALID"
            | "LOADOUT_PRESET_OCCUPIED"
            | "LOADOUT_REFERENCE"
            | "LOADOUT_REVEAL_FAILED"
            | "LOADOUT_STALE"
            | "LOADOUT_UNSUPPORTED"
            | "OFFLINE_WORKER_CLOSED"
            | "OPERATION_FAILED"
            | "OPERATION_REJECTED"
            | "PACKAGE_VERIFICATION_FAILED"
            | "PC30001_INVALID_DATA"
            | "PC30001_SOURCE_MISSING"
            | "PLAYER_RESOURCE_AMBIGUOUS_PROCESS"
            | "PLAYER_RESOURCE_CHARACTER_UNLOADED"
            | "PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE"
            | "PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH"
            | "PLAYER_RESOURCE_CLAN_RECORD_MISSING"
            | "PLAYER_RESOURCE_CLAN_TENURE_BLOCKS_RANK"
            | "PLAYER_RESOURCE_GLORY_DESYNC"
            | "PLAYER_RESOURCE_INGOT_ABSENT"
            | "PLAYER_RESOURCE_INGOT_UNAVAILABLE"
            | "PLAYER_RESOURCE_LAYOUT_UNAVAILABLE"
            | "PLAYER_RESOURCE_MODULE_UNAVAILABLE"
            | "PLAYER_RESOURCE_NO_CHANGE"
            | "PLAYER_RESOURCE_OPEN_DENIED"
            | "PLAYER_RESOURCE_PROCESS_ABSENT"
            | "PLAYER_RESOURCE_REFUSED"
            | "PLAYER_RESOURCE_SNAPSHOT_STALE"
            | "SCROLL_ENCOUNTER_INVALID"
            | "SCROLL_ENCOUNTER_UNSUPPORTED"
            | "SCROLL_TERRAIN_LOCKED"
            | "PLAYER_RESOURCE_UNSUPPORTED"
            | "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
            | "PLAYER_UNAVAILABLE"
            | "PRESTIGE_CHARACTER_UNLOADED"
            | "PRESTIGE_RECOVERY_REQUIRED"
            | "PRESTIGE_REFUSED"
            | "PRESTIGE_STALE"
            | "PRESTIGE_STATE_INVALID"
            | "PRESTIGE_UNSUPPORTED"
            | "PRIVATE_OPERATION_JOB"
            | "READ_FAILED"
            | "REQUEST_REJECTED"
            | "RESET_WORKER_BUSY"
            | "RESOURCE_MISMATCH"
            | "RUST_PROTECTED_WORKER_MISSING"
            | "RUST_WORKER_CHANGED"
            | "RUST_WORKER_MISSING"
            | "SAVE_ACTIVE_REFERENCE"
            | "SAVE_BACKUP_REQUIRED"
            | "SAVE_COMMIT_UNCERTAIN"
            | "SAVE_LOCKED"
            | "SAVE_PLAN_EXPIRED"
            | "SAVE_PLAN_IDENTITY_MISMATCH"
            | "SAVE_PLAN_MISMATCH"
            | "SAVE_PRE_INTENT_REFUSED"
            | "SAVE_UNREADABLE"
            | "SAVE_VIEW_STALE"
            | "SEARCH_FAILED"
            | "SEARCH_INVALID_REQUEST"
            | "SOURCE_STALE"
            | "TITLE_PROGRESS_CANCELLED"
            | "TITLE_PROGRESS_DISPATCH_UNCERTAIN"
            | "TITLE_PROGRESS_GATE_UNVERIFIED"
            | "TITLE_PROGRESS_IDLE_TIMEOUT"
            | "TITLE_PROGRESS_ID_CONFLICT"
            | "TITLE_PROGRESS_MODE_BLOCKED"
            | "TITLE_PROGRESS_NOT_INCREASING"
            | "TITLE_PROGRESS_OWNER_PENDING"
            | "TITLE_PROGRESS_READBACK_MISMATCH"
            | "TITLE_PROGRESS_READ_ONLY"
            | "TITLE_PROGRESS_RECEIPT_IO"
            | "TITLE_PROGRESS_RECOVERY_REQUIRED"
            | "TITLE_PROGRESS_REFUSED"
            | "TITLE_PROGRESS_REWARD_INVALID"
            | "TITLE_PROGRESS_STALE"
            | "TITLE_PROGRESS_TARGET_LIMIT"
            | "TITLE_PROGRESS_UNAVAILABLE"
            | "TITLE_PROGRESS_UNSUPPORTED"
            | "TOO_MANY_REQUESTS"
            | "UNEXPECTED_RESPONSE_ID"
            | "UNSUPPORTED_EXECUTABLE_VERSION"
            | "UNSUPPORTED_GAME_VERSION"
            | "UPDATE_ARCHIVE_INVALID"
            | "UPDATE_ASSET_INVALID"
            | "UPDATE_ASSET_ORIGIN_INVALID"
            | "UPDATE_CANDIDATE_CHANGED"
            | "UPDATE_CHANNEL_MISMATCH"
            | "UPDATE_DISK_FULL"
            | "UPDATE_FILE_DENIED"
            | "UPDATE_FILE_FAILED"
            | "UPDATE_HASH_MISMATCH"
            | "UPDATE_INSTALL_FAILED"
            | "UPDATE_KEY_INVALID"
            | "UPDATE_MANIFEST_INVALID"
            | "UPDATE_NETWORK_INTERRUPTED"
            | "UPDATE_NETWORK_TIMEOUT"
            | "UPDATE_NETWORK_UNREACHABLE"
            | "UPDATE_NOT_READY"
            | "UPDATE_ORIGIN_INVALID"
            | "UPDATE_PACKAGE_INVALID"
            | "UPDATE_PROFILE_INVALID"
            | "UPDATE_RATE_LIMITED"
            | "UPDATE_RESPONSE_INVALID"
            | "UPDATE_RESPONSE_TOO_LARGE"
            | "UPDATE_SERVER_REFUSED"
            | "UPDATE_SIGNATURE_INVALID"
            | "UPDATE_STAGE_CHANGED"
            | "UPDATE_STAGE_EXISTS"
            | "UPDATE_STAGE_INVALID"
            | "UPDATE_TARGET_INVALID"
            | "UPDATE_TOO_LARGE"
            | "UPDATE_TOO_MANY_FILES"
            | "UPDATE_VERSION_MISMATCH"
            | "VISUAL_ADDON_INVALID"
            | "VISUAL_ADDON_RELEASE_UNAVAILABLE"
            | "VISUAL_ADDON_REQUIRED"
            | "VISUAL_CONFIRM_ADDON"
            | "VISUAL_CONFIRM_DXGI"
            | "VISUAL_DOWNLOAD_INVALID"
            | "VISUAL_FILES_CHANGED"
            | "VISUAL_FILE_INVALID"
            | "VISUAL_GAME_DIR_REQUIRED"
            | "VISUAL_GAME_STATE_UNKNOWN"
            | "VISUAL_HASH_MISMATCH"
            | "VISUAL_IO_FAILED"
            | "VISUAL_LOADER_CONFLICT"
            | "VISUAL_NETWORK_FAILED"
            | "VISUAL_OTHER_ADDONS_CONSENT"
            | "VISUAL_RECOVERY_REQUIRED"
            | "VISUAL_REQUEST_INVALID"
            | "VISUAL_RESHADE_ARCHIVE_INVALID"
            | "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE"
            | "VISUAL_RESHADE_INVALID"
            | "VISUAL_RESHADE_REQUIRED"
            | "VISUAL_RESHADE_STANDARD_UNSUPPORTED"
            | "VISUAL_SETTINGS_INVALID"
            | "WORKER_BACKEND_ESCAPES_PACKAGE"
            | "WORKER_BACKEND_MALFORMED"
            | "WORKER_BACKEND_MISSING"
            | "WORKER_BACKEND_RESOURCE_MISSING"
            | "WORKER_BACKEND_ROLE_BINARY"
            | "WORKER_BACKEND_ROLE_MISSING"
            | "WORKER_BACKEND_ROLE_NOT_PACKAGED"
            | "WORKER_BACKEND_ROOTS_DISAGREE"
            | "WORKER_BACKEND_SCHEMA_UNSUPPORTED"
            | "WORKER_BACKEND_UNREADABLE"
            | "WORKER_BACKEND_UNSUPPORTED"
            | "WORKER_ERROR"
            | "WORKER_EXIT_UNKNOWN"
            | "WORKER_HANDSHAKE_FAILED"
            | "WORKER_JOB_PENDING"
            | "WORKER_NOT_SENT"
            | "WORKER_PIPE_CLOSED"
            | "WORKER_RECONCILIATION_REQUIRED"
            | "WORKER_START_FAILED"
            | "WORKER_TIMEOUT"
            | "WORKER_UNAVAILABLE"
    )
    .then_some(code)
}

pub(crate) fn safe_reason(text: &str) -> Option<&str> {
    matches!(
        text,
        "signature_mismatch"
            | "thresholds_mismatch"
            | "wrapper_mismatch"
            | "account_pointer_invalid"
            | "memory_read_failed"
            | "value_out_of_range"
            | "mirror_out_of_range"
            | "glory_mirror_mismatch"
            | "unknown_current_clan"
            | "current_clan_mirror_mismatch"
            | "corrupted_clan_table"
            | "contribution_overflow"
            | "state_changed_while_reading"
            | "held_read_failed"
            | "held_framing_mismatch"
            | "held_unrecognized_item_flags"
            | "storage_read_failed"
            | "storage_framing_mismatch"
            | "storage_unrecognized_item_flags"
            | "sequence_mismatch"
            | "mirror_mismatch"
            | "record_missing"
            | "clock_pointer_invalid"
            | "clock_changed_while_reading"
            | "clock_frequency_invalid"
            | "clock_arithmetic_out_of_bounds"
            | "clock_platform_unsupported"
            | "absent"
            | "blocked"
            | "unknown"
    )
    .then_some(text)
}

pub(crate) fn safe_state(text: &str) -> Option<&str> {
    matches!(
        text,
        "direct"
            | "queued"
            | "running"
            | "cancel_requested"
            | "cancelling"
            | "completed"
            | "failed"
            | "cancelled"
            | "verified"
            | "rejected"
            | "uncertain"
            | "expired"
            | "partial"
            | "rejected_before_dispatch"
            | "rejected_before_insertion"
            | "not_applied"
            | "not_admitted"
            | "pending"
            | "none"
            | "unknown"
            | "committed"
            | "committed_with_warning"
            | "not_committed"
            | "dispatched_unverified"
            | "prepared"
            | "recovered"
            | "released"
            | "retained"
            | "accepted"
            | "unavailable"
            | "ready"
    )
    .then_some(text)
}

fn safe_modules(text: &str) -> Option<String> {
    if text == "all" {
        return Some(text.into());
    }
    let mut parts = Vec::new();
    for token in text.split(',').take(4) {
        let (name, detail) = token.split_once(':').unwrap_or((token, ""));
        if !matches!(name, "ingot" | "fragments" | "glory" | "clans") {
            continue;
        }
        let valid = matches!(detail, "" | "ok")
            || ["ok(", "unavailable("].iter().any(|prefix| {
                detail
                    .strip_prefix(*prefix)
                    .and_then(|s| s.strip_suffix(')'))
                    .and_then(|s| safe_reason(s.strip_prefix("clock:").unwrap_or(s)))
                    .is_some()
            });
        if valid {
            parts.push(token);
        }
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

fn contains_account(text: &str) -> bool {
    text.as_bytes()
        .windows(17)
        .any(|v| v.starts_with(b"7656") && v.iter().all(u8::is_ascii_digit))
}

pub(crate) fn safe_digest(text: &str) -> bool {
    matches!(text.len(), 40 | 64)
        && text.bytes().all(|c| c.is_ascii_hexdigit())
        && !contains_account(text)
}

fn field(key: &str, value: &str) -> Option<String> {
    if contains_account(value) || value.chars().any(char::is_control) {
        return None;
    }
    let valid = match key {
        "role" => matches!(
            value,
            "offline_search" | "save" | "runtime" | "search" | "catalog"
        ),
        "origin" => matches!(
            value,
            "host" | "catalog" | "offline_search" | "save" | "runtime"
        ),
        "phase" => matches!(
            value,
            "arguments"
                | "archive_member"
                | "resource_context"
                | "binary_identity"
                | "version"
                | "spawn"
                | "handshake"
                | "protocol"
                | "timeout"
                | "unknown_exit"
                | "dispatch"
                | "observe"
                | "read"
                | "write"
                | "verify"
                | "cleanup"
                | "recover"
                | "unknown"
                | "prepare"
                | "scan"
                | "failed"
                | "release_list"
                | "manifest"
                | "download"
                | "package"
                | "install"
        ),
        "game_version" => {
            value.len() <= 23
                && crate::game_version::GameFileVersion::parse(value)
                    .is_ok_and(|version| version.dotted() == value)
        }
        "reference_match" => matches!(value, "true" | "false"),
        "method" | "kind" => crate::broker::known_method(value),
        "reader" => matches!(value, "detail" | "optimizer" | "index" | "unknown"),
        "code" | "error" => return safe_code(value).map(|code| format!("{key}={code}")),
        "state" => safe_state(value).is_some(),
        "action" => matches!(
            value,
            "inspect"
                | "live_status"
                | "quick_install"
                | "install"
                | "update"
                | "uninstall"
                | "recover"
                | "save_settings"
                | "apply_preset"
        ),
        "modules" => return safe_modules(value).map(|modules| format!("modules={modules}")),
        "cache" => matches!(value, "worker" | "bridge"),
        "backend" => matches!(value, "rust-packaged" | "rust-development"),
        "sha256" => safe_digest(value),
        "exit_code" => {
            value.len() == 10
                && value.starts_with("0x")
                && value[2..].bytes().all(|b| b.is_ascii_hexdigit())
        }
        "status" => matches!(
            value,
            "pending" | "wait_error" | "no_code" | "ok" | "failed" | "deferred"
        ),
        "drain" => matches!(value, "pending" | "complete" | "read_error" | "incomplete"),
        "event" => matches!(
            value,
            "[native-failure]"
                | "[native-receipt-write-error]"
                | "[protected-failure]"
                | "NIOH3_STARTUP_V1"
                | "ownership_unresolved"
                | "finalization_released_ownership"
                | "panicked"
                | "other"
        ),
        // Mirror knownChannels in invoke-with-diagnostics.ts. Reprojection
        // accepts only the two canonical spellings emitted for JSON booleans.
        "saved" | "revealed" => matches!(value, "true" | "false"),
        "channel" => matches!(
            value,
            "core:start"
                | "core:cancel"
                | "core:restart"
                | "operations:select"
                | "operations:prepare-count"
                | "operations:prepare-scroll-edit"
                | "operations:install"
                | "operations:live-add"
                | "operations:generate"
                | "operations:native-search"
                | "operations:capture-grace"
                | "operations:bind-cache"
                | "operations:execute"
                | "operations:cancel"
                | "review:prepare-cart"
                | "review:visual-addon"
                | "review:update"
                | "operations:snapshot"
                | "operations:current"
                | "operations:resign"
                | "core:catalog"
                | "core:snapshot"
                | "core:current"
                | "core:handshake"
                | "core:recommended-level"
                | "core:feasibility"
                | "pc30001:catalog"
                | "review:game-installation"
                | "review:favorites"
                | "review:auxiliary"
                | "review:preview"
                | "review:retain"
                | "review:release"
                | "support:ready"
                | "support:reset"
                | "support:diagnostics"
                | "support:export"
                | "review:export-loadout"
                | "review:reveal-exported-loadout"
        ),
        "search_backend" => matches!(value, "none" | "cuda" | "directcompute" | "cpu"),
        "route" => matches!(value, "none" | "fused" | "pivot" | "recovery"),
        "dispatches" | "trials" | "returned" | "device_ms" | "replay_ms" | "request"
        | "elapsed_ms" | "frame_bytes" | "rows" | "bytes" | "sequence" | "count" | "generation"
        | "dropped_bytes" | "omitted" | "member" | "os_error" | "http_status" | "attempts" => {
            value.len() <= 20 && value.parse::<u64>().is_ok()
        }
        _ => false,
    };
    valid.then(|| format!("{key}={value}"))
}

/// Accept only the complete, closed evidence produced by ExecutableIdentity.
/// Do not infer a fingerprint mismatch from a generic unsupported code.
pub(crate) fn binding_fields(error: &str) -> Option<(&str, String)> {
    let message = error.strip_prefix("OPERATION_REJECTED: ").unwrap_or(error);
    let (code, detail) = message.split_once(": ")?;
    if !matches!(
        code,
        "PRESTIGE_UNSUPPORTED"
            | "PLAYER_RESOURCE_UNSUPPORTED"
            | "TITLE_PROGRESS_UNSUPPORTED"
            | "COMPATIBILITY_FEATURE_UNSUPPORTED"
    ) {
        return None;
    }
    let mut fields = detail.strip_prefix("origin=runtime phase=")?.split(' ');
    let phase = fields.next()?;
    let version = fields.next()?.strip_prefix("game_version=")?;
    let matched = fields.next()?.strip_prefix("reference_match=")?;
    if fields.next().is_some()
        || !matches!(
            (phase, matched),
            ("version", "true" | "false") | ("binary_identity", "false") | ("verify", "true")
        )
        || (phase == "verify" && code != "PRESTIGE_UNSUPPORTED")
    {
        return None;
    }
    Some((
        code,
        format!(
            "origin=runtime phase={phase} {} {}",
            field("game_version", version)?,
            field("reference_match", matched)?
        ),
    ))
}

pub(crate) fn startup_fields(message: &str) -> Option<String> {
    let mut origin = None;
    let mut phase = None;
    let mut details = Vec::new();
    let mut tokens = message.split_ascii_whitespace();
    while let Some(token) = tokens.next() {
        if token == "member" {
            if let Some(member) = tokens.next().and_then(|n| field("member", n)) {
                details.push(member);
            }
        } else if let Some((key, value)) = token.split_once('=') {
            match key {
                "origin" => origin = field(key, value),
                "phase" => phase = field(key, value),
                "os_error" => details.extend(field(key, value)),
                _ => {}
            }
        }
    }
    let mut fields = vec![origin?, phase?];
    fields.extend(details);
    Some(fields.join(" "))
}

fn unavailable_modules(text: &str) -> Option<String> {
    let mut entries = Vec::new();
    for pair in text.split(',').take(4) {
        let (name, reason) = pair.split_once('=')?;
        if !matches!(name, "ingot" | "fragments" | "glory" | "clans") {
            return None;
        }
        entries.push(format!("{name}:unavailable({})", safe_reason(reason)?));
    }
    Some(format!("modules={}", entries.join(",")))
}

// Legacy client traces may contain serialized parameters or receipts. Never
// walk those trees. Only named top-level summary fields cross this boundary.
fn metadata(message: &str) -> String {
    let (header, json) = message.find('{').map_or((message, None), |at| {
        (
            &message[..at],
            serde_json::from_str::<Value>(&message[at..]).ok(),
        )
    });
    let mut parts = Vec::new();
    for token in header.split_ascii_whitespace().take(48) {
        if matches!(
            token,
            "[operation]"
                | "[operation-job]"
                | "[automatic-failure]"
                | "[loadout]"
                | "start"
                | "accepted"
                | "error"
                | "redacted"
        ) {
            parts.push(token.to_owned());
        } else if let Some((key, value)) = token.split_once('=') {
            if let Some(token) = field(key, value) {
                parts.push(token);
            } else if header.starts_with("[automatic-failure]")
                && header.contains("PLAYER_RESOURCE_MODULE_UNAVAILABLE:")
            {
                parts.extend(unavailable_modules(token));
            }
        } else if let Some(code) = safe_code(token) {
            parts.push(format!("code={code}"));
        } else if crate::broker::known_method(token) {
            parts.push(format!("method={token}"));
        } else if let Some(channel) = field("channel", token.trim_end_matches(':')) {
            parts.push(channel);
        }
    }
    if let Some(value) = json {
        for key in [
            "method",
            "kind",
            "reader",
            "channel",
            "role",
            "state",
            "phase",
            "code",
            "error",
            "sequence",
            "elapsed_ms",
            "bytes",
            "count",
            "rows",
            "cache",
            "modules",
            "omitted",
        ] {
            let item = &value[key];
            if let Some(token) = item
                .as_str()
                .and_then(|s| field(key, s))
                .or_else(|| item.as_u64().and_then(|n| field(key, &n.to_string())))
            {
                parts.push(token);
            }
        }
        for key in ["saved", "revealed"] {
            if let Some(outcome) = value[key].as_bool() {
                parts.push(format!("{key}={outcome}"));
            }
        }
    }
    if parts.is_empty() {
        "redacted".into()
    } else {
        parts.join(" ")
    }
}

/// Preserve complete tokens. Module entries are individually optional, and
/// the omission count is itself inside the UTF-8 byte budget.
fn fit_body(body: &str, budget: usize) -> String {
    if body.len() <= budget {
        return body.to_owned();
    }
    let mut tokens = Vec::new();
    for token in body.split_ascii_whitespace() {
        if let Some(modules) = token.strip_prefix("modules=") {
            for (n, module) in modules.split(',').enumerate() {
                tokens.push(format!(
                    "{}{module}",
                    if n == 0 { " modules=" } else { "," }
                ));
            }
        } else {
            tokens.push(format!(" {token}"));
        }
    }
    let mut output = String::new();
    for (i, token) in tokens.iter().enumerate() {
        let left = tokens.len() - i;
        let suffix = format!(" omitted={left}");
        let token = if i == 0 { token.trim_start() } else { token };
        if output.len() + token.len() + suffix.len() > budget {
            output.push_str(&suffix);
            break;
        }
        output.push_str(token);
    }
    output.trim_start().to_owned()
}

pub(crate) fn budget(category: &str, body: &str) -> String {
    fit_body(
        body,
        LINE_LIMIT.saturating_sub(TIMESTAMP_BYTES + 4 + category.len()),
    )
}

fn project(timestamp: &str, category: &str, message: &str) -> Option<String> {
    let body = match category {
        "startup" if message == env!("CARGO_PKG_VERSION") => message.to_owned(),
        "edition" if matches!(message, "full" | "nexus") => message.to_owned(),
        "data-root-warning" | "update-cleanup-deferred" => "status=deferred".into(),
        "support-reset" | "onefile-runtime" => "status=ok".into(),
        "shutdown" => "status=pending".into(),
        "worker-error"
        | "worker-response"
        | "worker-request"
        | "worker-run"
        | "worker-result"
        | "client"
        | "visual-addon"
        | "worker-backend"
        | "worker-exit"
        | "update"
        | "offline_search-stderr"
        | "save-stderr"
        | "runtime-stderr" => metadata(message),
        _ => return None,
    };
    let prefix = format!("{timestamp} [{category}] ");
    let text = fit_body(&body, LINE_LIMIT.saturating_sub(prefix.len()));
    Some(format!("{prefix}{text}"))
}

fn reproject(line: &str) -> Option<String> {
    let (timestamp, record) = line.split_once(" [")?;
    if timestamp.len() != TIMESTAMP_BYTES
        || chrono::DateTime::parse_from_rfc3339(timestamp).is_err()
    {
        return None;
    }
    let (category, message) = record.split_once("] ")?;
    project(timestamp, category, message)
}

pub fn log(root: &Path, category: &str, message: &str) {
    SESSION_LOG.log(root, category, message);
}

pub fn first_failure(root: &Path) -> Option<String> {
    SESSION_LOG.first_failure(root)
}

impl SessionLog {
    pub(super) fn log(&self, root: &Path, category: &str, message: &str) {
        let timestamp = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let Some(line) = project(&timestamp, category, message) else {
            return;
        };
        let Ok(_guard) = LOG_LOCK.lock() else { return };
        let directory = root.join("logs");
        if std::fs::create_dir_all(&directory).is_err() {
            return;
        }
        if category == "worker-error"
            || category == "visual-addon" && line.contains("status=failed")
            || message.starts_with("[automatic-failure]")
            || category.ends_with("-stderr")
                && [
                    "[native-failure]",
                    "[native-receipt-write-error]",
                    "[protected-failure]",
                ]
                .iter()
                .any(|tag| line.contains(*tag))
        {
            if let Ok(mut failure) = self.first.lock() {
                if !failure.iter().any(|(owner, _)| owner == root) {
                    if failure.len() == 4 {
                        failure.remove(0);
                    }
                    failure.push((root.to_owned(), line.clone()));
                }
            }
        }
        let _ = append_line(&directory, &format!("{line}\n"));
    }

    pub(super) fn first_failure(&self, root: &Path) -> Option<String> {
        self.first.lock().ok().and_then(|value| {
            value
                .iter()
                .find(|(owner, _)| owner == root)
                .and_then(|(_, text)| reproject(text))
        })
    }
}

pub fn support_log_tail(root: &Path, maximum_bytes: usize) -> String {
    if maximum_bytes == 0 {
        return String::new();
    }
    // Rotation and tail assembly share a lock so segments cannot be duplicated
    // or skipped by a concurrent logger in this broker.
    let Ok(_guard) = LOG_LOCK.lock() else {
        return String::new();
    };
    let directory = root.join("logs");
    let mut newest_first = vec![directory.join("desktop.log")];
    newest_first
        .extend((1..=LOG_ARCHIVE_COUNT).map(|i| directory.join(format!("desktop.{i}.log"))));
    let mut remaining = maximum_bytes;
    let mut chunks = Vec::new();
    for path in newest_first {
        if remaining == 0 {
            break;
        }
        let Ok(mut file) = std::fs::File::open(path) else {
            continue;
        };
        let Ok(size) = file.metadata().map(|m| m.len()) else {
            continue;
        };
        let count = size.min(remaining as u64) as usize;
        if file.seek(SeekFrom::Start(size - count as u64)).is_err() {
            continue;
        }
        let mut chunk = vec![0; count];
        if file.read_exact(&mut chunk).is_err() {
            continue;
        }
        remaining -= count;
        chunks.push(chunk);
    }
    chunks.reverse();
    let bytes = chunks.concat();
    // A cut may leave TWO or THREE continuation bytes, not just one.
    let skip = bytes.iter().take_while(|b| (**b & 0xC0) == 0x80).count();
    // Older sessions may contain raw payloads. Discard incomplete records,
    // unrecognized categories and unstructured continuations on every export.
    let mut lines = VecDeque::new();
    let mut size = 0;
    for line in String::from_utf8_lossy(&bytes[skip..])
        .lines()
        .rev()
        .filter_map(reproject)
    {
        size += line.len() + 1;
        if size > maximum_bytes {
            break;
        }
        lines.push_front(format!("{line}\n"));
    }
    lines.into_iter().collect()
}

/// Retain at most a partial UTF-8 scalar between bounded worker-pipe reads.
#[derive(Default)]
pub struct Utf8LogDecoder {
    tail: Vec<u8>,
}
impl Utf8LogDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.tail.extend_from_slice(bytes);
        let mut output = String::new();
        let mut offset = 0;
        while offset < self.tail.len() {
            match std::str::from_utf8(&self.tail[offset..]) {
                Ok(text) => {
                    output.push_str(text);
                    offset = self.tail.len();
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    output
                        .push_str(std::str::from_utf8(&self.tail[offset..offset + valid]).unwrap());
                    offset += valid;
                    match error.error_len() {
                        Some(count) => {
                            output.push('\u{FFFD}');
                            offset += count;
                        }
                        None => break,
                    }
                }
            }
        }
        self.tail.drain(..offset);
        debug_assert!(self.tail.len() <= 3);
        output
    }
    pub fn finish(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.tail).into_owned();
        self.tail.clear();
        text
    }
}

/// Feedback reports comparison evidence without copying the operation id,
/// raw game records, addresses or unstructured errors from recovery receipts.
pub fn live_add_digest(root: &Path, newest: usize) -> Value {
    const FIELDS: [&str; 9] = [
        "expected_record_hex",
        "source_hex",
        "record_review",
        "destination_hex",
        "descriptor_hex",
        "container_hex",
        "business_outcome",
        "state",
        "error",
    ];
    let Ok(entries) = std::fs::read_dir(root.join("live-add")) else {
        return Value::Null;
    };
    let mut operations: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .filter(|(_, path)| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.len() == 36 && name.matches('-').count() == 4)
        })
        .collect();
    operations.sort_by_key(|operation| std::cmp::Reverse(operation.0));
    let mut digest = serde_json::Map::new();
    for (index, (_, path)) in operations.into_iter().take(newest).enumerate() {
        let mut files = serde_json::Map::new();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // The native executor keeps its own receipt beside the operation,
        // holding the record the game built (`source_hex`).
        let executor = path
            .with_file_name("native-executor")
            .join(format!("{name}.json"));
        for (label, file) in [
            ("receipt.json", path.join("receipt.json")),
            ("execution.json", path.join("execution.json")),
            ("plan.json", path.join("plan.json")),
            ("native-executor.json", executor),
        ] {
            let Some(value) = std::fs::read(&file)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            else {
                continue;
            };
            let mut picked = serde_json::Map::new();
            for scope in [&value, &value["plan"], &value["receipt"]] {
                for field in FIELDS {
                    if let Some(found) = scope.get(field).filter(|found| !found.is_null()) {
                        if field.ends_with("_hex") {
                            if let Some(text) = found.as_str().filter(|s| {
                                s.len().is_multiple_of(2)
                                    && s.bytes().all(|b| b.is_ascii_hexdigit())
                            }) {
                                use sha2::{Digest, Sha256};
                                let hash = format!("{:x}", Sha256::digest(text.as_bytes()));
                                picked.entry(field).or_insert_with(|| serde_json::json!({
                                    "bytes":text.len()/2, "hexSha256":safe_digest(&hash).then_some(hash)
                                }));
                            }
                        } else if let Some(text) = found.as_str() {
                            let detail = match field {
                                "error" => safe_code(text).unwrap_or("unknown"),
                                "record_review" if matches!(text, "match" | "mismatch") => text,
                                _ => safe_state(text).unwrap_or("unknown"),
                            };
                            picked.entry(field).or_insert_with(|| Value::from(detail));
                        }
                    }
                }
            }
            files.insert(label.into(), Value::Object(picked));
        }
        digest.insert(format!("recent-{}", index + 1), Value::Object(files));
    }
    Value::Object(digest)
}
