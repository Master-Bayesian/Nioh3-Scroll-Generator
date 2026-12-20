export type Container = "bag" | "storehouse";
export type Action = "unlock" | "lock" | "favorite" | "unfavorite";
export type Exclusion = "equipped" | "favorite" | "storehouse_unavailable" | "unknown_identity";
export type Target = { container: Container; slot: number; item_id: number; inventory_key: number; serial: string; record_sha256: string };
export type Policy = { exclude_equipped: boolean; exclude_favorites: boolean };
export type Selection = { action: Action; policy: Policy; targets: Target[] };
export type Item = Pick<Target, "container" | "slot" | "item_id"> & {
  record_ref: Target; class: "melee" | "ranged" | "armor" | "accessory" | "soul_core" | "unknown";
  level: number; plus: number; rarity: number; locked: boolean; favorite: boolean; equipped: boolean | null;
  set_bonus_plus: boolean; hell: boolean; enhanced_skill: number; has_star: boolean; defiled: boolean;
  grace_id: number | null; set_id: number | null; legality: "natural" | "unverified" | "unnatural" | "unknown";
  effects: { effect_id: number; value: number; star: boolean }[];
};
type Live = { process_id: number; process_birth: string; snapshot_id: string };
type Save = { save_id: string; source_sha256: string };
export type Collection = (Live | Pick<Save,"source_sha256">) & {
  storehouse_available: boolean; storehouse_unavailable_reason: string | null;
  capabilities: Record<Action, boolean>; items: Item[];
};
export type Review = { selected: number; eligible: number; excluded: number; unchanged: number;
  exclusions: Record<Exclusion, number>; targets: Target[];
  transitions: Record<"lock_cleared" | "lock_set" | "favorite_set" | "favorite_cleared", number> };
export type Receipt = { operation_id: string; state: "verified" | "rejected" | "uncertain"; verified_unlocked: number;
  remaining_locked: number; first_failed_container: Container | null; first_failed_slot: number | null; failure_code: string | null };
export type BatchResult = { equipment_collection: Collection } | { equipment_batch_review: Review } | { equipment_batch: Receipt };
export type BatchOperation =
  | { method: "save.equipment_collection"; params: Pick<Save,"save_id"> }
  | { method: "runtime.equipment_collection"; params: Record<string, never> }
  | { method: "save.equipment_batch_review" | "save.prepare_equipment_batch"; params: Save & Selection }
  | { method: "runtime.equipment_batch_review"; params: Live & Selection }
  | { method: "runtime.apply_equipment_batch"; params: Live & Selection & { operation_id: string; confirmed: true } }
  | { method: "runtime.equipment_batch_status"; params: { operation_id: string } };
