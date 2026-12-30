import React from "react";
import {currentLocale, localize, localizeFormat} from "./presentation";
import {localName, unfinished, type CollectionItem, type CollectionKind, type CollectionSource, type CollectionState} from "./skill-capacity-collections";

const notes: Record<CollectionKind, string> = {
  wraith: "按妖怪种类统计：打败这种妖怪的地狱附身一次就算完成，之后就能强化它的魂核。",
  book: "拿到了但还没学的书也会列出来，去神社或地狱佛参拜就能学。游戏里没有放出来的书不计入。",
  text: "拿到制作书后，铁匠铺就能打造对应的装备。",
};
const labels: Record<CollectionKind, Record<CollectionState, {glyph: string; label: string; status: string}>> = {
  wraith: {
    done: {glyph: "✓", label: "已击破", status: "claimed"},
    unread: {glyph: "◆", label: "未击破", status: "unclaimed"},
    missing: {glyph: "◆", label: "未击破", status: "unclaimed"},
  },
  book: {
    done: {glyph: "✓", label: "已学会", status: "claimed"},
    unread: {glyph: "!", label: "有书没学", status: "unknown"},
    missing: {glyph: "◆", label: "未获得", status: "unclaimed"},
  },
  text: {
    done: {glyph: "✓", label: "已获得", status: "claimed"},
    unread: {glyph: "◆", label: "未获得", status: "unclaimed"},
    missing: {glyph: "◆", label: "未获得", status: "unclaimed"},
  },
};

const order: Record<CollectionState, number> = {missing: 0, unread: 1, done: 2};

function sourceText(source: CollectionSource): string {
  const locale = currentLocale();
  switch (source.kind) {
    case "mission": return localizeFormat("任务「{name}」中", {name: localName(source.mission, locale)});
    case "area": return localizeFormat("大地图 · {era} · {region}附近", {era: localize(source.era), region: localize(source.region)});
    case "clear": return localizeFormat("首次通关「{name}」", {name: localName(source.mission, locale)});
    case "drop": return localizeFormat("击败 {name} 掉落", {name: localName(source.enemy, locale)});
    case "enemy": return localize("击败特定敌人（位置未确认）");
  }
}

function detail(kind: CollectionKind, item: CollectionItem): string {
  if (kind === "wraith") {
    const total = item.counts?.reduce((sum, count) => sum + count, 0) ?? 0;
    return total ? localizeFormat("一至四周目击破次数：{counts}", {counts: item.counts!.join(" / ")}) : "";
  }
  return item.sources.length ? item.sources.map(sourceText).join(" / ") : localize("来源未确认");
}

export function CollectionList({kind, items, search, missingOnly, olderSave, showAll}: {
  kind: CollectionKind; items: CollectionItem[]; search: string; missingOnly: boolean; olderSave: boolean; showAll: () => void;
}) {
  const locale = currentLocale();
  const query = search.trim().toLocaleLowerCase();
  const rows = items.map(item => ({item, name: localName(item.name, locale), detail: detail(kind, item)}))
    .filter(row => (!missingOnly || row.item.state !== "done") &&
      (!query || (row.name + " " + row.detail).toLocaleLowerCase().includes(query)))
    .sort((a, b) => order[a.item.state] - order[b.item.state] || a.name.localeCompare(b.name, locale));
  const left = unfinished(items);
  return <div className="capacity-reward-list capacity-collection" data-collection={kind}>
    <p className="capacity-sudama-note">
      <strong>{localizeFormat("{done}/{total} 已完成", {done: items.length - left, total: items.length})}</strong>{" "}
      {notes[kind]}{olderSave && <>{" "}这是旧版游戏的存档，这里按 3.1.1 版本的全部内容统计。</>}
    </p>
    {!rows.length && (missingOnly && !left && !query
      ? <div className="capacity-empty"><span>全部收集完成。</span><button onClick={showAll}>显示全部</button></div>
      : <p className="capacity-empty">无匹配项目</p>)}
    <ul className="capacity-collection-grid">
      {rows.map(({item, name, detail}) => {
        const state = labels[kind][item.state];
        return <li key={item.key} data-collection-key={item.key}>
          <span className="capacity-reward-label"><strong>{React.createElement(React.Fragment, null, name)}</strong>
            {detail && <small>{React.createElement(React.Fragment, null, detail)}</small>}</span>
          <span className="capacity-reward-status" data-status={state.status}>
            <span aria-hidden="true">{state.glyph}</span><span>{state.label}</span>
          </span>
        </li>;
      })}
    </ul>
  </div>;
}
