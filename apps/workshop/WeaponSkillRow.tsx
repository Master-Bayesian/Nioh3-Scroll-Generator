import React from "react";
import { canEditEnhancedSkill, enhancedBonusHintKey, enhancedBonusShortTag, type EnhancedSkillEntry } from "./enhanced-skill";
import { localize } from "./presentation";

export type WeaponMode = "normal" | "hell" | "enhanced";

export type WeaponSkillDraft =
  | { kind: "normal" }
  | { kind: "hell"; skill: number }
  | { kind: "hell_pending" }
  | { kind: "enhanced"; skill: number }
  | { kind: "enhanced_pending" }
  | { kind: "seeded_auto" }
  | { kind: "imported_conflict"; hell: boolean; hellSkill: number; enhancedSkill: number; reason: string };

export function isWeaponSkillDraftBlocking(draft: WeaponSkillDraft): boolean {
  return draft.kind === "hell_pending" || draft.kind === "enhanced_pending" || draft.kind === "imported_conflict";
}

export interface WeaponSkillTransitionResult {
  mode: WeaponMode;
  hell: boolean;
  hellSkill: number;
  enhancedSkill: number;
  pending: "hell" | "enhanced" | null;
  seededAuto: boolean;
  clearedEnhancedReason: "hell" | null;
}

export function deriveWeaponSkillDraft(params: {
  hell: boolean;
  hellSkill: number;
  enhancedSkill: number;
  pending: "hell" | "enhanced" | null;
  seedMode?: boolean;
  seededAuto?: boolean;
  allowSeededAuto?: boolean;
}): WeaponSkillDraft {
  const { hell, hellSkill, enhancedSkill, pending, seedMode = false, seededAuto = false, allowSeededAuto = false } = params;
  if (hell && enhancedSkill > 0) {
    return {
      kind: "imported_conflict",
      hell,
      hellSkill,
      enhancedSkill,
      reason: "地狱武器与强化武技不能同时保留。",
    };
  }
  if (hell) {
    if (pending === "hell" && !(seedMode || hellSkill > 0)) return { kind: "hell_pending" };
    if (seedMode && hellSkill === 0) return { kind: "hell", skill: 0 };
    if (hellSkill > 0) return { kind: "hell", skill: hellSkill };
    return { kind: "hell_pending" };
  }
  if (enhancedSkill > 0) {
    return { kind: "enhanced", skill: enhancedSkill };
  }
  if (allowSeededAuto && seededAuto) {
    return { kind: "seeded_auto" };
  }
  if (pending === "enhanced") {
    return { kind: "enhanced_pending" };
  }
  return { kind: "normal" };
}

export function activeWeaponMode(draft: WeaponSkillDraft): WeaponMode {
  switch (draft.kind) {
    case "normal": return "normal";
    case "hell":
    case "hell_pending": return "hell";
    case "enhanced":
    case "enhanced_pending":
    case "seeded_auto": return "enhanced";
    case "imported_conflict": return draft.hell ? "hell" : "normal";
  }
}

export function transitionWeaponMode(params: {
  target: WeaponMode;
  currentHell: boolean;
  currentHellSkill: number;
  currentEnhancedSkill: number;
  hellSkills: readonly number[];
  enhancedSkills: readonly EnhancedSkillEntry[];
  pc3: boolean;
  rarity: number;
  seedMode?: boolean;
  allowSeededAuto?: boolean;
  canEnableHell: boolean;
}): WeaponSkillTransitionResult | null {
  const {
    target, currentHell, currentHellSkill, currentEnhancedSkill,
    hellSkills, enhancedSkills, pc3, rarity,
    seedMode = false, allowSeededAuto = false, canEnableHell,
  } = params;

  if (target === "normal") {
    return {
      mode: "normal",
      hell: false,
      hellSkill: 0,
      enhancedSkill: 0,
      pending: null,
      seededAuto: false,
      clearedEnhancedReason: null,
    };
  }

  if (target === "hell") {
    if (!currentHell && !canEnableHell) return null;
    const validCurrent = currentHellSkill > 0 && hellSkills.includes(currentHellSkill);
    const nextSkill = seedMode
      ? (validCurrent ? currentHellSkill : 0)
      : (validCurrent ? currentHellSkill : (hellSkills[0] ?? 0));
    const pending = !seedMode && nextSkill === 0 ? "hell" : null;
    return {
      mode: "hell",
      hell: true,
      hellSkill: nextSkill,
      enhancedSkill: 0,
      pending,
      seededAuto: false,
      clearedEnhancedReason: pc3 && currentEnhancedSkill > 0 ? "hell" : null,
    };
  }

  // Destination eligibility is always computed with prospective hell = false
  // so switching directly from Hell Weapon to Enhanced Martial Art works cleanly.
  const canEnhance = canEditEnhancedSkill({ pc3, hell: false, rarity, enhancedSkills });
  if (!canEnhance && currentEnhancedSkill === 0) return null;
  if (allowSeededAuto) {
    return {
      mode: "enhanced",
      hell: false,
      hellSkill: 0,
      enhancedSkill: currentEnhancedSkill > 0 && enhancedSkills.some(e => e.skill === currentEnhancedSkill) ? currentEnhancedSkill : 0,
      pending: null,
      seededAuto: !(currentEnhancedSkill > 0 && enhancedSkills.some(e => e.skill === currentEnhancedSkill)),
      clearedEnhancedReason: null,
    };
  }
  const hasValidCurrent = currentEnhancedSkill > 0 && enhancedSkills.some(entry => entry.skill === currentEnhancedSkill);
  return {
    mode: "enhanced",
    hell: false,
    hellSkill: 0,
    enhancedSkill: hasValidCurrent ? currentEnhancedSkill : 0,
    pending: hasValidCurrent ? null : "enhanced",
    seededAuto: false,
    clearedEnhancedReason: null,
  };
}

export function WeaponSkillRow(props: {
  draft: WeaponSkillDraft;
  hellSkills: readonly number[];
  enhancedSkills: readonly EnhancedSkillEntry[];
  skillText: (id: number) => string;
  disabled?: boolean;
  hellDisabledReason?: string;
  enhancedDisabledReason?: string;
  seedMode?: boolean;
  allowSeededAuto?: boolean;
  statusNote?: string;
  statusTone?: "muted" | "warn";
  selectTestId?: string;
  onModeChange: (target: WeaponMode) => void;
  onHellSkillChange: (skill: number) => void;
  onEnhancedSkillChange: (skill: number | null) => void;
  onClearUnsupported?: () => void;
}) {
  const {
    draft, hellSkills, enhancedSkills, skillText,
    disabled = false, hellDisabledReason, enhancedDisabledReason,
    seedMode = false, allowSeededAuto = false,
    statusNote = "", statusTone = "muted",
    selectTestId,
    onModeChange, onHellSkillChange, onEnhancedSkillChange, onClearUnsupported,
  } = props;

  const mode = activeWeaponMode(draft);
  const canClickHell = !disabled && (mode === "hell" || !hellDisabledReason);
  const canClickEnhanced = !disabled && (mode === "enhanced" || !enhancedDisabledReason);

  const uniqueHellSkills = Array.from(new Set([
    ...hellSkills,
    ...(!seedMode && (draft.kind === "hell" || draft.kind === "imported_conflict") && (draft.kind === "hell" ? draft.skill : draft.hellSkill) > 0
      ? [draft.kind === "hell" ? draft.skill : draft.hellSkill]
      : []),
  ]));

  const currentEnhancedSkill = draft.kind === "enhanced"
    ? draft.skill
    : draft.kind === "imported_conflict"
      ? draft.enhancedSkill
      : 0;
  const selectedEnhancedEntry = currentEnhancedSkill > 0
    ? enhancedSkills.find(entry => entry.skill === currentEnhancedSkill)
    : undefined;
  const unexpectedEnhanced = currentEnhancedSkill > 0 && !selectedEnhancedEntry;

  const currentHellSkill = draft.kind === "hell"
    ? draft.skill
    : draft.kind === "imported_conflict"
      ? draft.hellSkill
      : 0;
  const unexpectedHell = draft.kind === "hell" && !seedMode && currentHellSkill > 0 && !hellSkills.includes(currentHellSkill);

  let derivedNote = statusNote;
  let derivedTone: "muted" | "warn" = statusTone;
  let showClear = false;
  if (draft.kind === "imported_conflict") {
    derivedNote = localize(draft.reason);
    derivedTone = "warn";
    showClear = true;
  } else if (draft.kind === "hell_pending") {
    derivedNote = localize("请选择武技");
    derivedTone = "warn";
  } else if (draft.kind === "enhanced_pending") {
    derivedNote = localize("请选择武技");
    derivedTone = "warn";
  } else if (unexpectedHell) {
    derivedNote = localize("这个地狱武技不会出现在这类武器上");
    derivedTone = "warn";
    showClear = true;
  } else if (unexpectedEnhanced) {
    derivedNote = localize("这个强化武技不适用于当前装备或稀有度");
    derivedTone = "warn";
    showClear = true;
  } else if (mode === "enhanced" && selectedEnhancedEntry) {
    derivedNote = localize(enhancedBonusHintKey(selectedEnhancedEntry.bonus_kind));
    derivedTone = selectedEnhancedEntry.bonus_kind === "hell_override_no_extra" ? "warn" : "muted";
  } else if (!derivedNote && mode === "normal" && hellDisabledReason && enhancedDisabledReason) {
    derivedNote = localize(enhancedDisabledReason);
  } else if (!derivedNote && mode === "normal" && hellDisabledReason) {
    derivedNote = localize(hellDisabledReason);
  } else if (!derivedNote && mode === "normal" && enhancedDisabledReason) {
    derivedNote = localize(enhancedDisabledReason);
  }

  const modeOptions: { mode: WeaponMode; label: string; disabled: boolean; title?: string }[] = [
    { mode: "normal", label: "普通", disabled },
    { mode: "hell", label: "地狱武器", disabled: !canClickHell, title: hellDisabledReason ? localize(hellDisabledReason) : undefined },
    { mode: "enhanced", label: "强化武技", disabled: !canClickEnhanced, title: enhancedDisabledReason ? localize(enhancedDisabledReason) : undefined },
  ];

  const selectAriaLabel = mode === "hell"
    ? localize("地狱武技")
    : mode === "enhanced"
      ? localize("强化武技")
      : localize("武技");

  const selectValue = mode === "normal"
    ? ""
    : mode === "hell"
      ? (draft.kind === "hell_pending" ? "" : String(currentHellSkill))
      : draft.kind === "seeded_auto"
        ? ""
        : draft.kind === "enhanced_pending"
          ? ""
          : String(currentEnhancedSkill);

  return (
    <div className="weapon-skill-row" data-weapon-mode={mode} data-weapon-draft={draft.kind}>
      <div className="weapon-skill-controls">
        <div
          className="weapon-mode-group"
          role="radiogroup"
          aria-label={localize("武器模式")}
          data-action="weapon-mode"
        >
          {modeOptions.map(option => {
            const active = mode === option.mode;
            return (
              <button
                key={option.mode}
                type="button"
                role="radio"
                aria-checked={active}
                data-mode={option.mode}
                disabled={option.disabled}
                title={option.title}
                className={"weapon-mode-box" + (active ? " active" : "")}
                onClick={() => {
                  if (!option.disabled && !active) onModeChange(option.mode);
                }}
              >
                {localize(option.label)}
              </button>
            );
          })}
        </div>
        <div className="weapon-skill-select-slot">
          <select
            data-action="weapon-skill"
            data-testid={selectTestId}
            aria-label={selectAriaLabel}
            value={selectValue}
            disabled={disabled || mode === "normal"}
            onChange={event => {
              const raw = event.target.value;
              if (mode === "hell") {
                if (raw !== "") onHellSkillChange(Number(raw));
              } else if (mode === "enhanced") {
                if (raw === "") {
                  onEnhancedSkillChange(allowSeededAuto ? null : 0);
                } else {
                  onEnhancedSkillChange(Number(raw));
                }
              }
            }}
          >
            {mode === "normal" && <option value="">{localize("无")}</option>}
            {mode === "hell" && (
              <>
                {draft.kind === "hell_pending" && <option value="">{localize("请选择武技")}</option>}
                {seedMode && <option value="0">{skillText(0)}</option>}
                {uniqueHellSkills.map(skill => (
                  <option key={skill} value={String(skill)}>
                    {skillText(skill)}
                    {hellSkills.includes(skill) ? "" : localize("（不会自然出现）")}
                  </option>
                ))}
              </>
            )}
            {mode === "enhanced" && (
              <>
                {allowSeededAuto && <option value="">{localize("由种子决定")}</option>}
                {!allowSeededAuto && draft.kind === "enhanced_pending" && (
                  <option value="">{localize("请选择武技")}</option>
                )}
                <option value="0">{localize("无")}</option>
                {enhancedSkills.map(entry => (
                  <option key={entry.skill} value={String(entry.skill)}>
                    {skillText(entry.skill)} ({enhancedBonusShortTag(entry.bonus_kind)})
                  </option>
                ))}
                {unexpectedEnhanced && (
                  <option value={String(currentEnhancedSkill)}>
                    {skillText(currentEnhancedSkill)}{localize("（不会自然出现）")}
                  </option>
                )}
              </>
            )}
          </select>
        </div>
      </div>
      <div
        className={"weapon-skill-status" + (derivedTone === "warn" ? " is-warn" : "")}
        role="status"
        aria-live="polite"
        title={derivedNote || undefined}
      >
        <span className="weapon-skill-status-text">{derivedNote}</span>
        {showClear && onClearUnsupported && (
          <button
            type="button"
            className="tier-quick-chip weapon-skill-clear"
            data-action="clear-weapon-skill"
            disabled={disabled}
            onClick={onClearUnsupported}
          >
            {localize(unexpectedHell ? "普通" : "清除强化武技")}
          </button>
        )}
      </div>
    </div>
  );
}
