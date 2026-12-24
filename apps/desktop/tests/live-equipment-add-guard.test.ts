import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { beforeEach, test } from "node:test";
import {
  LIVE_EQUIPMENT_ADD_STORAGE,
  LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE,
  classifyEquipmentAddState,
  completePendingLoadoutNavigation,
  inspectStoredEquipmentAdd,
  observeEquipmentAddResult,
  pendingEquipmentAddition,
  reconcilePendingEquipmentAddition,
  resetEquipmentAddGuardStateForTests,
  subscribeEquipmentAddGuard,
  type LoadoutNavigationSnapshot,
  type StorageReadWrite,
} from "../../workshop/live-equipment-add-guard";

const LEGACY_UUID = "36349522-f9f3-4e67-bee5-3733dc0374cb";
const OTHER_UUID = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

function makeMemoryStorage(initial: Record<string, string> = {}): StorageReadWrite & { dump: () => Record<string, string> } {
  const map = new Map<string, string>(Object.entries(initial));
  return {
    getItem: (key: string) => map.get(key) ?? null,
    removeItem: (key: string) => { map.delete(key); },
    dump: () => Object.fromEntries(map.entries()),
  };
}

beforeEach(() => {
  resetEquipmentAddGuardStateForTests();
});

test("FB-01: legacy verified localStorage record reconciles read-only, clears that exact UUID, and unblocks navigation", async () => {
  const storage = makeMemoryStorage({
    [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] }),
  });
  assert.equal(pendingEquipmentAddition(storage), true);
  let notifications = 0;
  const unsub = subscribeEquipmentAddGuard(() => { notifications += 1; });
  try {
    const queried: string[] = [];
    const outcome = await reconcilePendingEquipmentAddition(async (id) => {
      queried.push(id);
      return { equipment_add: { operation_id: id, state: "verified", error: null } };
    }, storage);
    assert.deepEqual(outcome, { kind: "clear" });
    assert.deepEqual(queried, [LEGACY_UUID]);
    assert.equal(pendingEquipmentAddition(storage), false);
    assert.deepEqual(storage.dump(), {});
    assert.ok(notifications >= 1);
  } finally {
    unsub();
  }
});

test("FB-01: cancelled and definite pre-write rejections settle and clear both primary and universal keys", async () => {
  for (const state of ["cancelled", "rejected_before_dispatch", "rejected_before_insertion"] as const) {
    resetEquipmentAddGuardStateForTests();
    const storage = makeMemoryStorage({
      [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] }),
      [LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE]: LEGACY_UUID,
    });
    const outcome = await reconcilePendingEquipmentAddition(
      async (id) => ({ equipment_add: { operation_id: id, state, error: null } }),
      storage,
    );
    assert.deepEqual(outcome, { kind: "clear" }, state);
    assert.equal(pendingEquipmentAddition(storage), false, state);
    assert.deepEqual(storage.dump(), {}, state);
  }
});

test("FB-01: fail-closed negative controls keep storage intact and stay blocked", async () => {
  for (const state of ["prepared", "uncertain", "dispatched_unverified", "unknown", "recovery_required"]) {
    resetEquipmentAddGuardStateForTests();
    const raw = JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] });
    const storage = makeMemoryStorage({ [LIVE_EQUIPMENT_ADD_STORAGE]: raw });
    const outcome = await reconcilePendingEquipmentAddition(
      async (id) => ({ equipment_add: { operation_id: id, state, error: null } }),
      storage,
    );
    assert.equal(outcome.kind, "blocked", state);
    assert.equal(pendingEquipmentAddition(storage), true, state);
    assert.equal(storage.getItem(LIVE_EQUIPMENT_ADD_STORAGE), raw, state);
  }

  // enhanced_skill_unverified must remain blocking even if state says verified
  resetEquipmentAddGuardStateForTests();
  assert.equal(classifyEquipmentAddState("verified", true), "blocking");

  // RPC failure must never clear storage
  const raw = JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] });
  const failingStorage = makeMemoryStorage({ [LIVE_EQUIPMENT_ADD_STORAGE]: raw });
  const rpcFail = await reconcilePendingEquipmentAddition(async () => {
    throw new Error("WORKER_OFFLINE");
  }, failingStorage);
  assert.deepEqual(rpcFail, { kind: "blocked", operationId: LEGACY_UUID, reason: "rpc_error" });
  assert.equal(failingStorage.getItem(LIVE_EQUIPMENT_ADD_STORAGE), raw);
  assert.equal(pendingEquipmentAddition(failingStorage), true);

  // Mismatched operation_id in status reply must fail closed
  const mismatchStorage = makeMemoryStorage({ [LIVE_EQUIPMENT_ADD_STORAGE]: raw });
  const mismatch = await reconcilePendingEquipmentAddition(
    async () => ({ equipment_add: { operation_id: OTHER_UUID, state: "verified" } }),
    mismatchStorage,
  );
  assert.deepEqual(mismatch, { kind: "blocked", operationId: LEGACY_UUID, reason: "rpc_error" });
  assert.equal(mismatchStorage.getItem(LIVE_EQUIPMENT_ADD_STORAGE), raw);

  // Corrupt JSON, conflicting keys, and throwing storage fail closed without querying backend
  let called = false;
  const corrupt = makeMemoryStorage({ [LIVE_EQUIPMENT_ADD_STORAGE]: "{not-json" });
  assert.deepEqual(
    await reconcilePendingEquipmentAddition(async () => { called = true; return {}; }, corrupt),
    { kind: "blocked", operationId: null, reason: "malformed" },
  );
  const conflicting = makeMemoryStorage({
    [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID }),
    [LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE]: OTHER_UUID,
  });
  assert.deepEqual(inspectStoredEquipmentAdd(conflicting), { kind: "blocked_malformed" });
  assert.equal(pendingEquipmentAddition(conflicting), true);

  const throwingStorage: StorageReadWrite = {
    getItem: () => { throw new Error("SecurityError"); },
    removeItem: () => {},
  };
  assert.deepEqual(inspectStoredEquipmentAdd(throwingStorage), { kind: "blocked_unreadable" });
  assert.equal(pendingEquipmentAddition(throwingStorage), true);
  assert.deepEqual(
    await reconcilePendingEquipmentAddition(async () => { called = true; return {}; }, throwingStorage),
    { kind: "blocked", operationId: null, reason: "unreadable" },
  );
  assert.equal(called, false);
});

test("FB-01: observing a verified add clears only the matching UUID and preserves any newer UUID", () => {
  const storage = makeMemoryStorage({
    [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: OTHER_UUID, wanted: [] }),
  });
  assert.equal(observeEquipmentAddResult({ operation_id: LEGACY_UUID, state: "verified" }, storage), "settled");
  assert.equal(storage.getItem(LIVE_EQUIPMENT_ADD_STORAGE), JSON.stringify({ operation_id: OTHER_UUID, wanted: [] }));
  assert.equal(pendingEquipmentAddition(storage), true);
});

test("FB-02: CharacterEditor unifies live add refresh and suppresses duplicate SavePicker reload buttons", () => {
  const editorSrc = readFileSync(new URL("../../workshop/CharacterEditor.tsx", import.meta.url), "utf8");
  const liveAddSrc = readFileSync(new URL("../../workshop/LiveEquipmentAdd.tsx", import.meta.url), "utf8");
  const universalSrc = readFileSync(new URL("../../workshop/UniversalEquipmentSearch.tsx", import.meta.url), "utf8");
  assert.match(editorSrc, /const refreshLiveAddSources = \(\) =>/);
  assert.match(editorSrc, /saveSession!\.refresh\(\)/);
  assert.match(editorSrc, /<LiveEquipmentAdd hasPageRefresh refreshEpoch=\{liveAddRefreshEpoch\}/);
  assert.match(liveAddSrc, /<UniversalEquipmentSearch target="live" locked=\{locked\} hasPageRefresh=\{hasPageRefresh\} refreshEpoch=\{refreshEpoch\}/);
  assert.match(liveAddSrc, /<SavePicker compact refresh=\{!hasPageRefresh\}\/>/);
  assert.match(universalSrc, /\{target === "live" && <SavePicker compact refresh=\{!hasPageRefresh\} \/>\}/);
});

test("FB-01 Wave 3B: mode switch or local blocker in flight cancels pending loadout transition and uses live ref", async () => {
  // 1. Mode switch (epoch increment) while reconciliation is in flight cancels transition.
  {
    const storage = makeMemoryStorage({
      [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] }),
    });
    const epochRef = { current: 0 };
    let entered = 0;
    let blocked = 0;
    const latestRef: { current: LoadoutNavigationSnapshot } = {
      current: {
        reviewRequired: false,
        blocksLocal: () => false,
        enterLoadout: () => { entered += 1; },
        onBlocked: () => { blocked += 1; },
      },
    };
    let resolveStatus!: (value: unknown) => void;
    const pending = completePendingLoadoutNavigation(
      epochRef,
      latestRef,
      () => new Promise(resolve => { resolveStatus = resolve; }),
      storage,
    );
    // Simulate switchMode() bumping loadoutCheckEpoch while RPC is in flight.
    epochRef.current += 1;
    resolveStatus({ equipment_add: { operation_id: LEGACY_UUID, state: "verified", error: null } });
    assert.equal(await pending, "cancelled");
    assert.equal(entered, 0);
    assert.equal(blocked, 0);
  }

  // 2. Local blocker becoming active (dirty draft or reviewRequired) prevents stale transition even without epoch bump.
  for (const mode of ["blocksLocal", "reviewRequired"] as const) {
    resetEquipmentAddGuardStateForTests();
    const storage = makeMemoryStorage({
      [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] }),
    });
    const epochRef = { current: 0 };
    let entered = 0;
    let blocked = 0;
    const latestRef: { current: LoadoutNavigationSnapshot } = {
      current: {
        reviewRequired: false,
        blocksLocal: () => false,
        enterLoadout: () => { entered += 1; },
        onBlocked: () => { blocked += 1; },
      },
    };
    let resolveStatus!: (value: unknown) => void;
    const pending = completePendingLoadoutNavigation(
      epochRef,
      latestRef,
      () => new Promise(resolve => { resolveStatus = resolve; }),
      storage,
    );
    // Re-render updates ref to reflect newly active local blocker before RPC resolves.
    latestRef.current = {
      reviewRequired: mode === "reviewRequired",
      blocksLocal: () => mode === "blocksLocal",
      enterLoadout: () => { entered += 1; },
      onBlocked: () => { blocked += 1; },
    };
    resolveStatus({ equipment_add: { operation_id: LEGACY_UUID, state: "verified", error: null } });
    assert.equal(await pending, "blocked", mode);
    assert.equal(entered, 0, mode);
    assert.equal(blocked, 1, mode);
  }

  // 3. When clear and unblocked, invokes the latest render's enterLoadout closure (not stale initial one).
  {
    resetEquipmentAddGuardStateForTests();
    const storage = makeMemoryStorage({
      [LIVE_EQUIPMENT_ADD_STORAGE]: JSON.stringify({ operation_id: LEGACY_UUID, wanted: [] }),
    });
    const epochRef = { current: 0 };
    const calls: string[] = [];
    const latestRef: { current: LoadoutNavigationSnapshot } = {
      current: {
        reviewRequired: false,
        blocksLocal: () => false,
        enterLoadout: () => { calls.push("stale"); },
        onBlocked: () => { calls.push("blocked"); },
      },
    };
    let resolveStatus!: (value: unknown) => void;
    const pending = completePendingLoadoutNavigation(
      epochRef,
      latestRef,
      () => new Promise(resolve => { resolveStatus = resolve; }),
      storage,
    );
    latestRef.current = {
      reviewRequired: false,
      blocksLocal: () => false,
      enterLoadout: () => { calls.push("fresh"); },
      onBlocked: () => { calls.push("blocked"); },
    };
    resolveStatus({ equipment_add: { operation_id: LEGACY_UUID, state: "verified", error: null } });
    assert.equal(await pending, "entered");
    assert.deepEqual(calls, ["fresh"]);
  }

  // 4. Verify CharacterEditor wires switchMode epoch invalidation, local-blocker effect, and loadoutNavRef.
  const editorSrc = readFileSync(new URL("../../workshop/CharacterEditor.tsx", import.meta.url), "utf8");
  assert.match(editorSrc, /function switchMode\(next: Mode\)[\s\S]*?if \(next === mode\) return;\s*loadoutCheckEpoch\.current \+= 1;/);
  assert.match(editorSrc, /if \(localNavigationBlocked\) \{\s*loadoutCheckEpoch\.current \+= 1;\s*\}/);
  assert.match(editorSrc, /completePendingLoadoutNavigation\(loadoutCheckEpoch, loadoutNavRef, queryLiveAddStatus\)/);
});
