import type { IngotOwnershipReason, IngotOwnershipState, PlayerResources } from "../../packages/contracts/player-editor";
import { localize, localizeFormat } from "./presentation";

type OwnershipSlice = Pick<
  PlayerResources["player_resources"],
  "ingot_owned" | "ingot_ownership_state" | "ingot_ownership_reason"
>;

/**
 * Resolve Silabar Ingot ownership strictly fail-closed.
 * Only allows writes when both `ingot_ownership_state === "owned"` and
 * `ingot_owned === true` (or legacy snapshots without `ingot_ownership_state`
 * where `ingot_owned === true`). Any unavailable or unrecognized state fails closed.
 */
export function resolveIngotOwnershipState(
  snapshot: Pick<OwnershipSlice, "ingot_owned"> & { ingot_ownership_state?: IngotOwnershipState | string },
): IngotOwnershipState {
  const raw = snapshot.ingot_ownership_state;
  if (raw === undefined) {
    return snapshot.ingot_owned ? "owned" : "absent";
  }
  switch (raw as IngotOwnershipState) {
    case "owned":
      return snapshot.ingot_owned ? "owned" : "unavailable";
    case "absent":
      return "absent";
    case "unavailable":
      return "unavailable";
    default:
      return "unavailable";
  }
}

export function canEditIngot(
  snapshot: Pick<OwnershipSlice, "ingot_owned"> & { ingot_ownership_state?: IngotOwnershipState | string },
): boolean {
  return resolveIngotOwnershipState(snapshot) === "owned";
}

/** Closed sanitized player-facing reason for degraded Silabar Ingot ownership checks. */
export function ingotOwnershipReasonText(reason: IngotOwnershipReason | null | undefined): string {
  switch (reason) {
    case "held_read_failed":
      return "持有道具列表读取失败";
    case "held_framing_mismatch":
      return "持有道具列表结构未通过校验";
    case "held_unrecognized_item_flags":
      return "持有道具列表包含未识别的标记";
    case "storage_read_failed":
      return "仓库道具列表读取失败";
    case "storage_framing_mismatch":
      return "仓库道具列表结构未通过校验";
    case "storage_unrecognized_item_flags":
      return "仓库道具列表包含未识别的标记";
    case null:
    case undefined:
      return "道具容器未通过布局校验";
    default:
      return "道具容器未通过布局校验";
  }
}

export function formatIngotOwnershipUnavailableMessage(reason: IngotOwnershipReason | null | undefined): string {
  return localizeFormat(
    "暂时无法核实是否持有灵银地金（{reason}），已禁止修改储存精华；武功、武家与常世的残思不受影响。",
    { reason: localize(ingotOwnershipReasonText(reason)) },
  );
}
