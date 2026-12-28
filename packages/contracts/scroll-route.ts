// Additive Scroll Route Planner contract types checked after the base schema digest.
import type { ProtectedJob } from "./protected-responses";

export const SCROLL_ROUTE_REASONS = [
  "too_many_required_effects",
  "unknown_target_effect",
  "fixed_slot_capacity",
  "conflict_group",
  "conflict_mask",
  "category_cap_exceeded",
  "no_attempts_remaining",
  "counter_limit_reached",
  "invalid_record",
  "painting_residual_invalid",
  "transition_unavailable",
  "pool_index_failed",
  "unreachable_in_scroll_pool",
] as const;
export type ScrollRouteReason = typeof SCROLL_ROUTE_REASONS[number];

export type ScrollRouteStatus =
  | "already_satisfied"
  | "found"
  | "impossible"
  | "exhausted"
  | "depth_limit"
  | "state_limit"
  | "time_limit"
  | "cancelled"
  | "insufficient_data";

export type ScrollRouteAction = "keep" | "replace";

export interface ScrollRouteEffect {
  slot: number;
  effect_id: number;
  value: number;
  roll_percent: number;
  star: boolean;
  is_grace: boolean;
  is_locked: boolean;
}

export interface ScrollRouteStep {
  step: number;
  action: ScrollRouteAction;
  target_slot: number | null;
  replaced_effect_id: number | null;
  gained_effect_id: number | null;
  gained_value: number | null;
  gained_roll: number | null;
  painting_effect_id: number | null;
  painting_slot: number | null;
  finishing_success?: boolean;
  finishing_new_rarity?: number | null;
  finishing_grace_effect_id?: number | null;
  finishing_boosted_slots?: number[];
  attempt_preserved: boolean;
  attempts_before: number;
  attempts_after: number;
  counter_after: number;
  pity_after: number;
  /** @maxItems 7 */
  result_effects: ScrollRouteEffect[];
}

export interface ScrollRouteSolution {
  /** @maxItems 20 */
  steps: ScrollRouteStep[];
}

export interface ScrollRouteMetrics {
  expanded_states: number;
  discovered_states: number;
  elapsed_ms: number;
  deepest_complete_depth: number;
  all_ties_enumerated: boolean;
}

export interface ScrollRoutePlan {
  status: ScrollRouteStatus;
  reason_code: ScrollRouteReason | null;
  reason_detail: string | null;
  /** @maxItems 7 */
  reason_effect_ids: number[];
  /** @maxItems 5 */
  solutions: ScrollRouteSolution[];
  metrics: ScrollRouteMetrics;
}

export interface ScrollRouteParams {
  record_hex: string;
  context_digest: string;
  target_effect_ids: number[];
  target_effect_groups?: number[][];
  keep_effect_ids?: number[];
  locked_mask?: number;
  preservation_threshold?: number;
  lock_default_painting?: boolean;
  max_depth?: number;
  max_states?: number;
  max_solutions?: number;
  time_budget_ms?: number;
}

export type ScrollRouteOperation = {
  method: "save.scroll_completion_plan" | "runtime.scroll_completion_plan";
  params: ScrollRouteParams;
};

export type ScrollRouteJob = Omit<ProtectedJob, "kind" | "result"> & {
  kind: "save.scroll_completion_plan" | "runtime.scroll_completion_plan";
  result: ScrollRoutePlan | null;
};

export interface EffectValueParams {
  scale: number;
  base: number;
  lo: number;
  hi: number;
  fam_scale: number;
  fam_base: number;
  fam_hi: number;
  acc_scale: number;
  acc_base: number;
  acc_lo: number;
  acc_hi: number;
  upper20: boolean;
}

export interface EffectDisambiguationMetadata {
  raw_rarity_tier: number;
  star: boolean;
  hell: boolean;
  grace: boolean;
  journey_start: number | null;
  scope: number;
  payload_group: number | null;
}

export const EFFECT_SCOPE_BITS = {
  melee: 1 << 0,
  ranged: 1 << 1,
  armor: 1 << 2,
  accessory: 1 << 3,
  soul_core: 1 << 4,
  scroll: 1 << 5,
} as const;

const SCROLL_ROUTE_STATUSES = new Set<string>([
  "already_satisfied",
  "found",
  "impossible",
  "exhausted",
  "depth_limit",
  "state_limit",
  "time_limit",
  "cancelled",
  "insufficient_data",
]);

function isIntInRange(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

function isScrollRouteEffect(value: unknown): value is ScrollRouteEffect {
  if (!value || typeof value !== "object") return false;
  const item = value as Record<string, unknown>;
  return (
    isIntInRange(item.slot, 0, 6) &&
    isIntInRange(item.effect_id, 1, 65535) &&
    typeof item.value === "number" &&
    Number.isInteger(item.value) &&
    isIntInRange(item.roll_percent, 0, 100) &&
    typeof item.star === "boolean" &&
    typeof item.is_grace === "boolean" &&
    typeof item.is_locked === "boolean"
  );
}

function isScrollRouteStep(value: unknown): value is ScrollRouteStep {
  if (!value || typeof value !== "object") return false;
  const step = value as Record<string, unknown>;
  return (
    isIntInRange(step.step, 1, 20) &&
    (step.action === "keep" || step.action === "replace") &&
    (step.target_slot === null || isIntInRange(step.target_slot, 0, 6)) &&
    (step.replaced_effect_id === null || isIntInRange(step.replaced_effect_id, 1, 65535)) &&
    (step.gained_effect_id === null || isIntInRange(step.gained_effect_id, 1, 65535)) &&
    (step.gained_value === null || (typeof step.gained_value === "number" && Number.isInteger(step.gained_value))) &&
    (step.gained_roll === null || isIntInRange(step.gained_roll, 0, 100)) &&
    (step.painting_effect_id === null || isIntInRange(step.painting_effect_id, 1, 65535)) &&
    (step.painting_slot === null || isIntInRange(step.painting_slot, 0, 6)) &&
    (step.finishing_success === undefined || typeof step.finishing_success === "boolean") &&
    (step.finishing_new_rarity == null || isIntInRange(step.finishing_new_rarity, 0, 255)) &&
    (step.finishing_grace_effect_id == null || isIntInRange(step.finishing_grace_effect_id, 1, 65535)) &&
    (step.finishing_boosted_slots === undefined || (Array.isArray(step.finishing_boosted_slots) &&
      step.finishing_boosted_slots.length <= 7 && new Set(step.finishing_boosted_slots).size === step.finishing_boosted_slots.length &&
      step.finishing_boosted_slots.every((slot: unknown) => isIntInRange(slot, 0, 6)))) &&
    typeof step.attempt_preserved === "boolean" &&
    isIntInRange(step.attempts_before, 0, 255) &&
    isIntInRange(step.attempts_after, 0, 255) &&
    isIntInRange(step.counter_after, 0, 65535) &&
    isIntInRange(step.pity_after, 0, 255) &&
    Array.isArray(step.result_effects) &&
    step.result_effects.length <= 7 &&
    step.result_effects.every(isScrollRouteEffect)
  );
}

export function isScrollRoutePlanResult(value: unknown): value is ScrollRoutePlan {
  if (!value || typeof value !== "object") return false;
  const data = value as Record<string, unknown>;
  const metrics = data.metrics as Record<string, unknown> | undefined;
  return (
    typeof data.status === "string" &&
    SCROLL_ROUTE_STATUSES.has(data.status) &&
    (data.reason_code === null || (typeof data.reason_code === "string" && SCROLL_ROUTE_REASONS.some(code => code === data.reason_code))) &&
    (data.reason_detail === null || (typeof data.reason_detail === "string" && data.reason_detail.length <= 512)) &&
    Array.isArray(data.reason_effect_ids) &&
    data.reason_effect_ids.length <= 7 &&
    data.reason_effect_ids.every((id) => isIntInRange(id, 1, 65535)) &&
    Array.isArray(data.solutions) &&
    data.solutions.length <= 5 &&
    data.solutions.every((sol) => {
      if (!sol || typeof sol !== "object") return false;
      const steps = (sol as Record<string, unknown>).steps;
      return Array.isArray(steps) && steps.length <= 20 && steps.every(isScrollRouteStep);
    }) &&
    !!metrics &&
    typeof metrics === "object" &&
    isIntInRange(metrics.expanded_states, 0, 100000) &&
    isIntInRange(metrics.discovered_states, 0, 100000) &&
    typeof metrics.elapsed_ms === "number" &&
    Number.isInteger(metrics.elapsed_ms) &&
    metrics.elapsed_ms >= 0 &&
    isIntInRange(metrics.deepest_complete_depth, 0, 20) &&
    typeof metrics.all_ties_enumerated === "boolean"
  );
}
