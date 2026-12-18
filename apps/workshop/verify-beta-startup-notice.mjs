import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';

const output = resolve(
  process.env.NIOH3_UI_OUTPUT ||
    'D:/Nioh3_v080_deliverables/deliverables/beta6-startup-modal-evidence',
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

function mockDesktop({ locale, version, updateAvailable = false }) {
  localStorage.setItem('nioh3-ui-locale', locale);
  const state = (window.__betaNotice = { links: [], copied: [] });
  const digest = 'a'.repeat(64);
  const handshake = async () => ({
    context: { context_digest: digest, game_file_version: '2.0.2.0' },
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
    update: async () => {
      if (updateAvailable) {
        await new Promise((done) => setTimeout(done, 150));
        return { phase: 'available', version: '0.8.19', canApply: true };
      }
      return { phase: 'current', canApply: true };
    },
    log: async () => null,
    copyText: async (text) => {
      state.copied.push(text);
    },
    openLink: async (name) => {
      state.links.push(name);
    },
    windowAction: async () => null,
    gameInstallation: async () => ({
      executable: 'D:/fixture/Nioh3.exe',
      file_version: '2.0.2.0',
      restart_required: false,
      compatibility: { status: 'known', features: {} },
    }),
  };
  window.operations = {
    execute: async (command) => {
      if (command.method === 'save.discover') return { state: 'completed', result: { saves: [] } };
      if (command.method === 'runtime.compatibility' && command.params.action === 'inspect') {
        return { compatibility: { present: false } };
      }
      throw new Error(`Unexpected fixture command: ${command.method}`);
    },
    current: async () => ({ job: null, busy: false }),
  };
  window.preferences = { setLocale: async (value) => value };
  window.support = { diagnostics: async () => ({ version }) };
}

const locales = [
  {
    code: 'zh-CN',
    title: '测试版启动提示',
    confirm: '我知道了',
    backupsLabel: '存档管理',
    betaPattern: /Beta\s*测试版本|Beta\s*测试阶段/i,
    backupPattern: /备份存档.*存档管理/s,
    feedbackPattern: /反馈文件.*GitHub Issues.*QQ\s*群/s,
    navTabs: ['绘卷编辑', '存档管理', '收藏夹', '装备与道具', '绘卷搜索'],
  },
  {
    code: 'en-US',
    title: 'Beta startup notice',
    confirm: 'Got it',
    backupsLabel: 'Saves',
    betaPattern: /Beta test build|Beta testing/i,
    backupPattern: /back up your save files.*Saves/is,
    feedbackPattern: /feedback bundle.*GitHub Issues.*QQ group/is,
    navTabs: ['Edit', 'Saves', 'Favorites', 'Equipment', 'Search'],
  },
  {
    code: 'ja-JP',
    title: 'テスト版起動のお知らせ',
    confirm: '了解しました',
    backupsLabel: 'セーブ管理',
    betaPattern: /ベータテスト版|ベータテスト中/,
    backupPattern: /バックアップ.*セーブ管理/s,
    feedbackPattern: /フィードバックファイル.*GitHub Issues.*QQ\s*グループ/s,
    navTabs: ['編集', 'セーブ管理', 'お気に入り', '装備', '検索'],
  },
];

const viewports = [
  { width: 1600, height: 1000 },
  { width: 1100, height: 740 },
];

const report = {
  schema: 'nioh3-beta-startup-notice/v1',
  pass: false,
  bundleSha256: createHash('sha256').update(js + css).digest('hex'),
  locales: locales.map((entry) => entry.code),
  viewports,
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

async function open(options, viewport) {
  const context = await browser.newContext({ viewport });
  await context.addInitScript(mockDesktop, options);
  activePage = await context.newPage();
  activePage.setDefaultTimeout(6000);
  activePage.on('pageerror', (error) => report.failures.push(String(error)));
  await activePage.goto(origin);
  await activePage.locator('.shell').waitFor();
  return activePage;
}

async function close(page) {
  await page.context().close();
  activePage = undefined;
}

async function screenshot(page, name) {
  const path = join(output, `${name}.png`);
  await page.screenshot({ path, animations: 'disabled' });
  report.screenshots.push(path);
}

try {
  browser = await chromium.launch();

  for (const spec of locales) {
    const version = '0.8.18-beta.5';
    const page = await open({ locale: spec.code, version }, viewports[0]);
    const dialog = page.locator('dialog[data-beta-startup-notice="true"]');
    await dialog.waitFor({ state: 'visible' });

    const text = await dialog.innerText();
    check(`${spec.code} dialog title`, await dialog.locator('h2').innerText(), spec.title);
    check(`${spec.code} version displayed`, text.includes(`v${version}`));
    check(`${spec.code} beta notice point`, spec.betaPattern.test(text));
    check(`${spec.code} save backup point`, spec.backupPattern.test(text));
    check(`${spec.code} bug report point`, spec.feedbackPattern.test(text));
    const confirmButton = dialog.locator('[data-action="beta-notice-confirm"]');
    check(`${spec.code} confirm label`, await confirmButton.innerText(), spec.confirm);
    check(`${spec.code} confirm initially focused`, await confirmButton.evaluate((el) => document.activeElement === el));

    for (const viewport of viewports) {
      await page.setViewportSize(viewport);
      const fit = await dialog.evaluate((el) => {
        const rect = el.getBoundingClientRect();
        const children = [...el.querySelectorAll('h2, h3, p, button, code')];
        const overflowing = children
          .filter((node) => node.scrollWidth > node.clientWidth + 1)
          .map((node) => node.textContent?.trim() || node.tagName);
        return {
          inViewport:
            rect.left >= 0 &&
            rect.top >= 0 &&
            rect.right <= window.innerWidth + 1 &&
            rect.bottom <= window.innerHeight + 1,
          dialogNoHorizontalOverflow: el.scrollWidth <= el.clientWidth + 1,
          dialogNoVerticalOverflow: el.scrollHeight <= el.clientHeight + 1,
          overflowing,
        };
      });
      check(`${spec.code} ${viewport.width}x${viewport.height} fits viewport`, fit.inViewport);
      check(
        `${spec.code} ${viewport.width}x${viewport.height} no horizontal overflow`,
        fit.dialogNoHorizontalOverflow,
      );
      check(
        `${spec.code} ${viewport.width}x${viewport.height} no vertical overflow`,
        fit.dialogNoVerticalOverflow,
      );
      check(
        `${spec.code} ${viewport.width}x${viewport.height} no truncated text`,
        fit.overflowing.length,
        0,
      );
      await screenshot(page, `beta-startup-notice-${spec.code}-${viewport.width}x${viewport.height}`);
    }

    await confirmButton.click();
    await dialog.waitFor({ state: 'detached' });
    check(`${spec.code} closed after confirm`, await dialog.count(), 0);

    for (const tabIndex of [1, 2, 3, 4, 0]) {
      const tab = page.locator('nav.nav > button').nth(tabIndex);
      if (await tab.isEnabled()) await tab.click();
    }
    check(`${spec.code} stays dismissed across tab switches`, await dialog.count(), 0);
    await close(page);
  }

  // Test Escape dismissal, link actions, Save Manager shortcut, and beta.6 version string.
  const escapePage = await open({ locale: 'zh-CN', version: '0.8.18-beta.6' }, viewports[1]);
  const escapeDialog = escapePage.locator('dialog[data-beta-startup-notice="true"]');
  await escapeDialog.waitFor({ state: 'visible' });
  check('beta.6 version displayed', (await escapeDialog.innerText()).includes('v0.8.18-beta.6'));
  await escapeDialog.locator('[data-action="beta-notice-github"]').click();
  await escapeDialog.locator('[data-action="beta-notice-qq"]').click();
  const openedLinks = await escapePage.evaluate(() => window.__betaNotice.links);
  check('github link dispatched', openedLinks.includes('github'));
  check('qq link dispatched', openedLinks.includes('qq'));
  await escapePage.keyboard.press('Escape');
  await escapeDialog.waitFor({ state: 'detached' });
  check('escape dismisses dialog', await escapeDialog.count(), 0);
  await escapePage.locator('nav.nav > button').nth(1).click();
  await escapePage.locator('nav.nav > button').nth(0).click();
  check('escape dismissal persists across tab switches', await escapeDialog.count(), 0);
  await close(escapePage);

  // Test Save Manager button navigates and closes modal cleanly.
  const backupsPage = await open({ locale: 'zh-CN', version: '0.8.18-beta.5' }, viewports[0]);
  const backupsDialog = backupsPage.locator('dialog[data-beta-startup-notice="true"]');
  await backupsDialog.waitFor({ state: 'visible' });
  await backupsDialog.locator('[data-action="beta-notice-backups"]').click();
  await backupsDialog.waitFor({ state: 'detached' });
  await backupsPage.locator('.backup-page').waitFor({ state: 'visible' });
  check('open saves button switches to Saves page', true);
  await close(backupsPage);

  // Test non-beta version suppresses modal completely.
  const stablePage = await open({ locale: 'zh-CN', version: '0.8.18' }, viewports[0]);
  await stablePage.waitForTimeout(400);
  check(
    'stable version suppresses beta notice',
    await stablePage.locator('dialog[data-beta-startup-notice="true"]').count(),
    0,
  );
  await close(stablePage);

  // Test update prompt waits until beta startup notice closes (no stacked modals).
  const updatePage = await open(
    { locale: 'zh-CN', version: '0.8.18-beta.6', updateAvailable: true },
    viewports[0],
  );
  const updateBetaDialog = updatePage.locator('dialog[data-beta-startup-notice="true"]');
  await updateBetaDialog.waitFor({ state: 'visible' });
  await updatePage.waitForTimeout(400);
  check('only one dialog open while beta notice visible', await updatePage.locator('dialog[open]').count(), 1);
  await updateBetaDialog.locator('[data-action="beta-notice-confirm"]').click();
  await updateBetaDialog.waitFor({ state: 'detached' });
  const deferredUpdateDialog = updatePage.locator('dialog[open] .update-panel');
  await deferredUpdateDialog.waitFor({ state: 'visible' });
  check('deferred update prompt opens after beta notice closes', true);
  await close(updatePage);

  check('browser runtime errors', report.failures.length, 0);
  report.pass = true;
  console.log(`${report.checks.length} Beta Startup Notice browser checks passed`);
} catch (error) {
  report.failures.push(String(error.stack || error));
  if (activePage) {
    await screenshot(activePage, 'beta-startup-notice-failure').catch(() => {});
  }
  throw error;
} finally {
  await browser?.close();
  await new Promise((resolve) => server.close(resolve));
  await writeFile(
    join(output, 'beta-startup-notice-receipt.json'),
    JSON.stringify(report, null, 2) + '\n',
  );
}
