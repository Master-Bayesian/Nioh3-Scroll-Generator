import { pc30001, resourceEpoch } from "../tauri/pc30001-data";
import type {
  CompactCandidate,
  EquipmentDefinitions,
  EquipmentSelection,
  ReadRole,
  SelectionRequest,
  SlotOutcome,
} from "../../packages/contracts/equipment-selection";
import type { EquipmentRules } from "../../packages/contracts/protected-responses";
import type { EnhancedRulesFields } from "./enhanced-skill";
import type { TierRuleSnapshot } from "./equipment-conflict-diagnostics";
import { transientRead, validateEffectValuesResponse, type Pc3EquipmentRulesFields } from "./pc3-equipment-edit";

type Current = () => boolean;
type Flight = {
  current: Set<Current>;
  promise: Promise<unknown>;
  run: () => Promise<void>;
  cancel: () => void;
  priority: boolean;
};

/** Transport identity is independent of the selected record and its draft generation. */
export class ReadQueue {
  private active = 0;
  private waiting: Flight[] = [];
  private flights = new Map<string, Flight>();
  private readonly ready = new Map<string, unknown>();
  private readonly values = new Map<string, unknown>();
  private drainAt = 0;

  private pump() {
    if (this.drainAt && (this.active || Date.now() < this.drainAt)) return;
    this.drainAt = 0;
    while (this.active < 2 && this.waiting.length) {
      const next = this.waiting.shift()!;
      if (![...next.current].some((check) => check())) {
        next.cancel();
        continue;
      }
      this.active++;
      void next.run().finally(() => {
        this.active--;
        this.pump();
      });
    }
  }

  async read<T>(
    key: string,
    current: Current,
    load: () => Promise<T>,
    priority = true,
    cacheable: (value: T) => boolean = () => true,
    retry = true,
  ): Promise<T> {
    if (!current()) throw Error("OBSOLETE_READ");
    const cache = priority ? this.ready : this.values;
    if (cache.has(key)) {
      const result = cache.get(key) as T;
      cache.delete(key);
      cache.set(key, result);
      return result;
    }
    let flight = this.flights.get(key);
    if (!flight) {
      let resolve!: (value: T) => void, reject!: (error: unknown) => void;
      const promise = new Promise<T>((ok, fail) => {
        resolve = ok;
        reject = fail;
      });
      const consumers = new Set<Current>();
      const live = () => [...consumers].some((check) => check());
      const remove = () => {
        if (this.flights.get(key) === task) this.flights.delete(key);
      };
      const task: Flight = {
        priority,
        current: consumers,
        promise,
        cancel: () => {
          remove();
          reject(Error("OBSOLETE_READ"));
        },
        run: async () => {
          let delayed = false;
          try {
            const value = await load();
            if (live() && cacheable(value)) {
              cache.set(key, value);
              if (cache.size > (priority ? 24 : 256)) cache.delete(cache.keys().next().value!);
            }
            resolve(value);
          } catch (error) {
            if (retry && live() && transientRead(error)) {
              retry = false;
              delayed = true;
              this.drainAt = Date.now() + 100;
              this.waiting.push(task);
              setTimeout(() => this.pump(), 101);
            } else reject(error);
          } finally {
            if (!delayed) remove();
          }
        },
      };
      flight = task;
      this.flights.set(key, task);
      this.waiting = this.waiting.filter((other) => {
        if ([...other.current].some((check) => check())) return true;
        other.cancel();
        return false;
      });
      if (this.waiting.length >= 256) this.waiting.pop()!.cancel();
      if (priority) this.waiting.unshift(task);
      else this.waiting.push(task);
    }
    flight.current.add(current);
    this.pump();
    try {
      const value = (await flight.promise) as T;
      if (!current()) throw Error("OBSOLETE_READ");
      return value;
    } finally {
      flight.current.delete(current);
    }
  }
}

type RoleState = {
  views: Map<string, SelectionView>;
  queue: ReadQueue;
  capability: "unknown" | "compact" | "legacy";
  definitions?: EquipmentDefinitions;
};
let epoch = -1;
const roles = new Map<ReadRole, RoleState>();
function roleState(role: ReadRole) {
  if (epoch !== resourceEpoch) {
    epoch = resourceEpoch;
    roles.clear();
  }
  let state = roles.get(role);
  if (!state) {
    state = { views: new Map(), queue: new ReadQueue(), capability: pc30001 ? "unknown" : "legacy" };
    roles.set(role, state);
  }
  return state;
}

export function readValues(
  role: ReadRole,
  params: { effect_id: number; level: number; rarity: number; item_id?: number; familiarity_active?: boolean },
  current: Current,
) {
  const state = roleState(role);
  const key = [params.item_id, params.effect_id, params.rarity, params.level, !!params.familiarity_active].join(
    ":",
  );
  return state.queue.read(
    "value:" + key,
    () => state === roleState(role) && current(),
    () =>
      window.operations.execute({
        method: role === "save" ? "save.effect_values" : "runtime.effect_values",
        params,
      }),
    false,
    (value) => validateEffectValuesResponse(value, params.effect_id, params.rarity, params.level),
  );
}

type Rules = EquipmentRules & Pc3EquipmentRulesFields & EnhancedRulesFields;
export interface SelectionView {
  rules: Rules;
  tiers: TierRuleSnapshot[];
  slots?: SlotOutcome[];
}

function expand([effect_id, star, min, max, group, a, b, value, roll, skill]: CompactCandidate) {
  if (
    !Number.isInteger(effect_id) ||
    typeof star !== "boolean" ||
    (min === null) !== (max === null) ||
    (min !== null && max !== null && min > max)
  )
    throw Error("INVALID_SELECTION_POOL");
  return {
    effect_id,
    star,
    group,
    masks: [a, b] as [number, number],
    min: min ?? undefined,
    max: max ?? undefined,
    best: value === null || roll === null ? undefined : { value, roll },
    skill_key: skill ?? undefined,
  };
}

export function projectSelection(
  p: SelectionRequest,
  result: EquipmentSelection,
  defs: EquipmentDefinitions,
): SelectionView {
  const r = result.rules;
  const cap = r.familiarity_cap;
  const eligible = !p.adding && p.familiarity > 0 && cap !== undefined && cap > 0;
  const full = eligible && p.familiarity >= cap;
  if (
    !r.known ||
    r.item_id !== p.item_id ||
    r.rarity !== p.rarity ||
    r.level !== p.level ||
    r.hell !== p.hell ||
    r.mode_mask !== p.mode_mask ||
    !Number.isInteger(cap) ||
    result.familiarity_active !== full ||
    result.slots.length !== p.slots.length ||
    !defs.definitions_revision ||
    defs.definitions_revision !== result.definitions_revision
  )
    throw Error("INVALID_SELECTION_IDENTITY");
  const seen = new Set<number>();
  for (const slot of result.slots) {
    const input = p.slots.find((s) => s.index === slot.index);
    if (
      !input ||
      seen.has(slot.index) ||
      input.effect_id !== slot.effect_id ||
      slot.familiarity_active !==
        (eligible && (full || (input.original_applied && input.effect_id === input.original_id))) ||
      (slot.state !== "unavailable" &&
        (slot.state !== "ready" || !validateEffectValuesResponse(slot.entries, slot.effect_id, p.rarity, p.level)))
    )
      throw Error("INVALID_SELECTION_SLOT");
    seen.add(slot.index);
  }
  const rules: Rules = {
    ...r,
    ...defs,
    random_pool: result.pools.random.map(expand),
    skill_pool: result.pools.skill.map(expand),
    hell_pool: result.pools.hell.map(expand),
  };
  const membership = result.comparison;
  for (const pairs of Object.values(membership)) {
    if (pairs.some(([id, bits]) => !Number.isInteger(id) || !Number.isInteger(bits) || bits < 1 || bits > 63))
      throw Error("INVALID_SELECTION_MEMBERSHIP");
  }
  const tiers = ([4, 5] as const).flatMap((rarity) =>
    ([1, 2, 4] as const).map((dropMask) => {
      const bit = dropMask << (rarity === 4 ? 0 : 3);
      const ids = (role: keyof typeof membership) =>
        membership[role].filter(([, bits]) => bits & bit).map(([id]) => id);
      const pool = (role: keyof typeof membership) => ids(role).map((effect_id) => ({ effect_id }));
      const graces = ids("grace");
      const index = new Map<number, boolean>();
      for (const id of [...(rules.innate ?? []), ...ids("random"), ...ids("skill"), ...ids("hell")])
        index.set(id, false);
      if (rules.set_effect != null) index.set(rules.set_effect, false);
      for (const id of graces) index.set(id, true);
      return {
        rarity,
        dropMask,
        graces,
        index,
        random_pool: pool("random"),
        skill_pool: pool("skill"),
        hell_pool: pool("hell"),
      };
    }),
  );
  return { rules, tiers, slots: result.slots };
}

export function canUseLegacy(capability: "unknown" | "legacy" | "compact", current: boolean, error: unknown) {
  return current && capability === "unknown" &&
    /\b(?:PRIVATE_OR_UNKNOWN_OPERATION|UNKNOWN_METHOD|UNEXPECTED_METHOD|UNSUPPORTED_METHOD)\b/.test(String(error));
}

export async function selectEquipment(
  role: ReadRole,
  params: SelectionRequest,
  isCurrent: Current,
  legacyFull = false,
): Promise<SelectionView> {
  const state = roleState(role);
  const current = () => roleState(role) === state && isCurrent();
  const { item_id, level, rarity, hell, mode_mask } = params;
  if (state.capability !== "legacy") {
    const key = JSON.stringify(params);
    const hit = state.views.get(key);
    if (hit && current()) {
      state.views.delete(key);
      state.views.set(key, hit);
      return hit;
    }
    try {
      const raw = await state.queue.read(
        "selection:" + JSON.stringify(params),
        current,
        async () => {
          const result = await window.operations.execute({
            method: role === "runtime" ? "runtime.equipment_selection" : "save.equipment_selection",
            params,
          });
          if (!result || !("pools" in result)) throw Error("INVALID_SELECTION_RESPONSE");
          return result;
        },
        true,
        () => false,
      );
      if (!current()) throw Error("OBSOLETE_READ");
      if (state.definitions?.definitions_revision !== raw.definitions_revision) {
        const defs = await state.queue.read("definitions:" + raw.definitions_revision, current, async () => {
          const result = await window.operations.execute({
            method: role === "runtime" ? "runtime.equipment_definitions" : "save.equipment_definitions",
            params: {},
          });
          if (!result || !("definition_ids" in result) || result.definitions_revision !== raw.definitions_revision)
            throw Error("INVALID_DEFINITIONS_REVISION");
          return result;
        });
        if (!current()) throw Error("OBSOLETE_READ");
        if (state.definitions && state.definitions.definitions_revision !== defs.definitions_revision)
          state.views.clear();
        state.definitions = defs;
      }
      const view = projectSelection(params, raw, state.definitions);
      state.capability = "compact";
      if (view.slots?.every((slot) => slot.state === "ready")) {
        state.views.set(key, view);
        if (state.views.size > 24) state.views.delete(state.views.keys().next().value!);
      }
      return view;
    } catch (error) {
      if (!canUseLegacy(state.capability, current(), error)) throw error;
      state.capability = "legacy";
    }
  }
  const legacy = {
    item_id,
    level,
    rarity,
    hell,
    ...(pc30001 ? { mode_mask } : {}),
    ...(legacyFull ? { familiarity_active: true } : {}),
  };
  return state.queue.read(
    "rules:" + JSON.stringify(legacy),
    current,
    async () => {
      const rules = await window.operations.execute({
        method: role === "runtime" ? "runtime.equipment_rules" : "save.equipment_rules",
        params: legacy,
      });
      if (
        !rules ||
        !("known" in rules) ||
        !rules.known ||
        rules.item_id !== item_id ||
        (rules.level !== undefined && rules.level !== level) ||
        (rules.rarity !== undefined && rules.rarity !== rarity) ||
        (rules.hell !== undefined && rules.hell !== hell)
      )
        throw Error("INVALID_EQUIPMENT_RULES");
      return { rules, tiers: [] };
    },
    true,
    () => false,
  );
}
