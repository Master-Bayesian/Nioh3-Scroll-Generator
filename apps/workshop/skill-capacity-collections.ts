import catalog from "../../crates/nioh3-protected/data/collections_catalog_v311.json";
import type {SaveCollections} from "../desktop/src/skill-capacity-api";
import type {UiLocale} from "./presentation";

type Names = {zh: string; en: string; ja: string};
/** Where PC 3.1.1.0 data places one collectible. No entry means the source is unconfirmed. */
export type CollectionSource =
  | {kind: "mission"; mission: Names}
  | {kind: "area"; era: string; region: string}
  | {kind: "clear"; mission: Names}
  | {kind: "drop"; enemy: Names}
  | {kind: "enemy"};
export type CollectionState = "done" | "unread" | "missing";
export type CollectionKind = "wraith" | "book" | "text";
export type CollectionItem = {
  key: number; name: Names; state: CollectionState;
  sources: CollectionSource[]; counts?: number[];
};

const fields = {"zh-CN": "zh", "en-US": "en", "ja-JP": "ja"} as const;
export const localName = (names: Names, locale: UiLocale) => names[fields[locale]];

const bookStates = {learned: "done", unread: "unread", missing: "missing"} as const;

function join<T extends {key: number}, R>(rows: readonly T[], entries: readonly {key: number}[], build: (entry: never, row: T) => R): R[] {
  const byKey = new Map(entries.map(entry => [entry.key, entry]));
  return rows.map(row => {
    const entry = byKey.get(row.key);
    if (!entry) throw new Error("COLLECTION_KEY_UNKNOWN");
    return build(entry as never, row);
  });
}

export function collectionItems(progress: SaveCollections): Record<CollectionKind, CollectionItem[]> {
  type Entry = {key: number; name: Names; sources: CollectionSource[]};
  return {
    wraith: join(progress.wraiths, catalog.wraiths, (entry: Entry, row) => ({
      key: row.key, name: entry.name, sources: [], counts: row.counts, state: row.defeated ? "done" : "missing",
    })),
    book: join(progress.books, catalog.books, (entry: Entry, row) => ({
      key: row.key, name: entry.name, sources: entry.sources, state: bookStates[row.state],
    })),
    text: join(progress.texts, catalog.texts, (entry: Entry, row) => ({
      key: row.key, name: entry.name, sources: entry.sources, state: row.unlocked ? "done" : "missing",
    })),
  };
}

export const unfinished = (items: readonly CollectionItem[]) => items.filter(item => item.state !== "done").length;
