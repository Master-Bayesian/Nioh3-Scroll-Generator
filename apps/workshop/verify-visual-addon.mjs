import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';

const output = resolve(
  process.env.NIOH3_UI_OUTPUT ||
    'D:/Nioh3_v080_deliverables/deliverables/v0826-visual-addon-ui',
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

const PRESET_ONE = {
  version: 1,
  groups: [true, true, true, true, true, true],
  tone_map: 0,
  emissive_red: 2,
  perceptual_grain: true,
  values: [
    0.85, 0.85, 0.25, 0.45, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.2, 0.1,
    16.0, 0.5, 0.4, 0.0, 0.0, 0.25, 0.0, 0.5,
  ],
};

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
    links: [],
    failNext: null,
    nextSaveSync: 'acknowledged',
    inspection: {
      game_dir: 'D:/SteamLibrary/steamapps/common/Nioh3',
      game_running: false,
      dxgi: { status: 'Missing' },
      addon: { status: 'Missing' },
      other_addons: [],
      active_backup: null,
      pending_recovery: false,
      settings_invalid: false,
      settings: undefined,
      live_sync: 'idle',
      hdr: {
        windows: 'enabled',
        game: 'disabled',
        active_displays: 2,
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
    openLink: async (name) => {
      state.links.push(name);
    },
    windowAction: async () => null,
    gameInstallation: async () => ({
      executable: 'D:/SteamLibrary/steamapps/common/Nioh3/Nioh3.exe',
      file_version: '3.1.1.0',
      restart_required: false,
      source: 'automatic',
      identity_error: null,
      compatibility: { status: 'known', features: {} },
    }),
    visualAddon: async (params) => {
      state.calls.push(structuredClone(params));
      if (params.action === 'live_status') {
        return {
          game_running: state.inspection.game_running,
          live_sync: state.inspection.live_sync,
        };
      }
      if (state.failNext && params.action !== 'inspect') {
        const code = state.failNext;
        state.failNext = null;
        throw new Error(code);
      }
      if (params.action === 'inspect') {
        return structuredClone(state.inspection);
      }
      if (params.action === 'quick_install') {
        state.inspection = {
          ...state.inspection,
          dxgi: { status: 'ReshadeAddon', sha256: manifests.reshade.dll_sha256, version: '6.9.1.2251' },
          addon: { status: 'Installed', sha256: manifests.renodx.sha256, managed: true },
          other_addons: [],
          active_backup: 'backup-20261225-001',
          pending_recovery: false,
          settings_invalid: false,
          settings: structuredClone(presetOne),
        };
        return structuredClone(state.inspection);
      }
      if (params.action === 'uninstall') {
        state.inspection = {
          ...state.inspection,
          dxgi: { status: 'Missing' },
          addon: { status: 'Missing' },
          active_backup: null,
          settings: undefined,
        };
        return structuredClone(state.inspection);
      }
      if (params.action === 'save_settings') {
        state.inspection = {
          ...state.inspection,
          settings: structuredClone(params.settings),
          settings_invalid: false,
          live_sync: state.nextSaveSync,
        };
        return structuredClone(state.inspection);
      }
      if (params.action === 'apply_preset') {
        state.inspection = {
          ...state.inspection,
          settings: structuredClone(presetOne),
          settings_invalid: false,
        };
        return structuredClone(state.inspection);
      }
      return structuredClone(state.inspection);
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

try {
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
    check(`${spec.code} S1 Preset 1 sliders visible`, (await page.locator('.visual-addon-slider').count()) > 0);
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
        hdr: { windows: 'disabled', game: 'disabled', active_displays: 1, hdr_displays: 0, config_path: null },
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
        settings: undefined,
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
        settings: undefined,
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
        live_sync: 'idle',
      };
      window.__visualFixture.nextSaveSync = 'acknowledged';
    }, PRESET_ONE);
    await page.locator('[data-action="inspect"]').click();
    await page.locator('.visual-addon[data-panel-phase="idle"]').waitFor();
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

    await page.context().close();
    activePage = undefined;
  }

  // Dark theme visual verification pass (zh-CN)
  const darkPage = await openPanel('zh-CN', 'dark');
  await assertCleanLayout(darkPage, 'zh-CN-dark', false);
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
