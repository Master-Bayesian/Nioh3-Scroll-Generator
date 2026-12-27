import React, { createContext, useContext, useEffect, useRef, useState } from "react";
import type {
  CharacterEquipment,
  SaveInventory,
} from "../../packages/contracts/protected-responses";
import { saveObserver } from "./save-workspace";

const Visibility = createContext(true);
export function ForecastVisibilityProvider({
  visible,
  children,
}: {
  visible: boolean;
  children: React.ReactNode;
}) {
  return React.createElement(Visibility.Provider, { value: visible }, children);
}
export function useForecastVisible(): boolean {
  return useContext(Visibility);
}

export function useForecastPicker() {
  const visible = useForecastVisible();
  const [pickerOpen, openPicker] = useState(false);
  const picker = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!visible) openPicker(false);
    if (!pickerOpen) return;
    const closeOutside = (event: PointerEvent) => {
      if (!picker.current?.contains(event.target as Node)) openPicker(false);
    };
    document.addEventListener("pointerdown", closeOutside);
    return () => document.removeEventListener("pointerdown", closeOutside);
  }, [visible, pickerOpen]);
  return { pickerOpen, openPicker, picker };
}

const snapshots = new WeakMap<SaveInventory, Promise<CharacterEquipment[]>>();
export function readForecastEquipment(
  inv: SaveInventory,
): Promise<CharacterEquipment[]> {
  const cached = snapshots.get(inv);
  if (cached) return cached;
  const read: Promise<CharacterEquipment[]> = (async () => {
    // Pass the job receipt through. OperationController polls it to completion.
    const result = await saveObserver!.run(() =>
      window.operations.execute({
        method: "save.character",
        params: { save_id: inv.save_id },
      }),
    );
    if (
      !result ||
      !("equipment_slots" in result) ||
      !("save_id" in result) ||
      result.save_id !== inv.save_id ||
      result.source_sha256 !== inv.source_sha256
    )
      throw Error("SAVE_VIEW_STALE");
    return result.equipment;
  })();
  snapshots.set(inv, read);
  void read.catch(() => {
    if (snapshots.get(inv) === read) snapshots.delete(inv);
  });
  return read;
}
