import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';

const output = resolve(
  process.env.NIOH3_UI_OUTPUT ||
    join(process.env.NIOH3_BUILD_ROOT || 'D:/Nioh3_v080_deliverables', 'deliverables/v0827-visual-addon-ui'),
);
await mkdir(output, { recursive: true });

const bundle = await build({
  entryPoints: [resolve('apps/workshop/main.tsx')],
  outdir: output,
  write: false,
  bundle: true,
  minify: true,
  format: 'esm',
  platform: 'browser',
  jsx: 'transform',
  jsxFactory: 'localizedElement',
  tsconfigRaw: { compilerOptions: { jsx: 'react', jsxFactory: 'localizedElement' } },
  inject: ['apps/workshop/presentation-jsx.ts'],
  loader: { '.woff2': 'dataurl' },
  define: { 'process.env.NODE_ENV': '"production"' },
});
const js = bundle.outputFiles.find((file) => file.path.endsWith('.js')).text;
const css = bundle.outputFiles.find((file) => file.path.endsWith('.css')).text;
const html =
  '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">' +
  `<style>${css}</style></head><body><div id="root"></div>` +
  '<script type="module" src="/workshop.js"></script></body></html>';

const server = createServer((request, response) => {
  if (request.url === '/workshop.js') {
    response.writeHead(200, { 'Content-Type': 'text/javascript; charset=utf-8' }).end(js);
  } else {
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html);
  }
});
await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
const origin = `http://127.0.0.1:${server.address().port}`;

const PRESET_ONE = JSON.parse(await readFile('packages/renodx-nioh3-sdr/preset-1.json', 'utf8'));
assert.equal(PRESET_ONE.groups.length, 6);
assert.equal(PRESET_ONE.values.length, 21);

const MANIFESTS = {
  reshade: {
    version: '6.9.1',
    file_version: '6.9.1.2251',
    dll_sha256: 'd'.repeat(64),
    license: 'BSD-3-Clause',
  },
  renodx: {
    tag: 'renodx-1.3.0',
    sha256: 'e'.repeat(64),
    license: 'MIT / GPL-3.0',
  },
};

function mockDesktop({ locale, theme, presetOne, manifests }) {
  localStorage.setItem('nioh3-ui-locale', locale);
  if (theme) {
    localStorage.setItem('nioh3-ui-theme', theme);
  }
  const digest = 'a'.repeat(64);
  const state = (window.__visualFixture = {
    calls: [],
    violations: [],
    revision: 1,
    commits: [],
    defer: null,
    polling: false,
    feedbackExports: 0,
    cancelPicker: false,
    pendingSettings: false,
    pendingInspection: false,
    failInspections: 0,
    links: [],
    failNext: null,
    nextSaveSync: 'acknowledged',
    inspection: {
      game_dir: 'D:/SteamLibrary/steamapps/common/Nioh3',
      inspection_token: 'inspection-1',
      loader_conflict: null,
      addon_path: null,
      managed_missing: [],
      managed_modified: [],
      settings_pending: false,
      settings_status: 'missing',
      settings_reset_supported: true,
      game_running: false,
      dxgi: { status: 'Missing' },
      addon: { status: 'Missing' },
      other_addons: [],
      active_backup: null,
      pending_recovery: false,
      settings_invalid: false,
      settings: structuredClone(presetOne),
      live_sync: 'idle',
      hdr: {
        windows: 'enabled',
        game: 'disabled',
        active_displays: 2,
        queried_displays: 2,
        indeterminate_displays: 0,
        hdr_displays: 1,
        config_path: 'C:/Users/fixture/AppData/Local/KoeiTecmo/NIOH3/config.xml',
      },
      manifests,
    },
  });

  const handshake = async () => ({
    context: { context_digest: digest, game_file_version: '3.1.1.0' },
    capabilities: { cpu_exact_replay: true },
  });
  window.nioh = {
    handshake,
    restartWorker: handshake,
    searchCatalog: async () => ({
      context_digest: digest,
      record_type: 0xe604,
      revision: 2,
      mode_mask: 1,
      ordinary_effects: [],
      grace_effects: [],
      special_rule_options: [],
      enemy_options: [],
      terrain_options: [],
    }),
    checkFeasibility: async () => ({ checked: false, feasible: true, reason: null }),
    currentSearch: async () => ({ job: null, submitted: null }),
    resolveRecommendedLevel: async () => ({ canonical_internal_levels: [200] }),
  };
  window.review = {
    favorites: async () => [],
    listFavorites: async () => [],
    release: async () => null,
    update: async () => ({ phase: 'current', canApply: true }),
    log: async () => null,
    copyText: async () => {},
    exportFeedback: async () => { state.feedbackExports++; },
    openLink: async (name) => {
      state.links.push(name);
    },
    windowAction: async () => null,
    gameInstallation: async action => {
      if (action === 'select') {
        state.inspection.game_dir = 'D:/Chosen/Nioh3';
        state.inspection.inspection_token = 'inspection-' + ++state.revision;
      }
      return {
      executable: 'D:/SteamLibrary/steamapps/common/Nioh3/Nioh3.exe',
      file_version: '3.1.1.0',
      restart_required: false,
      source: 'automatic',
      identity_error: null,
      compatibility: { status: 'known', features: {} },
      };
    },
    visualAddon: async (params) => {
      state.calls.push(structuredClone(params));
      const { action } = params;
      const unexpected = reason => {
        state.violations.push(reason);
        throw Error(reason);
      };
      if (action === 'inspect') {
        if (state.failInspections > 0) {
          state.failInspections--;
          throw Error('VISUAL_IO_FAILED');
        }
        return structuredClone(state.inspection);
      }
      if (!params.inspection_token || ['unavailable', 'refresh_required'].includes(params.inspection_token)) {
        unexpected('Attempted an unbound ' + action);
      }
      if (state.polling) unexpected('Operation overlapped a live-status read');
      if (action === state.defer) {
        state.defer = null;
        state.polling = action === 'live_status';
        await new Promise(resolve => { state.release = () => { state.release = null; resolve(); }; });
        state.polling = false;
      }
      const info = state.inspection;
      if (params.inspection_token !== info.inspection_token) throw Error('VISUAL_FILES_CHANGED');
      if (action === 'live_status') return { game_running: info.game_running, live_sync: info.live_sync };
      if (info.legacy_pending_unbound || (info.recovery_only && action !== 'recover')) unexpected('Recovery boundary');
      if (state.failNext) {
        const code = state.failNext;
        state.failNext = null;
        throw Error(code);
      }
      const settingsWrite = action === 'save_settings' || action === 'apply_preset';
      if (!settingsWrite && info.game_running) unexpected('File mutation while running');
      switch (action) {
        case 'quick_install':
        case 'install':
        case 'update': {
          if (info.loader_conflict || info.managed_modified.length || info.pending_recovery) unexpected('Blocked install');
          if (JSON.stringify(params.move_other_addons) !== JSON.stringify(info.other_addons)) unexpected('Wrong inventory');
          const replacingDll = action === 'quick_install' || params.import_reshade;
          const replacingAddon = action === 'quick_install' || params.import_addon || !!params.download;
          const incoming = params.download?.sha256 ?? manifests.renodx.sha256;
          const ambiguousDll = ['UnknownNonReshade', 'ReshadeUnknownFlavor'].includes(info.dxgi.status);
          const unknownAddon = info.addon.status === 'Unrecognized' ||
            (info.addon.status === 'Installed' && !info.addon.managed &&
              info.addon.sha256.toLowerCase() !== manifests.renodx.sha256.toLowerCase() &&
              info.addon.sha256.toLowerCase() !== incoming.toLowerCase());
          if (replacingDll && ambiguousDll && params.confirm_replace_unknown_dxgi !== info.dxgi.sha256)
            unexpected('Missing or stale DXGI consent');
          if (replacingAddon && unknownAddon && params.confirm_replace_unknown_addon !== info.addon.sha256)
            unexpected('Missing or stale RenoDX consent');
          if (!replacingAddon && params.confirm_replace_unknown_addon !== undefined)
            unexpected('RenoDX consent on a DLL-only update');
          if (action !== 'quick_install' && state.cancelPicker) {
            state.cancelPicker = false;
            return null;
          }
          if (replacingDll) {
            info.dxgi = { status: 'ReshadeAddon', sha256: manifests.reshade.dll_sha256, version: '6.9.1.2251' };
          }
          if (replacingAddon) {
            info.addon = { status: 'Installed', sha256: manifests.renodx.sha256, managed: true };
          }
          info.other_addons = [];
          info.active_backup ??= 'backup-20261225-001';
          info.managed_missing = [];
          if (action === 'quick_install') {
            if (info.settings_status === 'missing' && !state.pendingSettings) {
              info.settings = structuredClone(presetOne);
              info.settings_status = 'valid';
            }
            info.settings_pending = info.settings_status !== 'valid';
          }
          break;
        }
        case 'uninstall':
          if (!info.active_backup || info.managed_modified.length) unexpected('Invalid restore');
          Object.assign(info, { dxgi: { status: 'Missing' }, addon: { status: 'Missing' }, active_backup: null,
            managed_missing: [], settings_pending: false });
          break;
        case 'recover':
          if (!info.pending_recovery && !info.recovery_only) unexpected('No recovery due');
          Object.assign(info, { pending_recovery: false, recovery_only: false, recovery_blocked_files: [] });
          break;
        case 'save_settings':
        case 'apply_preset':
          if ((info.settings_reset_supported === false && params.preset === 'one') ||
              (info.settings_invalid && params.preset !== 'one')) {
            unexpected('Attempted destructive implicit reset');
          }
          if (action === 'save_settings') info.settings = structuredClone(params.settings);
          else if (params.preset === 'off') info.settings.groups.fill(false);
          else if (params.preset === 'one') info.settings = structuredClone(presetOne);
          else unexpected('Unknown preset');
          Object.assign(info, { settings_status: 'valid', settings_invalid: false, settings_pending: false,
            live_sync: info.game_running ? state.nextSaveSync : 'saved_only' });
          break;
        default: unexpected('Unexpected visual action ' + action);
      }
      state.commits.push({ action, game_dir: info.game_dir, token: params.inspection_token });
      info.inspection_token = 'inspection-' + ++state.revision;
      const receipt = {
        active_backup: info.active_backup, pending_recovery: info.pending_recovery,
        settings_pending: info.settings_pending, inspection_pending: state.pendingInspection,
        outcome: state.pendingInspection ? 'committed_inspection_pending'
          : info.settings_pending ? 'committed_settings_pending' : 'committed',
      };
      if (state.pendingInspection) {
        state.pendingInspection = false;
        return { ...receipt, game_running: true, inspection_token: 'refresh_required' };
      }
      const fields = settingsWrite ? {
        inspection_token: info.inspection_token, game_running: info.game_running, live_sync: info.live_sync,
        settings_status: info.settings_status, settings_invalid: false, settings: info.settings,
      } : info;
      return structuredClone({ ...fields, ...receipt });
    },
  };
  window.operations = {
    execute: async (command) => {
      if (command.method === 'save.discover') return { state: 'completed', result: { saves: [] } };
      if (command.method === 'runtime.compatibility' && command.params.action === 'inspect') {
        return { compatibility: { present: false } };
      }
      return { state: 'completed', result: {} };
    },
    current: async () => ({ job: null, busy: false }),
  };
  window.preferences = { setLocale: async (value) => value };
  window.support = { diagnostics: async () => ({ version: '0.8.26' }) };
}

const LOCALES = [
  {
    code: 'zh-CN',
    enableCta: '一键启用护眼模式',
    repairCta: '一键修复并启用护眼模式',
    enabledCta: '护眼模式已启用',
    noEffectsNeedle: '全部不勾选',
    ackText: '游戏已接收最新设置',
    savedOnlyText: '设置已保存，实时同步失败。',
    forbidCjk: false,
  },
  {
    code: 'en-US',
    enableCta: 'Enable Eye Comfort Mode',
    repairCta: 'Repair & enable Eye Comfort Mode',
    enabledCta: 'Eye Comfort Mode enabled',
    noEffectsNeedle: 'uncheck ALL',
    ackText: 'Game received the latest settings',
    savedOnlyText: 'Settings saved. Live sync failed.',
    forbidCjk: true,
  },
  {
    code: 'ja-JP',
    enableCta: 'ワンクリックで目に優しいモードを有効化',
    repairCta: '修復して目に優しいモードを有効化',
    enabledCta: '目に優しいモード有効済み',
    noEffectsNeedle: 'すべてチェックを外す',
    ackText: 'ゲームが最新の設定を受信しました',
    savedOnlyText: '設定は保存されました。リアルタイム同期に失敗しました。',
    forbidCjk: false,
  },
];

const report = {
  schema: 'nioh3-visual-addon-ui/v1',
  pass: false,
  bundleSha256: createHash('sha256').update(js + css).digest('hex'),
  locales: LOCALES.map((item) => item.code),
  viewport: { width: 1020, height: 640 },
  checks: [],
  screenshots: [],
  boundary: "Synthetic browser bridge only. No native code, game or packaged installation was exercised.",
  binaryFixtures: [],
  failures: [],
};

const check = (name, actual, expected = true) => {
  const pass = actual === expected;
  report.checks.push({ name, pass, actual, expected });
  assert.equal(actual, expected, name);
};

let browser;
let activePage;

async function openPanel(locale, theme = 'light') {
  const context = await browser.newContext({ viewport: { width: 1020, height: 640 } });
  await context.addInitScript(mockDesktop, {
    locale,
    theme,
    presetOne: PRESET_ONE,
    manifests: MANIFESTS,
  });
  activePage = await context.newPage();
  activePage.setDefaultTimeout(6000);
  activePage.on('pageerror', (error) => report.failures.push(`pageerror: ${String(error)}`));
  activePage.on('console', (msg) => {
    if (msg.type() === 'error') report.failures.push(`console.error: ${msg.text()}`);
  });
  await activePage.goto(origin);
  await activePage.locator('.shell').waitFor();
  if (theme) {
    await activePage.evaluate((value) => {
      document.documentElement.dataset.theme = value;
    }, theme);
  }
  // Visual Add-on tab is the last button in the left navigation rail.
  await activePage.locator('nav.nav > button').last().click();
  await activePage.locator('.visual-addon').waitFor({ state: 'visible' });
  await activePage.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
  return activePage;
}

async function assertCleanLayout(page, label, forbidCjk) {
  const metrics = await page.evaluate(() => {
    const panel = document.querySelector('.visual-addon');
    const pageHost = document.querySelector('.visual-page');
    return {
      docOverflow: document.documentElement.scrollWidth > window.innerWidth + 1,
      panelOverflow: panel ? panel.scrollWidth > panel.clientWidth + 1 : true,
      hostOverflow: pageHost ? pageHost.scrollWidth > pageHost.clientWidth + 1 : true,
      text: panel ? panel.innerText : '',
    };
  });
  check(`${label} no doc horizontal overflow`, metrics.docOverflow, false);
  check(`${label} no panel horizontal overflow`, metrics.panelOverflow, false);
  check(`${label} no host horizontal overflow`, metrics.hostOverflow, false);
  if (forbidCjk) {
    const cjk = metrics.text.match(/[\u3400-\u9fff]+/g) ?? [];
    check(`${label} zero untranslated CJK in en-US`, cjk.length, 0);
  }
}

async function capture(page, name) {
  const path = join(output, `${name}.png`);
  await page.screenshot({ path, fullPage: true, animations: 'disabled' });
  report.screenshots.push(path);
}

async function assertSettings(page, expected, label) {
  const actual = await page.locator('.visual-addon fieldset').evaluate(node => {
    const selectors = node.querySelectorAll('select');
    return {
      groups: [...node.querySelectorAll('details')].map(el => el.querySelector('input[type=checkbox]').checked),
      tone_map: Number(selectors[0].value), emissive_red: Number(selectors[1].value),
      perceptual_grain: [...node.querySelectorAll('input[type=checkbox]')].at(-1).checked,
      values: [...node.querySelectorAll('input[type=range]')].sort((a, b) =>
        Number(a.dataset.sliderIndex) - Number(b.dataset.sliderIndex)).map(el => Number(el.value)),
    };
  });
  assert.deepEqual({ version: 1, ...actual }, expected, label);
  check(label + ' all groups and sliders', actual.groups.length + actual.values.length, 27);
}

async function assertContrast(page, theme) {
  const ratio = await page.locator('[data-testid="visual-addon-hdr-banner"]').evaluate(el => {
    const style = getComputedStyle(el);
    const ctx = document.createElement('canvas').getContext('2d');
    function luminance(color) {
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, 1, 1);
      const [r, g, b] = [...ctx.getImageData(0, 0, 1, 1).data].map(c => c / 255)
        .map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }
    const bg = luminance(style.backgroundColor), fg = luminance(style.color);
    return (Math.max(bg, fg) + 0.05) / (Math.min(bg, fg) + 0.05);
  });
  check(theme + ' HDR text contrast >= 4.5', ratio >= 4.5);
}

async function exerciseHardening(page, spec) {
  const panel = page.locator('.visual-addon');
  const button = action => panel.locator('[data-action="' + action + '"]');
  const idle = () => page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
  const failed = () => page.locator('.visual-addon[data-panel-phase="failed"]').waitFor();
  const fixture = async (info = {}, state = {}) => {
    await page.evaluate(({ info, state }) => {
      const model = window.__visualFixture;
      Object.assign(model, state);
      Object.assign(model.inspection, { inspection_token: 'inspection-' + ++model.revision }, info);
    }, { info, state });
    await button('inspect').click();
    await idle();
  };
  const run = async name => { await button(name).click(); await idle(); };
  const release = async () => {
    await page.waitForFunction(() => !!window.__visualFixture.release);
    await page.evaluate(() => window.__visualFixture.release());
  };
  const edits = async action => page.evaluate(action => window.__visualFixture.calls.filter(c => c.action === action), action);
  const slider = page.locator('.visual-addon-slider input[type="range"]').first();
  const sync = page.locator('[data-testid="settings-sync"]');
  const manual = page.locator('[data-testid="visual-addon-manual"]');
  const openManual = async open => {
    if (await manual.evaluate(el => el.open) !== open) await manual.locator('summary').click();
  };
  const advanced = page.locator('[data-testid="visual-addon-advanced"]');
  const openAdvanced = async open => {
    if (await advanced.evaluate(el => el.open) !== open) await advanced.locator(':scope > summary').click();
  };
  const clean = { dxgi: { status: 'Missing' }, addon: { status: 'Missing' }, active_backup: null,
    game_running: false, live_sync: 'idle', settings: PRESET_ONE, settings_status: 'missing',
    settings_invalid: false, settings_reset_supported: true, settings_pending: false,
    loader_conflict: null, loader_conflict_setting: null, addon_path: null,
    recovery_only: false, recovery_blocked_files: [], pending_recovery: false, legacy_pending_unbound: false,
    managed_missing: [], managed_modified: [], other_addons: [] };
  const full = { status: 'ReshadeAddon', sha256: MANIFESTS.reshade.dll_sha256 };
  const installed = { status: 'Installed', sha256: MANIFESTS.renodx.sha256, managed: true };

  // The current slider is open from S5b. A failed save reverts, newer success retires the error.
  await page.evaluate(() => { window.__visualFixture.failNext = 'VISUAL_IO_FAILED'; });
  await slider.fill('0.71');
  await failed();
  assert.equal(await slider.inputValue(), '0.6');
  assert.notEqual(await sync.innerText(), spec.ackText);
  await page.evaluate(() => { Object.assign(window.__visualFixture, {
    defer: 'save_settings', failNext: 'VISUAL_IO_FAILED', nextSaveSync: 'acknowledged',
  }); });
  await slider.fill('0.72');
  await page.waitForFunction(() => !!window.__visualFixture.release);
  await slider.fill('0.73');
  await release();
  await idle();
  await page.getByText(spec.ackText).waitFor();
  assert.equal(await slider.inputValue(), '0.73');
  assert.equal(await panel.locator('[data-error-code]').count(), 0);
  const saves = (await edits('save_settings')).length;
  await page.evaluate(() => { window.__visualFixture.defer = 'save_settings'; });
  await slider.fill('0.74');
  await page.waitForFunction(() => !!window.__visualFixture.release);
  await slider.fill('0.75');
  await page.locator('nav.nav > button').first().click();
  await panel.waitFor({ state: 'detached' });
  await page.locator('nav.nav > button').last().click();
  await panel.locator('[data-action="inspect"]:disabled').waitFor();
  await release();
  await idle();
  const pendingSaves = (await edits('save_settings')).slice(saves);
  assert.deepEqual(pendingSaves.map(p => p.settings.values[0]), [0.74, 0.75]);
  assert.notEqual(pendingSaves[0].inspection_token, pendingSaves[1].inspection_token);
  assert.equal(await slider.inputValue(), '0.75');
  assert.equal(await sync.innerText(), spec.ackText);
  check(spec.code + ' remounted save queue advances token exactly once per revision', true);
  await page.evaluate(() => { Object.assign(window.__visualFixture.inspection, { game_running: false, live_sync: 'pending' }); });
  await page.waitForFunction(() => !document.querySelector('[data-action="uninstall"]').disabled);
  await page.evaluate(() => { window.__visualFixture.inspection.game_running = true; });
  await page.waitForFunction(() => document.querySelector('[data-action="uninstall"]').disabled);
  assert.doesNotMatch(await sync.innerText(), /等待|Waiting|待って/);
  check(spec.code + ' rollback, newer revision, exit and restart', true);

  const custom = structuredClone(PRESET_ONE);
  custom.values[0] = 0.75;
  await fixture({ game_running: false });
  await run('uninstall');
  await run('quick-install');
  await assertSettings(page, custom, spec.code + ' reinstall preserves tuning');
  await run('preset-off');
  await assertSettings(page, { ...custom, groups: Array(6).fill(false) }, spec.code + ' Off preserves values');
  assert.notEqual(await button('quick-install').innerText(), spec.enabledCta);
  await run('preset-one');
  await assertSettings(page, PRESET_ONE, spec.code + ' explicit reset');

  // Defer a real timer tick, then change the UI while the old revision still owns the store.
  await openAdvanced(true);
  if (!await slider.isVisible()) await panel.locator('fieldset details').first().locator('summary').click();
  for (const action of ['save_settings', 'apply_preset']) {
    const start = (await edits(action)).length;
    await page.evaluate(() => { window.__visualFixture.defer = 'live_status'; });
    await page.waitForFunction(() => window.__visualFixture.polling);
    if (action === 'save_settings') await slider.fill('0.64');
    else await button('preset-one').click();
    await page.locator('.visual-addon[data-panel-phase="busy"]').waitFor();
    assert.equal((await edits(action)).length, start);
    await release();
    await idle();
    assert.equal((await edits(action)).length, start + 1);
    const expected = structuredClone(PRESET_ONE);
    if (action === 'save_settings') expected.values[0] = 0.64;
    await assertSettings(page, expected, spec.code + ' serialized poll and ' + action);
  }

  for (const [status, supported] of [['invalid', true], ['oversized', true], ['oversized', false], ['unreadable', false]]) {
    await fixture({ ...clean, settings_status: status, settings_invalid: true, settings_reset_supported: supported });
    await run('quick-install');
    assert.equal(await panel.getAttribute('data-settings-status'), status);
    assert.ok(await panel.locator('[data-testid="settings-pending"]').isVisible());
    assert.ok(await button('uninstall').isEnabled());
    assert.ok(await button('preset-off').isDisabled());
    assert.equal(await button('preset-one').isEnabled(), supported);
    assert.equal(await panel.locator('[data-testid="settings-manual-backup"]').isVisible(), !supported);
    await assertCleanLayout(page, spec.code + '-' + status + '-reset-' + supported, spec.forbidCjk);
    if (supported) await run('preset-one');
  }
  await fixture(clean, { pendingSettings: true });
  await run('quick-install');
  await panel.locator('[data-testid="settings-pending"]').waitFor();
  await run('preset-one');
  assert.equal(await panel.locator('[data-testid="settings-pending"]').count(), 0);
  await fixture(clean, { pendingSettings: false, pendingInspection: true });
  await page.evaluate(() => { window.__visualFixture.failInspections = 1; });
  await run('quick-install');
  assert.ok(await panel.locator('[data-testid="inspection-pending"]').isVisible());
  assert.ok(await button('quick-install').isDisabled());
  assert.ok(await button('uninstall').isDisabled());
  await run('inspect');
  assert.ok(await button('uninstall').isEnabled());
  check(spec.code + ' committed outcomes are recoverable', true);

  const literal = '装备  VISUAL_FILES_CHANGED.addon';
  const files = [{ name: literal, sha256: '9'.repeat(64) }, { name: 'second.addon64', sha256: '8'.repeat(64) }];
  const path = 'D:/武功  VISUAL_FILES_CHANGED';
  for (const conflict of ['custom_path', 'disabled', 'invalid_config']) {
    await fixture({ ...clean, game_dir: path, other_addons: files, loader_conflict: conflict, addon_path: path + '/  mods' });
    assert.ok(await panel.locator('[data-loader-conflict="' + conflict + '"]').isVisible());
    assert.deepEqual(await panel.locator('code.visual-addon-path').allTextContents(), [path, path + '/  mods']);
    const boxes = panel.locator('[data-testid="visual-addon-conflicts"] input');
    assert.equal(await boxes.count(), 2);
    assert.ok(await boxes.first().isDisabled());
    assert.ok(await button('quick-install').isDisabled());
    assert.equal(await panel.locator('[data-testid="visual-addon-conflicts"] code').first().textContent(), literal);
  }
  await fixture({ ...clean, other_addons: files }, { defer: 'quick_install' });
  const consents = panel.locator('[data-testid="visual-addon-conflicts"] input');
  await consents.first().check();
  assert.ok(await button('quick-install').isDisabled());
  await consents.last().check();
  const before = (await edits('quick_install')).length;
  await button('quick-install').click();
  await page.waitForFunction(() => !!window.__visualFixture.release);
  assert.ok(await consents.first().isDisabled());
  assert.deepEqual((await edits('quick_install')).at(-1).move_other_addons, files);
  await page.locator('nav.nav > button').first().click();
  await panel.waitFor({ state: 'detached' });
  await page.locator('nav.nav > button').last().click();
  await panel.waitFor();
  assert.ok(await button('quick-install').isDisabled());
  await page.evaluate(() => {
    const state = window.__visualFixture;
    Object.assign(state.inspection, { game_dir: 'E:/Other', inspection_token: 'changed-target' });
  });
  await release();
  await failed();
  assert.equal(await panel.locator('code.visual-addon-path').first().textContent(), 'E:/Other');
  assert.equal(await consents.first().isChecked(), false);
  assert.equal((await edits('quick_install')).length, before + 1);
  assert.ok(await page.evaluate(() => window.__visualFixture.commits.every(c => c.game_dir !== 'E:/Other')));
  check(spec.code + ' literal conflict identity and route ownership', true);

  for (const token of ['refresh_required', 'unavailable']) {
    const count = (await edits('inspect')).length;
    await fixture({ ...clean, inspection_token: token });
    assert.ok((await edits('inspect')).length >= count + 2);
    assert.ok(await button('quick-install').isDisabled());
    assert.equal(await button('preset-one').count(), 0);
  }
  await fixture({ ...clean, game_dir: null, inspection_token: 'unavailable' });
  await run('select-game-exe');
  assert.equal(await panel.locator('code.visual-addon-path').first().textContent(), 'D:/Chosen/Nioh3');

  for (const [setting, key] of [['base_path', 'BasePath'], ['base_path_override', 'RESHADE_BASE_PATH_OVERRIDE'],
    ['addon_path', 'AddonPath'], ['disabled_addons', 'DisabledAddons'], ['reshade_ini', 'ReShade.ini']]) {
    await fixture({ ...clean, loader_conflict: 'invalid_config', loader_conflict_setting: setting });
    assert.ok((await panel.locator('[data-loader-conflict]').innerText()).includes(key));
    assert.ok(await button('quick-install').isDisabled());
    await assertCleanLayout(page, spec.code + '-' + setting, spec.forbidCjk);
  }

  await fixture({ ...clean, recovery_only: true, recovery_blocked_files: ['locked.addon', 'locked.addon64'] });
  assert.deepEqual(await panel.locator('[data-testid="recovery-blocked"] code').allTextContents(),
    ['locked.addon', 'locked.addon64']);
  assert.ok(await button('quick-install').isDisabled());
  assert.ok(await button('manual-install').isDisabled());
  assert.equal(await button('preset-one').count(), 0);
  await run('recover');
  assert.equal(await button('recover').count(), 0);
  assert.ok(await button('quick-install').isEnabled());
  await fixture({ ...clean, legacy_pending_unbound: true, pending_recovery: true, recovery_only: true,
    inspection_token: 'unavailable' });
  assert.equal(await button('recover').count(), 0);
  assert.ok(await button('quick-install').isDisabled());
  await panel.locator('.visual-legacy-recovery .notice-actions button').click();
  assert.equal(await page.evaluate(() => window.__visualFixture.feedbackExports), 1);
  await assertCleanLayout(page, spec.code + '-legacy-recovery', spec.forbidCjk);

  const missing = { ...clean, dxgi: full, active_backup: 'original', managed_missing: ['renodx-nioh3-sdr.addon64'] };
  await fixture(missing);
  assert.ok(await button('quick-install').isDisabled());
  assert.ok(await button('uninstall').isEnabled());
  await panel.locator('[data-testid="managed-missing"] input').check();
  await run('quick-install');
  assert.equal(await page.evaluate(() => window.__visualFixture.inspection.active_backup), 'original');
  await fixture({ managed_modified: ['dxgi.dll'] });
  await panel.locator('[data-testid="managed-modified"]').waitFor();
  assert.ok(await button('quick-install').isDisabled());
  assert.ok(await button('uninstall').isDisabled());
  await fixture({ managed_modified: [], pending_recovery: true });
  await run('recover');
  assert.equal(await button('recover').count(), 0);

  const hdr = { active_displays: 2, queried_displays: 1, indeterminate_displays: 1, hdr_displays: 0,
    windows: 'disabled', game: 'disabled' };
  await fixture({ ...clean, hdr });
  assert.ok(await panel.locator('.visual-addon-banner.is-info[role=status]').isVisible());
  assert.match(
    await panel.locator('[data-testid="hdr-coverage"]').innerText(),
    spec.code === 'ja-JP' ? /2 台中 1 台/ : /1\/2/,
  );
  assert.ok(await button('quick-install').isEnabled());
  await page.evaluate(() => {
    window.__visualFixture.inspection.hdr.hdr_displays = 1;
    window.dispatchEvent(new Event('focus'));
  });
  await panel.locator('.visual-addon-banner.is-warn').waitFor();
  assert.ok(await button('quick-install').isEnabled());
  await assertContrast(page, spec.code + ' light');
  await button('quick-install').focus();
  await page.keyboard.press('Tab');
  assert.ok(await button('inspect').evaluate(el => document.activeElement === el &&
    el.matches(':focus-visible') && getComputedStyle(el).outlineStyle !== 'none'));
  await page.setViewportSize({ width: 820, height: 740 });
  await assertCleanLayout(page, spec.code + '-narrow', spec.forbidCjk);
  await page.setViewportSize({ width: 1020, height: 640 });

  for (const code of ['VISUAL_DOWNLOAD_INVALID', 'VISUAL_FILE_INVALID', 'VISUAL_ADDON_INVALID',
    'VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE', 'VISUAL_RESHADE_ARCHIVE_INVALID', 'VISUAL_ADDON_RELEASE_UNAVAILABLE',
    'VISUAL_RESHADE_INVALID', 'VISUAL_RESHADE_STANDARD_UNSUPPORTED', 'VISUAL_HASH_MISMATCH',
    'VISUAL_RECOVERY_REQUIRED: VISUAL_FILES_CHANGED', 'VISUAL_LOADER_CONFLICT']) {
    await openManual(false);
    await fixture(clean, { failNext: code });
    await button('quick-install').click();
    await failed();
    const outer = code.split(':')[0];
    await panel.locator('[data-error-code="' + outer + '"]').waitFor();
    const fallback = ['VISUAL_NETWORK_FAILED', 'VISUAL_DOWNLOAD_INVALID', 'VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE',
      'VISUAL_ADDON_RELEASE_UNAVAILABLE', 'VISUAL_RESHADE_ARCHIVE_INVALID'].includes(outer);
    if (fallback) await panel.locator('details.visual-addon-manual[open]').waitFor();
    assert.equal(await manual.evaluate(el => el.open), fallback);
    if (code === 'VISUAL_HASH_MISMATCH') assert.match(await panel.locator('[data-error-code]').innerText(), /SHA-256/);
  }
  await openManual(true);
  for (const route of ['quick-install', 'manual-install', 'manual-dll']) {
    const dxgi = { status: 'ReshadeUnknownFlavor', sha256: '4'.repeat(64) };
    const addon = route === 'manual-install' ? { status: 'Unrecognized', sha256: '5'.repeat(64) }
      : { status: 'Installed', sha256: '6'.repeat(64), managed: false };
    await fixture({ ...clean, dxgi, addon });
    assert.equal(await consents.count(), 2);
    assert.ok(await button(route).isDisabled());
    await consents.first().check();
    await run('inspect'); // Even a repeated digest requires a fresh decision on reinspection.
    assert.equal(await consents.first().isChecked(), false);
    await consents.first().check();
    await consents.last().check();
    const current = { ...dxgi, sha256: '7'.repeat(64) };
    await fixture({ dxgi: current });
    assert.ok(await button(route).isDisabled());
    assert.equal(await consents.last().isChecked(), false);
    await consents.first().check();
    assert.ok(await button('quick-install').isDisabled());
    assert.ok(await button('manual-install').isDisabled());
    if (route !== 'manual-dll') await consents.last().check();
    await assertCleanLayout(page, spec.code + '-ambiguous-' + route, spec.forbidCjk);
    await run(route);
    const request = (await edits(route === 'quick-install' ? 'quick_install' : 'update')).at(-1);
    assert.equal(request.confirm_replace_unknown_dxgi, current.sha256);
    assert.equal(request.confirm_replace_unknown_addon, route === 'manual-dll' ? undefined : addon.sha256);
    if (route === 'manual-dll') {
      assert.equal(request.import_addon, false);
      assert.deepEqual(await page.evaluate(() => window.__visualFixture.inspection.addon), addon);
    }
    check(spec.code + ' ambiguous ReShade and scoped consent via ' + route, true);
  }
  await fixture({ ...clean, dxgi: full }, { cancelPicker: true });
  await openManual(true);
  assert.match(await panel.locator('[data-testid="addon-release"]').getAttribute('href'), /releases\/tag\/renodx-1\.3\.0$/);
  await run('manual-install');
  assert.equal((await edits('install')).at(-1).import_reshade, false);
  assert.ok(await button('quick-install').isEnabled());
  await run('manual-install');
  await run('manual-install');
  assert.equal((await edits('update')).at(-1).import_addon, true);
  await fixture({ ...clean, dxgi: full, addon: { ...installed, sha256: '0'.repeat(64) } });
  await run('quick-install');
  assert.equal((await button('quick-install').innerText()).trim(), spec.enabledCta);
  check(spec.code + ' token, drift, recovery, partial HDR, source failures and picker sequence', true);
}

try {
  // These checks validate fixture availability only. Native PE/SFX checks belong to the Rust suite.
  for (const name of ['NIOH3_TEST_RENODX_ADDON', 'NIOH3_TEST_RESHADE_ADDON_EXE', 'NIOH3_TEST_RESHADE_STD_EXE']) {
    const path = process.env[name];
    const entry = { name, fixture: path === undefined ? 'skipped' : 'missing', nativeProbe: 'not_run' };
    report.binaryFixtures.push(entry);
    if (path === undefined) continue;
    const file = await stat(path).catch(() => null);
    assert.ok(file?.isFile() && file.size > 0, name + ' configured fixture missing or empty');
    entry.fixture = 'present';
  }
  browser = await chromium.launch({ headless: true });

  for (const spec of LOCALES) {
    const page = await openPanel(spec.code, 'light');

    // Scenario 1: Clean install + HDR warning ON -> one-click Enable -> Preset 1 active.
    const hdrBanner = page.locator('[data-testid="visual-addon-hdr-banner"]');
    check(`${spec.code} S1 HDR banner has is-warn`, await hdrBanner.evaluate((el) => el.classList.contains('is-warn')));
    check(`${spec.code} S1 zero conflict checkboxes`, await page.locator('[data-testid="visual-addon-conflicts"]').count(), 0);
    const primaryBtn = page.locator('[data-action="quick-install"]');
    check(`${spec.code} S1 CTA label`, (await primaryBtn.innerText()).trim(), spec.enableCta);
    check(`${spec.code} S1 CTA enabled`, await primaryBtn.isEnabled());
    assert.equal(await page.locator('.visual-addon').getAttribute('data-settings-status'), 'missing');
    assert.match(await page.locator('[data-testid="settings-sync"]').innerText(), /1/);
    await assertCleanLayout(page, `${spec.code}-S1-before`, spec.forbidCjk);
    await capture(page, `visual-addon-${spec.code}-s1-clean-hdr`);

    await primaryBtn.click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    const s1QuickCalls = await page.evaluate(() =>
      window.__visualFixture.calls.filter((call) => call.action === 'quick_install'),
    );
    check(`${spec.code} S1 quick_install called once`, s1QuickCalls.length, 1);
    check(`${spec.code} S1 CTA shows enabled`, (await primaryBtn.innerText()).trim(), spec.enabledCta);
    check(`${spec.code} S1 CTA disabled when ready`, await primaryBtn.isDisabled());
    await assertSettings(page, PRESET_ONE, spec.code + ' canonical preset');
    await assertCleanLayout(page, `${spec.code}-S1-after`, spec.forbidCjk);
    await capture(page, `visual-addon-${spec.code}-s1-installed`);

    // Scenario 5a: Uninstall restores clean state.
    const uninstallBtn = page.locator('[data-action="uninstall"]');
    check(`${spec.code} S5 uninstall enabled`, await uninstallBtn.isEnabled());
    await uninstallBtn.click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    check(`${spec.code} S5 uninstall called`, await page.evaluate(() =>
      window.__visualFixture.calls.some((call) => call.action === 'uninstall'),
    ));
    check(`${spec.code} S5 CTA back to enable`, (await primaryBtn.innerText()).trim(), spec.enableCta);

    // Scenario 2: ReshadeStandard detected -> upgrade notice -> one-click Repair -> installed.
    await page.evaluate(() => {
      window.__visualFixture.inspection = {
        ...window.__visualFixture.inspection,
        dxgi: { status: 'ReshadeStandard', sha256: '1'.repeat(64), version: '6.9.1.2253' },
        addon: { status: 'Missing' },
        hdr: { windows: 'disabled', game: 'disabled', active_displays: 1, queried_displays: 1, indeterminate_displays: 0, hdr_displays: 0, config_path: null },
      };
    });
    await page.locator('[data-action="inspect"]').click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    check(`${spec.code} S2 HDR banner is-ok`, await hdrBanner.evaluate((el) => el.classList.contains('is-ok')));
    check(`${spec.code} S2 zero conflict checkboxes for standard ReShade`, await page.locator('[data-testid="visual-addon-conflicts"]').count(), 0);
    check(`${spec.code} S2 CTA label is Repair`, (await primaryBtn.innerText()).trim(), spec.repairCta);
    check(`${spec.code} S2 CTA enabled`, await primaryBtn.isEnabled());
    await assertCleanLayout(page, `${spec.code}-S2-standard`, spec.forbidCjk);
    await capture(page, `visual-addon-${spec.code}-s2-standard-upgrade`);

    await primaryBtn.click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    check(`${spec.code} S2 repaired to enabled`, (await primaryBtn.innerText()).trim(), spec.enabledCta);

    // Scenario 3: Real conflict (UnknownNonReshade + other.addon64) -> CTA blocked until checked -> exact SHA-256 consent.
    await page.evaluate(() => {
      window.__visualFixture.inspection = {
        ...window.__visualFixture.inspection,
        dxgi: { status: 'UnknownNonReshade', sha256: '2'.repeat(64) },
        addon: { status: 'Missing' },
        other_addons: [{ name: 'other.addon64', sha256: '3'.repeat(64) }],
        active_backup: null,
      };
    });
    await page.locator('[data-action="inspect"]').click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    const conflictBoxes = page.locator('[data-testid="visual-addon-conflicts"] input[type="checkbox"]');
    check(`${spec.code} S3 two conflict checkboxes`, await conflictBoxes.count(), 2);
    check(`${spec.code} S3 CTA blocked before consent`, await primaryBtn.isDisabled());
    await capture(page, `visual-addon-${spec.code}-s3-conflicts`);

    await conflictBoxes.nth(0).check();
    check(`${spec.code} S3 CTA still blocked with 1 of 2 checked`, await primaryBtn.isDisabled());
    await conflictBoxes.nth(1).check();
    check(`${spec.code} S3 CTA enabled after all consents`, await primaryBtn.isEnabled());
    await primaryBtn.click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    const lastQuick = await page.evaluate(() =>
      window.__visualFixture.calls.filter((call) => call.action === 'quick_install').at(-1),
    );
    check(`${spec.code} S3 dxgi consent SHA passed`, lastQuick?.confirm_replace_unknown_dxgi, '2'.repeat(64));
    check(`${spec.code} S3 other_addons consent passed`, lastQuick?.move_other_addons?.[0]?.sha256, '3'.repeat(64));

    // Scenario 4: Network error VISUAL_NETWORK_FAILED -> error banner + manual <details> auto-expanded + no-effect-packs copy.
    await page.evaluate(() => {
      window.__visualFixture.inspection = {
        ...window.__visualFixture.inspection,
        dxgi: { status: 'Missing' },
        addon: { status: 'Missing' },
        other_addons: [],
        active_backup: null,
      };
      window.__visualFixture.failNext = 'VISUAL_NETWORK_FAILED';
    });
    await page.locator('[data-action="inspect"]').click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    await primaryBtn.click();
    await page.locator('.visual-addon[data-panel-phase="failed"]').waitFor();
    const alert = page.locator('[role="alert"][data-error-code="VISUAL_NETWORK_FAILED"]');
    check(`${spec.code} S4 error alert visible`, await alert.isVisible());
    const manualDetails = page.locator('[data-testid="visual-addon-manual"]');
    await page.locator('[data-testid="visual-addon-manual"][open]').waitFor();
    check(`${spec.code} S4 manual details auto-expanded`, await manualDetails.evaluate((el) => el.open));
    const manualText = await manualDetails.innerText();
    check(`${spec.code} S4 no-effect-packs instruction visible`, manualText.includes(spec.noEffectsNeedle));
    await assertCleanLayout(page, `${spec.code}-S4-fallback`, spec.forbidCjk);
    await capture(page, `visual-addon-${spec.code}-s4-network-fallback`);

    // Scenario 5b: Live slider save (acknowledged -> saved_only) + RUAAVICTOR credits link.
    await page.evaluate((presetOne) => {
      window.__visualFixture.inspection = {
        ...window.__visualFixture.inspection,
        game_running: true,
        dxgi: { status: 'ReshadeAddon', sha256: 'd'.repeat(64), version: '6.9.1.2251' },
        addon: { status: 'Installed', sha256: 'e'.repeat(64), managed: true },
        active_backup: 'backup-20261225-001',
        settings: structuredClone(presetOne),
        settings_status: 'valid',
        live_sync: 'idle',
      };
      window.__visualFixture.nextSaveSync = 'acknowledged';
    }, PRESET_ONE);
    await page.locator('[data-action="inspect"]').click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
    check(`${spec.code} S5b beginner guide visible`, await page.locator('[data-testid="visual-addon-guide"]').isVisible());
    const advancedDetails = page.locator('[data-testid="visual-addon-advanced"]');
    check(`${spec.code} S5b advanced sliders collapsed by default`, await advancedDetails.evaluate((el) => el.open), false);
    await advancedDetails.locator(':scope > summary').click();
    await page.locator('.visual-addon fieldset details').first().locator('summary').click();
    const firstSlider = page.locator('.visual-addon-slider input[type="range"]').first();
    await firstSlider.fill('0.75');
    await firstSlider.dispatchEvent('input');
    await page.getByText(spec.ackText).waitFor();
    check(`${spec.code} S5b live_sync acknowledged shown`, true);

    await page.evaluate(() => {
      window.__visualFixture.nextSaveSync = 'saved_only';
    });
    await firstSlider.fill('0.6');
    await firstSlider.dispatchEvent('input');
    await page.getByText(spec.savedOnlyText).waitFor();
    check(`${spec.code} S5b live_sync saved_only shown`, true);

    // Click RUAAVICTOR credit button (last button in Credits section).
    await page.locator('.visual-addon > section').last().locator('button').last().click();
    const links = await page.evaluate(() => window.__visualFixture.links);
    check(`${spec.code} S5b ruaavictor link opened`, links.includes('ruaavictor'));

    await exerciseHardening(page, spec);
    assert.deepEqual(await page.evaluate(() => window.__visualFixture.violations), []);
    await page.context().close();
    activePage = undefined;
  }

  // Dark theme visual verification pass (zh-CN)
  const darkPage = await openPanel('zh-CN', 'dark');
  await assertCleanLayout(darkPage, 'zh-CN-dark', false);
  await assertContrast(darkPage, 'zh-CN dark');
  await capture(darkPage, 'visual-addon-zh-CN-dark');
  await darkPage.context().close();
  activePage = undefined;

  check('zero browser console/page errors', report.failures.length, 0);
  report.pass = true;
  console.log(`${report.checks.length} Visual Add-on browser checks passed across 3 locales`);
} catch (error) {
  report.failures.push(String(error.stack || error));
  if (activePage) {
    await capture(activePage, 'visual-addon-failure').catch(() => {});
  }
  throw error;
} finally {
  await browser?.close();
  await new Promise((done) => server.close(done));
  await writeFile(
    join(output, 'visual-addon-receipt.json'),
    JSON.stringify(report, null, 2) + '\n',
  );
}
