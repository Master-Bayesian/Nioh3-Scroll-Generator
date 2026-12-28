use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::{oneshot, watch, Mutex},
    time::Instant,
};
use uuid::Uuid;

#[path = "worker_schemas.rs"]
mod worker_schemas;
use crate::broker::ReceiptBinding;
use worker_schemas::compile_schemas;

pub type Reply = Result<Value, String>;

/// The worker-backend manifest a staged Rust package carries.
///
/// `tools/stage_rust_workers.py` writes it and `tools/package_tauri.py` stages it
/// into `worker/worker-backend.json`. A packaged host must select the Rust
/// backend from this file rather than from a development environment flag, so a
/// released build can only run the worker graph that was actually built and
/// staged into it.
pub const WORKER_BACKEND_MANIFEST: &str = "worker/worker-backend.json";

/// The two roles one packaged manifest may map onto the staged binaries.
const PROTECTED_ROLES: [&str; 2] = ["save", "runtime"];
/// The refusal a protected host returns before starting a second job.
const HOST_BUSY: &str = "OPERATION_REJECTED: BUSY: protected operation is still running";
/// Up to three seconds of waiting for a short background job to finish.
const BUSY_RETRIES: u32 = 40;
const INTERNAL_JOB_POLL_LIMIT: Duration = Duration::from_secs(180);

fn worker_error(value: &Value) -> String {
    format!(
        "{}: {}",
        value["code"]
            .as_str()
            .filter(|code| !code.contains(':'))
            .unwrap_or("WORKER_ERROR"),
        value["message"].as_str().unwrap_or("")
    )
}
const BUSY_RETRY_MILLIS: u64 = 75;

/// Strip the Windows extended-length prefix so a canonicalized path can be
/// compared against an unresolved package root.
pub(crate) fn normalize_path(path: &Path) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    for prefix in ["\\\\?\\UNC\\", "\\\\?\\"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return if prefix == "\\\\?\\UNC\\" {
                std::path::PathBuf::from(format!("\\\\{rest}"))
            } else {
                std::path::PathBuf::from(rest)
            };
        }
    }
    std::path::PathBuf::from(text.into_owned())
}

/// Whether `candidate` is `root` itself or lives inside it.
///
/// Confinement is checked on the canonicalized parent directory because the
/// declared file may not exist yet while the directory is still the thing that
/// proves the path cannot escape the package.
fn is_confined(root: &Path, candidate: &Path) -> bool {
    let resolved_root = normalize_path(&root.canonicalize().unwrap_or_else(|_| root.to_path_buf()));
    let resolved = normalize_path(&candidate.canonicalize().unwrap_or_else(|_| {
        candidate
            .parent()
            .and_then(|parent| parent.canonicalize().ok())
            .map(|parent| parent.join(candidate.file_name().unwrap_or_default()))
            .unwrap_or_else(|| candidate.to_path_buf())
    }));
    resolved == resolved_root || resolved.starts_with(&resolved_root)
}

/// Which launch shape one Rust worker process was built for.
///
/// The two shapes pass different launch-mode acknowledgements and are validated
/// against different roots, so the mode is part of the resolved backend rather
/// than something a caller can choose at spawn time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RustLaunchMode {
    /// `--dev-preview-only` / `--dev-protected-only`, working-tree roots, and
    /// explicit path overrides from the environment.
    Development,
    /// `--packaged-worker`, package-confined roots from the staged manifest.
    Packaged,
}

/// The worker one role launches. Search and the protected roles take different
/// argv, so the role's launch carries its own shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleLaunch {
    Search(RustSearchLaunch),
    Protected(RustProtectedLaunch),
}

impl RoleLaunch {
    pub(crate) fn digest(&self) -> Option<String> {
        // Packaged resolution already read and verified these exact bytes.
        // A development launch has no manifest and uses a best-effort digest.
        let (verified, path) = match self {
            Self::Search(item) => (&item.verified_sha256, &item.executable),
            Self::Protected(item) => (&item.verified_sha256, &item.executable),
        };
        verified.clone().or_else(|| binary_digest(path))
    }

    const fn mode(&self) -> RustLaunchMode {
        match self {
            Self::Search(launch) => launch.mode,
            Self::Protected(launch) => launch.mode,
        }
    }
}

/// Everything the Rust read-only worker launch needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustSearchLaunch {
    pub mode: RustLaunchMode,
    verified_sha256: Option<String>,
    pub executable: std::path::PathBuf,
    pub data_root: std::path::PathBuf,
    pub contract_dir: std::path::PathBuf,
    pub accelerator: std::path::PathBuf,
    /// The exact installed game executable version the identity binds to, when
    /// the launch resolved one. `None` selects the explicitly non-production
    /// legacy identity, which only a development launch may do.
    pub game_file_version: Option<String>,
    /// Explicit, visibly non-production identity opt-in for development only.
    pub legacy_test_context: bool,
}

impl RustSearchLaunch {
    /// The exact argv the binary requires for its launch mode.
    ///
    /// The worker refuses to start without exactly one launch-mode acknowledgement and it
    /// loads the product data manifest, the shipped contracts and the
    /// accelerator identity from its own arguments.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = vec![match self.mode {
            RustLaunchMode::Development => "--dev-preview-only",
            RustLaunchMode::Packaged => "--packaged-worker",
        }
        .to_string()];
        // Identity selection exactly as the binary validates it: an explicit
        // development opt-in, or the resolved installed version this launch was
        // pinned to.
        if self.legacy_test_context {
            arguments.push("--legacy-test-context".to_string());
        } else if let Some(version) = self.game_file_version.as_deref() {
            arguments.push("--game-file-version".to_string());
            arguments.push(version.to_string());
        }
        arguments.extend([
            "--data-root".to_string(),
            self.data_root.display().to_string(),
            "--contract-dir".to_string(),
            self.contract_dir.display().to_string(),
            "--accelerator".to_string(),
            self.accelerator.display().to_string(),
        ]);
        arguments
    }
}

/// The environment variables a development launch may use to select the Rust
/// read-only worker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustSearchEnv {
    pub executable: Option<String>,
    pub data_root: Option<String>,
    pub contract_dir: Option<String>,
    pub accelerator: Option<String>,
    pub game_file_version: Option<String>,
    pub legacy_test_context: bool,
}

/// Read the selection environment once per host lookup.
pub fn rust_search_env() -> RustSearchEnv {
    let read = |key: &str| {
        std::env::var(key)
            .ok()
            .filter(|value| !value.trim().is_empty())
    };
    RustSearchEnv {
        executable: read("NIOH3_RUST_SEARCH_WORKER"),
        data_root: read("NIOH3_RUST_SEARCH_DATA_ROOT"),
        contract_dir: read("NIOH3_RUST_SEARCH_CONTRACT_DIR"),
        accelerator: read("NIOH3_RUST_SEARCH_ACCELERATOR"),
        game_file_version: read("NIOH3_RUST_SEARCH_GAME_FILE_VERSION"),
        legacy_test_context: std::env::var("NIOH3_RUST_SEARCH_LEGACY_CONTEXT")
            .is_ok_and(|value| value.trim() == "1"),
    }
}

/// The staged worker graph one package declares, with every declared path
/// already resolved and confined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedBackendManifest {
    /// Repository-relative or absolute path the manifest declared for the role.
    pub roles: HashMap<String, String>,
    pub data_root: std::path::PathBuf,
    pub contract_dir: std::path::PathBuf,
    pub accelerator: std::path::PathBuf,
    pub binary_sha256: HashMap<String, String>,
}

/// Read and validate the staged worker-backend manifest.
///
/// The manifest is data to validate, never an oracle: the schema name, the role
/// set, every declared resource and binary path and the package confinement are
/// all re-derived here. A package that declares a backend it cannot run is a
/// named failure, so a staged package never falls back to another graph.
pub fn staged_backend_manifest(root: &Path) -> Result<Option<StagedBackendManifest>, String> {
    let path = root.join(WORKER_BACKEND_MANIFEST);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("WORKER_BACKEND_UNREADABLE: {error}"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("WORKER_BACKEND_MALFORMED: {error}"))?;
    if value["schema"] != "nioh3-worker-backend/v1" {
        return Err("WORKER_BACKEND_SCHEMA_UNSUPPORTED".into());
    }
    if value["backend"] != "rust" {
        return Err(format!("WORKER_BACKEND_UNSUPPORTED: {}", value["backend"]));
    }
    let resolve = |raw: &str, label: &str| -> Result<std::path::PathBuf, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(format!("WORKER_BACKEND_MALFORMED: empty {label}"));
        }
        // The staging tool cannot know the installed payload directory, so it
        // declares package-confined paths with a `<runtime>` placeholder. The
        // packaged host is the thing that knows that root, so it substitutes it
        // here rather than trusting a path the manifest could not have resolved.
        //
        // The manifest declares POSIX-style separators and the packaged root is
        // canonical (`\\?\...`). A canonical path is never normalized by the
        // filesystem, so a mixed-separator path is looked up literally and every
        // declared resource reads as missing. The root's own form is preserved
        // (stripping `\\?\` would break long paths); only the manifest's
        // separators are converted.
        let text = trimmed
            .replace("<runtime>", &root.display().to_string())
            .replace('/', std::path::MAIN_SEPARATOR_STR);
        let text = text.as_str();
        let declared = if Path::new(text).is_absolute() {
            std::path::PathBuf::from(text)
        } else {
            root.join(text)
        };
        if !is_confined(root, &declared) {
            return Err(format!(
                "WORKER_BACKEND_ESCAPES_PACKAGE: {label} {}",
                declared.display()
            ));
        }
        Ok(declared)
    };

    let mut roles = HashMap::new();
    let mut binary_sha256 = HashMap::new();
    let mut data_root = None;
    let mut contract_dir = None;
    for role in ["offline_search", "save", "runtime"] {
        let invocation = &value["invocation"][role];
        if !invocation.is_object() {
            return Err(format!("WORKER_BACKEND_ROLE_MISSING: {role}"));
        }
        if invocation["mode"] != "packaged" {
            return Err(format!("WORKER_BACKEND_ROLE_NOT_PACKAGED: {role}"));
        }
        let binary = invocation["binary"]
            .as_str()
            .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} has no binary"))?;
        // The manifest declares a bare file name; the packaged runtime places
        // both binaries directly under `worker/`, which is the only directory the
        // broker resolves for a packaged launch.
        let declared = resolve(&format!("worker/{binary}"), &format!("{role} binary"))?;
        if !declared.is_file() {
            return Err(format!(
                "RUST_WORKER_MISSING: declared {role} binary is absent: {}",
                declared.display()
            ));
        }
        if role == "offline_search" && binary != "nioh3-search-worker.exe" {
            return Err(format!("WORKER_BACKEND_ROLE_BINARY: {role} is {binary}"));
        }
        if PROTECTED_ROLES.contains(&role) && binary != "nioh3-protected-worker.exe" {
            return Err(format!("WORKER_BACKEND_ROLE_BINARY: {role} is {binary}"));
        }
        let argv = invocation["argv"]
            .as_array()
            .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} has no argv"))?
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} argv is not text"))?;
        let flag_value = |flag: &str| -> Result<String, String> {
            let index = argv
                .iter()
                .position(|token| token == flag)
                .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} argv lacks {flag}"))?;
            argv.get(index + 1)
                .cloned()
                .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} {flag} has no value"))
        };
        let role_data_root = resolve(&flag_value("--data-root")?, "--data-root")?;
        let role_contract_dir = resolve(&flag_value("--contract-dir")?, "--contract-dir")?;
        if !role_data_root.is_dir() {
            return Err(format!(
                "WORKER_BACKEND_RESOURCE_MISSING: data root {}",
                role_data_root.display()
            ));
        }
        if !role_contract_dir.is_dir() {
            return Err(format!(
                "WORKER_BACKEND_RESOURCE_MISSING: contract dir {}",
                role_contract_dir.display()
            ));
        }
        match &data_root {
            Some(previous) if previous != &role_data_root => {
                return Err("WORKER_BACKEND_ROOTS_DISAGREE: --data-root".into())
            }
            _ => data_root = Some(role_data_root),
        }
        match &contract_dir {
            Some(previous) if previous != &role_contract_dir => {
                return Err("WORKER_BACKEND_ROOTS_DISAGREE: --contract-dir".into())
            }
            _ => contract_dir = Some(role_contract_dir),
        }
        roles.insert(role.to_string(), declared.display().to_string());
        let sha = value["binaries"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["packagedName"] == binary))
            .and_then(|entry| entry["sha256"].as_str())
            .unwrap_or("");
        if sha.len() != 64 || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!("WORKER_BACKEND_MALFORMED: {role} has no sha256"));
        }
        binary_sha256.insert(role.to_string(), sha.to_string());
    }
    // The accelerator is the one declared resource a package may legitimately
    // omit: without it the worker still starts and fails closed per search route.
    // Resolve it the way the worker resolves it (`<application root>/bin`), so a
    // packaged launch passes the same explicit helper the development launch
    // passes and the two shapes cannot drift.
    let data_root = data_root.ok_or("WORKER_BACKEND_MALFORMED: no data root")?;
    let application_root = data_root
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let accelerator = resolve(
        &application_root
            .join("bin")
            .join("nioh3_seed_accelerator.dll")
            .to_string_lossy(),
        "--accelerator",
    )?;
    Ok(Some(StagedBackendManifest {
        roles,
        data_root,
        contract_dir: contract_dir.ok_or("WORKER_BACKEND_MALFORMED: no contract dir")?,
        accelerator,
        binary_sha256,
    }))
}

/// Override the session's installed-version resolution. Test support only.
///
/// Packaged production always reads the real installed executable; this exists
/// so a focused test can drive the packaged resolver without a game install,
/// and it is compiled out of every non-test build.
#[cfg(test)]
pub fn set_packaged_game_file_version_for_test(value: Option<String>) -> Result<(), String> {
    let mut guard = test_game_file_version()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = value;
    Ok(())
}

/// Force the session's installed-version resolution to fail. Test support only.
///
/// The packaged resolver normally reads the real installed executable; this
/// lets a focused test drive the "no trustworthy identity on this host" shape
/// without a game install. It is compiled out of every non-test build.
#[cfg(test)]
pub fn set_packaged_game_file_version_error_for_test(value: Option<String>) -> Result<(), String> {
    let mut guard = test_game_file_version_error()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = value;
    Ok(())
}

#[cfg(test)]
static TEST_GAME_FILE_VERSION_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(test)]
fn test_game_file_version_error() -> &'static std::sync::Mutex<Option<String>> {
    &TEST_GAME_FILE_VERSION_ERROR
}

#[cfg(test)]
static TEST_GAME_FILE_VERSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(test)]
fn test_game_file_version() -> &'static std::sync::Mutex<Option<String>> {
    &TEST_GAME_FILE_VERSION
}

/// The installed game version one packaged host session binds its workers to.
#[cfg(not(test))]
static INSTALLED_VERSION_SOURCE: std::sync::OnceLock<
    Result<
        crate::game_version::GameFileVersionSource<crate::game_version::WindowsFileVersionReader>,
        String,
    >,
> = std::sync::OnceLock::new();

/// Bind the native-picked path at bootstrap. Choosing/resetting a path later
/// only changes next-launch configuration; existing roles keep their context.
pub fn initialize_game_install(data: &Path) {
    #[cfg(not(test))]
    INSTALLED_VERSION_SOURCE.get_or_init(|| {
        let executable = crate::game_install::selected(data)?;
        Ok(crate::game_version::GameFileVersionSource::new(
            crate::game_version::WindowsFileVersionReader,
            crate::game_version::GameVersionSource {
                development_executable: executable,
            },
        ))
    });
    #[cfg(test)]
    let _ = data;
}
/// The installed game version one packaged host session binds its workers to.
///
/// The value is read from the real installed executable, validated as exactly
/// four components, and cached for the life of the process, so every role this
/// session starts receives one identical identity. A host that cannot establish
/// it fails closed here - before a worker accepts a job - rather than passing a
/// default, a build-time constant, or an environment guess into production.
pub fn packaged_game_file_version() -> Result<String, String> {
    // A test build never reads this machine's real game install: that would make
    // the packaged resolvers depend on a developer's disk and let one test
    // observe another test's session. A test that needs a resolved session
    // installs one through the test hook, so an unbound session is unavailable
    // here exactly as an uninstalled game is unavailable in production.
    #[cfg(test)]
    {
        let forced_error = test_game_file_version_error()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(error) = forced_error {
            return Err(error);
        }
        let installed = test_game_file_version()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        match installed {
            Some(value) => Ok(value),
            None => Err(
                "GAME_VERSION_UNAVAILABLE: no packaged session version is installed for this \
                 test"
                    .to_string(),
            ),
        }
    }
    #[cfg(not(test))]
    {
        let source = INSTALLED_VERSION_SOURCE
            .get_or_init(|| {
                Ok(crate::game_version::GameFileVersionSource::new(
                    crate::game_version::WindowsFileVersionReader,
                    crate::game_version::GameVersionSource::default(),
                ))
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let version = source.resolve().map_err(|error| error.message())?;
        // A worker exits before handshake for an unregistered version. Reject
        // through the same registry here so recovery keeps an actionable error
        // and never leaves a dead protected process in the broker.
        version.ensure_supported()?;
        Ok(version.dotted())
    }
}

/// The Rust launch one role resolves to from a validated staged manifest.
pub fn packaged_rust_launch(
    manifest: &StagedBackendManifest,
    role: &str,
    game_file_version: &str,
) -> Result<(std::path::PathBuf, RustSearchLaunch), String> {
    let declared = manifest
        .roles
        .get(role)
        .ok_or_else(|| format!("WORKER_BACKEND_ROLE_MISSING: {role}"))?;
    let executable = std::path::PathBuf::from(declared);
    if !executable.is_file() {
        return Err(format!(
            "RUST_WORKER_MISSING: declared {role} binary is absent: {}",
            executable.display()
        ));
    }
    let verified_sha256 = Some(verify_declared_binary(manifest, role, &executable)?);
    let launch = RustSearchLaunch {
        mode: RustLaunchMode::Packaged,
        verified_sha256,
        executable: executable.clone(),
        data_root: manifest.data_root.clone(),
        contract_dir: manifest.contract_dir.clone(),
        accelerator: manifest.accelerator.clone(),
        // A packaged launch always carries the session's resolved installed
        // version. The `None` shape exists only for development launches, and
        // the packaged resolvers below never produce it.
        game_file_version: Some(game_file_version.to_string()),
        legacy_test_context: false,
    };
    Ok((executable, launch))
}

/// Resolve the read-only search backend for one launch.
///
/// A package that carries a staged Rust manifest runs its declared Rust worker.
/// A package without one fails closed. In development
/// `NIOH3_RUST_SEARCH_WORKER` selects the Rust worker explicitly and the three
/// optional variables override its paths; the defaults are the working-tree
/// paths the binary needs.
pub fn search_backend(
    root: &Path,
    packaged: bool,
    env: &RustSearchEnv,
) -> Result<RustSearchLaunch, String> {
    if packaged {
        let manifest = staged_backend_manifest(root)?.ok_or(MISSING_MANIFEST)?;
        if crate::pc30001::installed().is_some() {
            let (_, launch) = packaged_rust_launch(
                &manifest,
                "offline_search",
                crate::pc30001::installed_version().ok_or("GAME_VERSION_UNSUPPORTED")?,
            )?;
            return Ok(launch);
        }
        let version = packaged_game_file_version()?;
        let (_, launch) = packaged_rust_launch(&manifest, "offline_search", &version)?;
        return Ok(launch);
    }
    let Some(named) = env
        .executable
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err(
            "RUST_WORKER_MISSING: set NIOH3_RUST_SEARCH_WORKER to the built search worker".into(),
        );
    };
    let executable = std::path::PathBuf::from(named);
    if !executable.is_file() {
        return Err(format!(
            "RUST_WORKER_MISSING: NIOH3_RUST_SEARCH_WORKER does not name a file: {}",
            executable.display()
        ));
    }
    let path = |value: &Option<String>, fallback: &str| {
        value
            .as_deref()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| root.join(fallback))
    };
    Ok(RustSearchLaunch {
        mode: RustLaunchMode::Development,
        verified_sha256: None,
        executable,
        data_root: path(&env.data_root, "data"),
        contract_dir: path(&env.contract_dir, "packages/contracts"),
        accelerator: path(&env.accelerator, "bin/nioh3_seed_accelerator.dll"),
        game_file_version: if crate::pc30001::installed().is_some() {
            Some(
                crate::pc30001::installed_version()
                    .ok_or("GAME_VERSION_UNSUPPORTED")?
                    .to_owned(),
            )
        } else {
            env.game_file_version.clone()
        },
        legacy_test_context: crate::pc30001::installed().is_none() && env.legacy_test_context,
    })
}

const MISSING_MANIFEST: &str = "WORKER_BACKEND_MISSING: the package declares no Rust worker";

/// Everything the development Rust protected launch needs that is not already
/// supplied per role (the state root is the host's own data directory).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustProtectedLaunch {
    pub mode: RustLaunchMode,
    verified_sha256: Option<String>,
    pub executable: std::path::PathBuf,
    pub data_root: std::path::PathBuf,
    pub contract_dir: std::path::PathBuf,
    pub accelerator: std::path::PathBuf,
    /// The generation version selected for save or explicitly in development.
    /// Packaged runtime has no version until an operation resolves its target.
    pub game_file_version: Option<String>,
    /// Explicit, visibly non-production identity opt-in for development only.
    pub legacy_test_context: bool,
}

impl RustProtectedLaunch {
    /// The exact argv the binary requires for `role` and its launch mode.
    ///
    /// The state root is always injected explicitly. A packaged launch must pass
    /// it because the protected worker resolves user state from an argument (or
    /// the broker's `NIOH3_STATE_ROOT`), never from its own directory.
    pub fn arguments(&self, role: &str, state_root: &Path) -> Vec<String> {
        let mut arguments = vec!["--role".to_string(), role.to_string()];
        if self.mode == RustLaunchMode::Development {
            arguments.push("--dev-protected-only".to_string());
        }
        // Identity selection exactly as the binary validates it: an explicit
        // development opt-in, or the resolved installed version this launch was
        // pinned to.
        if self.legacy_test_context {
            arguments.push("--legacy-test-context".to_string());
        } else if let Some(version) = self.game_file_version.as_deref() {
            arguments.push("--game-file-version".to_string());
            arguments.push(version.to_string());
        }
        arguments.extend([
            "--state-root".to_string(),
            state_root.display().to_string(),
            "--data-root".to_string(),
            self.data_root.display().to_string(),
            "--contract-dir".to_string(),
            self.contract_dir.display().to_string(),
            "--accelerator".to_string(),
            self.accelerator.display().to_string(),
        ]);
        arguments
    }
}

/// The environment variables a development launch may use to select the Rust
/// protected worker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustProtectedEnv {
    pub executable: Option<String>,
    pub data_root: Option<String>,
    pub contract_dir: Option<String>,
    pub accelerator: Option<String>,
    pub game_file_version: Option<String>,
    pub legacy_test_context: bool,
}

/// Read the protected selection environment once per host lookup.
pub fn rust_protected_env() -> RustProtectedEnv {
    let read = |key: &str| {
        std::env::var(key)
            .ok()
            .filter(|value| !value.trim().is_empty())
    };
    RustProtectedEnv {
        executable: read("NIOH3_RUST_PROTECTED_WORKER"),
        data_root: read("NIOH3_RUST_PROTECTED_DATA_ROOT"),
        contract_dir: read("NIOH3_RUST_PROTECTED_CONTRACT_DIR"),
        accelerator: read("NIOH3_RUST_PROTECTED_ACCELERATOR"),
        game_file_version: read("NIOH3_RUST_PROTECTED_GAME_FILE_VERSION"),
        legacy_test_context: std::env::var("NIOH3_RUST_PROTECTED_LEGACY_CONTEXT")
            .is_ok_and(|value| value.trim() == "1"),
    }
}

/// Resolve the protected backend for one launch.
///
/// A package that carries a staged Rust manifest runs its declared Rust worker
/// for both protected roles; anything else keeps the shipped worker, so a stray
/// variable in a user's environment cannot change the released product.
pub fn protected_backend(
    root: &Path,
    packaged: bool,
    env: &RustProtectedEnv,
) -> Result<RustProtectedLaunch, String> {
    if packaged {
        let manifest = staged_backend_manifest(root)?.ok_or(MISSING_MANIFEST)?;
        let version = packaged_game_file_version()?;
        let (_, search) = packaged_rust_launch(&manifest, "save", &version)?;
        // Both protected roles must resolve to the same declared binary and the
        // same roots, or the package is not internally consistent.
        if manifest.roles.get("runtime") != manifest.roles.get("save")
            || manifest.binary_sha256.get("runtime") != manifest.binary_sha256.get("save")
        {
            return Err("WORKER_BACKEND_ROLE_BINARY: protected roles disagree".into());
        }
        return Ok(RustProtectedLaunch {
            mode: search.mode,
            verified_sha256: search.verified_sha256,
            executable: search.executable,
            data_root: search.data_root,
            contract_dir: search.contract_dir,
            accelerator: search.accelerator,
            game_file_version: search.game_file_version,
            legacy_test_context: search.legacy_test_context,
        });
    }
    let Some(named) = env
        .executable
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err("RUST_PROTECTED_WORKER_MISSING: set NIOH3_RUST_PROTECTED_WORKER to the built protected worker".into());
    };
    let executable = std::path::PathBuf::from(named);
    if !executable.is_file() {
        return Err(format!(
            "RUST_PROTECTED_WORKER_MISSING: NIOH3_RUST_PROTECTED_WORKER does not name a file: {}",
            executable.display()
        ));
    }
    let path = |value: &Option<String>, fallback: &str| {
        value
            .as_deref()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| root.join(fallback))
    };
    Ok(RustProtectedLaunch {
        mode: RustLaunchMode::Development,
        verified_sha256: None,
        executable,
        data_root: path(&env.data_root, "data"),
        contract_dir: path(&env.contract_dir, "packages/contracts"),
        accelerator: path(&env.accelerator, "bin/nioh3_seed_accelerator.dll"),
        game_file_version: env.game_file_version.clone(),
        legacy_test_context: env.legacy_test_context,
    })
}

/// Resolve only the requested protected role. A packaged runtime starts with
/// no generation context; operations resolve the running target and load only
/// their required resources. Save keeps the installed-version contract.
pub fn protected_backend_for_role(
    root: &Path,
    role: &str,
    packaged: bool,
    env: &RustProtectedEnv,
) -> Result<RustProtectedLaunch, String> {
    if !PROTECTED_ROLES.contains(&role) {
        return Err("INVALID_ROLE".into());
    }
    if role == "save" && crate::pc30001::installed().is_some() {
        if packaged {
            let manifest = staged_backend_manifest(root)?.ok_or(MISSING_MANIFEST)?;
            let (executable, launch) = packaged_rust_launch(
                &manifest,
                role,
                crate::pc30001::installed_version().ok_or("GAME_VERSION_UNSUPPORTED")?,
            )?;
            return Ok(RustProtectedLaunch {
                mode: launch.mode,
                verified_sha256: launch.verified_sha256,
                executable,
                data_root: launch.data_root,
                contract_dir: launch.contract_dir,
                accelerator: launch.accelerator,
                game_file_version: launch.game_file_version,
                legacy_test_context: false,
            });
        }
        let mut launch = protected_backend(root, false, env)?;
        launch.legacy_test_context = false;
        launch.game_file_version = Some(
            crate::pc30001::installed_version()
                .ok_or("GAME_VERSION_UNSUPPORTED")?
                .to_owned(),
        );
        return Ok(launch);
    }
    if role == "runtime" && !packaged && crate::pc30001::installed().is_some() {
        let mut launch = protected_backend(root, false, env)?;
        launch.game_file_version = None;
        launch.legacy_test_context = false;
        return Ok(launch);
    }
    if role != "runtime" || !packaged {
        // Preserve explicit development version/legacy opt-ins and save's
        // existing resolver. Neither is an implicit production fallback.
        return protected_backend(root, packaged, env);
    }
    let manifest = staged_backend_manifest(root)?.ok_or(MISSING_MANIFEST)?;
    let executable = manifest
        .roles
        .get(role)
        .map(std::path::PathBuf::from)
        .ok_or_else(|| format!("WORKER_BACKEND_ROLE_MISSING: {role}"))?;
    // The broker uses this resolver directly, so actual launch admission also
    // verifies staged bytes rather than relying on the diagnostic resolver.
    let verified_sha256 = Some(verify_declared_binary(&manifest, role, &executable)?);
    Ok(RustProtectedLaunch {
        mode: RustLaunchMode::Packaged,
        verified_sha256,
        executable,
        data_root: manifest.data_root,
        contract_dir: manifest.contract_dir,
        accelerator: manifest.accelerator,
        game_file_version: None,
        legacy_test_context: false,
    })
}

/// Development selectors must not veto the packaged argv or redirect its DLLs.
/// Keep the developer shell intact; remove only overrides in this child command.
pub(crate) fn isolate_packaged_worker_environment(command: &mut Command, packaged: bool) {
    if packaged {
        for name in [
            "NIOH3_RUST_SEARCH_WORKER",
            "NIOH3_RUST_PROTECTED_WORKER",
            "NIOH3_SEED_ACCELERATOR",
            "NIOH3_EFFECT_PREIMAGE_ACCELERATOR",
            "NIOH3_SAVE_HOST_FAULT",
            "NIOH3_SAVE_LEDGER_FAULT",
        ] {
            command.env_remove(name);
        }
    }
}

const ACTIVE_LIMIT: usize = 8;
const LOCAL_CAPACITY: &str = "TOO_MANY_REQUESTS";
const UNRESOLVED_LIMIT: usize = 32;
const MAX_FRAME: usize = 4_194_304;
pub(crate) const REQUEST_LIMIT: Duration = Duration::from_secs(30);
pub(crate) const CLOSE_LIMIT: Duration = Duration::from_secs(5);
const EVIDENCE_LIMIT: Duration = Duration::from_millis(250);
const NOT_SENT: &str = "WORKER_NOT_SENT: request was not dispatched";
const UNKNOWN: &str = "outcome unknown; inspect the operation receipt; do not replay writes";
static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StartupOrigin {
    Host,
    Catalog,
    OfflineSearch,
    Save,
    Runtime,
}

impl StartupOrigin {
    fn worker(role: &str) -> Self {
        match role {
            "save" => Self::Save,
            "runtime" => Self::Runtime,
            "offline_search" => Self::OfflineSearch,
            _ => Self::Host,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Catalog => "catalog",
            Self::OfflineSearch => "offline_search",
            Self::Save => "save",
            Self::Runtime => "runtime",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StartupPhase {
    Arguments,
    ArchiveMember(u32),
    ResourceContext,
    BinaryIdentity,
    Spawn,
    Handshake,
    Protocol,
    Timeout,
    UnknownExit,
}

impl StartupPhase {
    fn from_marker(line: &str) -> Option<Self> {
        match line.strip_prefix("NIOH3_STARTUP_V1 ")? {
            "arguments" => Some(Self::Arguments),
            "protocol" => Some(Self::Protocol),
            "resource_context" => Some(Self::ResourceContext),
            text => Some(Self::ArchiveMember(
                text.strip_prefix("archive_member ")?.parse().ok()?,
            )),
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Arguments => "WORKER_START_FAILED",
            Self::ArchiveMember(_) => "PC30001_INVALID_DATA",
            Self::ResourceContext => "RESOURCE_MISMATCH",
            Self::BinaryIdentity => "RUST_WORKER_CHANGED",
            Self::Spawn => "WORKER_START_FAILED",
            Self::Handshake => "WORKER_HANDSHAKE_FAILED",
            Self::Protocol => "CONTRACT_MISMATCH",
            Self::Timeout => "WORKER_TIMEOUT",
            Self::UnknownExit => "WORKER_EXIT_UNKNOWN",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Arguments => "arguments",
            Self::ArchiveMember(_) => "archive_member",
            Self::ResourceContext => "resource_context",
            Self::BinaryIdentity => "binary_identity",
            Self::Spawn => "spawn",
            Self::Handshake => "handshake",
            Self::Protocol => "protocol",
            Self::Timeout => "timeout",
            Self::UnknownExit => "unknown_exit",
        }
    }

    fn diagnostic(self, origin: StartupOrigin) -> String {
        let origin = origin.label();
        let detail = match self {
            Self::ArchiveMember(member) => format!("archive 03 member {member} "),
            _ => String::new(),
        };
        format!(
            "{}: {detail}origin={origin} phase={}",
            self.code(),
            self.label()
        )
    }
}

pub(crate) fn catalog_error(error: &str) -> String {
    let phase = error
        .split_once("PC30001_INVALID_DATA: archive 03 member ")
        .and_then(|(_, rest)| rest.split_ascii_whitespace().next())
        .and_then(|ordinal| ordinal.parse().ok())
        .map_or(StartupPhase::ResourceContext, StartupPhase::ArchiveMember);
    if phase == StartupPhase::ResourceContext {
        if let Some(code) = crate::storage::safe_code(error).filter(|code| {
            code.starts_with("GAME_")
                || code.starts_with("PC30001_")
                || *code == "UNSUPPORTED_GAME_VERSION"
        }) {
            return format!("{code}: origin=catalog phase=resource_context");
        }
    }
    phase.diagnostic(StartupOrigin::Catalog)
}

pub(crate) fn launch_error(error: &str) -> String {
    let code = error.split(':').next().unwrap_or("");
    let phase = match code {
        "WORKER_BACKEND_RESOURCE_MISSING"
        | "WORKER_BACKEND_ROOTS_DISAGREE"
        | "GAME_INSTALL_CONFIG_INVALID"
        | "GAME_VERSION_UNAVAILABLE"
        | "GAME_VERSION_UNREADABLE"
        | "GAME_VERSION_UNSUPPORTED"
        | "GAME_VERSION_UNSUPPORTED_PLATFORM"
        | "GAME_EXECUTABLE_NOT_FOUND"
        | "GAME_VERSION_MALFORMED"
        | "GAME_EXECUTABLE_UNSUPPORTED"
        | "GAME_EXECUTABLE_UNREADABLE"
        | "GAME_EXECUTABLE_AMBIGUOUS"
        | "GAME_EXECUTABLE_INVALID"
        | "UNSUPPORTED_GAME_VERSION"
        | "RESOURCE_MISMATCH" => StartupPhase::ResourceContext,
        "RUST_WORKER_CHANGED"
        | "RUST_WORKER_MISSING"
        | "RUST_PROTECTED_WORKER_MISSING"
        | "WORKER_BACKEND_MISSING"
        | "WORKER_BACKEND_MALFORMED"
        | "WORKER_BACKEND_UNREADABLE"
        | "WORKER_BACKEND_ROLE_BINARY"
        | "WORKER_BACKEND_ROLE_MISSING"
        | "WORKER_BACKEND_UNSUPPORTED"
        | "WORKER_BACKEND_ROLE_NOT_PACKAGED"
        | "WORKER_BACKEND_ESCAPES_PACKAGE"
        | "WORKER_BACKEND_SCHEMA_UNSUPPORTED" => StartupPhase::BinaryIdentity,
        _ => return StartupPhase::Spawn.diagnostic(StartupOrigin::Host),
    };
    format!("{code}: origin=host phase={}", phase.label())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lifecycle {
    Serving,
    Closing,
    Lost,
    SafelyClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    Queued,
    Writing,
    Sent,
}

struct Frame {
    id: String,
    bytes: Vec<u8>,
    deadline: Instant,
}

struct Pending {
    binding: Binding,
    delivery: Delivery,
    sender: oneshot::Sender<(Reply, u32)>,
}

struct JobBinding {
    id: String,
    kind: String,
    receipt: Option<ReceiptBinding>,
}

// One mutex owns admission, the FIFO, final send permission and sealing.
// Nothing guarded here awaits a pipe, a process, a timer or a disk operation.
struct Transport {
    lifecycle: Lifecycle,
    queue: VecDeque<Frame>,
    active: HashMap<String, Pending>,
    unresolved: HashMap<String, Binding>,
    current_job: Option<JobBinding>,
    failure: Option<&'static str>,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            lifecycle: Lifecycle::Serving,
            queue: VecDeque::new(),
            active: HashMap::new(),
            unresolved: HashMap::new(),
            current_job: None,
            failure: None,
        }
    }
}

impl Transport {
    fn admit(&mut self, frame: Frame, mut pending: Pending) -> Result<(), &'static str> {
        let control = matches!(pending.binding.method.as_str(), "handshake" | "shutdown");
        if !(self.lifecycle == Lifecycle::Serving
            || self.lifecycle == Lifecycle::Closing && control)
            || frame.deadline <= Instant::now()
            || self.active.contains_key(&frame.id)
            || self.unresolved.contains_key(&frame.id)
        {
            return Err(NOT_SENT);
        }
        if self.active.len() >= ACTIVE_LIMIT
            || self.active.len() + self.unresolved.len() >= UNRESOLVED_LIMIT
        {
            return Err(LOCAL_CAPACITY);
        }
        if let Some(job) = &self.current_job {
            if pending.binding.job_id.as_ref() == Some(&job.id) {
                pending.binding.known_kind = Some(job.kind.clone());
                pending.binding.receipt.clone_from(&job.receipt);
            }
        }
        self.active.insert(frame.id.clone(), pending);
        self.queue.push_back(frame);
        Ok(())
    }

    fn permit(&mut self) -> Option<Frame> {
        while let Some(frame) = self.queue.pop_front() {
            let Some(entry) = self.active.get_mut(&frame.id) else {
                continue;
            };
            let closing = self.lifecycle == Lifecycle::Closing;
            if (self.lifecycle != Lifecycle::Serving
                && !(closing && matches!(entry.binding.method.as_str(), "handshake" | "shutdown")))
                || frame.deadline <= Instant::now()
                || entry.sender.is_closed()
            {
                if let Some(entry) = self.active.remove(&frame.id) {
                    let _ = entry.sender.send((Err(NOT_SENT.into()), 0));
                }
                continue;
            }
            entry.delivery = Delivery::Writing;
            return Some(frame);
        }
        None
    }

    fn detach_queue(&mut self) {
        for frame in self.queue.drain(..) {
            if let Some(entry) = self.active.remove(&frame.id) {
                let _ = entry.sender.send((Err(NOT_SENT.into()), 0));
            }
        }
    }

    fn seal(&mut self, cause: &'static str) {
        if self.lifecycle == Lifecycle::Lost {
            return;
        }
        if self.lifecycle != Lifecycle::SafelyClosed {
            self.lifecycle = Lifecycle::Lost;
            self.failure = Some(cause);
        }
        self.detach_queue();
        for (id, entry) in self.active.drain() {
            self.unresolved.insert(id, entry.binding);
            let _ = entry.sender.send((Err(format!("{cause}: {UNKNOWN}")), 0));
        }
    }

    fn expire(&mut self, id: &str, offline: bool) -> Option<&'static str> {
        let entry = self.active.remove(id)?;
        if entry.delivery == Delivery::Queued {
            self.queue.retain(|frame| frame.id != id);
            return Some(NOT_SENT);
        }
        self.unresolved.insert(id.to_owned(), entry.binding);
        if entry.delivery == Delivery::Writing || offline {
            self.seal("WORKER_TIMEOUT");
        } else if self.unresolved.len() == UNRESOLVED_LIMIT {
            self.seal("WORKER_RECONCILIATION_REQUIRED");
            return Some("WORKER_RECONCILIATION_REQUIRED: outcome unknown; do not replay writes");
        }
        Some("WORKER_TIMEOUT: outcome unknown; do not replay writes")
    }
}

pub struct Worker {
    role: String,
    generation: u64,
    backend: String,
    binary_sha256: Option<String>,
    transport: std::sync::Mutex<Transport>,
    ready: tokio::sync::Notify,
    retired: watch::Sender<bool>,
    exit: watch::Receiver<Option<std::process::ExitStatus>>,
    evidence: Arc<StderrEvidence>,
    request_schema: jsonschema::Validator,
    response_schema: worker_schemas::ResponseSchema,
    contract_digest: String,
    identity: Mutex<Option<Value>>,
}

// Cancellation by the outer caller follows the same ownership rules as timeout.
struct Waiter<'a> {
    worker: &'a Worker,
    id: String,
}

impl Drop for Waiter<'_> {
    fn drop(&mut self) {
        let _ = self.worker.expire(&self.id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expected {
    Direct(&'static str),
    Submission,
    Current,
    Observation,
}

/// Retain only correlation fields, never an entire (possibly multi-MiB) request.
struct Binding {
    generation: u64,
    role: String,
    method: String,
    expected: Expected,
    job_id: Option<String>,
    known_kind: Option<String>,
    receipt: Option<ReceiptBinding>,
    check: Value,
}

impl Binding {
    fn new(
        role: &str,
        generation: u64,
        method: &str,
        params: &Value,
    ) -> Result<Self, &'static str> {
        use Expected::{Current, Direct, Observation, Submission};
        let offline = role == "offline_search";
        let expected = match method {
            "handshake" => Direct("contract_digest"),
            "shutdown" if offline => Direct("stopped"),
            "shutdown" => Direct("safe_to_shutdown"),
            "job.snapshot" | "job.cancel" => Observation,
            "job.current" => Current,
            _ if offline => match method {
                "search.start" => Submission,
                "search.catalog" => Direct("ordinary_effects"),
                "search.feasibility" => Direct("feasible"),
                "recommended_level.resolve" => Direct("requested_displayed_level"),
                "candidate.export" => Direct("candidate_id"),
                "cache.register" => Direct("cache_id"),
                "candidate.preview" => Direct("transfer"),
                _ => return Err("INVALID_REQUEST"),
            },
            "catalog.import_names" if role == "save" => Direct("claim_boundary"),
            _ if method
                .split_once('.')
                .is_none_or(|(prefix, _)| prefix != role) =>
            {
                return Err("INVALID_ROLE")
            }
            "runtime.status" => Direct("override_state"),
            "runtime.inventory_snapshot" => Direct("observed_slot_count"),
            "runtime.compatibility" => Direct("compatibility"),
            "runtime.character_snapshot" => Direct("equipment_slots"),
            "runtime.prestige_snapshot" => Direct("prestige"),
            "runtime.prestige_status" => Direct("prestige_edit"),
            "runtime.title_progress_snapshot" if params.get("edit_version").is_some() => {
                Direct("title_progress_review")
            }
            "runtime.title_progress_snapshot" => Direct("title_progress"),
            "runtime.title_progress_status" => Direct("title_progress_edit"),
            "runtime.player_resources" => Direct("player_resources"),
            "runtime.player_status" => Direct("player_edit"),
            "runtime.shura_jade_snapshot" => Direct("shura_jade"),
            "runtime.shura_jade_status" => Direct("shura_jade_edit"),
            "runtime.menu_selection" => Direct("menu_open"),
            "runtime.reset_live_add_lock" => Direct("state"),
            "runtime.skill_capacity_markers" if params["action"] == "inspect" => {
                Direct("skill_markers")
            }
            "runtime.skill_capacity_markers" => Direct("skill_marker_outcome"),
            "save.skill_capacity" => Direct("skill_capacity"),
            "save.equipment_rules" | "runtime.equipment_rules" => Direct("known"),
            "save.equipment_selection" | "runtime.equipment_selection" => Direct("slots"),
            "save.equipment_definitions" | "runtime.equipment_definitions" => {
                Direct("starred_effect_ids")
            }
            "save.effect_values" | "runtime.effect_values" => Direct("values"),
            "save.equipment_seeds" | "runtime.equipment_seeds" => Direct("outcomes"),
            "save.equipment_grace_seeds" | "runtime.equipment_grace_seeds" => {
                Direct("candidate_seeds")
            }
            "save.scroll_completion_predict" | "runtime.scroll_completion_predict" => {
                Direct("completion_prediction")
            }
            _ => Submission,
        };
        Ok(Self {
            generation,
            role: role.to_owned(),
            method: method.to_owned(),
            expected,
            job_id: params["job_id"].as_str().map(str::to_owned),
            known_kind: None,
            receipt: ReceiptBinding::for_request(method, params),
            check: if matches!(
                method,
                "runtime.title_progress_snapshot"
                    | "runtime.title_progress_status"
                    | "runtime.player_resources"
                    | "runtime.player_status"
                    | "runtime.shura_jade_status"
                    | "runtime.prestige_status"
            ) {
                params.clone()
            } else {
                Value::Null
            },
        })
    }

    fn accepts(
        &self,
        role: &str,
        generation: u64,
        result: &Value,
        current: Option<&JobBinding>,
    ) -> bool {
        if self.role != role || self.generation != generation {
            return false;
        }
        let job = match self.expected {
            Expected::Direct(key) => {
                return result.get(key).is_some()
                    && result.get("job_id").is_none()
                    && (self.method != "handshake" || result["role"] == role)
                    && !(self.method == "shutdown"
                        && role == "save"
                        && result.get("override_state").is_some())
                    && crate::broker::valid_direct_reply(&self.method, &self.check, result);
            }
            Expected::Current => match result.get("job") {
                Some(Value::Null) => return true,
                Some(job) => job,
                None => return false,
            },
            Expected::Observation => {
                if self.job_id.is_none() || result["job_id"].as_str() != self.job_id.as_deref() {
                    return false;
                }
                result
            }
            Expected::Submission => result,
        };
        let Some(id) = job["job_id"].as_str() else {
            return false;
        };
        if role == "offline_search" {
            return job.get("query_digest").is_some();
        }
        let Some(kind) = job["kind"].as_str() else {
            return false;
        };
        if kind
            .split_once('.')
            .is_none_or(|(prefix, _)| prefix != role)
            || kind == "runtime.status"
            || self.expected == Expected::Observation
                && current.is_none()
                && self.known_kind.is_none()
            || self.expected == Expected::Submission && self.method != kind
            || self
                .known_kind
                .as_deref()
                .is_some_and(|expected| kind != expected)
            || current.is_some_and(|known| {
                // The protected reader runs submissions and observations in FIFO order.
                // Only a submission can introduce a new owner in this generation.
                (id == known.id && kind != known.kind)
                    || (id != known.id && self.expected != Expected::Submission)
            })
        {
            return false;
        }
        let receipt = self.receipt.as_ref().or_else(|| {
            current
                .filter(|job| job.id == id)
                .and_then(|job| job.receipt.as_ref())
        });
        crate::broker::valid_job_reply(role, kind, job, receipt)
    }
}

const STDERR_TAIL_LIMIT: usize = 8192;
/// Finished searches kept between two log writes; older ones are dropped.
const SEARCH_RECORD_LIMIT: usize = 8;

/// The closed record of `nioh3_worker::telemetry`. Any other shape is ignored.
fn search_record(line: &str) -> Option<String> {
    let mut tokens = line.strip_prefix("NIOH3_SEARCH_V1 ")?.split(' ');
    let backend = tokens
        .next()
        .filter(|t| matches!(*t, "none" | "cuda" | "directcompute" | "cpu"))?;
    let route = tokens
        .next()
        .filter(|t| matches!(*t, "none" | "fused" | "pivot" | "recovery"))?;
    let mut record = format!("search_backend={backend} route={route}");
    for key in [
        "dispatches",
        "trials",
        "returned",
        "device_ms",
        "replay_ms",
        "elapsed_ms",
    ] {
        let value: u64 = tokens.next()?.parse().ok()?;
        record.push_str(&format!(" {key}={value}"));
    }
    tokens.next().is_none().then_some(record)
}

#[derive(Default)]
struct StderrTail {
    bytes: VecDeque<u8>,
    total: u64,
    dropped: u64,
    partial: String,
    overlong: bool,
    searches: VecDeque<String>,
}

impl StderrTail {
    fn push(&mut self, bytes: &[u8], text: &str) -> Option<StartupPhase> {
        self.total = self.total.saturating_add(bytes.len() as u64);
        let discarded = (self.bytes.len() + bytes.len()).saturating_sub(STDERR_TAIL_LIMIT);
        self.dropped = self.dropped.saturating_add(discarded as u64);
        self.bytes.drain(..discarded.min(self.bytes.len()));
        self.bytes
            .extend(&bytes[bytes.len().saturating_sub(STDERR_TAIL_LIMIT)..]);
        let mut phase = None;
        for chunk in text.split_inclusive('\n') {
            if self.partial.len() + chunk.len() > 128 {
                self.overlong = true;
            } else if !self.overlong {
                self.partial.push_str(chunk);
            }
            if chunk.ends_with('\n') {
                if !self.overlong {
                    let line = self.partial.trim_end_matches(['\r', '\n']);
                    if let Some(record) = search_record(line) {
                        if self.searches.len() == SEARCH_RECORD_LIMIT {
                            self.searches.pop_front();
                        }
                        self.searches.push_back(record);
                    }
                    phase = phase.or_else(|| StartupPhase::from_marker(line));
                }
                self.partial.clear();
                self.overlong = false;
            }
        }
        phase
    }

    /// Everything new since the last call: finished searches, then the summary.
    fn report(&mut self, generation: u64, outcome: &str) -> Vec<String> {
        let mut lines: Vec<_> = self
            .searches
            .drain(..)
            .map(|record| format!("generation={generation} {record}"))
            .collect();
        lines.push(self.summary(generation, outcome));
        lines
    }

    fn summary(&mut self, generation: u64, outcome: &str) -> String {
        // Never persist free-form stderr, including split path/account fragments.
        let tail = String::from_utf8_lossy(self.bytes.make_contiguous());
        let event = [
            "[native-failure]",
            "[native-receipt-write-error]",
            "[protected-failure]",
            "NIOH3_STARTUP_V1",
            "ownership unresolved",
            "finalization released ownership",
            "panicked",
        ]
        .into_iter()
        .find(|tag| tail.contains(tag))
        .unwrap_or("other");
        format!(
            "generation={generation} drain={outcome} bytes={} dropped_bytes={} event={}",
            self.total,
            self.dropped,
            event.replace(' ', "_")
        )
    }
}

#[derive(Default)]
struct StderrEvidence {
    tail: std::sync::Mutex<StderrTail>,
    startup: std::sync::OnceLock<StartupPhase>,
    reported: tokio::sync::Notify,
}

impl StderrEvidence {
    fn record(&self, bytes: &[u8], text: &str) {
        if let Some(phase) = self.tail.lock().expect("stderr tail").push(bytes, text) {
            if self.startup.set(phase).is_ok() {
                self.reported.notify_one();
            }
        }
    }
}

fn spawn_stderr_drain(
    mut stderr: impl tokio::io::AsyncRead + Send + Unpin + 'static,
    evidence: Arc<StderrEvidence>,
) -> tokio::task::JoinHandle<&'static str> {
    tokio::spawn(async move {
        let mut b = [0; STDERR_TAIL_LIMIT];
        let mut decoder = crate::storage::Utf8LogDecoder::default();
        loop {
            match stderr.read(&mut b).await {
                Ok(0) => {
                    evidence.record(&[], &decoder.finish());
                    return "complete";
                }
                Ok(n) => evidence.record(&b[..n], &decoder.push(&b[..n])),
                Err(_) => return "read_error",
            }
        }
    })
}

struct ProcessObserver {
    role: String,
    generation: u64,
    data: std::path::PathBuf,
    exit: watch::Sender<Option<std::process::ExitStatus>>,
    evidence: Arc<StderrEvidence>,
    retired: watch::Receiver<bool>,
}

impl ProcessObserver {
    // This task is the sole wait/kill owner. Neither a hung stdin nor a busy log
    // lock can delay termination of the replaceable search process.
    async fn observe(mut self, mut child: Child, mut drain: tokio::task::JoinHandle<&'static str>) {
        let mut sealed = false;
        let mut pending = false;
        let mut wait_error = false;
        let mut last_total = 0;
        let mut drained = None;
        let mut last_drain = None;
        let mut next_log = Instant::now() + Duration::from_secs(2);
        let mut sink = None::<tokio::task::JoinHandle<()>>;
        let status = loop {
            tokio::select! {
                biased;
                _ = self.retired.changed(), if !sealed => {
                    sealed = true;
                    if self.role == "offline_search" {
                        let _ = child.start_kill();
                    }
                    next_log = Instant::now() + EVIDENCE_LIMIT;
                    pending = true;
                }
                outcome = &mut drain, if drained.is_none() => {
                    drained = Some(outcome.unwrap_or("read_error"));
                }
                status = child.wait() => match status {
                    Ok(status) => break status,
                    Err(_) => {
                        if !wait_error {
                            sink = Some(self.log_exit("status=wait_error", sink.take()));
                            wait_error = true;
                        }
                        tokio::time::sleep(EVIDENCE_LIMIT).await;
                    }
                },
                _ = tokio::time::sleep_until(next_log) => {
                    next_log = Instant::now() + Duration::from_secs(2);
                    if pending {
                        sink = Some(self.log_exit("status=pending", sink.take()));
                        pending = false;
                    }
                    if sink.as_ref().is_none_or(|task| task.is_finished()) {
                        let mut tail = self.evidence.tail.lock().expect("stderr tail");
                        if tail.total != last_total || drained != last_drain {
                            last_total = tail.total;
                            last_drain = drained;
                            let lines = tail.report(self.generation,drained.unwrap_or("pending"));
                            let (data, category) = (self.data.clone(), format!("{}-stderr", self.role));
                            sink = Some(tokio::task::spawn_blocking(move || for text in lines { crate::storage::log(&data, &category, &text) }));
                        }
                    }
                }
            }
        };
        self.exit.send_replace(Some(status));
        let outcome = if let Some(outcome) = drained {
            outcome
        } else {
            match tokio::time::timeout(EVIDENCE_LIMIT, &mut drain).await {
                Ok(Ok(outcome)) => outcome,
                Ok(Err(_)) => "read_error",
                Err(_) => {
                    drain.abort();
                    "incomplete"
                }
            }
        };
        let detail = status.code().map_or_else(
            || "status=no_code".to_owned(),
            |code| format!("exit_code=0x{:08x}", code as u32),
        );
        let tail = self
            .evidence
            .tail
            .lock()
            .expect("stderr tail")
            .report(self.generation, outcome);
        let category = format!("{}-stderr", self.role);
        let exit = format!(
            "role={} generation={} {detail} drain={outcome}",
            self.role, self.generation
        );
        if let Some(task) = sink {
            let _ = task.await;
        }
        let _ = tokio::task::spawn_blocking(move || {
            for line in tail {
                crate::storage::log(&self.data, &category, &line);
            }
            crate::storage::log(&self.data, "worker-exit", &exit);
        })
        .await;
    }

    fn log_exit(
        &self,
        status: &'static str,
        previous: Option<tokio::task::JoinHandle<()>>,
    ) -> tokio::task::JoinHandle<()> {
        let line = format!("role={} generation={} {status}", self.role, self.generation);
        let data = self.data.clone();
        tokio::spawn(async move {
            if let Some(task) = previous {
                let _ = task.await;
            }
            let _ = tokio::task::spawn_blocking(move || {
                crate::storage::log(&data, "worker-exit", &line)
            })
            .await;
        })
    }
}

/// The executable plus argv one role launches with.
pub(crate) fn launch_command(
    role: &str,
    launch: &RoleLaunch,
    state_root: &Path,
) -> (std::path::PathBuf, Vec<String>) {
    match launch {
        RoleLaunch::Search(search) => (search.executable.clone(), search.arguments()),
        RoleLaunch::Protected(protected) => (
            protected.executable.clone(),
            protected.arguments(role, state_root),
        ),
    }
}

/// Which backend graph this launch resolved to, for diagnostics and support.
pub fn backend_identifier(launch: &RoleLaunch) -> &'static str {
    match launch.mode() {
        RustLaunchMode::Packaged => "rust-packaged",
        RustLaunchMode::Development => "rust-development",
    }
}

/// Sha256 of the spawned executable, or `None` when it cannot be read.
///
fn binary_digest(executable: &Path) -> Option<String> {
    crate::package::hash_file(executable).ok()
}

/// The sha256 the staged manifest declares for one role's binary.
///
/// Used by both the acceptance resolver and each production spawn.
pub fn declared_binary_sha256<'a>(
    manifest: &'a StagedBackendManifest,
    role: &str,
) -> Result<&'a str, String> {
    manifest
        .binary_sha256
        .get(role)
        .map(String::as_str)
        .ok_or_else(|| format!("WORKER_BACKEND_MALFORMED: {role} has no sha256"))
}

/// The declared identity of one role's staged binary must match the bytes.
///
/// The manifest is a declaration, not an oracle: a package whose staged binary
/// was replaced after staging is refused by name instead of being launched,
/// because launching would otherwise run a binary nobody accepted.
pub fn verify_declared_binary(
    manifest: &StagedBackendManifest,
    role: &str,
    executable: &Path,
) -> Result<String, String> {
    let declared = declared_binary_sha256(manifest, role)?;
    let actual = binary_digest(executable).ok_or_else(|| {
        format!(
            "RUST_WORKER_MISSING: declared {role} binary cannot be read: {}",
            executable.display()
        )
    })?;
    if !actual.eq_ignore_ascii_case(declared) {
        return Err(format!(
            "RUST_WORKER_CHANGED: declared {role} sha256 {declared}, staged file is {actual}"
        ));
    }
    Ok(actual)
}

/// The launch one role resolves to.
pub fn role_launch(root: &Path, role: &str, packaged: bool) -> Result<RoleLaunch, String> {
    match role {
        "offline_search" => Ok(RoleLaunch::Search(search_backend(
            root,
            packaged,
            &rust_search_env(),
        )?)),
        "save" | "runtime" => Ok(RoleLaunch::Protected(protected_backend_for_role(
            root,
            role,
            packaged,
            &rust_protected_env(),
        )?)),
        _ => Err("INVALID_ROLE".into()),
    }
}

/// The exact command line a packaged host resolves for one role.
///
/// This is the single entry point the packaged acceptance drives, so the argv a
/// gate observes is the argv the host would spawn rather than a copy of the
/// staging tool's expectations.
#[allow(dead_code)]
pub fn resolve_role_launch(
    root: &Path,
    role: &str,
    packaged: bool,
    state_root: &Path,
) -> Result<(std::path::PathBuf, Vec<String>), String> {
    let launch = role_launch(root, role, packaged)?;
    Ok(launch_command(role, &launch, state_root))
}

tokio::task_local! {
    static FRAME_BYTES: std::cell::Cell<u64>;
}

pub(crate) async fn measured(future: impl std::future::Future<Output = Reply>) -> (Reply, u64) {
    FRAME_BYTES
        .scope(std::cell::Cell::new(0), async {
            let reply = future.await;
            (reply, FRAME_BYTES.get().get())
        })
        .await
}

impl Worker {
    fn state(&self) -> std::sync::MutexGuard<'_, Transport> {
        self.transport.lock().expect("worker transport")
    }

    fn fail(&self, cause: &'static str) {
        self.state().seal(cause);
        self.retired.send_replace(true);
    }

    fn expire(&self, id: &str) -> Option<&'static str> {
        let mut state = self.state();
        let outcome = state.expire(id, self.role == "offline_search");
        if state.lifecycle == Lifecycle::Lost {
            self.retired.send_replace(true);
        }
        outcome
    }

    pub async fn can_replace(&self) -> bool {
        match self.state().lifecycle {
            Lifecycle::Serving | Lifecycle::Closing => false,
            Lifecycle::SafelyClosed => true,
            Lifecycle::Lost => self.exit.borrow().is_some(),
        }
    }

    #[cfg(test)]
    pub async fn disconnect_for_test(&self) {
        self.fail("TEST_TRANSPORT_LOST");
    }

    #[cfg(test)]
    pub async fn disconnect_with_held_input_for_test(&self) {
        self.fail("TEST_TRANSPORT_LOST_WITH_OPEN_INPUT");
    }

    #[cfg(test)]
    pub async fn exit_status(&self) -> Option<std::process::ExitStatus> {
        *self.exit.borrow()
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub async fn diagnostics(&self) -> Value {
        let identity = self.identity.try_lock().ok();
        let hello = identity.as_deref().and_then(Option::as_ref);
        let context = hello
            .and_then(|v| v["context"]["context_digest"].as_str())
            .filter(|s| crate::storage::safe_digest(s));
        let capabilities = hello
            .and_then(|v| v["capabilities"].as_object())
            .map(|caps| {
                // Keep schema-approved flags and small domain lists only.
                caps.iter()
                    .filter(|(_, v)| {
                        v.is_boolean()
                            || v.as_array().is_some_and(|items| {
                                items.len() <= 32
                                    && items.iter().all(|n| n.as_u64().is_some_and(|n| n <= 255))
                            })
                    })
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<serde_json::Map<_, _>>()
            });
        let state = self.state();
        let status = self
            .exit
            .borrow()
            .and_then(|status| status.code())
            .map(|code| format!("0x{:08x}", code as u32));
        json!({"role":self.role,"connection":match state.lifecycle {
            Lifecycle::SafelyClosed=>"closed", Lifecycle::Closing | Lifecycle::Lost=>"unavailable",
            Lifecycle::Serving if hello.is_some()=>"ready",Lifecycle::Serving=>"starting"},
            "generation":self.generation, "closing":state.lifecycle == Lifecycle::Closing, "exitCode":status, "failure":state.failure,
            "startupPhase":self.evidence.startup.get().map(|phase| phase.label()),
            "startupOrigin":self.evidence.startup.get().map(|_| StartupOrigin::worker(&self.role).label()),
            "backend":self.backend,"binarySha256":self.binary_sha256.as_deref().filter(|s|crate::storage::safe_digest(s)),
            "contextDigest":context,"contractDigest":crate::storage::safe_digest(&self.contract_digest).then_some(&self.contract_digest),"pendingRequests":state.active.len(),
            "unresolvedRequests":state.unresolved.len(),"capabilities":capabilities})
    }

    pub async fn spawn(
        root: &Path,
        role: &str,
        packaged: bool,
        data: std::path::PathBuf,
        profile: &Path,
    ) -> Result<Arc<Self>, String> {
        // Preparation has no process side effects. Timing out this stage cannot
        // leave an unregistered protected child behind.
        let base = root.to_owned();
        let target = role.to_owned();
        let (schemas, launch, digest) = tokio::task::spawn_blocking(move || {
            let prefix = if target == "offline_search" {
                ""
            } else {
                "protected-"
            };
            let protocol = || StartupPhase::Protocol.diagnostic(StartupOrigin::Host);
            let read = |name| {
                std::fs::read(base.join(format!("packages/contracts/{prefix}{name}.schema.json")))
                    .map_err(|_| protocol())
            };
            let schemas = compile_schemas(
                &target,
                &read("request")?,
                &read("response")?,
                crate::pc30001::installed().is_some(),
            )
            .map_err(|_| protocol())?;
            let launch =
                role_launch(&base, &target, packaged).map_err(|error| launch_error(&error))?;
            let digest = launch.digest();
            Ok::<_, String>((schemas, launch, digest))
        })
        .await
        .map_err(|_| StartupPhase::Spawn.diagnostic(StartupOrigin::Host))??;
        let (executable, arguments) = launch_command(role, &launch, &data);
        let mut command = Command::new(&executable);
        isolate_packaged_worker_environment(&mut command, packaged);
        command.env_remove("NIOH3_PC30001_EXECUTABLE");
        if let Some(path) = crate::pc30001::installed() {
            command.env("NIOH3_PC30001_EXECUTABLE", path);
        }
        command
            .args(&arguments)
            .current_dir(root)
            .env("NIOH3_STATE_ROOT", &data)
            .env("NIOH3_SETTINGS_ROOT", profile)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut child = command.spawn().map_err(|error| {
            let mut message = StartupPhase::Spawn.diagnostic(StartupOrigin::Host);
            if let Some(code) = error.raw_os_error() {
                message.push_str(&format!(" os_error={code}"));
            }
            message
        })?;
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let (retired, closed) = watch::channel(false);
        let (exited, exit) = watch::channel(None);
        let generation = NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let evidence = Arc::new(StderrEvidence::default());
        let drain = spawn_stderr_drain(stderr, evidence.clone());
        let observer = ProcessObserver {
            role: role.into(),
            generation,
            data,
            exit: exited,
            evidence: evidence.clone(),
            retired: closed.clone(),
        };
        let worker = Arc::new(Self {
            role: role.into(),
            generation,
            retired,
            exit,
            evidence,
            backend: backend_identifier(&launch).to_owned(),
            binary_sha256: digest,
            transport: std::sync::Mutex::new(Transport::default()),
            ready: tokio::sync::Notify::new(),
            request_schema: schemas.request,
            response_schema: schemas.response,
            contract_digest: schemas.digest,
            identity: Mutex::new(None),
        });
        tokio::spawn(observer.observe(child, drain));
        tokio::spawn(worker.clone().write_loop(input, closed));
        tokio::spawn(worker.clone().read_loop(output));
        Ok(worker)
    }

    async fn write_loop(
        self: Arc<Self>,
        mut input: impl tokio::io::AsyncWrite + Unpin,
        mut closed: watch::Receiver<bool>,
    ) {
        loop {
            let frame = { self.state().permit() };
            let Some(frame) = frame else {
                tokio::select! {
                    biased;
                    _ = closed.changed() => break,
                    _ = self.ready.notified() => continue,
                }
            };
            let write = async {
                input.write_u32_le(frame.bytes.len() as u32).await?;
                input.write_all(&frame.bytes).await?;
                input.flush().await
            };
            tokio::select! {
                biased;
                _ = closed.changed() => break,
                _ = tokio::time::sleep_until(frame.deadline) => {
                    self.fail("WORKER_TIMEOUT");
                    break;
                }
                result = write => {
                    if result.is_err() {
                        self.fail("WORKER_PIPE_CLOSED");
                        break;
                    }
                    if let Some(entry) = self.state().active.get_mut(&frame.id) {
                        entry.delivery = Delivery::Sent;
                    }
                }
            }
        }
        // The observer can kill search independently, even with stdin held.
        // For protected roles drop immediately: EOF drives owner finalization.
        if self.role == "offline_search" {
            let mut exit = self.exit.clone();
            let _ = tokio::time::timeout(CLOSE_LIMIT, exit.wait_for(Option::is_some)).await;
        }
        drop(input);
    }

    async fn read_loop(self: Arc<Self>, mut output: impl tokio::io::AsyncRead + Unpin) {
        loop {
            let read = async {
                let mut header = [0; 4];
                let first = output
                    .read(&mut header)
                    .await
                    .map_err(|_| "WORKER_PIPE_CLOSED")?;
                if first == 0 {
                    return Err("WORKER_PIPE_CLOSED");
                }
                output
                    .read_exact(&mut header[first..])
                    .await
                    .map_err(|_| "INVALID_WORKER_RESPONSE")?;
                let length = u32::from_le_bytes(header);
                if length == 0 || length as usize > MAX_FRAME {
                    return Err("INVALID_FRAME_SIZE");
                }
                let mut bytes = vec![0; length as usize];
                output
                    .read_exact(&mut bytes)
                    .await
                    .map_err(|_| "INVALID_WORKER_RESPONSE")?;
                let value: Value =
                    serde_json::from_slice(&bytes).map_err(|_| "INVALID_WORKER_RESPONSE")?;
                if !self.response_schema.is_valid(&value) {
                    return Err("INVALID_WORKER_RESPONSE");
                }
                self.deliver(value, length)
            }
            .await;
            if let Err(cause) = read {
                // Fatal reads always seal and wake before any observation or I/O.
                self.fail(cause);
                return;
            }
        }
    }

    fn deliver(&self, mut value: Value, length: u32) -> Result<(), &'static str> {
        let id = value["id"]
            .as_str()
            .ok_or("UNEXPECTED_RESPONSE_ID")?
            .to_owned();
        let mut state = self.state();
        let binding = match state.active.get(&id) {
            Some(entry) if entry.delivery != Delivery::Queued => Some(&entry.binding),
            Some(_) => None,
            None => state.unresolved.get(&id),
        };
        let Some(binding) = binding else {
            state.seal("UNEXPECTED_RESPONSE_ID");
            return Err("UNEXPECTED_RESPONSE_ID");
        };
        let ok = value["ok"] == true;
        if ok
            && !binding.accepts(
                &self.role,
                self.generation,
                &value["result"],
                state.current_job.as_ref(),
            )
        {
            state.seal("INVALID_WORKER_RESPONSE");
            return Err("INVALID_WORKER_RESPONSE");
        }
        let shutdown =
            binding.method == "shutdown" && ok && value["result"]["safe_to_shutdown"] == true;
        if ok && matches!(binding.expected, Expected::Current | Expected::Submission) {
            let job = if binding.expected == Expected::Current {
                &value["result"]["job"]
            } else {
                &value["result"]
            };
            if let (Some(id), Some(kind)) = (job["job_id"].as_str(), job["kind"].as_str()) {
                if binding.expected == Expected::Submission || state.current_job.is_none() {
                    state.current_job = Some(JobBinding {
                        id: id.into(),
                        kind: kind.into(),
                        receipt: binding.receipt.clone(),
                    });
                }
            }
        }
        let pending = state.active.remove(&id);
        state.unresolved.remove(&id);
        if shutdown {
            state.lifecycle = Lifecycle::SafelyClosed;
            state.seal("WORKER_UNAVAILABLE");
            self.retired.send_replace(true);
        }
        if let Some(entry) = pending {
            let reply = if ok {
                Ok(value["result"].take())
            } else {
                Err(worker_error(&value["error"]))
            };
            let _ = entry.sender.send((reply, length));
        }
        Ok(())
    }

    fn checked_frame(&self, id: &str, method: &str, params: &Value) -> Result<Value, &'static str> {
        let message = json!({"protocol":1,"id":id,"method":method,"params":params});
        if !self.request_schema.is_valid(&message) {
            return Err("INVALID_REQUEST");
        }
        Ok(message)
    }

    pub(crate) fn validate_request(
        &self,
        method: &str,
        params: &Value,
    ) -> Result<(), &'static str> {
        self.checked_frame("check", method, params)?;
        Binding::new(&self.role, self.generation, method, params).map(|_| ())
    }

    async fn request(&self, method: &str, params: &Value, deadline: Instant) -> Reply {
        let id = Uuid::new_v4().to_string();
        let message = self.checked_frame(&id, method, params)?;
        let bytes = serde_json::to_vec(&message).map_err(|_| "INVALID_REQUEST")?;
        if bytes.len() > MAX_FRAME {
            return Err("FRAME_TOO_LARGE".into());
        }
        let binding = Binding::new(&self.role, self.generation, method, params)?;
        let (sender, mut receiver) = oneshot::channel();
        let frame = Frame {
            id: id.clone(),
            bytes,
            deadline,
        };
        self.state().admit(
            frame,
            Pending {
                binding,
                sender,
                delivery: Delivery::Queued,
            },
        )?;
        let waiter = Waiter { worker: self, id };
        self.ready.notify_one();
        let (reply, length) = match tokio::time::timeout_at(deadline, &mut receiver).await {
            Ok(Ok(pair)) => pair,
            _ => {
                if let Some(error) = self.expire(&waiter.id) {
                    return Err(error.into());
                }
                // A reply or seal won the mutex exactly at the deadline.
                receiver.try_recv().map_err(|_| "WORKER_UNAVAILABLE")?
            }
        };
        if method != "handshake" {
            let _ = FRAME_BYTES.try_with(|bytes| bytes.set(bytes.get() + u64::from(length)));
        }
        reply
    }

    #[cfg(test)]
    pub async fn handshake(&self) -> Reply {
        self.handshake_until(Instant::now() + REQUEST_LIMIT).await
    }

    pub(crate) async fn handshake_until(&self, deadline: Instant) -> Reply {
        let mut identity = tokio::time::timeout_at(deadline, self.identity.lock())
            .await
            .map_err(|_| StartupPhase::Timeout.diagnostic(StartupOrigin::Host))?;
        if let Some(value) = identity.as_ref() {
            if matches!(
                self.state().lifecycle,
                Lifecycle::Lost | Lifecycle::SafelyClosed
            ) {
                return Err(NOT_SENT.into());
            }
            return Ok(value.clone());
        }
        let result = match self.request("handshake", &json!({}), deadline).await {
            Ok(hello) => hello,
            Err(error) => {
                let cause = self.state().failure;
                let phase = match cause {
                    Some(
                        "INVALID_FRAME_SIZE" | "INVALID_WORKER_RESPONSE" | "UNEXPECTED_RESPONSE_ID",
                    ) => StartupPhase::Protocol,
                    Some("WORKER_TIMEOUT") => StartupPhase::Timeout,
                    Some("WORKER_PIPE_CLOSED") => {
                        // Only the unnegotiated handshake may wait briefly for
                        // structured startup evidence. Admission is already sealed.
                        if self.evidence.startup.get().is_none() {
                            let until = deadline.min(Instant::now() + EVIDENCE_LIMIT);
                            let _ =
                                tokio::time::timeout_at(until, self.evidence.reported.notified())
                                    .await;
                        }
                        self.evidence
                            .startup
                            .get()
                            .copied()
                            .unwrap_or(StartupPhase::UnknownExit)
                    }
                    _ if error.starts_with("WORKER_TIMEOUT") || Instant::now() >= deadline => {
                        StartupPhase::Timeout
                    }
                    _ => StartupPhase::Handshake,
                };
                let _ = self.evidence.startup.set(phase);
                self.fail(phase.code());
                return Err(phase.diagnostic(StartupOrigin::worker(&self.role)));
            }
        };
        if result["role"] != self.role
            || result["contract_digest"] != self.contract_digest
            || (self.role != "offline_search" && result["kill_safe"] != false)
        {
            let _ = self.evidence.startup.set(StartupPhase::Protocol);
            self.fail("CONTRACT_MISMATCH");
            return Err(StartupPhase::Protocol.diagnostic(StartupOrigin::worker(&self.role)));
        }
        *identity = Some(result.clone());
        Ok(result)
    }

    pub(crate) async fn call_until(
        &self,
        method: &str,
        params: &Value,
        deadline: Instant,
    ) -> Reply {
        self.handshake_until(deadline).await?;
        let mut attempts = 0;
        loop {
            match self.request(method, params, deadline).await {
                Err(error)
                    if attempts < BUSY_RETRIES
                        && self.role != "offline_search"
                        && !matches!(
                            method,
                            "handshake"
                                | "shutdown"
                                | "job.current"
                                | "job.snapshot"
                                | "job.cancel"
                        )
                        && error == HOST_BUSY
                        && Instant::now() < deadline =>
                {
                    attempts += 1;
                    tokio::time::sleep_until(
                        deadline.min(Instant::now() + Duration::from_millis(BUSY_RETRY_MILLIS)),
                    )
                    .await;
                }
                result => return result,
            }
        }
    }

    pub(crate) async fn run_until(
        &self,
        method: &str,
        params: &Value,
        first_deadline: Instant,
    ) -> Reply {
        let mut job = self.call_until(method, params, first_deadline).await?;
        let deadline = Instant::now() + INTERNAL_JOB_POLL_LIMIT;
        loop {
            match job["state"].as_str() {
                Some("queued" | "running" | "cancel_requested" | "cancelling") => {
                    if Instant::now() >= deadline {
                        return Err(format!("WORKER_JOB_PENDING: {method} job {} remains active; inspect its status", job["job_id"]));
                    }
                    tokio::time::sleep_until(
                        deadline.min(Instant::now() + Duration::from_millis(80)),
                    )
                    .await;
                    job = self
                        .call_until(
                            "job.snapshot",
                            &json!({"job_id":job["job_id"]}),
                            deadline.min(Instant::now() + REQUEST_LIMIT),
                        )
                        .await?;
                }
                Some("failed" | "cancelled") => return Err(worker_error(&job["error"])),
                Some("completed") => return Ok(job["result"].take()),
                _ => return Err("UNKNOWN_JOB_STATE".into()),
            }
        }
    }

    #[cfg(test)]
    pub async fn close(&self) -> bool {
        self.close_until(Instant::now() + CLOSE_LIMIT).await
    }

    pub(crate) async fn close_until(&self, deadline: Instant) -> bool {
        {
            let mut state = self.state();
            match state.lifecycle {
                Lifecycle::SafelyClosed => return true,
                Lifecycle::Lost => return self.exit.borrow().is_some(),
                Lifecycle::Closing => {}
                Lifecycle::Serving => {
                    state.lifecycle = Lifecycle::Closing;
                    state.detach_queue();
                }
            }
        }
        if self.role == "offline_search" {
            self.fail("OFFLINE_WORKER_CLOSED");
            let mut exit = self.exit.clone();
            return matches!(
                tokio::time::timeout_at(deadline, exit.wait_for(Option::is_some)).await,
                Ok(Ok(_))
            );
        }
        match self.call_until("shutdown", &json!({}), deadline).await {
            Ok(value) if value["safe_to_shutdown"] == true => true,
            // Only admit() returns the bare capacity code before enqueueing.
            // A worker error always includes a colon, even with an empty message.
            Err(error) if error != LOCAL_CAPACITY => {
                self.fail("WORKER_UNAVAILABLE");
                self.can_replace().await
            }
            _ => {
                // A local capacity refusal or explicit busy reply leaves the
                // same owner alive for observation, cancellation and close retry.
                let mut state = self.state();
                if state.lifecycle == Lifecycle::Closing {
                    state.lifecycle = Lifecycle::Serving;
                }
                false
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod installed_tests {
    use super::*;

    #[tokio::test]
    async fn early_exit_preserves_stderr_and_exit_code() {
        let log_root = std::env::temp_dir().join(format!(
            "nioh3-worker-early-exit-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        let mut command = if cfg!(windows) {
            let mut cmd = Command::new("cmd");
            cmd.args(["/C", "echo worker_boom 1>&2 && exit /B 42"]);
            cmd
        } else {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "echo worker_boom 1>&2; exit 42"]);
            cmd
        };
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn().expect("spawn test child");
        let stderr = child.stderr.take().expect("stderr pipe");
        let evidence = Arc::new(StderrEvidence::default());
        let drain = spawn_stderr_drain(stderr, evidence.clone());
        let (_stop, retired) = watch::channel(false);
        let (exit, status) = watch::channel(None);
        ProcessObserver {
            role: "offline_search".into(),
            generation: 42,
            data: log_root.clone(),
            exit,
            evidence,
            retired,
        }
        .observe(child, drain)
        .await;
        assert_eq!(status.borrow().and_then(|s| s.code()), Some(42));
        let log = crate::storage::support_log_tail(&log_root, 16_000);
        let _ = std::fs::remove_dir_all(&log_root);
        let stderr_pos = log
            .find("[offline_search-stderr] generation=42")
            .expect("stderr generation");
        let exit_pos = log
            .find("[worker-exit] role=offline_search generation=42 exit_code=0x0000002a")
            .expect("observed exit");
        assert!(stderr_pos < exit_pos && log.contains("drain=complete"));
        assert!(!log.contains("worker_boom"));
        assert_eq!(log.matches("exit_code=").count(), 1);
    }

    #[tokio::test]
    async fn a_late_protected_exit_follows_pending_once_even_if_the_drain_never_finishes() {
        let root = std::env::temp_dir().join(format!("nioh3-late-exit-{}", Uuid::new_v4()));
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/D", "/Q", "/C", "set /p line= & exit /B 42"]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", "read line; exit 42"]);
            command
        };
        let mut child = command.stdin(std::process::Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        let (stop, retired) = watch::channel(false);
        let (exit, status) = watch::channel(None);
        let observer = ProcessObserver {
            role: "save".into(),
            generation: 81,
            data: root.clone(),
            exit,
            evidence: Arc::new(StderrEvidence::default()),
            retired,
        };
        let drain = tokio::spawn(std::future::pending::<&'static str>());
        let monitor = tokio::spawn(observer.observe(child, drain));
        stop.send_replace(true);
        tokio::time::timeout(Duration::from_secs(5), async {
            while !crate::storage::support_log_tail(&root, 4096)
                .contains("generation=81 status=pending")
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert!(status.borrow().is_none());
        input.write_all(b"release\r\n").await.unwrap();
        drop(input);
        tokio::time::timeout(Duration::from_secs(5), monitor)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(status.borrow().and_then(|s| s.code()), Some(42));
        let lines = crate::storage::support_log_tail(&root, 4096);
        assert!(lines.contains("[save-stderr] generation=81 drain=incomplete"));
        assert_eq!(
            lines.matches("generation=81 exit_code=0x0000002a").count(),
            1
        );
        assert_eq!(lines.matches("status=pending").count(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    pub(crate) fn fixture_worker() -> Arc<Worker> {
        let schemas = schemas("runtime", false);
        Arc::new(Worker {
            role: "runtime".to_owned(),
            generation: 7,
            backend: "fixture".into(),
            binary_sha256: None,
            transport: std::sync::Mutex::new(Transport::default()),
            ready: tokio::sync::Notify::new(),
            retired: watch::channel(false).0,
            exit: watch::channel(None).1,
            evidence: Arc::new(StderrEvidence::default()),
            request_schema: schemas.request,
            response_schema: schemas.response,
            contract_digest: schemas.digest,
            identity: Mutex::new(Some(json!({}))),
        })
    }

    fn enqueue(
        state: &mut Transport,
        id: &str,
        deadline: Instant,
    ) -> Result<oneshot::Receiver<(Reply, u32)>, &'static str> {
        let (sender, receiver) = oneshot::channel();
        let binding = Binding::new(
            "runtime",
            7,
            "runtime.player_edit",
            &json!({"operation_id":"op"}),
        )?;
        state.admit(
            Frame {
                id: id.into(),
                bytes: vec![42; 64],
                deadline,
            },
            Pending {
                binding,
                delivery: Delivery::Queued,
                sender,
            },
        )?;
        Ok(receiver)
    }

    #[tokio::test]
    async fn fatal_read_seals_before_observation_and_distinguishes_unsent_work() {
        let worker = fixture_worker();
        let deadline = Instant::now() + Duration::from_secs(5);
        let active = enqueue(&mut worker.state(), "active", deadline).unwrap();
        let queued = enqueue(&mut worker.state(), "queued", deadline).unwrap();
        let (input, mut peer) = tokio::io::duplex(1);
        let (output, mut responses) = tokio::io::duplex(4);
        let writer = tokio::spawn(worker.clone().write_loop(input, worker.retired.subscribe()));
        let reader = tokio::spawn(worker.clone().read_loop(output));
        // The first frame has crossed the write boundary. Keep both pipes open.
        assert_eq!(peer.read_u8().await.unwrap(), 64);
        responses.write_u32_le(0).await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), reader)
            .await
            .unwrap()
            .unwrap();
        assert!(active
            .await
            .unwrap()
            .0
            .unwrap_err()
            .contains("outcome unknown"));
        assert_eq!(queued.await.unwrap().0.unwrap_err(), NOT_SENT);
        assert!(matches!(
            enqueue(&mut worker.state(), "after", deadline),
            Err(NOT_SENT)
        ));
        assert!(worker.state().unresolved["active"]
            .receipt
            .as_ref()
            .unwrap()
            .matches(&json!({"player_edit":{"operation_id":"op"}})));
        assert!(worker.state().active.is_empty());
        assert!(!worker.close().await && !worker.can_replace().await);
        writer.await.unwrap();
        let mut remainder = Vec::new();
        peer.read_to_end(&mut remainder).await.unwrap();
        assert!(remainder.len() < 4);
    }

    #[tokio::test]
    async fn partial_frame_deadline_retires_the_generation() {
        let worker = fixture_worker();
        let deadline = Instant::now() + Duration::from_millis(100);
        let active = enqueue(&mut worker.state(), "partial", deadline).unwrap();
        let queued = enqueue(&mut worker.state(), "later", deadline + REQUEST_LIMIT).unwrap();
        let (input, _stalled) = tokio::io::duplex(1);
        tokio::time::timeout(
            Duration::from_secs(2),
            worker.clone().write_loop(input, worker.retired.subscribe()),
        )
        .await
        .unwrap();
        assert!(active
            .await
            .unwrap()
            .0
            .unwrap_err()
            .starts_with("WORKER_TIMEOUT"));
        assert_eq!(queued.await.unwrap().0.unwrap_err(), NOT_SENT);
        assert_eq!(worker.state().lifecycle, Lifecycle::Lost);
        assert!(!worker.can_replace().await);
    }

    #[tokio::test]
    async fn expired_queue_entries_are_unsent_and_a_stalled_close_is_bounded() {
        let worker = fixture_worker();
        let deadline = Instant::now() + REQUEST_LIMIT;
        let waiters: Vec<_> = (0..ACTIVE_LIMIT)
            .map(|n| enqueue(&mut worker.state(), &n.to_string(), deadline).unwrap())
            .collect();
        assert!(matches!(
            enqueue(&mut worker.state(), "overflow", deadline),
            Err("TOO_MANY_REQUESTS")
        ));
        assert_eq!(worker.expire("0"), Some(NOT_SENT));
        assert!(worker.state().unresolved.is_empty());
        let close = worker.close_until(Instant::now() + Duration::from_millis(50));
        assert!(!tokio::time::timeout(Duration::from_secs(2), close)
            .await
            .unwrap());
        for waiter in waiters.into_iter().skip(1) {
            assert_eq!(waiter.await.unwrap().0.unwrap_err(), NOT_SENT);
        }
        assert_eq!(worker.state().lifecycle, Lifecycle::Lost);
        assert!(!worker.can_replace().await);
    }

    #[tokio::test]
    async fn saturated_close_preserves_all_sent_observations_and_retries_once() {
        let worker = fixture_worker();
        let deadline = Instant::now() + CLOSE_LIMIT;
        let mut waiters = Vec::new();
        {
            let mut state = worker.state();
            for n in 0..ACTIVE_LIMIT {
                let id = n.to_string();
                waiters.push(enqueue(&mut state, &id, deadline).unwrap());
                assert_eq!(state.permit().unwrap().id, id);
                let entry = state.active.get_mut(&id).unwrap();
                entry.binding = Binding::new("runtime", 7, "runtime.status", &json!({})).unwrap();
                entry.delivery = Delivery::Sent;
            }
        }
        assert!(!worker.close_until(deadline).await);
        assert_eq!(worker.state().lifecycle, Lifecycle::Serving);
        assert_eq!(worker.state().active.len(), ACTIVE_LIMIT);
        assert!(!*worker.retired.borrow());
        for (n, waiter) in waiters.into_iter().enumerate().rev() {
            let result = json!({"override_state":"inactive","sequence":n});
            let frame = json!({"id":n.to_string(),"ok":true,"result":result});
            worker.deliver(frame, 32).unwrap();
            assert_eq!(waiter.await.unwrap(), (Ok(result), 32));
        }
        assert!(worker.state().unresolved.is_empty());
        assert!(worker.state().queue.is_empty());
        let reply = async {
            tokio::time::timeout_at(deadline, worker.ready.notified())
                .await
                .unwrap();
            let frame = worker.state().permit().unwrap();
            let message: Value = serde_json::from_slice(&frame.bytes).unwrap();
            assert_eq!(message["method"], "shutdown");
            assert!(worker.state().queue.is_empty());
            worker
                .deliver(
                    json!({"id":frame.id,"ok":true,"result":{"safe_to_shutdown":true}}),
                    32,
                )
                .unwrap();
        };
        let (clean, ()) = tokio::join!(worker.close_until(deadline), reply);
        assert!(clean);
        assert_eq!(worker.state().lifecycle, Lifecycle::SafelyClosed);
        assert!(worker.state().unresolved.is_empty());
    }

    #[test]
    fn late_replies_are_bound_and_unresolved_ids_are_never_evicted() {
        let worker = fixture_worker();
        let deadline = Instant::now() + REQUEST_LIMIT;
        let _first = enqueue(&mut worker.state(), "late", deadline).unwrap();
        worker.state().permit().unwrap();
        worker.state().active.get_mut("late").unwrap().delivery = Delivery::Sent;
        let _ = worker.expire("late");
        let response = json!({"id":"late","ok":true,"result":{
            "job_id":"b".repeat(32),"kind":"runtime.player_edit","state":"running","result":null
        }});
        worker.deliver(response.clone(), 32).unwrap();
        assert!(worker.state().unresolved.is_empty());
        let mut state = Transport::default();
        for n in 0..UNRESOLVED_LIMIT {
            let id = n.to_string();
            let _receiver = enqueue(&mut state, &id, deadline).unwrap();
            state.permit().unwrap();
            state.active.get_mut(&id).unwrap().delivery = Delivery::Sent;
            let _ = state.expire(&id, false);
            assert!(state.active.is_empty());
        }
        assert_eq!(state.failure, Some("WORKER_RECONCILIATION_REQUIRED"));
        assert_eq!(state.unresolved.len(), UNRESOLVED_LIMIT);
        assert!(matches!(
            enqueue(&mut state, "overflow", deadline),
            Err(NOT_SENT)
        ));
        assert_eq!(worker.deliver(response, 32), Err("UNEXPECTED_RESPONSE_ID"));
    }

    #[test]
    fn selection_failures_preserve_closed_codes_without_paths_or_version_details() {
        for code in [
            "GAME_INSTALL_CONFIG_INVALID",
            "GAME_VERSION_UNSUPPORTED",
            "GAME_EXECUTABLE_UNREADABLE",
        ] {
            assert_eq!(
                launch_error(&format!("{code}: CANARY 9.9.9.9")),
                format!("{code}: origin=host phase=resource_context")
            );
        }
    }

    #[test]
    fn receipt_ids_bind_immediate_snapshot_current_cancel_and_late_responses() {
        let worker = fixture_worker();
        for (kind, family) in [
            ("save.commit", ""),
            ("save.operation", ""),
            ("runtime.count_execute", "count_edit"),
            ("runtime.live_add_recover", "live_add"),
            ("runtime.live_batch_status", "live_batch"),
            ("runtime.equipment_add_prepare", "equipment_add"),
            ("runtime.apply_equipment_batch", "equipment_batch"),
            ("runtime.player_edit", "player_edit"),
            ("runtime.prestige_recover", "prestige_edit"),
            ("runtime.shura_jade_edit", "shura_jade_edit"),
            ("runtime.title_progress_recover", "title_progress_edit"),
        ] {
            let field = if family == "live_batch" {
                "batch_id"
            } else {
                "operation_id"
            };
            let key = if family.is_empty() { "plan_id" } else { field };
            let role = kind.split_once('.').unwrap().0;
            let submit = Binding::new(role, 7, kind, &json!({(key):"expected"})).unwrap();
            let owner = JobBinding {
                id: "job".into(),
                kind: kind.into(),
                receipt: submit.receipt.clone(),
            };
            for (actual, accepted) in [("expected", true), ("swapped", false)] {
                let mut receipt = json!({(field):actual});
                if !family.is_empty() {
                    receipt = json!({(family):receipt});
                }
                let job = json!({"job_id":"job","kind":kind,"state":"completed","result":receipt});
                assert_eq!(submit.accepts(role, 7, &job, None), accepted, "{kind}");
                for method in ["job.snapshot", "job.cancel", "job.current"] {
                    let (params, reply) = if method == "job.current" {
                        (json!({}), json!({"job":job}))
                    } else {
                        (json!({"job_id":"job"}), job.clone())
                    };
                    let request = Binding::new(role, 7, method, &params).unwrap();
                    assert_eq!(
                        request.accepts(role, 7, &reply, Some(&owner)),
                        accepted,
                        "{kind} via {method}"
                    );
                }
            }
        }
        let equipment = ReceiptBinding::for_request(
            "runtime.equipment_add_execute",
            &json!({"operation_id":"expected"}),
        )
        .unwrap();
        for (actual, accepted) in [("expected", true), ("swapped", false)] {
            let result = json!({"equipment_add":{"operation_id":"expected",
                "comparison":{"operation_id":actual}}});
            assert_eq!(equipment.matches(&result), accepted);
        }
        for kind in ["runtime.live_add_prepare", "runtime.live_batch_prepare"] {
            let submit =
                Binding::new("runtime", 7, kind, &json!({"previous_operation_id":"old"})).unwrap();
            assert!(submit.receipt.is_none());
        }
        // Real timeout and late dispatch retain the original binding after the waiter leaves.
        for (actual, accepted) in [("expected", true), ("swapped", false)] {
            let waiter = {
                let mut state = worker.state();
                let waiter = enqueue(&mut state, "late", Instant::now() + REQUEST_LIMIT).unwrap();
                state.permit().unwrap();
                let entry = state.active.get_mut("late").unwrap();
                entry.binding = Binding::new(
                    "runtime",
                    7,
                    "runtime.live_batch_status",
                    &json!({"batch_id":"expected"}),
                )
                .unwrap();
                entry.delivery = Delivery::Sent;
                waiter
            };
            drop(waiter);
            assert!(worker.expire("late").is_some());
            let result = worker.deliver(
                json!({"id":"late","ok":true,"result":{
                    "kind":"runtime.live_batch_status","job_id":"job","state":"completed",
                    "result":{"live_batch":{"batch_id":actual}}
                }}),
                32,
            );
            assert_eq!(result.is_ok(), accepted);
            assert_eq!(worker.state().lifecycle == Lifecycle::Lost, !accepted);
        }
    }

    #[test]
    fn response_binding_rejects_swapped_direct_job_role_generation_and_business_id() {
        let job =
            json!({"job_id":"job","kind":"runtime.player_edit","state":"running","result":null});
        let read = Binding::new("runtime", 2, "runtime.player_resources", &json!({})).unwrap();
        assert!(!read.accepts("runtime", 2, &job, None));
        assert!(!read.accepts("runtime", 2, &json!({"player_edit":{}}), None));
        let observe = Binding::new("runtime", 2, "job.snapshot", &json!({"job_id":"job"})).unwrap();
        let owner = JobBinding {
            id: "job".into(),
            kind: "runtime.player_edit".into(),
            receipt: ReceiptBinding::for_request(
                "runtime.player_edit",
                &json!({"operation_id":"op"}),
            ),
        };
        assert!(observe.accepts("runtime", 2, &job, Some(&owner)));
        assert!(!observe.accepts("runtime", 2, &job, None));
        let mut completed = job.clone();
        completed["state"] = json!("completed");
        completed["result"] = json!({"player_edit":{"operation_id":"unexpected"}});
        assert!(!observe.accepts("runtime", 2, &completed, Some(&owner)));
        assert!(!observe.accepts("save", 2, &job, None));
        assert!(!observe.accepts("runtime", 3, &job, None));
        assert!(!observe.accepts(
            "runtime",
            2,
            &job,
            Some(&JobBinding {
                id: "job".into(),
                kind: "runtime.prestige_edit".into(),
                receipt: None
            })
        ));
        let mut other = job.clone();
        other["job_id"] = json!("other");
        assert!(!observe.accepts("runtime", 2, &other, None));
        other["job_id"] = json!("job");
        other["kind"] = json!("save.discover");
        assert!(!observe.accepts("runtime", 2, &other, None));
        assert_ne!(
            worker_error(
                &json!({"code":"OPERATION_REJECTED","message":"hint BUSY: protected operation is still running"})
            ),
            HOST_BUSY
        );
        assert_ne!(
            worker_error(
                &json!({"code":"OPERATION_REJECTED: BUSY","message":"protected operation is still running"})
            ),
            HOST_BUSY
        );
    }

    #[tokio::test]
    async fn stderr_read_error_is_explicit_and_discards_free_text() {
        struct FailingPipe;
        impl tokio::io::AsyncRead for FailingPipe {
            fn poll_read(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                _: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::task::Poll::Ready(Err(std::io::Error::other("D:/Users/CANARY")))
            }
        }
        let evidence = Arc::new(StderrEvidence::default());
        let outcome = spawn_stderr_drain(FailingPipe, evidence.clone())
            .await
            .unwrap();
        let line = evidence.tail.lock().unwrap().summary(27, outcome);
        assert!(line.contains("generation=27 drain=read_error"));
        assert!(!line.contains("CANARY"));
    }

    #[tokio::test]
    async fn handshake_keeps_typed_failure_and_distinguishes_a_short_header() {
        let worker = fixture_worker();
        *worker.identity.lock().await = None;
        worker
            .evidence
            .record(&[], "NIOH3_STARTUP_V1 archive_member 351\n");
        worker.fail("WORKER_PIPE_CLOSED");
        assert_eq!(
            worker.handshake().await.unwrap_err(),
            "PC30001_INVALID_DATA: archive 03 member 351 origin=runtime phase=archive_member"
        );
        let worker = fixture_worker();
        *worker.identity.lock().await = None;
        worker.clone().read_loop(&[1_u8, 2][..]).await;
        assert_eq!(
            worker.handshake().await.unwrap_err(),
            "CONTRACT_MISMATCH: origin=runtime phase=protocol"
        );
        assert_eq!(worker.diagnostics().await["startupPhase"], "protocol");
        assert_eq!(
            launch_error("RUST_WORKER_CHANGED: D:/Users/CANARY"),
            "RUST_WORKER_CHANGED: origin=host phase=binary_identity"
        );
    }

    #[test]
    fn finished_searches_reach_the_log_only_in_the_closed_shape() {
        let mut tail = StderrTail::default();
        let line = "NIOH3_SEARCH_V1 cuda fused 4 262144 31 12 7 25";
        tail.push(b"", "NIOH3_SEARCH_V1 cuda fused 4 2621");
        tail.push(b"", "44 31 12 7 25\r\n");
        for bad in [
            format!("{line} C:/Users/private"),
            line.replace("cuda", "private"),
            line.replace(" 25", " x"),
            line.replace(" 25", ""),
        ] {
            tail.push(b"", &format!("{bad}\n"));
        }
        let lines = tail.report(3, "pending");
        assert_eq!(
            lines[0],
            "generation=3 search_backend=cuda route=fused dispatches=4 trials=262144 returned=31 device_ms=12 replay_ms=7 elapsed_ms=25"
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            tail.report(3, "pending").len(),
            1,
            "a search is logged once"
        );
        for _ in 0..SEARCH_RECORD_LIMIT + 2 {
            tail.push(b"", &format!("{line}\n"));
        }
        assert_eq!(tail.report(3, "pending").len(), SEARCH_RECORD_LIMIT + 1);

        let root = std::env::temp_dir().join(format!("nioh3-search-record-{}", Uuid::new_v4()));
        crate::storage::log(&root, "offline_search-stderr", &lines[0]);
        let logged = std::fs::read_to_string(root.join("logs/desktop.log")).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(logged.trim_end().ends_with(&lines[0]), "{logged}");
    }

    #[test]
    fn bounded_stderr_recognizes_only_complete_startup_records() {
        let mut tail = StderrTail::default();
        assert_eq!(
            tail.push(
                &[1; STDERR_TAIL_LIMIT],
                "partial\nNIOH3_STARTUP_V1 archive_"
            ),
            None
        );
        assert_eq!(
            tail.push(&[2; STDERR_TAIL_LIMIT], "member 351\r\n"),
            Some(StartupPhase::ArchiveMember(351))
        );
        assert_eq!(tail.bytes.len(), STDERR_TAIL_LIMIT);
        assert_eq!(tail.dropped, STDERR_TAIL_LIMIT as u64);
        assert_eq!(
            StartupPhase::from_marker("NIOH3_STARTUP_V1 resource_context private"),
            None
        );
        assert_eq!(
            StartupPhase::UnknownExit.diagnostic(StartupOrigin::Save),
            "WORKER_EXIT_UNKNOWN: origin=save phase=unknown_exit"
        );
        assert_eq!(
            catalog_error("PC30001_INVALID_DATA: archive 03 member 351 private"),
            "PC30001_INVALID_DATA: archive 03 member 351 origin=catalog phase=archive_member"
        );
    }

    fn schemas(role: &str, enabled: bool) -> worker_schemas::Schemas {
        let prefix = if role == "offline_search" {
            ""
        } else {
            "protected-"
        };
        let read = |kind: &str| {
            std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../../packages/contracts/{prefix}{kind}.schema.json"
            )))
            .unwrap()
        };
        compile_schemas(role, &read("request"), &read("response"), enabled).unwrap()
    }

    #[test]
    fn installed_contracts_preserve_raw_digest_and_validate_bounds() {
        for role in ["offline_search", "save", "runtime"] {
            let installed = schemas(role, true);
            let legacy = schemas(role, false);
            assert_eq!(installed.digest, legacy.digest);
            let mut frame = if role == "offline_search" {
                json!({"protocol":1,"id":"q","method":"candidate.preview","params":{"level":200,"playthrough":5,"rarity":5,"revision":2,"record_type":0xd523,"calamity_extra":true,"seed":42,"pity":0,"preservation_threshold":10000,"counter":4,"reroll_slot":2}})
            } else {
                json!({"protocol":1,"id":"q","method":format!("{role}.equipment_rules"),"params":{"item_id":1,"level":200,"rarity":5,"mode_mask":4}})
            };
            assert!(!legacy.request.is_valid(&frame));
            assert!(installed.request.is_valid(&frame), "{role}");
            let mut unknown = frame.clone();
            unknown["params"]["unknown"] = json!(true);
            assert!(!installed.request.is_valid(&unknown));
            frame["params"]["level"] = json!(201);
            assert!(!installed.request.is_valid(&frame));
            frame["params"]["level"] = json!(200);
            frame["params"]["mode_mask"] = json!(3);
            assert!(!installed.request.is_valid(&frame));
            if role != "offline_search" {
                let mut character = json!({"protocol":1,"id":"r","ok":true,"result":{
                    "source":"runtime","game_version":"3.0.1.0","process_id":41,"currencies":{"amrita":0,"gold":0},
                    "equipment_slots":1,"equipment":[{"slot_index":0,"item_id":0x8d5b,"appearance_id":0,"quantity":1,
                    "level":200,"level_before_forge":200,"plus":0,"familiarity":0,"inventory_key":1,"seed":42,"rarity":5,
                    "effects":[],"audit":{"natural":false,"findings":[{"code":"not_in_pool","slot":0}]}}]}});
                assert!(installed.response.is_valid(&character));
                character["result"]["equipment"][0]["audit"]["findings"][0]["unknown"] = json!(1);
                assert!(!installed.response.is_valid(&character));
                let report = json!({"protocol":1,"id":"r","ok":true,"result":{"compatibility":{
                    "present":true,"game_version":"3.0.1.0","reference_match":false,"warning":true,
                    "accepted":false,"backup":null,"plan":null,"hard_blocks":[],
                    "differences":[{"code":"live_write_acceptance_pending","expected":"verified_reference",
                        "actual":"pc_v3_00_01_live_write_unaccepted"}]}}});
                assert!(installed.response.is_valid(&report));
                for (pointer, value) in [
                    ("/differences/0/code", json!("unknown")),
                    ("/differences/0/actual", json!(1)),
                    ("/differences", json!([])),
                    ("/hard_blocks", json!([{"unknown":true}])),
                    ("/reference_match", json!(true)),
                ] {
                    let mut invalid = report.clone();
                    *invalid["result"]["compatibility"]
                        .pointer_mut(pointer)
                        .unwrap() = value;
                    assert!(!installed.response.is_valid(&invalid), "{pointer}");
                }
                let mut invalid = report;
                invalid["result"]["compatibility"]["unknown"] = json!(true);
                assert!(!installed.response.is_valid(&invalid));
                let report_302 = json!({"protocol":1,"id":"r","ok":true,"result":{"compatibility":{
                    "present":true,"game_version":"3.0.2.0","reference_match":true,"warning":false,
                    "accepted":false,"backup":null,"plan":null,"hard_blocks":[],"differences":[]}}});
                assert!(installed.response.is_valid(&report_302));
                let report_311 = json!({"protocol":1,"id":"r","ok":true,"result":{"compatibility":{
                    "present":true,"game_version":"3.1.1.0","reference_match":true,"warning":false,
                    "accepted":false,"backup":null,"plan":null,"hard_blocks":[],"differences":[]}}});
                assert!(installed.response.is_valid(&report_311));
            }
        }
    }

    #[test]
    fn installed_worker_frames() {
        use crate::game_version::{FileVersionReader, WindowsFileVersionReader};
        use crate::pc30001_test_input::{game, input};
        use std::io::{Read, Write};
        let (Some(game), Some(search), Some(protected)) = (
            game(),
            input("NIOH3_RUST_SEARCH_WORKER", None),
            input("NIOH3_RUST_PROTECTED_WORKER", None),
        ) else {
            return;
        };
        let installed_version = WindowsFileVersionReader.read(&game).unwrap().dotted();
        let mut completed = Vec::new();
        let mut offline_context_digest = Value::Null;
        let mut prediction = Value::Null;
        let mut saved = Value::Null;
        for (role, executable) in [
            ("offline_search", &search),
            ("save", &protected),
            ("runtime", &protected),
        ] {
            let schemas = schemas(role, true);
            let mut command = std::process::Command::new(executable);
            command.env("NIOH3_PC30001_EXECUTABLE", &game);
            if role == "offline_search" {
                command.arg("--dev-preview-only");
            } else {
                command
                    .args(["--dev-protected-only", "--role", role, "--state-root"])
                    .arg(std::env::temp_dir().join(format!("w2c-{role}-{}", std::process::id())));
            }
            if role != "runtime" {
                command.args(["--game-file-version", &installed_version]);
            }
            let mut child = command
                .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
                .args([
                    "--data-root",
                    "data",
                    "--contract-dir",
                    "packages/contracts",
                ])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut input = child.stdin.take().unwrap();
            let mut output = child.stdout.take().unwrap();
            let mut send = |method: &str, params: Value| {
                let frame = json!({"protocol":1,"id":"test","method":method,"params":params});
                assert!(schemas.request.is_valid(&frame), "{method}: {params}");
                let bytes = serde_json::to_vec(&frame).unwrap();
                input
                    .write_all(&(bytes.len() as u32).to_le_bytes())
                    .unwrap();
                input.write_all(&bytes).unwrap();
                let mut size = [0; 4];
                output.read_exact(&mut size).unwrap();
                let mut response = vec![0; u32::from_le_bytes(size) as usize];
                output.read_exact(&mut response).unwrap();
                let reply: Value = serde_json::from_slice(&response).unwrap();
                assert_eq!(reply["id"], "test");
                assert_eq!(reply["ok"], true, "{method}: {}", reply["error"]);
                assert!(schemas.response.is_valid(&reply), "{method} invalid");
                reply["result"].clone()
            };
            let handshake = send("handshake", json!({}));
            assert_eq!(handshake["contract_digest"], schemas.digest);
            if role == "offline_search" {
                offline_context_digest = handshake["context"]["context_digest"].clone();
                assert!(offline_context_digest.is_string());
                let query = json!({"playthrough":5,"calamity_extra":true,"revision":2,"rarity":5,"level":200,
                    "primary_effect_ids":[],"required_secondary_ids":[],"required_secondary_id_groups":[],
                    "grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],"auxiliary":{
                    "required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
                    "required_special_rule_keys":[],"required_special_rule_key_groups":[],
                    "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}});
                send("search.feasibility", json!({"query":query}));
                let mut job = send(
                    "search.start",
                    json!({"context_digest":handshake["context"]["context_digest"],
                    "query":query,"result_count":1,"page_trials":4096,"job_trials":4096,
                    "allow_cpu_fallback":true,"resume_token":null}),
                );
                let deadline = std::time::Instant::now() + Duration::from_secs(30);
                while job["state"] != "completed" {
                    assert!(
                        job["state"] != "failed" && std::time::Instant::now() < deadline,
                        "{}",
                        job["error"]
                    );
                    std::thread::sleep(Duration::from_millis(10));
                    job = send("job.snapshot", json!({"job_id":job["job_id"]}));
                }
                assert_eq!(job["candidates"].as_array().unwrap().len(), 1);
                let hit = &job["candidates"][0];
                assert_eq!(hit["record_type"], 0xd523);
                assert_eq!(hit["evidence"], "bounded_installed_replay");
                assert!(!hit["stage_one_effects"].as_array().unwrap().is_empty());
                assert_eq!(hit["mode_mask"], 4);
                let transfer = send(
                    "candidate.export",
                    json!({"job_id":job["job_id"],"candidate_id":hit["candidate_id"]}),
                );
                assert_eq!(transfer["level"], 200);
                assert_eq!(transfer["stage_one_effects"], hit["stage_one_effects"]);
                for ng in 1..=5 {
                    for revision in [1, 2] {
                        let mut p = json!({"playthrough":ng,"rarity":5,"revision":revision,"calamity_extra":ng==5&&revision==2,"locale":"zh-CN"});
                        let catalog = send("search.catalog", p.clone());
                        let mask = if ng != 5 {
                            1
                        } else if revision == 2 {
                            4
                        } else {
                            2
                        };
                        assert_eq!(catalog["revision"], revision);
                        assert_eq!(catalog["mode_mask"], mask);
                        assert!(!catalog["ordinary_effects"].as_array().unwrap().is_empty());
                        p.as_object_mut().unwrap().remove("locale");
                        p["seed"] = json!(42);
                        p["level"] = json!(200);
                        let result = send("candidate.preview", p);
                        let candidate = &result["candidate"];
                        assert_eq!(candidate["revision"], revision);
                        assert_eq!(candidate["mode_mask"], mask);
                        assert_eq!(candidate["playthrough"], ng);
                        assert_eq!(result["transfer"]["level"], 200);
                        if mask == 4 {
                            assert_eq!(candidate["seed"], 0x3000_002a);
                            prediction = completion_input(&result["transfer"]);
                        }
                        let transfer =
                            json!({"protocol":1,"id":"test","ok":true,"result":result["transfer"]});
                        assert!(schemas.response.is_valid(&transfer));
                        for (key, bad) in [("mode_mask", 3), ("level", 201), ("unknown", 1)] {
                            let mut invalid = transfer.clone();
                            invalid["result"][key] = json!(bad);
                            assert!(!schemas.response.is_valid(&invalid), "{key}");
                        }
                    }
                }
            } else {
                let facts = send(
                    &format!("{role}.equipment_rules"),
                    json!({"item_id":0x8d5b,"rarity":5,"level":200,"mode_mask":4}),
                );
                assert_eq!(facts["installed_rules"]["value_level"], 210);
                assert_eq!(facts["installed_rules"]["level_cap"], 200);
                assert_eq!(
                    facts["installed_rules"]["restricted_skill_keys"]
                        .as_array()
                        .unwrap()
                        .len(),
                    50
                );
                assert_eq!(
                    facts["installed_rules"]["soul_plus_prices"]
                        .as_array()
                        .unwrap()
                        .len(),
                    121
                );
                let values = send(
                    &format!("{role}.effect_values"),
                    json!({"effect_id":28203,"rarity":5,"level":200}),
                );
                assert_eq!(values["by_roll"].as_array().unwrap().len(), 101);
                let result = send(
                    &format!("{role}.scroll_completion_predict"),
                    prediction.clone(),
                );
                let detail = &result["completion_prediction"];
                assert_eq!(detail["seed"], 0x3000_002a);
                assert_eq!(detail["attempts"], 3);
                assert!(detail["branches"].as_array().unwrap().len() > 1);
                if role == "save" {
                    assert_eq!(
                        handshake["context"]["context_digest"],
                        offline_context_digest
                    );
                    saved = result;
                } else {
                    assert_eq!(result, saved);
                    let status = send("runtime.compatibility", json!({"action":"inspect"}));
                    assert!(status["compatibility"]["present"].is_boolean());
                }
            }
            send("shutdown", json!({}));
            drop(input);
            assert!(child.wait().unwrap().success());
            eprintln!("Verified installed worker role {role}");
            completed.push(role);
        }
        assert_eq!(completed, ["offline_search", "save", "runtime"]);
    }

    // Populate a disposable scroll from the real search transfer for both protected roles.
    fn completion_input(transfer: &Value) -> Value {
        let mut record = [0u8; 232];
        record[..2].copy_from_slice(&0xd523u16.to_le_bytes());
        record[6] = 200;
        record[15] = 2;
        record[32..36].copy_from_slice(&0x3000_002au32.to_le_bytes());
        record[48..52].copy_from_slice(&[5, 5, 0, 3]);
        let effects = transfer["effects"].as_array().unwrap();
        assert!((1..=7).contains(&effects.len()));
        for (i, slot) in record[52..220]
            .as_chunks_mut::<24>()
            .0
            .iter_mut()
            .enumerate()
        {
            slot[4..8].fill(255);
            if let Some(effect) = effects.get(i) {
                for (bytes, key) in slot.as_chunks_mut::<4>().0.iter_mut().zip([
                    "prefix",
                    "effect_id",
                    "value",
                    "metadata",
                    "tail_0",
                    "tail_1",
                ]) {
                    let word = effect[key].as_i64().unwrap() as u32;
                    bytes.copy_from_slice(&word.to_le_bytes());
                }
            }
        }
        let hex = record
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        json!({"record_hex":hex,"context_digest":transfer["context_digest"]})
    }
}
