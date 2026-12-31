import { test } from 'node:test';
import assert from 'node:assert/strict';
import catalog from '../../workshop/item-names.json';
import newNames from '../../workshop/item-names-v311.json';
import ui from '../../workshop/ui-locales.json';
import yokai from '../../../test_fixtures/soul_core_yokai.json';

type Core = { placeholder?: boolean; 'zh-CN'?: string; 'en-US'?: string; 'ja-JP'?: string };
const cores = yokai.cores as Record<string, Core>;
const items = catalog.items as Record<string, string[]>;

test('every real soul core carries the name the game builds from its yokai ({}的魂核)', () => {
  const real = Object.entries(cores).filter(([, core]) => !core.placeholder);
  assert.equal(real.length, 84);
  for (const [id, core] of real) {
    assert.deepEqual(items[id], [core['zh-CN'] + '的魂核', '魂核', '', '魂核'], id);
    assert.ok(core['en-US'] && core['ja-JP'], id);
  }
});

test('placeholder soul cores stay unnamed and therefore hidden', () => {
  for (const [id, core] of Object.entries(cores)) if (core.placeholder) assert.equal(items[id]?.[0] ?? '', '', id);
});

test('0x3336 is the Hell Wind jailer core and Sudama keeps its own item and translations', () => {
  assert.equal(items['13110'][0], '狱卒鬼（业风）的魂核');
  assert.equal(items['48491'][0], '魑魅的魂核');
  assert.deepEqual((ui.ui as Record<string, string[]>)['魑魅的魂核'], ['Sudama Soul Core', '魑魅の魂代']);
});

test('items first seen in PC 3.x show the game name in every language and stay out of the add list', async () => {
  const { ADD_CATALOG, itemCatalog } = await import('../../workshop/equipment-facets');
  const { localizeName, setUiLocale } = await import('../../workshop/presentation');
  const added = Object.entries((newNames as { items: Record<string, string[]> }).items);
  const addable = new Set(ADD_CATALOG.map(item => item.id));
  assert.equal(added.length, 307);
  for (const [id, names] of added) {
    assert.ok(names.length === 3 && names.every(name => name && !/UNUSED|DUMMY|ダミー|[{}^]/i.test(name)), id);
    assert.equal(items[id]?.[0] ?? '', '', id + ' already has a name');
    assert.equal(itemCatalog[id][0], names[0], id);
    assert.ok(!addable.has(Number(id)), id);
  }
  try {
    setUiLocale('en-US');
    assert.equal(localizeName(itemCatalog[39377][0]), 'Inoue Style Hand Cannon');
    assert.equal(localizeName(itemCatalog[45210][0]), 'Deathblade Demon Soul Core');
  } finally {
    setUiLocale('zh-CN');
  }
});
