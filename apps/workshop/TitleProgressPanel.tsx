/** @jsxFrag React.Fragment */
/** @jsxRuntime classic */
/** @jsx React.createElement */
// These components resolve UI strings and official title text before rendering.
import React, { useEffect, useMemo, useState } from "react";
import type {
  PrestigeSnapshot,
  TitleProgressAcquisition,
} from "../../packages/contracts/player-editor";
import titleLocalesData from "./title-progress-locales.json";
import { localize, localizeFormat, useUiLocale, type UiLocale } from "./presentation";
import { editing, lockReasons, type TitleView } from "./title-progress-model";
import { TitleProgressEditor, type TitleActions } from "./TitleProgressEditor";
import { Notice } from "./Notice";

type TitleLocaleEntry = { name: string; condition: string };
const titleLocales = titleLocalesData.titles as Record<string, Record<UiLocale, TitleLocaleEntry>>;

export const TITLE_CATEGORIES: readonly [number, string][] = [
  [50152, "武士"],
  [19338, "忍者"],
  [41583, "战法"],
  [29207, "讨伐"],
  [60307, "强敌"],
  [1486, "地狱"],
  [18917, "探索"],
  [50326, "设施"],
  [41813, "收集"],
];

export const FEATURED_TITLES = new Map<number, readonly number[]>([
  [50326, [17846, 27644]],
  [41813, [45733, 52874, 4067, 18914, 8443]],
]);

export const TITLE_PAGE_SIZE = 6;

const ACQUISITION_LABELS: Record<TitleProgressAcquisition, string> = {
  acquired: "已取得",
  unacquired: "未取得",
  absent: "缺失",
  unknown: "未知",
};

function clampProgressValue(raw: string | null, threshold: number): number {
  if (raw === null) return 0;
  try {
    const value = BigInt(raw);
    const max = BigInt(threshold);
    if (value <= 0n) return 0;
    if (value >= max) return threshold;
    return Number(value);
  } catch {
    return 0;
  }
}

function formatBigIntDecimal(raw: string, locale: UiLocale): string {
  try {
    return new Intl.NumberFormat(locale).format(BigInt(raw));
  } catch {
    return raw;
  }
}

function resolveTitleText(id: number, locale: UiLocale): TitleLocaleEntry {
  const entry = titleLocales[String(id)];
  if (!entry) return { name: "", condition: "" };
  return entry[locale] ?? entry["zh-CN"];
}

export interface TitleProgressPanelProps {
  snapshot: TitleView | null;
  mode?: "live" | "save";
  actions?: TitleActions;
  ownerBinding?: string;
  categories?: PrestigeSnapshot["prestige"]["categories"];
  /** Controlled category when embedded inside the unified Prestige card. */
  selectedCategory?: number;
  onSelectCategory?: (categoryId: number) => void;
  /** Hide duplicate sidebar and category summary when rendered inside PrestigeEditor's unified panel. */
  embedded?: boolean;
  loading?: boolean;
  error?: string;
  disabled?: boolean;
  onReload?: () => void;
}

export function TitleProgressPanel({
  snapshot: incoming,
  mode = "live",
  actions: provided,
  ownerBinding,
  categories,
  selectedCategory,
  onSelectCategory,
  embedded = false,
  loading = false,
  error = "",
  disabled = false,
  onReload,
}: TitleProgressPanelProps) {
  const actions = embedded && mode === "live" ? provided : undefined;
  const snapshot = ownerBinding && incoming?.owner_binding === ownerBinding ? incoming : null;
  const locale = useUiLocale();
  const [internalCategory, setInternalCategory] = useState<number>(50152);
  const category = selectedCategory ?? internalCategory;
  const scopeKey = `${snapshot?.snapshot_id ?? ""}:${category}`;
  const [pageState, setPageState] = useState<{ scope: string; page: number }>({ scope: scopeKey, page: 0 });
  const active = actions && editing(actions.state) ? actions.state : null;
  const page = pageState.scope === scopeKey ? pageState.page : 0;
  const setPage = (next: number) => setPageState({ scope: scopeKey, page: next });

  const linkedCounts = useMemo(() => {
    const counts = new Map<string, number>();
    if (!snapshot) return counts;
    for (const row of snapshot.titles) {
      const groupKey = `${row.kind}:${row.key}`;
      counts.set(groupKey, (counts.get(groupKey) ?? 0) + 1);
    }
    return counts;
  }, [snapshot]);

  const categoryRows = useMemo(() => {
    if (!snapshot) return [];
    const filtered = snapshot.titles.filter((row) => row.category_id === category);
    const featured = FEATURED_TITLES.get(category) ?? [];
    if (!featured.length) return filtered;
    const featuredRows = featured.flatMap((id) => filtered.filter((row) => row.id === id));
    const remaining = filtered.filter((row) => !featured.includes(row.id));
    return [...featuredRows, ...remaining];
  }, [snapshot, category]);

  const categoryAcquired = useMemo(() => {
    const map = new Map<number, { done: number; total: number }>();
    if (!snapshot) return map;
    for (const [id] of TITLE_CATEGORIES) {
      const rows = snapshot.titles.filter((row) => row.category_id === id);
      map.set(id, {
        done: rows.filter((row) => row.acquisition === "acquired").length,
        total: rows.length,
      });
    }
    return map;
  }, [snapshot]);

  const pages = Math.max(1, Math.ceil(categoryRows.length / TITLE_PAGE_SIZE));
  const restoreIndex = categoryRows.findIndex(row => row.id === actions?.restoreId);
  const currentPage = restoreIndex < 0 ? Math.min(page, pages - 1) : Math.floor(restoreIndex / TITLE_PAGE_SIZE);
  useEffect(() => {
    if (!actions?.restoreId || !snapshot) return;
    setPage(currentPage);
    const row = document.querySelector<HTMLElement>('[data-title-id="' + actions.restoreId + '"]');
    (row ?? document.querySelector<HTMLElement>(".prestige-list-heading h4"))?.focus();
    actions.restored();
  }, [actions, snapshot, currentPage]);
  const pageStart = currentPage * TITLE_PAGE_SIZE;
  const visibleRows = categoryRows.slice(pageStart, pageStart + TITLE_PAGE_SIZE);
  const selectedStats = categoryAcquired.get(category);
  const selectedCategoryInfo = categories?.find((item) => item.category_id === category);
  const categoryLabel =
    TITLE_CATEGORIES.find(([id]) => id === category)?.[1] ?? "";
  const numberFormat = useMemo(() => new Intl.NumberFormat(locale), [locale]);

  const pickCategory = (id: number) => {
    if (onSelectCategory) onSelectCategory(id);
    else setInternalCategory(id);
    setPage(0);
  };

  const titleContent = (
    <>
      <header className="prestige-list-heading">
        <div className="prestige-list-title-group">
          <h4 tabIndex={-1}>{localize("称号进度")}</h4>
          <span className="prestige-readonly-pill">{localize(mode === "save" ? lockReasons.save_mode_readonly :
            actions && !actions.blocked && snapshot?.titles.some(t => t.editable) ? "实时 · 仅可提高" : "仅查看")}</span>
        </div>
        <div className="prestige-list-meta">
          {snapshot && categoryRows.length > 0 && (
            <span className="prestige-range-label">
              {`${numberFormat.format(pageStart + 1)}–${numberFormat.format(
                Math.min(pageStart + TITLE_PAGE_SIZE, categoryRows.length),
              )} / ${numberFormat.format(categoryRows.length)}`}
            </span>
          )}
          {mode === "live" && onReload && (error || !embedded) && (
            <button
              type="button"
              data-action="reload-titles"
              disabled={disabled || loading}
              onClick={onReload}
            >
              {localize("重新读取称号进度")}
            </button>
          )}
        </div>
      </header>
      {error && <Notice tone="warning" text={localize(error)} />}
      {loading && !snapshot && (
        <p className="character-muted prestige-status-copy">{localize("正在检查称号进度…")}</p>
      )}
      {!loading && !snapshot && !error && (
        <p className="character-muted prestige-status-copy">{localize(mode === "save" ? "称号进度仅支持在游戏运行时读取。" : "未加载称号进度。")}</p>
      )}
      {snapshot && visibleRows.length > 0 && (
        <>
          <div className="prestige-columns" aria-hidden="true">
            <span>{localize("称号与条件")}</span>
            <span>{localize("完成进度")}</span>
            <span>{localize("取得状态")}</span>
          </div>
          <ul className="prestige-titles">
            {visibleRows.map((row) => {
              const text = resolveTitleText(row.id, locale);
              const sharedCount = linkedCounts.get(`${row.kind}:${row.key}`) ?? 1;
              const progressValue = clampProgressValue(row.count, row.threshold);
              const acquisitionLabel = localize(ACQUISITION_LABELS[row.acquisition]);
              let progressPrimary = "";
              let progressTarget = "";
              if (row.availability === "absent") {
                progressPrimary = localize("缺失");
              } else if (row.availability === "unknown" || row.count === null) {
                progressPrimary = localize("未知");
              } else if (row.kind === 1) {
                progressPrimary =
                  row.count === "1"
                    ? localize("条件达成")
                    : row.count === "0"
                      ? localize("条件未达成")
                      : localize("未知");
              } else {
                progressPrimary = formatBigIntDecimal(row.count, locale);
                progressTarget = ` / ${numberFormat.format(row.threshold)}`;
              }
              return (
                <li
                  key={row.id}
                  tabIndex={-1}
                  data-title-id={row.id}
                  data-title-kind={row.kind}
                  data-title-availability={row.availability}
                  data-title-acquisition={row.acquisition}
                  className="prestige-title-row"
                >
                  <div className="prestige-title-info">
                    <div className="prestige-title-name-line">
                      <strong>{text.name}</strong>
                      {row.kind === 1 && (
                        <small className="prestige-event-tag">{localize("事件条件")}</small>
                      )}
                    </div>
                    <p>{text.condition}</p>
                    {sharedCount > 1 && (
                      <small className="prestige-linked-counter">
                        {localizeFormat("共用统计项：{count} 个称号", {
                          count: sharedCount,
                        })}
                      </small>
                    )}
                  </div>
                  <div className="prestige-progress">
                    <span className="prestige-progress-text">
                      <strong>{progressPrimary}</strong>
                      {progressTarget && <span className="prestige-progress-target">{progressTarget}</span>}
                    </span>
                    <progress
                      aria-label={text.name}
                      value={progressValue}
                      max={row.threshold}
                    />
                    {actions && snapshot && "edit_version" in snapshot && row.editable && row.acquisition !== "acquired" &&
                      <button type="button" data-action="edit-title" disabled={actions.blocked || actions.state.kind !== "Browsing"}
                        aria-label={localizeFormat("提高进度：{name}", {name:text.name})}
                        onClick={() => actions.dispatch({type:"open",source:snapshot,row,generation:0})}>
                        {localize("提高进度")}
                      </button>}
                    {actions && row.editable && row.acquisition === "acquired" &&
                      <small className="title-reason">{localize(lockReasons.already_acquired)}</small>}
                    {mode === "live" && "read_only_reason" in row && row.read_only_reason &&
                      <small className="title-reason">{localize(lockReasons[row.read_only_reason])}</small>}
                  </div>
                  <span
                    className={`prestige-acquired${
                      row.acquisition === "acquired" ? " is-acquired" : ""
                    }`}
                  >
                    {acquisitionLabel}
                  </span>
                  {actions && active && active.row === row && <TitleProgressEditor {...actions}
                    state={active} name={id => resolveTitleText(id, locale).name} />}
                </li>
              );
            })}
          </ul>
          {pages > 1 && (
            <div className="prestige-pager" aria-label={localize("称号列表分页")}>
              <button
                type="button"
                disabled={disabled || currentPage === 0}
                onClick={() => { actions?.dispatch({type:"cancel"}); setPage(currentPage - 1); }}
              >
                {localize("上一页")}
              </button>
              <span className="prestige-pager-status">
                {`${currentPage + 1} / ${pages}`}
              </span>
              <button
                type="button"
                disabled={disabled || currentPage + 1 >= pages}
                onClick={() => { actions?.dispatch({type:"cancel"}); setPage(currentPage + 1); }}
              >
                {localize("下一页")}
              </button>
            </div>
          )}
        </>
      )}
    </>
  );

  if (embedded) {
    return (
      <div
        className="prestige-title-section"
        aria-label={localize("称号进度")}
        data-testid="title-progress-panel"
      >
        {titleContent}
      </div>
    );
  }

  return (
    <section
      className="prestige-title-panel"
      aria-label={localize("称号进度")}
      data-testid="title-progress-panel"
    >
      <Notice tone="info" text={localize("称号进度仅供查看，暂不支持修改。")} />
      <div className="prestige-layout">
        <nav className="prestige-categories" aria-label={localize("称号类别")}>
          <div className="prestige-category-heading">
            <span>{localize("称号类别")}</span>
            <span>{localize("已取得")}</span>
          </div>
          {TITLE_CATEGORIES.map(([id, label]) => {
            const stat = categoryAcquired.get(id);
            return (
              <button
                key={id}
                type="button"
                data-title-category={id}
                aria-pressed={category === id}
                onClick={() => pickCategory(id)}
              >
                <span>{localize(label)}</span>
                <span>
                  {stat
                    ? `${numberFormat.format(stat.done)} / ${numberFormat.format(stat.total)}`
                    : "—"}
                </span>
              </button>
            );
          })}
        </nav>

        <div className="prestige-unified-panel">
          <header className="prestige-category-summary">
            <div>
              <h3>{localize(categoryLabel)}</h3>
              {selectedCategoryInfo && (
                <p>
                  {localizeFormat("名声阶级 {rank} · 名声分数 {fame}", {
                    rank: selectedCategoryInfo.rank,
                    fame: numberFormat.format(selectedCategoryInfo.fame),
                  })}
                </p>
              )}
            </div>
            {selectedStats && (
              <span className="prestige-summary-count">
                {localizeFormat("已取得 {done} / {total}", {
                  done: numberFormat.format(selectedStats.done),
                  total: numberFormat.format(selectedStats.total),
                })}
              </span>
            )}
          </header>
          {titleContent}
        </div>
      </div>
    </section>
  );
}
