/** Why the equipment optimizer can or cannot open from the Loadouts page. */
export type OptimizerGate =
  | "live" | "review_write" | "choose_save" | "reading" | "read_failed" | "old_game" | "ready";

export const OPTIMIZER_BUILD = "3.1.1.0";

export function optimizerGate(state: {
  live: boolean; blocked: boolean; selected: boolean; saveBusy: boolean;
  synced: boolean; reading: boolean; failed: boolean; build: string | null;
}): OptimizerGate {
  if (state.live) return "live";
  if (state.blocked) return "review_write";
  if (!state.selected) return state.saveBusy ? "reading" : "choose_save";
  if (!state.synced || state.reading) return "reading";
  if (state.build === null) return state.failed ? "read_failed" : "reading";
  return state.build === OPTIMIZER_BUILD ? "ready" : "old_game";
}

/** The reason next to the button, with the next step. */
export const optimizerHints: Record<OptimizerGate, string> = {
  live: "装备优化器要用存档里的装备来算，请先改用存档文件并选好存档。",
  review_write: "上次写入还没核对完。请先按页面上方的提示核对，再打开装备优化器。",
  choose_save: "请先在上方“目标存档”里选好角色存档，再打开装备优化器。",
  reading: "正在读取存档里的装备，读完就能打开。",
  read_failed: "没有读出存档里的装备。请点上方的“重新读取”再试。",
  old_game: "装备优化器只支持游戏版本 3.1.1.0。请先在 Steam 里更新游戏，再重启本工具。",
  ready: "从你已有的装备里挑出伤害最高的搭配，不会改存档。",
};
