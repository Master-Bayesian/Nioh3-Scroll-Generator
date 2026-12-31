/**
 * Production UI acceptance for character drafts and cursor following.
 *
 * Mounts the production workshop bundle in Chromium with a scripted desktop
 * bridge, or drives the matching outer one-file in native WebView2. Both paths
 * use read-only snapshot/cursor fixtures; commits and live writes are forbidden.
 */
import {verifyUniversal} from "./verify-universal-equipment.mjs";
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { execFileSync, spawn } from 'node:child_process';
import { parseArgs } from 'node:util';
import { isolatedEnvironment, inspectOnefile, closeSession, pause } from '../tauri/onefile-acceptance.mjs';
const { values: options } = parseArgs({ options: { affix:{type:'boolean'},exe: { type: 'string' }, onefile: { type: 'boolean', default: false }, out: { type: 'string' }, game: { type: 'string' } } });
assert.ok(!options.exe || options.onefile, 'Native acceptance requires an outer one-file candidate');
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { chromium } from 'playwright';
import { detectTextFit } from './text-fit-detect.mjs';
import { build } from 'esbuild';
import { dirname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const defaultOutput = 'D:/Nioh3_v080_deliverables/deliverables/codex-release-candidate-20261003/evidence/character-draft';
const defaultProfileRoot = 'D:/Nioh3_v080_deliverables/tmp/codex-test12-draft-ui';
const runLabel = process.env.NIOH3_UI_RUN_LABEL || 'final';
assert.match(runLabel, /^[a-z0-9-]+$/, 'NIOH3_UI_RUN_LABEL must be lowercase and path-safe');

function onDeliveryVolume(value, label) {
  const absolute = resolve(value);
  assert.match(absolute, /^[Dd]:[\\/]/, `${label} must be on D:, got ${absolute}`);
  return absolute;
}

const output = onDeliveryVolume(options.out || process.env.NIOH3_UI_OUTPUT || defaultOutput, 'output');
const profileRoot = onDeliveryVolume(process.env.NIOH3_UI_PROFILE_ROOT || defaultProfileRoot, 'profile root');
const profilePath = resolve(profileRoot, `${runLabel}-${process.pid}`);
assert.ok(profilePath.startsWith(profileRoot + sep), 'browser profile must stay below the task profile root');
await mkdir(output, { recursive: true });
await mkdir(profileRoot, { recursive: true });

const evidence = {
  scenario: 'test12-character-draft-ui',
  runLabel,
  status: 'running',
  pass: false,
  boundary: {
    browser: options.exe ? 'native WebView2 against the actual candidate frontend' : 'headless Chromium against the production workshop bundle',
    bridge: 'scripted runtime snapshot, legal values, and cursor; inspect selected write requests without performing a write',
    nativeHost: Boolean(options.exe),
    packaged: options.onefile,
    gameProcess: false,
    saveFileAccess: false,
    commitCalled: false,
    viewportCss: { width: 1440, height: 960 },
    deviceScaleFactor: 1,
  },
  source: {},
  checks: [],
  localeRuns: {},
  screenshots: [],
  failures: [],
};

function record(name, passed, details = null, category = 'product') {
  evidence.checks.push({ name, category, passed: Boolean(passed), details });
  if (!passed) evidence.failures.push({ name, category, details });
}
function requireCheck(name, passed, details = null, category = 'product') {
  record(name, passed, details, category);
  assert.ok(passed, `${name}: ${JSON.stringify(details)}`);
}
function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

const bridge = `
const saveId = 'seed-ui-save';
const sourceSha = 'a'.repeat(64);
const saveReference = { save_id: saveId, path: 'D:/synthetic/SAVEDATA00.BIN', account_id: '10001', save_slot: 0 };
const emptyInventory = { context_digest:'b'.repeat(64),save_id: saveId, snapshot_id: 'snapshot-1', source_sha256: sourceSha, account_id: '10001', empty_slots: 10, entries: [] };
const generation = { difficulty: 3, difficulties: [
  { difficulty: 2, progress: [2, 1, 1, 0] },
  { difficulty: 3, progress: [3, 2, 1, 0] },
] };
const seedResponse = (params = {}) => ({
  item_id: params.item_id ?? 171,
  rarity: params.rarity ?? 4,
  level: params.level ?? 180,
  difficulty: params.difficulty ?? 2,
  seeds: 65536,
  empty: 0,
  matches: 2,
  outcomes: [
    { seed: 1111, effects: [{ effect_id: 15, value: 12, roll: 1, star: false, role: 'random' }] },
    { seed: 2222, effects: [{ effect_id: 540, value: 34, roll: 2, star: true, role: 'random' }] },
  ],
});
window.__seed = { calls: [], pending: [], nextMode: 'success', liveMode: window.__seedLiveMode || 'ready', seedResponse };
const equipment = (slot) => ({
  slot_index: slot, item_id: 171, appearance_id: 171, quantity: 1,
  level: 180, level_before_forge: 180, plus: 0, rarity: 4, familiarity: 0,
  inventory_key: slot, seed: 2222, record_sha256: 'b'.repeat(64),
  effects: [{ index: 0, effect_id: 15, value: 100, star: false }, { index: 1, effect_id: 540, value: 100, star: false }],
});
window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 42, item_id: 171 };
const accessory = {
  ...equipment(46), item_id: 0x8e02, appearance_id: 0x8e02,
  effects: [
    { index: 0, effect_id: 0xaaa9, value: 100, star: false },
    { index: 1, effect_id: 0x5b82, value: 100, star: false },
  ],
  audit: { natural: true, verdict: 'natural', findings: [] },
};
const conflictingAccessory = {
  ...accessory, slot_index: 47, inventory_key: 47,
  effects: [accessory.effects[0], { index: 1, effect_id: 0xe6fd, value: 100, star: false }],
  audit: { natural: false, verdict: 'unnatural', findings: [{ code: 'category_capacity', slot: 1, other: 0, expected: 1 }] },
};
const mixedEnvironment = { ...equipment(48), item_id: 0x27bf, appearance_id: 0x27bf };
const restrictedSkill = {
  ...equipment(49), item_id: 0x066a, appearance_id: 0x066a,
  effects: [{ ...equipment(49).effects[0], skill_slot: true }, equipment(49).effects[1]],
};
const ninjaMixed = {
  ...equipment(53), item_id: 0xa05e, appearance_id: 0xa05e,
  effects: [0x53d4, 0x3da6, 0x64aa, 0x9ccf, 0xbabd].map((effect_id, index) => ({
    index, effect_id, value: index === 0 || index === 1 ? 1 : index === 4 ? 0 : 100, star: false,
    ...(index === 1 ? { skill_slot: true } : {}),
  })),
  audit: { natural: false, verdict: 'unverified', findings: [], unverified: [{ code: 'skill_state_required', slot: 1 }] },
};
const starMaximum = { ...equipment(54), item_id: 0xf5ca, appearance_id: 0xf5ca };
const storedWrongRoll = {
  ...starMaximum, slot_index: 55, inventory_key: 55,
  effects: [starMaximum.effects[0], { index: 1, effect_id: 0xcdcc, value: 240, star: true }],
  audit: { natural: false, verdict: 'unnatural', findings: [{ code: 'value_not_natural', slot: 1 }] },
};
const dlcReward = { ...equipment(50), item_id: 0xc928, appearance_id: 0xc928,
  audit: { natural: false, verdict: 'unverified', findings: [], unverified: [{ code: 'reward_requires_dlc' }] },
};
const originPending = { ...equipment(51), item_id: 0x8ec8, appearance_id: 0x8ec8,
  audit: { natural: false, verdict: 'unverified', affixes_replayed: true, findings: [], unverified: [{ code: 'unverified_acquisition' }] },
};
const pendingAccessory = {
  ...accessory, slot_index: 52, inventory_key: 52, audit: originPending.audit,
};
const liveCharacter = {
  source: 'runtime', game_version: '2.0.2.0', process_id: 4242,
  currencies: { amrita: 0, gold: 0 }, equipment_slots: 14,
  equipment: [equipment(42), equipment(43), { ...equipment(44), item_id: 0xbd6b, type_class: 54 }, { ...equipment(45), item_id: 0xfffe, type_class: 54 }, accessory, conflictingAccessory, mixedEnvironment, restrictedSkill, dlcReward, originPending, pendingAccessory, ninjaMixed, starMaximum, storedWrongRoll],
  items: [{ container: 'held', slot_index: 3, item_id: 8001, quantity: 5, limit: 99, record_sha256: 'c'.repeat(64) },
    { container: 'held', slot_index: 4, item_id: 0x6a7f, quantity: 7, limit: 9999, record_sha256: 'd'.repeat(64) }],
};
const pc3 = new URLSearchParams(location.search).has('pc3');
const fixedSet = (slot, rarity, set_bonus_plus, verdict) => ({
  ...equipment(slot), rarity, set_bonus_plus, locked: false, favorite: false,
  effects: [{ index: 0, effect_id: 15, value: 0, star: false }],
  audit: { natural: verdict === 'natural', verdict, findings: [] },
});
const saveEquipment = pc3 ? [
  fixedSet(42, 4, false, 'natural'), fixedSet(43, 5, false, 'unverified'),
  fixedSet(44, 5, true, 'natural'), fixedSet(45, 4, true, 'unnatural'),
  { ...fixedSet(46, 5, false, 'unnatural'), hell: true, hell_skill: 41288, enhanced_skill: 1542 },
  { ...fixedSet(47, 5, false, 'unnatural'), hell: true, hell_skill: 123 },
  fixedSet(48, 5, false, 'natural'),
  { ...fixedSet(49, 5, true, 'unnatural'), effects: [{ index: 0, effect_id: 540, value: 100, star: false }] },
  {
    ...equipment(50), item_id: 0x3ace, appearance_id: 0x3ace, level: 190, level_before_forge: 190, plus: 46, rarity: 5,
    effects: [
      { index: 0, effect_id: 0x7266, value: 4, star: false },
      { index: 1, effect_id: 15, value: 100, star: false },
      { index: 2, effect_id: 540, value: 100, star: false },
      { index: 3, effect_id: 15, value: 100, star: false },
      { index: 4, effect_id: 540, value: 100, star: false },
      { index: 5, effect_id: 0x4fa3, value: 0, star: false },
    ],
    audit: { natural: true, verdict: 'natural', findings: [], info: [{ code: 'blacksmith_temperable_grace', slot: 5 }] },
  },
  {
    ...equipment(51), item_id: 30572, appearance_id: 30572, level: 190, level_before_forge: 190, plus: 0, rarity: 5,
    effects: [{ index: 0, effect_id: 63158, value: 12, star: false }],
    audit: { natural: true, verdict: 'natural', findings: [] },
  },
] : [equipment(42), equipment(43)];
const definitions = {
  supported: [0x7266,15,540,541,542,0xeb61,0x4fa3,0xea53,0x29af,63158,22237],
  set: [63158], grace: [0xeb61,0x4fa3,0x29af,0xedde,0x4e98,0x4eef], fixed_zero: [22237],
};
if (pc3) {
  const saw = saveEquipment.find(row => row.slot_index === 50);
  for (const [offset, roll] of [0,98,99,100].entries()) {
    const row = structuredClone(saw);
    row.slot_index = row.inventory_key = 60 + offset;
    row.effects[3].effect_id = 541;
    row.effects[4].effect_id = 542;
    row.effects[5] = { index:5, effect_id:0xeb61, value:0, star:false, roll };
    row.audit = {natural:true,verdict:'natural',findings:[],unlocked_slots:[5]};
    saveEquipment.push(row);
  }
  const lockedSaw = structuredClone(saveEquipment.at(-1));
  lockedSaw.slot_index = lockedSaw.inventory_key = 68;
  lockedSaw.audit.unlocked_slots = [];
  saveEquipment.push(lockedSaw);
  for (const [i,item_id] of [64913,8271,44243,14341].entries()) {
    saveEquipment.push({...equipment(64+i),item_id,appearance_id:item_id,rarity:5,
      effects:[{index:0,effect_id:i===3?22237:15,value:i===3?0:100,star:false}],
      audit:{natural:true,verdict:'natural',findings:[]}});
  }
  liveCharacter.equipment = structuredClone(saveEquipment);
  liveCharacter.equipment_slots = saveEquipment.length;
  liveCharacter.game_version = '3.0.2.0';
  window.__seed.cursor = { menu_open:false };
}
const saveCharacter = {
  save_id: saveId, source_sha256: sourceSha, currencies: { amrita: 0, gold: 0 },
  equipment_slots: saveEquipment.length, equipment: saveEquipment, items: [], generation,
};
const candidate = (effect_id, group, best = { value: 100, roll: 2 }, star = false) =>
  ({ effect_id, star, min: best.value, max: best.value, best, group, masks: [0, 0] });
const rules = (itemId) => ({
  item_id: itemId, known: true, roles: ['random', 'random'],
  random_pool: [
    candidate(15, 1),
    candidate(540, 2),
  ],
});
const previewItem = {
  slot_index: 42, item_id: 171, appearance_id: 171, quantity: 1, level: 180,
  level_before_forge: 180, plus: 9, familiarity: 0, inventory_key: 42, seed: 2222,
  rarity: 4, effects: [{ index: 0, effect_id: 540, value: 34, star: true }],
};
const canned = () => Promise.resolve({});
window.__seed.execute = async (command) => {
  const method = command?.method;
  const params = command?.params ?? {};
  window.__seed.calls.push({ method, params: structuredClone(params) });
  if (method === 'runtime.compatibility') return { compatibility: { present: true, reference_match: true, warning: false, accepted: false, plan: null, backup: null, differences: [], hard_blocks: [], game_version: '2.0.2.0', executable: 'D:/synthetic/Nioh3.exe' } };
  if (method === 'runtime.menu_selection') return structuredClone(window.__seed.cursor);
  if (method === 'runtime.character_snapshot') {
    if (window.__seed.liveMode === 'missing') throw new Error('OPERATION_REJECTED: no running process matches Nioh3.exe');
    if (window.__seed.liveMode === 'unloaded') throw new Error('OPERATION_REJECTED: character layout: no character is loaded');
    if (window.__seed.liveMode === 'foreign') throw new Error("OPERATION_REJECTED: character layout: the player object's vtable does not match this build");
    return structuredClone(liveCharacter);
  }
  if (method === 'save.discover') return { saves: [structuredClone(saveReference)] };
  if (method === 'save.inventory') return structuredClone(emptyInventory);
  if (method === 'save.operations') return { operations: [] };
  if (method === 'save.character') return structuredClone(saveCharacter);
  if (method.endsWith('.equipment_selection')) throw Error('UNKNOWN_METHOD');
  if ((method === 'save.equipment_rules' || method === 'runtime.equipment_rules') && pc3) {
    if (window.__seed.failSetRules) throw Error("RULES_UNAVAILABLE");
    if (window.__seed.holdSetRules) {
      window.__seed.holdSetRules = false;
      await new Promise(resolve => { window.__seed.releaseSetRules = resolve; });
    }
    if ([64913,8271,44243,14341].includes(params.item_id)) {
      const flag = params.item_id === 14341;
      return {...rules(params.item_id), definition_ids:definitions, rarity:params.rarity, roles:[flag?'innate':'set'],
        innate:flag?[22237]:[],set_effect:flag?null:63158, familiarity_cap:99900, set_bonus_plus_eligible:!flag};
    }
    if (params.item_id === 0x3ace) {
      return {
        item_id: 0x3ace, known: true, rarity: params.rarity, level: params.level, hell: false, hell_capable: true,
        soul_core: false, familiarity_cap: 99900,
        roles: ['innate', 'random', 'random', 'random', 'random', 'grace'],
        innate: [0x7266], set_effect: null,
        definition_ids: definitions, graces: [0xeb61],
        blacksmith_graces: params.rarity >= 4 ? [0xeb61, 0x4fa3] : [],
        random_pool: [candidate(15, 1), candidate(540, 2), candidate(541,3), candidate(542,4)],
        skill_pool: [], hell_pool: [], hell_skills: [],
      };
    }
    if (params.item_id === 30572) {
      return {
        item_id: 30572, known: true, rarity: params.rarity, level: params.level, hell: false, hell_capable: false,
        soul_core: false, familiarity_cap: 99900,
        roles: ['innate'],
        definition_ids: definitions, innate: [63158], set_effect: null,
        graces: [], blacksmith_graces: [],
        random_pool: [], skill_pool: [], hell_pool: [], hell_skills: [],
      };
    }
    return {
      ...rules(params.item_id), rarity: params.rarity, roles: ['set'], set_effect: 15, familiarity_cap: 99900,
      hell_capable: true, hell_skills: [41288], enhanced_skills: [{skill:1542,bonus_kind:'hell_override_no_extra'}],
      set_bonus_plus_eligible: params.rarity === 5 && !window.__seed.ineligibleSetRules,
    };
  }
  if ((method === 'save.effect_values' || method === 'runtime.effect_values') && pc3) {
    const header = { effect_id: params.effect_id, rarity: params.rarity, level: params.level };
    if (params.effect_id === 0xea53) {
      const response = { ...header, star: false, values: [{ value: 50, roll_min: 1, roll_max: 1, probability: 0.5, top_fraction: 1 }, { value: 100, roll_min: 100, roll_max: 100, probability: 0.5, top_fraction: 0.5 }] };
      if (window.__seed.holdRaceValues) {
        window.__seed.holdRaceValues = false;
        return new Promise(resolve => { window.__seed.releaseRaceValues = () => resolve(response); });
      }
      return response;
    }
    if ([64913,8271,44243].includes(params.item_id) && params.effect_id === 63158) {
      if (window.__seed.holdFixed) await new Promise(resolve => { window.__seed.releaseFixed = resolve; });
      return {...header,star:false,values:[{value:60,roll_min:90,roll_max:100,probability:1,top_fraction:1}]};
    }
    if ([15,540,541,542].includes(params.effect_id) && params.item_id === 0x3ace)
      return {...header,star:false,values:[{value:100,roll_min:90,roll_max:100,probability:1,top_fraction:1}]};
    if (params.effect_id === 63158) {
      return { ...header, star: false, values: [{ value: 10, roll_min: 1, roll_max: 50, probability: 0.5, top_fraction: 1 }, { value: 12, roll_min: 51, roll_max: 100, probability: 0.5, top_fraction: 0.5 }] };
    }
    if (params.effect_id === 0x4fa3 || params.effect_id === 0xeb61 || params.effect_id === 22237) {
      return { ...header, star: false, values: [{ value: 0, roll_min: 0, roll_max: 100, probability: 1, top_fraction: 1 }] };
    }
    return { ...header, star: false, values: [{ value: 4, roll_min: 1, roll_max: 100, probability: 1, top_fraction: 1 }] };
  }
  if (method === 'runtime.equipment_rules') {
    if (params.item_id === 0xfffe) return { item_id: params.item_id, known: false };
    if (params.item_id === 0xf5ca) return {
      ...rules(params.item_id), random_pool: [...rules(params.item_id).random_pool,
        candidate(0xcdcc, 3, { value: 240, roll: 100 }, true)],
    };
    if (params.item_id === 0xa05e) return {
      item_id: params.item_id, known: true, roles: ['innate', 'random', 'random', 'random', 'grace'],
      innate: [0x53d4], graces: [0xbabd],
      affix_context: { skill_state_required: true, environment_by_effect: { [0x3da6]: 1, [0x64aa]: 1, [0x9ccf]: 1, [0xe6fd]: 1 } },
      category_limits: { limits: { 26: 1, 31: 1 }, effects: { [0x3da6]: 26, [0xf0fb]: 26, [0xe6fd]: 31 } },
      random_pool: [candidate(0x64aa, 1), candidate(0x9ccf, 2), candidate(0xe6fd, 3)],
      skill_pool: [candidate(0x3da6, 4, { value: 1, roll: 2 }), candidate(0xf0fb, 5, { value: 1, roll: 2 })],
    };
    if (params.item_id === 0x27bf || params.item_id === 0x066a) {
      const skillRestricted = params.item_id === 0x066a;
      return {
        ...rules(params.item_id),
        ...(skillRestricted ? { skill_pool: [candidate(15, 1)] } : {}),
        affix_context: { skill_state_required: skillRestricted, environment_by_effect: { 15: 1, 540: skillRestricted ? 1 : 2 } },
      };
    }
    if (params.item_id !== 0x8e02) return rules(params.item_id);
    return {
      item_id: params.item_id, known: true, roles: ['innate', 'random'], innate: [0xaaa9],
      category_limits: {
        limits: { 31: 1, 27: 1 },
        effects: { [0xaaa9]: 31, [0xe6fd]: 31, [0x5b82]: 27, [0xd4f0]: 31 },
        fixed_keys: { [0xaaa9]: [0x766b, 0, 0] },
      },
      random_pool: [
        { effect_id: 0xe6fd, star: false, min: 1, max: 100, group: 0x4dcb, masks: [128, 0] },
        { effect_id: 0x5b82, star: false, min: 1, max: 100, group: 0x0f5d, masks: [4096, 0] },
        { effect_id: 0xd4f0, star: true, min: 1, max: 100, group: 0x766b, masks: [0, 0] },
      ],
    };
  }
  if (method === 'runtime.effect_values') {
    const header = { effect_id: params.effect_id, rarity: params.rarity, level: params.level };
    if (params.effect_id === 0xcdcc) {
      const response = { ...header, star: true, values: [{ value: 232, roll_min: 96, roll_max: 96, probability: 0.5, top_fraction: 1 }, { value: 240, roll_min: 100, roll_max: 100, probability: 0.5, top_fraction: 0.5 }] };
      if (window.__seed.holdStarValues) return new Promise(resolve => {
        window.__seed.releaseStarValues = () => resolve(response);
      });
      return response;
    }
    const values = [0x53d4, 0x3da6, 0xf0fb].includes(params.effect_id)
      ? [{ value: 1, roll_min: 1, roll_max: 2, probability: 0.5, top_fraction: 1 }]
      : [{ value: 50, roll_min: 1, roll_max: 1, probability: 0.5, top_fraction: 1 }, { value: 100, roll_min: 2, roll_max: 2, probability: 0.5, top_fraction: 0.5 }];
    return { ...header, star: false, values };
  }
  if (method === 'runtime.equipment_seeds') {
    const mode = window.__seed.nextMode;
    window.__seed.nextMode = 'success';
    if (mode === 'defer') return new Promise((resolve, reject) => window.__seed.pending.push({ resolve, reject, params: structuredClone(params) }));
    if (mode === 'error') throw new Error('The character has not played this difficulty.');
    if (mode === 'no-match') return { ...seedResponse(params), empty: 0, matches: 0, outcomes: [] };
    if (mode === 'all-empty') return { ...seedResponse(params), empty: 65536, matches: 0, outcomes: [] };
    return seedResponse(params);
  }
  if (method === 'save.prepare_character_edit' && window.__seed.batch) {
    const rows = params.equipment.map(change => {
      const before = saveCharacter.equipment.find(row => row.slot_index === change.slot_index);
      return {slot_index:change.slot_index,before,after:{...before,...change.patch}};
    });
    return {save_id:saveId,source_sha256:sourceSha,kind:'edit',plan_id:String(++window.__seed.batch),expires_in_seconds:600,preview:{equipment:rows}};
  }
  if (method === 'save.discard') return { discarded: true };
  if (method === 'save.commit') throw new Error('E2E_BOUNDARY: save.commit must not be called');
  if (method === 'runtime.character_edit') {
    if (window.__seed.inspectEdit) {
      window.__seed.inspectEdit = false;
      window.__seed.calls.at(-1).inspection = true;
      if (window.__seed.adoptZero) {
        const edit = params.equipment[0];
        const row = liveCharacter.equipment.find(row=>row.slot_index===edit.slot_index);
        row.level = edit.patch.level;
        row.effects[5] = {...edit.patch.effects[0]};
        window.__seed.adoptZero = false;
        return {character_edit:{state:'verified',process_id:params.process_id}};
      }
      return { character_edit: { state: 'rejected', process_id: params.process_id, error: 'No live write in the test' } };
    }
    throw new Error('E2E_BOUNDARY: live writes are forbidden');
  }
  return {};
};
window.nioh = {
  handshake: canned, searchCatalog: canned, resolveRecommendedLevel: canned,
  startSearch: canned, currentSearch: canned, snapshot: canned, cancelSearch: canned, restartWorker: canned,
  checkFeasibility: canned,
};
window.operations = {
  execute: (command) => window.__seed.execute(command), current: canned, snapshot: canned, cancel: canned,
  selectSave: () => Promise.resolve(structuredClone(saveReference)), prepareInstall: canned, prepareLiveAdd: canned, generate: canned,
  searchNative: canned, captureGrace: canned, bindCachedSearch: canned, prepareCount: canned,
};
window.preferences = {
  getLocale: () => Promise.resolve(localStorage.getItem('nioh3-ui-locale') || 'zh-CN'),
  setLocale: canned,
};
window.support = { diagnostics: () => Promise.resolve({ version: '0.8.3-test' }), exportDiagnostics: canned };
window.review = {
  update: () => Promise.resolve({ phase: 'current', canApply: true }), windowAction: canned,
  favorites: () => Promise.resolve([]), log: canned, copyLog: () => Promise.resolve(''),
  openLink: canned, copyText: canned, release: canned, retain: canned, preview: canned,
  auxiliary: canned, dataDirectory: canned, openSaveFolder: canned, openBackupFolder: canned,
  gameInstallation: () => Promise.resolve(null),
  prepareCart: canned, exportFeedback: canned,
};
`;

let server;
let context;
let serverUrl;
let child;
let nativePage;
let session;
try {
  if (!options.exe) {
  const built = await build({
    stdin: { contents: `
      import { markUnavailable } from '../tauri/pc30001-data';
      import { data } from './model';
      if (new URLSearchParams(location.search).has('pc3')) {
        // The synthetic bridge has no installed catalog loader.
        data.editorEffects.push({id:String(0x29af),name:'Ninja Grace'});
      }
      require('./main');
      if (new URLSearchParams(location.search).has('pc3')) markUnavailable('');
    `, resolveDir: join(repoRoot, 'apps/workshop'), loader: 'ts' },
    bundle: true,
    write: false,
    outdir: 'out',
    format: 'iife',
    platform: 'browser',
    jsx: 'transform',
    jsxFactory: 'localizedElement',
    tsconfigRaw: { compilerOptions: { jsx: 'react', jsxFactory: 'localizedElement' } },
    inject: [join(repoRoot, 'apps/workshop/presentation-jsx.ts')],
    external: ['game-reference.png'],
    loader: { '.woff2': 'dataurl' },
    define: { 'process.env.NODE_ENV': '"production"' },
  });
  const bundle = built.outputFiles.find((file) => file.path.endsWith('.js'))?.text;
  const style = built.outputFiles.find((file) => file.path.endsWith('.css'))?.text;
  assert.ok(bundle && style, 'workshop bundle and stylesheet are available');
  const html = `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Seed equipment UI E2E</title>
<style>${style}</style></head><body><div id="root"></div><script>${bridge}</script>
<script>${bundle.replaceAll('</script', '<\\/script')}</script></body></html>`;
  await writeFile(join(output, `character-draft-${runLabel}.html`), html, 'utf8');
  server = createServer((_request, response) => {
    response.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    response.end(html);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  serverUrl = `http://127.0.0.1:${server.address().port}`;

  context = await chromium.launchPersistentContext(profilePath, {
    headless: true,
    viewport: { width: 1440, height: 960 },
    deviceScaleFactor: 1,
  });
  } else {
    const identity = await inspectOnefile(options.exe);
    evidence.packageIdentity = { executable: resolve(options.exe), sha256: identity.sha256, payloadSha256: identity.payloadSha256 };
    const { env, port } = await isolatedEnvironment(profilePath);
    if (options.game) {
      await mkdir(env.NIOH3_TAURI_TEST_ROOT, { recursive: true });
      await writeFile(join(env.NIOH3_TAURI_TEST_ROOT, 'game-install.json'), JSON.stringify({ schema: 'nioh3-game-install/v1', executable: resolve(options.game) }));
    }
    child = spawn(resolve(options.exe), ['--user-data-dir', env.NIOH3_TAURI_TEST_ROOT], { env, windowsHide: true, stdio: 'ignore' });
    for (let attempt = 0; attempt < 150; attempt++) {
      if (child.exitCode !== null) throw new Error('Candidate exited before CDP was ready: ' + child.exitCode);
      try { if ((await fetch('http://127.0.0.1:' + port + '/json/version')).ok) break; } catch {}
      await pause(300);
    }
    context = await chromium.connectOverCDP('http://127.0.0.1:' + port);
    nativePage = context.contexts()[0].pages()[0];
    session = { browser: context, page: nativePage };
    await nativePage.locator('.shell').waitFor();
    const viewport = await nativePage.evaluate(() => ({ width: innerWidth, height: innerHeight, dpr: devicePixelRatio }));
    evidence.boundary.viewportCss = { width: viewport.width, height: viewport.height };
    evidence.boundary.deviceScaleFactor = viewport.dpr;
    evidence.packageDiagnostics = await nativePage.evaluate(() => window.support.diagnostics());
    requireCheck('native manifest matches frozen source', evidence.packageDiagnostics.packageVerification.sourceCommit === execFileSync('git', ['rev-parse', 'HEAD'], { cwd: repoRoot, encoding: 'utf8' }).trim(), evidence.packageDiagnostics.packageVerification.sourceCommit, 'harness');
    requireCheck('native package hashes verified', evidence.packageDiagnostics.packageVerification.ok, null, 'harness');
  }
  const browserErrors = [];
  evidence.browserErrors = browserErrors;
  async function openEditor(locale, liveMode = 'ready', query = '') {
    const page = nativePage || await context.newPage();
    if (nativePage) {
      // A fresh document gives each locale an independent effect-value cache and fixture.
      await page.reload();
      await page.locator('.shell').waitFor();
      await page.evaluate(() => { window.__nativeWindowAction = window.review.windowAction.bind(window.review); });
      await page.evaluate(bridge);
      await page.evaluate(() => { window.review.windowAction = window.__nativeWindowAction; });
    }
    page.on('pageerror', (error) => browserErrors.push(`${locale}: ${error.message}`));
    await page.addInitScript(({ locale, liveMode }) => {
      localStorage.setItem('nioh3-ui-locale', locale);
      window.__seedLiveMode = liveMode;
    }, { locale, liveMode });
    if (nativePage) {
      const titles = { 'zh-CN': '简体中文', 'en-US': 'English', 'ja-JP': '日本語' };
      await page.locator('.language-button').click();
      await page.locator('.side-popup button').filter({ hasText: titles[locale] }).click();
    } else await page.goto(serverUrl + query);
    await page.waitForSelector('#root .shell', { timeout: 30000 });
    await page.locator('nav.nav > button').nth(4).click();
    await page.locator('.character-page').waitFor({ timeout: 15000 });
    const snapshotMethod = query === '?pc3' ? 'save.character' : 'runtime.character_snapshot';
    await page.waitForFunction(method => window.__seed.calls.some(call => call.method === method), snapshotMethod);
    return page;
  }


  evidence.source = {
    head: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: repoRoot, encoding: 'utf8' }).trim(),
    characterEditorSha256: createHash('sha256').update(await readFile(join(repoRoot, 'apps/workshop/CharacterEditor.tsx'))).digest('hex'),
  };
  const words = {
    'zh-CN': { revert: '还原', cancel: '取消', max: '最高', allMax: '全部取合法最高', changed: '有未应用的修改', unchanged: '尚未修改' },
    'en-US': { revert: 'Revert', cancel: 'Cancel', max: 'Max', allMax: 'Set all to legal maximum', changed: 'Unsaved changes', unchanged: 'Unchanged' },
    'ja-JP': { revert: '元に戻す', cancel: 'キャンセル', max: '最大', allMax: 'すべて合法な最大値にする', changed: '未適用の変更あり', unchanged: '変更なし' },
  };
  async function move(page, slot) {
    const count = await page.evaluate(slot => {
      window.__seed.cursor.slot_index = slot;
      return window.__seed.calls.filter(call => call.method === 'runtime.menu_selection').length;
    }, slot);
    await page.waitForFunction(count => window.__seed.calls.filter(call => call.method === 'runtime.menu_selection').length >= count + 2, count);
  }
  if(options.affix&&!nativePage)await verifyUniversal(openEditor,output,record);
  else {
  for (const locale of (runLabel === 'before' ? ['zh-CN'] : ['zh-CN', 'en-US', 'ja-JP'])) {
    const page = await openEditor(locale);
    const w = words[locale];
    const revert = page.locator('.character-detail .equipment-dock button').filter({ hasText: new RegExp('^' + w.cancel + '$') });
    const itemRevert = page.locator('.character-detail .character-actions button').filter({ hasText: new RegExp('^' + w.revert + '$') });
    await page.locator('[data-row="equipment-42"]').click();
    await page.locator('.character-value button').first().waitFor();
    record(locale + ': initial draft has no revert action', await revert.isDisabled());
    await page.locator('.character-value button').first().click();
    record(locale + ': already-highest click preserves unchanged draft', await revert.isDisabled());
    await move(page, 43);
    record(locale + ': following continues after an already-highest click', await page.locator('[data-row="equipment-43"]').getAttribute('class') === 'selected', await page.locator('.character-hint').innerText());
    if (runLabel !== 'before') {
      await page.locator('[data-row="equipment-42"]').click();
      await page.evaluate(() => { window.__seed.cursor.slot_index = 42; });
      await page.locator('.character-value button').first().waitFor();
      await page.locator('.character-detail .character-actions > button').first().click();
      record(locale + ': bulk maximum preserves unchanged draft', await revert.isDisabled());
      record(locale + ': unchanged status is localized', await page.locator('[data-draft-state="unchanged"]').innerText() === w.unchanged);
      const value = page.locator('.character-value input').first();
      await value.fill('50');
      await page.locator('.character-value button').first().click();
      record(locale + ': returning to the source maximum clears the edit', await revert.isDisabled() && await value.inputValue() === '100');
      await value.fill('50');
      record(locale + ': visible edit has localized unapplied status', await page.locator('[data-draft-state="changed"]').innerText() === w.changed);
      await move(page, 43);
      record(locale + ': actual edit pauses following and preserves the input', await value.inputValue() === '50' && await page.locator('[data-row="equipment-42"]').getAttribute('class') === 'selected' && await page.locator('.character-follow-note').count() === 1);
      const shot = join(output, 'character-draft-' + runLabel + '-' + locale + '.png');
      await page.screenshot({ path: shot });
      evidence.screenshots.push(shot);
      if (!options.exe) {
        // The equipment page with a selected, edited item must fit the minimum window.
        await page.setViewportSize({ width: 1100, height: 740 });
        await pause(300);
        const minShot = join(output, 'character-draft-min-' + runLabel + '-' + locale + '.png');
        await page.screenshot({ path: minShot });
        evidence.screenshots.push(minShot);
        const misfit = await page.evaluate(detectTextFit);
        record(locale + ': text fits at the minimum window size', misfit.length === 0, JSON.stringify(misfit.slice(0, 5)));
        await page.setViewportSize({ width: 1440, height: 960 });
      }
      await revert.click();
      await move(page, 43);
      record(locale + ': revert clears status and resumes following', await page.locator('[data-row="equipment-43"]').getAttribute('class') === 'selected' && await page.locator('[data-draft-state="unchanged"]').count() === 1);
      const inspectEdit = async () => {
        const count = await page.evaluate(() => {
          window.__seed.inspectEdit = true;
          return window.__seed.calls.filter(call => call.inspection).length;
        });
        await page.locator('.character-detail .character-actions button.primary').click();
        await page.waitForFunction(before => window.__seed.calls.filter(call => call.inspection).length === before + 1, count);
        const edit = await page.evaluate(() => window.__seed.calls.filter(call => call.inspection).at(-1).params.equipment[0]);
        await page.locator('[data-draft-state="unchanged"]').waitFor();
        return edit;
      };
      requireCheck(locale + ': editor restores legal and modded mode switch',
        await page.locator('.character-edit-modes button').count() === 2
          && await page.locator('.character-detail .character-actions button.primary').count() === 1);
      await page.locator('.character-edit-modes button').nth(1).click();
      await page.locator('.character-effects .effect-picker input').nth(1).focus();
      await page.locator('.character-effects .effect-picker-list button[role="option"]').nth(1).click();
      await page.locator('.character-edit-modes button').nth(0).click();
      const rowConflictNotes = page.locator('.character-row-conflict-note');
      const bottomFindings = page.locator('.character-findings li');
      const inlineCount = await rowConflictNotes.count();
      const bottomCount = await bottomFindings.count();
      const inlineTexts = await rowConflictNotes.allInnerTexts();
      const bottomTexts = await bottomFindings.allInnerTexts();
      const noDuplicates = bottomTexts.every(line => !inlineTexts.some(note => note.includes(line)));
      record(locale + ': conflicting draft is explained before writing', (inlineCount + bottomCount) > 0 && noDuplicates, [...inlineTexts, ...bottomTexts].join(' | '));
      await page.locator('.character-detail .character-actions button.primary').click();
      const refused = await page.evaluate(() => window.__seed.calls.every(call => call.method !== 'runtime.character_edit'));
      record(locale + ': legal conflict refusal does not dispatch a write', refused);
      await page.locator('.character-edit-modes button').nth(1).click();
      const conflictEdit = await inspectEdit();
      record(locale + ': modded mode dispatches the conflicting record-checked write',
        conflictEdit.slot_index === 43 && /^[a-f\d]{64}$/.test(conflictEdit.expected_record_sha256)
          && conflictEdit.patch.effects[0].index === 1);
      // Wave U9: live apply receipt must render next to .equipment-dock, and modded mode persists across row switch.
      record(locale + ': dock receipt appears next to equipment dock after live apply',
        await page.locator('.equipment-dock-stack .dock-notice').count() === 1);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 42, item_id: 171 }; });
      await move(page, 42);
      record(locale + ': modded mode persists when switching to another equipment row',
        await page.locator('.character-edit-modes button').nth(1).evaluate(el => el.classList.contains('active')));
      await page.locator('.character-edit-modes button').nth(0).click();
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 43, item_id: 171 }; });
      await move(page, 43);
      record(locale + ': legal mode persists when switching back to another equipment row',
        await page.locator('.character-edit-modes button').nth(0).evaluate(el => el.classList.contains('active')));
      // Verified open state with a temporarily absent cursor must not claim a closed menu.
      const selectionBeforeWaiting = await page.locator('[data-row^="equipment-"].selected').getAttribute('data-row');
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, slot_index: null }; });
      const waiting = { 'zh-CN': '持有物品菜单已打开，请在游戏中选中一件物品', 'en-US': 'The inventory menu is open. Select an item in the game.', 'ja-JP': '所持品メニューは開いています。ゲーム内でアイテムを選択してください。' };
      await page.waitForFunction(expected => document.querySelector('.character-follow-note')?.textContent === expected, waiting[locale]);
      record(locale + ': open menu without cursor waits without clearing the draft', await page.locator('[data-row^="equipment-"].selected').getAttribute('data-row') === selectionBeforeWaiting && await page.locator('[data-draft-state="unchanged"]').count() === 1);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 44, item_id: 0xbd6b }; });
      await move(page, 44);
      const soulName = { 'zh-CN': '魑魅的魂核', 'en-US': 'Sudama Soul Core', 'ja-JP': '魑魅の魂代' };
      record(locale + ': Sudama core is selected with its localized name', await page.locator('[data-row="equipment-44"]').getAttribute('class') === 'selected' && (await page.locator('[data-row="equipment-44"]').innerText()).includes(soulName[locale]));
      const namedShot = join(output, 'sudama-soul-core-' + runLabel + '-' + locale + '.png'); await page.screenshot({ path: namedShot }); evidence.screenshots.push(namedShot);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 45, item_id: 0xfffe }; }); await move(page, 45);
      record(locale + ': unlisted soul core keeps the exact ID and can be selected', await page.locator('[data-row="equipment-45"]').getAttribute('class') === 'selected' && (await page.locator('[data-row="equipment-45"]').innerText()).includes('0xFFFE'));
      record(locale + ': unknown name does not block existing-record fields', await page.locator('.character-value input').first().isEnabled());
      await page.locator('.character-value input').first().fill('50');
      const callsBeforeUnknown = await page.evaluate(() => window.__seed.calls.filter(call => call.method === 'runtime.character_edit').length);
      await page.locator('.character-detail .character-actions button.primary').click();
      record(locale + ': unverified equipment rules refuse a legal write',
        await page.evaluate(() => window.__seed.calls.filter(call => call.method === 'runtime.character_edit').length) === callsBeforeUnknown);
      await page.locator('.character-edit-modes button').nth(1).click();
      const unknownEdit = await inspectEdit();
      record(locale + ': modded mode permits editing an unverified record',
        unknownEdit.slot_index === 45 && unknownEdit.patch.effects[0].value === 50);
      const unknownShot = join(output, 'unknown-soul-core-' + runLabel + '-' + locale + '.png'); await page.screenshot({ path: unknownShot }); evidence.screenshots.push(unknownShot);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 46, item_id: 0x8e02 }; });
      await move(page, 46);
      const dlcReason = { 'zh-CN': '当时的授权记录', 'en-US': 'entitlement', 'ja-JP': '入手時の利用権' }[locale];
      const dlcBadge = page.locator('[data-row="equipment-50"] .character-verdict.unverified');
      await dlcBadge.waitFor();
      requireCheck(locale + ': a conditional native DLC drop keeps its reason and pending verdict',
        (await dlcBadge.getAttribute('title')).includes(dlcReason));
      const originReason = { 'zh-CN': '原件的取得条件', 'en-US': 'acquisition conditions', 'ja-JP': '元の装備の入手条件' }[locale];
      const originBadge = page.locator('[data-row="equipment-51"] .character-verdict.unverified');
      await originBadge.waitFor();
      requireCheck(locale + ': reproduced affixes alone retain the pending acquisition reason',
        (await originBadge.getAttribute('title')).includes(originReason));
      const accessoryPicker = page.locator('.character-effects .effect-picker input').nth(1);
      const effectOptions = page.locator('.character-effects .effect-picker-list button[role="option"]');
      const enabledEffectOptions = page.locator('.character-effects .effect-picker-list button[role="option"]:not([aria-disabled="true"])');
      const categoryWords = {
        'zh-CN': ['同类词条超过自然生成上限', '效果持续力', '水属性伤害'],
        'en-US': ['Too many effects in this category for a natural drop', 'Effect Duration', 'Water Damage'],
        'ja-JP': ['同じカテゴリの特殊効果が自然生成の上限を超えています', '効果持続力', '水ダメージ'],
      }[locale];
      const inlineCategoryWords = {
        'zh-CN': ['同类上限冲突', '效果持续力', '水属性伤害'],
        'en-US': ['category cap', 'Effect Duration', 'Water Damage'],
        'ja-JP': ['同分類上限で競合', '効果持続力', '水ダメージ'],
      }[locale];
      const showsPair = text => categoryWords.every(word => text.includes(word));
      const showsInlinePair = text => inlineCategoryWords.every(word => text.includes(word));
      await page.locator('.character-edit-modes button').nth(0).click();
      await accessoryPicker.focus();
      await accessoryPicker.fill('0xE6FD');
      requireCheck(locale + ': legal accessory picker hides the conflicting category effect', await enabledEffectOptions.count() === 1);
      await accessoryPicker.fill('0x5B82');
      requireCheck(locale + ': legal accessory picker retains another category', await enabledEffectOptions.count() === 2);
      record(locale + ': allowed accessory has no draft findings', await page.locator('.character-findings li').count() === 0);
      await accessoryPicker.press('Escape');
      await page.locator('.character-edit-modes button').nth(1).click();
      await accessoryPicker.focus();
      await accessoryPicker.fill('0xE6FD');
      await effectOptions.nth(1).click();
      const inlineCapTexts = await page.locator('.character-row-conflict-note').allInnerTexts();
      const bottomCapTexts = await page.locator('.character-findings li').allInnerTexts();
      const capacityExplanation = [...inlineCapTexts, ...bottomCapTexts].join('\n');
      // #88: the choice above is offered first where the slot allows it, never where it does not.
      const recentRows = page.locator('.character-effects .effect-picker-list [data-recent] button[role="option"]');
      const recentIds = () => recentRows.evaluateAll(rows => rows.map(row => Number(row.dataset.effectId)));
      const chosen = 0xE6FD;
      await accessoryPicker.click();
      const offered = await recentIds();
      record(locale + ': the last chosen affix leads the recent list', offered[0] === chosen && offered.length <= 8, JSON.stringify(offered));
      record(locale + ': a recent affix is listed once', await page.locator(`.character-effects .effect-picker-list [data-effect-id="${chosen}"]`).count() === 1);
      const recentHead = page.locator('.character-effects .effect-picker-recent-head').first();
      record(locale + ': the recent list is titled in this language', (await recentHead.innerText()).includes(
        {'zh-CN': '最近用过', 'en-US': 'Recently used', 'ja-JP': '最近使った効果'}[locale]));
      await page.screenshot({ path: join(output, 'recent-affixes-' + locale + '.png') });
      await accessoryPicker.fill('0x5B82');
      record(locale + ': typing searches the full list instead', await recentRows.count() === 0);
      await accessoryPicker.press('Escape');
      await page.locator('.character-edit-modes button').nth(0).click();
      await accessoryPicker.click();
      const usable = await page.locator('.character-effects .effect-picker-list button[role="option"]:not([aria-disabled="true"])')
        .evaluateAll(rows => rows.map(row => Number(row.dataset.effectId)));
      const legalRecent = await recentIds();
      record(locale + ': recent affixes never bypass the legal scope of a slot', !legalRecent.includes(chosen) && legalRecent.every(id => usable.includes(id)), JSON.stringify(legalRecent));
      await accessoryPicker.press('Escape');
      await page.locator('.character-edit-modes button').nth(1).click();
      await accessoryPicker.click();
      await page.locator('[data-action="clear-recent-effects"]').click();
      record(locale + ': clearing removes the recent list and keeps the picker open',
        await recentRows.count() === 0 && await accessoryPicker.getAttribute('aria-expanded') === 'true'
          && await page.evaluate(() => localStorage.getItem('nioh3-recent-effects-equipment')) === '[]');
      await accessoryPicker.press('Escape');
      record(locale + ': accessory capacity warning names both effects without duplicating bottom findings',
        showsInlinePair(capacityExplanation) && bottomCapTexts.length === 0, capacityExplanation);
      const draftVerdict = page.locator('.character-detail .character-verdict');
      record(locale + ': editor shows the draft conflict verdict with both effects',
        await draftVerdict.evaluate(element => element.classList.contains('unnatural')) && showsPair(await draftVerdict.getAttribute('title') ?? ''));
      record(locale + ': unapplied edits leave the saved verdict in the list',
        await page.locator('[data-row="equipment-46"] .character-verdict.natural').count() === 1);
      const savedExplanation = await page.locator('[data-row="equipment-47"] .character-verdict').getAttribute('title');
      record(locale + ': stored accessory verdict displays the same category conflict', showsPair(savedExplanation ?? ''), savedExplanation);
      const conflictShot = join(output, 'accessory-category-conflict-' + locale + '.png');
      await page.screenshot({ path: conflictShot });
      evidence.screenshots.push(conflictShot);
      const capacityEdit = await inspectEdit();
      record(locale + ': modded mode allows writing a category-conflicting accessory edit',
        capacityEdit.slot_index === 46 && capacityEdit.patch.effects[0].effect_id === 0xe6fd);
      record(locale + ': the post-edit refresh restores the stored fixture verdict',
        await page.locator('.character-detail .character-verdict.natural').count() === 1);
      await accessoryPicker.focus();
      await accessoryPicker.fill('0xD4F0');
      await effectOptions.nth(1).click();
      record(locale + ': editor detects an ordinary draw repeating an innate group',
        await page.locator('.character-row-conflict-note').count() === 2
        && await page.locator('.character-findings li').count() === 0);
      await revert.click();
      await accessoryPicker.focus();
      await accessoryPicker.fill('0xDCA9');
      await effectOptions.nth(1).click();
      record(locale + ': a weapon effect in an accessory slot receives a draft failure',
        await page.locator('.character-row-conflict-note').count() === 1
        && await page.locator('.character-findings li').count() === 0
        && await page.locator('.character-detail .character-verdict.unnatural').count() === 1);
      await revert.click();
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 52, item_id: 0x8e02 }; });
      await move(page, 52);
      await page.locator('.character-detail .character-verdict.unverified').waitFor();
      await page.locator('.character-edit-modes button').nth(1).click();
      await accessoryPicker.focus();
      await accessoryPicker.fill('0xE6FD');
      await effectOptions.nth(1).click();
      requireCheck(locale + ': a definite draft violation overrides the stored pending badge',
        await page.locator('.character-detail .character-verdict.unnatural').count() === 1);
      await revert.click();
      await page.locator('.character-detail .character-verdict.unverified').waitFor();
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 42, item_id: 171 }; }); await move(page, 42);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 48, item_id: 0x27bf }; });
      await move(page, 48);
      await page.locator('.character-edit-modes button').nth(0).click();
      await page.locator('.character-value input').first().fill('50');
      await page.locator('.character-detail .character-verdict.unnatural').waitFor();
      requireCheck(locale + ': incompatible runtime environments is shown inline without duplicate bottom findings',
        await page.locator('.character-row-conflict-note').count() >= 1
        && await page.locator('.character-findings li').count() === 0);
      const callsBeforeEnv = await page.evaluate(() => window.__seed.calls.filter(call => call.method === 'runtime.character_edit').length);
      await page.locator('.character-detail .character-actions button.primary').click();
      requireCheck(locale + ': legal mode refuses incompatible runtime environments',
        await page.evaluate(() => window.__seed.calls.filter(call => call.method === 'runtime.character_edit').length) === callsBeforeEnv);
      await page.locator('.character-edit-modes button').nth(1).click();
      const envEdit = await inspectEdit();
      requireCheck(locale + ': modded mode dispatches incompatible runtime environments', envEdit.slot_index === 48 && envEdit.patch.effects[0].value === 50);

      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 49, item_id: 0x066a }; });
      await move(page, 49);
      await page.locator('.character-edit-modes button').nth(0).click();
      await page.locator('.character-value input').first().fill('50');
      requireCheck(locale + ': skill-restricted accessory edit produces no bogus pending warning',
        await page.locator('.character-findings li').count() === 0
        && await page.locator('.character-row-conflict-note').count() === 0);
      const skillEdit = await inspectEdit();
      requireCheck(locale + ': legal skill-restricted accessory edit dispatches cleanly', skillEdit.slot_index === 49 && skillEdit.patch.effects[0].value === 50);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 42, item_id: 171 }; }); await move(page, 42);
      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 53, item_id: 0xa05e }; });
      await move(page, 53);
      await page.locator('.character-detail .character-verdict.unverified').waitFor();
      const ordinaryPicker = page.locator('.character-effects .effect-picker input').nth(2);
      await ordinaryPicker.focus();
      await ordinaryPicker.fill('0x3DA6');
      requireCheck(locale + ': legal ordinary picker excludes the skill-only effect', await enabledEffectOptions.count() === 1);
      await ordinaryPicker.fill('0xE6FD');
      requireCheck(locale + ': ordinary picker offers water damage beside the existing skill effect', await enabledEffectOptions.count() === 2);
      await effectOptions.nth(1).click();
      const ordinaryEdit = await inspectEdit();
      requireCheck(locale + ': editing an ordinary slot keeps the restricted entry byte-for-byte unrequested',
        ordinaryEdit.patch.effects.length === 1
          && ordinaryEdit.patch.effects[0].index === 2
          && ordinaryEdit.patch.effects[0].effect_id === 0xe6fd, ordinaryEdit);
      await page.locator('[data-draft-state="unchanged"]').waitFor();

      await page.evaluate(() => {
        window.__seed.holdStarValues = true;
        window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 54, item_id: 0xf5ca };
      });
      await page.locator('[data-row="equipment-54"]').click();
      await page.locator('[data-row="equipment-54"].selected').waitFor();
      const starEditor = page.locator('.character-effects tbody tr').nth(1);
      const starPicker = starEditor.locator('.effect-picker input');
      const highest = starEditor.locator('.character-value button').filter({ hasText: new RegExp('^' + w.max + '$') });
      await highest.waitFor();
      await starPicker.focus();
      await starPicker.fill('0xCDCC');
      await effectOptions.nth(1).click();
      await page.waitForFunction(() => !!window.__seed.releaseStarValues);
      requireCheck(locale + ': selected star shows its own maximum immediately', await starEditor.locator('.character-value input').inputValue() === '240');
      requireCheck(locale + ': previous effect maximum is unavailable during the range load', await highest.count() === 0);
      await page.evaluate(() => window.__seed.releaseStarValues());
      await highest.click();
      const starEdit = (await inspectEdit()).patch.effects[0];
      requireCheck(locale + ': highest star value and its original roll are sent together',
        starEdit.effect_id === 0xcdcc && starEdit.value === 240 && starEdit.roll === 100 && starEdit.star === true, starEdit);
      await page.locator('[data-draft-state="unchanged"]').waitFor();

      await page.evaluate(() => { window.__seed.cursor = { menu_open: true, container: 'equipment', slot_index: 55, item_id: 0xf5ca }; });
      await page.locator('[data-row="equipment-55"]').click();
      await page.locator('[data-row="equipment-55"].selected').waitFor();
      await highest.click();
      const repairedEdit = (await inspectEdit()).patch.effects[0];
      requireCheck(locale + ': highest repairs a diagnosed stored roll even at the same displayed value',
        repairedEdit.effect_id === 0xcdcc && repairedEdit.value === 240 && repairedEdit.roll === 100, repairedEdit);
      await page.locator('[data-draft-state="unchanged"]').waitFor();

      // Quantity edits share the same explicit status, while currencies remain independent.
      await page.evaluate(() => { window.__seed.cursor.menu_open = false; });
      await page.locator('[data-rail=items]').click();
      await page.locator('[data-row="items-8001"]').click();
      await page.locator('.character-detail .character-fields input').fill('6');
      record(locale + ': quantity edits show the localized status', await page.locator('[data-draft-state="changed"]').innerText() === w.changed);
      await itemRevert.click();
      record(locale + ': quantity revert clears the status', await page.locator('[data-draft-state="unchanged"]').innerText() === w.unchanged);
      const note = page.locator('.character-detail aside[role="note"]');
      assert.equal(await note.count(), 0);
      await page.locator('[data-row="items-27263"]').click();
      const gain = { 'zh-CN': '增加修罗血玉', 'en-US': 'Gain Shura Blood Jade', 'ja-JP': '修羅の血玉を増やす' };
      requireCheck(locale + ': Jade warning explains synchronized gain', (await note.innerText()).includes(gain[locale]));
      assert.equal(await page.locator('.character-detail .character-fields input').inputValue(), '7');
      const sourceMode = await page.locator('.character-modes button').first().evaluate(b=>b.classList.contains('active')) ? 'live' : 'save';
      await page.locator('.character-detail .character-fields input').fill('8');
      assert.ok(await note.getByRole('button').isDisabled());
      assert.ok((await note.locator('#jade-navigation-help').innerText()).length>10);
      await itemRevert.click();
      await note.getByRole('button').click();
      assert.equal(await page.locator('.jade-resources header select').inputValue(),sourceMode);
      await page.locator('#player-shura-jade-tab[aria-selected="true"]').waitFor();
      await page.locator('nav.nav > button').nth(4).click();
      await page.locator('nav.nav > button').nth(5).click();
      await page.locator('#player-prestige-tab[aria-selected="true"]').waitFor();
      record(locale + ': Jade shortcut and normal Player Editor entry select distinct tabs', true);
    }
    const mutations = await page.evaluate(() => window.__seed.calls.filter(call => !call.inspection && /commit|prepare_character_edit|character_edit|add_equipment/.test(call.method)));
    record(locale + ': no unapproved mutation requested', mutations.length === 0, mutations, 'harness');
    if (!nativePage) await page.close();
  }
  if (!nativePage && runLabel !== 'before') {
    const page = await openEditor('zh-CN');
    await page.evaluate(() => { window.__seed.batch = 1; });
    await page.locator('.character-toolbar .character-modes button').nth(1).click();
    await page.locator('.character-toolbar .character-modes button.active').filter({hasText:'修改存档文件'}).waitFor();
    const confirm = page.locator('[data-action=confirm-character-plan]');
    const plus = page.locator('.character-detail .character-fields input').nth(2);
    const stage = async (slot, value, previous) => {
      await page.locator('[data-row="equipment-'+slot+'"]').click();
      await page.locator('.character-edit-modes button').nth(1).click();
      assert.equal(await plus.inputValue(), String(previous));
      await plus.fill(String(value));
      await page.locator('.character-detail .character-actions button.primary').click();
      await page.locator('.character-save-plan').getByText(new RegExp('→ '+value+'$')).first().waitFor();
      assert.equal(await confirm.isChecked(),false);
    };
    await stage(42,11,0);
    await confirm.check();
    await stage(43,12,0);
    await stage(42,13,11);
    const batch = await page.evaluate(() => window.__seed.calls.filter(call=>call.method==='save.prepare_character_edit').at(-1).params.equipment);
    assert.deepEqual(batch.map(entry=>[entry.slot_index,entry.patch.plus]),[[42,13],[43,12]]);
    await confirm.check();
    assert(await page.locator('[data-action=commit-character-plan]').isEnabled());
    await page.locator('[data-action=discard-character-plan]').click();
    await page.locator('.character-save-plan').waitFor({state:'hidden'});
    assert.equal(await plus.inputValue(),'0');
    record('Same-name gear retains separate slots, replaces one staged draft and discards together',true);
    await page.close();
  }
  if (!nativePage && runLabel !== 'before') {
    const page = await openEditor('zh-CN', 'ready', '?pc3');
    await page.locator('[data-row="equipment-48"]').click();
    await page.locator('.character-detail .equipment-favorite').click();
    await page.locator('.character-sections button').nth(1).click();
    await page.locator('[data-rail="收藏"]').click();
    await page.evaluate(() => { window.review.copyText = async code => { window.__seed.code = code; }; });
    await page.locator('.favorite-actions .loadout-copy-one').first().click();
    const original = await page.evaluate(() => window.__seed.code);
    assert.match(original,/^N3E[123]-[A-Za-z0-9_-]+$/);
    await page.evaluate(() => { window.__seed.code = null; });
    await page.locator('.favorite-actions .loadout-copy-one').first().click({modifiers:['Shift']});
    const previous = await page.evaluate(() => window.__seed.code);
    assert.match(previous,/^N3E[12]-[A-Za-z0-9_-]+$/);
    assert.ok(original.length <= previous.length);
    await page.locator('.favorite-actions .character-queue-remove').first().click();
    const paste = page.locator('[data-field=loadout-code]');
    await paste.fill(original.slice(0,9)+' '+original.slice(9));
    await paste.press('Enter');
    await page.locator('.favorite-actions .loadout-copy-one').first().waitFor();
    assert.equal(await paste.inputValue(), '');
    await paste.fill(previous);
    await page.locator('[data-action=import-loadout]').click();
    assert.equal(await page.locator('.favorite-actions .loadout-copy-one').count(),1);
    await page.evaluate(() => { window.__seed.code = null; });
    await page.locator('[data-action=copy-favorites-loadout]').click();
    assert.equal(await page.evaluate(() => window.__seed.code), original);
    record('Favorite code survives copy, removal, keyboard import, duplicate import and collection copy',true);
    await page.locator('[data-action=queue-favorites]').click();
    await page.locator('.character-list .favorite-actions').first().locator('..').click();
    const queueManual = page.locator('[data-action=queue-manual-equipment]');
    const marker = page.locator('[data-action=repair-star]').first();
    await queueManual.click();
    for (const on of [true, false]) {
      await marker.click();
      assert.equal(await marker.getAttribute('aria-pressed'), String(on));
      await queueManual.click();
    }
    const requests = await page.locator('[data-equipment-request]').evaluateAll(nodes =>
      nodes.map(node => JSON.parse(node.dataset.equipmentRequest)));
    assert.deepEqual(requests[0], requests[1]);
    assert.deepEqual(requests.map(request => request.effects[0].star), [false, false, true, false]);
    record('Direct and edited favorites agree and both explicit star overrides reach queued JSON', true, requests);
    await page.locator('.character-queue > button').last().click();
    await page.locator('.character-sections button').first().click();
    await page.evaluate(() => { window.__seed.batch = 1; });
    const detail = page.locator('.character-detail');
    const rarity = detail.locator('.character-fields input').nth(3);
    const setPlus = detail.getByRole('checkbox', { name: /^套装\+/ });
    const lock = detail.getByRole('checkbox', { name: /^保护/ });
    const enabledSetPlus = setPlus.and(page.locator(':enabled'));
    const apply = detail.locator('.character-actions button.primary');
    const select = async slot => {
      const row = page.locator('[data-row="equipment-' + slot + '"]');
      const current = page.locator('tr[data-row^="equipment-"].selected');
      const previous = await current.count() ? await current.getAttribute('data-row') : null;
      const leaveDirty = previous && previous !== 'equipment-' + slot &&
        await detail.locator('[data-draft-state="changed"]').count() > 0;
      await row.click();
      const departure = page.locator('dialog.review-departure');
      if (leaveDirty) {
        // Several independent fixtures intentionally abandon an edited row.
        // Prove Stay keeps it before consenting to a different selection.
        await departure.waitFor();
        await page.keyboard.press('Escape');
        await departure.waitFor({state:'detached'});
        assert.equal(await current.getAttribute('data-row'), previous);
        assert.equal(await detail.locator('[data-draft-state="changed"]').count(), 1);
        await current.click();
        assert.equal(await detail.locator('[data-draft-state="changed"]').count(), 1);
        await row.click();
        await departure.locator('[data-action="discard-unsubmitted"]').click();
        await departure.waitFor({state:'detached'});
      } else assert.equal(await departure.count(), 0);
      await page.locator('[data-row="equipment-' + slot + '"].selected').waitFor();
    };
    const modded = detail.locator('.character-edit-modes button').nth(1);
    const checkSetPlus = async (name, checked, enabled) => {
      await setPlus.waitFor();
      requireCheck(name, await setPlus.isChecked() === checked && await setPlus.isEnabled() === enabled);
    };
    const stage = async (name, slot, expected) => {
      const count = await page.evaluate(() => window.__seed.batch);
      await apply.click();
      await page.waitForFunction(count => window.__seed.batch === count + 1, count);
      await detail.locator('[data-draft-state="unchanged"]').waitFor();
      const patch = await page.evaluate(slot => {
        const edit = window.__seed.calls.findLast(call => call.method === 'save.prepare_character_edit');
        return edit.params.equipment.find(entry => entry.slot_index === slot).patch;
      }, slot);
      assert.deepEqual(patch, expected, name);
      record(name, true, patch);
    };

    await select(44);
    await checkSetPlus('Legal mode protects a stored R5 Set Bonus+', true, false);
    requireCheck('Set Bonus+ is rendered inside the Set row value cell and absent from the drop row',
      await detail.locator('.character-effects td .character-set-plus-slot input[type=checkbox]').count() === 1
      && await detail.locator('.character-drop-row .character-set-plus-slot').count() === 0);
    await modded.click();
    await rarity.fill('4');
    await checkSetPlus('An actual downgrade suppresses the stored R5 flag', false, false);
    await rarity.fill('');
    await rarity.fill('5');
    await enabledSetPlus.waitFor();
    await checkSetPlus('Modded inherits the stored flag after R5 to R4 to empty to R5', true, true);
    await lock.check();
    await stage('Restoring R5 prepares exactly the lock change', 44, { locked: true });
    await page.locator('[data-action=discard-character-plan]').click();
    await page.locator('.character-save-plan').waitFor({ state: 'hidden' });

    await select(42);
    await page.waitForTimeout(50);
    requireCheck('Ordinary R4 fixed-set item renders no Set Bonus+ control', await setPlus.count() === 0);
    await rarity.fill('5');
    await setPlus.check();
    await setPlus.uncheck();
    await setPlus.check();
    await rarity.fill('4');
    await setPlus.waitFor({ state: 'hidden' });
    requireCheck('R4 rarity revert immediately hides and clears the pending repair', await setPlus.count() === 0);
    await rarity.fill('5');
    await enabledSetPlus.waitFor();
    await checkSetPlus('Returning to eligible R5 does not revive the cancelled repair', false, true);
    await setPlus.check();
    await rarity.fill('4');
    await lock.check();
    await stage('Reverted R4 accepts a lock-only patch with Set Bonus+ omitted', 42, { locked: true });

    await select(43);
    await setPlus.check();
    await page.evaluate(() => { window.__seed.failSetRules = true; });
    await detail.locator('.character-fields input').first().fill('182');
    await detail.locator('.character-set-plus-fallback').getByText('重试').waitFor();
    await checkSetPlus('Failed rules preserve pending repair without allowing edits', true, false);
    assert(await apply.isDisabled());
    await page.evaluate(() => { window.__seed.failSetRules = false; });
    await detail.locator('.character-set-plus-fallback').getByText('重试').click();
    await enabledSetPlus.waitFor();
    await checkSetPlus('Retry restores verified repair intent', true, true);
    await detail.locator('.character-fields input').first().fill('180');
    await enabledSetPlus.waitFor();
    await checkSetPlus('Legal mode allows cancelling a checked missing-bit R5 repair', true, true);
    await setPlus.uncheck();
    await lock.check();
    await stage('R5 repair cancellation accepts a lock-only patch with Set Bonus+ omitted', 43, { locked: true });

    await select(44);
    const legal = detail.locator('.character-edit-modes button').nth(0);
    await modded.click();
    await setPlus.uncheck();
    await detail.locator('[data-draft-state="changed"]').waitFor();
    await legal.click();
    await checkSetPlus('Switching to Legal restores a checked and protected stored flag', true, false);
    await detail.locator('[data-draft-state="unchanged"]').waitFor();
    await modded.click();
    await checkSetPlus('Returning to Modded starts with the stored flag checked', true, true);
    await setPlus.uncheck();
    await rarity.fill('4');
    await rarity.fill('5');
    await enabledSetPlus.waitFor();
    await checkSetPlus('Modded preserves an explicit clear through a rarity round trip', false, true);
    await stage('Modded mode stages an explicit clear of a stored R5 Set Bonus+', 44, { set_bonus_plus: false });
    await legal.click();
    await checkSetPlus('Legal also drops a clear from the current draft after staging it', true, false);
    await detail.locator('.equipment-dock').getByRole('button', { name: '取消', exact: true }).click();
    await checkSetPlus('Restoring the staged clear also restores Modded mode', false, true);
    await page.locator('[data-row="equipment-44"] .pin-toggle').click();
    await checkSetPlus('The favorite shortcut preserves Modded mode and the staged clear', false, true);

    await select(45);
    await checkSetPlus('Imported R4 keeps its stored Set Bonus+ visible and disabled', true, false);
    await modded.click();
    await checkSetPlus('Modded mode leaves an ineligible imported R4 Set Bonus+ disabled', true, false);
    await lock.check();
    await stage('Imported R4 accepts a lock-only patch with Set Bonus+ omitted', 45, { locked: true });

    await select(43);
    await setPlus.check();
    await page.evaluate(() => {
      window.__seed.holdSetRules = true;
      window.__seed.ineligibleSetRules = true;
    });
    const level = detail.locator('.character-fields input').first();
    await level.fill('181');
    await page.waitForFunction(() => !!window.__seed.releaseSetRules);
    await checkSetPlus('Waiting for rules keeps the pending repair visible and disables the control', true, false);
    await page.evaluate(() => { window.__seed.releaseSetRules(); });
    await detail.getByText('合法上限：999', { exact: true }).waitFor();
    await stage('Resolved ineligible rules drop the pending repair from the patch', 43, { level: 181, locked: true });
    await page.evaluate(() => { window.__seed.ineligibleSetRules = false; });
    await level.fill('180');
    await enabledSetPlus.waitFor();
    await checkSetPlus('Fresh eligible rules do not restore an abandoned repair', false, true);
    await select(46);
    await modded.click();
    await detail.getByText('地狱武器与强化武技不能同时保留。').waitFor();
    assert(await apply.isDisabled());
    await detail.locator('[data-action=clear-weapon-skill]').click();
    assert.equal(await detail.locator('[data-action=weapon-skill]').inputValue(), '41288');
    await stage('Clear Enhanced preserves Hell and its skill', 46, { enhanced_skill: 0 });
    await select(47);
    await modded.click();
    assert(await apply.isDisabled());
    await detail.locator('[data-action=clear-weapon-skill]').filter({ hasText: /^普通$/ }).click();
    await stage('Unsupported Hell explicitly returns to Normal', 47, { hell: false, hell_skill: 0 });
    await select(48);
    await detail.locator('[data-mode=enhanced]').click();
    await level.fill('181');
    await enabledSetPlus.waitFor();
    assert(await apply.isDisabled());
    assert.equal(await detail.locator('.weapon-skill-row').getAttribute('data-weapon-draft'), 'enhanced_pending');
    await detail.locator('[data-mode=normal]').click();
    await modded.click();
    await setPlus.check();
    await detail.locator('.effect-picker input').first().focus();
    await detail.locator('.effect-picker-list button[role="option"]').first().click();
    await detail.locator('.character-set-plus-fallback').getByText('套装+ 待确认').waitFor();
    await checkSetPlus('Empty Set row preserves a disabled fallback', true, false);
    assert(await apply.isDisabled());
    await select(49);
    await modded.click();
    await detail.locator('.character-set-plus-fallback').getByText('套装+ 待确认').waitFor();
    await checkSetPlus('Replaced Set row keeps the stored marker disabled', true, false);
    assert.equal(await detail.locator('.character-effects .character-set-plus-slot').count(), 0);
    record('Weapon conflicts and pending mode survive rule refresh', true);

    // Bug 3: Held R5 Hell Saw (0x3ACE) + Inari Grace (0x4FA3) via blacksmith_graces has ZERO red border and shows smith info note.
    await select(50);
    await legal.click();
    const hellSawSlot5 = detail.locator('.character-effects tbody tr').nth(5);
    await hellSawSlot5.locator('[data-info-code="blacksmith_temperable_grace"]').waitFor();
    assert.equal(await hellSawSlot5.getAttribute('data-conflict'), null, 'Smith Grace row must have zero conflict border');
    assert.equal(await hellSawSlot5.locator('.character-row-conflict-note').count(), 0, 'Smith Grace row must have zero mismatch error note');
    assert.equal(await hellSawSlot5.locator('.character-value input').count(), 0, 'Legal Grace row hides numeric input');
    const hellSawPickerVal = await hellSawSlot5.locator('.effect-picker input').inputValue();
    assert.ok(hellSawPickerVal.includes('铁匠铺洗练'), `Expected smith badge on slot 5 label, got: ${hellSawPickerVal}`);
    assert.equal(await page.locator('[data-row="equipment-50"] .character-info-pill').innerText(), '铁匠铺洗练');
    record('Bug 3: R5 Hell Saw Inari Grace renders cleanly with blacksmith temper badge', true);

    const pick = async (tr, text) => {
      const input = tr.locator('.effect-picker input');
      await input.click();
      await input.fill(text);
      await tr.locator('.effect-picker-list button[role="option"]').nth(1).click({timeout:3000});
    };
    await modded.click();
    await hellSawSlot5.locator('.character-value input').fill('7');
    await legal.click();
    await lock.check();
    await stage('Returning to Legal drops hidden Inari override',50,{locked:true});
    await pick(hellSawSlot5,'0xEB61');
    assert.equal(await hellSawSlot5.locator('[data-info-code]').count(),0);
    assert.equal(await page.locator('[data-row="equipment-50"] .character-info-pill').count(),1);
    record('Natural Grace replaces persisted smith note in draft only',true);

    // Bug 4: Modded Grace slot -> ordinary affix (0xEA53) exposes numeric input and protects manual edits from late async effect_values.
    await modded.click();
    assert.equal(await hellSawSlot5.locator('.character-value input').count(), 1, 'Modded Grace exposes raw numeric input');
    assert.equal(await hellSawSlot5.locator('.character-raw-hint').count(), 1, 'Modded Grace displays non-blocking raw-value hint');
    await page.evaluate(() => { window.__seed.holdRaceValues = true; });
    await hellSawSlot5.locator('.effect-picker input').click();
    await hellSawSlot5.locator('.effect-picker input').fill('0xEA53');
    await hellSawSlot5.locator('.effect-picker-list button[role="option"]').nth(1).click();
    await page.waitForFunction(() => !!window.__seed.releaseRaceValues);
    const slot5Num = hellSawSlot5.locator('.character-value input');
    assert.equal(await slot5Num.inputValue(), '0', 'ID change must discard old value and initialize to 0 before async resolves');
    await slot5Num.fill('777');
    await pick(hellSawSlot5,'0xEA53');
    assert.equal(await slot5Num.inputValue(),'777');
    await page.evaluate(() => { window.__seed.releaseRaceValues(); });
    await page.waitForTimeout(80);
    assert.equal(await slot5Num.inputValue(), '777', 'Manual edit must survive late async effect_values response');
    assert.equal(await hellSawSlot5.locator('.character-raw-hint').count(), 0, 'Ordinary affix in Grace slot has no raw-value warning');
    record('Bug 4: Modded Grace->ordinary numeric input and async race guard verified', true);

    await pick(hellSawSlot5,'0x29AF');
    assert.equal(await hellSawSlot5.locator('.character-raw-hint').count(),1);
    await select(67);
    await legal.click();
    const firstRow = detail.locator('.character-effects tbody tr').first();
    await firstRow.locator('.character-value input').waitFor({state:'hidden'});
    await modded.click();
    await firstRow.locator('.character-raw-hint').waitFor();
    record('Definition-backed flag-only innate and out-of-pool Ninja Grace',true);
    await select(44);
    await firstRow.locator('.character-value input').fill('7');
    await legal.click();
    await lock.check();
    await stage('Legal drops hidden Set raw value',44,{locked:true});
    for (const slot of [64,65,66]) {
      await select(slot);
      await modded.click();
      if (slot===64) await page.evaluate(()=>{window.__seed.holdFixed=true;});
      await pick(firstRow,'0xF6B6');
      await legal.click();
      if (slot===64) {
        await page.waitForFunction(()=>!!window.__seed.releaseFixed);
        const before = await page.evaluate(()=>window.__seed.batch);
        await apply.click();
        assert.equal(await page.evaluate(()=>window.__seed.batch),before);
        await page.evaluate(()=>{window.__seed.holdFixed=false;window.__seed.releaseFixed();});
      }
      await stage('Set definition restores 60 on control '+slot,slot,{effects:[{index:0,effect_id:63158,value:60,roll:100,star:false}]});
    }
    await select(68);
    await pick(hellSawSlot5,'0x4FA3');
    const beforeLocked = await page.evaluate(()=>window.__seed.batch);
    await apply.click();
    assert.equal(await page.evaluate(()=>window.__seed.batch),beforeLocked);
    record('Locked Grace rejects smith conversion without clearing the lock',true);
    const smithPatch = {effects:[{index:5,effect_id:0x4fa3,value:0,roll:99,star:false}]};
    for (const slot of [60,61,62,63]) {
      await select(slot);
      if (slot%2) await modded.click();
      await pick(hellSawSlot5,'0x4FA3');
      await legal.click();
      await stage('Legal Save smith roll from '+[0,98,99,100][slot-60],slot,smithPatch);
    }

    // Bug 5: PC3 Yokai weapon (30572) innate collision (63158 / 0xF6B6) renders numeric input in Legal mode (NOT Set).
    await select(51);
    await legal.click();
    const yokaiRow = detail.locator('.character-effects tbody tr').nth(0);
    await yokaiRow.locator('.character-value input').waitFor();
    assert.equal(await yokaiRow.locator('.character-value input').inputValue(), '12');
    assert.equal(await yokaiRow.getAttribute('data-conflict'), null);
    record('Bug 5: PC3 Yokai innate 63158 renders numeric input in Legal mode', true);

    await page.locator('[data-action=discard-character-plan]').click();
    await page.locator('.character-toolbar .character-modes button').first().click();
    for (const slot of [60,61,62,63]) {
      await select(slot);
      if (slot%2) await modded.click();
      await pick(hellSawSlot5,'0x4FA3');
      await legal.click();
      await page.evaluate(()=>{window.__seed.inspectEdit=true;});
      await apply.click();
      await page.waitForFunction(()=>!window.__seed.inspectEdit);
      const edit = await page.evaluate(()=>window.__seed.calls.findLast(c=>c.inspection).params.equipment[0]);
      assert.equal(edit.slot_index,slot);
      assert.deepEqual(edit.patch,smithPatch);
      await detail.locator('[data-draft-state="unchanged"]').waitFor();
    }
    record('Live smith patch independent of all four source rolls',true);
    await modded.click();
    await detail.locator('.character-fields input').first().fill('189');
    await page.evaluate(()=>{window.__seed.holdRaceValues=true;window.__seed.releaseRaceValues=null;});
    await pick(hellSawSlot5,'0xEA53');
    await page.waitForFunction(()=>!!window.__seed.releaseRaceValues);
    await page.evaluate(()=>{window.__seed.adoptZero=true;window.__seed.inspectEdit=true;});
    await apply.click();
    await page.waitForFunction(()=>!window.__seed.adoptZero);
    await detail.locator('[data-draft-state="unchanged"]').waitFor();
    await page.evaluate(()=>window.__seed.releaseRaceValues());
    await page.waitForTimeout(80);
    assert.equal(await slot5Num.inputValue(),'0');
    assert.equal(await detail.locator('[data-draft-state="unchanged"]').count(),1);
    record('Adopted Modded zero survives late default',true);
    await page.close();
  }
  if (nativePage && runLabel !== 'before') {
    await nativePage.evaluate(() => window.review.windowAction('maximize'));
    await pause(300);
    await nativePage.locator('[data-row="items-8001"]').click();
    await nativePage.locator('.character-detail .character-fields input').fill('6');
    const geometry = await nativePage.locator('[data-draft-state="changed"]').evaluate(element => {
      const rect = element.getBoundingClientRect();
      return { left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom, width: innerWidth, height: innerHeight, dpr: devicePixelRatio };
    });
    record('native maximized draft status remains visible', geometry.left >= 0 && geometry.right <= geometry.width && geometry.top >= 0 && geometry.bottom <= geometry.height, geometry);
    const shot = join(output, 'character-draft-' + runLabel + '-maximized.png');
    await nativePage.screenshot({ path: shot });
    evidence.screenshots.push(shot);
    await nativePage.evaluate(() => window.review.windowAction('maximize'));
  }
  if (!options.exe) {
    const page = await openEditor('zh-CN');
    await page.locator('[data-row="equipment-42"]').click();
    const before = await page.evaluate(() => window.__seed.calls.filter(call => call.method === 'runtime.character_snapshot').length);
    await page.evaluate(() => window.dispatchEvent(new Event('nioh3:compatibility-accepted')));
    await page.locator('[data-row="equipment-42"]').waitFor({ state: 'detached' });
    requireCheck('compatibility acceptance clears live rows and prompts a reload',
      (await page.locator('.character-page').innerText()).includes('请重新读取角色后再修改'));
    await page.locator('.character-toolbar').getByRole('button', { name: '重新读取', exact: true }).click();
    await page.locator('[data-row="equipment-42"]').waitFor();
    requireCheck('explicit reload fetches a new live snapshot after compatibility acceptance',
      await page.evaluate(count => window.__seed.calls.filter(call => call.method === 'runtime.character_snapshot').length === count + 1, before));
    await page.locator('[data-row="equipment-42"]').click();
    const level=page.locator('.character-detail .character-fields input').first();
    const original=await level.inputValue();
    await level.fill('193');
    await page.locator('[data-draft-state="changed"]').waitFor();
    const write=page.locator('.character-detail').getByRole('button',{name:'应用修改',exact:true});
    const counts=()=>page.evaluate(()=>({
      snapshots:window.__seed.calls.filter(call=>call.method==='runtime.character_snapshot').length,
      writes:window.__seed.calls.filter(call=>call.method==='runtime.character_edit').length,
    }));
    const beforeDirty=await counts();
    await page.evaluate(()=>{
      window.dispatchEvent(new Event('nioh3:compatibility-accepted'));
      window.dispatchEvent(new Event('nioh3:compatibility-accepted'));
    });
    const discard=page.locator('[data-action="discard-stale-live-draft"]');
    await discard.waitFor();
    await write.evaluate(button=>button.click());
    requireCheck('dirty live draft remains visible and cannot write or reload implicitly',
      await level.inputValue()==='193'&&await level.isDisabled()&&await write.isDisabled()&&
      await page.locator('[data-draft-state="changed"]').isVisible()&&
      JSON.stringify(await counts())===JSON.stringify(beforeDirty));
    await discard.click();
    await page.locator('[data-row="equipment-42"]').click();
    const afterDirty=await counts();
    requireCheck('explicit discard reloads live character without replaying edits',
      await level.inputValue()===original&&await level.isEnabled()&&
      afterDirty.snapshots===beforeDirty.snapshots+1&&afterDirty.writes===beforeDirty.writes);
    await page.close();
  }
  }
  record('no browser page errors', browserErrors.length === 0, browserErrors);
} catch (error) {
  evidence.failures.push({ phase: 'fatal', message: error.message, stack: error.stack });
} finally {
  evidence.status = evidence.failures.length ? 'failed' : 'passed';
  evidence.pass = evidence.status === 'passed';
  if (nativePage || child) {
    try { await closeSession(session, child); } catch (error) { evidence.failures.push({ phase: 'close', message: error.message }); }
    evidence.status = evidence.failures.length ? 'failed' : 'passed';
    evidence.pass = evidence.status === 'passed';
  } else if (context) await context.close();
  if (server) await new Promise(done => server.close(done));
  if (!nativePage && profilePath.startsWith(resolve(profileRoot) + sep)) await rm(profilePath, { recursive: true, force: true });
  const jsonPath = join(output, 'verify-character-draft-' + runLabel + '.json');
  await writeFile(jsonPath, JSON.stringify(evidence, null, 2) + '\n', 'utf8');
  console.log(JSON.stringify({ status: evidence.status, passed: evidence.checks.filter(x => x.passed).length, total: evidence.checks.length, failures: evidence.failures, evidence: jsonPath }, null, 2));
  if (!evidence.pass) process.exitCode = 1;
}
