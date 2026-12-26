// Additive worker contracts checked after the base digest is computed.
import type { SavePlan } from "./protected-responses";

export type PlayerEditorOperation =
  | ShuraJadeOperation
  | {
      method: "runtime.prestige_snapshot";
      params: {};
    }
  | TitleProgressOperation
  | {
      method: "runtime.prestige_status";
      params: {
        operation_id?: string;
      };
    }
  | {
      method: "runtime.prestige_recover";
      params: {
        operation_id: string;
      };
    }
  | {
      method: "runtime.prestige_edit";
      params: {
        operation_id: string;
        process_id: number;
        process_birth: string;
        snapshot_id: string;
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        available: number;
        confirmed: true;
      };
    }
  | {
      method: "runtime.player_resources";
      params: {
        modules?: PlayerResourceModule[];
      };
    }
  | {
      method: "runtime.player_status";
      params: {
        operation_id?: string;
      };
    }
  | {
      method: "runtime.player_recover";
      params: {
        operation_id: string;
      };
    }
  | {
      method: "runtime.player_edit";
      params: {
        operation_id: string;
        process_id: number;
        process_birth: string;
        snapshot_id: string;
        field: "ingot" | "fragments" | "glory" | "clan_rank";
        clan_id: number;
        value: string;
        confirmed: true;
      };
    };

export interface PrestigeSnapshot {
  prestige: {
    owner_binding?: string;
    process_id: number;
    process_birth: string;
    snapshot_id: string;
    max_budget: number;
    experimental: true;
    /**
     * @minItems 9
     * @maxItems 9
     */
    categories: [
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      },
      {
        category_id: 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
        rank: number;
        fame: number;
        earned: number;
        spent: number;
        available: number;
        editable: boolean;
      }
    ];
  };
}
export interface PrestigeEdit {
  prestige_edit: {
    operation_id: string | null;
    state: "verified" | "rejected" | "uncertain" | "not_applied" | "expired";
    category_id: (50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813) | null;
    before: number | null;
    after: number | null;
    process_id: number | null;
    process_birth: string | null;
    error: string | null;
  };
}
export type PlayerResourceModule = "ingot" | "fragments" | "glory" | "clans";
export type PlayerResourceModuleReason =
  | "signature_mismatch"
  | "thresholds_mismatch"
  | "wrapper_mismatch"
  | "account_pointer_invalid"
  | "memory_read_failed"
  | "value_out_of_range"
  | "mirror_out_of_range"
  | "glory_mirror_mismatch"
  | "unknown_current_clan"
  | "current_clan_mirror_mismatch"
  | "corrupted_clan_table"
  | "contribution_overflow"
  | "state_changed_while_reading";
export type GloryEditBlockReason = "sequence_mismatch" | "mirror_mismatch";
export type CurrentClanState =
  | "unaffiliated"
  | "synced"
  | "record_missing"
  | "tenure_clock_unavailable";
export type ClanRowReadOnlyReason = "tenure_clock_unavailable";
export type ClockUnavailableReason =
  | "clock_pointer_invalid"
  | "clock_changed_while_reading"
  | "clock_frequency_invalid"
  | "clock_arithmetic_out_of_bounds"
  | "clock_platform_unsupported";
export type IngotOwnershipState = "owned" | "absent" | "unavailable";
export type IngotOwnershipReason =
  | "held_read_failed"
  | "held_framing_mismatch"
  | "held_unrecognized_item_flags"
  | "storage_read_failed"
  | "storage_framing_mismatch"
  | "storage_unrecognized_item_flags";

export type PlayerResourceModuleSlice<T> =
  | { status: "not_requested" }
  | { status: "unavailable"; reason_code: PlayerResourceModuleReason }
  | ({ status: "available"; snapshot_id: string } & T);

export type PlayerResourceClanRow = { clan_id: number; stored: string } & (
  | { editable: true; rank: number; tenure: string; read_only_reason: null }
  | { editable: false; rank: null; tenure: null; read_only_reason: ClanRowReadOnlyReason }
);

type IngotOwnership<Reason extends IngotOwnershipReason | null = IngotOwnershipReason> =
  | { ingot_owned: true; ingot_ownership_state: "owned"; ingot_ownership_reason: null }
  | { ingot_owned: false; ingot_ownership_state: "absent"; ingot_ownership_reason: null }
  | { ingot_owned: false; ingot_ownership_state: "unavailable"; ingot_ownership_reason: Reason };

type GloryAvailability =
  | { editable: true; edit_block_reason: null }
  | { editable: false; edit_block_reason: GloryEditBlockReason };

type ClanClock =
  | { current_clan_state: Exclude<CurrentClanState, "tenure_clock_unavailable">; clock_reason: null }
  | { current_clan_state: "tenure_clock_unavailable"; clock_reason: ClockUnavailableReason };

export interface PlayerResourceModules {
  ingot: PlayerResourceModuleSlice<{ value: string; max: string } & IngotOwnership>;
  fragments: PlayerResourceModuleSlice<{ value: string; max: string }>;
  glory: PlayerResourceModuleSlice<{ value: string; max: string } & GloryAvailability>;
  clans: PlayerResourceModuleSlice<{
    current_clan_id: number;
    /**
     * @maxItems 50
     */
    clans: PlayerResourceClanRow[];
  } & ClanClock>;
}

export interface PlayerResources {
  // Scoped snapshots use a null reason for an unrequested flat placeholder.
  player_resources: {
    process_id: number;
    process_birth: string;
    snapshot_id: string;
    experimental: true;
    ingot: string;
    ingot_max: string;
    fragments: string;
    fragments_max: string;
    glory: string;
    glory_max: string;
    glory_editable: boolean;
    current_clan_id: number;
    /**
     * @maxItems 50
     */
    clans: {
      clan_id: number;
      rank: number;
      stored: string;
      tenure: string;
    }[];
    modules?: PlayerResourceModules;
  } & IngotOwnership<IngotOwnershipReason | null>;
}
/** A missing runtime.player_status(id) stays uncertain with null field,
 * before, after and error, and clan_id 0. Only serialized recovery can
 * seal an unadmitted ID as not_applied. Discovery without an ID is unchanged.
 */
export interface PlayerEdit {
  player_edit: {
    operation_id: string | null;
    state: "verified" | "rejected" | "uncertain" | "not_applied" | "expired";
    field: ("ingot" | "fragments" | "glory" | "clan_rank") | null;
    clan_id: number;
    before: string | null;
    after: string | null;
    error: string | null;
  };
}

export type TitleProgressCategoryId = 50152 | 19338 | 41583 | 29207 | 60307 | 1486 | 18917 | 50326 | 41813;
export type TitleProgressAvailability = "present" | "absent" | "unknown";
export type TitleProgressAcquisition = "acquired" | "unacquired" | "absent" | "unknown";

export interface TitleProgressRow {
  id: number;
  category_id: TitleProgressCategoryId;
  kind: 0 | 1 | 2;
  key: number;
  count: string | null;
  availability: TitleProgressAvailability;
  threshold: number;
  fame: number;
  acquisition: TitleProgressAcquisition;
  editable: false;
}

export interface TitleProgressSnapshot {
  title_progress: {
    snapshot_id: string;
    process_id: number;
    process_birth: string;
    owner_binding: string;
    ranks: {
      level: number;
      fame: number;
      points: number;
    }[];
    titles: TitleProgressRow[];
  };
}

export type PlayerEditorDirectResult = PrestigeSnapshot | PrestigeEdit | TitleProgressSnapshot | TitleProgressReview | TitleProgressEdit | PlayerResources | PlayerEdit | SaveShuraJade | LiveShuraJade | ShuraJadeEdit;

export type ShuraJadePlan = Omit<SavePlan, "kind" | "preview"> & {
  kind: "edit";
  preview: { shura_jade: ShuraJadeReview };
};

export interface PlayerEditorJobResults {
  "runtime.prestige_recover": PrestigeEdit;
  "runtime.prestige_edit": PrestigeEdit;
  "runtime.player_recover": PlayerEdit;
  "runtime.player_edit": PlayerEdit;
  "runtime.shura_jade_edit": ShuraJadeEdit;
  "runtime.shura_jade_recover": ShuraJadeEdit;
  "save.shura_jade_snapshot": SaveShuraJade;
  "save.shura_jade_prepare": ShuraJadePlan;
  "runtime.title_progress_edit": TitleProgressEdit;
  "runtime.title_progress_recover": TitleProgressEdit;
}

export type PlayerEditorResult = PlayerEditorDirectResult | PlayerEditorJobResults[keyof PlayerEditorJobResults];

export type ShuraJadeField = "quantity" | "count_a" | "count_b" | "stat";
export type ShuraJadeChange = { field: ShuraJadeField; value: string } | { kind: "gain"; delta: string };
export interface ShuraJadeReview {
  before: ShuraJadeValues;
  after: ShuraJadeValues;
  intent?: ShuraJadeChange;
}

type ProcessReview = { process_id: number; process_birth: string; snapshot_id: string };
type SaveReview = { save_id: string; source_sha256: string };

export type ShuraJadeOperation =
  | { method: "save.shura_jade_snapshot"; params: { save_id: string } }
  | { method: "save.shura_jade_prepare"; params: SaveReview & ShuraJadeChange }
  | { method: "runtime.shura_jade_snapshot"; params: Record<string, never> }
  | { method: "runtime.shura_jade_status"; params: { operation_id?: string } }
  | { method: "runtime.shura_jade_recover"; params: { operation_id: string } }
  | { method: "runtime.shura_jade_edit"; params: ProcessReview & ShuraJadeChange & { operation_id: string; confirmed: true } };

export interface ShuraJadeValues {
  owned: boolean;
  quantity: number | null;
  count_a: number;
  /** Legacy receipt field for the serialized notification bit. */
  unlocked: boolean;
  notification_pending?: boolean | null;
  paid?: number | null;
  merchant_spent?: number;
  available?: number | null;
  cumulative_tier?: number;
  next_threshold?: number | null;
  attack_bonus?: number;
  defense_bonus?: number;
  count_b: number;
  stat: string | null;
}

export type SaveShuraJade = SaveReview & { shura_jade: ShuraJadeValues };
export type LiveShuraJade = ProcessReview & { shura_jade: ShuraJadeValues };
export interface ShuraJadeEdit {
  shura_jade_edit: {
    operation_id: string | null;
    state: "verified" | "rejected" | "uncertain" | "not_applied" | "expired";
    intent?: ShuraJadeChange;
    before: ShuraJadeValues | null;
    after: ShuraJadeValues | null;
    error: string | null;
  };
}

type TPKey = {kind:0;key:number}|{kind:1;key:number}|{kind:2;key:number}
type TPIdentity = {process_id:number;process_birth:string;owner_binding:string;
  snapshot_id:string;prestige_snapshot_id:string}
type TPSelection = TPKey & {snapshot_id:string;target:string}
type TPQuery = Record<string,never> | {
  edit_version:1;prestige_snapshot_id:string;review?:TPSelection
}
export type TitleProgressOperation =
  | {method:"runtime.title_progress_snapshot";params:TPQuery}
  | {method:"runtime.title_progress_edit";params:TPIdentity & TPKey & {
      target:string;operation_id:string;review_id:string;confirmed:true}}
  | {method:"runtime.title_progress_status";params:{operation_id?:string}}
  | {method:"runtime.title_progress_recover";params:{operation_id:string}}
type TPReason = "event_kind_unsupported"|"side_path_key_unsupported"
  |"absent_defeat_entry_unverified"|"zero_defeat_entry_unverified"|"counter_unverified"
  |"already_at_cap"|"already_acquired"|"eligibility_unverified"|"reward_unverified"
  |"writer_unavailable"|"save_mode_readonly"
type TPClaim = Exclude<TitleProgressAcquisition,"unknown">
type TPRow = Omit<TitleProgressRow,"editable"> & (
  | {editable:false;read_only_reason:TPReason;max_target:null;max_delta:null}
  | ({editable:true;read_only_reason:null;max_target:string;count:string;
      availability:"present";acquisition:TPClaim} &
      ({kind:0;max_delta:string}|{kind:1;max_delta:"1"}|{kind:2;max_delta:"1"|"2"|"3"}))
  | ({editable:true;read_only_reason:null;kind:2;count:null;
      availability:"absent";acquisition:TPClaim} &
      ({max_target:"1";max_delta:"1"}|{max_target:"2";max_delta:"2"}|
       {max_target:"3";max_delta:"3"})))
type TPBudget = {fame:number;rank:number;earned:number;spent:number;available:number}
type TPSibling = {id:number;threshold:number;before:TPClaim;after:TPClaim;
  nominal_fame:number;credited_fame:number}
type TPPlan = TPKey & {review_id:string;current:string;target:string;
  category_id:TitleProgressCategoryId;siblings:TPSibling[];before:TPBudget;
  expected:TPBudget;fame_delta:number;earned_delta:number}
export type TitleProgressReview = {title_progress_review:
  Omit<TitleProgressSnapshot["title_progress"],"titles"> & TPIdentity &
  {edit_version:1;titles:TPRow[];preview:TPPlan|null}}
type TPError = `TITLE_PROGRESS_${"UNSUPPORTED"|"REFUSED"|"STALE"|"UNAVAILABLE"|
  "READ_ONLY"|"NOT_INCREASING"|"TARGET_LIMIT"|"GATE_UNVERIFIED"|"REWARD_INVALID"|
  "ID_CONFLICT"|"RECOVERY_REQUIRED"|"MODE_BLOCKED"|"IDLE_TIMEOUT"|"OWNER_PENDING"|
  "READBACK_MISMATCH"|"RECEIPT_IO"|"DISPATCH_UNCERTAIN"|"CANCELLED"}`
type TPReceipt = TPIdentity & {operation_id:string;plan:TPPlan} & (
  | {state:"prepared"|"attempted";outcome:null;error:null}
  | {state:"uncertain";outcome:null;error:TPError}
  | {state:"verified";outcome:"applied";error:null}
  | {state:"rejected";outcome:"not_applied";error:TPError}
  | {state:"expired";outcome:"unknown";error:null}
  | {state:"recovered";outcome:"applied"|"not_applied";error:null})
export type TitleProgressEdit = {title_progress_edit:TPReceipt |
  {state:"not_admitted";operation_id:string;outcome:"not_applied"} |
  {state:"none";operation_id:string|null}}
