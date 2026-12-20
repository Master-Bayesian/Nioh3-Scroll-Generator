import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';
import { verifySectionHelp } from './verify-section-help.mjs';

const terrainLabels = {
  'zh-CN': ['地狱', '火', '地狱（部分：D4）'],
  'en-US': ['The Crucible', 'Scorched', 'The Crucible (partial: D4)'],
  'ja-JP': ['地獄', '火', '地獄（一部：D4）'],
};
const crucibleIds = ['terrain:D4', 'terrain:37', 'terrain:74', 'terrain:45', 'terrain:DB'];
const scorchedId = 'terrain:2D';
const emptyTerrainIds = ['terrain:8E', 'terrain:A3'];

const output = resolve(process.env.NIOH3_UI_OUTPUT ||
  'D:/Nioh3_v080_deliverables/deliverables/pc3-ui-filters-evidence');
await mkdir(output, { recursive: true });
const bundle = await build({
  stdin: {
    resolveDir: resolve('apps/workshop'),
    loader: 'ts',
    contents: `
      import { installPC30001, type GameData, type GameLanguage } from '../tauri/pc30001-data';
      function fixture(locale: GameLanguage, [crucible, scorched]: string[]): GameData {
        const items: GameData['items'] = {}, effects: GameData['effects'] = {};
        for (let i = 0; i < 3785; i++) {
          const id = i === 0 ? 0xdd82 : i === 1 ? 0xd523 : i;
          items[id] = { id, name: locale + ' item ' + id, mode: 18, category: 0, subtype: 0,
            school: 0, set_id: 0, core: false, placeholder: false };
        }
        for (let i = 0; i < 3997; i++) {
          const id = i === 3996 ? 0x5a80 : i;
          const duplicate = id === 21 || id === 22;
          effects[id] = { id, name: locale + (duplicate ? ' duplicate' : ' effect ' + id), argument: null, group: 0,
            category: 0, star: id === 14, raw_rarity_tier: 2, journey_start: id === 22 ? 4 : 1,
            scroll_special: id === 0x5a80, scroll_weights: [100] };
        }
        return { locale, items, effects, levels: { first: 1, last: 1, displayed: [350] },
          terrain_effect_names: { 36: crucible, 57: scorched }, possessed_keys: [81], rules: [{ id: 82, name: locale + ' rule', qualifier: '',
          presentation: { kind: 'percent', value: 5 }, suffix: locale === 'ja-JP' ? '＋5%' : '+5%' }], enemies: [{ id: 81, name: locale + ' enemy' }] };
      }
      if (window.scrollFilters.installed) {
        const labels = ${JSON.stringify(terrainLabels)};
        installPC30001(fixture('zh-CN', labels['zh-CN']), fixture('en-US', labels['en-US']), fixture('ja-JP', labels['ja-JP']));
        const { loadInstalledPools } = await import('./desktop-bridge');
        await loadInstalledPools();
      }
      await import('./main');
    `,
  },
  outdir: output, write: false, bundle: true, minify: true, format: 'esm', platform: 'browser',
  jsx: 'transform', jsxFactory: 'localizedElement',
  tsconfigRaw: { compilerOptions: { jsx: 'react', jsxFactory: 'localizedElement' } },
  inject: ['apps/workshop/presentation-jsx.ts'],
  loader: { '.woff2': 'dataurl' }, define: { 'process.env.NODE_ENV': '"production"' },
});
const js = bundle.outputFiles.find(file => file.path.endsWith('.js')).text;
const css = bundle.outputFiles.find(file => file.path.endsWith('.css')).text;
const html = '<!doctype html><meta charset="utf-8"><style>' + css + '</style>' +
  '<div id="root"></div><script type="module" src="/workshop.js"></script>';
const server = createServer((request, response) => {
  if (request.url === '/workshop.js') {
    response.writeHead(200, { 'Content-Type': 'text/javascript; charset=utf-8' }).end(js);
  } else {
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html);
  }
});
await new Promise(ready => server.listen(0, '127.0.0.1', ready));
const origin = 'http://127.0.0.1:' + server.address().port;

function mockDesktop({ locale, installed, capability, restore, terrains }) {
  localStorage.setItem('nioh3-ui-locale', locale);
  const log = (method, params) => state.requests.push({ method, params: structuredClone(params) });
  const state = window.scrollFilters = {
    installed, requests: [], rejected: [], hold: false, absence: false, manualCancel: false,
  };
  const digest = 'a'.repeat(64);
  const record = [0, 0x1e82, 0x516d, 0xe604, 0xdd82, 0xd523];
  const mask = (ng, extra) => ng === 5 ? (extra ? 4 : 2) : 1;
  const candidate = ({ playthrough = 3, rarity, level, revision, calamity_extra }, seed = 42) => {
    const mode = mask(playthrough, calamity_extra);
    const canonical = (seed | (mode === 4 ? 0x30000000 : mode === 2 ? 0x10000000 : 0)) >>> 0;
    const effects = [
      [11, 0], [12, 0], [13, 0], [15, 0], [1, 0x840000], [16, 0x60000], [14, 0x40000],
    ].map(([effect_id, metadata], i) => ({ slot: i + 1, effect_id, metadata, value: 10, roll_percent: 80 }));
    return {
      candidate_id: String(canonical), context_digest: digest, seed: canonical,
      playthrough, rarity, level, revision, mode_mask: mode, record_type: record[playthrough],
      initial_challenge_capacity: 5, installable: true, effects,
    };
  };
  const snapshot = (params, status) => ({
    job_id: String(++serial), sequence: 1, state: status, context_digest: digest, cursor: 4,
    stop_reason: status === 'completed' ? 'result_limit' : null, error: null, start_cursor: 0, elapsed_ms: 12,
    candidates: status === 'running' ? [] : [candidate(params.query)], resume_token: null,
  });
  let serial = 0;
  let submitted = restore;
  let job = restore ? snapshot(restore, 'completed') : null;
  const forbidden = method => async params => {
    state.rejected.push({ method, params });
    throw Error('Mutation or unknown call in fixture ' + method);
  };
  const readOnly = methods => new Proxy(methods, {
    get(target, method) { return Object.hasOwn(target, method) ? target[method] : forbidden(String(method)); },
  });
  const handshake = async () => ({
    context: { context_digest: digest, game_file_version: installed ? '3.0.2.0' : '2.0.2.0' },
    capabilities: { ...(capability ? { star_effect_filter: true } : {}), cpu_exact_replay: true },
  });
  window.nioh = readOnly({
    handshake, restartWorker: handshake,
    searchCatalog: async (rarity, locale, options = {}) => {
      const { playthrough = 3, revision = 2, calamity_extra } = options;
      log('search.catalog', { rarity, locale, ...options });
      return {
        context_digest: digest, record_type: record[playthrough], revision, mode_mask: mask(playthrough, calamity_extra),
        ordinary_effects: [11,12,13,14,15,21,22,...(playthrough === 5 ? [0x5a80] : [])]
          .map(effect_id => ({ effect_id, name: 'Effect ' + effect_id,
            allowed_positions: effect_id === 0x5a80 ? [2] : playthrough === 5 ? [1,3,4] : [1,2,3,4] })),
        grace_effects: [{ effect_id: 16, name: 'Grace' }],
        grace_roster: [
          { effect_id: 16, name: 'Grace', profiles: [{ record_type: record[playthrough], mode_mask: mask(playthrough,calamity_extra), rarity }] },
          { effect_id: 25, name: 'Restricted Grace', profiles: [{ record_type: 0xdd82, mode_mask: 1, rarity: 5 }] },
        ],
        special_rule_options: [{ key: 82, name: 'Rule' }],
        enemy_options: [{ lookup_key: 81, role: 5, name: 'Enemy' }],
        terrain_options: terrains.map(([option_id, effect_keys]) => ({
          option_id, name: option_id, aggregate: false, effect_keys,
        })),
      };
    },
    checkFeasibility: async query => {
      log('search.feasibility', { query });
      if (state.hold && query.require_star_effect) {
        state.hold = false;
        return new Promise(resolve => { state.release = resolve; });
      }
      return state.absence && query.require_star_effect
        ? { checked: true, feasible: false, reason: 'STAR_EFFECT_UNAVAILABLE' }
        : { checked: false, feasible: true, reason: null };
    },
    startSearch: async params => {
      log('search.start', params);
      submitted = params;
      job = snapshot(params, state.manualCancel && !params.resume_token ? 'running' : 'completed');
      return job;
    },
    currentSearch: async () => ({ job, submitted }),
    snapshot: async () => job,
    cancelSearch: async jobId => {
      log('job.cancel', { job_id: jobId });
      job = { ...job, sequence: 2, state: 'cancelled', stop_reason: 'cancelled', resume_token: 'fixture-resume' };
      return job;
    },
    resolveRecommendedLevel: async () => ({ canonical_internal_levels: [200] }),
  });
  window.review = readOnly({
    preview: async params => {
      log('candidate.preview', params);
      return { candidate: candidate(params, params.seed), reference_id: params.retain ? 'fixture-ref' : undefined };
    },
    retain: async () => ({ reference_id: 'fixture-ref' }),
    release: async () => null, favorites: async () => [], listFavorites: async () => [],
    update: async () => ({ phase: 'current', canApply: true }), log: async () => null,
    gameInstallation: async () => ({
      executable: 'D:/fixture/Nioh3.exe', file_version: installed ? '3.0.2.0' : '2.0.2.0',
      restart_required: false, compatibility: { status: 'known', features: {} },
    }),
  });
  window.operations = readOnly({
    execute: async command => {
      if (command.method === 'save.discover') return { state: 'completed', result: { saves: [] } };
      if (command.method === 'runtime.compatibility' && command.params.action === 'inspect')
        return { compatibility: { present: false } };
      return forbidden(command.method)(command.params);
    },
    current: async () => ({ job: null, busy: false }),
  });
  window.preferences = { setLocale: async value => value };
  window.support = { diagnostics: async () => ({ version: '0.8.18-beta.5' }) };
}

const locales = ['zh-CN', 'en-US', 'ja-JP'];
const viewports = [{ width: 1600, height: 1000 }, { width: 1100, height: 740 }];
const labels = new Map((await readFile(new URL('./ui-translations.tsv', import.meta.url), 'utf8'))
  .trim().split(/\r?\n/).map(line => [line.split('\t')[0], line.split('\t')]));
const report = {
  schema: 'nioh3-pc30001-scroll-filters/v1', pass: false, locales, viewports,
  bundleSha256: createHash('sha256').update(js + css).digest('hex'),
  checks: [], screenshots: [], requests: [], failures: [],
};
const check = (name, actual, expected = true) => {
  report.checks.push({ name, pass: actual === expected, actual, expected });
  assert.equal(actual, expected, name);
};
async function lastRequest(page, method, after = 0) {
  await page.waitForFunction(({ method, after }) =>
    window.scrollFilters.requests.slice(after).some(request => request.method === method), { method, after }, { timeout: 5000 });
  return page.evaluate(method => window.scrollFilters.requests.findLast(request => request.method === method).params, method);
}
const requestCount = page => page.evaluate(() => window.scrollFilters.requests.length);
function checkPayload(name, actual, expected) {
  const pass = JSON.stringify(actual) === JSON.stringify(expected);
  report.checks.push({ name, pass, actual, expected });
  assert.deepEqual(actual, expected, name);
}

let activePage, browser;
async function dismissBetaNotice(page) {
  const notice = page.locator('dialog[data-beta-startup-notice="true"]');
  await notice.waitFor({ state: 'visible', timeout: 5000 });
  await notice.locator('[data-action="beta-notice-confirm"]').click();
  await notice.waitFor({ state: 'detached', timeout: 5000 });
}
async function open(locale, viewport, options = {}) {
  const context = await browser.newContext({ viewport });
  const terrains = [
    ...crucibleIds.map(id => [id, [36]]),
    [scorchedId, [36, 57]],
    ...emptyTerrainIds.map(id => [id, []]),
  ];
  await context.addInitScript(mockDesktop, { locale, installed: true, capability: true, terrains, ...options });
  activePage = await context.newPage();
  activePage.setDefaultTimeout(6000);
  activePage.on('pageerror', error => report.failures.push(String(error)));
  await activePage.goto(origin);
  await activePage.locator('.search-dock').waitFor();
  await dismissBetaNotice(activePage);
  return activePage;
}
async function close(page, name) {
  const { requests, rejected } = await page.evaluate(() => window.scrollFilters);
  report.requests.push({ name, requests });
  check(name + ' blocked mutation frames', rejected.length, 0);
  await page.context().close();
  activePage = undefined;
}
async function screenshot(page, name) {
  const path = join(output, name + '.png');
  await page.screenshot({ path });
  report.screenshots.push(path);
}

async function verifyTerrainSubmission(page, start, name, expected) {
  const before = await requestCount(page);
  await start.click();
  const submitted = await lastRequest(page, 'search.start', before);
  checkPayload(name, submitted.query.terrain_selection_ids, expected);
}

try {
  browser = await chromium.launch();
  let restore;
  for (const [index, locale] of locales.entries()) {
    const t = key => labels.get(key)?.[index] || key;
    const name = label => ({ name: t(label), exact: true });
    const page = await open(locale, viewports[0]);
    const toggle = page.getByRole('checkbox', name('至少一个星号词条'));
    const chip = page.getByRole('button', name('移除星号词条筛选'));
    const journey = page.getByRole('combobox', name('周目'));
    const tier = page.getByRole('combobox', name('战界层级'));
    const start = page.getByRole('button', name('⌕ 开始搜索'));
    const selectedCount = page.locator('.selection > header h2 span');
    const card = page.locator('.result-scroll article.scroll').first();
    const star = card.getByRole('img', name('星号词条'));
    const clear = page.locator('.selection').getByRole('button', name('清空全部'));
    const preview = page.locator('.direct-seed button');
    await toggle.waitFor();
    const defaults = await lastRequest(page, 'search.feasibility');
    check(locale + ' default preflight omits flag', Object.hasOwn(defaults.query, 'require_star_effect'), false);
    await page.getByRole('spinbutton', name('候选数量')).fill('1');
    await start.click();
    const plain = await lastRequest(page, 'search.start');
    check(locale + ' default search omits flag', Object.hasOwn(plain.query, 'require_star_effect'), false);
    await toggle.focus();
    await page.keyboard.press('Space');
    await chip.waitFor();
    check(locale + ' checkbox keyboard', await toggle.isChecked());
    check(locale + ' checkbox help', await toggle.getAttribute('aria-describedby'), 'star-filter-help');
    check(locale + ' single chip', await chip.count(), 1);
    check(locale + ' count', await selectedCount.innerText(), '1');
    await screenshot(page, locale + '-active-star-filter');
    await chip.click();
    check(locale + ' chip clears checkbox', await toggle.isChecked(), false);
    await toggle.check();
    await clear.click();
    check(locale + ' Clear All', await toggle.isChecked(), false);
    await page.getByRole('spinbutton', name('候选数量')).fill('1');

    const [crucibleLabel, scorchedLabel, partialLabel] = terrainLabels[locale];
    const combinedLabel = crucibleLabel + ' + ' + scorchedLabel;
    const emptyLabel = t('无地形效果');
    const terrainButton = (page, label) => page.locator('.terrain-options').getByRole('button', { name: label, exact: true });
    const terrainChip = (page, label) => page.locator('.selection').getByRole('button', {
      name: t('地形任一 ·') + ' ' + label + ' ×', exact: true,
    });
    const crucible = terrainButton(page, crucibleLabel);
    const combined = terrainButton(page, combinedLabel);
    const empty = terrainButton(page, emptyLabel);
    await page.locator('.catalog-tab.teal').click();
    await crucible.click();
    check(locale + ' Crucible button pressed', await crucible.getAttribute('aria-pressed'), 'true');
    check(locale + ' one Crucible chip', await terrainChip(page, crucibleLabel).count(), 1);
    check(locale + ' Crucible counts as one condition', await selectedCount.innerText(), '1');
    await verifyTerrainSubmission(page, start, locale + ' all Crucible IDs submitted', crucibleIds);
    await terrainChip(page, crucibleLabel).click();
    check(locale + ' Crucible button released', await crucible.getAttribute('aria-pressed'), 'false');
    check(locale + ' Crucible chip removed', await terrainChip(page, crucibleLabel).count(), 0);
    await verifyTerrainSubmission(page, start, locale + ' all Crucible IDs removed', []);

    await combined.click();
    check(locale + ' Scorched combination pressed', await combined.getAttribute('aria-pressed'), 'true');
    check(locale + ' Crucible alone remains unselected', await crucible.getAttribute('aria-pressed'), 'false');
    await verifyTerrainSubmission(page, start, locale + ' Scorched combination alone submitted', [scorchedId]);
    await empty.click();
    check(locale + ' empty terrain button pressed', await empty.getAttribute('aria-pressed'), 'true');
    check(locale + ' one empty terrain chip', await terrainChip(page, emptyLabel).count(), 1);
    check(locale + ' combination and empty terrains count as two conditions', await selectedCount.innerText(), '2');
    await verifyTerrainSubmission(page, start, locale + ' Scorched combination and empty IDs submitted', [scorchedId, ...emptyTerrainIds]);
    await terrainChip(page, combinedLabel).click();
    check(locale + ' Scorched combination released', await combined.getAttribute('aria-pressed'), 'false');
    await verifyTerrainSubmission(page, start, locale + ' empty IDs survive removing Scorched combination', emptyTerrainIds);
    await terrainChip(page, emptyLabel).click();
    check(locale + ' empty terrain button released', await empty.getAttribute('aria-pressed'), 'false');
    check(locale + ' all terrain chips removed', await selectedCount.innerText(), '0');
    await verifyTerrainSubmission(page, start, locale + ' all empty terrain IDs removed', []);

    await page.evaluate(() => { window.scrollFilters.hold = true; });
    await toggle.check();
    await page.waitForFunction(() => !!window.scrollFilters.release);
    await journey.selectOption('4');
    await page.waitForFunction(() => window.scrollFilters.requests.some(
      entry => entry.method === 'search.feasibility' && entry.params.query.playthrough === 4));
    await page.evaluate(() => window.scrollFilters.release({ checked: true, feasible: false, reason: 'STAR_EFFECT_UNAVAILABLE' }));
    check(locale + ' stale preflight ignored', await start.isEnabled());
    check(locale + ' context preserves filter', await toggle.isChecked());
    await page.evaluate(() => { window.scrollFilters.absence = true; });
    await journey.selectOption('1');
    await page.getByText(t('当前绘卷类型和稀有度无法生成星号词条。'), { exact: true }).waitFor();
    check(locale + ' checked absence blocks search', await start.isDisabled());
    check(locale + ' checked absence preserves filter', await toggle.isChecked());
    await page.evaluate(() => { window.scrollFilters.absence = false; });

    for (const [view, ng, extra, typeLabel, tierLabel, help] of [
      ['ng4', 4, false, '四周目 · 普通战绘卷', null, '四周目使用普通战绘卷。'],
      ['ng5-normal', 5, false, '五周目 · 战界绘卷', '普通修罗（≤20）',
        '五周目使用战界绘卷。修罗 20 层及以下属于普通修罗，第 21 层起属于深层修罗。'],
      ['ng5-deep', 5, true, '五周目 · 战界绘卷', '深层修罗（>20）',
        '五周目使用战界绘卷。修罗 20 层及以下属于普通修罗，第 21 层起属于深层修罗。'],
    ]) {
      const id = locale + '-' + view;
      const before = await requestCount(page);
      await journey.selectOption(String(ng));
      if (ng === 5) await tier.selectOption(extra ? '1' : '0');
      check(id + ' journey label', await journey.locator('option:checked').innerText(), t(typeLabel));
      check(id + ' tier visibility', await tier.count(), ng === 5 ? 1 : 0);
      if (tierLabel) check(id + ' tier label', await tier.locator('option:checked').innerText(), t(tierLabel));
      await page.getByText(t(help), { exact: true }).waitFor();
      const preflight = await lastRequest(page, 'search.feasibility', before);
      checkPayload(id + ' preflight payload',
        [preflight.query.playthrough, preflight.query.revision, preflight.query.calamity_extra,
          preflight.query.require_star_effect], [ng, 2, extra, true]);
      await start.click();
      const started = await lastRequest(page, 'search.start', before);
      checkPayload(id + ' start payload', started.query, preflight.query);
      restore ??= started;
      await card.locator('.scroll-type').getByText(t(typeLabel), { exact: true }).waitFor();
      if (tierLabel) await card.locator('.scroll-type').getByText(t(tierLabel), { exact: true }).waitFor();
      check(id + ' ordinary star only', await star.count(), 1);
      check(id + ' seventh effect rendered', await card.locator('.effect-line').count(), 7);
      const maskBits = ng === 4 ? 0 : extra ? 0x30000000 : 0x10000000;
      check(id + ' result canonical seed', await card.locator('footer strong').innerText(), String(maskBits | 42));
      const context = page.locator('.result-context');
      await context.getByText(t(typeLabel), { exact: true }).waitFor();
      const summary = page.locator('.known-id-context');
      check(id + ' preview settings type', await summary.getByText(t(typeLabel), { exact: true }).count(), 1);
      if (tierLabel) {
        check(id + ' preview settings tier', await summary.getByText(t(tierLabel), { exact: true }).count(), 1);
        check(id + ' result context tier', await context.getByText(t(tierLabel), { exact: true }).count(), 1);
      }
      await page.locator('.direct-seed input').fill('42');
      await preview.click();
      const requested = await lastRequest(page, 'candidate.preview', before);
      checkPayload(id + ' preview payload',
        [requested.playthrough, requested.revision, requested.calamity_extra, requested.seed], [ng, 2, extra, 42]);
      check(id + ' preview omits flag', Object.hasOwn(requested, 'require_star_effect'), false);
      await page.locator('.direct-seed[data-preview-state=current]').waitFor();
      await card.locator('.scroll-type').getByText(t(typeLabel), { exact: true }).waitFor();
      if (tierLabel) await card.locator('.scroll-type').getByText(t(tierLabel), { exact: true }).waitFor();
      await chip.click();
      check(id + ' filter-only edit keeps preview current', await page.locator('.direct-seed[data-preview-state=current]').count(), 1);
      await toggle.check();
      await screenshot(page, id);
    }
    for (const [label, value, reset] of [['稀有度', '5', '4'], ['绘卷修订', '1', '2']]) {
      const setting = page.getByRole('combobox', name(label));
      await setting.selectOption(value);
      check(locale + ' NG5 tier retained across ' + label, await tier.inputValue(), '1');
      check(locale + ' star retained across ' + label, await toggle.isChecked());
      await setting.selectOption(reset);
    }
    await journey.selectOption('4');
    await card.locator('.scroll-type').getByText(t('深层修罗（>20）'), { exact: true }).waitFor();
    await journey.selectOption('5');
    check(locale + ' NG5 re-entry defaults to normal', await tier.inputValue(), '0');

    const effects = page.locator('.effects-list button');
    await page.locator('.catalog-tab').first().click();

    const guidance = page.locator('.effects-list').getByRole('button',{name:/0x5A80/});
    check(locale + ' Guidance disallows primary',await guidance.getAttribute('aria-disabled'),'true');
    await guidance.focus();
    await page.keyboard.press('Enter');
    check(locale + ' Guidance keyboard rejection',await page.locator('.selected-row[data-effect-id="23168"]').count(),0);
    await page.getByRole('tab',name('恩宠')).click();
    const disabledGrace=page.locator('.grace-list').getByRole('button',{name:/0x0019/});
    check(locale + ' restricted Grace visible',await disabledGrace.getAttribute('aria-disabled'),'true');
    check(locale + ' restricted Grace reason',await page.locator('#grace-restriction-25').innerText(),
      t('该恩宠无法在当前周目下自然生成，且无法在当前稀有度下自然生成'));
    await disabledGrace.focus();
    await page.keyboard.press('Enter');
    check(locale + ' restricted Grace cannot be selected',await page.locator('.grace-chip').count(),0);
    await page.locator('.catalog-tab').first().click();
    for (const id of ['0015','0016'])
      check(locale + ' duplicates have named IDs ' + id,
        await page.locator('.effects-list').getByRole('button',{name:new RegExp('· '+id)}).count(),1);
    check(locale + ' unknown tier badge',await page.locator('.effects-list .effect-tier').first().innerText(),t('稀有层级未知'));
    await effects.first().click();
    await guidance.click();
    const primaryCount=page.getByRole('combobox',name('主词条可选数量'));
    await primaryCount.selectOption('2');
    check(locale + ' primary-count change cannot include Guidance',await primaryCount.inputValue(),'1');
    check(locale + ' Guidance stays secondary',await page.locator('.selected-effects > .selected-row[data-effect-id="23168"]').count(),1);
    await guidance.click();
    await effects.first().click();

    for (let i = 0; i < 3; i++) await effects.nth(i).click();
    check(locale + ' primary stays independent', await page.locator('.primary-group .selected-row').count(), 1);
    const secondaries = page.locator('.selected-effects > .selected-row');
    check(locale + ' secondary stays independent', await secondaries.count(), 2);
    for (const id of await secondaries.evaluateAll(rows => rows.map(row => row.dataset.effectId)))
      await page.locator(`.selected-row[data-effect-id="${id}"] select`).first().selectOption('1');
    check(locale + ' OR group reaches both secondary rows', await page.locator('.condition-group .selected-row').count(), 2);
    check(locale + ' star stays outside OR groups', await page.locator('.condition-group').getByRole('button', name('移除星号词条筛选')).count(), 0);
    await page.evaluate(() => { window.scrollFilters.manualCancel = true; });
    const before = await requestCount(page);
    await start.click();
    const submitted = await lastRequest(page, 'search.start', before);
    check(locale + ' OR wire group preserved', submitted.query.required_secondary_id_groups[0].length, 2);
    await page.locator('.search-actions button').nth(2).click();
    await lastRequest(page, 'job.cancel', before);
    const cancelled = await requestCount(page);
    await page.getByRole('button', name('下一批 →')).click();
    const resumed = await lastRequest(page, 'search.start', cancelled);
    checkPayload(locale + ' resume parameters', resumed, { ...submitted, resume_token: 'fixture-resume' });
    check(locale + ' original payload resumed', resumed.query.require_star_effect);

    for (const viewport of viewports) {
      await page.setViewportSize(viewport);
      const help = await verifySectionHelp(page);
      check(locale + ' help sections at ' + viewport.width, help.length, 5);
      check(locale + ' type and help fit at ' + viewport.width, await page.locator(
        '.scroll-type, .scroll-type-help, .star-filter-control small',
      ).evaluateAll(nodes => nodes.every(el => el.scrollWidth <= el.clientWidth + 1)));
      check(locale + ' seventh row clears next section at ' + viewport.width, await card.evaluate(article => {
        const row = article.querySelector('.effect-line:last-child');
        const followingSection = row.parentElement.nextElementSibling;
        return row.getBoundingClientRect().bottom <= followingSection.getBoundingClientRect().top + 1;
      }));
    }
    await close(page, locale);

    const partial = await open(locale, viewports[0], {
      restore: { ...plain, query: { ...plain.query, terrain_selection_ids: ['terrain:D4'] } },
    });
    const partialChip = terrainChip(partial, partialLabel);
    const partialStart = partial.getByRole('button', name('⌕ 开始搜索'));
    await partialChip.waitFor();
    await partial.locator('.catalog-tab.teal').click();
    check(locale + ' one localized partial terrain chip', await partialChip.count(), 1);
    check(locale + ' full Crucible button remains unselected after hydration',
      await terrainButton(partial, crucibleLabel).getAttribute('aria-pressed'), 'false');
    await verifyTerrainSubmission(partial, partialStart, locale + ' hydrated ID submitted without widening', ['terrain:D4']);
    await screenshot(partial, locale + '-partial-terrain-filter');
    await partialChip.click();
    check(locale + ' partial terrain chip removed', await partialChip.count(), 0);
    await verifyTerrainSubmission(partial, partialStart, locale + ' hydrated ID removed', []);
    await close(partial, locale + '-partial-terrain');
  }

  for (const [installed, capability, submitted] of [
    [false, false, null], [true, false, null], [true, true, restore], [true, false, restore],
  ]) {
    const id = 'installed=' + installed + ';capability=' + capability + ';restore=' + !!submitted;
    const page = await open('zh-CN', viewports[0], { installed, capability, restore: submitted });
    if (submitted && !capability) await page.getByText('当前搜索服务不支持星号词条筛选。', { exact: true }).waitFor();
    else await lastRequest(page, 'search.feasibility');
    const toggle = page.getByRole('checkbox', { name: '至少一个星号词条' });
    const chip = page.getByRole('button', { name: '移除星号词条筛选' });
    check(id + ' capability visibility', await toggle.count(), capability ? 1 : 0);
    check(id + ' restored chip', await chip.count(), submitted ? 1 : 0);
    if (submitted && capability) {
      check(id + ' restored checked', await toggle.isChecked());
      await page.reload();
      await dismissBetaNotice(page);
      await toggle.waitFor();
      check(id + ' reloaded checked', await toggle.isChecked());
    }
    if (submitted && !capability) {
      await page.getByText('当前搜索服务不支持星号词条筛选。', { exact: true }).waitFor();
      const start = page.getByRole('button', { name: '⌕ 开始搜索' });
      check(id + ' stale draft blocks start', await start.isDisabled());
      await chip.click();
      check(id + ' cleared draft allows start', await start.isEnabled());
    }
    await close(page, id);
  }
  check('browser runtime errors', report.failures.length, 0);
  report.pass = true;
  console.log(report.checks.length + ' Scroll Search browser checks passed');
} catch (error) {
  report.failures.push(String(error.stack || error));
  if (activePage) {
    const state = await activePage.evaluate(() => window.scrollFilters).catch(() => null);
    if (state) report.requests.push({ name: 'failed scenario', requests: state.requests, rejected: state.rejected });
    await screenshot(activePage, 'failure').catch(() => {});
  }
  throw error;
} finally {
  await browser?.close();
  await new Promise(resolve => server.close(resolve));
  await writeFile(join(output, 'pc30001-scroll-filters-receipt.json'), JSON.stringify(report, null, 2) + '\n');
}
