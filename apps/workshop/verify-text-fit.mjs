// Text-fit acceptance: every page and populated state of the web build, in each
// locale, at the minimum and a common window size. Fails when text is clipped,
// escapes its box, overlaps other text, or a select hides its chosen option.
// Fixture-only: no game, save or native host.
import {chromium} from 'playwright';
import {pathToFileURL} from 'node:url';
import path from 'node:path';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {detectTextFit as detect} from './text-fit-detect.mjs';
import {selectedLocales, workshopBundle} from '../../tools/ci/workshop-bundle.mjs';

const root = path.resolve(import.meta.dirname, '../..');
const bundle = workshopBundle(root);
const url = pathToFileURL(bundle).href;
const locales = selectedLocales(['zh-CN', 'en-US', 'ja-JP']);
const output = path.resolve(process.env.NIOH3_CI_TASK_OUTPUT || 'deliverables/frontend-v2/text-fit');
await mkdir(output, {recursive: true});

async function waitSettled(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function waitForEditorReady(page) {
  await page.locator('.editor-work').first().waitFor({state: 'visible'});
  await waitSettled(page);
  // Wait for section summary count to stabilize across two animation frames.
  await page.evaluate(async () => {
    let previous = -1;
    for (let i = 0; i < 20; i++) {
      const count = document.querySelectorAll('.editor-work details:not(details details) > summary').length;
      if (count === previous && i >= 1) return;
      previous = count;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    }
  });
}

const states = [
  ['search', async () => {}],
  ['search-conditions', async p => {
    await p.locator('.search-page button', {hasText: /^.?(敌人|Enemy|敵)/}).first().click();
    const en = p.locator('.enemy-list .catalog-row button');
    await en.first().waitFor({state: 'visible'});
    for (let i = 0; i < 3; i++) {
      if (i < await en.count()) await en.nth(i).click();
    }
    await p.locator('.search-page button', {hasText: /特殊规则|Special rules|特殊ルール/}).first().click();
    await p.locator('.rule-category').first().waitFor({state: 'visible'});
    for (let i = 0; i < 4; i++) {
      const c = p.locator('.rule-category').nth(i);
      await c.click();
      const firstPickerButton = p.locator('.rule-picker button').first();
      await firstPickerButton.waitFor({state: 'visible', timeout: 2000}).catch(() => {});
      if (await firstPickerButton.count() > 0 && await firstPickerButton.isVisible()) {
        await firstPickerButton.click();
      }
      await c.click();
    }
    // Exercise both the category value and individual variant selects in every locale.
    const category = p.locator('.rule-tree > div').filter({
      has: p.locator('.rule-category', {hasText: /属性伤害与异常状态累积增加|Elemental damage and status accumulation|属性ダメージ・状態異常蓄積増加/i}),
    });
    await category.locator('.rule-category').click();
    await category.locator('.rule-picker select').nth(1).waitFor({state: 'visible'});
    await category.locator('.rule-picker button').first().click();
    await waitSettled(p);
    await p.locator('.selected-body').first().evaluate(e => { e.scrollTop = e.scrollHeight; });
  }],
  ...[0, 1, 2, 3, 4].map(i => [`editor-section-${i}`, async p => {
    await p.locator('nav.nav > button').nth(1).click();
    await waitForEditorReady(p);
    const s = p.locator('.editor-work details:not(details details) > summary');
    if (i >= await s.count()) return false;
    const summary = s.nth(i);
    const details = summary.locator('..');
    if (await details.getAttribute('open') === null) await summary.click();
    await details.evaluate(el => new Promise(resolve => {
      if (el.hasAttribute('open')) { resolve(); return; }
      const observer = new MutationObserver(() => {
        if (el.hasAttribute('open')) { observer.disconnect(); resolve(); }
      });
      observer.observe(el, {attributes: true, attributeFilter: ['open']});
      setTimeout(() => { observer.disconnect(); resolve(); }, 1000);
    }));
    await waitSettled(p);
  }]),
  ['favorites', async p => {
    await p.locator('nav.nav > button').nth(3).click();
    await waitSettled(p);
  }],
];

const cells = [];
for (const [w, h] of [[1100, 740], [1600, 1000]]) {
  for (const locale of locales) {
    for (const [name, run] of states) {
      cells.push({w, h, locale, name, run});
    }
  }
}

const concurrency = Math.max(1, Math.min(4, Number(process.env.NIOH3_TEXT_FIT_CONCURRENCY || 2)));
const browser = await chromium.launch();
const orderedResults = new Array(cells.length);
let nextIndex = 0;
let completed = false;
try {
  async function worker() {
    while (true) {
      const idx = nextIndex++;
      if (idx >= cells.length) return;
      const {w, h, locale, name, run} = cells[idx];
      const context = await browser.newContext({viewport: {width: w, height: h}});
      try {
        await context.addInitScript(l => { localStorage.setItem('nioh3-ui-locale', l); }, locale);
        const page = await context.newPage();
        await page.goto(url, {waitUntil: 'domcontentloaded'});
        await page.locator('nav.nav > button').first().waitFor({state: 'visible'});
        await page.locator('.search-page').first().waitFor({state: 'visible'});
        await waitSettled(page);
        const applicable = (await run(page)) !== false;
        const cellFailures = [];
        if (applicable) {
          await waitSettled(page);
          for (const f of await page.evaluate(detect)) {
            cellFailures.push(`${w}x${h} ${locale} ${name}: ${f.k} "${f.txt ?? ''}" ${f.at ?? ''}`);
          }
        }
        orderedResults[idx] = {
          entry: {viewport: {width: w, height: h}, locale, state: name, status: applicable ? 'Checked' : 'NotApplicable'},
          failures: cellFailures,
        };
      } finally {
        await context.close();
      }
    }
  }
  await Promise.all(Array.from({length: Math.min(concurrency, cells.length)}, () => worker()));
  completed = orderedResults.every(Boolean);
} finally {
  await browser.close();
  const cases = orderedResults.filter(Boolean).map(r => r.entry);
  const failures = orderedResults.filter(Boolean).flatMap(r => r.failures);
  await writeFile(
    path.join(output, 'text-fit.json'),
    JSON.stringify({
      pass: completed && failures.length === 0,
      boundary: 'Production web fixture only; no native/game/save access',
      locales,
      cases,
      failures,
      source: {bundleSha256: createHash('sha256').update(await readFile(bundle)).digest('hex')},
    }, null, 2) + '\n',
  );
  if (failures.length) {
    console.error(failures.join('\n'));
    process.exitCode = 1;
  }
}
if (!process.exitCode) console.log('Text fits in every checked page, state, locale and size');
