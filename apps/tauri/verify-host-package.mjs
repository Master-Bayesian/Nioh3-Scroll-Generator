/**
 * Focused packaged-host resolution acceptance (F1/F2).
 *
 * Compare the host's privacy-safe resolution log with the staged manifest
 * and raw files. Check the exact packaged argv privately on the live, owned
 * child processes. Only verified role identities enter the evidence report.
 *
 * Usage:
 *   node apps/tauri/verify-host-package.mjs --package <portable root> \
 *     [--exe <nioh3-studio.exe>] [--out <json>] [--timeout <seconds>]
 */
import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir, mkdtemp, readFile, writeFile} from 'node:fs/promises';
import {basename, isAbsolute, join, relative, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
import {chromium} from 'playwright';
import {closeSession, digest, isolatedEnvironment, pause} from './onefile-acceptance.mjs';
import {validateStagedManifest} from './verify-worker-identity.mjs';

const ROLES = ['offline_search', 'save', 'runtime'];

/**
 * Fold a Windows path to a comparison form: every extended-length prefix is
 * dropped, separators are flattened and case is folded.
 *
 * The packaged host reports its resources through `resource_dir()`, which is
 * canonical (`\\?\...`), while this harness holds the same location in plain
 * form. Both name the same file, and a canonical path is never normalized by
 * the filesystem, so the two spellings only compare equal once the prefix is
 * folded away here.
 */
function compareForm(value) {
  return String(value)
    .replace(/\\\\\?\\UNC\\/gi, '\\\\')
    .replace(/\\\\\?\\/g, '')
    .replace(/[\\/]+/g, '/')
    .toLowerCase();
}

/** Compare package paths without caring which separator style each side used. */
function samePath(left, right) {
  return typeof left === 'string' && typeof right === 'string' && isAbsolute(left) && isAbsolute(right) &&
    compareForm(resolve(left)) === compareForm(resolve(right));
}

function parseArgs(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 1) {
    const key = argv[index];
    if (key === '--package') options.package = argv[++index];
    else if (key === '--exe') options.exe = argv[++index];
    else if (key === '--out') options.out = argv[++index];
    else if (key === '--timeout') options.timeout = Number(argv[++index]);
    else throw new Error(`unknown argument: ${key}`);
  }
  if (!options.package) throw new Error('--package is required');
  return options;
}

/** Only these three closed fields may come from the support log. */
export function parseRoles(log) {
  const records = {};
  for (const line of log.split(/\r?\n/)) {
    const match = /\[worker-backend\] role=(offline_search|save|runtime) sha256=([a-f0-9]{64}) backend=(rust-packaged|rust-development)$/.exec(line);
    if (!match) continue;
    const [, role, sha256, backend] = match;
    assert(!records[role], 'Duplicate worker resolution for ' + role);
    records[role] = {role, sha256, backend};
  }
  return records;
}

async function rawHash(path) {
  const bytes = await readFile(path);
  return {size: bytes.length, sha256: digest(bytes)};
}

// Ask Windows only about the selected process, its inner host (one-file
// launches) and that host's direct workers. Never persist CIM rows or argv.
function observeProcesses(pid, onefile, inspectModules) {
  assert(Number.isSafeInteger(pid) && pid > 0);
  const script = `
    $ErrorActionPreference = 'Stop'
    $root = Get-CimInstance Win32_Process -Filter "ProcessId=${pid}"
    $hostProcess = $root
    if ($${onefile ? 'true' : 'false'}) {
      $inner = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid} AND Name='Nioh3Studio.exe'")
      if ($inner.Count -ne 1) {throw 'Expected one launcher-owned Studio host'}
      $hostProcess = $inner[0]
    }
    $owner = $hostProcess.ProcessId
    $workers = @(foreach ($p in Get-CimInstance Win32_Process -Filter "ParentProcessId=$owner AND (Name='nioh3-search-worker.exe' OR Name='nioh3-protected-worker.exe')") {
      $modules = @()
      if ($${inspectModules ? 'true' : 'false'}) {
        $modules = @((Get-Process -Id $p.ProcessId).Modules | Where-Object ModuleName -Like 'nioh3_*.dll' | ForEach-Object FileName)
      }
      @{pid=$p.ProcessId;parentPid=$p.ParentProcessId;path=$p.ExecutablePath;commandLine=$p.CommandLine;modules=$modules}
    })
    @{selected=$root.ExecutablePath;hostPath=$hostProcess.ExecutablePath;hostPid=$owner;workers=$workers} | ConvertTo-Json -Compress -Depth 5`;
  return JSON.parse(execFileSync('pwsh.exe', ['-NoProfile', '-NonInteractive', '-Command', script],
    {windowsHide:true, encoding:'utf8', timeout:15000, stdio:['ignore','pipe','pipe']}));
}

// All arguments here are flags, dotted versions or Windows paths to
// non-root files/directories. None can contain embedded quotes.
function workerArgs(line) {
  assert(typeof line === 'string', 'Missing worker command line');
  const tokens = [];
  const part = /\s*(?:"([^"]+)"|([^\s"]+))(?=\s|$)/y;
  let offset = 0;
  while (offset < line.length) {
    const match = part.exec(line);
    assert(match, 'Unexpected worker command line quoting');
    tokens.push(match[1] ?? match[2]);
    offset = part.lastIndex;
  }
  return tokens;
}

function verifyArguments(role, args, root, profile, version) {
  const search = role === 'offline_search';
  const expected = [
    ...(search ? ['--packaged-worker'] : ['--role', role]),
    ...(role === 'runtime' ? [] : ['--game-file-version', version]),
    ...(search ? [] : ['--state-root', profile]),
    '--data-root', join(root, 'worker/runtime/data'),
    '--contract-dir', join(root, 'packages/contracts'),
    '--accelerator', join(root, 'worker/runtime/bin/nioh3_seed_accelerator.dll'),
  ];
  assert.equal(args.length, expected.length, role + ' argument count');
  const paths = new Set(['--data-root', '--contract-dir', '--state-root', '--accelerator']);
  for (const [index, value] of expected.entries()) {
    const path = paths.has(expected[index - 1]);
    assert(path ? samePath(args[index], value) : args[index] === value,
      role + ' launch mismatch at argument ' + index);
  }
}

export async function verifyOwnedLaunch({
  child, target, root, profile, diagnostics, version, onefile = false, inspectModules = false,
}) {
  assert.equal(child.exitCode, null, 'Selected launcher exited before observation');
  assert.match(version, /^\d+\.\d+\.\d+\.\d+$/);
  assert.equal(diagnostics.gameInstallation?.file_version, version);
  assert.equal(diagnostics.packageVerification?.ok, true);
  assert.equal(diagnostics.workers.length, ROLES.length);
  const tree = observeProcesses(child.pid, onefile, inspectModules);
  assert(samePath(tree.selected, target), 'Owned process is not the selected executable');
  const host = onefile ? join(root, 'Nioh3Studio.exe') : target;
  assert(samePath(tree.hostPath, host), 'Unexpected inner Studio executable');
  if (onefile) {
    const raw = await readFile(join(root, 'build-manifest.json'));
    assert.equal(digest(raw), diagnostics.packageVerification.manifestSha256);
    const members = JSON.parse(raw).files.filter(member => member.path === 'Nioh3Studio.exe');
    assert.equal(members.length, 1, 'Expected one inner Studio executable in the verified payload');
    const actual = await rawHash(host);
    assert.equal(actual.size, members[0].size);
    assert.equal(actual.sha256, members[0].sha256);
  }
  assert.equal(tree.workers.length, ROLES.length, 'Host must own exactly three workers');
  const manifest = JSON.parse(await readFile(join(root, 'worker/worker-backend.json'), 'utf8'));
  const roles = {};
  for (const worker of tree.workers) {
    assert.equal(worker.parentPid, tree.hostPid);
    const [image, ...args] = workerArgs(worker.commandLine);
    const role = args[0] === '--packaged-worker' ? 'offline_search' : args[1];
    assert(ROLES.includes(role) && !roles[role], 'Unexpected or duplicate worker role');
    const {entry, spec, dataRoot, contractDir} = validateStagedManifest(manifest, root, role);
    const expected = join(root, 'worker', spec.binary);
    assert(samePath(worker.path, expected) && samePath(image, expected), role + ' executable mismatch');
    assert(samePath(dataRoot, join(root, 'worker/runtime/data')), role + ' manifest data root');
    assert(samePath(contractDir, join(root, 'packages/contracts')), role + ' manifest contract root');
    verifyArguments(role, args, root, profile, version);
    const {sha256, size} = await rawHash(expected);
    const diagnostic = diagnostics.workers.find(item => item.role === role);
    assert.equal(diagnostic?.connection, 'ready', role + ' did not finish its handshake');
    assert.equal(diagnostic.backend, 'rust-packaged');
    assert.equal(sha256, entry.sha256, role + ' manifest hash mismatch');
    assert.equal(sha256, diagnostic.binarySha256, role + ' running worker hash mismatch');
    const modules = worker.modules.map(path => {
      const rel = relative(compareForm(root), compareForm(path));
      assert(rel && !rel.startsWith('..') && !isAbsolute(rel), 'Worker loaded an external product DLL');
      return basename(path).toLowerCase();
    });
    roles[role] = {role, pid:worker.pid, backend:diagnostic.backend, sha256, size,
      gameFileVersion:role === 'runtime' ? null : version, launchVerified:true,
      ...(inspectModules ? {modules} : {})};
  }
  assert.equal(child.exitCode, null, 'Owned launcher exited during observation');
  return {ownedLauncherPid:child.pid, hostPid:tree.hostPid, selectedTargetVerified:true,
    innerHostVerified:true, roles};
}

// Workers are created lazily. In these fixtures LOCALAPPDATA and the
// profile are both isolated. Read only the empty discovery root and status.
export async function readyWorkerGraph(page, deadline) {
  const version = await page.evaluate(async () => {
    const hello = await window.nioh.handshake();
    return hello.context.game_file_version;
  });
  const settleDeadline = Math.min(deadline, Date.now() + 6000);
  let settled = false;
  while (Date.now() < settleDeadline) {
    const diagnostics = await page.evaluate(() => window.support.diagnostics());
    assert(!diagnostics.workers.some(worker => worker.connection === 'unavailable'), 'Worker startup failed');
    if (diagnostics.workers.length === ROLES.length &&
        diagnostics.workers.every(worker => worker.connection === 'ready' && worker.pendingRequests === 0)) {
      settled = true;
      break;
    }
    await pause(150);
  }
  if (!settled) {
    await page.evaluate(async () => {
      const waitJob = async (role, response) => {
        let value = response;
        for (let i = 0; value?.job_id && ['running', 'cancel_requested'].includes(value.state) && i < 100; i++) {
          await new Promise(resolve => setTimeout(resolve, 100));
          value = await window.operations.snapshot(role, value.job_id);
        }
        return value;
      };
      const {workers} = await window.support.diagnostics();
      if (!workers.some(worker => worker.role === 'save'))
        await waitJob('save', await window.operations.execute({method:'save.discover', params:{}}));
      if (!workers.some(worker => worker.role === 'runtime'))
        await waitJob('runtime', await window.operations.execute({method:'runtime.status', params:{}}));
    });
  }
  do {
    const diagnostics = await page.evaluate(() => window.support.diagnostics());
    assert(!diagnostics.workers.some(worker => worker.connection === 'unavailable'), 'Worker startup failed');
    if (diagnostics.workers.length === ROLES.length &&
        diagnostics.workers.every(worker => worker.connection === 'ready' && worker.pendingRequests === 0)) {
      let saveBusy = true;
      while (saveBusy && Date.now() < deadline) {
        const current = await page.evaluate(() => window.operations.current('save'));
        saveBusy = Boolean(current?.busy);
        if (saveBusy) await pause(100);
      }
      await pause(200);
      const finalDiagnostics = await page.evaluate(() => window.support.diagnostics());
      assert.equal(finalDiagnostics.gameInstallation?.file_version, version, 'Installed and negotiated versions differ');
      return finalDiagnostics;
    }
    await pause(150);
  } while (Date.now() < deadline);
  throw new Error('Worker handshakes timed out');
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const staged = resolve(options.package);
  const executable = resolve(
    options.exe || 'apps/tauri/src-tauri/target/debug/nioh3-studio.exe',
  );
  const timeoutMs = (options.timeout || 60) * 1000;
  if (!existsSync(executable)) throw new Error(`the host executable is missing: ${executable}`);
  const manifestPath = join(staged, 'worker', 'worker-backend.json');
  if (!existsSync(manifestPath)) {
    throw new Error(`the staged package carries no worker-backend.json: ${manifestPath}`);
  }
  const manifest = JSON.parse(await readFile(manifestPath, 'utf8'));
  if (manifest.backend !== 'rust') throw new Error('the staged package must declare the Rust backend');

  const buildRoot = process.env.NIOH3_BUILD_ROOT ||
    (existsSync('D:/Nioh3_v080_deliverables') ? 'D:/Nioh3_v080_deliverables' : tmpdir());
  const temp = join(buildRoot, 'tmp');
  await mkdir(temp, {recursive:true});
  const scratch = await mkdtemp(join(temp, 'nioh3-host-package-'));
  const {env, profile, port} = await isolatedEnvironment(scratch);
  await mkdir(profile, {recursive: true});
  await mkdir(env.LOCALAPPDATA, {recursive: true});
  const child = spawn(executable, ['--user-data-dir', profile], {
    windowsHide: true,
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {...env, NIOH3_TAURI_PACKAGE_ROOT: staged, NIOH3_PYTHON: ''},
  });
  let stderrBytes = 0;
  child.stderr.on('data', chunk => { stderrBytes += chunk.length; });
  const deadline = Date.now() + timeoutMs;
  let browser, session, evidence;
  try {
    const endpoint = 'http://127.0.0.1:' + port;
    while (Date.now() < deadline) {
      assert.equal(child.exitCode, null, 'Host exited during startup');
      try {
        if ((await fetch(endpoint + '/json/version', {signal:AbortSignal.timeout(1000)})).ok) break;
      } catch {}
      await pause(150);
    }
    assert(Date.now() < deadline, 'Host startup timed out');
    browser = await chromium.connectOverCDP(endpoint, {timeout:Math.max(1, deadline - Date.now())});
    const context = browser.contexts()[0];
    const page = context.pages()[0] ?? await context.waitForEvent('page', {timeout:Math.max(1, deadline - Date.now())});
    session = {browser, page};
    await page.locator('.shell').waitFor({timeout:Math.max(1, deadline - Date.now())});
    const diagnostics = await readyWorkerGraph(page, deadline);
    const observed = await verifyOwnedLaunch({
      child, target:executable, root:staged, profile, diagnostics,
      version:process.env.NIOH3_PARITY_GAME_FILE_VERSION || diagnostics.gameInstallation?.file_version,
    });
    const log = await readFile(join(profile, 'logs/desktop.log'), 'utf8');
    const records = parseRoles(log);
    const roleBinaries = {};
    const gameFileVersions = {};
    for (const role of ROLES) {
      const launch = observed.roles[role];
      assert.equal(records[role]?.backend, 'rust-packaged', role + ' resolution missing or not packaged');
      // verifyOwnedLaunch already bound the observed executable to both
      // the manifest digest and the raw staged bytes.
      assert.equal(records[role].sha256, launch.sha256, role + ' logged hash mismatch');
      roleBinaries[role] = {size:launch.size, sha256:launch.sha256};
      gameFileVersions[role] = launch.gameFileVersion;
    }
    evidence = {
      ...observed, backend:'rust-packaged', stderrBytes, gameFileVersions,
      developmentBuild:!samePath(executable, join(staged, 'Nioh3Studio.exe')),
      releaseCandidate:false,
      artifact:{
        innerExe:await rawHash(executable),
        buildManifest:await rawHash(join(staged, 'build-manifest.json')),
        workerManifest:await rawHash(manifestPath),
        roleBinaries,
      },
    };
  } finally {
    if (session) await closeSession(session, child, 30000);
    else {
      await browser?.close().catch(() => {});
      if (child.exitCode === null) child.kill();
    }
  }
  if (options.out) {
    const out = resolve(options.out);
    await mkdir(resolve(out, '..'), {recursive: true});
    await writeFile(out, `${JSON.stringify(evidence, null, 2)}\n`, 'utf8');
  }
  console.log(JSON.stringify(evidence));
  console.log('TAURI_HOST_PACKAGE_RESOLUTION_OK');
}

if (process.argv[1] && samePath(resolve(process.argv[1]), fileURLToPath(import.meta.url))) {
  main().catch((error) => {
    console.error(`TAURI_HOST_PACKAGE_RESOLUTION_FAILED: ${error.message}`);
    process.exitCode = 1;
  });
}
