import React from "react";
import { localize } from "./presentation";

export type DropMask = 1 | 2 | 4;

export interface DropTierOption {
  mask: DropMask;
  label: string;
  hint: string;
  description: string;
}

export const DROP_TIER_OPTIONS: readonly DropTierOption[] = [
  { mask: 1, label: "普通", hint: "常规掉落", description: "普通（常规掉落）" },
  { mask: 2, label: "战界", hint: "修罗 ≤20", description: "战界（修罗 ≤20）" },
  { mask: 4, label: "深处", hint: "修罗 >20", description: "深处（修罗 >20）" },
] as const;

export function dropTierLabel(mask: DropMask): string {
  return DROP_TIER_OPTIONS.find(option => option.mask === mask)?.label ?? "普通";
}

export function DropMode({ value, onChange, disabled, conflict = false, conflictReason, showReason = true }: {
  value: DropMask;
  onChange: (mask: DropMask) => void;
  disabled?: boolean;
  conflict?: boolean;
  conflictReason?: string;
  showReason?: boolean;
}) {
  return (
    <div
      className={"drop-rule" + (conflict ? " field-conflict" : "")}
      data-conflict={conflict ? "true" : undefined}
      title={conflict && conflictReason ? conflictReason : undefined}
      role="radiogroup"
      aria-label="掉落规则"
    >
      <span className="drop-rule-label">掉落规则</span>
      <div className="drop-rule-boxes">
        {DROP_TIER_OPTIONS.map(option => {
          const active = value === option.mask;
          return (
            <button
              key={option.mask}
              type="button"
              role="radio"
              aria-checked={active}
              aria-description={localize(option.hint)}
              data-drop-mask={option.mask}
              title={option.description}
              disabled={disabled}
              className={"drop-rule-box" + (active ? " active" : "")}
              onClick={() => onChange(option.mask)}
            >
              <strong>{option.label}</strong>
              <small>{option.hint}</small>
            </button>
          );
        })}
      </div>
      {conflict && conflictReason && showReason && (
        <small className="field-conflict-note" role="alert">{conflictReason}</small>
      )}
    </div>
  );
}
