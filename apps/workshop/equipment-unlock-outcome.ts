import type { EquipmentUnlockFailureCode, EquipmentUnlockResult } from "../desktop/src/operations-api";

export const equipmentUnlockFailureMessage = {
  owner_check_failed: "无法验证装备所属角色。",
  owner_changed: "装备所属角色已变更。",
  capacity_check_failed: "无法验证装备容器容量。",
  record_read_failed: "写入前无法读取装备。",
  record_changed_before_write: "装备在写入前已变更。",
  write_failed: "无法写入装备标记。",
  readback_failed: "写入后无法读取装备。",
  readback_mismatch: "写入后读到的装备与预期不符。",
} satisfies Record<EquipmentUnlockFailureCode, string>;

export function notifyEquipmentUnlockChanges(
  outcome: EquipmentUnlockResult | null,
  onSnapshotChanged: () => void,
) {
  // An uncertain outcome may have cleared a favorite before verifying any unlock.
  if (outcome) onSnapshotChanged();
}
