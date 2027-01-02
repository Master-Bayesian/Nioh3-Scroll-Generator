"""Assemble a Tauri portable directory without Electron, Node or Chromium.

It needs the staged Rust workers plus their `worker-backend.json`, stages the
helper DLLs and generation tables the workers resolve from `data_root.parent()`,
and records the worker build environment.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

# Both the command-line packager and imported tests resolve the same project module.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.verify_tauri_native_dependencies import verify_runtime_native_dependencies


def cargo_target_dir(root: Path, workspace: str) -> Path:
    """The directory holding one workspace's release binaries.

    Cargo shares an explicit `CARGO_TARGET_DIR` across every workspace, so the
    host and launcher EXEs must be resolved from there when it is set (a
    candidate build keeps its target tree off the checkout volume); otherwise
    each workspace keeps its own `target/` directory.
    """

    configured = os.environ.get('CARGO_TARGET_DIR', '').strip()
    if configured:
        return Path(configured) / 'release'
    return root / workspace / 'target' / 'release'

# The license inventory covers every crate the package ships. The worker crates
# are separate workspaces, so their graphs are listed explicitly.
LICENSED_CRATES = (
    'apps/tauri/src-tauri/Cargo.toml',
    'apps/launcher/Cargo.toml',
    'crates/nioh3-worker/Cargo.toml',
    'crates/nioh3-protected/Cargo.toml',
)


HOST_CRATE = LICENSED_CRATES[0]
LAUNCHER_CRATE = LICENSED_CRATES[1]

# Addresses the Nexus edition must not carry: updates, statistics, downloads, chat and tips.
# Tauri libraries name their own GitHub issue pages in error text, so a bare host is no evidence.
NEXUS_FORBIDDEN = (
    b'github.com/Master-Bayesian', b'api.github.com', b'masterbayesian.com', b'qm.qq.com', b'ko-fi.com', b'reshade.me', b'ntqq-open',
)
FULL_README = (
    'This directory is the verified internal runtime and signed updater payload.\n'
    'Players launch the outer Nioh3Studio-{version}-win-x64.exe directly; no installation or manual extraction is needed.\n'
    'The shared Microsoft Edge WebView2 Runtime is required.\n'
    'No Python, Node, Electron or Cheat Engine installation is required.\n'
    'Keep this internal runtime intact.\n'
)
NEXUS_README = (
    'Nexus Mods edition. Extract the whole folder, then run Nioh3Studio.exe.\n'
    'This edition never goes online: no automatic updates and no statistics.\n'
    'New versions are published on the Nexus Mods page.\n'
    'The shared Microsoft Edge WebView2 Runtime is required. Windows 11 already includes it.\n'
    'Keep every file in this folder; the program checks them when it starts.\n'
    'Source code (GPL-3.0): Master-Bayesian/Nioh3-Scroll-Generator on GitHub.\n'
)


def nexus_addresses(output: Path) -> list:
    """Every forbidden address left in a program file of the package."""

    return [
        f'{path.relative_to(output).as_posix()}: {text.decode()}'
        for path in sorted(output.rglob('*'))
        if path.suffix.lower() in ('.exe', '.dll')
        for text in NEXUS_FORBIDDEN
        if text in path.read_bytes()
    ]


def rust_dependency_packages(root: Path, manifests, offline_host: bool = False) -> dict:
    """Every third-party package the given manifests lock in for this target."""

    packages = {}
    for crate in manifests:
        metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--manifest-path', str(root / crate), '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc',
            *(['--no-default-features'] if offline_host and crate == HOST_CRATE else [])], text=True, encoding='utf-8'))
        used = {node['id'] for node in metadata['resolve']['nodes']}
        for package in metadata['packages']:
            if package['id'] in used and package['source'] is not None:
                packages[package['id']] = package
    return packages


def collect_rust_licenses(root: Path, output: Path, packages: dict) -> list:
    """Copy each dependency's own notices and describe them for the manifest."""

    dependencies = []
    for package in packages.values():
        if package['source'] is None:
            continue
        source = Path(package['manifest_path']).parent
        destination = output / 'licenses/rust' / f"{package['name']}-{package['version']}"
        notices = []
        for path in source.iterdir():
            if path.is_file() and path.name.lower().startswith(('license', 'copying', 'notice')):
                destination.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, destination / path.name)
                notices.append((destination / path.name).relative_to(output).as_posix())
        if not notices:
            supplement = root / 'third_party/rust-notices' / f"{package['name']}-{package['version']}"
            if not supplement.is_dir():
                raise ValueError('Rust license missing: ' + package['name'])
            shutil.copytree(supplement, destination)
            notices = [p.relative_to(output).as_posix() for p in destination.iterdir() if p.is_file()]
        dependencies.append({'name': package['name'], 'version': package['version'], 'license': package['license'], 'source': f"https://crates.io/api/v1/crates/{package['name']}/{package['version']}/download", 'notices': notices})
    return dependencies


def stage_rust_runtime(root: Path, output: Path) -> dict:
    """Stage the assets a Rust worker resolves from its application root.

    `Engine::load` derives `application_root = data_root.parent()`, so a data
    root of `<runtime>/worker/runtime/data` makes the worker look for helpers
    in `<runtime>/worker/runtime/bin`.
    """

    runtime = output / 'worker' / 'runtime'
    (runtime / 'bin').mkdir(parents=True, exist_ok=True)
    helpers = [
        'nioh3_seed_accelerator.dll',
        'nioh3_effect_preimage_accelerator.dll',
        'nioh3_seed_accelerator.build.json',
        'nioh3_effect_preimage_accelerator.build.json',
    ]
    staged = []
    for name in helpers:
        source = root / 'bin' / name
        if not source.is_file():
            raise FileNotFoundError('Rust worker runtime asset is missing: ' + str(source))
        shutil.copy2(source, runtime / 'bin' / name)
        staged.append('worker/runtime/bin/' + name)
    data_source = root / 'data'
    data_destination = runtime / 'data'
    shutil.copytree(data_source, data_destination)
    for path in sorted(data_destination.rglob('*')):
        if path.is_file():
            staged.append(path.relative_to(output).as_posix())
    return {
        'applicationRoot': 'worker/runtime',
        'dataRoot': 'worker/runtime/data',
        'contractDir': 'packages/contracts',
        'staged': staged,
    }


def worker_environment(workers: Path) -> dict:
    """The recorded Rust worker build environment."""

    manifest_path = workers / 'worker-backend.json'
    if not manifest_path.is_file():
        raise FileNotFoundError(
            'the package needs worker-backend.json; run '
            'tools/stage_rust_workers.py before packaging'
        )
    recorded = json.loads(manifest_path.read_text(encoding='utf-8'))
    if recorded.get('backend') != 'rust':
        raise ValueError('worker-backend.json does not describe a rust backend')
    return recorded


def assemble_layout(root: Path, output: Path, workers: Path, launcher: bool = True) -> dict:
    """Copy the runtime into the portable layout."""

    output.mkdir(parents=True)
    shutil.copy2(
        cargo_target_dir(root, 'apps/tauri/src-tauri') / 'nioh3-studio.exe',
        output / 'Nioh3Studio.exe',
    )
    if launcher:
        (output / 'launcher').mkdir()
        shutil.copy2(
            cargo_target_dir(root, 'apps/launcher') / 'Nioh3Launcher.exe',
            output / 'launcher/Nioh3Launcher.exe',
        )
    (output / 'worker').mkdir()
    for name in ('nioh3-search-worker.exe', 'nioh3-protected-worker.exe'):
        shutil.copy2(workers / name, output / 'worker' / name)
    (output / 'packages/contracts').mkdir(parents=True)
    for path in (root / 'packages/contracts').glob('*.schema.json'):
        shutil.copy2(path, output / 'packages/contracts' / path.name)
    shutil.copytree(workers / 'licenses', output / 'licenses')
    shutil.copy2(
        root / 'third_party/nioh_savefile_decrypt/LICENSE',
        output / 'licenses/Nioh-Savedata-Decryption-Tool-LICENSE',
    )
    # The packaged host launches the workers this file declares.
    shutil.copy2(workers / 'worker-backend.json', output / 'worker' / 'worker-backend.json')
    return stage_rust_runtime(root, output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('workers', type=Path)
    parser.add_argument('--root', type=Path, help='override the repository root (tests)')
    parser.add_argument('--edition', choices=('full', 'nexus'), default='full')
    args = parser.parse_args()
    nexus = args.edition == 'nexus'
    root = (args.root or Path(__file__).resolve().parents[1]).resolve()
    output = args.output.resolve()
    if output.exists():
        raise FileExistsError('Choose a new output directory')
    version = json.loads((root / 'package.json').read_text(encoding='utf-8'))['version']
    worker_manifest = worker_environment(args.workers)
    layout = assemble_layout(root, output, args.workers, launcher=not nexus)
    if nexus and (found := nexus_addresses(output)):
        raise ValueError('The Nexus edition still contains: ' + ', '.join(found))
    native = verify_runtime_native_dependencies(output)
    (output / 'native-dependencies.json').write_text(json.dumps(native, indent=2) + '\n', encoding='utf-8')
    javascript, pending = [], list(json.loads((root / 'package.json').read_text(encoding='utf-8'))['dependencies']) + ['@tauri-apps/api']
    visited = set()
    while pending:
        name = pending.pop()
        if name in visited:
            continue
        visited.add(name)
        source = root / 'node_modules' / name
        info = json.loads((source / 'package.json').read_text(encoding='utf-8'))
        destination = output / 'licenses/javascript' / (name.replace('/', '_') + '-' + info['version'])
        notices = []
        for path in source.iterdir():
            if path.is_file() and path.name.lower().startswith(('license', 'copying', 'notice')):
                destination.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, destination / path.name)
                notices.append((destination / path.name).relative_to(output).as_posix())
        if not notices:
            raise ValueError('JavaScript license missing: ' + name)
        javascript.append({'name': name, 'version': info['version'], 'license': info.get('license'), 'notices': notices})
        pending.extend(info.get('dependencies', {}))
    dependencies = collect_rust_licenses(
        root,
        output,
        rust_dependency_packages(
            root, [crate for crate in LICENSED_CRATES if not (nexus and crate == LAUNCHER_CRATE)], nexus
        ),
    )
    manifest = {
        'javascript': javascript,
        'rust': dependencies,
        'workerBuildEnvironment': worker_manifest,
        'workerRuntimeLayout': layout,
    }
    (output / 'dependency-manifest.json').write_text(
        json.dumps(manifest, indent=2) + '\n', encoding='utf-8'
    )
    (output / 'README.txt').write_text(
        f'Nioh 3 Studio {version}\n\n' + (NEXUS_README if nexus else FULL_README).format(version=version),
        encoding='utf-8',
    )
    files = []
    for path in sorted(output.rglob('*')):
        if path.is_file():
            files.append({'path': path.relative_to(output).as_posix(), 'size': path.stat().st_size, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()})
    git = lambda *args: subprocess.check_output(['git', *args], cwd=root, text=True, encoding='utf-8').strip()
    manifest = {'schema': 'nioh3-tauri-manifest/v1', 'version': version, 'git': {'commit': git('rev-parse', 'HEAD'), 'dirty': bool(git('status', '--porcelain'))}, 'files': files}
    (output / 'build-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n', encoding='utf-8')
    report = {'path': str(output), 'version': version, 'fileCount': len(files) + 1, 'installedBytes': sum(f['size'] for f in files), 'exeBytes': (output / 'Nioh3Studio.exe').stat().st_size}
    print(json.dumps(report))


if __name__ == '__main__':
    main()
