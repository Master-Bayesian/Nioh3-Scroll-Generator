import type { LiveCharacter, LiveCharacterEdit } from "../../packages/contracts/protected-responses";

type Money = "amrita" | "gold";
type Bag = "held" | "storage";
type Amounts = Record<Money, string>;
type Quantities = Record<Bag, string>;
type Outcome = LiveCharacterEdit["character_edit"];

export type LiveEditTarget = {
  currencies: Partial<Amounts>;
  equipment: { slot: number; draft: object | null; remove: boolean } | null;
  itemId: number | null;
  items: Partial<Quantities>;
};

export type LiveEditReceipt = {
  state: Outcome["state"];
  detail: string;
  target: LiveEditTarget;
  revision: number;
  readback: "reading" | "failed" | "current" | "stale";
};

export function liveEditReceipt(
  outcome: Outcome | null, processId: number, revision: number, target: LiveEditTarget, lost = "",
): LiveEditReceipt {
  const matched = outcome?.process_id === processId && (
    outcome.state === "verified" || outcome.state === "rejected" || outcome.state === "uncertain");
  return {
    state: matched ? outcome.state : "uncertain",
    detail: matched ? outcome.error ?? "" : lost,
    revision, target, readback: "reading",
  };
}

/** A submitted field reverts to the observed value on refusal too. A later edit
 * or an unrelated, unsent value belongs to the player, not to this receipt. */
export function rebaseCurrencies(
  before: LiveCharacter["currencies"], next: LiveCharacter["currencies"],
  draft: Amounts, submitted: Partial<Amounts>,
): Amounts {
  function value(key: Money) {
    const preserve = draft[key] !== (submitted[key] ?? String(before[key] ?? ""));
    return preserve ? draft[key] : String(next[key] ?? "");
  }
  return { amrita: value("amrita"), gold: value("gold") };
}

interface DraftView {
  currencyDraft: Amounts;
  selected: number | null;
  equipmentDirty: boolean;
  draft: object | null;
  selectedItem: number | null;
  itemDraft: Quantities;
}

export type LiveRebase = { kind: "stale" } | {
  kind: "current"; currencies: Amounts; keepEquipment: boolean; quantities: Partial<Quantities>;
};

/** Never attach an old draft to a different slot occupant, stack or process. */
export function planLiveRebase(
  before: LiveCharacter, next: LiveCharacter, target: LiveEditTarget, view: DraftView,
): LiveRebase {
  if (before.process_id !== next.process_id || before.game_version !== next.game_version) return { kind: "stale" };
  const keepEquipment = view.equipmentDirty &&
    (target.equipment?.slot !== view.selected || target.equipment.draft !== view.draft);
  if (keepEquipment) {
    const old = before.equipment.find(row => row.slot_index === view.selected);
    const item = next.equipment.find(row => row.slot_index === view.selected);
    if (!old?.record_sha256 || old.item_id !== item?.item_id || old.record_sha256 !== item.record_sha256)
      return { kind: "stale" };
  }
  const quantities: Partial<Quantities> = {};
  if (view.selectedItem !== null) {
    for (const container of ["held", "storage"] as const) {
      const stack = (source: LiveCharacter) =>
        source.items?.find(row => row.item_id === view.selectedItem && row.container === container);
      const old = stack(before);
      if (view.itemDraft[container] === ((target.itemId === view.selectedItem ? target.items[container] : undefined) ?? String(old?.quantity ?? ""))) continue;
      const item = stack(next);
      if (!old?.record_sha256 || old.slot_index !== item?.slot_index || old.record_sha256 !== item.record_sha256)
        return { kind: "stale" };
      quantities[container] = view.itemDraft[container];
    }
  }
  return {
    kind: "current", keepEquipment, quantities,
    currencies: rebaseCurrencies(before.currencies, next.currencies, view.currencyDraft, target.currencies),
  };
}
