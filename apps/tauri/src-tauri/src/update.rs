use crate::{onefile, package, state_roots::ProfileMode, storage};
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::Mutex;

#[derive(Clone, Deserialize, Serialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Manifest {
    pub schema: String,
    pub version: String,
    pub channel: String,
    pub platform: String,
    pub notes: String,
    pub asset: Asset,
    pub signature: String,
}
#[derive(Serialize)]
struct Payload<'a> {
    schema: &'a str,
    version: &'a str,
    channel: &'a str,
    platform: &'a str,
    notes: &'a str,
    asset: &'a Asset,
}
pub fn validate(manifest: &Manifest) -> Result<(), String> {
    let key = base64::engine::general_purpose::STANDARD
        .decode("c6oPCnJE4B+7ZnDUkZRJzUo3PZQmlM/eMlFqRC1h3dU=")
        .map_err(|e| e.to_string())?;
    validate_with_key(manifest, key.try_into().map_err(|_| "UPDATE_KEY_INVALID")?)
}
pub(crate) fn validate_with_key(manifest: &Manifest, key: [u8; 32]) -> Result<(), String> {
    let a = &manifest.asset;
    if manifest.schema != "nioh3-tauri-update/v1"
        || manifest.platform != "win32-x64"
        || !["stable", "beta"].contains(&manifest.channel.as_str())
        || manifest.notes.len() > 32000
        || manifest.version.len() > 40
        || version(&manifest.version).is_none()
    {
        return Err("UPDATE_MANIFEST_INVALID".into());
    }
    if manifest.channel == "stable" && manifest.version.contains('-') {
        return Err("UPDATE_CHANNEL_MISMATCH".into());
    }
    if !package::safe_relative(&a.name)
        || a.name.contains('/')
        || !a.name.ends_with(".zip")
        || a.size == 0
        || a.size > 1_073_741_824
        || a.sha256.len() != 64
        || !a.sha256.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("UPDATE_ASSET_INVALID".into());
    }
    let expected = format!(
        "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v{}/{}",
        manifest.version, a.name
    );
    if a.url != expected {
        return Err("UPDATE_ASSET_ORIGIN_INVALID".into());
    }
    let decode = |s: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(s)
            .map_err(|e| e.to_string())
    };
    let signature =
        Signature::from_slice(&decode(&manifest.signature)?).map_err(|e| e.to_string())?;
    let payload = Payload {
        schema: &manifest.schema,
        version: &manifest.version,
        channel: &manifest.channel,
        platform: &manifest.platform,
        notes: &manifest.notes,
        asset: a,
    };
    VerifyingKey::from_bytes(&key)
        .map_err(|e| e.to_string())?
        .verify(
            &serde_json::to_vec(&payload).map_err(|e| e.to_string())?,
            &signature,
        )
        .map_err(|_| "UPDATE_SIGNATURE_INVALID".into())
}
fn channel_accepts_manifest(channel: &str, manifest_channel: &str) -> bool {
    match channel {
        "stable" => manifest_channel == "stable",
        "beta" => matches!(manifest_channel, "beta" | "stable"),
        _ => false,
    }
}
fn version(value: &str) -> Option<(u32, u32, u32, u8, u32)> {
    let (base, suffix) = value.split_once('-').unwrap_or((value, ""));
    let parts: Vec<_> = base.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let (rank, n) = if suffix.is_empty() {
        (3, 0)
    } else {
        let (tag, n) = suffix.split_once('.')?;
        (
            match tag {
                "beta" => 1,
                "rc" => 2,
                _ => return None,
            },
            n.parse().ok()?,
        )
    };
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
        rank,
        n,
    ))
}
mod session;
pub(crate) use session::{Action, CloseOutcome, Request};
use session::{Channel, Effect, Owner, Phase, Session, Staged, Startup};

/// Older helpers supplied the same explicit path for normal and isolated
/// startup. There is no safe way to infer consent to merge or switch roots.
/// Capture a hint before cleanup acknowledges the previous receipt.
fn legacy_profile_hint<'a>(
    cache: &Path,
    mode: ProfileMode,
    legacy: impl FnOnce() -> Option<&'a Path>,
) -> bool {
    if mode != ProfileMode::Isolated {
        return false;
    }
    let Some(profile) = cache.parent() else {
        return false;
    };
    let receipt = cache.join("last-update-result.json");
    if !std::fs::symlink_metadata(&receipt).is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024) {
        return false;
    }
    let Some(report) = std::fs::read(&receipt)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return false;
    };
    report["status"] == "awaiting-startup"
        && report.get("profileMode").is_none()
        && crate::state_roots::configured_data_root(profile, legacy)
            .is_ok_and(|path| path != profile)
}

pub struct Updater {
    pub root: PathBuf,
    profile_mode: ProfileMode,
    legacy_profile_hint: bool,
    session: Mutex<Session>,
    acknowledgement: tokio::sync::OnceCell<()>,
}
impl Updater {
    pub fn new<'a>(
        root: PathBuf,
        profile_mode: ProfileMode,
        packaged: bool,
        legacy: impl FnOnce() -> Option<&'a Path>,
    ) -> Arc<Self> {
        Arc::new(Self {
            legacy_profile_hint: packaged && legacy_profile_hint(&root, profile_mode, legacy),
            root,
            profile_mode,
            session: Mutex::new(Session::new(packaged)),
            acknowledgement: tokio::sync::OnceCell::new(),
        })
    }

    /// Only acknowledgement waits for game workers. Status and signed
    /// discovery stay available while they are offline or negotiating.
    pub async fn acknowledge(
        &self,
        handshake: impl std::future::Future<Output = Result<(), String>>,
        cleanup: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.acknowledgement
            .get_or_try_init(|| async {
                if self.session.lock().await.startup == Startup::Development {
                    return Ok(());
                }
                if let Err(error) = handshake.await {
                    self.session.lock().await.startup = Startup::HandshakeFailed;
                    return Err(error);
                }
                if let Err(error) = cleanup() {
                    self.session.lock().await.startup = Startup::CleanupPending;
                    return Err(error);
                }
                self.session.lock().await.startup = Startup::Acknowledged;
                Ok(())
            })
            .await
            .copied()
    }

    pub async fn state(&self, requested: Channel) -> Value {
        let mut value = self.session.lock().await.published(requested);
        value["legacyProfileHint"] = json!(self.legacy_profile_hint);
        value
    }

    pub async fn finish_close(&self, clean: bool) -> CloseOutcome {
        self.session.lock().await.finish_close(clean)
    }

    pub async fn release_install(&self) {
        self.session.lock().await.release_install();
    }

    fn retire(&self, stage: &Path) {
        // Only the UUID folder for the superseded download is disposable.
        // A cleanup refusal cannot make that package eligible again.
        if let Some(folder) = stage.parent().filter(|folder| {
            folder.parent() == Some(&self.root)
                && folder
                    .file_name()
                    .is_some_and(|name| uuid::Uuid::parse_str(&name.to_string_lossy()).is_ok())
        }) {
            let _ = package::remove_child(&self.root, folder, false);
        }
    }

    async fn settle(&self, owner: Owner, result: Result<Phase, String>) {
        let unused = self.session.lock().await.settle(owner, result);
        if let Some(stage) = unused {
            self.retire(&stage);
        }
    }

    /// True requests a close for the install just reserved under the mutex.
    pub async fn action(self: &Arc<Self>, request: &Request) -> Result<bool, String> {
        let effect = self.session.lock().await.dispatch(request)?;
        match effect {
            Effect::Observe => {}
            Effect::Retire(stage) => self.retire(&stage),
            Effect::Close => return Ok(true),
            Effect::Check(owner) => {
                let updater = self.clone();
                tokio::spawn(async move {
                    let result = updater.check(owner.channel.name()).await;
                    updater.settle(owner, result).await;
                });
            }
            Effect::Download(owner, manifest) => {
                let updater = self.clone();
                tokio::spawn(async move {
                    let result = updater.download(owner, manifest).await;
                    updater.settle(owner, result).await;
                });
            }
        }
        Ok(false)
    }

    fn client() -> Result<reqwest::Client, String> {
        reqwest::Client::builder()
            .user_agent("Nioh3Studio")
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())
    }
    async fn bounded(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>, String> {
        let mut response = client
            .get(url)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![];
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > limit {
                return Err("UPDATE_RESPONSE_TOO_LARGE".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
    async fn check(&self, channel: &str) -> Result<Phase, String> {
        let client = Self::client()?;
        let releases:Vec<Value>=serde_json::from_slice(&Self::bounded(&client,"https://api.github.com/repos/Master-Bayesian/Nioh3-Scroll-Generator/releases?per_page=20",1_048_576).await?).map_err(|e|e.to_string())?;
        let mut best: Option<Manifest> = None;
        for release in releases.iter().take(20) {
            if release["draft"] == true || (channel == "stable" && release["prerelease"] == true) {
                continue;
            }
            let Some(assets) = release["assets"].as_array() else {
                continue;
            };
            let Some(asset) = assets.iter().find(|a| a["name"] == "tauri-update.json") else {
                continue;
            };
            let url = asset["browser_download_url"]
                .as_str()
                .ok_or("UPDATE_ORIGIN_INVALID")?;
            let prefix =
                "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/";
            if !url.starts_with(prefix) {
                return Err("UPDATE_ORIGIN_INVALID".into());
            }
            let manifest: Manifest =
                serde_json::from_slice(&Self::bounded(&client, url, 131072).await?)
                    .map_err(|e| e.to_string())?;
            validate(&manifest)?;
            if channel_accepts_manifest(channel, &manifest.channel)
                && best
                    .as_ref()
                    .is_none_or(|b| version(&manifest.version) > version(&b.version))
            {
                best = Some(manifest);
            }
        }
        Ok(
            match best.filter(|m| version(&m.version) > version(env!("CARGO_PKG_VERSION"))) {
                Some(manifest) => Phase::Available(manifest),
                None => Phase::Current,
            },
        )
    }
    async fn download(&self, owner: Owner, manifest: Manifest) -> Result<Phase, String> {
        validate(&manifest)?;
        let folder = self.root.join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let result = async {
            let archive = folder.join("package.zip");
            let stage = folder.join("package");
            let mut response = Self::client()?
                .get(&manifest.asset.url)
                .timeout(Duration::from_secs(600))
                .send()
                .await
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&archive)
                .map_err(|e| e.to_string())?;
            let mut size = 0u64;
            let mut hash = Sha256::new();
            while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
                size += chunk.len() as u64;
                if size > manifest.asset.size {
                    return Err("UPDATE_TOO_LARGE".into());
                }
                hash.update(&chunk);
                file.write_all(&chunk).map_err(|e| e.to_string())?;
                self.session.lock().await.progress(owner, size)?;
            }
            file.sync_all().map_err(|e| e.to_string())?;
            drop(file);
            if size != manifest.asset.size
                || format!("{:x}", hash.finalize()) != manifest.asset.sha256
            {
                return Err("UPDATE_HASH_MISMATCH".into());
            }
            package::extract(&archive, &stage)?;
            if package::verify(&stage)?.version != manifest.version {
                return Err("UPDATE_VERSION_MISMATCH".into());
            }
            storage::write_json(
                &folder.join("verified-update.json"),
                &serde_json::to_value(&manifest).map_err(|e| e.to_string())?,
            )?;
            // One-file clients rebuild the original executable from this signed archive.
            if onefile::context()?.is_none() {
                std::fs::remove_file(archive).map_err(|e| e.to_string())?;
            }
            let manifest_hash = package::hash_file(&stage.join("build-manifest.json"))?;
            Ok(Phase::Ready(Staged {
                manifest,
                stage,
                manifest_hash,
            }))
        }
        .await;
        if result.is_err() {
            let _ = package::remove_child(&self.root, &folder, false);
        }
        result
    }
    pub fn cleanup(&self, target: &Path) -> Result<(), String> {
        if !self.root.exists() {
            return Ok(());
        }
        let report = self.root.join("last-update-result.json");
        if report.exists() {
            let mut receipt: Value =
                serde_json::from_slice(&std::fs::read(&report).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if receipt["status"] == "awaiting-startup" {
                if receipt["mode"] == "onefile" {
                    let context = onefile::context()?.ok_or("ONEFILE_CONTEXT_MISSING")?;
                    onefile::acknowledge(&mut receipt, &report, target, &context)?;
                } else {
                    let recorded =
                        PathBuf::from(receipt["target"].as_str().ok_or("UPDATE_RECEIPT_INVALID")?)
                            .canonicalize()
                            .map_err(|e| e.to_string())?;
                    if recorded != target.canonicalize().map_err(|e| e.to_string())?
                        || receipt["manifestHash"].as_str().map(str::to_lowercase)
                            != Some(package::hash_file(&target.join("build-manifest.json"))?)
                    {
                        return Err("UPDATE_RECEIPT_MISMATCH".into());
                    }
                    let previous = PathBuf::from(
                        receipt["previous"]
                            .as_str()
                            .ok_or("UPDATE_RECEIPT_INVALID")?,
                    );
                    let expected = format!(
                        "{}.previous-",
                        target
                            .file_name()
                            .ok_or("UPDATE_TARGET_INVALID")?
                            .to_string_lossy()
                    );
                    let name = previous
                        .file_name()
                        .ok_or("UPDATE_RECEIPT_INVALID")?
                        .to_string_lossy();
                    if !name.starts_with(&expected)
                        || uuid::Uuid::parse_str(&name[expected.len()..]).is_err()
                    {
                        return Err("UPDATE_PREVIOUS_INVALID".into());
                    }
                    // The NSIS installer owns one file beside the portable
                    // product. The update helper copies it into the replacement so
                    // Add/Remove Programs keeps working. Remove the rollback copy
                    // only when it is byte-identical to the installed copy; every
                    // other extra file still causes fail-safe preservation below.
                    let previous_uninstaller = previous.join("uninstall.exe");
                    if previous_uninstaller.exists() {
                        let installed_uninstaller = target.join("uninstall.exe");
                        let previous_metadata = std::fs::symlink_metadata(&previous_uninstaller)
                            .map_err(|e| e.to_string())?;
                        let installed_metadata = std::fs::symlink_metadata(&installed_uninstaller)
                            .map_err(|e| e.to_string())?;
                        if previous_metadata.file_type().is_symlink()
                            || installed_metadata.file_type().is_symlink()
                            || !previous_metadata.is_file()
                            || !installed_metadata.is_file()
                            || previous_metadata.len() == 0
                            || previous_metadata.len() > 64 * 1024 * 1024
                            || previous_metadata.len() != installed_metadata.len()
                            || package::hash_file(&previous_uninstaller)?
                                != package::hash_file(&installed_uninstaller)?
                        {
                            return Err("UPDATE_UNINSTALLER_MISMATCH".into());
                        }
                        std::fs::remove_file(previous_uninstaller).map_err(|e| e.to_string())?;
                    }
                    package::remove_child(
                        target.parent().ok_or("UPDATE_TARGET_INVALID")?,
                        &previous,
                        true,
                    )?;
                    receipt["status"] = json!("completed");
                    storage::write_json(&report, &receipt)?;
                }
            } else if receipt["status"] != "completed" && receipt["status"] != "failed" {
                return Err("UPDATE_RECEIPT_INVALID".into());
            }
        }
        for entry in std::fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if uuid::Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok() {
                package::remove_child(&self.root, &entry.path(), false)?;
            }
        }
        Ok(())
    }
    fn relaunch_arguments(&self, command: &mut std::process::Command) -> Result<(), String> {
        command
            .arg("-Profile")
            .arg(self.root.parent().ok_or("UPDATE_PROFILE_INVALID")?);
        match self.profile_mode {
            ProfileMode::System => {
                command.arg("-UseDefaultProfile");
            }
            ProfileMode::Isolated => {}
        }
        Ok(())
    }

    pub async fn launch(&self, target: &Path) -> Result<(), String> {
        let Staged {
            stage,
            manifest_hash: hash,
            manifest,
        } = self
            .session
            .lock()
            .await
            .applying()
            .cloned()
            .ok_or("UPDATE_NOT_READY")?;
        validate(&manifest)?;
        if package::verify(&stage)?.version != manifest.version
            || package::hash_file(&stage.join("build-manifest.json"))? != hash
        {
            return Err("UPDATE_STAGE_CHANGED".into());
        }
        if let Some(context) = onefile::context()? {
            return self.launch_onefile(&stage, &hash, &context, &manifest);
        }
        let helper = self.root.join("apply-update.ps1");
        std::fs::write(&helper, include_str!("../apply-update.ps1")).map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new("powershell.exe");
        command
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(helper)
            .args(["-ProcessId", &std::process::id().to_string(), "-Target"])
            .arg(target)
            .arg("-Staged")
            .arg(stage)
            .arg("-ManifestHash")
            .arg(hash);
        self.relaunch_arguments(&mut command)?;
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    fn launch_onefile(
        &self,
        stage: &Path,
        hash: &str,
        context: &onefile::Context,
        manifest: &Manifest,
    ) -> Result<(), String> {
        let folder = stage.parent().ok_or("UPDATE_STAGE_INVALID")?;
        let persisted: Manifest = serde_json::from_slice(
            &std::fs::read(folder.join("verified-update.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        validate(&persisted)?;
        if persisted.signature != manifest.signature {
            return Err("UPDATE_STAGE_CHANGED".into());
        }
        let replacement = folder.join(format!("replacement-{}.exe", uuid::Uuid::new_v4()));
        let file_hash = onefile::assemble(
            stage,
            &folder.join("package.zip"),
            &replacement,
            &manifest.asset.sha256,
        )?;
        let helper = self.root.join("apply-onefile-update.ps1");
        std::fs::write(&helper, include_str!("../apply-onefile-update.ps1"))
            .map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new("powershell.exe");
        command
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(helper)
            .arg("-ProcessId")
            .arg(std::process::id().to_string())
            .arg("-LauncherProcessId")
            .arg(context.launcher_pid.to_string())
            .arg("-Target")
            .arg(&context.executable)
            .arg("-Staged")
            .arg(replacement)
            .arg("-FileHash")
            .arg(file_hash)
            .arg("-PreviousHash")
            .arg(package::hash_file(&context.executable)?)
            .arg("-ManifestHash")
            .arg(hash);
        self.relaunch_arguments(&mut command)?;
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{channel_accepts_manifest, version, ProfileMode, Updater};

    #[test]
    fn legacy_update_hint_requires_an_unqualified_receipt_and_a_different_configured_root() {
        let profile =
            std::env::temp_dir().join(format!("nioh3-update-hint-{}", uuid::Uuid::new_v4()));
        let cache = profile.join("updates");
        std::fs::create_dir_all(&cache).unwrap();
        let report = cache.join("last-update-result.json");
        let moved = profile.join("other");
        let isolated = || super::legacy_profile_hint(&cache, ProfileMode::Isolated, || None);
        let write = |value: serde_json::Value| std::fs::write(&report, value.to_string()).unwrap();
        write(serde_json::json!({"status":"awaiting-startup"}));
        assert!(!isolated());
        std::fs::write(
            profile.join("settings.json"),
            serde_json::json!({"data_root":moved}).to_string(),
        )
        .unwrap();
        assert!(isolated());
        assert!(!super::legacy_profile_hint(
            &cache,
            ProfileMode::System,
            || panic!("system startup does not need a hint")
        ));
        write(serde_json::json!({"status":"awaiting-startup","profileMode":"isolated"}));
        assert!(!isolated());
        write(serde_json::json!({"status":"completed"}));
        assert!(!isolated());
        assert!(!moved.exists());
        std::fs::remove_dir_all(profile).unwrap();
    }

    #[test]
    fn older_pointer_only_informs_an_unqualified_restart_with_a_missing_primary() {
        use std::fs;
        let profile = std::env::temp_dir().join(format!("nioh3-pointer-{}", uuid::Uuid::new_v4()));
        let cache = profile.join("updates");
        let legacy = profile.join("old");
        let moved = profile.join("relocated");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&legacy).unwrap();
        let candidate = serde_json::json!({"data_root":moved}).to_string();
        fs::write(legacy.join("settings.json"), candidate).unwrap();
        let receipt = cache.join("last-update-result.json");
        let primary = profile.join("settings.json");
        let hint = |allowed: bool| {
            super::legacy_profile_hint(&cache, ProfileMode::Isolated, || {
                assert!(allowed, "must not consult older settings");
                Some(legacy.as_path())
            })
        };
        assert!(!hint(false));
        fs::write(
            &receipt,
            r#"{"status":"awaiting-startup","profileMode":"isolated"}"#,
        )
        .unwrap();
        assert!(!hint(false));
        fs::write(&receipt, r#"{"status":"awaiting-startup"}"#).unwrap();
        assert!(hint(true));
        assert!(!super::legacy_profile_hint(
            &cache,
            ProfileMode::Isolated,
            || None
        ));
        assert!(
            !Updater::new(cache.clone(), ProfileMode::Isolated, false, || panic!())
                .legacy_profile_hint
        );
        fs::write(&primary, b"{").unwrap();
        assert!(!hint(false));
        fs::write(
            &primary,
            serde_json::json!({"data_root":profile}).to_string(),
        )
        .unwrap();
        assert!(!hint(false));
        assert!(!moved.exists());
        fs::remove_dir_all(profile).unwrap();
    }

    #[test]
    fn relaunch_uses_launch_intent_even_when_the_two_paths_coincide() {
        let dir = std::path::PathBuf::from("same profile");
        for mode in [ProfileMode::Isolated, ProfileMode::System] {
            let updater = Updater::new(dir.join("updates"), mode, true, || None);
            let mut command = std::process::Command::new("powershell");
            updater.relaunch_arguments(&mut command).unwrap();
            let mut expected = vec!["-Profile", "same profile"];
            if mode == ProfileMode::System {
                expected.push("-UseDefaultProfile");
            }
            assert!(command.get_args().eq(expected));
        }
    }

    #[test]
    fn channel_eligibility_allows_beta_to_upgrade_to_stable() {
        assert!(channel_accepts_manifest("stable", "stable"));
        assert!(!channel_accepts_manifest("stable", "beta"));
        assert!(!channel_accepts_manifest("stable", "nightly"));

        assert!(channel_accepts_manifest("beta", "beta"));
        assert!(channel_accepts_manifest("beta", "stable"));
        assert!(!channel_accepts_manifest("beta", "nightly"));

        assert!(!channel_accepts_manifest("unknown", "stable"));
    }

    #[test]
    fn stable_version_orders_above_older_beta_and_stable() {
        assert!(version("0.8.19") > version("0.8.18-beta.5"));
        assert!(version("0.8.19") > version("0.8.18"));
        assert!(version("0.8.18") > version("0.8.18-beta.5"));
    }
}
