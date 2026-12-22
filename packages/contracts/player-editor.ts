// Additive worker contracts checked after the base digest is computed.
export type PlayerEditorOperation =
  | ShuraJadeOperation
  | {
      method: "runtime.prestige_snapshot";
      params: {};
    }
  | {
      method: "runtime.title_progress_snapshot";
      params: {};
    }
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
      params: {};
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
export interface PlayerResources {
  player_resources: {
    process_id: number;
    process_birth: string;
    snapshot_id: string;
    experimental: true;
    ingot_owned: boolean;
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
  };
}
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

export type PlayerEditorResult = PrestigeSnapshot | PrestigeEdit | TitleProgressSnapshot | PlayerResources | PlayerEdit | SaveShuraJade | LiveShuraJade | ShuraJadeEdit;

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
