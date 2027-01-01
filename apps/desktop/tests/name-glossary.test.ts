import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';

const root = new URL('../../../docs/glossary/', import.meta.url);
const read = (path: string) => readFileSync(new URL(path, root), 'utf8');
const rows = read('names.csv').trim().split('\n').slice(1)
  .map(line => [...line.matchAll(/(?:^|,)(?:"((?:[^"]|"")*)"|([^,]*))/g)].map(cell => cell[1]?.replaceAll('""', '"') ?? cell[2]));

test('a split English spelling finds the martial art in all three languages', () => {
  const found = rows.find(row => row[6] === 'kick slash')!;
  assert.deepEqual(found.slice(0, 6), ['martial-arts', '忍刀', 'Ninja Swords', '扫踢', 'Kickslash', '薙ぎ蹴り']);
  assert.match(read('martial-arts.md'), /\| 扫踢 \| Kickslash \(kick slash\) \| 薙ぎ蹴り \|/);
});

test('every row has three plain names and appears on its page', () => {
  const counts = new Map<string, number>();
  for (const row of rows) {
    assert.equal(row.length, 7, row.join());
    assert.ok(row.slice(3, 6).every(name => name && !/\^[0-9A-F]{2}|~|dummy|ダミー/i.test(name)), row.join());
    counts.set(row[0], (counts.get(row[0]) ?? 0) + 1);
  }
  const pages = readdirSync(root).filter(name => name.endsWith('.md') && name !== 'README.md');
  assert.deepEqual(pages.map(name => name.slice(0, -3)).sort(), [...counts.keys()].sort());
  for (const page of pages) {
    const listed = read(page).split('\n').filter(line => /^\| (?!中文 |---)/.test(line)).length;
    assert.equal(listed, counts.get(page.slice(0, -3)), page);
  }
});

test('names shown in the app match the glossary', () => {
  const known = new Set(rows.map(row => row.slice(3, 6).join('|')));
  const books = JSON.parse(read('../../crates/nioh3-protected/data/collections_catalog_v311.json')).wraiths as { name: { zh: string, en: string, ja: string } }[];
  for (const { name } of books) assert.ok(known.has([name.zh, name.en, name.ja].join('|')), name.zh);
});
