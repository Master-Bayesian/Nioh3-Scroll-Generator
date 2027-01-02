#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod batch_history;
mod broker;
mod close_review;
mod game_install;
mod game_version;
#[cfg(feature = "online")]
mod onefile;
mod package;
mod pc30001;
mod state_roots;
mod storage;
#[cfg(feature = "online")]
mod telemetry;
#[cfg(all(test, feature = "online"))]
mod tests;
#[cfg(feature = "online")]
mod update;
#[cfg(feature = "online")]
mod visual_addon;
mod worker;
use broker::Broker;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::Manager;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[cfg(feature = "online")]
const QQ_INVITE_URL: &str = "https://qm.qq.com/cgi-bin/qm/qr?k=0qS7eJtELBBcN8_ne4B7qG-c63Ze6pIo&jump_from=webapi&authKey=OMNXRYe8Ns3exbv9xiDr6HOQca3C/F+f5dVguJS7d2NFCf5URf308buzPfPXaf2G";
#[cfg(feature = "online")]
const QQ_PROFILE_URL: &str = "tencent://ntqq-open?subCmd=profile&action=openMiniBuddyProfile&actionParams=%7B%22uin%22%3A%221106302479%22%2C%22sourceType%22%3A%22QrCodeShareBuddyLink%22%7D";
/// Named in logs and feedback files, so a report shows which download it came from.
const EDITION: &str = if cfg!(feature = "online") {
    "full"
} else {
    "nexus"
};
/// WebView2 makes requests of its own. The first switch repeats the defaults that
/// setting any argument replaces; the last one stops every name lookup.
#[cfg(not(feature = "online"))]
const OFFLINE_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-pings --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE *.localhost , EXCLUDE localhost\"";
const MAX_LOADOUT_EXPORT_BYTES: usize = 1_048_576;
const DEFAULT_LOADOUT_EXPORT_FILENAME: &str = "nioh3-loadout-v1.json";
const LOADOUT_EXPORT_SCHEMA: &str = "nioh3-loadout/v1";

fn is_windows_reserved_name(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem);
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub(crate) fn sanitize_loadout_export_filename(raw: Option<&str>) -> String {
    let Some(input) = raw else {
        return DEFAULT_LOADOUT_EXPORT_FILENAME.to_owned();
    };
    let mut cleaned: String = input
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "");
    }
    let trimmed = cleaned.trim();
    let stem = if trimmed.len() >= 5
        && trimmed.as_bytes()[trimmed.len() - 5..].eq_ignore_ascii_case(b".json")
    {
        &trimmed[..trimmed.len() - 5]
    } else {
        trimmed
    };
    let stem = stem.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let stem: String = stem.chars().take(75).collect();
    let stem = stem.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if stem.is_empty() || is_windows_reserved_name(stem) {
        return DEFAULT_LOADOUT_EXPORT_FILENAME.to_owned();
    }
    format!("{stem}.json")
}

pub(crate) fn validate_loadout_export_content(value: &Value) -> Result<&str, &'static str> {
    let content = value
        .get("content")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= MAX_LOADOUT_EXPORT_BYTES)
        .ok_or("INVALID_LOADOUT_EXPORT")?;
    let parsed: Value = serde_json::from_str(content).map_err(|_| "INVALID_LOADOUT_EXPORT")?;
    let Some(obj) = parsed.as_object() else {
        return Err("INVALID_LOADOUT_EXPORT");
    };
    if obj.get("schema").and_then(Value::as_str) != Some(LOADOUT_EXPORT_SCHEMA) {
        return Err("INVALID_LOADOUT_EXPORT");
    }
    Ok(content)
}

pub(crate) fn write_loadout_export_file(
    path: &std::path::Path,
    content: &str,
) -> Result<(), String> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| "INVALID_EXPORT_PATH".to_owned())?;
    let temp = parent.join(format!(".nioh3-loadout-{}.tmp", uuid::Uuid::new_v4()));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&temp);
        return Err(err.to_string());
    }
    Ok(())
}

pub(crate) fn resolved_exported_loadout_path(
    slot: &std::sync::Mutex<Option<std::path::PathBuf>>,
) -> Result<std::path::PathBuf, String> {
    let guard = slot
        .lock()
        .map_err(|_| "EXPORTED_LOADOUT_NOT_FOUND".to_owned())?;
    guard
        .as_ref()
        .filter(|p| p.is_file())
        .cloned()
        .ok_or_else(|| "EXPORTED_LOADOUT_NOT_FOUND".to_owned())
}

#[cfg(feature = "online")]
fn qq_protocol_from_html(html: &str) -> Option<String> {
    let encoded = html.split_once("var qsig = \"")?.1.split_once("\";")?.0;
    let protocol = encoded.replace("\\/", "/").replace("\\u0026", "&");
    let url = tauri::Url::parse(&protocol).ok()?;
    if url.scheme() != "tencent" || url.host_str() != Some("groupwpa") || url.path() != "/" {
        return None;
    }
    let mut subcommand = false;
    let mut valid_parameter = false;
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "subcmd" => subcommand = value == "all",
            "param" => {
                valid_parameter = value.len() >= 32
                    && value.len() <= 4096
                    && value.contains("31313036333032343739")
                    && value.as_bytes().iter().all(u8::is_ascii_hexdigit)
            }
            _ => return None,
        }
    }
    (subcommand && valid_parameter).then(|| format!("{protocol}&jump_from=webapi"))
}

#[cfg(feature = "online")]
async fn qq_protocol() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("Nioh3-Studio")
        .build()
        .ok()?;
    let response = client.get(QQ_INVITE_URL).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    qq_protocol_from_html(&response.text().await.ok()?)
}

struct State {
    pc30001: Option<Arc<pc30001::Binding>>,
    broker: Arc<Broker>,
    #[cfg(feature = "online")]
    updater: Arc<update::Updater>,
    #[cfg(feature = "online")]
    telemetry: Arc<telemetry::Telemetry>,
    last_exported_loadout: std::sync::Mutex<Option<std::path::PathBuf>>,
    packaged: bool,
    quitting: AtomicBool,
    closing: AtomicBool,
    close_review: close_review::CloseReview,
}
impl State {
    async fn negotiate_workers(&self) -> Result<(), String> {
        self.broker.dispatch("core:handshake", Value::Null).await?;
        if self.pc30001.is_some() {
            self.broker
                .negotiate("save", tokio::time::Instant::now() + worker::REQUEST_LIMIT)
                .await?;
        }
        Ok(())
    }

    #[cfg(feature = "online")]
    async fn acknowledge_startup(&self) -> Result<(), String> {
        let broker = &self.broker;
        self.updater
            .acknowledge(self.negotiate_workers(), || {
                self.updater.cleanup(&broker.root).inspect_err(|error| {
                    storage::log(&broker.data, "update-cleanup-deferred", error);
                })
            })
            .await
    }

    #[cfg(not(feature = "online"))]
    async fn acknowledge_startup(&self) -> Result<(), String> {
        self.negotiate_workers().await
    }
}

#[cfg(feature = "online")]
/// The window was already closing, so no page can translate this message.
fn install_refused(failure: &update::Failure) -> String {
    format!(
        "更新没有安装，当前版本不受影响。请稍后再试，或到 GitHub 手动下载新版本。\n\
         The update was not installed and this version is unchanged. Try again later, or download the new version from GitHub.\n\
         更新はインストールされておらず、現在のバージョンに影響はありません。後でもう一度試すか、GitHub から新しいバージョンをダウンロードしてください。\n\n{}",
        failure.code()
    )
}

fn trusted(url: &tauri::Url) -> bool {
    url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && ((url.scheme() == "tauri" && url.host_str() == Some("localhost"))
            || (["http", "https"].contains(&url.scheme())
                && url.host_str() == Some("tauri.localhost")))
}

fn test_debug_port() -> Option<u16> {
    std::env::var_os("NIOH3_TAURI_TEST_ROOT")?;
    std::env::var("NIOH3_TAURI_TEST_DEBUG_PORT")
        .ok()?
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
}

/// Report the resolved backend and digest without paths or launch arguments.
fn log_resolved_workers(root: &std::path::Path, data: &std::path::Path, packaged: bool) {
    for role in ["offline_search", "save", "runtime"] {
        let line = match worker::role_launch(root, role, packaged) {
            Ok(launch) => match launch.digest() {
                Some(hash) => format!(
                    "role={role} sha256={hash} backend={}",
                    worker::backend_identifier(&launch)
                ),
                None => format!("role={role} error=RUST_WORKER_MISSING"),
            },
            Err(error) => format!("role={role} error={}", worker::launch_error(&error)),
        };
        storage::log(data, "worker-backend", &line);
    }
}

fn diagnostic_installation(profile: &std::path::Path) -> Option<Value> {
    let install = game_install::inspect(profile).ok()?;
    let version = install["file_version"].as_str().filter(|s| {
        s.split('.').count() == 4
            && s.split('.')
                .all(|n| n.len() <= 5 && n.parse::<u16>().is_ok())
    });
    let error = install["identity_error"]["code"]
        .as_str()
        .and_then(storage::safe_code);
    Some(json!({"file_version":version,"source":install["source"],
        "identity_error":error,"compatibility":{"status":install["compatibility"]["status"]}}))
}

#[tauri::command]
async fn desktop_request(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, State>,
    channel: String,
    value: Value,
) -> Result<Value, String> {
    if window.label() != "main" {
        return Err("UNTRUSTED_WINDOW".into());
    }
    let url = window.url().map_err(|e| e.to_string())?;
    if !trusted(&url) {
        return Err("UNTRUSTED_ORIGIN".into());
    }
    if state.closing.load(Ordering::SeqCst) {
        return Err("APPLICATION_CLOSING".into());
    }
    let broker = &state.broker;
    if channel == "pc30001:available" {
        return Ok(Value::Bool(state.pc30001.is_some()));
    }
    if let Some(binding) = &state.pc30001 {
        if channel == "pc30001:catalog" {
            let result = binding.catalog(value).await;
            if let Err(error) = &result {
                broker.log_startup_failure("catalog", "pc30001:catalog", error);
            }
            return result;
        }
        if !pc30001::allowed(&channel, &value) {
            return Err("PC30001_UNVERIFIED_OPERATION".to_owned());
        }
    }
    match channel.as_str() {
        "support:ready" => {
            state.acknowledge_startup().await?;
            Ok(Value::Null)
        }
        "review:window" => {
            if value.is_object() {
                let draft = serde_json::from_value(value).map_err(|_| "INVALID_WINDOW_ACTION")?;
                state.close_review.publish(draft);
                return Ok(Value::Null);
            }
            match value.as_str() {
                Some("minimize") => window.minimize(),
                Some("maximize") => {
                    if window.is_maximized().map_err(|e| e.to_string())? {
                        window.unmaximize()
                    } else {
                        window.maximize()
                    }
                }
                Some("drag") => window.start_dragging(),
                Some("close") => return state.close_review.request(&window).map(|()| Value::Null),
                _ => return Err("INVALID_WINDOW_ACTION".into()),
            }
            .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "review:copy" => {
            let text = value
                .as_str()
                .filter(|s| s.len() <= 200000)
                .ok_or("INVALID_CLIPBOARD_TEXT")?;
            app.clipboard()
                .write_text(text)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "review:export-loadout" => {
            let content = validate_loadout_export_content(&value)
                .map_err(str::to_owned)?
                .to_owned();
            let filename =
                sanitize_loadout_export_filename(value.get("filename").and_then(Value::as_str));
            match app
                .dialog()
                .file()
                .add_filter("JSON", &["json"])
                .set_file_name(&filename)
                .blocking_save_file()
            {
                None => Ok(json!({ "saved": false })),
                Some(file_path) => {
                    let path = file_path.into_path().map_err(|e| e.to_string())?;
                    write_loadout_export_file(&path, &content)?;
                    if let Ok(mut slot) = state.last_exported_loadout.lock() {
                        *slot = Some(path.clone());
                    }
                    Ok(json!({ "saved": true, "path": path.to_string_lossy() }))
                }
            }
        }
        "review:reveal-exported-loadout" => {
            let path = resolved_exported_loadout_path(&state.last_exported_loadout)?;
            app.opener()
                .reveal_item_in_dir(&path)
                .map_err(|e| e.to_string())?;
            Ok(json!({ "revealed": true }))
        }
        "preferences:locale" => {
            let _guard = broker.storage.lock().await;
            let path = broker.profile.join("v2-preferences.json");
            let locale = std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["locale"].as_str().map(str::to_string))
                .unwrap_or("zh-CN".into());
            Ok(json!(
                if ["zh-CN", "en-US", "ja-JP"].contains(&locale.as_str()) {
                    locale.as_str()
                } else {
                    "zh-CN"
                }
            ))
        }
        "preferences:set-locale" => {
            let locale = value
                .as_str()
                .filter(|s| ["zh-CN", "en-US", "ja-JP"].contains(s))
                .ok_or("INVALID_LOCALE")?;
            let _guard = broker.storage.lock().await;
            storage::write_json(
                &broker.profile.join("v2-preferences.json"),
                &json!({"schema":1,"locale":locale}),
            )?;
            Ok(value)
        }
        "operations:select" => {
            match app
                .dialog()
                .file()
                .add_filter("SAVEDATA.BIN", &["BIN"])
                .blocking_pick_file()
            {
                None => Ok(Value::Null),
                Some(path) => {
                    broker
                        .call(
                            "save",
                            "save.register",
                            json!({"path":path.into_path().map_err(|e| e.to_string())?}),
                        )
                        .await
                }
            }
        }
        "operations:resign" => {
            // The source save is chosen in the native picker; the renderer only
            // names the target save and snapshot.
            match app
                .dialog()
                .file()
                .add_filter("SAVEDATA.BIN", &["BIN"])
                .blocking_pick_file()
            {
                None => Ok(Value::Null),
                Some(path) => {
                    broker
                        .call(
                            "save",
                            "save.prepare_resign",
                            json!({"save_id":value["save_id"],"snapshot_id":value["snapshot_id"],"source_path":path.into_path().map_err(|e| e.to_string())?}),
                        )
                        .await
                }
            }
        }
        "review:log" => {
            let text = value
                .as_str()
                .filter(|s| s.len() <= 16384)
                .ok_or("INVALID_LOG_MESSAGE")?;
            storage::log(&broker.data, "client", text);
            Ok(Value::Null)
        }
        #[cfg(feature = "online")]
        "review:link" => {
            let url = match value.as_str() {
                Some("github") => "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator",
                Some("updates") => {
                    "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest"
                }
                Some("reshade") => "https://reshade.me",
                Some("renodx") => "https://github.com/clshortfuse/renodx",
                Some("lilium") => "https://github.com/EndlesslyFlowering/ReShade_HDR_shaders",
                Some("ruaavictor") => "https://github.com/RUAAVICTOR",
                Some("kofi") => "https://ko-fi.com/masterbayesian",
                Some("qq") => {
                    if let Some(protocol) = qq_protocol().await {
                        if app.opener().open_url(protocol, None::<&str>).is_ok() {
                            return Ok(Value::Null);
                        }
                    }
                    if app.opener().open_url(QQ_PROFILE_URL, None::<&str>).is_ok() {
                        return Ok(Value::Null);
                    }
                    QQ_INVITE_URL
                }
                _ => return Err("INVALID_EXTERNAL_LINK".into()),
            };
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "review:live-batch-history" => {
            let page = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("BATCH_HISTORY_PAGE")?;
            let data = broker.data.clone();
            tauri::async_runtime::spawn_blocking(move || batch_history::claims(&data, page))
                .await
                .map_err(|_| "BATCH_HISTORY_UNAVAILABLE".to_string())?
        }
        "review:backup-folder" | "review:save-folder" => {
            let path = if channel == "review:backup-folder" {
                let result = broker
                    .run("save", "save.backup_location", json!({}))
                    .await?;
                std::path::PathBuf::from(
                    result["backup_directory"]
                        .as_str()
                        .ok_or("INVALID_BACKUP_DIRECTORY")?,
                )
            } else {
                let result = broker.run("save", "save.live_add_source", value).await?;
                std::path::PathBuf::from(result["save_path"].as_str().ok_or("INVALID_SAVE_SOURCE")?)
                    .parent()
                    .ok_or("INVALID_SAVE_SOURCE")?
                    .to_path_buf()
            };
            app.opener()
                .open_path(path.to_string_lossy(), None::<&str>)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "support:reset" => {
            broker.reset_state().await?;
            Ok(Value::Null)
        }
        "review:data-directory" => {
            let action = value
                .as_str()
                .filter(|s| ["inspect", "set", "reset", "open"].contains(s))
                .ok_or("INVALID_DIRECTORY_ACTION")?;
            let path = if action == "set" {
                match app.dialog().file().blocking_pick_folder() {
                    None => return Ok(Value::Null),
                    Some(path) => Some(path.into_path().map_err(|e| e.to_string())?),
                }
            } else {
                None
            };
            let result = broker
                .run(
                    "save",
                    "save.data_directory",
                    json!({"action":if action == "open" {"inspect"} else {action},"path":path}),
                )
                .await?;
            if action == "open" {
                app.opener()
                    .open_path(
                        result["data_directory"]
                            .as_str()
                            .ok_or("DIRECTORY_EXPECTED")?,
                        None::<&str>,
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok(result)
        }
        #[cfg(feature = "online")]
        "review:visual-addon" => {
            let started = std::time::Instant::now();
            let action = value["action"]
                .as_str()
                .filter(|action| {
                    matches!(
                        *action,
                        "inspect"
                            | "live_status"
                            | "quick_install"
                            | "install"
                            | "update"
                            | "uninstall"
                            | "recover"
                            | "save_settings"
                            | "apply_preset"
                    )
                })
                .map(str::to_owned);
            let result = visual_addon::request(&app, &broker.profile, &broker.data, value).await;
            if result.is_err() || action.as_deref() != Some("live_status") {
                let status = match &result {
                    Ok(_) => "status=ok".to_owned(),
                    Err(error) => format!(
                        "status=failed code={}",
                        storage::safe_code(error).unwrap_or("REQUEST_REJECTED")
                    ),
                };
                let action = action.as_deref().unwrap_or("unknown");
                storage::log(
                    &broker.data,
                    "visual-addon",
                    &format!(
                        "channel=review:visual-addon action={action} {status} elapsed_ms={}",
                        started.elapsed().as_millis()
                    ),
                );
            }
            result
        }
        "review:game-installation" => {
            let _guard = broker.storage.lock().await;
            match value.as_str() {
                Some("inspect") => game_install::inspect(&broker.profile),
                Some("reset") => game_install::reset(&broker.profile),
                Some("select") => match app
                    .dialog()
                    .file()
                    .add_filter("Nioh3.exe", &["exe"])
                    .blocking_pick_file()
                {
                    None => Ok(Value::Null),
                    Some(path) => game_install::choose(
                        &broker.profile,
                        &path.into_path().map_err(|e| e.to_string())?,
                    ),
                },
                _ => Err("INVALID_GAME_INSTALL_ACTION".into()),
            }
        }
        "support:diagnostics" | "support:export" | "review:copy-log" | "review:feedback" => {
            let verification = state.packaged.then(|| package::diagnostic(&broker.root));
            let locale = std::fs::read(broker.profile.join("v2-preferences.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .map(|v| v["locale"].clone())
                .filter(|value| matches!(value.as_str(), Some("zh-CN" | "en-US" | "ja-JP")))
                .unwrap_or(json!("zh-CN"));
            let report = json!({"schema":"nioh3-v2-diagnostics/v1","version":env!("CARGO_PKG_VERSION"),"edition":EDITION,
                "packaged":state.packaged,"locale":locale,"platform":std::env::consts::OS,"arch":std::env::consts::ARCH,
                "runtimeVersions":{"tauri":"2.11.5"},"packageVerification":verification,
                "workers":broker.diagnostics().await,"firstSessionFailure":storage::first_failure(&broker.data),
                "gameInstallation":diagnostic_installation(&broker.profile)});
            if channel == "support:export" {
                if let Some(path) = app
                    .dialog()
                    .file()
                    .set_file_name("nioh3-diagnostics.json")
                    .blocking_save_file()
                {
                    storage::write_json(&path.into_path().map_err(|e| e.to_string())?, &report)?;
                    Ok(json!({"saved":true}))
                } else {
                    Ok(json!({"saved":false}))
                }
            } else if channel == "review:copy-log" {
                let tail = storage::support_log_tail(&broker.data, 128_000);
                let report = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
                app.clipboard()
                    .write_text(format!(
                        "=== Nioh 3 Studio diagnostics ===\n{report}\n\n=== Operation log (latest 128000 bytes, including rotated files) ===\n{tail}"
                    ))
                    .map_err(|e| e.to_string())?;
                Ok(Value::Null)
            } else if channel == "review:feedback" {
                // One file a player can drag into a chat or an issue, shown in
                // Explorer so they never have to find the data directory.
                let tail = storage::support_log_tail(&broker.data, 1_000_000);
                let report = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
                let directory = broker.data.join("feedback");
                std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs())
                    .unwrap_or_default();
                let path = directory.join(format!("nioh3-feedback-{stamp}.txt"));
                let live_add =
                    serde_json::to_string_pretty(&storage::live_add_digest(&broker.data, 8))
                        .map_err(|e| e.to_string())?;
                std::fs::write(
                    &path,
                    format!(
                        "=== Nioh 3 Studio feedback ===\n{report}\n\n=== Latest live additions (record lengths and digests) ===\n{live_add}\n\n=== Operation log (latest 1000000 bytes, including rotated files) ===\n{tail}"
                    ),
                )
                .map_err(|e| e.to_string())?;
                let _ = app.opener().reveal_item_in_dir(&path);
                Ok(json!({"path": path}))
            } else {
                Ok(report)
            }
        }
        #[cfg(feature = "online")]
        "telemetry:status" => {
            let status = state.telemetry.status().await;
            serde_json::to_value(status).map_err(|e| e.to_string())
        }
        #[cfg(feature = "online")]
        "telemetry:set-enabled" => {
            let enabled = value
                .as_bool()
                .or_else(|| value["enabled"].as_bool())
                .ok_or("INVALID_TELEMETRY_ENABLED")?;
            let status = state.telemetry.set_enabled(enabled).await?;
            serde_json::to_value(status).map_err(|e| e.to_string())
        }
        #[cfg(feature = "online")]
        "telemetry:ping" => {
            let channel = value["channel"].as_str().unwrap_or("stable").to_owned();
            let locale = value["locale"].as_str().unwrap_or("zh-CN").to_owned();
            let game_version = value["game_version"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned();
            let queued = state.telemetry.spawn_ping(channel, locale, game_version);
            Ok(json!({ "queued": queued }))
        }
        #[cfg(feature = "online")]
        "review:update" => {
            let request: update::Request =
                serde_json::from_value(value).map_err(|_| "INVALID_UPDATE_ACTION")?;
            if request.action == update::Action::RetryStartup {
                state.acknowledge_startup().await?;
            }
            if state.updater.action(&request, &broker.data).await? {
                if let Err(error) = state.close_review.request(&window) {
                    state.updater.release_install().await;
                    return Err(error);
                }
            }
            Ok(state.updater.state(request.channel).await)
        }
        _ => broker.dispatch(&channel, value).await,
    }
}

/// Once the player accepts closing, give in-flight work a bounded chance
/// to finish. Durable records remain recoverable after a restart.
const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(20);

#[cfg(windows)]
fn suppress_critical_error_dialogs() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetErrorMode() -> u32;
        fn SetErrorMode(mode: u32) -> u32;
    }
    const SEM_FAILCRITICALERRORS: u32 = 0x0001;
    const SEM_NOOPENFILEERRORBOX: u32 = 0x8000;
    // SAFETY: establish the process mode on the main thread before any child
    // or application threads start. Preserve all inherited bits in one set.
    unsafe {
        let previous = GetErrorMode();
        SetErrorMode(previous | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
}

fn main() {
    #[cfg(windows)]
    suppress_critical_error_dialogs();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let packaged = !cfg!(debug_assertions);
            // A packaged acceptance needs to run the real packaged resolution
            // against a staged runtime. The override is test-only: it is compiled
            // out of a release build (`!packaged` is false there, so the branch
            // cannot be taken), and inside a debug build it additionally requires
            // both NIOH3_TAURI_PACKAGE_ROOT and NIOH3_TAURI_TEST_ROOT. A debug
            // binary run directly by a user with both variables set would take it;
            // that is a test-build configuration, not part of the shipped graph.
            let package_override = (!packaged)
                .then(|| std::env::var_os("NIOH3_TAURI_PACKAGE_ROOT").map(std::path::PathBuf::from))
                .flatten()
                .filter(|_| std::env::var_os("NIOH3_TAURI_TEST_ROOT").is_some());
            let packaged = packaged || package_override.is_some();
            let root = match package_override {
                Some(root) => root,
                None if packaged => app.path().resource_dir()?,
                None => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../..")
                    .canonicalize()?,
            };
            let arguments: Vec<_> = std::env::args_os().collect();
            let profile = arguments
                .windows(2)
                .find(|p| p[0] == "--user-data-dir" || p[0] == "--profile")
                .map(|p| std::path::PathBuf::from(&p[1]));
            let test_root = cfg!(debug_assertions)
                .then(|| std::env::var_os("NIOH3_TAURI_TEST_ROOT"))
                .flatten()
                .map(std::path::PathBuf::from);
            // Older save workers wrote the pointer under LocalAppData.
            let legacy_settings = std::env::var_os("LOCALAPPDATA")
                .filter(|path| !path.is_empty())
                .map(|path| std::path::PathBuf::from(path).join("Nioh3ScrollGenerator"));
            let roots = state_roots::resolve(
                || app.path().app_data_dir().map_err(std::io::Error::other),
                legacy_settings.as_deref(),
                profile,
                test_root,
            )?;
            // Copy only small broker-owned files, never the Chromium profile.
            if roots.mode == state_roots::ProfileMode::System {
                if let Some(roaming) = std::env::var_os("APPDATA") {
                    let previous = std::path::PathBuf::from(roaming).join("nioh3-scroll-editor-v2");
                    roots.migrate_legacy_broker_files(&previous)?;
                }
            }
            let profile_root = roots.profile;
            let data = roots.data;
            storage::log(&data, "startup", env!("CARGO_PKG_VERSION"));
            storage::log(&data, "edition", EDITION);
            worker::initialize_game_install(&profile_root);
            let pc30001 = pc30001::Binding::for_install(&profile_root);
            // Record the resolved worker graph at startup. A packaged acceptance
            // can then read the identity of the worker the *host* resolved
            // instead of inferring it from a separately spawned binary.
            log_resolved_workers(&root, &data, packaged);
            if packaged
                && package::verify(&root)
                    .map_err(std::io::Error::other)?
                    .version
                    != env!("CARGO_PKG_VERSION")
            {
                return Err("PACKAGE_VERSION_MISMATCH".into());
            }
            if std::env::var_os("NIOH3_ONEFILE_EXE").is_some() {
                storage::log(&data, "onefile-runtime", "status=ok");
            }
            #[cfg(feature = "online")]
            let updater = update::Updater::new(
                profile_root.join("updates"), roots.mode, packaged, || {
                    let older = legacy_settings.as_deref()?;
                    let default = app.path().app_data_dir().ok()?;
                    (profile_root == default).then_some(older)
                },
            );
            #[cfg(feature = "online")]
            let telemetry = telemetry::Telemetry::new(profile_root.clone());
            let webview_data = profile_root.join("webview");
            app.manage(State {
                pc30001,
                broker: Arc::new(Broker::new(root.clone(), profile_root, data, packaged)),
                #[cfg(feature = "online")]
                updater,
                #[cfg(feature = "online")]
                telemetry,
                last_exported_loadout: std::sync::Mutex::new(None),
                packaged,
                quitting: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                close_review: close_review::CloseReview::default(),
            });
            let mut window =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                    .data_directory(webview_data)
                    .on_navigation(trusted);
            let mut browser_args = Vec::new();
            #[cfg(not(feature = "online"))]
            browser_args.push(OFFLINE_BROWSER_ARGS.to_string());
            if let Some(port) = test_debug_port() {
                browser_args.push(format!("--remote-debugging-port={port}"));
            }
            if !browser_args.is_empty() {
                window = window.additional_browser_args(&browser_args.join(" "));
            }
            window.build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<State>();
                if state.quitting.load(Ordering::SeqCst) {
                    return;
                }
                api.prevent_close();
                if state.closing.load(Ordering::SeqCst) { return; }
                let decision = state.close_review.decide();
                match decision {
                    close_review::Decision::Pending => return,
                    close_review::Decision::Proceed if state.closing.swap(true, Ordering::SeqCst) => return,
                    _ => {}
                }
                let app = window.app_handle().clone();
                let window = window.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<State>();
                    if let close_review::Decision::Ask(question) = decision {
                        // Keep the broker operational while the user decides.
                        let dialog_window = window.clone();
                        let accepted = tauri::async_runtime::spawn_blocking(move || question.confirm(&dialog_window)).await.unwrap_or(false);
                        let proceed = accepted && !state.closing.swap(true, Ordering::SeqCst);
                        state.close_review.finish();
                        if !proceed { return; }
                    }
                    let deadline = tokio::time::Instant::now() + CLOSE_GRACE;
                    let shutdown = || async {
                        #[cfg(feature = "online")]
                        {
                            let (workers, visual) =
                                tokio::join!(state.broker.shutdown(), visual_addon::shutdown());
                            workers && visual
                        }
                        #[cfg(not(feature = "online"))]
                        state.broker.shutdown().await
                    };
                    let mut clean = tokio::time::timeout_at(deadline, shutdown())
                        .await
                        .unwrap_or(false);
                    if !clean {
                        // The player asked to close: the window goes away now and
                        // an in-flight operation gets a bounded chance to finish.
                        let _ = window.hide();
                        while !clean && tokio::time::Instant::now() < deadline {
                            tokio::time::sleep_until(deadline.min(
                                tokio::time::Instant::now() + std::time::Duration::from_millis(500),
                            ))
                            .await;
                            clean = tokio::time::timeout_at(deadline, shutdown())
                                .await
                                .unwrap_or(false);
                        }
                        if !clean {
                            storage::log(
                                &state.broker.data,
                                "shutdown",
                                "workers or visual operations still busy after the close grace period",
                            );
                        }
                    }
                    #[cfg(feature = "online")]
                    match state.updater.finish_close(clean).await {
                        update::CloseOutcome::Exit => {}
                        update::CloseOutcome::Resume => {
                            visual_addon::reopen();
                            state.closing.store(false, Ordering::SeqCst);
                            let _ = window.show();
                            return;
                        }
                        update::CloseOutcome::Launch => {
                            let target = std::env::current_exe()
                                .ok()
                                .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
                            let result = match target {
                                Some(target) => state.updater.launch(&target).await,
                                None => Err("UPDATE_TARGET_INVALID".into()),
                            };
                            if let Err(error) = result {
                                state.updater.release_install().await;
                                visual_addon::reopen();
                                state.closing.store(false, Ordering::SeqCst);
                                let _ = window.show();
                                let failure =
                                    update::Failure::local(update::Step::Install, &error);
                                storage::log(
                                    &state.broker.data,
                                    "update",
                                    &failure.log_line(false),
                                );
                                app.dialog()
                                    .message(install_refused(&failure))
                                    .blocking_show();
                                return;
                            }
                        }
                    }
                    state.quitting.store(true, Ordering::SeqCst);
                    app.exit(0);
                });
            }
        })
        .invoke_handler(tauri::generate_handler![desktop_request])
        .run(tauri::generate_context!())
        .expect("Tauri application startup failed");
}

#[cfg(test)]
#[path = "../../../../tools/pc30001_test_input.rs"]
mod pc30001_test_input;
