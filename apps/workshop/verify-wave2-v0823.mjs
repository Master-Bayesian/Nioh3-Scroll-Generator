/**
 * Wave 2 (v0.8.23) offline Chromium browser acceptance suite.
 * Covers FB-01, FB-02, FB-03, FB-04, FB-05/06 (all 11 closed exclusion reasons + 820x850 @ 150%),
 * and FB-07 (武家庇佑 terminology + clean Shrine preset shortcuts) across zh-CN, en-US, ja-JP.
 * Uses production Workshop bundle and synthetic read-only mock bridge; zero live game or save writes.
 */
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { build } from "esbuild";
import { chromium } from "playwright";

const { values } = parseArgs({ options: { "out-dir": { type: "string" } } });
const out = resolve(
  values["out-dir"]
    || join(process.env.NIOH3_BUILD_ROOT || "D:/Nioh3_v080_deliverables", "deliverables/v0823-planning/wave-2/browser"),
);
await mkdir(out, { recursive: true });

const compiled = await build({
  stdin: {
    contents: `
      import { markUnavailable } from './apps/tauri/pc30001-data';
      import { setUiLocale } from './apps/workshop/presentation';
      window.__setLocale = setUiLocale;
      require('./apps/workshop/main');
      markUnavailable('');
    `,
    resolveDir: process.cwd(),
    loader: "ts",
  },
  bundle: true,
  write: false,
  outdir: out,
  platform: "browser",
  format: "iife",
  minify: true,
  jsx: "transform",
  jsxFactory: "localizedElement",
  tsconfigRaw: { compilerOptions: { jsx: "react", jsxFactory: "localizedElement" } },
  inject: ["apps/workshop/presentation-jsx.ts"],
  external: ["game-reference.png"],
  loader: { ".woff2": "dataurl" },
  define: { "process.env.NODE_ENV": '"production"' },
});

const js = compiled.outputFiles.find(f => f.path.endsWith(".js")).text;
const css = compiled.outputFiles.find(f => f.path.endsWith(".css")).text;
const html =
  '<!doctype html><html><head><meta charset="UTF-8"><style>'
  + css
  + '</style></head><body><div id="root"></div><script>'
  + js.replaceAll("</script", "<\\/script")
  + "</script></body></html>";

function installWave2Fixture({ locale, scale = 100, initialLiveAddStorage = null, liveAddStates = {}, secondSave = false }) {
  localStorage.clear();
  localStorage.setItem("nioh3-ui-locale", locale);
  localStorage.setItem("nioh3-font-scale", String(scale));
  if (initialLiveAddStorage) {
    for (const [k, v] of Object.entries(initialLiveAddStorage)) {
      localStorage.setItem(k, v);
    }
  }

  const save_id = "wave2-save";
  const account_id = "10001";
  const selected = {
    save_id,
    account_id,
    path: "D:/synthetic/SAVEDATA00.BIN",
    save_slot: 0,
    summary: { playthrough: 4, character_level: 473, play_time_seconds: 2862000, saved_at_unix: 1798128900 },
  };
  let invGen = 1;
  const currentInventory = () => ({
    save_id,
    account_id,
    snapshot_id: "snap-" + invGen,
    source_sha256: String(invGen).repeat(64).slice(0, 64),
    context_digest: "c".repeat(64),
    empty_slots: 200,
    entries: [],
  });

  // FB-03: Yamatai Sword (0xED80, 60800), R5 purified 5-affix Crucible weapon with Grace of Jurojin (0xB24F, 45647) at slot 5
  const JUROJIN = 0xb24f;
  const AMATERASU = 25939;
  const yamataiPurified = {
    slot_index: 10,
    item_id: 0xed80,
    appearance_id: 0xed80,
    quantity: 1,
    level: 182,
    level_before_forge: 173,
    plus: 31,
    familiarity: 0,
    inventory_key: 10,
    seed: 12345,
    rarity: 5,
    hell: true,
    hell_skill: 49345,
    enhanced_skill: 0,
    locked: true,
    favorite: false,
    record_sha256: "a".repeat(64),
    effects: [
      { index: 0, effect_id: 17833, value: 80, star: false },
      { index: 1, effect_id: 515, value: 57, star: true },
      { index: 2, effect_id: 4722, value: 2, star: false },
      { index: 3, effect_id: 1924, value: 40, star: false },
      { index: 4, effect_id: JUROJIN, value: 0, star: false },
      { index: 5, effect_id: 0xffffffff, value: 0, star: false },
      { index: 6, effect_id: 0xffffffff, value: 0, star: false },
    ],
    audit: {
      natural: true,
      verdict: "natural",
      findings: [],
      unverified: [],
      unlocked_slots: [0, 1, 2, 3, 4, 5, 6],
      info: [{ code: "crucible_r5_purification_five_affixes" }],
    },
  };
  const yamataiUnnaturalControl = {
    ...structuredClone(yamataiPurified),
    slot_index: 11,
    inventory_key: 11,
    record_sha256: "b".repeat(64),
    audit: {
      natural: false,
      verdict: "unnatural",
      findings: [{ code: "not_in_pool", slot: 4 }],
      unverified: [],
      info: [],
    },
  };
  const definitions = {
    definitions_revision: "wave2-defs-v1",
    definition_ids: {
      supported: [17833, 515, 4722, 1924, JUROJIN, AMATERASU, 2254, 44634],
      grace: [JUROJIN, AMATERASU],
      set: [],
      fixed_zero: [],
    },
    starred_effect_ids: [515],
  };

  // FB-07 & FB-05/06: Loadout fixture with Shrine preset shortcuts (item_id != null, count: null) + all 11 exclusions
  const shortcutItemIds = [35242, 51477, 48107, 12691, 49058, 1511, 22637, null, null, null, null, null, null, null, null, null];
  const presetShortcuts = shortcutItemIds.map(item_id => ({ item_id, count: null }));
  const activeShortcuts = Array.from({ length: 16 }, () => ({ item_id: null, count: null }));
  const characterStats = { level: 473, attributes: [80, 75, 60, 50, 99, 65, 44] };

  // 14 records so we can test all 11 closed exclusion codes + 1 ambiguous + 1 eligible + 1 equivalent match!
  const loadoutItems = [
    171, 202, 12297, 342, 646, 886, 364, 1642, 2169, 457, 54563, // Samurai 11 slots (index 10 = scroll)
    2190, 13901, 1028, null, null, null, null, null, null, null, 54563, // Ninja (3 equipment + 1 scroll)
    2669, 4639, null, null, null, null, null, null, // 2 shared soul cores
  ];
  const refFor = i => loadoutItems[i] ? "r" + String(loadoutItems.slice(0, i + 1).filter(Boolean).length).padStart(2, "0") : null;
  const makeStyles = shortcuts => ["samurai", "ninja"].map((style, sIdx) => ({
    style,
    guardian_id: sIdx ? 380 : 37,
    positions: [0, 1, 13, 4, 5, 6, 7, 8, 9, 10, 15].map((code, j) => ({ code, ref: refFor(sIdx * 11 + j) })),
    shortcuts,
  }));
  const cores = Array.from({ length: 8 }, (_, slot) => ({
    slot,
    polarity: slot < 2 ? "yang" : "yin",
    ref: refFor(22 + slot),
  }));
  const records = loadoutItems.flatMap((item_id, i) => item_id ? [{
    ref: refFor(i),
    item_id,
    kind: i === 10 || i === 21 ? "scroll" : i >= 22 ? "soul_core" : "equipment",
    fields: {
      level: 200,
      rarity: 5,
      seed: 100 + i,
      ...(i === 10 || i === 21
        ? { revision: 1, playthrough: 4, recommended_level: 200, completion_salt: 1, transfer_count: 0, attempts: 5, finished: true, mirror_rarity: 5 }
        : { plus: 30, appearance_id: item_id, quantity: 1, level_before_forge: 200, familiarity: 0, hell: false, hell_skill: 0, enhanced_skill: 0, set_bonus_plus: false }),
    },
    effects: [{ effect_id: 17833, value: 80, group: 0, roll: 50, category: 0, role: 0, fixed: false, star: false, skill: false, familiarity: false }, null, null, null, null, null, null],
    coverage: [],
    audit: { status: "unverified", evidence_kind: "snapshot", reason_codes: ["local_audit_required"] },
  }] : []);

  const activePkg = {
    schema: "nioh3-loadout/v1",
    game: "Nioh3",
    build: "3.0.2.0",
    origin: "active",
    coverage: ["unavailable_shortcuts"],
    character: characterStats,
    styles: makeStyles(activeShortcuts),
    cores,
    records,
    configuration: { bindings: [], controls: [], skills: [], prestige: [], allocations: [], benefits: [] },
  };
  const presetPkg = {
    ...activePkg,
    origin: "shrine",
    coverage: ["opaque_configuration", "shortcut_counts_unavailable"],
    styles: makeStyles(presetShortcuts),
  };
  const presets = Array.from({ length: 20 }, (_, index) => ({
    index,
    occupied: index === 5,
    name: index === 5 ? "Dawn" : null,
    level: 473,
    utc_seconds: "1798128900",
  }));

  const state = window.__wave2 = {
    calls: [],
    liveAddStates: { ...liveAddStates },
    liveAddRpcError: null,
    affixStaleUntilGen: 0,
    ingotOwnershipState: "unavailable",
    ingotOwnershipReason: "held_framing_mismatch",
    importFixture: structuredClone(presetPkg),
    bumpSaveOnDisk() {
      invGen += 1;
      state.affixStaleUntilGen = invGen;
    },
  };

  const canned = async () => ({});
  window.nioh = new Proxy({}, { get: () => canned });
  window.review = {
    update: async () => ({ phase: "current", canApply: true }),
    windowAction: canned,
    favorites: async () => [],
    log: canned,
    copyLog: canned,
    openLink: canned,
    copyText: canned,
    release: canned,
    retain: canned,
    preview: canned,
    auxiliary: canned,
    dataDirectory: canned,
    gameInstallation: async () => null,
    exportFeedback: canned,
  };
  window.preferences = { getLocale: async () => localStorage.getItem("nioh3-ui-locale") || locale, setLocale: canned };
  window.support = { diagnostics: async () => ({ version: "0.8.22" }), exportDiagnostics: canned };

  const jobs = new Map();
  window.operations = {
    current: async () => ({ job: null, busy: false }),
    snapshot: async (_role, id) => structuredClone(jobs.get(id)),
    cancel: async (_role, id) => structuredClone(jobs.get(id)),
    execute: async (command) => {
      const { method, params = {} } = command;
      state.calls.push({ method, params: structuredClone(params) });
      const wrapJob = (result) => {
        const job_id = "job-" + state.calls.length;
        const job = { job_id, kind: method, state: "completed", sequence: 2, cancellable: false, error: null, progress: null, result };
        jobs.set(job_id, job);
        return job;
      };
      switch (method) {
        case "save.discover":
          return { saves: secondSave
            ? [structuredClone(selected), { ...structuredClone(selected), save_id: "second-save", save_slot: 1 }]
            : [structuredClone(selected)] };
        case "save.inventory":
          return currentInventory();
        case "save.operations":
          return { operations: [] };
        case "runtime.compatibility":
          return { compatibility: { present: true, reference_match: true, warning: false, game_version: "3.0.2.0" } };
        case "runtime.menu_selection":
          return { menu_open: false };
        case "save.character": {
          const inv = currentInventory();
          return {
            save_id,
            source_sha256: inv.source_sha256,
            currencies: { amrita: 10718702689, gold: 4694039 },
            equipment_slots: 2,
            equipment: [structuredClone(yamataiPurified), structuredClone(yamataiUnnaturalControl)],
            items: [{ container: "held", slot_index: 0, item_id: 0x6a7f, quantity: 7, limit: 9999, record_sha256: "d".repeat(64) }],
            generation: { difficulty: 4, difficulties: [{ difficulty: 4, progress: [4, 3, 2, 1] }] },
          };
        }
        case "runtime.character_snapshot":
          return {
            source: "runtime",
            game_version: "3.0.2.0",
            process_id: 4242,
            currencies: { amrita: 10718702689, gold: 4694039 },
            equipment_slots: 2,
            equipment: [structuredClone(yamataiPurified), structuredClone(yamataiUnnaturalControl)],
            items: [{ container: "held", slot_index: 0, item_id: 0x6a7f, quantity: 7, limit: 9999, record_sha256: "d".repeat(64) }],
          };
        case "save.equipment_definitions":
        case "runtime.equipment_definitions":
          return structuredClone(definitions);
        case "save.equipment_selection":
        case "runtime.equipment_selection": {
          const isYamatai = params.item_id === 0xed80;
          const makeVal = (effect_id, value) => ({
            effect_id,
            rarity: params.rarity,
            level: params.level,
            star: effect_id === 515,
            values: [{ value, roll_min: 1, roll_max: 100, probability: 1, top_fraction: 1 }],
          });
          return {
            definitions_revision: definitions.definitions_revision,
            familiarity_active: false,
            rules: {
              item_id: params.item_id,
              known: true,
              rarity: params.rarity,
              level: params.level,
              hell: params.hell,
              mode_mask: params.mode_mask,
              hell_capable: true,
              soul_core: false,
              familiarity_cap: 99900,
              // Backend static rules.roles is the 6-slot fresh R5 shape!
              roles: ["hell", "random", "random", "random", "random", "grace"],
              innate: [],
              set_effect: null,
              // R5 natural graces do NOT include R4-only Jurojin (0xB24F)!
              graces: [AMATERASU],
              blacksmith_graces: [],
              hell_skills: [49345],
              enhanced_skills: [],
              set_bonus_plus_eligible: false,
            },
            pools: {
              hell: [[17833, false, 80, 80, 1, 0, 0, 80, 100, null]],
              random: [
                [515, true, 54, 59, 2, 0, 0, 59, 100, null],
                [4722, false, 2, 2, 3, 0, 0, 2, 100, null],
                [1924, false, 40, 40, 4, 0, 0, 40, 100, null],
              ],
              skill: [],
            },
            comparison: {
              hell: [[17833, 63]],
              random: [[515, 63], [4722, 63], [1924, 63]],
              skill: [],
              // Jurojin (0xB24F) is R4-only (bits 1|2|4 = 7); Amaterasu is R5 (bits 8|16|32 = 56)
              grace: isYamatai ? [[JUROJIN, 7], [AMATERASU, 56]] : [[AMATERASU, 56]],
            },
            slots: params.slots.map(({ index, effect_id, original_applied }) => {
              const val = effect_id === 17833 ? 80 : effect_id === 515 ? 57 : effect_id === 4722 ? 2 : effect_id === 1924 ? 40 : 0;
              return {
                index,
                effect_id,
                familiarity_active: Boolean(original_applied),
                state: "ready",
                entries: makeVal(effect_id, val),
              };
            }),
          };
        }
        case "runtime.equipment_add_status": {
          if (state.liveAddRpcError) throw new Error(state.liveAddRpcError);
          const id = params.operation_id;
          const addState = state.liveAddStates[id] ?? "rejected_before_dispatch";
          return wrapJob({
            equipment_add: {
              operation_id: id,
              plan_digest: addState === "prepared" ? "a".repeat(64) : null,
              state: addState,
              process_id: 4242,
              slot_index: addState === "verified" ? 148 : null,
              preview: null,
              error: null,
            },
          });
        }
        case "runtime.equipment_add_prepare": {
          const id = params.operation_id;
          state.liveAddStates[id] = "prepared";
          return wrapJob({
            equipment_add: {
              operation_id: id,
              plan_digest: "a".repeat(64),
              state: "prepared",
              process_id: 4242,
              slot_index: 12,
              error: null,
              preview: {
                slot_index: 12,
                item_id: params.item_id,
                appearance_id: params.item_id,
                quantity: 1,
                level: params.level,
                level_before_forge: params.level,
                plus: params.plus,
                familiarity: 0,
                inventory_key: 12,
                seed: params.seed,
                rarity: params.rarity,
                effects: [{ index: 0, effect_id: 17833, value: 80, star: false }],
              },
            },
          });
        }
        case "runtime.equipment_add_execute": {
          const id = params.operation_id;
          state.liveAddStates[id] = "verified";
          return wrapJob({
            equipment_add: {
              operation_id: id,
              plan_digest: params.plan_digest,
              state: "verified",
              process_id: 4242,
              slot_index: 12,
              error: null,
              preview: null,
            },
          });
        }
        case "save.equipment_affix_search": {
          const q = params;
          if (state.affixStaleUntilGen > 0 && q.snapshot_id !== "snap-" + state.affixStaleUntilGen) {
            throw new Error("SOURCE_STALE: save changed on disk");
          }
          const hit = {
            item_id: 10175,
            level: q.level,
            plus: q.plus,
            seed: 321,
            rarity: q.rarity,
            candidate_digest: "e".repeat(64),
            quality: 92,
            roles: ["random"],
            set_bonus_plus: false,
            slots: Array.from({ length: 7 }, (_, index) => ({
              index,
              effect_id: index === 0 ? 44634 : 0xffffffff,
              roll: index === 0 ? 92 : 0,
              marker: 0,
              flags: 0,
              value: index === 0 ? 50 : 0,
              star: false,
            })),
          };
          const job_id = "affix-" + state.calls.length;
          const page = {
            advanced: true,
            job_id,
            query: structuredClone(q),
            generation_context: "reward_zero_flags",
            progress: [4, 3, 2, 1],
            termination: q.action === "catalog" ? "catalog" : q.action === "verify" ? "verified" : "exhausted",
            cursor: null,
            choices: [[2254, 1], [44634, 1]],
            graces: [],
            counts: {
              scope: 1,
              scanned: 512,
              total: 65536,
              matched: q.action === "catalog" ? 0 : 1,
              elapsed_ms: 8,
              pending: 0,
              exhausted: 1,
              excluded: 0,
              unsupported: 0,
              blocked: 0,
              unknown: 0,
              placeholders: 0,
            },
            rows: q.action === "catalog" ? [] : [{
              item_id: hit.item_id,
              covered: 512,
              empty: 0,
              matches: 1,
              hell_skills: [],
              outcomes: [hit],
            }],
          };
          const job = { job_id, kind: method, state: "completed", cancellable: true, sequence: 2, result: { equipment_affix: page }, error: null, progress: null };
          jobs.set(job_id, job);
          return { ...job, state: "running", sequence: 1, result: null };
        }
        case "save.loadout_index":
        case "runtime.loadout_index": {
          const live = method.startsWith("runtime.");
          return wrapJob({
            loadout_index: {
              source_kind: live ? "runtime" : "save",
              snapshot_ref: "b".repeat(64),
              source_sha256: live ? null : currentInventory().source_sha256,
              build: "3.0.2.0",
              active: characterStats,
              presets,
              coverage: activePkg.coverage,
              capabilities: live ? ["inspect", "export"] : ["inspect", "export", "review", "prepare_items"],
            },
          });
        }
        case "save.loadout_detail":
        case "runtime.loadout_detail": {
          const preset = params.selection.kind === "preset";
          const view = preset ? presetPkg : activePkg;
          return wrapJob({
            loadout_detail: {
              selection: params.selection,
              summary: { character: characterStats, default_branch_skills: 551, prestige_cost: 10562 },
              styles: view.styles,
              cores: view.cores,
              coverage: view.coverage,
              package: view,
              bindings: records.map(({ ref }) => ({ ref, status: "same_source_identity", drift: false })),
              audits: records.map(({ ref }) => ({ ref, status: "natural" })),
            },
          });
        }
        case "save.loadout_review": {
          // Map 14 records across ALL 11 closed exclusion codes + 1 ambiguous + 1 eligible + 1 matched!
          const exclusionsByIndex = [
            "reserved",
            "ineligible",
            "unverified_coverage",
            "capacity_full",
            "equipment_builder_rejected",
            "equipment_equivalence_mismatch",
            "unsupported_item",
            "scroll_preview_failed",
            "scroll_install_mismatch",
            null, // ambiguous
            "scroll_modified_from_drop", // slot 10 (scroll)
            null, // eligible equipment
            null, // matched
            "other_family", // scroll in Ninja slot 21
            null, // soul core 1 matched
            null, // soul core 2 eligible
          ];
          const createExclusions = new Set([
            "capacity_full",
            "equipment_builder_rejected",
            "equipment_equivalence_mismatch",
            "unsupported_item",
            "scroll_modified_from_drop",
            "scroll_preview_failed",
            "scroll_install_mismatch",
          ]);
          const rows = records.map((rec, i) => {
            const ex = exclusionsByIndex[i] ?? null;
            if (i === 9) {
              return { ref: rec.ref, status: "ambiguous", exclusion: null, eligible: null, choices: ["d".repeat(64), "e".repeat(64)], audit: "unverified", legality: "unknown_legality", legality_reasons: [] };
            }
            if (ex === "other_family") {
              return { ref: rec.ref, status: "missing", exclusion: "other_family", eligible: null, choices: [], audit: "replayed", legality: "unknown_legality", legality_reasons: [] };
            }
            if (ex !== null) {
              const status = ex === "unverified_coverage"
                ? "unverified_coverage"
                : createExclusions.has(ex)
                  ? "missing"
                  : "unsupported";
              return { ref: rec.ref, status, exclusion: ex, eligible: null, choices: [], audit: "unverified", legality: "unknown_legality", legality_reasons: [] };
            }
            if (i === 11 || i === 15) {
              return { ref: rec.ref, status: "missing", exclusion: null, eligible: "equipment", choices: [], audit: "replayed", legality: "unknown_legality", legality_reasons: [] };
            }
            return { ref: rec.ref, status: "equivalent_local_recipe", exclusion: null, eligible: null, choices: [], audit: "natural", legality: "unknown_legality", legality_reasons: [] };
          });
          return wrapJob({
            loadout_review: {
              review_ref: "f".repeat(64),
              expires_in_seconds: 300,
              rows,
              counts: {
                matched: rows.filter(r => r.status === "equivalent_local_recipe").length,
                storage: 0,
                missing: rows.filter(r => r.status === "missing").length,
                eligible: rows.filter(r => r.eligible === "equipment").length,
                ambiguous: 1,
              },
              blocked: true,
              unsupported: rows.filter(r => r.exclusion !== null).map(r => r.ref),
              unchanged: rows.filter(r => !r.eligible).map(r => r.ref),
              eligible_families: ["equipment", "scroll"],
              write_readiness: {
                empty_preset_slots: [0, 1, 2, 3, 4],
                occupied_positions_count: records.length,
                resolved_held_count: rows.filter(r => r.status === "equivalent_local_recipe").length,
                resolved_storage_count: 0,
                resolved_scroll_count: 0,
                already_locked_count: 0,
                to_lock_count: 0,
                preset_ready: false,
                preset_blockers: ["ambiguous_matches", "missing_items", "ineligible_items"],
                equip_ready: false,
                equip_blockers: ["unsupported_feature"],
              },
            },
          });
        }
        case "runtime.prestige_status":
          return { prestige_edit: { operation_id: null, state: "verified", category_id: null, before: null, after: null, process_id: null, process_birth: null, error: null } };
        case "runtime.prestige_snapshot":
          return {
            prestige: {
              process_id: 4242,
              process_birth: "133700000000000000",
              owner_binding: "c".repeat(64),
              snapshot_id: "a".repeat(64),
              max_budget: 2000,
              experimental: true,
              categories: [50152, 19338, 41583, 29207, 60307, 1486, 18917, 50326, 41813].map(category_id => ({
                category_id, rank: 10, fame: 100, earned: 100, spent: 50, available: 50, editable: true,
              })),
            },
          };
        case "runtime.title_progress_status":
          return { title_progress_edit: { state: "none", operation_id: null } };
        case "runtime.title_progress_snapshot":
          return {
            title_progress: {
              snapshot_id: "b".repeat(64),
              process_id: 4242,
              process_birth: "133700000000000000",
              owner_binding: "c".repeat(64),
              ranks: [{ level: 0, fame: 0, points: 0 }],
              titles: [],
            },
          };
        case "runtime.player_status":
          return { player_edit: { operation_id: null, state: "verified", field: null, clan_id: 0, before: null, after: null, error: null } };
        case "runtime.player_resources":
          return {
            player_resources: {
              process_id: 4242,
              process_birth: "133700000000000000",
              snapshot_id: "d".repeat(64),
              experimental: true,
              ingot_owned: state.ingotOwnershipState === "owned",
              ingot_ownership_state: state.ingotOwnershipState,
              ingot_ownership_reason: state.ingotOwnershipState === "unavailable" ? state.ingotOwnershipReason : null,
              ingot: "5000000",
              ingot_max: "9999999999999",
              fragments: "9876",
              fragments_max: "999999999",
              glory: "123456",
              glory_max: "2000000000",
              glory_editable: true,
              current_clan_id: 1,
              clans: [{ clan_id: 1, rank: 5, stored: "15000", tenure: "5000" }],
            },
          };
        case "runtime.shura_jade_status":
          return { shura_jade_edit: { operation_id: null, state: "verified", before: null, after: null, error: null } };
        case "runtime.shura_jade_snapshot":
          return { process_id: 4242, process_birth: "133700000000000000", snapshot_id: "e".repeat(64), shura_jade: { owned: true, quantity: 3, count_a: 3, unlocked: false, count_b: 0, stat: "3" } };
        default:
          return {};
      }
    },
  };
}

const report = {
  wave: "wave-2-v0823-browser",
  boundary: "Headless Chromium, production Workshop bundle, synthetic PC 3.0.2.0 bridge; zero live game or save writes",
  checks: [],
  screenshots: [],
  errors: [],
  passed: false,
};

function record(name, details = null) {
  report.checks.push({ name, pass: true, details });
}

const browser = await chromium.launch({ headless: true });

async function openPage(opts) {
  const page = await browser.newPage({ viewport: opts.viewport || { width: 1280, height: 720 }, deviceScaleFactor: 1 });
  page.setDefaultTimeout(7000);
  page.on("pageerror", e => report.errors.push(e.message));
  page.on("console", m => { if (m.type() === "error") report.errors.push(m.text()); });
  await page.route("http://127.0.0.1:1/**", route => route.fulfill({ contentType: "text/html; charset=utf-8", body: html }));
  await page.addInitScript(installWave2Fixture, opts);
  await page.goto("http://127.0.0.1:1/");
  await page.locator(".shell").waitFor();
  return page;
}

async function shot(page, name) {
  const filePath = join(out, name + ".png");
  await page.screenshot({ path: filePath, animations: "disabled" });
  report.screenshots.push(filePath);
  return filePath;
}

try {
  // === 1. FB-07 & FB-05/06: Loadout Settings + Shrine Preset Shortcuts + All 11 Review Exclusions (3 locales + 820x850 @ 150%) ===
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    const page = await openPage({ locale });
    await page.locator("nav.nav > button").nth(4).click();
    const tabs = page.locator(".character-sections > button");
    await tabs.nth(2).waitFor();
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "save.character"));
    await tabs.nth(2).click();
    await page.locator(".lo-level-banner").waitFor();

    // Select Shrine Preset 6 (Dawn)
    await page.locator('[data-loadout-source="preset:5"]').click();
    await page.locator(".lo-coverage").waitFor();

    assert.equal(await page.locator(".lo-settings").count(), 0, `${locale} unfinished settings block must stay hidden`);
    const panelText = await page.locator(".lo-panel").innerText();
    assert.equal(panelText.includes("氏族"), false, `${locale} must not contain 氏族`);
    const countsNote = {
      "zh-CN": "此来源不提供快捷栏物品数量。",
      "en-US": "Shortcut item counts are unavailable from this source.",
      "ja-JP": "この参照元ではショートカットの所持数を取得できません。",
    }[locale];
    assert.ok(panelText.includes(countsNote), `${locale} missing single shortcut_counts_unavailable coverage note`);
    await page.locator(".lo-panel").evaluate(el => { el.scrollTop = el.scrollHeight; });
    await page.waitForTimeout(40);
    await shot(page, `fb07-settings-shortcuts-${locale}`);
    record(`FB-07-${locale}: zero 氏族 + clean 3-column Shrine preset view + single coverage note`);

    // Import loadout JSON & verify all 11 closed exclusion reasons
    const importText = await page.evaluate(() => JSON.stringify(window.__wave2.importFixture));
    await page.locator("[data-loadout-review-file]").setInputFiles({
      name: "wave2-loadout.json",
      mimeType: "application/json",
      buffer: Buffer.from(importText),
    });
    const dialog = page.locator(".lo-dialog");
    await dialog.locator(".lo-diff select").first().waitFor();

    const expectedExclusions = [
      "reserved",
      "ineligible",
      "unverified_coverage",
      "capacity_full",
      "equipment_builder_rejected",
      "equipment_equivalence_mismatch",
      "unsupported_item",
      "scroll_preview_failed",
      "scroll_install_mismatch",
      "scroll_modified_from_drop",
    ];
    for (const code of expectedExclusions) {
      // Unread storage is stated in the status column, not as a second reason.
      if (code === "unverified_coverage") {
        const unread = dialog.locator('.lo-diff:has([data-exclusion="unverified_coverage"]) > span').nth(2);
        const label = { "zh-CN": "仓库未读取", "en-US": "Storehouse unread", "ja-JP": "蔵を読み取れません" }[locale];
        assert.ok((await unread.innerText()).includes(label), `${locale} missing unread storage status`);
        continue;
      }
      const el = dialog.locator(`.lo-exclusion-reason[data-exclusion="${code}"]`);
      assert.equal(await el.count(), 1, `${locale} missing rendered reason for ${code}`);
      const txt = (await el.innerText()).trim();
      assert.ok(txt.length > 0, `${locale} empty text for ${code}`);
      assert.notEqual(txt, code, `${locale} leaked raw key ${code}`);
      assert.doesNotMatch(txt, /[a-z]+_[a-z]+/, `${locale} leaked snake_case key in ${code}: ${txt}`);
    }
    const missingLabel = { "zh-CN": "缺少物品", "en-US": "Missing", "ja-JP": "不足" }[locale];
    for (const code of [
      "capacity_full",
      "equipment_builder_rejected",
      "equipment_equivalence_mismatch",
      "unsupported_item",
      "scroll_modified_from_drop",
      "scroll_preview_failed",
      "scroll_install_mismatch",
    ]) {
      const statusText = (await dialog.locator(`.lo-diff:has(.lo-exclusion-reason[data-exclusion="${code}"]) > span`).nth(2).innerText()).trim();
      assert.ok(statusText.includes(missingLabel), `${locale} ${code} must render real missing status (${missingLabel}), got: ${statusText}`);
    }
    assert.equal(await dialog.locator('.lo-exclusion-reason[data-exclusion="other_family"]').count(), 1, `${locale} missing other_family reason`);
    // Verify ambiguous picker keeps 1 child & full width
    const pickerOk = await dialog.locator(".lo-diff select").evaluate(s =>
      s.parentElement.children.length === 1 && Math.abs(s.clientWidth - s.parentElement.clientWidth) < 5);
    assert.equal(pickerOk, true, `${locale} ambiguous select must stay full-width single child`);

    const checkOverflow = async (label) => {
      const issues = await page.evaluate(() => {
        const bad = [];
        for (const el of document.querySelectorAll(".lo-dialog, .lo-dialog *")) {
          if (!el.clientWidth || el.matches("option,optgroup,input[type=checkbox]")) continue;
          const r = el.getBoundingClientRect();
          if (el.scrollWidth > el.clientWidth + 1 || r.right > innerWidth + 1 || r.left < -1) {
            bad.push([el.tagName, el.className, el.clientWidth, el.scrollWidth, el.textContent.slice(0, 32)]);
          }
        }
        if (document.documentElement.scrollWidth > innerWidth + 1) bad.push("document");
        return bad;
      });
      assert.deepEqual(issues, [], `${locale} ${label} overflow: ${JSON.stringify(issues.slice(0, 4))}`);
    };
    await checkOverflow("1280x720-100%");
    await shot(page, `fb05-loadout-review-${locale}`);

    // Narrow 820x850 + 150% font scale zero-overflow check
    await page.setViewportSize({ width: 820, height: 850 });
    await page.evaluate(() => {
      document.documentElement.dataset.fontScale = "150";
      document.documentElement.style.setProperty("--ui-font-scale", "1.5");
      document.documentElement.style.fontSize = "150%";
    });
    await page.waitForTimeout(80);
    await checkOverflow("820x850-150%");
    await shot(page, `fb05-loadout-review-820x850-150pct-${locale}`);
    record(`FB-05/06-${locale}: all 11 closed exclusion reasons + zero overflow at 1280x720 & 820x850 @ 150%`);
    await page.close();
  }

  // === 2. FB-01: Legacy verified localStorage reconciled -> enters 配装 + negative control unknown blocks ===
  const LEGACY_ID = "36349522-f9f3-4e67-bee5-3733dc0374cb";
  const UNKNOWN_ID = "11111111-2222-4333-8444-555555555555";
  {
    const page = await openPage({
      locale: "zh-CN",
      initialLiveAddStorage: {
        "nioh3-live-equipment-add": JSON.stringify({ operation_id: LEGACY_ID, wanted: [] }),
      },
      liveAddStates: { [LEGACY_ID]: "verified" },
    });
    await page.locator("nav.nav > button").nth(4).click();
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "runtime.equipment_add_status"));
    await page.waitForFunction(() => localStorage.getItem("nioh3-live-equipment-add") === null);

    // Check 0x6A7F Jade shortcut on 道具 tab is unblocked
    await page.locator("[data-rail=items]").click();
    await page.locator('[data-row="items-27263"]').click();
    const jadeBtn = page.getByRole("button", { name: /修罗血玉/ });
    assert.equal(await jadeBtn.isDisabled(), false, "FB-01: Jade shortcut must be enabled after legacy verified reconciliation");

    // Enter 配装 cleanly
    await page.locator(".character-sections > button").nth(2).click();
    await page.locator(".lo-level-banner").waitFor();
    await shot(page, "fb01-verified-unblocked-loadout");
    record("FB-01-positive-legacy: legacy verified localStorage reconciled read-only, cleared, unblocked 配装 & Jade shortcut");

    // Positive case 2: complete a live equipment add -> verified -> click 配装 immediately WITHOUT clicking 准备另一件装备
    await page.locator(".character-sections > button").nth(1).click();
    await page.locator(".character-modes button").first().click();
    await page.locator('[data-action="pick-equipment"]').first().click();
    await page.locator('[data-field="seed"]').fill("123");
    await page.locator('[data-action="prepare-equipment"]').click();
    await page.locator('[data-state="prepared"]').waitFor();
    await page.locator('[data-action="confirm-equipment"]').check();
    await page.locator('[data-action="execute-equipment"]').click();
    await page.locator('[data-state="verified"]').waitFor();
    assert.equal(await page.evaluate(() => localStorage.getItem("nioh3-live-equipment-add")), null);
    await page.locator(".character-sections > button").nth(2).click();
    await page.locator(".lo-level-banner").waitFor();
    record("FB-01-positive-immediate: entering 配装 works immediately after verified live add without clicking 准备另一件装备");
    await page.close();
  }
  {
    const page = await openPage({
      locale: "zh-CN",
      initialLiveAddStorage: {
        "nioh3-live-equipment-add": JSON.stringify({ operation_id: UNKNOWN_ID, wanted: [] }),
      },
      liveAddStates: { [UNKNOWN_ID]: "unknown" },
    });
    await page.locator("nav.nav > button").nth(4).click();
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "runtime.equipment_add_status"));
    // Click 配装 -> must remain blocked and keep localStorage intact!
    await page.locator(".character-sections > button").nth(2).click();
    await page.getByText("请先处理未完成的修改或核对上次写入。").waitFor();
    assert.equal(await page.locator(".lo-panel").count(), 0);
    assert.ok(await page.evaluate(() => localStorage.getItem("nioh3-live-equipment-add") !== null));
    // Verify Jade shortcut is also blocked
    await page.locator("[data-rail=items]").click();
    await page.locator('[data-row="items-27263"]').click();
    assert.equal(await page.getByRole("button", { name: /修罗血玉/ }).isDisabled(), true);
    await shot(page, "fb01-unknown-blocked-loadout");
    record("FB-01-negative-unknown: unknown live-add status keeps storage intact and blocks 配装 & Jade shortcut");
    await page.close();
  }

  // === 3. FB-02: Live Universal Equipment Search unified single 重新读取 recovers from SOURCE_STALE ===
  {
    const page = await openPage({ locale: "zh-CN", viewport: { width: 1280, height: 860 } });
    await page.locator("nav.nav > button").nth(4).click();
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "save.character"));
    await page.locator(".character-modes button").first().click();
    await page.locator(".character-sections > button").nth(1).click();
    await page.locator('[data-action="universal-mode"]').click();
    await page.locator(".affix-search").waitFor();

    // Assert ONLY ONE 重新读取 button exists on the entire page!
    const reloadButtons = page.getByRole("button", { name: "重新读取", exact: true });
    assert.equal(await reloadButtons.count(), 1, "FB-02: must have exactly ONE 重新读取 button in Live Universal Search");

    // Load catalog and pick one wanted affix
    await page.locator('[data-action="affix-catalog"]').click();
    await page.locator(".affix-search .effect-picker input").click();
    await page.locator('.affix-search [data-effect-id="44634"]').click();

    // Simulate Shrine save on disk -> triggers SOURCE_STALE on search
    await page.evaluate(() => window.__wave2.bumpSaveOnDisk());
    await page.locator('[data-action="affix-search"]').click();
    await page.locator('.affix-search[data-phase="failed"]').waitFor();
    assert.match(await page.locator(".affix-search > [role=status]").innerText(), /存档或搜索条件已变化/);
    await shot(page, "fb02-live-universal-stale-before-refresh");

    // Click the SINGLE top 重新读取 button -> refreshes BOTH runtime.character_snapshot AND save.inventory
    const callsBefore = await page.evaluate(() => window.__wave2.calls.length);
    await reloadButtons.first().click();
    await page.waitForFunction(n => {
      const slice = window.__wave2.calls.slice(n).map(c => c.method);
      return slice.includes("runtime.character_snapshot") && slice.includes("save.inventory");
    }, callsBefore);
    await page.locator('.affix-search[data-phase="draft"]').waitFor();
    assert.equal(await page.locator(".affix-search > [role=status]").innerText(), "");

    // Next search now succeeds cleanly!
    await page.locator('[data-action="affix-search"]').click();
    await page.locator('.affix-search[data-phase="results"]').waitFor();
    assert.equal(await page.locator(".affix-hit").count(), 1);
    await shot(page, "fb02-live-universal-recovered");
    record("FB-02: single unified 重新读取 refreshes both live snapshot & save inventory and recovers cleanly from SOURCE_STALE");
    await page.close();
  }

  // === 3b. The first save choice keeps the item already picked for the running game ===
  {
    const page = await openPage({ locale: "zh-CN", viewport: { width: 1280, height: 860 }, secondSave: true });
    await page.locator("nav.nav > button").nth(4).click();
    await page.locator(".character-modes button").first().click();
    await page.locator(".character-sections > button").nth(1).click();
    await page.locator('[data-action="pick-equipment"]').first().click();
    const title = await page.locator(".live-equipment-form > h3").first().innerText();
    const saves = page.locator(".live-equipment-save select");
    await saves.selectOption({ index: 1 });
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "save.inventory"));
    assert.equal(await page.locator("dialog.review-departure").count(), 0, "first save choice must not ask to discard");
    assert.equal(await page.locator(".live-equipment-form > h3").first().innerText(), title);
    await saves.selectOption({ index: 2 });
    await page.locator("dialog.review-departure").waitFor();
    record("FIRST-SAVE: choosing the first save keeps the picked item without a question; a later switch still asks");
    await page.close();
  }

  // === 4. FB-03: 邪马台国之剑 R5 purified 5-affix shows 自然 + slot 5 恩宠 + zero false red / zero 待实机核实 ===
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    const page = await openPage({ locale, viewport: { width: 1366, height: 960 } });
    await page.locator("nav.nav > button").nth(4).click();
    await page.locator('[data-row="equipment-10"]').waitFor();
    await page.locator('[data-row="equipment-10"]').click();
    await page.locator(".character-effects tbody tr").nth(4).waitFor();
    // Wait for equipment_selection to settle
    await page.waitForFunction(() => window.__wave2.calls.some(c => c.method === "save.equipment_selection"));
    await page.waitForTimeout(80);

    const detail = page.locator(".character-detail");
    const detailText = await detail.innerText();
    const verdict = await detail.locator(".character-detail-head .character-verdict").innerText();
    assert.equal(verdict, locale === "en-US" ? "Natural" : "自然", `${locale} verdict mismatch: ${verdict}`);
    const infoNote = await detail.locator(".purification-info").innerText();
    assert.ok(infoNote.length > 0, `${locale} missing purification info note`);
    assert.doesNotMatch(detailText, /待实机核实|verification is pending|実機確認待ち/i, `${locale} leaked pending text`);

    // Finding 4 regression check: left-table Verdict cell uses compact pill, NOT long wrapped text
    const leftRow = page.locator('[data-row="equipment-10"]');
    const expectedCompactPill = { "zh-CN": "净化 5 词条", "en-US": "Purified 5-affix", "ja-JP": "浄化5枠" }[locale];
    assert.equal(await leftRow.locator(".purification-info").count(), 0, `${locale} left table must not render long .purification-info`);
    assert.equal((await leftRow.locator(".character-info-pill").innerText()).trim(), expectedCompactPill, `${locale} left table compact pill mismatch`);
    const leftRowHeight = await leftRow.evaluate(el => el.getBoundingClientRect().height);
    assert.ok(leftRowHeight < 100, `${locale} left table row should stay compact (<100px), got ${leftRowHeight}px`);

    const slot5Role = await detail.locator(".character-effects tbody tr").nth(4).locator("td").first().innerText();
    const slot6Role = await detail.locator(".character-effects tbody tr").nth(5).locator("td").first().innerText();
    assert.equal(slot5Role, ({ "zh-CN": "恩宠", "en-US": "Grace", "ja-JP": "恩寵" })[locale], `${locale} slot 5 role mismatch`);
    assert.equal(slot6Role, "—", `${locale} slot 6 role should be —`);
    assert.equal(await detail.locator(".character-row-conflict-note").count(), 0, `${locale} unexpected row conflict note`);
    assert.equal(await detail.locator(".is-conflict").count(), 0, `${locale} unexpected red conflict highlight`);
    assert.equal(await detail.locator(".character-findings li").count(), 0, `${locale} unexpected bottom findings`);
    await detail.locator(".character-effects tbody tr").nth(4).scrollIntoViewIfNeeded();
    await shot(page, `fb03-yamatai-r5-purified-${locale}`);

    // Negative control: non-qualifying item (slot 11) STILL flags red conflict on slot 5
    if (locale === "zh-CN") {
      await page.locator('[data-row="equipment-11"]').click();
      await detail.locator(".character-row-conflict-note").waitFor();
      assert.equal(await detail.locator(".character-effects tbody tr").nth(4).locator("td").first().innerText(), "随机");
      record("FB-03-negative-control: non-qualifying R5 weapon still flags slot 5 Grace conflict");
    }
    record(`FB-03-${locale}: Yamatai Sword R5 purified 5-affix shows Natural, slot 5 Grace, zero false red, zero 待实机核实`);
    await page.close();
  }

  // === 5. FB-04: PlayerResourcesEditor with ingot_ownership_state="unavailable" ===
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    const page = await openPage({ locale });
    await page.locator("nav.nav > button").nth(5).click();
    await page.locator("#player-glory-tab").waitFor();

    // Glory & Clans tab: fully readable & editable, zero blocking error
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-resource-field="glory"] input').waitFor();
    assert.equal(await page.locator('[data-resource-field="glory"] input').inputValue(), "123456");
    assert.equal(await page.locator('[data-resource-field="glory"] input').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="glory"] button').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="clan_rank"] select').first().isDisabled(), false);
    assert.equal(await page.locator(".player-resources .notice[data-tone='error']").count(), 0);
    if (locale === "zh-CN") await shot(page, "fb04-player-resources-glory-usable");

    // Soul Fragments tab: fully readable & editable
    await page.locator("#player-fragments-tab").click();
    await page.locator('[data-resource-field="fragments"] input').waitFor();
    assert.equal(await page.locator('[data-resource-field="fragments"] input').inputValue(), "9876");
    assert.equal(await page.locator('[data-resource-field="fragments"] input').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="fragments"] button').isDisabled(), false);

    // Silabar Ingot tab: fail-closed with concise localized reason, zero raw enum/address leak
    await page.locator("#player-ingot-tab").click();
    const unavailableNote = page.locator('[data-ingot-ownership="unavailable"]');
    await unavailableNote.waitFor();
    assert.equal(await page.locator('[data-resource-field="ingot"] input').isDisabled(), true);
    assert.equal(await page.locator('[data-resource-field="ingot"] button').isDisabled(), true);
    const noteText = await unavailableNote.innerText();
    assert.ok(noteText.length > 0);
    assert.doesNotMatch(noteText, /held_framing_mismatch|0x[0-9a-f]+|SAVEDATA/i, `${locale} leaked raw reason: ${noteText}`);
    await shot(page, `fb04-player-resources-ingot-unavailable-${locale}`);
    record(`FB-04-${locale}: Glory/Clans & Soul Fragments usable while Silabar Ingot fails closed with localized reason`);
    await page.close();
  }

  assert.deepEqual(report.errors, [], `Console/page errors: ${report.errors.join("; ")}`);
  report.passed = true;
} finally {
  await browser.close();
  await writeFile(join(out, "verify-wave2-v0823-report.json"), JSON.stringify(report, null, 2) + "\n", "utf8");
}
console.log(JSON.stringify({ passed: report.passed, checks: report.checks.length, screenshots: report.screenshots.length, errors: report.errors.length }));
