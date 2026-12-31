import type {
  LoadoutLegality, LoadoutLegalityReason, LoadoutCoreEquipBlocker, LoadoutEquipScope,
  Binding, Coverage, Family, LoadoutDetail, LoadoutEquipBlocker, LoadoutEquipPreview,
  LoadoutExclusion, LoadoutParams, LoadoutPresetBlocker, LoadoutPresetPreview, LoadoutReview,
  LoadoutV1, LocalId,
} from "../../packages/contracts/loadout";
import type { ShareCodeErrorCode } from "../desktop/src/loadout-share-code";
import bonuses from "./set-bonuses.json";
import itemSets from "./item-sets.json";
import schema from "../../packages/contracts/loadout-package-v1.schema.json";

export const legalityLabels: Record<LoadoutLegality, string> = {
  verified_native: "原生验证",
  verified_rules: "规则验证",
  unknown_legality: "合法性待确认",
  illegal_modded: "非法或魔改",
};

export const legalityReasons: Record<LoadoutLegalityReason, string> = {
  scroll_reroll_impossible: "绘卷无法这样重绘",
  scroll_reroll_unexhausted: "重绘组合尚未查完",
  scroll_effect_pool_invalid: "绘卷上不会出现这个词条",
  scroll_conflict_group: "绘卷词条冲突",
  scroll_value_out_of_range: "绘卷词条数值越界",
  scroll_fixed_slot_mismatch: "绘卷固定栏位不符",
  scroll_field_out_of_range: "绘卷字段越界",
  scroll_legality_unverifiable: "无法核实绘卷合法性",
  equipment_hell_ineligible: "不符合地狱装备条件",
  equipment_hell_skill_invalid: "地狱武技无效",
  equipment_enhanced_skill_invalid: "强化武技无效",
  equipment_set_bonus_plus_invalid: "套装强化标记无效",
  equipment_rarity_slot_invalid: "稀有度与栏位不符",
  equipment_field_out_of_range: "装备字段越界",
  equipment_effect_illegal: "装备词条不合法",
  equipment_unverified_route: "装备获取途径未核实",
  markers_repaired: "已修复物品标记",
  local_unpurified_skipped: "已跳过本地未净化物品",
};

export const shareErrors: Record<ShareCodeErrorCode, string> = {
  EQUIPMENT_CODE: "这是装备收藏码。请到“装备与道具 → 添加新装备 → 收藏”导入。",
  MISSING_END_MARKER: "分享码缺少结束标记。",
  MISSING_START_MARKER: "分享码缺少起始标记。",
  MIXED_MARKERS: "分享码标记不匹配，请一次粘贴一个。",
  INVALID_ENCODING: "分享码编码无效。",
  UNSUPPORTED_VERSION: "不支持此分享码版本。",
  CHECKSUM_MISMATCH: "分享码校验失败，请重新复制。",
  DECOMPRESS_FAILED: "无法解压分享码。",
  INVALID_PAYLOAD: "分享码内容无效。",
};

export const coreBlockers: Record<Exclude<LoadoutCoreEquipBlocker, LoadoutEquipBlocker>, string> = {
  unsupported_revision: "不支持此魂核数据版本",
  unsupported_tables: "不支持此魂核数据表",
  malformed_layout: "魂核栏位结构异常",
  duplicate_identity: "魂核重复",
  unpurified_core: "魂核尚未净化",
  invalid_core: "魂核无效",
  insufficient_magic: "咒力不足",
  zero_output: "无法生成阴阳术",
  unknown_passive_state: "被动效果状态未知",
  contested_cap: "阴阳术上限冲突",
  seen_capacity_full: "发现记录已满",
  serial_conflict: "物品序号冲突",
  serial_overflow: "物品序号已用尽",
  stale_review: "检查结果已过期",
};

export const bindings: Record<Binding,string> = {
  same_source_identity: "原物品", equivalent_local_recipe: "等效物品", ambiguous: "有歧义",
  storage_only: "仓库中", missing: "缺少物品", unverified_coverage: "库存未核实", unsupported: "不支持",
};
export const audits: Record<LoadoutReview["rows"][number]["audit"],string> = {
  natural: "自然掉落", unnatural: "非自然掉落", unknown: "未知", modded: "魔改", replayed: "已复现", unverified: "未核实",
};
export const coverageText: Record<Coverage,string> = {
  partial_inventory: "来源存档的部分库存没有读取。", opaque_configuration: "部分设置无法解析。",
  unavailable_shortcuts: "此来源不提供快捷栏数据。", shortcut_counts_unavailable: "此来源不提供快捷栏物品数量。",
  unverified_history: "无法核实物品历史。", reserved_data: "保留数据不参与导入。",
};
export const exclusions: Record<LoadoutExclusion,string> = {
  reserved: "等效物品已分配给其他栏位",
  ineligible: "本地等效物品不可用",
  other_family: "请重新检查配装后再选择",
  unverified_coverage: "库存未完整核实，无法自动补齐",
  capacity_full: "目标存档空位已满，无法添加",
  scroll_modified_from_drop: "绘卷已被重绘或完成，无法按原生掉落复现",
  scroll_preview_failed: "绘卷掉落预览校验失败，无法补齐",
  scroll_install_mismatch: "绘卷补齐结果与原件不一致，已阻止添加",
  equipment_builder_rejected: "包含无法安全构造的词条或字段，已阻止添加",
  equipment_equivalence_mismatch: "重建后的词条结构或槽位标记与原件不一致，无法补齐",
  unsupported_item: "当前版本不支持补齐此物品",
};
export function exclusionReasonText(exclusion: LoadoutExclusion): string {
  switch (exclusion) {
    case "reserved":
      return exclusions.reserved;
    case "ineligible":
      return exclusions.ineligible;
    case "other_family":
      return exclusions.other_family;
    case "unverified_coverage":
      return exclusions.unverified_coverage;
    case "capacity_full":
      return exclusions.capacity_full;
    case "scroll_modified_from_drop":
      return exclusions.scroll_modified_from_drop;
    case "scroll_preview_failed":
      return exclusions.scroll_preview_failed;
    case "scroll_install_mismatch":
      return exclusions.scroll_install_mismatch;
    case "equipment_builder_rejected":
      return exclusions.equipment_builder_rejected;
    case "equipment_equivalence_mismatch":
      return exclusions.equipment_equivalence_mismatch;
    case "unsupported_item":
      return exclusions.unsupported_item;
    default:
      return exclusions.unsupported_item;
  }
}
export const slotLabels = ["近战武器 1","近战武器 2","远程武器","头部","身体","手部","腿部","足部","饰品 1","饰品 2","绘卷"];
export const coreLabel = (i: number) => i < 2 ? "阳" : "阴";
export const exportName = "nioh3-loadout-v1.json";
export function suggestedExportName(selection: LoadoutDetail["selection"]): string {
  if (
    selection.kind === "preset" &&
    Number.isInteger(selection.index) &&
    selection.index >= 0 &&
    selection.index < presetSlotCount
  ) {
    return `nioh3-loadout-preset-${selection.index + 1}.json`;
  }
  return exportName;
}
export function markerRepairedText(status: Binding): string {
  return status === "missing"
    ? "原件的隐藏标记异常，会去掉异常后重建"
    : "原件的隐藏标记异常，已匹配到你持有的正常物品";
}
export const byteLimit = 1 << 20;
export const selectionLimit = 16;
export const presetNameLimit = 32;
export const presetSlotCount = 20;

export const presetBlockers: Record<LoadoutPresetBlocker, string> = {
  coverage_incomplete: "当前存档库存未完整核实，无法写入预设。",
  ambiguous_matches: "存在有歧义的本地匹配，请先在下方为每个栏位选择候选物品。",
  missing_items: "仍有缺失的配装物品，请先补齐缺失物品后再写入预设。",
  ineligible_items: "部分匹配物品当前不可写入预设（例如未揭秘绘卷、未净化装备或魂核咒力不足），请先在游戏内处理。",
  storehouse_capacity: "背包空位不足，在神社切换预设时无法取出所有引用的仓库物品，请先清理背包。",
  no_empty_preset_slot: "神社战斗准备的 20 个栏位已满，请先在游戏内删除一个空出位置。",
  empty_loadout: "此配装不含任何可写入的装备、魂核或绘卷。",
  unsupported_feature: "当前版本或来源不支持此配装操作。",
};

export function presetBlockerText(blocker: LoadoutPresetBlocker): string {
  switch (blocker) {
    case "coverage_incomplete":
      return presetBlockers.coverage_incomplete;
    case "ambiguous_matches":
      return presetBlockers.ambiguous_matches;
    case "missing_items":
      return presetBlockers.missing_items;
    case "ineligible_items":
      return presetBlockers.ineligible_items;
    case "storehouse_capacity":
      return presetBlockers.storehouse_capacity;
    case "no_empty_preset_slot":
      return presetBlockers.no_empty_preset_slot;
    case "empty_loadout":
      return presetBlockers.empty_loadout;
    case "unsupported_feature":
      return presetBlockers.unsupported_feature;
    default:
      return presetBlockers.unsupported_feature;
  }
}

export const equipBlockers: Record<LoadoutEquipBlocker, string> = {
  coverage_incomplete: "当前存档库存未完整核实，无法直接应用装备。",
  ambiguous_matches: "存在有歧义的本地匹配，请先在下方为每个栏位选择候选物品。",
  missing_items: "仍有缺失的配装物品，请先补齐缺失物品后再直接应用装备。",
  ineligible_items: "部分匹配物品当前不可装备（例如未揭秘绘卷或未净化装备），请先在游戏内处理。",
  items_in_storage: "部分配装物品位于仓库中，无法直接应用到当前穿戴。请先在游戏内将物品移至背包，或改用“写入空神社预设”。",
  equip_incompatible: "部分物品与目标栏位或武士/忍者形态不兼容，无法直接应用。",
  no_changes: "当前穿戴的装备与绘卷已与该配装一致，无需再次直接应用。",
  unsupported_feature: "当前版本或来源不支持此配装操作。",
};

export function equipBlockerText(blocker: LoadoutEquipBlocker): string {
  switch (blocker) {
    case "coverage_incomplete":
      return equipBlockers.coverage_incomplete;
    case "ambiguous_matches":
      return equipBlockers.ambiguous_matches;
    case "missing_items":
      return equipBlockers.missing_items;
    case "ineligible_items":
      return equipBlockers.ineligible_items;
    case "items_in_storage":
      return equipBlockers.items_in_storage;
    case "equip_incompatible":
      return equipBlockers.equip_incompatible;
    case "no_changes":
      return equipBlockers.no_changes;
    case "unsupported_feature":
      return equipBlockers.unsupported_feature;
    default:
      return equipBlockers.unsupported_feature;
  }
}

export type PresetNameIssue = "too_long" | "forbidden_char";
export type PresetNameValidation =
  | { ok: true; normalized: string; utf16Length: number }
  | { ok: false; issue: PresetNameIssue; utf16Length: number };

function isAllowedPresetNameCodePoint(cp: number): boolean {
  if (
    cp === 0 ||
    cp <= 0x1f ||
    (cp >= 0x7f && cp <= 0x9f) ||
    cp === 0x061c ||
    cp === 0x200e ||
    cp === 0x200f ||
    cp === 0x2028 ||
    cp === 0x2029 ||
    (cp >= 0x202a && cp <= 0x202e) ||
    (cp >= 0x2066 && cp <= 0x2069) ||
    cp === 0xfeff ||
    (cp >= 0xd800 && cp <= 0xdfff) ||
    cp > 0xffff
  ) {
    return false;
  }
  return true;
}

/** Trim only ASCII space (U+0020) to match Rust `encode_preset_name_utf16`. */
export function trimPresetNameSpaces(raw: string): string {
  return raw.replace(/^ +| +$/g, "");
}

export function presetNameUtf16Length(raw: string): number {
  return trimPresetNameSpaces(raw).length;
}

/** Client-side pre-validation matching Rust `encode_preset_name_utf16` (backend stays authoritative). */
export function validatePresetName(raw: string): PresetNameValidation {
  const trimmed = trimPresetNameSpaces(raw);
  const utf16Length = trimmed.length;
  let units = 0;
  for (let i = 0; i < trimmed.length; ) {
    const cp = trimmed.codePointAt(i)!;
    const step = cp > 0xffff ? 2 : 1;
    if (!isAllowedPresetNameCodePoint(cp)) {
      return { ok: false, issue: "forbidden_char", utf16Length };
    }
    units += step;
    if (units > presetNameLimit) {
      return { ok: false, issue: "too_long", utf16Length };
    }
    i += step;
  }
  return { ok: true, normalized: trimmed, utf16Length };
}

export function presetNameIssueText(issue: PresetNameIssue): string {
  switch (issue) {
    case "too_long":
      return "预设名称不能超过 32 个字符。";
    case "forbidden_char":
      return "预设名称不能包含控制符、双向格式符或扩展表情字符。";
  }
}

export type WriteMode = "items" | "preset" | "equip";
export type PresetDraft = { presetIndex: number | null; presetName: string };

export function defaultWriteMode(
  review: LoadoutReview,
  allowPreset: boolean,
  allowEquip = false,
): WriteMode {
  if (!allowPreset && !allowEquip) return "items";
  if (review.counts.eligible === 0) {
    if (allowPreset && review.write_readiness.preset_ready) return "preset";
    if (allowEquip && review.write_readiness.equip_ready) return "equip";
  }
  // Keep a resolved batch on its item summary when the next action is in game.
  if (review.counts.eligible > 0 || review.counts.missing > 0 ||
      review.rows.some(row => row.status === "unverified_coverage" ||
        (row.status === "unsupported" && row.exclusion === "ineligible"))) return "items";
  if (allowPreset) return "preset";
  if (allowEquip) return "equip";
  return "items";
}

export function initialPresetDraft(review: LoadoutReview, prior?: PresetDraft): PresetDraft {
  const empty = review.write_readiness.empty_preset_slots;
  const presetIndex =
    prior && prior.presetIndex !== null && empty.includes(prior.presetIndex)
      ? prior.presetIndex
      : (empty[0] ?? null);
  return { presetIndex, presetName: prior?.presetName ?? "" };
}

/** Build Module A prepare params enforcing mandatory `lock_referenced_items: true`. */
export function presetPrepareParams(
  reviewRef: string,
  draft: PresetDraft,
): Omit<LoadoutParams["save.prepare_loadout_preset"], "save_id" | "source_sha256"> {
  if (
    draft.presetIndex === null ||
    !Number.isInteger(draft.presetIndex) ||
    draft.presetIndex < 0 ||
    draft.presetIndex >= presetSlotCount
  ) {
    throw Error("LOADOUT_REFERENCE");
  }
  const checked = validatePresetName(draft.presetName);
  if (!checked.ok) throw Error("LOADOUT_PRESET_NAME_INVALID");
  return {
    review_ref: reviewRef,
    preset_index: draft.presetIndex,
    preset_name: checked.normalized,
    lock_referenced_items: true,
  };
}

/** Local refs are scoped to one package. Only occupancy transitions are
 * certain until the worker compares the resolved items in the save. */
export function directEquipCounts(pkg: LoadoutV1, rows: LoadoutReview["rows"], active: Pick<LoadoutDetail, "styles">,
  sealed: ReadonlySet<LocalId> = new Set()) {
  const rowByRef = new Map(rows.map(row => [row.ref, row]));
  const kindByRef = new Map(pkg.records.map(record => [record.ref, record.kind]));
  const distinct = new Set<LocalId>();
  let positions = 0;
  let cleared = 0;
  const equipment = { min: 0, max: 0 };
  const scrolls = { min: 0, max: 0 };
  for (const [i, style] of pkg.styles.entries()) {
    for (const [j, slot] of style.positions.entries()) {
      const before = active.styles[i].positions[j].ref;
      // A scroll that is not revealed yet leaves the worn one in place.
      const kept = slot.ref !== null && sealed.has(slot.ref);
      const after = kept ? before : slot.ref;
      const range = slot.code === 15 ? scrolls : equipment;
      if (before || after) range.max++;
      if (Boolean(before) !== Boolean(after)) range.min++;
      if (before && !after) cleared++;
      if (after) positions += 1;
      if (slot.ref && !kept) distinct.add(slot.ref);
    }
  }
  let held = 0;
  let storage = 0;
  let scroll = 0;
  for (const ref of distinct) {
    const row = rowByRef.get(ref);
    if (!row) continue;
    if (row.status === "storage_only") {
      storage += 1;
    } else if (row.status === "same_source_identity" || row.status === "equivalent_local_recipe") {
      if (kindByRef.get(ref) === "scroll") scroll += 1;
      else held += 1;
    }
  }
  return { positions, held, storage, scroll, cleared, equipment, scrolls };
}

export function equipReviewBlockers(blockers: LoadoutEquipBlocker[], counts: ReturnType<typeof directEquipCounts>) {
  if (counts.positions || counts.cleared || !blockers.includes("missing_items")) return blockers;
  // A core-only package has no direct-equip targets. Do not prompt to add
  // missing gear when the active styles are also empty.
  return [...new Set(blockers.map(code => code === "missing_items" ? "no_changes" as const : code))];
}

export async function copyShareFrame(frame: string, clipboard: Pick<Clipboard, "writeText"> | undefined) {
  try {
    if (clipboard) {
      await clipboard.writeText(frame);
      return { kind: "copied" } as const;
    }
  } catch {
    // Clipboard exceptions can contain the frame. Keep them out of diagnostics.
  }
  return { kind: "manual", frame } as const;
}

export function equipScope(review: LoadoutReview, withCores = false): LoadoutEquipScope {
  return withCores && review.write_readiness.equip_all_ready ? "equipment_scrolls_and_cores" : "equipment_and_scrolls";
}

export function importPermissions(singleItem: boolean, capabilities: readonly string[]) {
  return {
    allowPrepare: capabilities.includes("prepare_items"),
    allowPreparePreset: !singleItem && capabilities.includes("prepare_preset"),
    allowPrepareEquip: !singleItem && capabilities.includes("prepare_equip"),
    allowPrepareEquipWithCores: !singleItem && capabilities.includes("prepare_equip_with_cores"),
  };
}

export function equipPrepareParams(
  reviewRef: string, equip_scope?: LoadoutEquipScope,
): Omit<LoadoutParams["save.prepare_loadout_equip"], "save_id" | "source_sha256"> {
  return equip_scope ? { review_ref: reviewRef, equip_scope } : { review_ref: reviewRef };
}

// Read the closed v1 shape without runtime code generation (WebView CSP).
// This is a rendering guard. Only the worker can authorize a review or write.
type PortableShape = {
  type?: string; const?: unknown; enum?: unknown[];
  properties?: Record<string, PortableShape | undefined>; required?: string[];
  items?: PortableShape; minItems?: number; maxItems?: number;
  minimum?: number; maximum?: number; pattern?: string; maxLength?: number;
  anyOf?: PortableShape[]; oneOf?: PortableShape[];
};

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function matchesPortableShape(value: unknown, shape: PortableShape): boolean {
  if ("const" in shape) return value === shape.const;
  if (shape.enum) return shape.enum.includes(value);
  if (shape.anyOf) return shape.anyOf.some(option => matchesPortableShape(value, option));
  if (shape.oneOf) return shape.oneOf.filter(option => matchesPortableShape(value, option)).length === 1;
  switch (shape.type) {
    case "object": {
      const { properties, required } = shape;
      return isObject(value) && !!properties && !!required &&
        required.every(key => Object.hasOwn(value, key)) &&
        Object.keys(value).every(key => {
          const field = properties[key];
          return Object.hasOwn(properties, key) && !!field && matchesPortableShape(value[key], field);
        });
    }
    case "array": {
      const { items, minItems, maxItems } = shape;
      return Array.isArray(value) && !!items && minItems !== undefined && maxItems !== undefined &&
        value.length >= minItems && value.length <= maxItems && value.every(item => matchesPortableShape(item, items));
    }
    case "integer":
      return typeof value === "number" && Number.isSafeInteger(value) &&
        shape.minimum !== undefined && value >= shape.minimum && shape.maximum !== undefined && value <= shape.maximum;
    case "string":
      return typeof value === "string" && shape.maxLength !== undefined && value.length <= shape.maxLength &&
        !!shape.pattern && new RegExp(shape.pattern).test(value);
    case "boolean": return typeof value === "boolean";
    case "null": return value === null;
    case undefined:
    default: return false;
  }
}

export function parseLoadoutPackage(text: string): LoadoutV1 {
  if (new TextEncoder().encode(text).length > byteLimit) throw Error("LOADOUT_PACKAGE");
  let value: unknown;
  try { value = JSON.parse(text); } catch { throw Error("LOADOUT_PACKAGE"); }
  if (!matchesPortableShape(value, schema)) throw Error("LOADOUT_PACKAGE");
  const pkg = value as LoadoutV1;
  const records = new Map(pkg.records.map(r => [r.ref, r.kind]));
  const styles = schema.properties.styles.items.properties;
  const codes = styles.positions.items.properties.code.enum;
  // The schema's conditional fields and the ordered tuples used by the view.
  if (records.size !== pkg.records.length ||
      pkg.records.some(r => (r.kind === "scroll") !== ("revision" in r.fields)) ||
      pkg.styles.some((style, i) => style.style !== styles.style.enum[i] ||
        style.positions.some((p, j) => p.code !== codes[j] ||
          (p.ref !== null && records.get(p.ref) !== (p.code === 15 ? "scroll" : "equipment")))) ||
      pkg.cores.some((c, i) => c.slot !== i || c.polarity !== (i < 2 ? "yang" : "yin") ||
        (c.ref !== null && records.get(c.ref) !== "soul_core"))) {
    throw Error("LOADOUT_PACKAGE");
  }
  return pkg;
}

export type CachedDraft = { id: string; name: string; updatedAt: number } & (
  | { rawJson: null; pkg: null }
  | { rawJson: string; pkg: LoadoutV1 }
);

/** Rebuild the displayed package from the exact text sent for review. Never
 * trust the cached parse, unwrap envelopes or reserialize duplicate keys. */
export function readCachedDrafts(value: unknown): CachedDraft[] {
  if (!Array.isArray(value)) return [];
  const drafts: CachedDraft[] = [];
  const ids = new Set<string>();
  for (const entry of value) {
    if (!isObject(entry)) continue;
    const { id, name, updatedAt, rawJson } = entry;
    if (typeof id !== "string" || !id || ids.has(id) || typeof name !== "string" ||
        typeof updatedAt !== "number" || !Number.isFinite(updatedAt)) continue;
    if (rawJson === null && entry.pkg === null) {
      drafts.push({ id, name, updatedAt, rawJson, pkg: null });
    } else if (typeof rawJson === "string") {
      try {
        drafts.push({ id, name, updatedAt, rawJson, pkg: parseLoadoutPackage(rawJson) });
      } catch { continue; }
    } else continue;
    ids.add(id);
  }
  return drafts;
}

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
  text: string, choices: Choices, scope: Family | "all" = "all"): LoadoutParams["save.loadout_review"] {
  if (mode !== "save" || !target) throw Error("LOADOUT_UNSUPPORTED");
  if (new TextEncoder().encode(text).length > byteLimit) throw Error("LOADOUT_PACKAGE");
  return { save_id: target.save_id, source_sha256: target.source_sha256, package: text, scope, choices };
}

export type SelectionState = { refs: LocalId[] };
export type PreparedTarget =
  | { kind: "items"; family: Family; refs: LocalId[] }
  | { kind: "preset"; preview: LoadoutPresetPreview }
  | { kind: "equip"; preview: LoadoutEquipPreview };

type Reviewed = {
  result: LoadoutReview;
  expires: number;
  mode: WriteMode;
  allowPreset: boolean;
  allowEquip: boolean;
  withCores: boolean;
  preset: PresetDraft;
  reviewConsumed?: boolean;
} & SelectionState;

export type State = { generation: number } & (
  | { phase: "checking"; prior?: PickedItem[]; priorMode?: WriteMode; includeCores?: boolean; priorPreset?: PresetDraft; allowPreset?: boolean; allowEquip?: boolean }
  | ({ phase: "reviewed" } & Reviewed)
  | ({ phase: "preparing"; targetKind: WriteMode } & Reviewed)
  | ({ phase: "prepared"; planId: string; acknowledged: boolean; prepared: PreparedTarget } & Reviewed)
  | { phase: "committing" | "uncertain" | "recovering"; commitKind?: WriteMode; remaining?: PickedItem[]; allowPreset?: boolean; allowEquip?: boolean; priorPreset?: PresetDraft }
  | { phase: "failed"; message: string }
  | { phase: "done"; message: string; commitKind?: WriteMode; remaining?: PickedItem[]; canChainPreset?: boolean; canChainEquip?: boolean; allowPreset?: boolean; allowEquip?: boolean; priorPreset?: PresetDraft }
);
export type Event =
  | { type: "check"; generation: number; includeCores?: boolean }
  | { type: "chain"; generation: number; allowPreset: boolean; allowEquip?: boolean }
  | { type: "review"; generation: number; result: LoadoutReview; now: number; coreCap?: boolean; allowPreset?: boolean; allowEquip?: boolean }
  | { type: "mode"; mode: WriteMode }
  | { type: "select"; refs: LocalId[] }
  | { type: "preset"; presetIndex?: number | null; presetName?: string }
  | { type: "prepare"; now: number; kind?: WriteMode }
  | { type: "prepared"; planId: string; expires: number; prepared?: PreparedTarget }
  | { type: "acknowledge"; value: boolean }
  | { type: "commit"; now: number }
  | { type: "uncertain" | "recover" }
  | { type: "failed"; generation: number; message: string }
  | { type: "done"; generation: number; message: string; canChainPreset?: boolean; canChainEquip?: boolean };

export function eligible(review: LoadoutReview, family?: Family) {
  return [...new Set(review.rows.filter(row => row.status === "missing" && row.eligible !== null &&
    (!family || row.eligible === family) && !review.unsupported.includes(row.ref)).map(row => row.ref))];
}
// A click opts in to every displayed item. Never use this to initialize the
// checked boxes.
export function allItems(review: LoadoutReview) {
  const refs = eligible(review);
  const count = (test: (row: LoadoutReview["rows"][number]) => boolean) =>
    new Set(review.rows.filter(row => refs.includes(row.ref) && test(row)).map(row => row.ref)).size;
  return {
    refs,
    manual: count(row => row.audit === "modded"),
    illegal: count(row => row.legality === "illegal_modded"),
  };
}

/** One save write holds at most 16 items of one family. Gear goes first. */
export function nextBatch(review: LoadoutReview, refs: LocalId[]) {
  const of = (family: Family) => {
    const available = eligible(review, family);
    return refs.filter(ref => available.includes(ref));
  };
  const equipment = of("equipment");
  const scrolls = of("scroll");
  const family: Family = equipment.length ? "equipment" : "scroll";
  return {
    family,
    refs: (equipment.length ? equipment : scrolls).slice(0, selectionLimit),
    writes: Math.ceil(equipment.length / selectionLimit) + Math.ceil(scrolls.length / selectionLimit),
  };
}

/** A pick, with the evidence the player saw when choosing it. */
export type PickedItem = Pick<LoadoutReview["rows"][number], "ref" | "audit" | "legality">;
function pickedItems(review: LoadoutReview, refs: LocalId[]): PickedItem[] {
  return refs.flatMap(ref => {
    const row = review.rows.find(r => r.ref === ref);
    return row ? [{ ref, audit: row.audit, legality: row.legality }] : [];
  });
}
/** A later review may only carry picks whose evidence did not change. */
function carriedRefs(review: LoadoutReview, picks: PickedItem[]) {
  const available = eligible(review);
  return picks.filter(pick => available.includes(pick.ref) && review.rows.some(row =>
    row.ref === pick.ref && row.audit === pick.audit && row.legality === pick.legality)).map(pick => pick.ref);
}

export function inventoryNotes(review: LoadoutReview, records: readonly { ref: LocalId; kind: string }[]) {
  const scrolls = new Set(records.filter(record => record.kind === "scroll").map(record => record.ref));
  const pending = new Set<LocalId>();
  const unread = new Set<LocalId>();
  for (const row of review.rows) {
    // The worker reserves an exact, unrevealed ScrollMain match with this
    // pair. "reserved", a different blocker, must not be reclassified.
    if (row.status === "unsupported" && row.exclusion === "ineligible" && scrolls.has(row.ref)) {
      pending.add(row.ref);
    } else if (row.status === "unverified_coverage") {
      unread.add(row.ref);
    }
  }
  return { pending, unread };
}

export function reviewTotals(review: LoadoutReview, selection: SelectionState) {
  const rows = new Map(review.rows.map(row=>[row.ref,row]));
  const count = (status:Binding) => [...rows.values()].filter(row=>row.status===status).length;
  const available = eligible(review);
  const selected = new Set(selection.refs.filter(ref=>available.includes(ref))).size;
  return {matched:count("equivalent_local_recipe") + count("same_source_identity"),storage:count("storage_only"),ambiguous:count("ambiguous"),
    eligible:available.length,selected,unchanged:rows.size-selected,
    excluded:new Set(review.unsupported.filter(ref=>rows.get(ref)?.exclusion!=="other_family")).size};
}
export function canPrepare(state: State, now: number) {
  return state.phase === "reviewed" && !state.result.blocked && state.expires > now &&
    !state.result.rows.some(row => row.status === "ambiguous") && state.refs.length > 0;
}
export function canPreparePreset(state: State, now: number) {
  if (state.phase !== "reviewed" || !state.allowPreset || state.expires <= now) return false;
  const readiness = state.result.write_readiness;
  if (!readiness.preset_ready) return false;
  if (state.preset.presetIndex === null || !readiness.empty_preset_slots.includes(state.preset.presetIndex)) {
    return false;
  }
  return validatePresetName(state.preset.presetName).ok;
}
export function canPrepareEquip(state: State, now: number) {
  if (state.phase !== "reviewed" || !state.allowEquip || state.expires <= now) return false;
  return state.withCores ? state.result.write_readiness.equip_all_ready : state.result.write_readiness.equip_ready;
}
function reviewedSlice(state: Reviewed): Reviewed {
  return {
    result: state.result,
    expires: state.expires,
    mode: state.mode,
    allowPreset: state.allowPreset,
    allowEquip: state.allowEquip,
    withCores: state.withCores,
    preset: state.preset,
    refs: state.refs,
    ...(state.reviewConsumed ? { reviewConsumed: true } : {}),
  };
}
/** Picks that this items write leaves for the next one. */
function remainingAfter(state: Extract<State, { phase: "prepared" }>): { remaining?: PickedItem[] } {
  if (state.prepared.kind !== "items") return {};
  const written = state.prepared.refs;
  const left = state.refs.filter(ref => !written.includes(ref));
  return left.length ? { remaining: pickedItems(state.result, left) } : {};
}
export function reduceLoadout(state: State, event: Event): State {
  const {generation} = state;
  if (event.type === "check") {
    if (event.generation <= generation || (state.phase !== "reviewed" && !(state.phase === "prepared" && state.mode === "equip" && event.includeCores !== undefined))) return state;
    const prior = pickedItems(state.result, state.refs);
    return state.allowPreset || state.allowEquip
      ? {
          phase: "checking",
          generation: event.generation,
          prior,
          priorMode: state.mode,
          includeCores: event.includeCores ?? state.withCores,
          priorPreset: state.preset,
          allowPreset: state.allowPreset,
          allowEquip: state.allowEquip,
        }
      : { phase: "checking", generation: event.generation, prior };
  }
  if (event.type === "chain") {
    return event.generation > generation && state.phase === "done" && (state.canChainPreset || state.canChainEquip)
      ? {
          phase: "checking",
          generation: event.generation,
          allowPreset: event.allowPreset,
          allowEquip: event.allowEquip ?? state.allowEquip ?? false,
          ...(state.remaining?.length ? { prior: state.remaining, priorMode: "items" as const } : {}),
          ...(state.priorPreset ? { priorPreset: state.priorPreset } : {}),
        }
      : state;
  }
  if ("generation" in event && event.generation !== generation) return state;
  switch (event.type) {
    case "review": {
      if (state.phase !== "checking") return state;
      const allowPreset = event.allowPreset ?? state.allowPreset ?? false;
      const allowEquip = event.allowEquip ?? state.allowEquip ?? false;
      const refs = state.prior ? carriedRefs(event.result, state.prior)
        : eligible(event.result).filter(ref=>!event.result.rows.some(r=>r.ref===ref && r.audit==="modded"));
      const mode: WriteMode = state.priorMode
        ? ((state.priorMode === "preset" && !allowPreset) || (state.priorMode === "equip" && !allowEquip)
          ? defaultWriteMode(event.result, allowPreset, allowEquip)
          : state.priorMode)
        : defaultWriteMode(event.result, allowPreset, allowEquip);
      const preset = initialPresetDraft(event.result, state.priorPreset);
      return {
        phase: "reviewed",
        generation,
        result: event.result,
        refs,
        mode,
        allowPreset,
        allowEquip,
        withCores: Boolean(allowEquip && state.includeCores && event.coreCap && event.result.write_readiness.equip_all_ready),
        preset,
        expires: event.now + event.result.expires_in_seconds * 1000,
      };
    }
    case "mode": {
      if (state.phase !== "reviewed" && state.phase !== "prepared") return state;
      if (event.mode === "preset" && !state.allowPreset) return state;
      if (event.mode === "equip" && !state.allowEquip) return state;
      if (event.mode === state.mode) return state;
      if (state.phase === "prepared") {
        return { ...reviewedSlice(state), phase: "reviewed", generation, mode: event.mode, reviewConsumed: true };
      }
      return { ...state, mode: event.mode };
    }
    case "preset": {
      if (state.phase !== "reviewed" && state.phase !== "prepared") return state;
      const empty = state.result.write_readiness.empty_preset_slots;
      const nextIndex = event.presetIndex === undefined ? state.preset.presetIndex : event.presetIndex;
      if (nextIndex !== null && !empty.includes(nextIndex)) return state;
      const nextName = event.presetName === undefined ? state.preset.presetName : event.presetName;
      if (nextIndex === state.preset.presetIndex && nextName === state.preset.presetName) return state;
      const preset: PresetDraft = { presetIndex: nextIndex, presetName: nextName };
      if (state.phase === "prepared") {
        return { ...reviewedSlice(state), phase: "reviewed", generation, preset, reviewConsumed: true };
      }
      return { ...state, preset };
    }
    case "select":
      if (state.phase !== "reviewed" || new Set(event.refs).size !== event.refs.length ||
          event.refs.some(ref => !eligible(state.result).includes(ref))) return state;
      return {...state, refs:event.refs};
    case "prepare": {
      if (state.phase !== "reviewed") return state;
      const targetKind: WriteMode = event.kind ?? state.mode;
      const ready = targetKind === "preset"
        ? canPreparePreset(state, event.now)
        : targetKind === "equip"
          ? canPrepareEquip(state, event.now)
          : canPrepare(state, event.now);
      return ready ? { ...state, phase: "preparing", targetKind } : state;
    }
    case "prepared": {
      if (state.phase !== "preparing") return state;
      const prepared: PreparedTarget | null = state.targetKind === "preset"
        ? (event.prepared?.kind === "preset" ? event.prepared : null)
        : state.targetKind === "equip"
          ? (event.prepared?.kind === "equip" ? event.prepared : null)
          : (event.prepared?.kind === "items" ? event.prepared : null);
      if (!prepared) return state;
      return {
        ...reviewedSlice(state),
        phase: "prepared",
        generation,
        planId: event.planId,
        acknowledged: false,
        prepared,
        expires: event.expires,
      };
    }
    case "acknowledge":
      return state.phase === "prepared" ? {...state, acknowledged:event.value} : state;
    case "commit":
      return state.phase === "prepared" && state.acknowledged && state.expires > event.now
        ? {
            phase: "committing",
            generation,
            commitKind: state.prepared.kind,
            ...remainingAfter(state),
            allowPreset: state.allowPreset,
            allowEquip: state.allowEquip,
            priorPreset: state.preset,
          }
        : state;
    case "recover":
      return state.phase === "uncertain"
        ? {
            phase: "recovering",
            generation,
            commitKind: state.commitKind,
            ...(state.remaining ? { remaining: state.remaining } : {}),
            allowPreset: state.allowPreset,
            allowEquip: state.allowEquip,
            priorPreset: state.priorPreset,
          }
        : state;
    case "uncertain":
      return state.phase === "committing" || state.phase === "recovering"
        ? {
            phase: "uncertain",
            generation,
            commitKind: state.commitKind,
            ...(state.remaining ? { remaining: state.remaining } : {}),
            allowPreset: state.allowPreset,
            allowEquip: state.allowEquip,
            priorPreset: state.priorPreset,
          }
        : state;
    case "done":
      return state.phase === "committing" || state.phase === "recovering"
        ? {
            phase: "done",
            generation,
            message: event.message,
            commitKind: state.commitKind,
            ...(state.remaining ? { remaining: state.remaining } : {}),
            canChainPreset: Boolean(event.canChainPreset && state.commitKind === "items" && state.allowPreset),
            canChainEquip: Boolean(event.canChainEquip && state.commitKind === "items" && state.allowEquip),
            allowPreset: state.allowPreset,
            allowEquip: state.allowEquip,
            priorPreset: state.priorPreset,
          }
        : state;
    case "failed":
      return ["uncertain","done","failed"].includes(state.phase) ? state : {phase:"failed",generation,message:event.message};
  }
}

type BonusSet = (typeof bonuses.sets)[keyof typeof bonuses.sets];
type Reward = (typeof bonuses.reward_groups)[keyof typeof bonuses.reward_groups];
export const bonusSets: Record<number, BonusSet> = bonuses.sets;
export const rewardGroups: Record<number, Reward> = bonuses.reward_groups;
const fixedItems: Record<number, number> = itemSets.items;
const aliases = new Map<number, number>();
for (const [id, group] of Object.entries(rewardGroups)) {
  for (const effect of group.effect_ids as number[]) aliases.set(effect, -Number(id));
}

// Negative keys keep groups distinct from raw effect IDs and migrate legacy pins.
export function effectKey(id: number) { return aliases.get(id) ?? id; }
export function combineRaw(key: number, previous: number, value: number) {
  return rewardGroups[-key]?.max_mode_bit ? Math.max(previous, value) : previous + value;
}

type Gear = {
  kind: LoadoutV1["records"][number]["kind"];
  item_id: number;
  fields: { level: number; set_bonus_plus?: boolean };
  effects: readonly ({ effect_id: number } | null)[];
};
export function setMarker(record: Gear) {
  if (record.kind !== "equipment" && record.kind !== "scroll") return;
  for (const effect of record.effects) {
    if (!effect || !bonusSets[effect.effect_id]) continue;
    const id = effect.effect_id;
    if (bonusSets[id].kind === "grace") return id;
    return record.kind === "equipment" && fixedItems[record.item_id] === id ? id : undefined;
  }
}

export function reducesRequirement(id: number, name = "") {
  return id === 39430 || id === 21460 || /组合效果的所需装备数|所需装备数|Set Bonus Requirements|揃え効果の必要装備品数/i.test(name);
}

type Member = { item: number; level: number; plus: boolean };
export function collectSets(records: Gear[], effects: Map<number, string>) {
  const banks = new Map<number, Member[]>();
  const reduction = Number(records.some(record => record.effects.some(e =>
    e && reducesRequirement(e.effect_id, effects.get(e.effect_id)))));
  for (const record of records) {
    const id = setMarker(record);
    const level = Math.min(record.fields.level, 200);
    if (!id || level <= 0) continue;
    const members = banks.get(id) ?? [];
    const grace = bonusSets[id].kind === "grace";
    const plus = !grace && record.fields.set_bonus_plus === true;
    const duplicate = !grace && members.find(m => m.item === record.item_id);
    if (duplicate) {
      if (level <= duplicate.level) continue;
      duplicate.level = level;
      duplicate.plus ||= plus;
    } else {
      if (members.length === 7) members.pop();
      members.push({ item: record.item_id, level, plus });
    }
    members.sort((a, b) => b.level - a.level);
    banks.set(id, members);
  }
  return [...banks].map(([id, members]) => {
    const total = members.length;
    const plusCount = members.filter(m => m.plus).length;
    const rewards = bonusSets[id].tiers.flatMap(tier => {
      if (total + reduction <= 1 || (tier.plus_only ? plusCount : total) + reduction < tier.pieces) return [];
      const n = Math.max(1, tier.pieces - reduction);
      const mean = Math.floor(members.slice(0, n).reduce((sum, m) => sum + m.level, 0) / n);
      const value = tier.base_value + Math.trunc(bonuses.level_table[Math.min(mean, 500)][tier.level_column] * tier.scale_per_1000 / 1000);
      return [{ ...tier, value }];
    });
    return { id, total, plusCount, displayCount: total + reduction, rewards };
  });
}
