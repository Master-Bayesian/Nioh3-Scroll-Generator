import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';
import { verifySectionHelp } from './verify-section-help.mjs';
import { fillSearchSetting, openKnownId, openSearchSettings } from './search-page-driver.mjs';
import { arcTone, withDarkTheme } from './dark-theme.mjs';

const pickerScreenshots = process.env.NIOH3_SCROLL_PICKER_SCREENSHOTS;
const rarityTiers = {
  0x2ad6: 4, 0x1355: 1, 0xd584: 4, 0x28c4: 2, 0xdbab: 4, 0x28d1: 2, 0x97d9: 4,
  0x190a: 2, 0xecd8: 4, 0x23e8: 4, 0x5ce4: 4, 0xae5a: 4, 0x3097: 4, 0x600f: 1, 0x8b3c: 4,
};
const pickerEffects = [
  [0x2ad6, ['神宝掉落率', 'Ethereal Item Drop Rate', '神宝のドロップ率'], 4],
  [0x1355, ['灵力增加量', 'Spirit Force Charge', '霊力加算量'], 1],
  [0xd584, ['灵力增加量', 'Spirit Force Charge', '霊力加算量'], 4],
  [0x28c4, ['绝妙追杀', 'Finishing Flair', '詰めの巧み'], 1],
  [0xdbab, ['绝妙追杀', 'Finishing Flair', '詰めの巧み'], 4],
  [0x28d1, ['九十九化身持续时间延长', 'Living Artifact Duration', '九十九化身の持続時間延長'], 1],
  [0x97d9, ['九十九化身持续时间延长', 'Living Artifact Duration', '九十九化身の持続時間延長'], 4],
  [0x190a, ['阴阳术伤害', 'Onmyo Magic Damage', '陰陽術ダメージ'], 1],
  [0xecd8, ['阴阳术伤害', 'Onmyo Magic Damage', '陰陽術ダメージ'], 4],
  [0x23e8, ['刚之深奥', 'Ultimate Stamina', '剛の深奥'], 3],
  [0x5ce4, ['刚之深奥', 'Ultimate Stamina', '剛の深奥'], 4],
  [0xae5a, ['技之深奥', 'Ultimate Skill', '技の深奥'], 3],
  [0x3097, ['技之深奥', 'Ultimate Skill', '技の深奥'], 4],
  [0x600f, ['伤害反映（阴阳术术力）', 'Damage Bonus (Onmyo Magic Power)', 'ダメージ反映（陰陽術術力）'], 1],
  [0x8b3c, ['伤害反映（阴阳术术力）', 'Damage Bonus (Onmyo Magic Power)', 'ダメージ反映（陰陽術術力）'], 4],
];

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
        const picker = ${JSON.stringify(pickerEffects)};
        const columns = ['zh-CN', 'en-US', 'ja-JP'];
        const extras = [[0xf000, picker.find(([id]) => id === 0x1355)[1], 1]];
        const special = [...picker, ...extras, [0x5a80, ['极意指引', 'Guidance', '導き'], 1]];
        for (let i = 0; i < 3997; i++) {
          const entry = special[i - (3997 - special.length)];
          const [id, names, journey] = entry ?? [i, null, 1];
          effects[id] = { id, name: names?.[columns.indexOf(locale)] ?? locale + ' effect ' + id, argument: null, group: 0,
            category: 0, star: id === 14, raw_rarity_tier: id === 15 ? 255 : (${JSON.stringify(rarityTiers)}[id] ?? 2), journey_start: journey,
            scroll_special: id === 0x5a80, scroll_weights: id >= 0xf000 ? [0] : [100] };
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
      if (location.pathname === '/effect-picker') {
        const { default: React } = await import('react');
        const { createRoot } = await import('react-dom/client');
        const { EffectPicker } = await import('./EffectPicker');
        const candidates = [0x190a, 0xecd8, 0x2ad6].map(id => ({ id }));
        createRoot(document.getElementById('root')!).render(React.createElement(EffectPicker, {
          value: '4294967295', candidates, label: ({ id }) => String(id),
          scrollEffects: true, accessibleName: 'Fixture effect', onPick: () => {},
        }));
      } else {
        await import('./main');
      }
    `,
  },
  outdir: output, write: false, bundle: true, minify: true, format: 'esm', platform: 'browser',
  jsx: 'transform', jsxFactory: 'localizedElement',
  tsconfigRaw: { compilerOptions: { jsx: 'react', jsxFactory: 'localizedElement' } },
  inject: ['apps/workshop/presentation-jsx.ts'],
  loader: { '.woff2': 'dataurl' }, define: { 'process.env.NODE_ENV': '"production"' },
});
const js = bundle.outputFiles.find(file => file.path.endsWith('.js')).text;
const css = withDarkTheme(bundle.outputFiles.find(file => file.path.endsWith('.css')).text, arcTone);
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

function mockDesktop({ current, oldFavorite, progress, locale, installed, capability, restore, terrains, theme, pickerEntries, onlyPickerEffects, batch }) {
  localStorage.setItem('nioh3-ui-locale', locale);
  localStorage.setItem('nioh3-theme', theme);
  const log = (method, params) => state.requests.push({ method, params: structuredClone(params) });
  const state = window.scrollFilters = {
    installed, requests: [], rejected: [], hold: false, absence: false, manualCancel: false,
  };
  const digest = 'a'.repeat(64);
  const record = [0, 0x1e82, 0x516d, 0xe604, 0xdd82, 0xd523];
  const mask = (ng, extra) => ng === 5 ? (extra ? 4 : 2) : 1;
  const candidate = ({ playthrough = 3, rarity, level, revision, calamity_extra, masterpiece_grace_ids, include_revision_prediction }, seed = 42) => {
    const mode = mask(playthrough, calamity_extra);
    const canonical = (seed | (mode === 4 ? 0x30000000 : mode === 2 ? 0x10000000 : 0)) >>> 0;
    const effects = [
      [11, 0], [12, 0], [13, 0], [15, 0], [1, 0x840000], [16, 0x60000], [14, 0x40000],
    ].map(([effect_id, metadata], i) => ({ slot: i + 1, effect_id, metadata, value: 10, roll_percent: 80 }));
    const slots = (ids, roll = 80) => ids.map((effect_id,i) => ({
      slot:i+1,effect_id,value:10,roll_percent:effect_id===16?0:roll,
      metadata:({1:0x840000,14:0x40000,16:0x20000})[effect_id] ?? (i===0?0x4000:0)
    }));
    return {
      candidate_id: String(canonical), context_digest: digest, seed: canonical,
      playthrough, rarity, level, revision, mode_mask: mode, record_type: record[playthrough],
      initial_challenge_capacity: 5, installable: true, effects,
      ...(current && rarity===4 && revision===2 && playthrough===5 ? {
        masterpiece_grace_id:16, effects:slots([11,12,13,15,1,14],83),
        search_stage:masterpiece_grace_ids?.includes(16)?'finishing_touches':'first_clear',
        masterpiece_upgrade:{finishing_attempts:1,painting_attempts:2,painting_slot:6,
          finishing_effects:slots([11,12,13,15,14,16],93),
          effects:slots([11,12,13,15,14,17,16],93)},
      }:{}),
      ...(current && rarity===5 && playthrough===5 ? {
        effects:slots([11,12,13,15,17,16]),
        search_stage:include_revision_prediction===false?'first_clear':'revision',
        first_clear:{replacement_slot:3,effects:slots([11,12,14,15,17,16])},
        revision_prediction:{painting_attempts:1,painting_slot:6,
          effects:slots([11,12,14,15,17,18,16])},
      }:{}),
    };
  };
  const snapshot = (params, status) => ({
    job_id: String(++serial), sequence: 1, state: status, context_digest: digest, cursor: 4,
    stop_reason: status === 'completed' ? 'result_limit' : null, error: null, start_cursor: 0, elapsed_ms: 12,
    candidates: batch ? Array.from({ length: batch }, (_, i) => candidate(params.query, 101 + i)) :
      status === 'running' ? [] : [candidate(params.query)], resume_token: null,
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
    context: { context_digest: digest, game_file_version: installed ? (current ? '3.1.1.0' : '3.0.2.0') : '2.0.2.0' },
    capabilities: { ...(capability ? { star_effect_filter: true } : {}), cpu_exact_replay: true },
  });
  window.nioh = readOnly({
    handshake, restartWorker: handshake,
    searchCatalog: async (rarity, locale, options = {}) => {
      const { playthrough = 3, revision = 2, calamity_extra } = options;
      log('search.catalog', { rarity, locale, ...options });
      return {
        context_digest: digest, record_type: record[playthrough], revision, mode_mask: mask(playthrough, calamity_extra),
        ordinary_effects: [...pickerEntries.filter(([, journey]) => playthrough === 4 || journey === 1 ||
          (playthrough === 3 && journey === 3)).map(([id]) => id),
          ...(onlyPickerEffects ? [] : [11,12,13,14,15]), ...(playthrough === 5 ? [0x5a80] : [])]
          .map(effect_id => ({ effect_id, name: 'Effect ' + effect_id,
            allowed_positions: effect_id === 0x5a80 ? [2] : playthrough === 5 ? [1,3,4] : [1,2,3,4] })),
        grace_effects: [{ effect_id: 16, name: 'Grace' }],
        ...(current && (rarity===3 || (rarity===4 && revision===2)) && playthrough===5 ? {
          masterpiece_graces:[{effect_id:16,name:'Grace'},{effect_id:25,name:'Restricted Grace'}],
        }:{}),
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
      job = { ...job, sequence: 2, state: 'cancelled', stop_reason: 'cancelled', resume_token: 'fixture-resume',
        ...(batch ? { candidates: [...job.candidates, candidate(submitted.query, 101 + batch)] } : {}) };
      return job;
    },
    resolveRecommendedLevel: async () => ({ canonical_internal_levels: [200] }),
  });
  window.review = readOnly({
    // Search has no draft. Only the clean native close hint is expected here.
    setCloseReview: async params => {
      if (params?.dirty !== false || params.locale !== locale || Object.keys(params).length !== 2)
        return forbidden('setCloseReview')(params);
      state.closeHint = params;
    },
    preview: async params => {
      log('candidate.preview', params);
      if (oldFavorite && !window.scrollFilters.retried) {
        window.scrollFilters.retried = true;
        throw Error('Simulated failure on an older saved item');
      }
      return { candidate: candidate(params, params.seed), reference_id: params.retain ? 'fixture-ref' : undefined };
    },
    retain: async () => ({ reference_id: 'fixture-ref' }),
    release: async () => null, favorites: async () => oldFavorite ? [{
      seed:'897778371', rarity:4,level:190,revision:2,record_type:record[5],mode_mask:4,
      playthrough:5,calamity_extra:true,capacity:3,rules:[],enemies:[],terrainKeys:[],enemyKeys:[],
      effects:[{id:'11',name:'stale-snapshot',role:'主词条',roll:83}],
      backend:{referenceId:'old-ref',candidateId:'old-id',installable:true}
    }] : [], listFavorites: async () => [],
    update: async () => ({ phase: 'current', canApply: true }), log: async () => null,
    gameInstallation: async () => ({
      executable: 'D:/fixture/Nioh3.exe', file_version: installed ? (current ? '3.1.1.0' : '3.0.2.0') : '2.0.2.0',
      restart_required: false, compatibility: { status: 'known', features: {} },
    }),
  });
  window.operations = readOnly({
    execute: async command => {
      if(progress){
        if(command.method==='save.discover')return {saves:[{save_id:"fixture",account_id:"1",save_slot:1,summary:{playthrough:2,character_level:100}}]};
        if(command.method==='save.inventory')return {save_id:"fixture",snapshot_id:"fixture",source_sha256:"a".repeat(64),account_id:"1",empty_slots:1,entries:[],highest_played:4};
        if(command.method==='save.operations')return {operations:[]};
      }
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
  await context.addInitScript(mockDesktop, { locale, installed: true, capability: true, terrains,
    theme: 'light', pickerEntries: pickerEffects.map(([id, , journey]) => [id, journey]), ...options });
  activePage = await context.newPage();
  activePage.setDefaultTimeout(6000);
  activePage.on('pageerror', error => report.failures.push(String(error)));
  await activePage.goto(origin);
  await activePage.locator('.search-dock').waitFor();
  await dismissBetaNotice(activePage);
  check(locale + ' search reports a clean close hint',
    await activePage.evaluate(() => window.scrollFilters.closeHint?.dirty), false);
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
  if (pickerScreenshots) return;
  const path = join(output, name + '.png');
  await page.screenshot({ path, animations:"disabled" });
  report.screenshots.push(path);
}

async function verifyEffectPicker(page, locale, index, theme) {
  const list = page.locator('.effects-list');
  const prefix = locale + ' ' + theme;
  const rowFor = id => list.locator('[data-effect-id="' + id + '"]');
  const t = key => labels.get(key)?.[index] || key;
  check(prefix + ' active theme forced light', await page.locator('html').getAttribute('data-theme'), 'light');
  check(prefix + ' unknown badge omitted', await list.locator('.effect-tier').count(), 0);
  check(prefix + ' unknown label omitted', (await list.innerText()).includes(t('稀有层级未知')), false);
  for (const [id, names, journey] of pickerEffects) {
    const row = rowFor(id);
    const title = row.locator('.scroll-effect-title');
    const meta = row.locator('.scroll-effect-meta');
    const duplicate = pickerEffects.filter(candidate => candidate[1][index] === names[index]).length > 1;
    const code = id.toString(16).toUpperCase();
    check(prefix + ' exact localized title ' + code, await title.innerText(), names[index]);
    const rarity = row.locator('.scroll-effect-rarity');
    check(prefix + ' native rarity ' + code, await rarity.getAttribute('data-color'),
      ['white', 'yellow', 'blue', 'purple', 'green', 'orange'][rarityTiers[id]]);
    check(prefix + ' accessible rarity ' + code, await rarity.getAttribute('aria-label'),
      t('稀有度 · ' + ['白色', '黄色', '蓝色', '紫色', '绿色', '橙色'][rarityTiers[id]]));
    check(prefix + ' 8px rarity marker ' + code, (await rarity.boundingBox()).width, 8);
    check(prefix + ' scoped metadata ' + code, await meta.count(), Number(duplicate));
    const scope = t({ 1: '一周目起', 3: '三周目起', 4: '四周目起' }[journey]);
    if (duplicate) check(prefix + ' metadata text ' + code, await meta.innerText(), scope);
    const optionName = [names[index], scope].filter(Boolean).join(' ');
    const accessibleName = await row.getByRole('button').getAttribute('aria-label');
    check(prefix + ' accessible row name ' + code, accessibleName.slice(-optionName.length), optionName);
    const box = await row.boundingBox();
    check(prefix + ' minimum row height ' + code, box.height >= 36);
    check(prefix + ' compact row ' + code + ' (' + box.height + 'px)', box.height <= 44);
    if (id === 0xae5a)
      check(prefix + ' short duplicate fits on one line', await row.locator('.scroll-effect-meta').evaluate(el =>
        Math.abs(el.getBoundingClientRect().top - el.previousElementSibling.getBoundingClientRect().top) < 4));
  }
  check(prefix + ' right-aligned actions', await list.locator('.scroll-picker-row button').evaluateAll(buttons => {
    // Measure inside each row: the list has two columns.
    const insets = buttons.map(button =>
      button.closest('.scroll-picker-row').getBoundingClientRect().right - button.getBoundingClientRect().right);
    return Math.max(...insets) - Math.min(...insets) <= 1;
  }));
  const finder = page.getByRole('textbox', { name: t('搜索词条名称或 ID') });
  await finder.fill('0xECD8');
  check(prefix + ' ID search', await list.locator('.scroll-picker-row').count(), 1);
  check(prefix + ' a narrowed list retains the stable duplicate tag', await list.locator('.scroll-effect-meta').count(), 1);
  await finder.fill('');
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
    const card = page.locator('.result-detail article.scroll').first();
    const star = card.getByRole('img', name('星号词条'));
    const clear = page.locator('.selection').getByRole('button', name('清空全部'));
    const preview = page.locator('.direct-seed button');
    await toggle.waitFor();
    const defaults = await lastRequest(page, 'search.feasibility');
    check(locale + ' default preflight omits flag', Object.hasOwn(defaults.query, 'require_star_effect'), false);
    await fillSearchSetting(page, t('找多少张'), '1');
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
    await fillSearchSetting(page, t('找多少张'), '1');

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
      ['ng4', 4, false, '四周目 · 普通战绘卷', null, '四周目还有战界绘卷，在“周目”里选。'],
      ['ng5-normal', 5, false, '四周目 · 战界绘卷', '普通修罗（≤20）',
        '战界绘卷也属于四周目。修罗 20 层及以下属于普通修罗，第 21 层起属于深层修罗。'],
      ['ng5-deep', 5, true, '四周目 · 战界绘卷', '深层修罗（>20）',
        '战界绘卷也属于四周目。修罗 20 层及以下属于普通修罗，第 21 层起属于深层修罗。'],
    ]) {
      const id = locale + '-' + view;
      const before = await requestCount(page);
      await journey.selectOption(String(ng));
      if (ng === 5) await tier.selectOption(extra ? '1' : '0');
      check(id + ' journey label', await journey.locator('option:checked').innerText(), t(typeLabel));
      check(id + ' tier visibility', await tier.count(), ng === 5 ? 1 : 0);
      if (tierLabel) check(id + ' tier label', await tier.locator('option:checked').innerText(), t(tierLabel));
      await page.getByText(t(help), { exact: true }).waitFor();
      // Changing journey can initially request Normal before the depth change settles.
      await page.waitForFunction(({before, ng, extra}) => {
        const last = window.scrollFilters.requests.slice(before).findLast(r => r.method === 'search.feasibility');
        return last?.params.query.playthrough === ng && last.params.query.calamity_extra === extra;
      }, {before, ng, extra}, {timeout:5000});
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
      check(id + ' card omits unknown effect rarity', await card.locator('.scroll-effect-rarity').count(), 6);
      const maskBits = ng === 4 ? 0 : extra ? 0x30000000 : 0x10000000;
      check(id + ' result canonical seed', await card.locator('footer strong').innerText(), String(maskBits | 42));
      const context = page.locator('.result-context');
      await context.getByText(t(typeLabel), { exact: true }).waitFor();
      await openKnownId(page);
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
      if (ng === 5 && !extra) {
        const from = await requestCount(page);
        const direct = page.locator('.direct-seed input');
        const deep = t('深层修罗（>20）');
        await direct.fill('897778371');
        await summary.getByText(deep, { exact: true }).waitFor();
        await summary.getByText(t('层级由 ID 指定，其他设置沿用上方选择'), { exact: true }).waitFor();
        await page.locator('.result-detail').evaluate(el => {el.scrollTop = el.scrollHeight;});
        await preview.click();
        const full = await lastRequest(page, 'candidate.preview', from);
        checkPayload(id + ' encoded deep ID request', [full.seed, full.calamity_extra], [897778371, true]);
        await page.locator('.direct-seed[data-preview-state=current]').waitFor();
        await card.locator('.scroll-type').getByText(deep, { exact: true }).waitFor();
        check(id + ' encoded tier matches result', await context.getByText(deep, { exact: true }).count(), 1);
        check(id + ' encoded ID keeps search tier', await tier.inputValue(), '0');
        check(id + ' new ID reveals card header', await page.locator('.result-detail').evaluate(el => el.scrollTop), 0);
        await direct.fill('42');
        await summary.getByText(t(tierLabel), { exact: true }).waitFor();
        await page.locator('.direct-seed[data-preview-state=stale]').waitFor();
        await preview.click();
        await page.locator('.direct-seed[data-preview-state=current]').waitFor();
        await context.getByText(t(tierLabel), { exact: true }).waitFor();
        check(id + ' short ID returns to configured depth', await card.locator('footer strong').innerText(), String(0x10000000 | 42));
      }
    }
    for (const [label, value, reset] of [['稀有度', '5', '4'], ['绘卷版本', '1', '2']]) {
      const setting = page.getByRole('combobox', name(label));
      await openSearchSettings(page);
      await setting.selectOption(value);
      check(locale+' historical build avoids exchange claim '+label,await page.locator('[data-coop-sharing]').count(),0);
      check(locale + ' NG5 tier retained across ' + label, await tier.inputValue(), '1');
      check(locale + ' star retained across ' + label, await toggle.isChecked());
      await setting.selectOption(reset);
    }
    await journey.selectOption('4');
    await card.locator('.scroll-type').getByText(t('深层修罗（>20）'), { exact: true }).waitFor();
    await journey.selectOption('5');
    check(locale + ' NG5 re-entry defaults to normal', await tier.inputValue(), '0');

    const effects = page.locator('.effects-list button');
    await page.locator('.catalog-tab.sand').click();
    const unknown = page.locator('.effects-list [data-effect-id="15"]');
    await unknown.waitFor();
    check(locale + ' unknown raw tier has no dot', await unknown.locator('.scroll-effect-rarity').count(), 0);

    const guidance = page.locator('.effects-list [data-effect-id="23168"] button');
    check(locale + ' Guidance disallows primary',await guidance.getAttribute('aria-disabled'),'true');
    await guidance.focus();
    await page.keyboard.press('Enter');
    check(locale + ' Guidance keyboard rejection',await page.locator('.selected-row[data-effect-id="23168"]').count(),0);
    for (const tab of ['词条', '恩宠', '敌人']) {
      await page.getByRole('tab', name(tab)).click();
      const boxes = await page.locator('.catalog-list:visible > .catalog-row').evaluateAll(rows =>
        rows.map(row => { const { left, right, top, bottom } = row.getBoundingClientRect(); return { left, right, top, bottom }; }));
      check(locale + ' ' + tab + ' uses two columns', await page.locator('.catalog-list:visible').evaluate(list =>
        getComputedStyle(list).gridTemplateColumns.split(' ').length), 2);
      check(locale + ' ' + tab + ' rows do not overlap', boxes.filter((box, i) => boxes.slice(i + 1, i + 4).some(next =>
        box.left < next.right - 1 && next.left < box.right - 1 && box.top < next.bottom - 1 && next.top < box.bottom - 1)).length, 0);
    }
    await page.getByRole('tab',name('恩宠')).click();
    const disabledGrace=page.locator('.grace-list [aria-describedby="grace-restriction-25"]');
    check(locale + ' restricted Grace visible',await disabledGrace.getAttribute('aria-disabled'),'true');
    check(locale + ' restricted Grace reason',await page.locator('#grace-restriction-25').innerText(),
      t('该恩宠无法在当前周目下自然生成，且无法在当前稀有度下自然生成'));
    await disabledGrace.focus();
    await page.keyboard.press('Enter');
    check(locale + ' restricted Grace cannot be selected',await page.locator('.grace-chip').count(),0);
    await page.locator('.catalog-tab.sand').click();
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
    await page.locator('.search-actions .stop-search').click();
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

    const coop = await open(locale,viewports[1],{current:true,theme:index===1?'dark':'light'});
    const rarity = coop.getByRole('combobox',name('稀有度'));
    const revision = coop.getByRole('combobox',name('绘卷版本'));
    await coop.getByRole('combobox',name('周目')).selectOption('5');
    await openSearchSettings(coop);
    await revision.selectOption('2');
    await rarity.selectOption('4');
    await coop.getByRole('tab',name('恩宠')).click();
    const scope = coop.locator('[data-upgrade-only]');
    const choice = id => coop.locator('[data-grace-choice="'+id+'"] button');
    const submit = coop.getByRole('button',name('⌕ 开始搜索'));
    check(locale+' same Grace available in two stages',await choice('16').count()+await choice('masterpiece:16').count(),2);
    await choice('16').click();
    const requestsBeforeScope = await requestCount(coop);
    await scope.focus();
    await coop.keyboard.press('Space');
    check(locale+' upgrade scope toggled by keyboard',await scope.isChecked());
    check(locale+' current Grace hidden in directory',await choice('16').count(),0);
    check(locale+' current Grace selection retained',await coop.locator('.grace-chip').count(),1);
    const reachable = control => control.evaluate(el=>{
      const b=el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(b.left+b.width/2,b.top+b.height/2));
    });
    const fits = control => control.evaluate(el=>{
      const row=el.closest('details');
      return el.clientWidth >= row.clientWidth * 0.75 && el.scrollWidth<=el.clientWidth+1 &&
        el.scrollHeight<=el.clientHeight+1 && el.getBoundingClientRect().bottom<=row.getBoundingClientRect().bottom+1;
    });
    const hint = coop.locator('[data-upgrade-match] summary');
    check(locale+' directory summary fits',await fits(hint));
    check(locale+' can see target in short directory',await reachable(choice('masterpiece:16')));
    await hint.click();
    check(locale+' expanded hint fits',await fits(coop.locator('[data-grace-union]')));
    check(locale+' explains mixed Grace logic',await coop.locator('[data-grace-union]').isVisible());
    check(locale+' stages localized', (await coop.locator('[data-upgrade-match]').innerText()).includes(t('选择升级目标时，词条、星号和评分按画龙点睛后、添画前的结果筛选。普通恩宠仍按首通筛选。')));
    check(locale+' scope never starts search',await coop.evaluate(after=>window.scrollFilters.requests.slice(after).every(r=>r.method!=='search.start'),requestsBeforeScope));
    await hint.click();
    await choice('masterpiece:16').focus();
    await coop.keyboard.press('Enter');
    const mixedBefore = await requestCount(coop);
    await submit.click();
    const mixed = await lastRequest(coop,'search.start',mixedBefore);
    checkPayload(locale+' ordinary and upgraded IDs coexist',[mixed.query.grace_effect_ids,mixed.query.masterpiece_grace_ids],[[16],[16]]);
    const article = coop.locator('.result-detail article').first();
    const stageButton = stage => article.locator('button[data-stage="'+stage+'"]');
    const effectIds = () => article.locator('[data-effect-id]').evaluateAll(rows=>rows.map(row=>Number(row.dataset.effectId)));
    await stageButton('finishing_touches').waitFor();
    check(locale+' targeted R4 opens on Finishing Touches',await article.getAttribute('data-scroll-stage'),'finishing_touches');
    checkPayload(locale+' only six effects before Revision',await effectIds(),[11,12,13,15,14,16]);
    check(locale+' upgraded roll used',(await article.locator('.effect-line strong').first().innerText()).includes('93'));
    check(locale+' stages fit the scroll',await article.locator('.masterpiece-stages').evaluate(h=>{
      const box=h.getBoundingClientRect();
      return [...h.querySelectorAll('button')].every(b=>b.scrollWidth<=b.clientWidth+1 && b.getBoundingClientRect().right<=box.right+1);
    }));
    await screenshot(coop,locale+'-masterpiece-finished');
    await stageButton('first_clear').click();
    checkPayload(locale+' original green scroll after reveal',await effectIds(),[11,12,13,15,1,14]);
    check(locale+' one switch turns every card',(await coop.locator('.result-deck article[data-scroll-stage]').evaluateAll(cards=>[...new Set(cards.map(c=>c.dataset.scrollStage))])).join(),'first_clear');
    const goal = coop.locator('.result-detail [data-masterpiece-goal="16"]').first();
    await goal.waitFor();
    check(locale+' rendered from candidate target', (await goal.innerText()).includes(locale+' effect 16'));
    check(locale+' goal label localized', (await goal.innerText()).includes(t('画龙点睛目标')));
    check(locale+' scrolling leaves directory toggle accessible',await reachable(scope.locator('..')));
    await screenshot(coop, locale+'-masterpiece-mixed');
    await scope.uncheck();
    const pre = await requestCount(coop);
    await choice('16').click();
    check(locale+' ordinary selection removed',await choice('16').getAttribute('aria-pressed'),'false');
    await coop.waitForFunction(after=>window.scrollFilters.requests.slice(after).some(request=>
      request.method==='search.feasibility' && !request.params.query.grace_effect_ids.length &&
      request.params.query.masterpiece_grace_ids?.[0]===16),pre);
    const exact = await lastRequest(coop,'search.feasibility',pre);
    checkPayload(locale+' preflight checks just target', [exact.query.grace_effect_ids,exact.query.masterpiece_grace_ids],[[],[16]]);
    await coop.evaluate(()=>{window.scrollFilters.manualCancel=true;});
    await submit.click();
    const targeted = await lastRequest(coop,'search.start',pre);
    checkPayload(locale+' start uses target preflight',targeted.query,exact.query);
    await coop.locator('.search-actions .stop-search').click();
    await lastRequest(coop,'job.cancel',pre);
    const restart = await requestCount(coop);
    await coop.getByRole('button',name('下一批 →')).click();
    checkPayload(locale+' resume targets retained',await lastRequest(coop,'search.start',restart),{...targeted,resume_token:'fixture-resume'});
    await coop.evaluate(()=>{window.scrollFilters.manualCancel=false;});
    await openKnownId(coop);
    await coop.locator('.direct-seed input').fill('42');
    await coop.locator('.direct-seed button').click();
    const manual = await lastRequest(coop,'candidate.preview',restart);
    check(locale+' ID entry omits target',Object.hasOwn(manual,'masterpiece_grace_ids'),false);
    await coop.locator('.direct-seed[data-preview-state=current]').waitFor();
    check(locale+' ID uses first clear',await article.getAttribute('data-scroll-stage'),'first_clear');
    await stageButton('finishing_touches').click();
    checkPayload(locale+' ID can inspect Finishing Touches',await effectIds(),[11,12,13,15,14,16]);
    const switchStage = stageButton('revision');
    await switchStage.click();
    checkPayload(locale+' Revision adds only one effect before Grace',await effectIds(),[11,12,13,15,14,17,16]);
    check(locale+' projection toggles without changing R4',await switchStage.getAttribute('aria-pressed'),'true');
    check(locale+' clear and painting counts shown', (await switchStage.getAttribute('title')).includes('2'));
    await screenshot(coop, locale+'-masterpiece-prediction');
    await coop.locator('.result-cart-actions .cart-toggle').click();
    await coop.locator('.result-cart-actions .compare-button').click();
    await coop.locator('.cart-review [data-coop-sharing="r4"]').waitFor();
    check(locale+' projection keeps R4 original in cart',await coop.locator('.cart-review [data-coop-sharing="r5"]').count(),0);
    await screenshot(coop,locale+'-masterpiece-review');
    await coop.keyboard.press('Escape');
    await coop.locator('.cart-review').waitFor({state:'hidden'});
    await scope.check();
    await openSearchSettings(coop);
    await revision.selectOption('1');
    check(locale+' no targets in older R4 revision',await scope.count(),0);
    await revision.selectOption('2');
    check(locale+' changing pools resets directory',await scope.isChecked(),false);
    await rarity.selectOption('3');
    await scope.check();
    await hint.click();
    check(locale+' R3 only predicts the Grace', (await coop.locator('[data-upgrade-match]').innerText()).includes(t('升级目标只筛恩宠。词条、星号和评分按首通结果筛选。')));
    await rarity.selectOption('5');
    const r5Guide = coop.locator('.grace-list [data-coop-sharing="r5"] summary');
    await r5Guide.waitFor();
    check(locale+' R5 hint fits',await fits(r5Guide));
    check(locale+' local R5 choice in view',await reachable(choice('16')));
    await r5Guide.click();
    await coop.locator('.grace-list [data-coop-route]').waitFor();
    check(locale+' R5 sharing guidance localized',(await coop.locator('.grace-list [data-coop-route]').innerText()).includes(t('想分享给队友，可选新版绘卷，在 R4 恩宠中勾选“只看升级目标”。')));
    await r5Guide.click();
    const r5start = await requestCount(coop);
    await submit.click();
    const ordinary = await lastRequest(coop,'search.start',r5start);
    check(locale+' local R5 search remains available',ordinary.query.rarity,5);
    check(locale+' R5 never inherits target filter',Object.hasOwn(ordinary.query,'masterpiece_grace_ids'),false);
    await coop.locator('.result-detail article.rarity-5').first().waitFor();
    checkPayload(locale+' R5 painted view uses reveal',await effectIds(),[11,12,14,15,17,18,16]);
    const revealMark = article.locator('[data-first-clear-slot="3"]');
    check(locale+' replacement explains the initial effect',(await revealMark.getAttribute('title')).includes(locale+' effect 13'));
    await article.locator('.masterpiece-heading button').click();
    checkPayload(locale+' R5 six revealed slots',await effectIds(),[11,12,14,15,17,16]);
    check(locale+' revealed slot labelled',await revealMark.innerText(),t('首通'));
    await screenshot(coop,locale+'-r5-reveal');
    await article.locator('.masterpiece-heading button').click();
    await screenshot(coop,locale+'-masterpiece-r5-guide');
    await coop.locator('.result-cart-actions .cart-toggle').click();
    await coop.locator('.result-cart-actions .compare-button').click();
    await coop.locator('.cart-review [data-coop-sharing="r5"]').waitFor();
    await coop.locator('.cart-review [data-first-clear-advice]').waitFor();
    await close(coop,locale+'-masterpiece');

    const old = await open(locale,viewports[1],{current:true,oldFavorite:true,theme:index===1?'dark':'light'});
    await old.locator('.search-page[data-search-ready=true]').waitFor();
    await old.getByRole('button', name('收藏夹')).click();
    const historical = old.locator('.favorite-card');
    await old.locator('[data-favorite-preview="unavailable"]').waitFor();
    check(locale + ' old preview failure hides cached effects',await historical.locator('article').count(),0);
    check(locale + ' old preview failure removes add',await historical.getByRole('button',name('加入购物车')).count(),0);
    await historical.getByRole('button',name('重试')).click();
    await old.locator('[data-favorite-preview="refreshed"]').waitFor();
    check(locale + ' old preview restored the exact ID',await historical.locator('footer strong').innerText(),'897778371');
    check(locale + ' old preview makes three views available',await historical.locator('[data-stage]').count(),3);
    check(locale + ' old preview never uses stale text',(await historical.innerText()).includes('stale-snapshot'),false);
    check(locale + ' re-preview never retains a transfer',await old.evaluate(()=>window.scrollFilters.requests
      .filter(r=>r.method==='candidate.preview').every(r=>r.params.retain===false)),true);
    await historical.locator('[data-stage="finishing_touches"]').click();
    check(locale + ' rebuilt favorite has six effects',await historical.locator('[data-effect-id]').count(),6);
    await screenshot(old,locale+'-favorite-replay');
    await close(old,locale+'-favorite-replay');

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

  for (const theme of ['light', 'dark']) {
    for (const [index, locale] of locales.entries()) {
      const page = await open(locale, viewports[0], { theme, onlyPickerEffects: true });
      const t = key => labels.get(key)?.[index] || key;
      await page.locator('.catalog-tab.sand').click();
      for (const id of [0x1355, 0x28c4, 0x28d1]) {
        const row = page.locator('.effects-list [data-effect-id="' + id + '"]');
        await row.waitFor();
        check(locale + ' confirmed single name in NG3 ' + id.toString(16), await row.locator('.scroll-effect-meta').count(), 0);
      }
      await page.getByRole('combobox', { name: t('周目'), exact: true }).selectOption('4');
      await page.locator('.effects-list [data-effect-id="10966"]').waitFor();
      await verifyEffectPicker(page, locale, index, theme);
      await page.locator('.effects-list [data-effect-id="6410"] button').click();
      check(locale + ' selected duplicate metadata', await page.locator('.selected-row .scroll-effect-meta').innerText(), t('一周目起'));
      await page.locator('.effects-list [data-effect-id="6410"] button').click();
      if (pickerScreenshots && locale === 'zh-CN') {
        const path = join(pickerScreenshots, 'scroll-picker-' + theme + '.png');
        await page.screenshot({ path, animations: 'disabled' });
        report.screenshots.push(path);
      }
      if (theme === 'light') {
        await page.goto(origin + '/effect-picker');
        await page.getByRole('combobox', { name: 'Fixture effect' }).click();
        const duplicateName = [pickerEffects.find(([id]) => id === 0x190a)[1][index], '·', t('一周目起'), t('稀有度 · 蓝色')].join(' ');
        const singletonName = [pickerEffects.find(([id]) => id === 0x2ad6)[1][index], t('四周目起'), t('稀有度 · 绿色')].join(' ');
        check(locale + ' duplicate EffectPicker option accessible name',
          await page.getByRole('option', { name: duplicateName, exact: true }).count(), 1);
        check(locale + ' singleton EffectPicker option accessible name',
          await page.getByRole('option', { name: singletonName, exact: true }).count(), 1);
      }
      await close(page, locale + ' ' + theme + ' picker');
    }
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
  {
    const page=await open("zh-CN",viewports[0],{progress:true});
    const journey=page.getByRole("combobox",{name:"周目",exact:true});
    if(await journey.inputValue()!=="4") await page.locator('input[type="radio"]').last().check();
    await page.waitForFunction(()=>document.querySelector('input[aria-label="绘卷等级"]')?.value==="190");
    check("inventory overrides summary",await journey.inputValue(),"4");
    await journey.selectOption("2");
    await page.locator(".selection > header button").last().click();
    await page.waitForFunction(()=>document.querySelector('input[aria-label="绘卷等级"]')?.value==="190");
    check("explicit reset follows",await journey.inputValue(),"4");
    await close(page,"follow-selected-save");
  }
  {
    // Removing a preview keeps the player's place, also while the search still adds cards.
    const page = await open('zh-CN', viewports[0], { batch: 6 });
    const button = name => page.getByRole('button', { name, exact: true });
    const at = async () => [await page.locator('.result-detail article.scroll footer strong').innerText(),
      await page.getByRole('spinbutton', { name: '跳转到第几张' }).inputValue(),
      (await page.locator('.result-pane > header h2 small').innerText())];
    await page.evaluate(() => { window.scrollFilters.manualCancel = true; });
    await button('⌕ 开始搜索').click();
    await page.locator('.result-detail article.scroll').waitFor();
    await page.getByRole('spinbutton', { name: '跳转到第几张' }).fill('4');
    const [viewed] = await at();
    await button('下一张绘卷').click();
    const [following] = await at();
    await button('上一张绘卷').click();
    await button('移除预览').click();
    checkPayload('removing a preview shows the next card in its place', await at(), [following, '4', '5 张']);
    await screenshot(page, 'preview-removed');
    // Two polls of the running search list the removed card again.
    await page.waitForTimeout(400);
    checkPayload('a running search does not bring a removed card back', await at(), [following, '4', '5 张']);
    await page.getByRole('spinbutton', { name: '跳转到第几张' }).fill('5');
    await button('移除预览').click();
    checkPayload('removing the last card shows the new last one', await at(), [following, '4', '4 张']);
    await button('多选移除').click();
    await page.locator('.preview-management input').nth(0).check();
    await page.locator('.preview-management input').nth(1).check();
    await page.locator('.preview-management > button').click();
    checkPayload('removing other cards keeps the viewed one', await at(), [following, '2', '2 张']);
    await button('停止搜索').click();
    await page.waitForFunction(() => document.querySelector('.result-pane > header h2 small')?.textContent === '3 张');
    checkPayload('a card found later still arrives', await at(), [following, '2', '3 张']);
    check('the removed card stays out', viewed !== following && !(await page.locator('.result-deck').innerText()).includes(viewed));
    await button('清空预览').click();
    check('clearing leaves no card', await page.locator('.result-deck').count(), 0);
    check('clearing is not reported as a search without results', await page.locator('.no-results').count(), 0);
    await button('⌕ 开始搜索').click();
    await page.waitForFunction(() => document.querySelector('.result-pane > header h2 small')?.textContent === '6 张');
    check('a new search lists every card again', (await at())[1], '1');
    await close(page, 'preview-removal');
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
