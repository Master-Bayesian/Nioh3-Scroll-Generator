// Additive Grace Seeker contract types checked after the base schema digest.
import type { CharacterEquipment, ProtectedJob } from "./protected-responses";

export type GraceStatus =
  | "preview"
  | "found"
  | "locked"
  | "restricted"
  | "unreachable"
  | "step_limit"
  | "state_limit"
  | "cancelled"
  | "menu_unavailable";

export interface GraceMove {
  slot: number;
  effect: number;
  value: number;
  next: number;
}

export interface GraceSearch {
  grace_slot: number;
  /** @maxItems 33 */
  sequence: number[];
  cycle_start: number;
  /** @maxItems 32 */
  targets: number[];
  editable_mask: number;
  status: GraceStatus;
  /** @maxItems 33 */
  moves: GraceMove[];
}

export type GraceSearchOperation = {
  method: "save.grace_search";
  params: {
    save_id: string;
    source_sha256: string;
    slot_index: number;
    target: number;
    replace_mask: number;
  };
};

export type GraceCharacterEquipment = CharacterEquipment & {
  grace_candidate?: boolean;
};

export type GraceSearchJob = Omit<ProtectedJob, "kind" | "result"> & {
  kind: "save.grace_search";
  result: GraceSearch | null;
};

const GRACE_STATUSES = new Set<string>([
  "preview",
  "found",
  "locked",
  "restricted",
  "unreachable",
  "step_limit",
  "state_limit",
  "cancelled",
  "menu_unavailable",
]);

function isIntInRange(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

function isGraceMove(value: unknown): value is GraceMove {
  if (!value || typeof value !== "object") return false;
  const move = value as Record<string, unknown>;
  return (
    isIntInRange(move.slot, 0, 6) &&
    isIntInRange(move.effect, 0, 65535) &&
    typeof move.value === "number" &&
    Number.isInteger(move.value) &&
    isIntInRange(move.next, 0, 65535)
  );
}

export function isGraceSearchResult(value: unknown): value is GraceSearch {
  if (!value || typeof value !== "object") return false;
  const data = value as Record<string, unknown>;
  return (
    isIntInRange(data.grace_slot, 0, 6) &&
    Array.isArray(data.sequence) &&
    data.sequence.length <= 33 &&
    data.sequence.every((id) => isIntInRange(id, 0, 65535)) &&
    isIntInRange(data.cycle_start, -1, 32) &&
    Array.isArray(data.targets) &&
    data.targets.length <= 32 &&
    data.targets.every((id) => isIntInRange(id, 0, 65535)) &&
    isIntInRange(data.editable_mask, 0, 127) &&
    typeof data.status === "string" &&
    GRACE_STATUSES.has(data.status) &&
    Array.isArray(data.moves) &&
    data.moves.length <= 33 &&
    data.moves.every(isGraceMove)
  );
}
