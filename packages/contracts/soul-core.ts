import type { ProtectedJob } from "./protected-responses";
export type SoulCoreSearch = {
  soul_core_pool: number[];
  editable_mask: number;
  states?: number;
  complete_depth?: number;
  elapsed_ms?: number;
  status:
    | "found"
    | "preview"
    | "unreachable"
    | "cancelled"
    | "time_limit"
    | "step_limit"
    | "state_limit";
  moves: {
    slot: number;
    choice?: number;
    replaced_effect_id: number;
    effect_id: number;
    star: boolean;
    counter_after: number;
  }[];
};
export type SoulCoreOperation = {
  method: "save.soul_core_search";
  params: {
    save_id: string;
    source_sha256: string;
    slot_index: number;
    target_effect_ids: number[];
    target_effect_groups?: number[][];
    replace_mask: number;
    max_depth?: number;
  };
};
export type SoulCoreJob = Omit<ProtectedJob, "kind" | "result"> & {
  kind: SoulCoreOperation["method"];
  result: SoulCoreSearch | null;
};
