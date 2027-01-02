/**
 * Packaged acceptance for the Nexus Mods edition: no online control is shown, the host
 * refuses every online request, and the whole process tree opens no outside connection.
 *
 * Usage: node apps/tauri/verify-nexus-edition.mjs --package <folder> --out <dir>
 *   [--seconds 40] [--expect-online]
 * `--expect-online` is the control: it runs the full edition and must see a connection.
 */
import {chromium} from 'playwright';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir, mkdtemp, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import assert from 'node:assert/strict';
import {closeSession, isolatedEnvironment, pause} from './onefile-acceptance.mjs';

const option = name => { const i = process.argv.indexOf(name); return i < 0 ? undefined : process.argv[i + 1]; };
const root = resolve(option('--package'));
const out = resolve(option('--out'));
const seconds = Number(option('--seconds') ?? 40);
const expectOnline = process.argv.includes('--expect-online');
await mkdir(out, {recursive: true});
const {env, profile, port} = await isolatedEnvironment(await mkdtemp(join(out, 'run-')));
await mkdir(profile, {recursive: true});

/** One row per outside TCP connection owned by the program or any of its children. */
function watchConnections(pid) {
  const script = `
    $until = (Get-Date).AddSeconds(${seconds}); $seen = @{}; $samples = 0; $next = Get-Date
    $tree = @{${pid} = 'Nioh3Studio.exe'}
    while ((Get-Date) -lt $until) {
      if ((Get-Date) -ge $next) {
        $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name
        do { $before = $tree.Count; foreach ($p in $all) { if ($tree.ContainsKey([int]$p.ParentProcessId)) { $tree[[int]$p.ProcessId] = $p.Name } } } while ($tree.Count -ne $before)
        $next = (Get-Date).AddSeconds(2)
      }
      foreach ($line in @(netstat.exe -ano -p TCP) + @(netstat.exe -ano -p TCPv6)) {
        $f = -split $line
        if ($f.Count -ne 5 -or $f[0] -ne 'TCP' -or -not $tree.ContainsKey([int]$f[4])) { continue }
        if ($f[2] -match '^(127\\.|\\[::1\\]|0\\.0\\.0\\.0|\\[::\\])') { continue }
        $seen["$($tree[[int]$f[4]]) $($f[2])"] = $true
      }
      $samples++; Start-Sleep -Milliseconds 20
    }
    @{samples=$samples; processes=$tree.Count; connections=@($seen.Keys)} | ConvertTo-Json -Compress`;
  return new Promise((done, fail) => {
    const child = spawn('pwsh.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {windowsHide: true, stdio: ['ignore', 'pipe', 'inherit']});
    let text = '';
    child.stdout.on('data', part => { text += part; });
    child.on('error', fail).on('exit', code => code === 0 ? done(JSON.parse(text)) : fail(new Error('Connection watcher exited ' + code)));
  });
}

const child = spawn(join(root, 'Nioh3Studio.exe'), ['--user-data-dir', profile], {
  windowsHide: true, stdio: 'ignore', env,
});
const watching = watchConnections(child.pid);
let browser, page;
try {
  for (let i = 0; i < 120 && !browser; i++) {
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => undefined);
    if (!browser) await pause(250);
  }
  assert(browser, 'The packaged window did not open');
  page = browser.contexts()[0].pages()[0] ?? await browser.contexts()[0].waitForEvent('page');
  await page.locator('.app-version').waitFor({timeout: 60000});
  const report = {schema: 'nioh3-nexus-edition/v1', expectOnline, shown: {}, refused: {}, screenshots: []};
  if (expectOnline) {
    // The watcher needs a moment to learn the process tree before the request starts.
    await pause(5000);
    report.check = await page.evaluate(() => window.review.update({action: 'check', channel: 'stable'}).then(value => value.phase, error => String(error)));
  } else {
    const shot = async name => { const file = join(out, name + '.png'); await page.screenshot({path: file}); report.screenshots.push(file); };
    assert.match(await page.locator('.app-version').innerText(), /Nexus Mods/);
    await shot('home');
    const online = /加入QQ群|^GitHub$|检查更新|护眼模式|匿名使用统计|请作者喝|喝杯茶/;
    const controls = async () => (await page.locator('button:visible, a:visible, label:visible').allInnerTexts()).map(text => text.trim());
    report.shown.home = (await controls()).filter(text => online.test(text));
    await page.getByRole('button', {name: '设置', exact: true}).first().click();
    await page.locator('[data-action="open-about"]').waitFor();
    report.shown.settings = (await controls()).filter(text => online.test(text));
    await shot('settings');
    report.settingsWidth = (await page.locator('.settings-menu').boundingBox()).width;
    await page.locator('[data-action="open-about"]').click();
    await page.getByText('这个版本不联网').waitFor();
    await page.getByText('源码与完整版').scrollIntoViewIfNeeded();
    report.shown.about = (await controls()).filter(text => online.test(text));
    await shot('about');
    for (const channel of ['review:link', 'review:update', 'review:visual-addon', 'telemetry:status', 'telemetry:ping']) {
      report.refused[channel] = await page.evaluate(name => window.__TAURI_INTERNALS__.invoke('desktop_request', {channel: name, value: 'github'})
        .then(() => 'ACCEPTED', error => String(error)), channel);
    }
    // A page request to an outside name has to fail inside WebView2 as well.
    report.refused.fetch = await page.evaluate(() => fetch('https://example.com/', {mode: 'no-cors'}).then(() => 'ACCEPTED', error => String(error)));
  }
  report.network = await watching;
  const log = (await Promise.all(['logs/desktop.log'].map(name => join(profile, name)).filter(existsSync).map(file => readFile(file, 'utf8')))).join('');
  report.logged = /\[edition\] nexus/.test(log);
  report.pass = expectOnline
    ? report.network.connections.length > 0
    : report.settingsWidth < 400 && report.network.connections.length === 0 && report.logged && Object.values(report.shown).every(list => list.length === 0) &&
      Object.values(report.refused).every(text => text !== 'ACCEPTED');
  await writeFile(join(out, 'nexus-edition.json'), JSON.stringify(report, null, 2) + '\n');
  console.log(JSON.stringify(report, null, 2));
  assert(report.pass, 'Nexus edition acceptance failed');
} finally {
  if (page) await closeSession({browser, page}, child).catch(error => console.error(String(error)));
  if (child.exitCode === null) child.kill();
}
