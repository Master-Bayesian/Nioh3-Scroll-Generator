import type {
  Binding, Coverage, Family, LoadoutDetail, LoadoutParams, LoadoutReview, LocalId,
} from "../../packages/contracts/loadout";
import schema from "../../packages/contracts/loadout-package-v1.schema.json";

export const bindings: Record<Binding,string> = {
  same_source_identity: "原物品", equivalent_local_recipe: "等效物品", ambiguous: "有歧义",
  storage_only: "仓库中", missing: "缺少物品", unverified_coverage: "库存未核实", unsupported: "不支持",
};
export const audits: Record<LoadoutReview["rows"][number]["audit"],string> = {
  natural: "自然掉落", unnatural: "非自然掉落", unknown: "未知", modded: "魔改", replayed: "已复现", unverified: "未核实",
};
export const coverageText: Record<Coverage,string> = {
  partial_inventory: "库存不完整，无法判断是否缺少物品。", opaque_configuration: "部分设置无法解析。",
  unavailable_shortcuts: "此来源不提供快捷栏数据。", unverified_history: "无法核实物品历史。",
  reserved_data: "保留数据不参与导入。",
};
export const slotLabels = ["近战武器 1","近战武器 2","远程武器","头部","身体","手部","腿部","足部","饰品 1","饰品 2","绘卷"];
export const coreLabel = (i: number) => i < 2 ? "阳" : "阴";
export const exportName = "nioh3-loadout-v1.json";
export const byteLimit = 1 << 20;
export const selectionLimit = 16;

// Derive the serialized key allowlist from the closed portable schema, never the detail envelope.
function keys(node: unknown): string[] {
  if (!node || typeof node !== "object") return [];
  const props = "properties" in node ? Object.keys(node.properties as object) : [];
  return [...props, ...Object.values(node).flatMap(keys)];
}
const portableKeys = [...new Set(keys(schema))];
export function portableText(detail: LoadoutDetail) {
  if (detail.package.schema !== schema.properties.schema.const) throw Error("LOADOUT_PACKAGE");
  const text = JSON.stringify(detail.package, portableKeys);
  if (new TextEncoder().encode(text).length > byteLimit) throw Error("LOADOUT_PACKAGE");
  return text;
}

type Choices = LoadoutParams["save.loadout_review"]["choices"];
export function reviewParams(mode: "live" | "save", target: {save_id:string; source_sha256:string} | null,
  text: string, choices: Choices): LoadoutParams["save.loadout_review"] {
  if (mode !== "save" || !target) throw Error("LOADOUT_UNSUPPORTED");
  if (new TextEncoder().encode(text).length > byteLimit) throw Error("LOADOUT_PACKAGE");
  return { save_id: target.save_id, source_sha256: target.source_sha256, package: text, scope: "all", choices };
}

export type SelectionState = {family: Family; refs: LocalId[]};
type Reviewed = { result: LoadoutReview; expires: number } & SelectionState;
export type State = { generation: number } & (
  | { phase: "checking" }
  | ({ phase: "reviewed" } & Reviewed)
  | ({ phase: "preparing" } & Reviewed)
  | ({ phase: "prepared"; planId: string; acknowledged: boolean } & Reviewed)
  | { phase: "committing" | "uncertain" | "recovering" }
  | { phase: "failed" | "done"; message: string }
);
export type Event =
  | { type: "check"; generation: number }
  | { type: "review"; generation: number; result: LoadoutReview; now: number }
  | { type: "select"; family: Family; refs: LocalId[] }
  | { type: "prepare" | "commit"; now: number }
  | { type: "prepared"; planId: string; expires: number }
  | { type: "acknowledge"; value: boolean }
  | { type: "uncertain" | "recover" }
  | { type: "failed" | "done"; generation: number; message: string };

export function eligible(review: LoadoutReview, family: Family) {
  return review.rows.filter(row => row.status === "missing" && row.eligible === family
    && !review.unsupported.includes(row.ref)).map(row => row.ref);
}
export function canPrepare(state: State, now: number) {
  return state.phase === "reviewed" && !state.result.blocked && state.expires > now &&
    !state.result.rows.some(row => row.status === "ambiguous") && state.refs.length > 0;
}
export function reduceLoadout(state: State, event: Event): State {
  const {generation} = state;
  if (event.type === "check") return event.generation > generation && state.phase === "reviewed"
    ? {phase:"checking", generation:event.generation} : state;
  if ("generation" in event && event.generation !== generation) return state;
  switch (event.type) {
    case "review": {
      if (state.phase !== "checking") return state;
      const family = event.result.eligible_families[0] ?? "equipment";
      return { phase:"reviewed", generation, family, result:event.result,
        refs:eligible(event.result,family).slice(0,selectionLimit), expires:event.now + event.result.expires_in_seconds * 1000 };
    }
    case "select":
      if (state.phase !== "reviewed" || event.refs.length > selectionLimit ||
          new Set(event.refs).size !== event.refs.length ||
          event.refs.some(ref => !eligible(state.result,event.family).includes(ref))) return state;
      return {...state, family:event.family, refs:event.refs};
    case "prepare":
      return state.phase === "reviewed" && canPrepare(state,event.now) ? {...state,phase:"preparing"} : state;
    case "prepared":
      return state.phase === "preparing" ? {...state, phase:"prepared", planId:event.planId,
        acknowledged:false, expires:event.expires} : state;
    case "acknowledge":
      return state.phase === "prepared" ? {...state, acknowledged:event.value} : state;
    case "commit":
      return state.phase === "prepared" && state.acknowledged && state.expires > event.now
        ? {phase:"committing",generation} : state;
    case "recover":
      return state.phase === "uncertain" ? {phase:"recovering",generation} : state;
    case "uncertain":
      return state.phase === "committing" || state.phase === "recovering" ? {phase:"uncertain",generation} : state;
    case "done":
      return state.phase === "committing" || state.phase === "recovering" ? {phase:"done",generation,message:event.message} : state;
    case "failed":
      return ["uncertain","done","failed"].includes(state.phase) ? state : {phase:"failed",generation,message:event.message};
  }
}
