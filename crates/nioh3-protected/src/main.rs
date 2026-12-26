//! Development-only protected save/runtime worker.
//!
//! Speaks the shipped `protected-request`/`protected-response` frame protocol.
//! The binary refuses to start without an explicit `--dev-protected-only`
//! acknowledgement, which only the development launch path in
//! `apps/tauri/src-tauri/src/worker.rs` passes when `NIOH3_RUST_PROTECTED_WORKER`
//! names this binary. The packaged host keeps the shipped worker and never
//! passes the flag, so this binary cannot become the production worker by
//! accident.

use std::env;
use std::io::{self, BufReader, BufWriter};
use std::path::PathBuf;
use std::process::ExitCode;

use nioh3_protected::{
    serve, Contract, Role, RoleApplication, RuntimeApplication, SaveApplication,
};
use nioh3_worker::engine::ContextSelection;
use nioh3_worker::engine::Engine;
use nioh3_worker::engine::StartupPhase;
use nioh3_worker::GameFileVersion;

const USAGE: &str = "\
usage: nioh3-protected-worker --role <save|runtime> \
--state-root <DIR> --data-root <DIR> --contract-dir <DIR> [--accelerator <DLL>] [--pc30001-executable <Nioh3.exe>]

Serves the protected save or runtime surface of the Nioh 3 backend over the
shipped framed-JSON protocol. This binary is not selectable as the production
worker by an environment variable; the development selection (the broker sees
NIOH3_RUST_PROTECTED_WORKER set) additionally requires the explicit
--dev-protected-only acknowledgement. --state-root may also be supplied as
NIOH3_STATE_ROOT, which is the shipped broker's own variable.

Identity: save production requires --game-file-version <A.B.C.D>, the exact
installed game executable version, resolved through the same loader the
read-only worker uses. --legacy-test-context is an explicit, visibly
non-production opt-in. Runtime can start without generation resources; its generation context is loaded on demand from the running game, never guessed.";

#[derive(Debug)]
struct Options {
    role: Role,
    development: bool,
    state_root: PathBuf,
    data_root: PathBuf,
    contract_dir: PathBuf,
    accelerator: Option<PathBuf>,
    pc30001_executable: Option<PathBuf>,
    selection: Option<ContextSelection>,
}

fn bind_save_settings(application: SaveApplication) -> SaveApplication {
    match env::var_os("NIOH3_SETTINGS_ROOT").map(PathBuf::from) {
        Some(root) if root.is_absolute() => application.with_settings_root(root),
        _ => application,
    }
}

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

fn main() -> ExitCode {
    #[cfg(windows)]
    suppress_critical_error_dialogs();
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_options(&args, development_selected()) {
        Ok(Some(options)) => run(&options),
        Ok(None) => ExitCode::SUCCESS,
        Err(message) => {
            StartupPhase::Arguments.report();
            eprintln!("{message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Whether this launch was selected through the development environment.
///
/// The broker only honours `NIOH3_RUST_PROTECTED_WORKER` in a development
/// launch, so seeing it here means an operator explicitly asked for this binary
/// and must also acknowledge the development acknowledgement flag. A packaged
/// broker invokes the shipped `worker/nioh3-protected-worker.exe` directly with
/// just `--role`, and that shape is accepted without the flag.
fn development_selected() -> bool {
    env::var("NIOH3_RUST_PROTECTED_WORKER")
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
}

/// `Ok(None)` means the caller asked for help.
fn parse_options(args: &[String], development_selected: bool) -> Result<Option<Options>, String> {
    let mut pc30001_executable = None;
    let mut dev_only = false;
    let mut role = None;
    let mut state_root = None;
    let mut data_root = None;
    let mut contract_dir = None;
    let mut accelerator = None;
    let mut game_file_version: Option<String> = None;
    let mut legacy_test_context = false;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dev-protected-only" => dev_only = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "--role" => {
                index += 1;
                role = Some(match args.get(index).map(String::as_str) {
                    Some("save") => Role::Save,
                    Some("runtime") => Role::Runtime,
                    _ => return Err("--role must be save or runtime".into()),
                });
            }
            "--state-root" => {
                index += 1;
                state_root = Some(PathBuf::from(
                    args.get(index).ok_or("--state-root needs a value")?,
                ));
            }
            "--data-root" => {
                index += 1;
                data_root = Some(PathBuf::from(
                    args.get(index).ok_or("--data-root needs a value")?,
                ));
            }
            "--contract-dir" => {
                index += 1;
                contract_dir = Some(PathBuf::from(
                    args.get(index).ok_or("--contract-dir needs a value")?,
                ));
            }
            "--pc30001-executable" => {
                index += 1;
                pc30001_executable = Some(PathBuf::from(
                    args.get(index)
                        .ok_or("--pc30001-executable needs a value")?,
                ));
            }
            "--accelerator" => {
                index += 1;
                accelerator = Some(PathBuf::from(
                    args.get(index).ok_or("--accelerator needs a value")?,
                ));
            }
            "--game-file-version" => {
                index += 1;
                game_file_version = Some(
                    args.get(index)
                        .ok_or("--game-file-version needs a value")?
                        .clone(),
                );
            }
            "--legacy-test-context" => legacy_test_context = true,
            _ => return Err("unknown launch argument".into()),
        }
        index += 1;
    }

    if development_selected && !dev_only {
        return Err(
            "refusing to start: this development worker was selected through \
             NIOH3_RUST_PROTECTED_WORKER and requires the explicit \
             --dev-protected-only acknowledgement"
                .to_string(),
        );
    }
    let state_root = state_root.or_else(|| {
        env::var_os("NIOH3_STATE_ROOT")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    });
    let role = role.ok_or("--role is required")?;
    Ok(Some(Options {
        pc30001_executable,
        role,
        development: dev_only,
        state_root: state_root.ok_or("--state-root (or NIOH3_STATE_ROOT) is required")?,
        data_root: data_root.ok_or("--data-root is required")?,
        contract_dir: contract_dir.ok_or("--contract-dir is required")?,
        accelerator: accelerator.or_else(|| {
            env::var_os("NIOH3_SEED_ACCELERATOR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        }),
        selection: match (game_file_version, legacy_test_context) {
            (Some(_), true) => {
                return Err("refusing to start: pass either --game-file-version or \
                     --legacy-test-context, not both"
                    .to_string())
            }
            (Some(raw), false) => {
                Some(ContextSelection::Production(parse_game_file_version(&raw)?))
            }
            (None, true) => Some(ContextSelection::LegacyTest),
            (None, false) if role == Role::Runtime => None,
            (None, false) => {
                return Err("refusing to start: a production launch requires \
                     --game-file-version <A.B.C.D>, the exact installed game \
                     executable version; --legacy-test-context is the explicit \
                     non-production test opt-in"
                    .to_string())
            }
        },
    }))
}

/// Parse one exact four-part game file version, refusing any other spelling.
fn parse_game_file_version(raw: &str) -> Result<GameFileVersion, String> {
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() != 4 {
        return Err("--game-file-version must be a four-part version such as 2.0.2.0".into());
    }
    let mut numbers = [0u16; 4];
    for (index, part) in parts.iter().enumerate() {
        numbers[index] = part.parse::<u16>().map_err(|_| {
            format!(
                "--game-file-version component {} must be a 16-bit number",
                index + 1
            )
        })?;
    }
    Ok(GameFileVersion(
        numbers[0], numbers[1], numbers[2], numbers[3],
    ))
}

fn run(options: &Options) -> ExitCode {
    if let Some(exe) = &options.pc30001_executable {
        env::set_var("NIOH3_PC30001_EXECUTABLE", exe);
    }
    let mut contract = match Contract::load(&options.contract_dir) {
        Ok(contract) => contract,
        Err(_) => {
            StartupPhase::Protocol.report();
            eprintln!("protected worker startup failed: CONTRACT_MISMATCH");
            return ExitCode::from(1);
        }
    };
    let pc3_selection = match options.selection {
        Some(ContextSelection::Production(GameFileVersion(a, b, c, d)))
            if nioh3_data::is_pc3_supported_version((a, b, c, d)) =>
        {
            Some(GameFileVersion(a, b, c, d))
        }
        _ => None,
    };
    if (pc3_selection.is_some()
        || (options.role == Role::Runtime
            && options.selection.is_none()
            && env::var_os("NIOH3_PC30001_EXECUTABLE").is_some()))
        && contract.enable_pc30001().is_err()
    {
        StartupPhase::Protocol.report();
        eprintln!("PC 3.00.01 contract: CONTRACT_MISMATCH");
        return ExitCode::FAILURE;
    }
    let application: Box<dyn RoleApplication> = match (options.role, pc3_selection) {
        (Role::Runtime, _) => match RuntimeApplication::deferred(
            options.state_root.clone(),
            &options.data_root,
            &options.contract_dir,
            options.accelerator.clone(),
            options.selection,
        ) {
            Ok(application) => Box::new(application),
            Err(error) => {
                StartupPhase::resource(&error.to_string()).report();
                eprintln!("runtime startup failed: {}", error.inline_code());
                return ExitCode::from(1);
            }
        },
        (Role::Save, Some(version)) => {
            let Some(source) = env::var_os("NIOH3_PC30001_EXECUTABLE") else {
                StartupPhase::ResourceContext.report();
                eprintln!("PC30001_SOURCE_MISSING");
                return ExitCode::from(1);
            };
            match SaveApplication::from_pc30001_with_contract(
                options.state_root.clone(),
                &options.data_root,
                PathBuf::from(source),
                version,
                &options.contract_dir,
                options.accelerator.clone(),
            ) {
                Ok(application) => Box::new(bind_save_settings(application)),
                Err(error) => {
                    StartupPhase::resource(&error.to_string()).report();
                    eprintln!("PC 3.00.01 startup failed: {}", error.inline_code());
                    return ExitCode::from(1);
                }
            }
        }
        (Role::Save, None) => {
            let Some(selection) = options.selection else {
                StartupPhase::ResourceContext.report();
                eprintln!("Save generation context is required");
                return ExitCode::from(1);
            };
            let engine = match Engine::load_for_startup(
                &options.data_root,
                &options.contract_dir,
                options.accelerator.clone(),
                selection,
            ) {
                Ok(engine) => engine,
                Err((phase, error)) => {
                    phase.report();
                    eprintln!("save startup failed: {}", error.code);
                    return ExitCode::from(1);
                }
            };
            match SaveApplication::new(
                options.state_root.clone(),
                &options.data_root,
                engine.context().clone(),
            ) {
                Ok(application) if options.development => {
                    Box::new(bind_save_settings(application).with_development_faults())
                }
                Ok(application) => Box::new(bind_save_settings(application)),
                Err(error) => {
                    StartupPhase::resource(&error.to_string()).report();
                    eprintln!("save startup failed: {}", error.inline_code());
                    return ExitCode::from(1);
                }
            }
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut source = BufReader::new(stdin.lock());
    let mut sink = BufWriter::new(stdout.lock());
    match serve(application, &contract, &mut source, &mut sink) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("protected frame fault: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn development_acknowledgement_is_mandatory() {
        let error = parse_options(
            &args(&[
                "--role",
                "save",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
            ]),
            true,
        )
        .expect_err("must refuse without the acknowledgement");
        assert!(error.contains("--dev-protected-only"));
    }

    #[test]
    fn required_paths_and_role_are_validated() {
        assert!(parse_options(&args(&["--dev-protected-only"]), false).is_err());
        let options = parse_options(
            &args(&[
                "--dev-protected-only",
                "--role",
                "runtime",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
                "--game-file-version",
                "2.0.2.0",
            ]),
            true,
        )
        .expect("valid options")
        .expect("not help");
        assert_eq!(options.role, Role::Runtime);
        assert_eq!(options.state_root, PathBuf::from("s"));
        assert_eq!(options.accelerator, None);
        assert_eq!(
            options.selection,
            Some(ContextSelection::Production(GameFileVersion(2, 0, 2, 0)))
        );
    }

    #[test]
    fn the_packaged_invocation_shape_is_accepted_without_the_dev_flag() {
        // The packaged broker invokes the shipped worker with its role, roots
        // and the exact installed game version the identity binds to.
        let options = parse_options(
            &args(&[
                "--role",
                "save",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
                "--game-file-version",
                "2.0.2.0",
            ]),
            false,
        )
        .expect("packaged shape is accepted")
        .expect("not help");
        assert_eq!(options.role, Role::Save);
    }

    #[test]
    fn save_requires_identity_while_runtime_can_start_unbound() {
        let missing = parse_options(
            &args(&[
                "--role",
                "save",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
            ]),
            false,
        )
        .expect_err("no default identity is allowed");
        assert!(missing.contains("requires --game-file-version"));
        let runtime = parse_options(
            &args(&[
                "--role",
                "runtime",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
            ]),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(runtime.selection, None);
        let both = parse_options(
            &args(&[
                "--role",
                "runtime",
                "--state-root",
                "s",
                "--data-root",
                "d",
                "--contract-dir",
                "c",
                "--game-file-version",
                "2.0.2.0",
                "--legacy-test-context",
            ]),
            false,
        )
        .expect_err("both identity selections must be refused");
        assert!(both.contains("not both"));
        for raw in ["2.0.2", "2.0.2.x", "2.0.2.0.1"] {
            assert!(
                parse_game_file_version(raw).is_err(),
                "{raw} is not a four-part version"
            );
        }
    }

    #[test]
    fn unknown_arguments_are_rejected() {
        assert!(parse_options(&args(&["--dev-protected-only", "--wat"]), false).is_err());
    }
}
