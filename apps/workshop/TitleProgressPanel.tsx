import React, { useEffect, useMemo, useState } from "react";
import type {
  PrestigeSnapshot,
  TitleProgressAcquisition,
  TitleProgressRow,
  TitleProgressSnapshot,
} from "../../packages/contracts/player-editor";
import titleLocalesData from "./title-progress-locales.json";
import { localize, localizeFormat, useUiLocale, type UiLocale } from "./presentation";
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
  snapshot: TitleProgressSnapshot["title_progress"] | null;
  ownerBinding?: string;
  categories?: PrestigeSnapshot["prestige"]["categories"];
  loading?: boolean;
  error?: string;
  disabled?: boolean;
  onReload?: () => void;
}

export function TitleProgressPanel({
  snapshot: incoming,
  ownerBinding,
  categories,
  loading = false,
  error = "",
  disabled = false,
  onReload,
}: TitleProgressPanelProps) {
  const snapshot = ownerBinding && incoming?.owner_binding === ownerBinding ? incoming : null;
  const locale = useUiLocale();
  const [category, setCategory] = useState<number>(29207);
  const [page, setPage] = useState(0);

  // Reset pagination whenever a fresh snapshot arrives.
  useEffect(() => {
    setPage(0);
  }, [snapshot?.snapshot_id]);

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
    if (!snapshot) return [] as TitleProgressRow[];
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
  const currentPage = Math.min(page, pages - 1);
  const pageStart = currentPage * TITLE_PAGE_SIZE;
  const visibleRows = categoryRows.slice(pageStart, pageStart + TITLE_PAGE_SIZE);
  const selectedStats = categoryAcquired.get(category);
  const selectedCategoryInfo = categories?.find((item) => item.category_id === category);
  const categoryLabel =
    TITLE_CATEGORIES.find(([id]) => id === category)?.[1] ?? "";
  const numberFormat = useMemo(() => new Intl.NumberFormat(locale), [locale]);

  return (
    <section
      className="prestige-title-panel"
      aria-label={localize("称号进度")}
      data-testid="title-progress-panel"
    >
      <header className="prestige-list-heading">
        <h3>{localize("称号进度")}</h3>
        {onReload && (
          <button
            type="button"
            disabled={disabled || loading}
            onClick={onReload}
          >
            {localize("重新读取称号进度")}
          </button>
        )}
      </header>
      <Notice tone="info" text={localize("称号进度仅供查看，暂不支持修改。")} />
      {error && <Notice tone="warning" text={localize(error)} />}
      {loading && !snapshot && (
        <p className="character-muted">{localize("正在检查称号进度…")}</p>
      )}
      {!loading && !snapshot && !error && (
        <p className="character-muted">{localize("未加载称号进度。")}</p>
      )}
      {snapshot && (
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
                  onClick={() => {
                    setCategory(id);
                    setPage(0);
                  }}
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

          <div className="prestige-category">
            <header className="prestige-category-summary">
              <div>
                <h4>{localize(categoryLabel)}</h4>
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
                <span>
                  {localizeFormat("已取得 {done} / {total}", {
                    done: numberFormat.format(selectedStats.done),
                    total: numberFormat.format(selectedStats.total),
                  })}
                </span>
              )}
            </header>

            <header className="prestige-list-heading">
              <span>
                {categoryRows.length > 0
                  ? localizeFormat("第 {start}–{end} 项，共 {total} 项", {
                      start: numberFormat.format(pageStart + 1),
                      end: numberFormat.format(Math.min(pageStart + TITLE_PAGE_SIZE, categoryRows.length)),
                      total: numberFormat.format(categoryRows.length),
                    })
                  : ""}
              </span>
            </header>

            {visibleRows.length > 0 && (
              <>
                <div className="prestige-columns" aria-hidden="true">
                  <span>{localize("称号与条件")}</span>
                  <span>{localize("完成进度")}</span>
                  <span>{localize("取得状态")}</span>
                  <span>{localize("状态")}</span>
                </div>
                <ul className="prestige-titles">
                  {visibleRows.map((row) => {
                    const text = resolveTitleText(row.id, locale);
                    const sharedCount = linkedCounts.get(`${row.kind}:${row.key}`) ?? 1;
                    const progressValue = clampProgressValue(row.count, row.threshold);
                    const acquisitionLabel = localize(ACQUISITION_LABELS[row.acquisition]);
                    let progressText: string;
                    if (row.availability === "absent") {
                      progressText = localize("缺失");
                    } else if (row.availability === "unknown" || row.count === null) {
                      progressText = localize("未知");
                    } else if (row.kind === 1) {
                      progressText =
                        row.count === "1"
                          ? localize("条件达成")
                          : row.count === "0"
                            ? localize("条件未达成")
                            : localize("未知");
                    } else {
                      progressText = `${formatBigIntDecimal(row.count, locale)} / ${numberFormat.format(row.threshold)}`;
                    }
                    const statusText = row.kind === 1 ? localize("事件条件") : localize("只读");
                    return (
                      <li
                        key={row.id}
                        data-title-id={row.id}
                        data-title-kind={row.kind}
                        data-title-availability={row.availability}
                        data-title-acquisition={row.acquisition}
                        className="prestige-title-row"
                      >
                        <div className="prestige-title-info">
                          <strong>{text.name}</strong>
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
                          <span>{progressText}</span>
                          <progress
                            aria-label={text.name}
                            value={progressValue}
                            max={row.threshold}
                          />
                        </div>
                        <span
                          className={`prestige-acquired${
                            row.acquisition === "acquired" ? " is-acquired" : ""
                          }`}
                        >
                          {acquisitionLabel}
                        </span>
                        <span className="prestige-edit-title character-muted">
                          {statusText}
                        </span>
                      </li>
                    );
                  })}
                </ul>
                {pages > 1 && (
                  <div className="prestige-pager" aria-label={localize("称号列表分页")}>
                    <button
                      type="button"
                      disabled={currentPage === 0}
                      onClick={() => setPage(currentPage - 1)}
                    >
                      {localize("上一页")}
                    </button>
                    <span>
                      {localizeFormat("第 {page} / {pages} 页", {
                        page: currentPage + 1,
                        pages,
                      })}
                    </span>
                    <button
                      type="button"
                      disabled={currentPage + 1 >= pages}
                      onClick={() => setPage(currentPage + 1)}
                    >
                      {localize("下一页")}
                    </button>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
