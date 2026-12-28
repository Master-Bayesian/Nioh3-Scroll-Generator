import React, { useEffect, useRef, useState } from "react";
import { deepShura } from "./installed-catalog";
import { localize, localizeFormat } from "./presentation";
import type { Elsewhere, Relaxation, Scope } from "./search-scope";

const JOURNEYS = ["", "一周目", "二周目", "三周目", "四周目", "四周目 · 战界绘卷"];

/** Text whose numbers stand out. */
export function Figures({ text }: { text: string }) {
  return <>{text.split(/(\d+)/).map((part, i) => i % 2 ? <b className="figure" key={i}>{part}</b> : part)}</>;
}

/** Button text naming only the settings that a switch would change. */
export function scopeChange(current: Scope, target: Scope): string {
  const parts = [
    ...(target.ng !== current.ng ? [localize(JOURNEYS[target.ng])] : []),
    ...(target.calamityExtra && !current.calamityExtra ? [localize(deepShura)] : []),
    ...(target.rarity !== current.rarity ? ["R" + target.rarity] : []),
  ];
  return localizeFormat("改成{scope}并添加", { scope: parts.join(" · ") });
}

/** Conditions the current scope lacks, with one button that switches and adds. */
export function ElsewhereRows({ current, rows, nameOf, onSwitch }: {
  current: Scope;
  rows: Elsewhere[];
  nameOf: (choice: Elsewhere) => string;
  onSwitch: (choice: Elsewhere) => void;
}) {
  if (!rows.length) return null;
  return (
    <div className="elsewhere">
      <p className="elsewhere-heading">当前周目和稀有度没有的</p>
      {rows.map((choice) => {
        const name = nameOf(choice);
        const change = scopeChange(current, choice.scope);
        return (
          <div className="catalog-row elsewhere-row" key={choice.name} data-elsewhere={choice.item.id}>
            <span>{name}</span>
            <button type="button" className="scope-switch" aria-label={change + " " + name} onClick={() => onSwitch(choice)}>
              {change}
            </button>
          </div>
        );
      })}
    </div>
  );
}

/** A collapsed part of the form. Escape or a click elsewhere closes a floating one. */
export function Disclosure({ className, label, summary, children }: {
  className: string;
  label: string;
  summary: React.ReactNode;
  children: React.ReactNode;
}) {
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const floating = className === "search-more";
  useEffect(() => {
    if (!open || !floating) return;
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  }, [open, floating]);
  return (
    <div
      ref={root}
      className={"disclosure " + className}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || !open) return;
        event.stopPropagation();
        setOpen(false);
        root.current?.querySelector<HTMLButtonElement>(".disclosure-toggle")?.focus();
      }}
    >
      <button type="button" className="disclosure-toggle" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span>{summary}</span>
        <span aria-hidden="true">{open ? "▴" : "▾"}</span>
      </button>
      <div className="disclosure-body" role="group" aria-label={label} hidden={!open}>
        {children}
      </div>
    </div>
  );
}

export function ScopeNotice({ dropped, onUndo }: { dropped: string[]; onUndo: () => void }) {
  return (
    <div className="scope-notice" role="status">
      <p>
        <span>这个周目和稀有度没有下面的条件，已移除：</span>
        <b>{dropped.map((name) => localize(name)).join(localize("、"))}</b>
      </p>
      <button type="button" onClick={onUndo}>撤销</button>
    </div>
  );
}

/** An empty result names what can be loosened instead of only offering to clear. */
export function NoResults({ steps, onRelax, onContinue, onReset }: {
  steps: Relaxation[];
  onRelax: (query: Relaxation["query"]) => void;
  onContinue?: () => void;
  onReset: () => void;
}) {
  return (
    <div className="no-results">
      <h3>这些条件凑在一起，没有找到绘卷</h3>
      {onContinue && (
        <div className="relax-row">
          <span>还没有找完</span>
          <button type="button" onClick={onContinue}>继续找</button>
        </div>
      )}
      {steps.length > 0 && <p>放宽其中一条再试：</p>}
      {steps.map((step) => {
        const text = localize(step.label) + (step.subject ? " · " + localize(step.subject) : "");
        return (
          <div className="relax-row" key={step.label + (step.subject ?? "")}>
            <span>{text}</span>
            <button type="button" aria-label={localize("放宽并重搜") + " " + text} onClick={() => onRelax(step.query)}>
              放宽并重搜
            </button>
          </div>
        );
      })}
      <button type="button" className="subtle" onClick={onReset}>清空条件</button>
    </div>
  );
}
