// Build docs/glossary from the installed game's own Chinese, English and Japanese text.
// Usage: node tools/export_name_glossary.mjs <Nioh 3 folder> [output folder]
// Reads two archives of PC 3.1.1.0. Never opens a save or the running game.
import {createHash} from 'node:crypto';
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {inflateSync} from 'node:zlib';

const EXE_SHA256 = '0c72e515813d2da37f52497d124803a3172e9d3b2829075795505c81c40a5f06';
const [game, output = join(dirname(fileURLToPath(import.meta.url)), '../docs/glossary')] = process.argv.slice(2);
if (!game) throw new Error('Expected the Nioh 3 installation folder');
const exe = createHash('sha256').update(readFileSync(join(game, 'Nioh3.exe'))).digest('hex');
if (exe !== EXE_SHA256) throw new Error(`Expected the PC 3.1.1.0 executable, found ${exe}`);

class Archive {
  constructor(number) {
    this.data = readFileSync(join(game, 'archive', `archive_${String(number).padStart(2, '0')}.bin`));
  }
  member(index) {
    const field = offset => Number(this.data.readBigUInt64LE(32 + index * 32 + offset));
    const [start, length, stored, packed] = [0, 8, 16, 24].map(field);
    const source = this.data.subarray(start, start + stored);
    if (!packed) return source;
    const parts = [];
    for (let at = 0, total = 0; total < length;) {
      const word = source.readUInt32LE(at);
      const end = at + 4 + (word & 0x7fff);
      const block = source.subarray(at + 4, end);
      parts.push(word & 0x8000 ? inflateSync(block) : block);
      total += parts.at(-1).length;
      at = (end + 15) & ~15;
    }
    return Buffer.concat(parts);
  }
  rows(index, width) {
    const bytes = this.member(index);
    if (bytes.readUInt32LE(0) !== 0x20042200 || bytes.length < 8 + bytes.readUInt32LE(4) * width) {
      throw new Error(`Unexpected layout in table ${index}`);
    }
    return Array.from({length: bytes.readUInt32LE(4)}, (_, i) => bytes.subarray(8 + i * width, 8 + (i + 1) * width));
  }
}

const params = new Archive(3);
const messages = new Archive(17);
// Each group lists the Chinese, English and Japanese member holding the same text IDs.
const NAME_BUNDLES = [[571, 70, 395], [866, 882, 321], [504, 757, 678], [611, 893, 158], [25, 677, 546], [256, 736, 839],
  [177, 30, 198], [297, 723, 220], [644, 218, 712], [861, 439, 856], [441, 144, 55]];
const PLACES = [131, 483, 891];
const MISSIONS = [425, 7, 725];
const STATUS = [376, 170, 14];
const TITLES = [248, 769, 636];
const INTERFACE = [[357, 190, 285], [163, 714, 776], [96, 345, 523], [629, 527, 491], [514, 784, 679], [403, 865, 578], [140, 543, 23], [95, 458, 770]];

const clean = text => text
  .replace(/\^FF~RUBY,[^~]*~/g, '')
  .replace(/\^[0-9A-F]{2}~[^~^]*~/g, '')
  .trim();
function readTexts(index) {
  const out = new Map();
  const bytes = messages.member(index);
  for (let at = 0; at < bytes.length;) {
    const count = bytes.readUInt32LE(at + 4);
    out.set(bytes.readUInt32LE(at), clean(bytes.toString('utf16le', at + 8, at + 6 + 2 * count)));
    at += 8 + 2 * count;
  }
  return out;
}
function readGroup(members) {
  const [zh, en, ja] = members.map(readTexts);
  if (zh.size !== en.size || zh.size !== ja.size) throw new Error(`Text groups differ: ${members}`);
  return new Map([...zh].map(([id, text]) => [id, [text, en.get(id) ?? '', ja.get(id) ?? '']]));
}
const names = new Map(NAME_BUNDLES.flatMap(members => [...readGroup(members)]));

const unused = /dummy|ダミー|unused|未使用|^test\b|备用/i;
const usable = name => !!name && name.every(Boolean) && !name.some(text => unused.test(text));
const named = id => { const name = names.get(id); return usable(name) ? name : null; };
const fill = (template, value) => template.map((text, i) => text.replace('{}', value[i]));
const entries = [];
const seen = new Set();
function add(category, group, name) {
  if (!usable(name)) return;
  const flat = name.map(text => text.replace(/\s*\n\s*/g, ' ').replace(/　/g, ' '));
  const key = [category, group[0], ...flat].join('\t');
  if (seen.has(key)) return;
  seen.add(key);
  entries.push({category, group, name: flat});
}

// Martial arts and skills. Later ranks repeat the first name with a number.
const WEAPONS = [['刀', 'Swords', '刀'], ['忍刀', 'Ninja Swords', '忍刀'], ['双刀', 'Dual Swords', '二刀'], ['忍双刀', 'Dual Ninja Swords', '忍二刀'],
  ['枪', 'Spears', '槍'], ['斧', 'Axes', '斧'], ['锁镰', 'Kusarigama', '鎖鎌'], ['大太刀', 'Odachi', '大太刀'], ['旋棍', 'Tonfa', '旋棍'],
  ['手斧', 'Hatchets', '手斧'], ['薙刀镰', 'Switchglaives', '薙刀鎌'], ['机关棍', 'Splitstaves', '仕込棍'], ['手甲', 'Cestuses', '手甲'],
  ['手甲钩', 'Talons', '手甲鉤'], ['盾矛（武士）', 'Hoko & Shields (Samurai)', '鉾盾（サムライ）'], ['盾矛（忍者）', 'Hoko & Shields (Ninja)', '鉾盾（ニンジャ）']];
const SKILL_GROUPS = new Map([[21, ['武士', 'Samurai', 'サムライ']], [22, ['忍者', 'Ninja', 'ニンジャ']], [23, ['共通', 'Common', '共通']],
  [26, ['守护灵技', 'Guardian Spirit Skills', '守護霊技']], [255, ['妖怪招式', 'Yokai attacks', '妖怪の技']]]);
const skillRows = new Map(params.rows(1094, 148).map(row => [row.readUInt16LE(0), row]));
function skillName(id, relation) {
  const row = skillRows.get(id);
  const direct = named(row.readUInt32LE(0x0c));
  if (direct) return direct;
  const parent = skillRows.get(relation.readUInt16LE(0x24));
  const base = parent && named(parent.readUInt32LE(0x0c));
  const variant = named(row.readUInt32LE(0x28));
  return base && variant ? [`${base[0]}（${variant[0]}）`, `${base[1]} (${variant[1]})`, `${base[2]}（${variant[2]}）`] : null;
}
for (const relation of params.rows(351, 196)) {
  const family = relation[0xac];
  const name = skillName(relation.readUInt16LE(0x18), relation);
  if (!name || /[ 　][贰叁肆伍]$/.test(name[0]) && / [IV]+$/.test(name[1])) continue;
  if (WEAPONS[family]) add('martial-arts', WEAPONS[family], name);
  else if (SKILL_GROUPS.has(family)) add('skills', SKILL_GROUPS.get(family), name);
}

// Items, soul cores and the yokai they belong to.
const yokai = new Map(params.rows(216, 84).map(row => [row.readUInt16LE(12), named(row.readUInt32LE(16))]));
const talismans = new Map(params.rows(216, 84).map(row => [row.readUInt32LE(24), named(row.readUInt32LE(16))]));
const WEAPON_TYPES = new Map([[0x1909, 0], [0x5fff, 1], [0x6e73, 2], [0x5455, 3], [0x5095, 4], [0x1c17, 5], [0x2d3f, 6], [0x72b1, 7], [0x5e1b, 8],
  [0x027c, 9], [0x0d2f, 10], [0x17d6, 11], [0x04e6, 12], [0x2552, 13], [0x1302, 14], [0x33c9, 15]].map(([key, i]) => [key, WEAPONS[i]]));
const RANGED = new Map([[0xe9ee, ['弓', 'Bows', '弓']], [0xc048, ['火枪', 'Rifles', '銃']], [0xc745, ['大炮', 'Hand Cannons', '大筒']]]);
const ARMOR = new Map([[0x0df9, ['头部', 'Head', '頭']], [0x2b2f, ['身体', 'Body', '胴']], [0x07b7, ['手臂', 'Arms', '腕']],
  [0x403b, ['膝部', 'Waist', '膝']], [0x09a9, ['腿部', 'Legs', '足']], [0x2d32, ['饰品', 'Accessories', '装飾品']]]);
const BOOKS = new Map([[10, ['武技书', 'Martial arts books', '武技の書']], [11, ['锻造书', 'Smithing texts', '鍛造の書']],
  [12, ['武技指南书', 'Martial Arts Handbooks', '武技指南書']], [13, ['忍术指南书', 'Ninjutsu Handbooks', '忍術指南書']],
  [14, ['忍术阴阳术书', 'Ninjutsu and Onmyo books', '忍術・陰陽術の書']], [16, ['技能书', 'Skill books', 'スキルの書']]]);
const SUPPLIES = new Map([[4, ['消耗品', 'Consumables', '消費アイテム']], [5, ['材料', 'Materials', '素材']], [6, ['贵重品与其他', 'Key items and other', '貴重品・その他']],
  [8, ['弹药', 'Ammunition', '弾薬']], [18, ['绘卷', 'Scrolls', '絵巻']], [19, ['文献', 'Documents', '文献']]]);
for (const row of params.rows(282, 416)) {
  const mode = row[0x182];
  const own = named(row.readUInt32LE(0x68)) ?? (BOOKS.has(mode) || SUPPLIES.has(mode) ? named(row.readUInt32LE(0x6c)) : null);
  if (mode === 9) {
    const core = yokai.get(row.readUInt16LE(0x180));
    if (core) add('yokai-and-characters', ['魂核', 'Soul Cores', '魂代'], fill(['{}的魂核', '{} Soul Core', '{}の魂代'], core));
    continue;
  }
  if (!own) continue;
  if (mode === 1) add('weapons', WEAPON_TYPES.get(row.readUInt32LE(0x58)) ?? ['其他', 'Other', 'その他'], own);
  else if (mode === 2) add('weapons', RANGED.get(row.readUInt32LE(0x5c)) ?? ['其他', 'Other', 'その他'], own);
  else if (mode === 3) add('armor-and-accessories', ARMOR.get(row.readUInt32LE(0x60)) ?? ['其他', 'Other', 'その他'], own);
  else if (mode === 7) {
    const kind = row[0x183];
    if (kind === 18) add('skills', ['忍术', 'Ninjutsu', '忍術'], own);
    else if (kind === 19) add('skills', ['阴阳术', 'Onmyo Magic', '陰陽術'], own);
    else if (kind === 30) {
      const summoned = talismans.get(row.readUInt16LE(0x152));
      if (summoned) add('skills', ['使役符', 'Summoning Seals', '使役符'], fill(own, summoned));
    }
  } else if (BOOKS.has(mode)) add('items-and-books', BOOKS.get(mode), own);
  else if (SUPPLIES.has(mode)) add('items-and-books', SUPPLIES.get(mode), own);
}

for (const row of params.rows(1155, 924)) add('yokai-and-characters', ['敌人与人物', 'Enemies and characters', '敵と人物'], named(row.readUInt32LE(160)));
const spirits = params.member(574);
for (let i = 0; i < spirits.readUInt32LE(4); i++) {
  add('yokai-and-characters', ['守护灵', 'Guardian Spirits', '守護霊'], named(spirits.readUInt32LE(8 + i * 256 + 44)));
}
for (const row of params.rows(329, 112)) add('effects', ['词条与恩宠', 'Special effects and Graces', '特殊効果と恩寵'], named(row.readUInt32LE(44)));

// Short labels from whole text groups. Sentences, prompts and dialogue stay out.
const label = name => usable(name) && !name.some(text => /[。！？!?\n…]|\.$|^[\d\s{}()/%:+.-]*$|^[（(「“"]/.test(text))
  && name[0].length <= 24 && name[1].length <= 60 && name[1].split(/\s+/).length <= 8;
const addLabels = (category, group, members) => { for (const name of readGroup(members).values()) if (label(name)) add(category, group, name); };
addLabels('effects', ['状态与增益', 'Status effects', '状態と効果'], STATUS);
addLabels('places-and-missions', ['地点', 'Places', '場所'], PLACES);
addLabels('places-and-missions', ['任务与章节', 'Missions and chapters', '任務と章'], MISSIONS);
addLabels('titles', ['称号', 'Titles', '称号'], TITLES);
const known = new Set(entries.map(entry => entry.name.join('\t')));
for (const members of [...NAME_BUNDLES, ...INTERFACE]) {
  for (let name of readGroup(members).values()) {
    name = name.map(text => text.replace(/　/g, ' '));
    if (label(name) && !known.has(name.join('\t')) && !name.some(text => /[{}<>%+＋_]/.test(text)) && new Set(name).size > 1 && !/[ 　][贰叁肆伍]$/.test(name[0])) add('other-terms', ['其他用语', 'Other terms', 'その他の用語'], name);
  }
}

// Players often split a compound name: the game writes Kickslash, a question says "kick slash".
const words = new Map();
for (const {name} of entries) for (const word of name[1].toLowerCase().match(/[a-z]+/g) ?? []) words.set(word, (words.get(word) ?? 0) + 1);
const split = word => {
  for (let i = 4; i <= word.length - 4; i++) {
    const [left, right] = [word.slice(0, i), word.slice(i)];
    if (!/^(less|wise|like)$/.test(right) && words.has(left) && words.has(right)) return `${left} ${right}`;
  }
  return null;
};
const alias = english => {
  let changed = false;
  const text = english.replace(/[A-Za-z]{8,}/g, word => { const parts = split(word.toLowerCase()); changed ||= !!parts; return parts ?? word; });
  return changed ? text.toLowerCase() : '';
};
for (const entry of entries) entry.alias = entry.category === 'other-terms' ? '' : alias(entry.name[1]);

const PAGES = [['martial-arts', '武技', 'Martial arts', '武技'], ['skills', '技能、忍术与阴阳术', 'Skills, Ninjutsu and Onmyo Magic', 'スキル・忍術・陰陽術'],
  ['weapons', '武器', 'Weapons', '武器'], ['armor-and-accessories', '防具与饰品', 'Armor and accessories', '防具と装飾品'],
  ['items-and-books', '道具、材料与书籍', 'Items, materials and books', 'アイテム・素材・書物'], ['yokai-and-characters', '妖怪、人物、守护灵与魂核', 'Yokai, characters, Guardian Spirits and Soul Cores', '妖怪・人物・守護霊・魂代'],
  ['effects', '词条与状态', 'Special effects and status', '特殊効果と状態'], ['places-and-missions', '地点与任务', 'Places and missions', '場所と任務'],
  ['titles', '称号', 'Titles', '称号'], ['other-terms', '其他用语', 'Other terms', 'その他の用語']];
mkdirSync(output, {recursive: true});
const cell = text => text.replaceAll('|', '\\|').replaceAll('{}', '…').replaceAll('<', '&lt;');
const csv = text => /[",\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
for (const [page, zh, en, ja] of PAGES) {
  const list = entries.filter(entry => entry.category === page);
  const groups = new Map();
  for (const entry of list) groups.set(entry.group[0], [...groups.get(entry.group[0]) ?? [], entry]);
  const lines = [`# ${zh} · ${en} · ${ja}`, '', `[名词对照表 / Glossary](README.md) · PC 3.1.1.0 · ${list.length}`];
  for (const rows of groups.values()) {
    const [a, b, c] = rows[0].group;
    lines.push('', `## ${a} · ${b} · ${c}`, '', '| 中文 | English | 日本語 | 类别 Category |', '| --- | --- | --- | --- |');
    for (const {name, alias: other} of rows) lines.push(`| ${cell(name[0])} | ${cell(name[1])}${other ? ` (${cell(other)})` : ''} | ${cell(name[2])} | ${a} ${b} |`);
  }
  writeFileSync(join(output, `${page}.md`), lines.join('\n') + '\n');
}
const table = entries.map(({category, group, name, alias: other}) => [category, group[0], group[1], ...name, other].map(csv).join(','));
writeFileSync(join(output, 'names.csv'), ['page,category_zh,category_en,zh,en,ja,also_written', ...table].join('\n') + '\n');
for (const [page] of PAGES) console.log(page, entries.filter(entry => entry.category === page).length);
console.log('total', entries.length);
