import React, { useId, useRef, useState } from "react";
import type {
  EquipmentUnlockOptions,
  EquipmentUnlockPreview,
  EquipmentUnlockResult,
} from "../desktop/src/operations-api";
import type { SavePlan } from "../../packages/contracts/protected-responses";
import { SavePicker } from "./CartActions";
import { equipmentUnlockFailureMessage, notifyEquipmentUnlockChanges } from "./equipment-unlock-outcome";
import { errorText } from "./public-errors";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";

type Props = {
  disabled: boolean;
  onBusy: (busy: boolean) => void;
} & (
  | { mode: "save"; saveId: string; onPrepared: (plan: SavePlan) => void }
  | { mode: "live"; processId: number; backupPath?: string; backupBusy: boolean; onSnapshotChanged: () => void }
);

const title = "一键解锁受保护装备";

export function EquipmentUnlockModal(props: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<EquipmentUnlockPreview | null>(null);
  const [outcome, setOutcome] = useState<EquipmentUnlockResult | null>(null);
  const [error, setError] = useState("");
  const [options, setOptions] = useState<EquipmentUnlockOptions>({
    include_bag: true,
    include_storehouse: false,
    exclude_equipped: true,
    also_remove_favorite: false,
  });

  async function run(action: () => Promise<void>) {
    setBusy(true);
    props.onBusy(true);
    setError("");
    try {
      await action();
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
      props.onBusy(false);
    }
  }

  function open() {
    setPreview(null);
    setOutcome(null);
    dialog.current?.showModal();
    void run(async () => {
      const result = props.mode === "save"
        ? await saveObserver!.run(() => window.operations.execute({
            method: "save.equipment_unlock_preview", params: { save_id: props.saveId },
          }))
        : await runtimeObserver!.run(() => window.operations.execute({
            method: "runtime.equipment_unlock_preview", params: {},
          }));
      if (!result || !("equipment_unlock_preview" in result)) {
        throw new Error("EQUIPMENT_UNLOCK_PREVIEW_EXPECTED");
      }
      const reviewed = result.equipment_unlock_preview;
      if (props.mode === "live" && (!("process_id" in reviewed) || reviewed.process_id !== props.processId)) {
        throw new Error("CHARACTER_PROCESS_STALE");
      }
      setPreview(reviewed);
      setOptions({
        include_bag: true,
        include_storehouse: reviewed.storehouse_verified,
        exclude_equipped: true,
        also_remove_favorite: false,
      });
    });
  }

  function confirm() {
    if (!preview || busy || props.disabled || (props.mode === "live" && props.backupBusy)) return;
    const reviewed = preview;
    // A failed or interrupted submission requires a new preview.
    setPreview(null);
    void run(async () => {
      if (props.mode === "save" && "source_sha256" in reviewed) {
        const plan = await saveSession!.prepareEquipmentUnlock(props.saveId, reviewed.source_sha256, options);
        dialog.current?.close();
        props.onPrepared(plan);
      } else if (props.mode === "live" && "process_id" in reviewed) {
        const result = await runtimeObserver!.run(() => window.operations.execute({
          method: "runtime.equipment_unlock_all",
          params: {
            process_id: reviewed.process_id,
            creation_filetime: reviewed.creation_filetime,
            container_sha256: reviewed.container_sha256,
            operation_id: crypto.randomUUID(),
            ...(props.backupPath ? { save_path: props.backupPath } : {}),
            options,
          },
        }));
        if (!result || !("equipment_unlock" in result)) throw new Error("EQUIPMENT_UNLOCK_RESULT_EXPECTED");
        setOutcome(result.equipment_unlock);
      }
    });
  }

  function close() {
    dialog.current?.close();
    if (props.mode === "live") notifyEquipmentUnlockChanges(outcome, props.onSnapshotChanged);
  }

  const targets = preview
    ? (options.include_bag ? preview.bag_unequipped_locked + (options.exclude_equipped ? 0 : preview.equipped_locked) : 0)
      + (options.include_storehouse ? preview.storehouse_locked : 0)
    : 0;

  return <>
    <button type="button" onClick={open} disabled={props.disabled || busy}>{title}</button>
    <dialog
      ref={dialog}
      className="remove-dialog"
      aria-labelledby={titleId}
      onCancel={event => {
        event.preventDefault();
        if (!busy) close();
      }}
    >
      <header>
        <h3 id={titleId}>{title}</h3>
        <button type="button" aria-label="关闭" disabled={busy} onClick={close}>×</button>
      </header>
      <div className="modal-body" aria-busy={busy}>
        {busy && <p role="status">正在处理装备保护状态…</p>}
        {preview && <>
          <table className="character-table">
            <thead><tr><th>范围</th><th>受保护</th><th>喜好项目</th></tr></thead>
            <tbody>
              <tr><th scope="row">背包（未装备）</th><td>{preview.bag_unequipped_locked}</td><td>{preview.bag_unequipped_favorite}</td></tr>
              <tr><th scope="row">当前装备中</th><td>{preview.equipped_locked}</td><td>{preview.equipped_favorite}</td></tr>
              <tr><th scope="row">仓库</th><td>{preview.storehouse_verified ? preview.storehouse_locked : "—"}</td><td>{preview.storehouse_verified ? preview.storehouse_favorite : "—"}</td></tr>
            </tbody>
          </table>
          <div className="character-actions">
            <label className="character-toggle">
              <input type="checkbox" checked={options.include_bag} onChange={event => setOptions({ ...options, include_bag: event.target.checked })} />
              背包
            </label>
            <label className="character-toggle">
              <input type="checkbox" checked={options.include_storehouse} disabled={!preview.storehouse_verified}
                onChange={event => setOptions({ ...options, include_storehouse: event.target.checked })} />
              仓库
            </label>
            <label className="character-toggle">
              <input type="checkbox" checked={options.exclude_equipped} disabled={!options.include_bag}
                onChange={event => setOptions({ ...options, exclude_equipped: event.target.checked })} />
              排除当前装备中的装备
            </label>
            <label className="character-toggle">
              <input type="checkbox" checked={options.also_remove_favorite}
                onChange={event => setOptions({ ...options, also_remove_favorite: event.target.checked })} />
              同时移出喜好项目
            </label>
          </div>
          {!preview.storehouse_verified && <p>仓库布局尚未验证，暂仅支持解锁背包。</p>}
          <p>解锁仅清除保护标记（+0x18 的 0x04 位）。词条、等级和强化武技保持原样。</p>
          {props.mode === "live" && <>
            <SavePicker compact refresh={false} />
            <p>解锁前会备份选中的存档。请选择当前游戏角色的存档。</p>
            <p>到神社存档后，实时修改才会写入存档文件。</p>
          </>}
          <div className="character-actions">
            <button type="button" onClick={close}>取消</button>
            <button type="button" className="primary" disabled={busy || props.disabled || targets === 0 || (props.mode === "live" && props.backupBusy)} onClick={confirm}>
              {props.mode === "save" ? "生成解锁计划" : "确认解锁"}{" · "}{targets}
            </button>
          </div>
        </>}
        {error && <p role="alert">{error}</p>}
        {outcome && <div role={outcome.state === "uncertain" ? "alert" : "status"}>
          <p>已验证解锁 <strong>{outcome.verified_unlocked}</strong></p>
          {outcome.state === "uncertain" ? <>
            <p>仍受保护或未确认 <strong>{outcome.remaining_locked}</strong></p>
            <p>首个失败槽位 {" "}{outcome.first_failed_container === "bag" ? "背包" : "仓库"} {"#"}{outcome.first_failed_slot + 1}</p>
            <p>批次已停止。请先在游戏内核对装备保护状态。</p>
            <p>{equipmentUnlockFailureMessage[outcome.failure_code]}</p>
            <details>
              <summary>技术详情</summary>
              {React.createElement("code", null, outcome.error)}
            </details>
          </> : <p>到神社存档后，实时修改才会写入存档文件。</p>}
        </div>}
      </div>
    </dialog>
  </>;
}
