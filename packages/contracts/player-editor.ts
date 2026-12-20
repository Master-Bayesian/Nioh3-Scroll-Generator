// Additive worker contracts checked after the base digest is computed.
export type PlayerEditorOperation =
  | {
      method: "runtime.prestige_snapshot";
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

export type PlayerEditorResult = PrestigeSnapshot | PrestigeEdit | PlayerResources | PlayerEdit;
