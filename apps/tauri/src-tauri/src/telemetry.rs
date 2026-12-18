//! Opt-out anonymous daily usage telemetry.
//!
//! Sends at most one heartbeat per `(UTC YYYY-MM-DD, app_version)` containing
//! only a lowercase hex SHA-256 hash of a random per-install UUID, the app
//! version, update channel, UI locale, and detected game version. Never sends
//! the raw install ID, IP, username, Steam ID, machine name, or save data.

use crate::storage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;

pub const DEFAULT_ENDPOINT: &str = "https://nioh3-stats.masterbayesian.com/v1/heartbeat";
const STATE_FILE: &str = "telemetry.json";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_GAME_VERSION_LEN: usize = 64;

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryState {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub install_id: Option<String>,
    #[serde(default)]
    pub last_sent_day: Option<String>,
    #[serde(default)]
    pub last_sent_version: Option<String>,
}

impl Default for TelemetryState {
    fn default() -> Self {
        Self {
            enabled: true,
            install_id: None,
            last_sent_day: None,
            last_sent_version: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryOutcome {
    DisabledByEnv,
    DisabledByUser,
    AlreadyReportedToday,
    Sent,
    FailedIgnored,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryStatus {
    pub enabled: bool,
    pub disabled_by_env: bool,
    pub last_sent_day: Option<String>,
    pub last_sent_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeartbeatPayload {
    pub client_hash: String,
    pub app_version: String,
    pub channel: String,
    pub locale: String,
    pub game_version: String,
}

fn is_disabled_flag(value: Option<&str>) -> bool {
    value.is_some_and(|raw| {
        let trimmed = raw.trim();
        trimmed == "1"
            || trimmed.eq_ignore_ascii_case("true")
            || trimmed.eq_ignore_ascii_case("yes")
    })
}

fn validate_endpoint(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let allowed = match url.scheme() {
        "https" => url.host_str().is_some_and(|h| !h.is_empty()),
        "http" => url.host_str() == Some("127.0.0.1"),
        _ => false,
    };
    allowed.then(|| url.to_string())
}

pub fn resolve_endpoint(disable_env: Option<&str>, endpoint_env: Option<&str>) -> Option<String> {
    if is_disabled_flag(disable_env) {
        return None;
    }
    match endpoint_env {
        None => Some(DEFAULT_ENDPOINT.to_owned()),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                validate_endpoint(trimmed)
            }
        }
    }
}

pub fn hash_install_id(install_id: &str) -> String {
    let digest = Sha256::digest(install_id.as_bytes());
    format!("{digest:x}")
}

fn today_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

fn normalize_channel(raw: &str) -> &'static str {
    if raw.trim() == "beta" {
        "beta"
    } else {
        "stable"
    }
}

fn normalize_locale(raw: &str) -> &'static str {
    match raw.trim() {
        "en-US" => "en-US",
        "ja-JP" => "ja-JP",
        _ => "zh-CN",
    }
}

fn normalize_game_version(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii() && !ch.is_ascii_control())
        .take(MAX_GAME_VERSION_LEN)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub struct Telemetry {
    data_dir: PathBuf,
    lock: Mutex<()>,
    #[cfg(test)]
    endpoint_override: Option<Option<String>>,
}

impl Telemetry {
    pub fn new(data_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            lock: Mutex::new(()),
            #[cfg(test)]
            endpoint_override: None,
        })
    }

    #[cfg(test)]
    fn with_endpoint(data_dir: PathBuf, endpoint: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            lock: Mutex::new(()),
            endpoint_override: Some(endpoint),
        })
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join(STATE_FILE)
    }

    fn effective_endpoint(&self) -> Option<String> {
        #[cfg(test)]
        if let Some(ref overridden) = self.endpoint_override {
            return overridden.clone();
        }
        let disable = std::env::var("NIOH3_DISABLE_TELEMETRY").ok();
        let endpoint = std::env::var("NIOH3_TELEMETRY_ENDPOINT").ok();
        resolve_endpoint(disable.as_deref(), endpoint.as_deref())
    }

    fn read_state(&self) -> TelemetryState {
        std::fs::read(self.state_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<TelemetryState>(&bytes).ok())
            .unwrap_or_default()
    }

    fn write_state(&self, state: &TelemetryState) -> Result<(), String> {
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let value = serde_json::to_value(state).map_err(|e| e.to_string())?;
        storage::write_json(&self.state_path(), &value)
    }

    fn status_from(&self, state: &TelemetryState) -> TelemetryStatus {
        TelemetryStatus {
            enabled: state.enabled,
            disabled_by_env: self.effective_endpoint().is_none(),
            last_sent_day: state.last_sent_day.clone(),
            last_sent_version: state.last_sent_version.clone(),
        }
    }

    pub async fn status(&self) -> TelemetryStatus {
        let _guard = self.lock.lock().await;
        let state = self.read_state();
        self.status_from(&state)
    }

    pub async fn set_enabled(&self, enabled: bool) -> Result<TelemetryStatus, String> {
        let _guard = self.lock.lock().await;
        let mut state = self.read_state();
        state.enabled = enabled;
        if !enabled {
            state.install_id = None;
        }
        self.write_state(&state)?;
        Ok(self.status_from(&state))
    }

    pub fn spawn_ping(self: &Arc<Self>, channel: String, locale: String, game_version: String) -> bool {
        if self.effective_endpoint().is_none() {
            return false;
        }
        let telemetry = self.clone();
        tokio::spawn(async move {
            let day = today_utc();
            let _ = telemetry
                .ping_once(&channel, &locale, &game_version, env!("CARGO_PKG_VERSION"), &day)
                .await;
        });
        true
    }

    pub async fn ping_once(
        &self,
        channel: &str,
        locale: &str,
        game_version: &str,
        app_version: &str,
        day: &str,
    ) -> TelemetryOutcome {
        let Some(endpoint) = self.effective_endpoint() else {
            return TelemetryOutcome::DisabledByEnv;
        };

        let used_install_id = {
            let _guard = self.lock.lock().await;
            let mut state = self.read_state();
            if !state.enabled {
                return TelemetryOutcome::DisabledByUser;
            }
            if state.install_id.is_none() {
                state.install_id = Some(uuid::Uuid::new_v4().to_string());
                if self.write_state(&state).is_err() {
                    return TelemetryOutcome::FailedIgnored;
                }
            }
            if state.last_sent_day.as_deref() == Some(day)
                && state.last_sent_version.as_deref() == Some(app_version)
            {
                return TelemetryOutcome::AlreadyReportedToday;
            }
            match state.install_id {
                Some(id) => id,
                None => return TelemetryOutcome::FailedIgnored,
            }
        };

        let payload = HeartbeatPayload {
            client_hash: hash_install_id(&used_install_id),
            app_version: app_version.to_owned(),
            channel: normalize_channel(channel).to_owned(),
            locale: normalize_locale(locale).to_owned(),
            game_version: normalize_game_version(game_version),
        };

        let Ok(client) = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent("Nioh3Studio")
            .build()
        else {
            return TelemetryOutcome::FailedIgnored;
        };

        let Ok(response) = client.post(&endpoint).json(&payload).send().await else {
            return TelemetryOutcome::FailedIgnored;
        };
        if !response.status().is_success() {
            return TelemetryOutcome::FailedIgnored;
        }

        let _guard = self.lock.lock().await;
        let mut state = self.read_state();
        if state.enabled && state.install_id.as_deref() == Some(&used_install_id) {
            state.last_sent_day = Some(day.to_owned());
            state.last_sent_version = Some(app_version.to_owned());
            let _ = self.write_state(&state);
        }
        TelemetryOutcome::Sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    fn temp_dir(name: &str) -> PathBuf {
        let base = std::env::var_os("NIOH3_BUILD_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("tmp")
            .join("telemetry-tests")
            .join(format!("{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        base
    }

    async fn mock_server(status_line: &'static str) -> (String, tokio::task::JoinHandle<Option<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/v1/heartbeat", addr.port());
        let handle = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return None;
            };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = socket.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header_text = String::from_utf8_lossy(&buf[..pos]);
                    let content_len = header_text
                        .lines()
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + content_len {
                        let body = String::from_utf8_lossy(&buf[pos + 4..pos + 4 + content_len])
                            .into_owned();
                        let response = format!(
                            "HTTP/1.1 {status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = socket.write_all(response.as_bytes()).await;
                        return Some(body);
                    }
                }
            }
            None
        });
        (url, handle)
    }

    #[tokio::test]
    async fn default_state_is_enabled_and_hash_is_64_lowercase_hex() {
        let dir = temp_dir("default-state");
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(DEFAULT_ENDPOINT.to_owned()));
        let status = telemetry.status().await;
        assert!(status.enabled);
        assert!(!status.disabled_by_env);
        assert_eq!(status.last_sent_day, None);
        assert_eq!(status.last_sent_version, None);

        let hash = hash_install_id("123e4567-e89b-12d3-a456-426614174000");
        assert_eq!(hash.len(), 64);
        assert!(hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn env_kill_switch_and_endpoint_validation() {
        assert_eq!(resolve_endpoint(None, None).as_deref(), Some(DEFAULT_ENDPOINT));
        assert_eq!(resolve_endpoint(Some("1"), None), None);
        assert_eq!(resolve_endpoint(Some("TRUE"), None), None);
        assert_eq!(resolve_endpoint(Some("yes"), None), None);
        assert_eq!(resolve_endpoint(Some("0"), None).as_deref(), Some(DEFAULT_ENDPOINT));
        assert_eq!(resolve_endpoint(None, Some("")), None);
        assert_eq!(resolve_endpoint(None, Some("   ")), None);
        assert_eq!(
            resolve_endpoint(None, Some("http://127.0.0.1:8080/v1/heartbeat")).as_deref(),
            Some("http://127.0.0.1:8080/v1/heartbeat")
        );
        assert_eq!(
            resolve_endpoint(None, Some("https://example.com/hb")).as_deref(),
            Some("https://example.com/hb")
        );
        assert_eq!(resolve_endpoint(None, Some("http://example.com/hb")), None);
        assert_eq!(resolve_endpoint(None, Some("ftp://127.0.0.1/hb")), None);
    }

    #[tokio::test]
    async fn env_disabled_blocks_ping_without_writing_state() {
        let dir = temp_dir("env-disabled");
        let telemetry = Telemetry::with_endpoint(dir.clone(), None);
        let outcome = telemetry
            .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(outcome, TelemetryOutcome::DisabledByEnv);
        assert!(!dir.join(STATE_FILE).exists());
        assert!(telemetry.status().await.disabled_by_env);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn loopback_204_records_day_version_and_suppresses_duplicate() {
        let dir = temp_dir("loopback-204");
        let (url, server) = mock_server("204 No Content").await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        let outcome = telemetry
            .ping_once("beta", "en-US", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(outcome, TelemetryOutcome::Sent);

        let body = server.await.unwrap().expect("server received POST body");
        let payload: serde_json::Value = serde_json::from_str(&body).unwrap();
        let saved = telemetry.read_state();
        let install_id = saved.install_id.expect("install_id persisted");

        assert_eq!(
            payload.as_object().unwrap().len(),
            5,
            "payload must contain only the 5 documented fields"
        );
        assert_eq!(payload["client_hash"], hash_install_id(&install_id));
        assert_ne!(payload["client_hash"], install_id);
        assert_eq!(payload["app_version"], "0.8.19");
        assert_eq!(payload["channel"], "beta");
        assert_eq!(payload["locale"], "en-US");
        assert_eq!(payload["game_version"], "3.0.1.0");
        assert_eq!(saved.last_sent_day.as_deref(), Some("2026-12-18"));
        assert_eq!(saved.last_sent_version.as_deref(), Some("0.8.19"));

        // Duplicate same-day + same-version ping is suppressed.
        let duplicate = telemetry
            .ping_once("beta", "en-US", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(duplicate, TelemetryOutcome::AlreadyReportedToday);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn opt_out_clears_install_id_and_re_opt_in_generates_fresh_id() {
        let dir = temp_dir("opt-out");
        let (url, server) = mock_server("204 No Content").await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        assert_eq!(
            telemetry
                .ping_once("stable", "ja-JP", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        let _ = server.await.unwrap();
        let first_id = telemetry.read_state().install_id.unwrap();

        let status_off = telemetry.set_enabled(false).await.unwrap();
        assert!(!status_off.enabled);
        assert_eq!(telemetry.read_state().install_id, None);
        assert_eq!(
            telemetry
                .ping_once("stable", "ja-JP", "3.0.1.0", "0.8.19", "2026-12-19")
                .await,
            TelemetryOutcome::DisabledByUser
        );
        assert_eq!(telemetry.read_state().install_id, None);

        let (url2, server2) = mock_server("204 No Content").await;
        let telemetry2 = Telemetry::with_endpoint(dir.clone(), Some(url2));
        let status_on = telemetry2.set_enabled(true).await.unwrap();
        assert!(status_on.enabled);
        assert_eq!(
            telemetry2
                .ping_once("stable", "ja-JP", "3.0.1.0", "0.8.19", "2026-12-19")
                .await,
            TelemetryOutcome::Sent
        );
        let _ = server2.await.unwrap();
        let second_id = telemetry2.read_state().install_id.unwrap();
        assert_ne!(first_id, second_id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn server_500_and_unreachable_fail_silently_without_updating_last_sent() {
        let dir = temp_dir("server-500");
        let (url, server) = mock_server("500 Internal Server Error").await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        let outcome = telemetry
            .ping_once("stable", "zh-CN", "unknown", "0.8.19", "2026-12-18")
            .await;
        let _ = server.await.unwrap();
        assert_eq!(outcome, TelemetryOutcome::FailedIgnored);
        assert_eq!(telemetry.read_state().last_sent_day, None);
        assert_eq!(telemetry.read_state().last_sent_version, None);

        // Unreachable port (listen then immediately drop).
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let unreachable = Telemetry::with_endpoint(
            dir.clone(),
            Some(format!("http://127.0.0.1:{port}/v1/heartbeat")),
        );
        let outcome2 = unreachable
            .ping_once("stable", "zh-CN", "unknown", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(outcome2, TelemetryOutcome::FailedIgnored);
        assert_eq!(unreachable.read_state().last_sent_day, None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
