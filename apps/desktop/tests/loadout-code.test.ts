import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decodeLoadout, encodeLoadout, LOADOUT_PREFIX, type LoadoutPiece } from '../../workshop/loadout-code';

const pieces: LoadoutPiece[] = [
  {
    item_id: 0x1a2b, level: 230, level_before_forge: 200, plus: 12, rarity: 5, hell: true, hell_skill: 0,
    effects: [
      { effect_id: 0xffffffff, value: 0, star: false },
      { effect_id: 1234, value: 4_000_000_000, star: true },
      { effect_id: 7, value: 15, star: false },
    ],
  },
  { item_id: 3, level: 1, level_before_forge: 1, plus: 0, rarity: 0, hell: false, hell_skill: 0, effects: [] },
];

test('a loadout code round-trips every piece and value', () => {
  const code = encodeLoadout(pieces);
  assert.ok(code.startsWith("N3E3-") || code.startsWith(LOADOUT_PREFIX));
  assert.match(code.slice(LOADOUT_PREFIX.length), /^[A-Za-z0-9_-]+$/);
  assert.deepEqual(decodeLoadout(code), pieces);
});

test('whitespace a chat app adds is ignored', () => {
  const code = encodeLoadout(pieces);
  assert.deepEqual(decodeLoadout('  ' + code.slice(0, 10) + '\n' + code.slice(10) + ' '), pieces);
});

test('a damaged or foreign code is rejected with a Chinese instruction', () => {
  const code = encodeLoadout(pieces);
  const flipped = code.slice(0, -3) + (code.at(-3) === 'A' ? 'B' : 'A') + code.slice(-2);
  assert.throws(() => decodeLoadout(flipped), /配装码无效/);
  assert.throws(() => decodeLoadout(code.slice(0, -4)), /配装码无效/);
  assert.throws(() => decodeLoadout('hello'), /不是配装码/);
  assert.throws(() => decodeLoadout('N3E9-AAAA'), /更新工具/);
  assert.throws(() => decodeLoadout(''), /粘贴/);
});

test('equipment collections preserve old codes, every effect position and maximum values', () => {
  const empty = {item_id:10,level:200,level_before_forge:200,plus:1,rarity:5,hell:false,hell_skill:0,
    effects:Array(7).fill({effect_id:0xffff_ffff,value:0,star:false})};
  for (const code of ['N3E1-AQrIAcgBAQUABwAAAAAAAAAAAAAAAAAADj4','N3E3-gBSRgYICHAAAABHB'])
    assert.deepEqual(decodeLoadout(code),[empty]);
  for (const code of ['N3E2-AQrIAcgBAQUA__8DBwAAAAAAAAAAAAAAAAAA8L8','N3E3-gBSRgYIC__8fAAAAK44'])
    assert.deepEqual(decodeLoadout(code),[{...empty,enhanced_skill:65535}]);
  const many = Array.from({length:64},(_,i) => ({
    ...empty,item_id:i === 0 ? 65535 : 100+i,level:i,level_before_forge:65535-i,plus:65535,
    rarity:255,hell:i%2 === 0,hell_skill:i%2 ? 0 : 65535,...(i%2 ? {enhanced_skill:30000+i} : {}),
    effects:Array.from({length:i%8},(_,j) => ({
      effect_id:j === 0 ? 0xffff_ffff : j === 1 ? 0xffff_fffe : 100+j,
      value:j === 0 ? 0xffff_ffff : j === 1 ? 0x8000_0000 : j+i,star:!!(j%2),
    })),
  }));
  const code = encodeLoadout(many);
  assert.match(code,/^N3E3-/);
  assert.ok(code.length < encodeLoadout(many,'legacy').length * 0.5);
  assert.deepEqual(decodeLoadout(code),many);
  assert.throws(() => decodeLoadout(code.replace('N3E3','N3E2')),/配装码无效/);
  assert.throws(() => decodeLoadout(code.slice(0,-3)),/配装码无效/);
  assert.throws(() => decodeLoadout('N3E3-'+'x'.repeat(16384)),/配装码无效/);
  const collection = many.concat(many.slice(0,36));
  for (const n of [63,64,65,100]) {
    const items = collection.slice(0,n);
    assert.deepEqual(decodeLoadout(encodeLoadout(items)),items);
  }
  assert.throws(() => encodeLoadout(collection,"legacy"));
  assert.throws(() => encodeLoadout([...collection,empty]));
  assert.throws(() => decodeLoadout("N3L2:AgEl6iPZY5jd8vASEwMNgQOIANsCAA:END"),/装备与道具/);
  assert.throws(() => encodeLoadout([{...empty,effects:[...empty.effects,empty.effects[0]]}]));
  assert.throws(() => encodeLoadout([{...empty,effects:[{effect_id:2**32,value:0}]}]));
  assert.throws(() => encodeLoadout([{...empty,level_before_forge:65536}]));
});

test('encoding refuses values the format cannot carry', () => {
  assert.throws(() => encodeLoadout([]), /没有/);
  assert.throws(() => encodeLoadout([{ ...pieces[1], level: -1 }]), /无法写入/);
});

test('enhanced_skill uses N3E2 and preserves full N3E1 compatibility', () => {
  const v1 = encodeLoadout(pieces,'legacy');
  assert.ok(v1.startsWith('N3E1-'));
  const withEnhanced: LoadoutPiece[] = [
    { item_id: 0x8d5b, level: 200, level_before_forge: 200, plus: 0, rarity: 5, hell: false, hell_skill: 0, enhanced_skill: 0x91b3, effects: [] },
    { item_id: 0x8d5b, level: 200, level_before_forge: 200, plus: 0, rarity: 5, hell: true, hell_skill: 0x3435, effects: [] },
  ];
  const v2 = encodeLoadout(withEnhanced,'legacy');
  assert.ok(v2.startsWith('N3E2-'));
  assert.deepEqual(decodeLoadout(v2), withEnhanced);
  assert.deepEqual(decodeLoadout(encodeLoadout(withEnhanced)), withEnhanced);
  // Original v1 code still decodes identically without enhanced_skill.
  assert.deepEqual(decodeLoadout(v1), pieces);
});
