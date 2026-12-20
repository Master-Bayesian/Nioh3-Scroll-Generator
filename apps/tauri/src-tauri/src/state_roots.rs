use nioh3_data::state_settings::{read_data_root, validate_data_root};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) struct StateRoots {
    /// Stable settings, game installation, telemetry and WebView profile.
    pub(crate) profile: PathBuf,
    /// Active broker/worker data, including backups and operation receipts.
    pub(crate) data: PathBuf,
}

pub(crate) fn resolve(
    default: PathBuf,
    legacy_settings: Option<&Path>,
    profile: Option<PathBuf>,
    test_root: Option<PathBuf>,
) -> io::Result<StateRoots> {
    if let Some(profile) = profile.or(test_root) {
        validate_data_root(&profile)?;
        fs::create_dir_all(&profile)?;
        return Ok(StateRoots {
            data: profile.clone(),
            profile,
        });
    }

    fs::create_dir_all(&default)?;
    let configured = read_data_root(&default).or_else(|error| match legacy_settings {
        Some(legacy) if error.kind() == io::ErrorKind::NotFound => read_data_root(legacy),
        _ => Err(error),
    });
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
    fn startup_resolves_relocation_and_isolates_profile_overrides() {
        let fixture =
            std::env::temp_dir().join(format!("nioh3-state-roots-{}", uuid::Uuid::new_v4()));
        let default = fixture.join("a");
        let first = fixture.join("b");
        let second = fixture.join("c");
        let cli = fixture.join("cli");
        let environment = fixture.join("env");
        let startup = || resolve(default.clone(), None, None, None).unwrap();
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
                default.clone(),
                None,
                Some(cli.clone()),
                Some(environment.clone())
            )
            .unwrap()
            .data,
            cli
        );
        assert_eq!(
            resolve(default.clone(), None, None, Some(environment.clone()))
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
            resolve(default, Some(&legacy), None, None).unwrap().data,
            first
        );
        fs::remove_dir_all(fixture).unwrap();
    }
}
