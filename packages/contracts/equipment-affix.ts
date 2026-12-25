import type { ProtectedJob, EquipmentSeeds } from "./protected-responses";
import extension from "./equipment-affix-extension.json";

export type AffixQuery = {
  save_id: string;
  snapshot_id: string;
  source_sha256: string;
  context_digest: string;
  version: "2.0.2.0" | "3.0.2.0" | "3.1.1.0";
  revision: number;
  target: "live" | "save";
  major: "weapon" | "armor" | "accessory" | "core";
  subtype?: number;
  school?: 2048 | 4096;
  set_id?: number;
  action: "catalog" | "search" | "verify";
  difficulty: number;
  rarity: number;
  level: number;
  plus: number;
  mode_mask?: 1 | 2 | 4;
  hell: boolean;
  hell_skill?: number;
  set_plus: "any" | "required" | "excluded";
  grace?: number;
  want: number[][];
  policy?: { seeds: number; evaluations: number; millis: number; items: number; alternatives: number };
  cursor?: string;
  pick?: Pick<AffixHit, "item_id" | "seed" | "candidate_digest">;
};
export type AffixSlot = {
  index: number;
  effect_id: number;
  roll: number;
  value: number;
  marker: number;
  flags: number;
  star: boolean;
};
export type Projection = {
  item_id: number;
  seed: number;
  level: number;
  plus: number;
  rarity: number;
  set_bonus_plus: boolean;
  slots: AffixSlot[];
};
export type AffixHit = Projection & {
  candidate_digest: string;
  quality: number;
  roles: ("random" | "hell" | "set" | "innate" | "grace")[];
};
export type Comparison = Projection & { operation_id: string; plan_digest: string; enhanced_skill: number };
export type AffixRow = {
  item_id: number;
  covered: number;
  matches: number;
  empty: number;
  outcomes: AffixHit[];
  hell_skills: number[];
};
export type AffixPage = {
  advanced: boolean;
  job_id: string;
  query: AffixQuery;
  cursor: string | null;
  rows: AffixRow[];
  choices: [number, number][];
  graces: number[];
  progress: [number, number, number, number];
  generation_context: EquipmentSeeds["generation_context"];
  termination:
    | "catalog"
    | "verified"
    | "exhausted"
    | "blocked"
    | "cancelled"
    | "time_limit"
    | "work_limit"
    | "result_limit"
    | "pass_limit";
  counts: Record<
    | "scope"
    | "excluded"
    | "unsupported"
    | "blocked"
    | "pending"
    | "exhausted"
    | "matched"
    | "scanned"
    | "total"
    | "elapsed_ms"
    | "placeholders"
    | "unknown",
    number
  >;
};
export type AffixResult = { equipment_affix: AffixPage };
export type AffixJob = Omit<ProtectedJob, "kind" | "result"> & {
  kind: "save.equipment_affix_search";
  result: AffixResult | null;
};
export type AffixOperation = { method: AffixJob["kind"]; params: AffixQuery };

// Interpret only the closed subset used here, without dynamic code generation in WebView2.
type Shape = {
  type?: string;
  enum?: unknown[];
  anyOf?: Shape[];
  minimum?: number;
  maximum?: number;
  minItems?: number;
  maxItems?: number;
  items?: Shape;
  uniqueItems?: boolean;
  properties?: Record<string, Shape>;
  required?: string[];
  pattern?: string;
  minLength?: number;
  maxLength?: number;
};
function accepts(s: Shape, v: unknown): boolean {
  if (s.enum) return s.enum.includes(v);
  if (s.anyOf) return s.anyOf.some((k) => accepts(k, v));
  switch (s.type) {
    case undefined:
      return false;
    case "null":
      return v === null;
    case "integer":
      return typeof v === "number" && Number.isSafeInteger(v) && v >= s.minimum! && v <= s.maximum!;
    case "string":
      return (
        typeof v === "string" &&
        v.length >= (s.minLength ?? 0) &&
        v.length <= (s.maxLength ?? 64) &&
        (!s.pattern || new RegExp(s.pattern).test(v))
      );
    case "boolean":
      return typeof v === "boolean";
    case "array":
      return (
        Array.isArray(v) &&
        v.length >= s.minItems! &&
        v.length <= s.maxItems! &&
        (!s.uniqueItems || new Set(v).size === v.length) &&
        v.every((x) => accepts(s.items!, x))
      );
    case "object":
      return (
        !!v &&
        typeof v === "object" &&
        !Array.isArray(v) &&
        s.required!.every((k) => Object.hasOwn(v, k)) &&
        Object.entries(v).every(([k, x]) => Object.hasOwn(s.properties!, k) && accepts(s.properties![k], x))
      );
    default:
      return false;
  }
}
export function validAffixQuery(value: unknown): value is AffixQuery {
  return accepts(extension.requests[0].properties.params, value);
}
const resultSchema = extension.definitions.EquipmentAffixResult;
const hitSchema = resultSchema.properties.equipment_affix.properties.rows.items.properties.outcomes.items;
export function validHit(value: unknown): value is AffixHit {
  if (!accepts(hitSchema, value)) return false;
  const hit = value as AffixHit;
  const filled = hit.slots.filter((slot) => slot.effect_id !== 0xffffffff);
  return (
    hit.roles.length === filled.length &&
    hit.slots.every((s, i) => s.index === i && s.star === !!(s.flags & 4)) &&
    filled.every(
      (s, i) =>
        hit.roles[i] === "hell" ||
        hit.roles[i] === (s.flags & 1 ? "set" : s.flags & 2 ? "grace" : s.marker & 64 ? "innate" : "random"),
    )
  );
}
export function sameFields(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object" || Array.isArray(a) !== Array.isArray(b))
    return false;
  return (
    Object.keys(a).length === Object.keys(b).length &&
    Object.entries(a).every(([k, v]) => Object.hasOwn(b, k) && sameFields(v, (b as Record<string, unknown>)[k]))
  );
}
export function decodeAffix(value: unknown, jobId: string, query: AffixQuery): AffixPage {
  if (!validAffixQuery(query) || !accepts(resultSchema, value)) throw Error("AFFIX_PREVIEW");
  const page = (value as AffixResult).equipment_affix;
  if (
    page.job_id !== jobId ||
    !sameFields(page.query, query) ||
    page.generation_context !== (query.hell ? "hell_conversion_zero_flags" : "reward_zero_flags") ||
    new Set(page.rows.map((r) => r.item_id)).size !== page.rows.length ||
    page.rows.some((row) =>
      row.outcomes.some(
        (h) =>
          !validHit(h) ||
          row.item_id !== h.item_id ||
          h.rarity !== query.rarity ||
          !query.want.every((group) => h.slots.some((s) => group.includes(s.effect_id))) ||
          (query.grace !== undefined &&
            !h.slots.some((s) => s.effect_id === query.grace && (s.flags & 2) !== 0)) ||
          (query.set_plus !== "any" && h.set_bonus_plus !== (query.set_plus === "required")),
      ),
    )
  )
    throw Error("AFFIX_PREVIEW");
  return page;
}
export function matchesPreview(hit: AffixHit, comparison: unknown, operation: string, digest: string | null) {
  if (!digest || !validHit(hit) || !accepts(extension.comparison, comparison)) return false;
  const { item_id, seed, level, plus, rarity, set_bonus_plus, slots } = hit;
  return sameFields(comparison, {
    item_id,
    seed,
    level,
    plus,
    rarity,
    set_bonus_plus,
    slots,
    operation_id: operation,
    plan_digest: digest,
    enhanced_skill: 0,
  });
}
export type Adoption = {
  query: AffixQuery;
  hit: AffixHit;
  progress: AffixPage["progress"];
  skills: number[];
  covered: number;
};
export function isPc3(version: AffixQuery["version"]): boolean {
  return version === "3.0.2.0" || version === "3.1.1.0";
}
export function liveAllowed(q: AffixQuery, h: AffixHit) {
  return (
    (q.mode_mask ?? 1) === 1 &&
    !q.hell &&
    q.major !== "core" &&
    !(isPc3(q.version) && q.major === "weapon" && q.rarity === 5) &&
    !q.hell_skill &&
    h.level === q.level &&
    h.plus === q.plus &&
    h.level <= (isPc3(q.version) ? 200 : 180) &&
    h.plus <= 120
  );
}
export function groups(q: Pick<AffixQuery, "want" | "grace">) {
  return q.grace === undefined ? q.want : [...q.want, [q.grace]];
}

export type AffixOwner = Readonly<Pick<AffixQuery, "save_id" | "source_sha256" | "snapshot_id" | "context_digest" | "version">>;
export function affixOwner({save_id,source_sha256,snapshot_id,context_digest,version}: AffixOwner): AffixOwner {
  return {save_id,source_sha256,snapshot_id,context_digest,version};
}
export function ownsAffix(owner: AffixOwner, inventory: Omit<AffixOwner,"version"|"context_digest"> & {context_digest?:string} | null | undefined, version: AffixOwner["version"]) {
  return !!inventory && inventory.save_id === owner.save_id && inventory.source_sha256 === owner.source_sha256 &&
    inventory.snapshot_id === owner.snapshot_id && inventory.context_digest === owner.context_digest && version === owner.version;
}
