use nioh3_data::state_settings::{read_data_root, validate_data_root};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The path alone cannot tell whether to follow the relocation pointer on restart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProfileMode {
    System,
    Isolated,
}

pub(crate) struct StateRoots {
    pub(crate) mode: ProfileMode,
    /// Stable settings, game installation, telemetry and WebView profile.
    pub(crate) profile: PathBuf,
    /// Active broker/worker data, including backups and operation receipts.
    pub(crate) data: PathBuf,
}

impl StateRoots {
    pub(crate) fn migrate_legacy_broker_files(&self, previous: &Path) -> io::Result<()> {
        for (name, root) in [
            ("favorites.json", &self.data),
            ("v2-preferences.json", &self.profile),
        ] {
            let source = previous.join(name);
            let target = root.join(name);
            if !target.exists()
                && fs::metadata(&source)
                    .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 4_000_000)
            {
                let mut source = fs::File::open(source)?;
                let mut target = match fs::File::create_new(target) {
                    Ok(file) => file,
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                };
                io::copy(&mut source, &mut target)?;
            }
        }
        Ok(())
    }
}

/// Match normal startup without creating the destination or changing the
/// launch profile. A broken primary must not be masked by a legacy pointer.
pub(crate) fn configured_data_root<'a>(
    profile: &Path,
    legacy: impl FnOnce() -> Option<&'a Path>,
) -> io::Result<PathBuf> {
    read_data_root(profile).or_else(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            if let Some(older) = legacy() {
                return read_data_root(older);
            }
        }
        Err(error)
    })
}

pub(crate) fn resolve(
    default_profile: impl FnOnce() -> io::Result<PathBuf>,
    legacy_settings: Option<&Path>,
    profile: Option<PathBuf>,
    test_root: Option<PathBuf>,
) -> io::Result<StateRoots> {
    if let Some(profile) = profile.or(test_root) {
        validate_data_root(&profile)?;
        fs::create_dir_all(&profile)?;
        return Ok(StateRoots {
            mode: ProfileMode::Isolated,
            data: profile.clone(),
            profile,
        });
    }

    // A portable profile must not depend on Windows resolving the roaming folder.
    let default = default_profile()?;
    fs::create_dir_all(&default)?;
    let configured = configured_data_root(&default, || legacy_settings);
    let data = match configured.and_then(|path| {
        fs::create_dir_all(&path)?;
        Ok(path)
    }) {
        Ok(path) => path,
        Err(error) => {
            crate::storage::log(
                &default,
                "data-root-warning",
                &format!("Using default data directory: {error}"),
            );
            default.clone()
        }
    };
    Ok(StateRoots {
        mode: ProfileMode::System,
        profile: default,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nioh3_data::state_settings::SETTINGS_FILENAME;
    use serde_json::json;

    #[test]
    fn legacy_favorites_migrate_to_relocated_data_without_overwriting() {
        let fixture =
            std::env::temp_dir().join(format!("nioh3-legacy-broker-{}", uuid::Uuid::new_v4()));
        let profile = fixture.join("a");
        let relocated = fixture.join("b");
        let legacy = fixture.join("legacy");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join(SETTINGS_FILENAME),
            json!({"data_root": relocated}).to_string(),
        )
        .unwrap();
        fs::write(legacy.join("favorites.json"), "legacy favorites").unwrap();
        fs::write(legacy.join("v2-preferences.json"), "legacy preferences").unwrap();

        let roots = resolve(|| Ok(profile.clone()), Some(&legacy), None, None).unwrap();
        roots.migrate_legacy_broker_files(&legacy).unwrap();
        let favorites = relocated.join("favorites.json");
        assert_eq!(fs::read_to_string(&favorites).unwrap(), "legacy favorites");
        assert!(!profile.join("favorites.json").exists());
        assert!(!relocated.join("v2-preferences.json").exists());
        assert_eq!(
            fs::read_to_string(profile.join("v2-preferences.json")).unwrap(),
            "legacy preferences"
        );

        fs::write(&favorites, "existing favorites").unwrap();
        roots.migrate_legacy_broker_files(&legacy).unwrap();
        assert_eq!(
            fs::read_to_string(&favorites).unwrap(),
            "existing favorites"
        );
        fs::remove_dir_all(fixture).unwrap();
    }

    #[test]
    fn explicit_profiles_do_not_query_a_missing_system_folder() {
        let profile = std::env::temp_dir().join(format!("nioh3-explicit-{}", uuid::Uuid::new_v4()));
        let unavailable = || Err(io::Error::from(io::ErrorKind::NotFound));
        for (cli, test_root) in [(Some(profile.clone()), None), (None, Some(profile.clone()))] {
            let roots = resolve(unavailable, None, cli, test_root).unwrap();
            assert_eq!(roots.profile, profile);
            assert_eq!(roots.data, profile);
            assert!(profile.is_dir());
        }
        fs::remove_dir(&profile).unwrap();

        // Invalid overrides must never redirect writes to a different profile.
        assert!(resolve(
            || panic!("attempted fallback"),
            None,
            Some(PathBuf::from("relative")),
            Some(profile.clone()),
        )
        .is_err());
        assert!(!profile.exists());
        assert_eq!(
            resolve(unavailable, None, None, None).err().unwrap().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn explicit_profile_never_needs_the_os_default_and_preserves_its_mode() {
        let path = std::env::temp_dir().join(format!("nioh3-explicit-{}", uuid::Uuid::new_v4()));
        let unavailable = || Err(io::Error::new(io::ErrorKind::NotFound, "unknown path"));
        assert!(resolve(unavailable, None, None, None).is_err());
        let explicit = resolve(unavailable, None, Some(path.clone()), None).unwrap();
        assert_eq!(explicit.mode, ProfileMode::Isolated);
        assert_eq!(explicit.data, path);
        let moved = path.join("moved");
        fs::write(
            path.join(SETTINGS_FILENAME),
            json!({"data_root":moved}).to_string(),
        )
        .unwrap();
        let normal = resolve(|| Ok(path.clone()), None, None, None).unwrap();
        assert_eq!(normal.mode, ProfileMode::System);
        assert_eq!(normal.profile, explicit.profile);
        assert_eq!(normal.data, moved);
        let override_again = resolve(unavailable, None, None, Some(path.clone())).unwrap();
        assert_eq!(override_again.data, path);
        assert_eq!(override_again.mode, ProfileMode::Isolated);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn startup_resolves_relocation_and_isolates_profile_overrides() {
        let fixture =
            std::env::temp_dir().join(format!("nioh3-state-roots-{}", uuid::Uuid::new_v4()));
        let default = fixture.join("a");
        let first = fixture.join("b");
        let second = fixture.join("c");
        let cli = fixture.join("cli");
        let environment = fixture.join("env");
        let startup = || resolve(|| Ok(default.clone()), None, None, None).unwrap();
        let settings = default.join(SETTINGS_FILENAME);
        assert_eq!(startup().data, default);

        for target in [&first, &second] {
            fs::write(&settings, json!({"data_root": target}).to_string()).unwrap();
            let roots = startup();
            assert_eq!(roots.data, *target);
            assert_eq!(roots.profile, default);
            assert!(target.is_dir());
        }
        assert_eq!(
            resolve(
                || Ok(default.clone()),
                None,
                Some(cli.clone()),
                Some(environment.clone())
            )
            .unwrap()
            .data,
            cli
        );
        assert_eq!(
            resolve(
                || Ok(default.clone()),
                None,
                None,
                Some(environment.clone())
            )
            .unwrap()
            .data,
            environment
        );
        for invalid in [
            "invalid JSON".to_owned(),
            json!({"data_root": "relative"}).to_string(),
            json!({"data_root": ""}).to_string(),
            json!({"data_root": format!("{}\\bad\nroot", default.display())}).to_string(),
            json!({"data_root": settings}).to_string(),
        ] {
            fs::write(&settings, invalid).unwrap();
            assert_eq!(startup().data, default);
        }
        fs::remove_file(&settings).unwrap();
        let legacy = fixture.join("legacy");
        fs::create_dir(&legacy).unwrap();
        fs::write(
            legacy.join(SETTINGS_FILENAME),
            json!({"data_root": first}).to_string(),
        )
        .unwrap();
        assert_eq!(
            resolve(|| Ok(default), Some(&legacy), None, None)
                .unwrap()
                .data,
            first
        );
        fs::remove_dir_all(fixture).unwrap();
    }
}
