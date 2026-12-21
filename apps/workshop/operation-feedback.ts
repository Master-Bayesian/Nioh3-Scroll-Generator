import type { OperationReceipt } from "../../packages/contracts/protected-responses";

export function clearArchivedOperations(storage: Pick<Storage, "removeItem">) {
  for (const key of [
    "nioh3-review-live-batch", "nioh3-live-equipment-add", "nioh3-prestige-operation-v1",
    "nioh3-player-resource-operation-v1", "nioh3-shura-jade-pending",
  ]) storage.removeItem(key);
}

const warningPrefix = "修改已写入存档，但有警告：";
export function commitWarning(receipt: Pick<OperationReceipt, "commit_status" | "warning">) {
  return receipt.commit_status === "committed_with_warning"
    ? warningPrefix + (receipt.warning || "请核对操作回执") + "。请勿重复写入。"
    : "";
}

export function isCommitWarning(text: string) {
  return text.startsWith(warningPrefix);
}
