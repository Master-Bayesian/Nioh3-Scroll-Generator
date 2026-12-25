//! Opt-out anonymous daily usage telemetry.
//!
//! Sends at most one heartbeat per `(UTC YYYY-MM-DD, app_version)` containing
//! only a lowercase hex SHA-256 hash of a random per-install UUID, the app
//! version, update channel, UI locale, and sanitized numeric game version.
//! Never sends the raw install ID, IP, username, Steam ID, machine name, or
//! save data.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{File, OpenOptions, TryLockError},
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::Mutex;

pub const DEFAULT_ENDPOINT: &str = "https://nioh3-stats.masterbayesian.com/v1/heartbeat";
const TRUSTED_HOST: &str = "nioh3-stats.masterbayesian.com";
const STATE_FILE: &str = "telemetry.json";
const STATE_LOCK_FILE: &str = "telemetry.state.lock";
const LOCK_FILE: &str = "telemetry.inflight.lock";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryState {
    pub enabled: bool,
    #[serde(default)]
    pub install_id: Option<String>,
    #[serde(default)]
    pub last_sent_day: Option<String>,
    #[serde(default)]
    pub last_sent_version: Option<String>,
    #[serde(default)]
    pub sent_versions: Vec<String>,
}

impl Default for TelemetryState {
    fn default() -> Self {
        Self {
            enabled: true,
            install_id: None,
            last_sent_day: None,
            last_sent_version: None,
            sent_versions: Vec::new(),
        }
    }
}

impl TelemetryState {
    fn already_sent_for(&self, day: &str, app_version: &str) -> bool {
        if self.last_sent_day.as_deref() != Some(day) {
            return false;
        }
        self.sent_versions.iter().any(|v| v == app_version)
            || self.last_sent_version.as_deref() == Some(app_version)
    }

    fn record_sent(&mut self, day: &str, app_version: &str) {
        if self.last_sent_day.as_deref() != Some(day) {
            self.sent_versions.clear();
            self.last_sent_day = Some(day.to_owned());
        } else if self.sent_versions.is_empty() {
            if let Some(legacy) = self.last_sent_version.clone() {
                self.sent_versions.push(legacy);
            }
        }
        if !self.sent_versions.iter().any(|v| v == app_version) {
            self.sent_versions.push(app_version.to_owned());
        }
        self.last_sent_version = Some(app_version.to_owned());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TelemetryStateLoad {
    Missing,
    Loaded(TelemetryState),
    Corrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryOutcome {
    DisabledByEnv,
    DisabledByUser,
    StateCorrupted,
    AlreadyReportedToday,
    AlreadyInFlight,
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

/// OS-owned exclusive advisory file lock.
///
/// Lock files are opened create-if-missing and are never unlinked on drop, so
/// the kernel automatically releases ownership on drop or process termination
/// without path-based deletion races.
struct OsFileLock {
    file: File,
}

impl OsFileLock {
    fn open_lock_file(path: &Path) -> std::io::Result<File> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
    }

    fn try_acquire(path: &Path) -> std::io::Result<Option<Self>> {
        let file = Self::open_lock_file(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(err),
        }
    }

    fn acquire_blocking(path: &Path) -> std::io::Result<Self> {
        let file = Self::open_lock_file(path)?;
        file.lock()?;
        Ok(Self { file })
    }
}

impl Drop for OsFileLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

struct InFlightGuard {
    set: Arc<std::sync::Mutex<HashSet<(String, String)>>>,
    key: (String, String),
    _file_lock: OsFileLock,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = self.set.lock() {
            set.remove(&self.key);
        }
    }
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
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let allowed = match url.scheme() {
        "https" => url.host_str() == Some(TRUSTED_HOST) && url.port().is_none(),
        "http" => {
            matches!(url.host_str(), Some("127.0.0.1") | Some("[::1]")) && url.port().is_some()
        }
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
    let mut count = 0usize;
    for part in raw.split('.') {
        if part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return "unknown".to_owned();
        }
        count += 1;
        if count > 4 {
            return "unknown".to_owned();
        }
    }
    if (2..=4).contains(&count) {
        raw.to_owned()
    } else {
        "unknown".to_owned()
    }
}

pub struct Telemetry {
    data_dir: PathBuf,
    lock: Mutex<()>,
    in_flight: Arc<std::sync::Mutex<HashSet<(String, String)>>>,
    #[cfg(test)]
    endpoint_override: Option<Option<String>>,
}

impl Telemetry {
    pub fn new(data_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            lock: Mutex::new(()),
            in_flight: Arc::new(std::sync::Mutex::new(HashSet::new())),
            #[cfg(test)]
            endpoint_override: None,
        })
    }

    #[cfg(test)]
    fn with_endpoint(data_dir: PathBuf, endpoint: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            lock: Mutex::new(()),
            in_flight: Arc::new(std::sync::Mutex::new(HashSet::new())),
            endpoint_override: Some(endpoint),
        })
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join(STATE_FILE)
    }

    fn state_lock_path(&self) -> PathBuf {
        self.data_dir.join(STATE_LOCK_FILE)
    }

    fn lock_path(&self) -> PathBuf {
        self.data_dir.join(LOCK_FILE)
    }

    fn effective_endpoint(&self) -> Option<String> {
        #[cfg(test)]
        if let Some(ref overridden) = self.endpoint_override {
            return overridden.as_deref().and_then(validate_endpoint);
        }
        let disable = std::env::var("NIOH3_DISABLE_TELEMETRY").ok();
        let endpoint = std::env::var("NIOH3_TELEMETRY_ENDPOINT").ok();
        resolve_endpoint(disable.as_deref(), endpoint.as_deref())
    }

    fn read_state_checked(&self, _state_lock: &OsFileLock) -> TelemetryStateLoad {
        match std::fs::read(self.state_path()) {
            Ok(bytes) => match serde_json::from_slice::<TelemetryState>(&bytes) {
                Ok(state) => TelemetryStateLoad::Loaded(state),
                Err(_) => TelemetryStateLoad::Corrupted,
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => TelemetryStateLoad::Missing,
            Err(_) => TelemetryStateLoad::Corrupted,
        }
    }

    #[cfg(test)]
    fn read_state(&self) -> TelemetryState {
        let state_lock = OsFileLock::acquire_blocking(&self.state_lock_path()).unwrap();
        match self.read_state_checked(&state_lock) {
            TelemetryStateLoad::Loaded(state) => state,
            TelemetryStateLoad::Missing => TelemetryState::default(),
            TelemetryStateLoad::Corrupted => panic!("telemetry.json unexpectedly corrupted"),
        }
    }

    fn write_state(&self, state: &TelemetryState, _state_lock: &OsFileLock) -> Result<(), String> {
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec(state).map_err(|e| e.to_string())?;
        let temp_path = self
            .data_dir
            .join(format!("telemetry.{}.tmp", uuid::Uuid::new_v4()));
        let write_result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temp_path, self.state_path())
        })();
        if write_result.is_err() {
            let _ = std::fs::remove_file(&temp_path);
        }
        write_result.map_err(|e| e.to_string())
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
        let Ok(state_lock) = OsFileLock::acquire_blocking(&self.state_lock_path()) else {
            return TelemetryStatus {
                enabled: false,
                disabled_by_env: self.effective_endpoint().is_none(),
                last_sent_day: None,
                last_sent_version: None,
            };
        };
        match self.read_state_checked(&state_lock) {
            TelemetryStateLoad::Missing => self.status_from(&TelemetryState::default()),
            TelemetryStateLoad::Loaded(state) => self.status_from(&state),
            TelemetryStateLoad::Corrupted => TelemetryStatus {
                enabled: false,
                disabled_by_env: self.effective_endpoint().is_none(),
                last_sent_day: None,
                last_sent_version: None,
            },
        }
    }

    pub async fn set_enabled(&self, enabled: bool) -> Result<TelemetryStatus, String> {
        let _guard = self.lock.lock().await;
        let state_lock =
            OsFileLock::acquire_blocking(&self.state_lock_path()).map_err(|e| e.to_string())?;
        let mut state = match self.read_state_checked(&state_lock) {
            TelemetryStateLoad::Loaded(existing) => existing,
            TelemetryStateLoad::Missing | TelemetryStateLoad::Corrupted => {
                TelemetryState::default()
            }
        };
        state.enabled = enabled;
        if !enabled {
            state.install_id = None;
        }
        self.write_state(&state, &state_lock)?;
        Ok(self.status_from(&state))
    }

    pub fn spawn_ping(
        self: &Arc<Self>,
        channel: String,
        locale: String,
        game_version: String,
    ) -> bool {
        if self.effective_endpoint().is_none() {
            return false;
        }
        let telemetry = self.clone();
        tokio::spawn(async move {
            let day = today_utc();
            let _ = telemetry
                .ping_once(
                    &channel,
                    &locale,
                    &game_version,
                    env!("CARGO_PKG_VERSION"),
                    &day,
                )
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

        // Acquire the cross-process dispatch lock before reading state so a
        // contender never acts on a pre-send snapshot or races on stale cleanup.
        let file_lock = match OsFileLock::try_acquire(&self.lock_path()) {
            Ok(Some(lock)) => lock,
            Ok(None) => return TelemetryOutcome::AlreadyInFlight,
            Err(_) => return TelemetryOutcome::FailedIgnored,
        };

        let key = (day.to_owned(), app_version.to_owned());
        let (used_install_id, in_flight_guard) = {
            let _guard = self.lock.lock().await;
            let Ok(state_lock) = OsFileLock::acquire_blocking(&self.state_lock_path()) else {
                return TelemetryOutcome::FailedIgnored;
            };
            let mut state = match self.read_state_checked(&state_lock) {
                TelemetryStateLoad::Missing => TelemetryState::default(),
                TelemetryStateLoad::Loaded(existing) => existing,
                TelemetryStateLoad::Corrupted => return TelemetryOutcome::StateCorrupted,
            };
            if !state.enabled {
                return TelemetryOutcome::DisabledByUser;
            }
            if state.already_sent_for(day, app_version) {
                return TelemetryOutcome::AlreadyReportedToday;
            }
            {
                let mut active = match self.in_flight.lock() {
                    Ok(guard) => guard,
                    Err(_) => return TelemetryOutcome::FailedIgnored,
                };
                if active.contains(&key) {
                    return TelemetryOutcome::AlreadyInFlight;
                }
                active.insert(key.clone());
            }
            let guard = InFlightGuard {
                set: self.in_flight.clone(),
                key: key.clone(),
                _file_lock: file_lock,
            };

            if state.install_id.is_none() {
                state.install_id = Some(uuid::Uuid::new_v4().to_string());
                if self.write_state(&state, &state_lock).is_err() {
                    return TelemetryOutcome::FailedIgnored;
                }
            }
            match state.install_id {
                Some(id) => (id, guard),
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
            .redirect(reqwest::redirect::Policy::none())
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

        {
            let _guard = self.lock.lock().await;
            let Ok(state_lock) = OsFileLock::acquire_blocking(&self.state_lock_path()) else {
                return TelemetryOutcome::FailedIgnored;
            };
            if let TelemetryStateLoad::Loaded(mut state) = self.read_state_checked(&state_lock) {
                if state.enabled && state.install_id.as_deref() == Some(&used_install_id) {
                    state.record_sent(day, app_version);
                    if self.write_state(&state, &state_lock).is_err() {
                        return TelemetryOutcome::FailedIgnored;
                    }
                }
            }
        }
        drop(in_flight_guard);
        TelemetryOutcome::Sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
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

    async fn read_http_body(socket: &mut tokio::net::TcpStream) -> Option<String> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = socket.read(&mut chunk).await.unwrap_or(0);
            if n == 0 {
                return None;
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
                    return Some(
                        String::from_utf8_lossy(&buf[pos + 4..pos + 4 + content_len]).into_owned(),
                    );
                }
            }
        }
    }

    async fn mock_server(
        status_line: &'static str,
    ) -> (String, tokio::task::JoinHandle<Option<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/v1/heartbeat", addr.port());
        let handle = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return None;
            };
            let body = read_http_body(&mut socket).await?;
            let response =
                format!("HTTP/1.1 {status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = socket.write_all(response.as_bytes()).await;
            Some(body)
        });
        (url, handle)
    }

    async fn counting_mock_server(
        status_line: &'static str,
        delay: Duration,
    ) -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/v1/heartbeat", addr.port());
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let count_inner = count_clone.clone();
                tokio::spawn(async move {
                    if read_http_body(&mut socket).await.is_some() {
                        count_inner.fetch_add(1, Ordering::SeqCst);
                        if !delay.is_zero() {
                            tokio::time::sleep(delay).await;
                        }
                        let response = format!(
                            "HTTP/1.1 {status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = socket.write_all(response.as_bytes()).await;
                    }
                });
            }
        });
        (url, count, handle)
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
        assert_eq!(
            resolve_endpoint(None, None).as_deref(),
            Some(DEFAULT_ENDPOINT)
        );
        assert_eq!(resolve_endpoint(Some("1"), None), None);
        assert_eq!(resolve_endpoint(Some("TRUE"), None), None);
        assert_eq!(resolve_endpoint(Some("yes"), None), None);
        assert_eq!(
            resolve_endpoint(Some("0"), None).as_deref(),
            Some(DEFAULT_ENDPOINT)
        );
        assert_eq!(resolve_endpoint(None, Some("")), None);
        assert_eq!(resolve_endpoint(None, Some("   ")), None);

        // Trusted production HTTPS endpoint (exact host, default port, no userinfo).
        assert_eq!(
            resolve_endpoint(
                None,
                Some("https://nioh3-stats.masterbayesian.com/v1/heartbeat")
            )
            .as_deref(),
            Some("https://nioh3-stats.masterbayesian.com/v1/heartbeat")
        );
        // Loopback test fixtures with explicit port.
        assert_eq!(
            resolve_endpoint(None, Some("http://127.0.0.1:8080/v1/heartbeat")).as_deref(),
            Some("http://127.0.0.1:8080/v1/heartbeat")
        );
        assert_eq!(
            resolve_endpoint(None, Some("http://[::1]:8080/v1/heartbeat")).as_deref(),
            Some("http://[::1]:8080/v1/heartbeat")
        );

        // Rejected: arbitrary external HTTPS, private IPs, alternate ports, userinfo, non-loopback HTTP.
        assert_eq!(resolve_endpoint(None, Some("https://example.com/hb")), None);
        assert_eq!(resolve_endpoint(None, Some("https://10.0.0.1/hb")), None);
        assert_eq!(resolve_endpoint(None, Some("https://192.168.1.1/hb")), None);
        assert_eq!(
            resolve_endpoint(None, Some("https://169.254.169.254/latest")),
            None
        );
        assert_eq!(
            resolve_endpoint(
                None,
                Some("https://nioh3-stats.masterbayesian.com:8443/v1/heartbeat")
            ),
            None
        );
        assert_eq!(
            resolve_endpoint(
                None,
                Some("https://user:pass@nioh3-stats.masterbayesian.com/v1/heartbeat")
            ),
            None
        );
        assert_eq!(
            resolve_endpoint(None, Some("http://user:pass@127.0.0.1:8080/v1/heartbeat")),
            None
        );
        assert_eq!(
            resolve_endpoint(None, Some("http://127.0.0.1/v1/heartbeat")),
            None
        );
        assert_eq!(resolve_endpoint(None, Some("http://example.com/hb")), None);
        assert_eq!(resolve_endpoint(None, Some("ftp://127.0.0.1:21/hb")), None);
        assert_eq!(resolve_endpoint(None, Some("not a url")), None);
    }

    #[test]
    fn game_version_sanitization_accepts_only_dotted_numeric_versions() {
        assert_eq!(normalize_game_version("2.0.2.0"), "2.0.2.0");
        assert_eq!(normalize_game_version("3.0.1.0"), "3.0.1.0");
        assert_eq!(normalize_game_version("3.0.2.0"), "3.0.2.0");
        assert_eq!(normalize_game_version("3.1.1.0"), "3.1.1.0");
        assert_eq!(normalize_game_version("3.00.01"), "3.00.01");
        assert_eq!(normalize_game_version("3.01.01"), "3.01.01");
        assert_eq!(normalize_game_version("3.0"), "3.0");

        assert_eq!(normalize_game_version(" 3.0.2.0 "), "unknown");
        assert_eq!(normalize_game_version("\n3.0.1.0"), "unknown");
        assert_eq!(normalize_game_version("3.0.2.0\n"), "unknown");
        assert_eq!(normalize_game_version("\t3.00"), "unknown");
        assert_eq!(normalize_game_version(""), "unknown");
        assert_eq!(normalize_game_version("3"), "unknown");
        assert_eq!(normalize_game_version("1.2.3.4.5"), "unknown");
        assert_eq!(normalize_game_version("3.0..1"), "unknown");
        assert_eq!(normalize_game_version("3.0.1."), "unknown");
        assert_eq!(normalize_game_version("v3.0.1.0"), "unknown");
        assert_eq!(normalize_game_version("3.0.1.0-beta"), "unknown");
        assert_eq!(normalize_game_version("3.0.12345.0"), "unknown");
        assert_eq!(normalize_game_version("76561198012345678"), "unknown");
        assert_eq!(normalize_game_version(r"C:\Users\alice\Nioh3"), "unknown");
        assert_eq!(normalize_game_version("arbitrary text"), "unknown");
    }

    #[tokio::test]
    async fn missing_or_misspelled_enabled_field_fails_closed() {
        for (name, payload) in [
            ("empty-object", br#"{}"#.as_slice()),
            ("misspelled-enabled", br#"{"enabld": false}"#.as_slice()),
        ] {
            let dir = temp_dir(name);
            let state_path = dir.join(STATE_FILE);
            std::fs::write(&state_path, payload).unwrap();

            let (url, count, server) = counting_mock_server("204 No Content", Duration::ZERO).await;
            let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

            let status = telemetry.status().await;
            assert!(!status.enabled, "{name} must report disabled");
            assert_eq!(status.last_sent_day, None);
            assert_eq!(status.last_sent_version, None);

            let outcome = telemetry
                .ping_once("stable", "zh-CN", "3.0.2.0", "0.8.19", "2026-12-18")
                .await;
            assert_eq!(outcome, TelemetryOutcome::StateCorrupted, "{name}");
            assert_eq!(
                count.load(Ordering::SeqCst),
                0,
                "{name} must send 0 HTTP requests"
            );
            assert_eq!(
                std::fs::read(&state_path).unwrap(),
                payload,
                "{name} must leave telemetry.json untouched"
            );
            assert!(
                OsFileLock::try_acquire(&dir.join(LOCK_FILE))
                    .unwrap()
                    .is_some(),
                "{name} must release dispatch lock"
            );

            server.abort();
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[tokio::test]
    async fn corrupt_state_fails_closed_until_explicit_set_enabled() {
        let dir = temp_dir("corrupt-state");
        let corrupt_bytes = br#"{"enabled": false, "install_id": "abc"#;
        std::fs::write(dir.join(STATE_FILE), corrupt_bytes).unwrap();

        let (url, count, server) = counting_mock_server("204 No Content", Duration::ZERO).await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        let status = telemetry.status().await;
        assert!(!status.enabled, "corrupt state must report disabled");
        assert_eq!(status.last_sent_day, None);
        assert_eq!(status.last_sent_version, None);

        let outcome = telemetry
            .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(outcome, TelemetryOutcome::StateCorrupted);
        assert_eq!(count.load(Ordering::SeqCst), 0, "must send 0 HTTP requests");
        assert_eq!(
            std::fs::read(dir.join(STATE_FILE)).unwrap(),
            corrupt_bytes,
            "corrupt telemetry.json must remain untouched"
        );
        assert!(OsFileLock::try_acquire(&dir.join(LOCK_FILE))
            .unwrap()
            .is_some());

        // Explicit set_enabled(false) recovers cleanly.
        let off = telemetry.set_enabled(false).await.unwrap();
        assert!(!off.enabled);
        assert_eq!(telemetry.read_state().install_id, None);
        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::DisabledByUser
        );
        assert_eq!(count.load(Ordering::SeqCst), 0);

        // Explicit set_enabled(true) allows dispatch again.
        let on = telemetry.set_enabled(true).await.unwrap();
        assert!(on.enabled);
        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        assert_eq!(count.load(Ordering::SeqCst), 1);

        server.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn redirect_307_is_not_followed_and_does_not_record_sent() {
        let dir = temp_dir("redirect-307");
        let (target_url, target_count, target_server) =
            counting_mock_server("204 No Content", Duration::ZERO).await;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let redirect_url = format!("http://127.0.0.1:{}/v1/heartbeat", addr.port());
        let redirect_server = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let _ = read_http_body(&mut socket).await;
            let response = format!(
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: {target_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });

        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(redirect_url));
        let outcome = telemetry
            .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        let _ = redirect_server.await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        assert_eq!(outcome, TelemetryOutcome::FailedIgnored);
        assert_eq!(
            target_count.load(Ordering::SeqCst),
            0,
            "redirect target must receive no follow-up request"
        );
        let saved = telemetry.read_state();
        assert_eq!(saved.last_sent_day, None);
        assert!(saved.sent_versions.is_empty());

        target_server.abort();
        let _ = std::fs::remove_dir_all(dir);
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
        assert_eq!(saved.sent_versions, vec!["0.8.19".to_owned()]);
        let leftover_tmps: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftover_tmps.is_empty(), "temp files must be cleaned up");

        // Duplicate same-day + same-version ping is suppressed.
        let duplicate = telemetry
            .ping_once("beta", "en-US", "3.0.1.0", "0.8.19", "2026-12-18")
            .await;
        assert_eq!(duplicate, TelemetryOutcome::AlreadyReportedToday);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn concurrent_pings_send_exactly_one_request() {
        let dir = temp_dir("concurrent-dedup");
        let (url, count, server) =
            counting_mock_server("204 No Content", Duration::from_millis(150)).await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        let t1 = telemetry.clone();
        let t2 = telemetry.clone();
        let (r1, r2) = tokio::join!(
            t1.ping_once("stable", "zh-CN", "3.0.2.0", "0.8.19", "2026-12-18"),
            t2.ping_once("stable", "zh-CN", "3.0.2.0", "0.8.19", "2026-12-18"),
        );

        let outcomes = [r1, r2];
        assert!(outcomes.contains(&TelemetryOutcome::Sent));
        assert!(outcomes.contains(&TelemetryOutcome::AlreadyInFlight));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(OsFileLock::try_acquire(&dir.join(LOCK_FILE))
            .unwrap()
            .is_some());

        server.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn same_day_version_aba_sends_each_version_once() {
        let dir = temp_dir("aba-dedup");
        let (url, count, server) = counting_mock_server("204 No Content", Duration::ZERO).await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.20", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::AlreadyReportedToday
        );
        assert_eq!(count.load(Ordering::SeqCst), 2);
        let saved = telemetry.read_state();
        assert_eq!(
            saved.sent_versions,
            vec!["0.8.19".to_owned(), "0.8.20".to_owned()]
        );

        // Next UTC day resets sent_versions.
        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-19")
                .await,
            TelemetryOutcome::Sent
        );
        assert_eq!(count.load(Ordering::SeqCst), 3);
        assert_eq!(
            telemetry.read_state().sent_versions,
            vec!["0.8.19".to_owned()]
        );

        server.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn cross_process_os_lock_blocks_while_held_and_releases_on_drop() {
        let dir = temp_dir("cross-process-os-lock");
        let lock_path = dir.join(LOCK_FILE);
        let (url, count, server) = counting_mock_server("204 No Content", Duration::ZERO).await;
        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));

        // Hold an external OS exclusive lock on telemetry.inflight.lock.
        let external_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .unwrap();
        external_lock.lock().unwrap();

        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::AlreadyInFlight
        );
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert!(!dir.join(STATE_FILE).exists());

        // Dropping the external handle releases the kernel lock immediately.
        drop(external_lock);

        assert_eq!(
            telemetry
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(OsFileLock::try_acquire(&lock_path).unwrap().is_some());

        server.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn concurrent_opt_out_during_inflight_post_is_not_overwritten() {
        let dir = temp_dir("concurrent-opt-out");
        let (received_tx, received_rx) = tokio::sync::oneshot::channel::<()>();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/v1/heartbeat", addr.port());
        let server = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let _ = read_http_body(&mut socket).await;
            let _ = received_tx.send(());
            let _ = release_rx.await;
            let response =
                "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = socket.write_all(response.as_bytes()).await;
        });

        let telemetry = Telemetry::with_endpoint(dir.clone(), Some(url));
        let ping_task = {
            let t = telemetry.clone();
            tokio::spawn(async move {
                t.ping_once("stable", "zh-CN", "3.0.2.0", "0.8.19", "2026-12-18")
                    .await
            })
        };

        // Wait until ping_once has persisted install_id, released state lock,
        // and sent the HTTP POST.
        received_rx.await.unwrap();

        // Opt out while the HTTP request is still in flight.
        let off = telemetry.set_enabled(false).await.unwrap();
        assert!(!off.enabled);
        let mid = telemetry.read_state();
        assert!(!mid.enabled);
        assert_eq!(mid.install_id, None);

        // Allow the late 204 response to arrive and complete ping_once.
        let _ = release_tx.send(());
        let _ = ping_task.await.unwrap();
        let _ = server.await;

        let final_state = telemetry.read_state();
        assert!(
            !final_state.enabled,
            "late 204 must not re-enable telemetry"
        );
        assert_eq!(
            final_state.install_id, None,
            "late 204 must not restore install_id"
        );
        assert_eq!(final_state.last_sent_day, None);
        assert!(final_state.sent_versions.is_empty());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn server_500_releases_reservation_and_allows_retry() {
        let dir = temp_dir("server-500-retry");
        let (url_500, server_500) = mock_server("500 Internal Server Error").await;
        let telemetry_500 = Telemetry::with_endpoint(dir.clone(), Some(url_500));

        let outcome = telemetry_500
            .ping_once("stable", "zh-CN", "unknown", "0.8.19", "2026-12-18")
            .await;
        let _ = server_500.await.unwrap();
        assert_eq!(outcome, TelemetryOutcome::FailedIgnored);
        assert_eq!(telemetry_500.read_state().last_sent_day, None);
        assert_eq!(telemetry_500.read_state().last_sent_version, None);
        assert!(telemetry_500.read_state().sent_versions.is_empty());
        assert!(OsFileLock::try_acquire(&dir.join(LOCK_FILE))
            .unwrap()
            .is_some());

        // Subsequent retry with 204 succeeds using the same Telemetry instance.
        let (url_204, server_204) = mock_server("204 No Content").await;
        let telemetry_204 = Telemetry {
            data_dir: dir.clone(),
            lock: Mutex::new(()),
            in_flight: telemetry_500.in_flight.clone(),
            endpoint_override: Some(Some(url_204)),
        };
        assert_eq!(
            telemetry_204
                .ping_once("stable", "zh-CN", "3.0.1.0", "0.8.19", "2026-12-18")
                .await,
            TelemetryOutcome::Sent
        );
        let _ = server_204.await.unwrap();
        assert_eq!(
            telemetry_204.read_state().sent_versions,
            vec!["0.8.19".to_owned()]
        );

        // Unreachable port (listen then immediately drop).
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let unreachable = Telemetry::with_endpoint(
            dir.clone(),
            Some(format!("http://127.0.0.1:{port}/v1/heartbeat")),
        );
        let outcome2 = unreachable
            .ping_once("stable", "zh-CN", "unknown", "0.8.20", "2026-12-18")
            .await;
        assert_eq!(outcome2, TelemetryOutcome::FailedIgnored);
        assert_eq!(
            unreachable.read_state().sent_versions,
            vec!["0.8.19".to_owned()]
        );
        assert!(OsFileLock::try_acquire(&dir.join(LOCK_FILE))
            .unwrap()
            .is_some());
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
}
