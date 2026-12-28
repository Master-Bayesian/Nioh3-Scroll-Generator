import {installedTitle,pc30001} from "../tauri/pc30001-data";
import React from "react";
import { data, initialScrollStage, previewEffects, ruleValueLabel, type Sample, type ScrollPreviewStage } from "./model";
import { copyText } from "./desktop-bridge";
import { enemyDisplayState, type EnemyDisplayState } from "./enemy-preview";
import { scrollTypeLabel } from "./installed-catalog";
import { localize, localizeFormat } from "./presentation";
import { ScrollEffectLabel, scrollEffectMetadata, scrollEffectName } from "./scroll-effect-labels";

const hex = (id: string) =>
  "0x" + Number(id).toString(16).toUpperCase().padStart(4, "0");

function EnemyRows({ state, variant }: {
  state: EnemyDisplayState;
  variant: Sample["enemyVariant"];
}) {
  switch (state.kind) {
    case "detailed":
      return state.occurrences.map((enemy, i) => (
        <span
          className="enemy-occurrence"
          key={i}
          title={`第 ${enemy.waveIndex + 1} 波 · ${enemy.name}`}
        >
          <span>
            {enemy.waveIndex + 1} · {enemy.name}
            {enemy.possessed !== "no" && (
              <small
                className={"enemy-state-marker" + (enemy.possessed === "yes" ? "" : " is-unknown")}
                title={enemy.possessed === "yes" ? "地狱附身" : "附身未知"}
                aria-label={enemy.possessed === "yes" ? "地狱附身" : "附身未知"}
              >
                {enemy.possessed === "yes" ? "附身" : "?"}
              </small>
            )}
          </span>
        </span>
      ));
    case "base_only":
      return <>
        {state.names.map((name, i) => <span key={i}>◇ {name}</span>)}
        {state.statesUnavailable && <p className="enemy-preview-note">
          {variant === "expedition"
            ? "仅显示基础敌人；常世同行追加敌人和附身状态暂未确认。"
            : "地狱附身状态暂未确认。"}
        </p>}
      </>;
    case "empty":
      return <span>无敌人</span>;
    case "unknown":
      return <span>敌人信息暂未确认。</span>;
  }
}

export function ScrollCard({
  sample,
  level,
  showIds = false,
  metadata,
  wanted,
}: {
  sample: Sample;
  level: number;
  showIds?: boolean;
  metadata?: ReadonlyMap<number, string>;
  /** Effect IDs the search asked for; matching lines carry a check mark. */
  wanted?: ReadonlySet<string>;
}) {
  const scrollTitle =
    installedTitle(sample.record_type) || ((sample.playthrough || 3) === 3
      ? "百境百怪绘卷 · 顿悟"
      : `${sample.playthrough} 周目战绘卷`);
  const type = scrollTypeLabel(sample);
  const initial = initialScrollStage(sample);
  const viewKey = [sample.seed, sample.level, sample.record_type, sample.rarity, sample.revision, initial].join("/");
  const [choice, setChoice] = React.useState<{ key: string; stage: ScrollPreviewStage }>();
  const upgrade = sample.masterpieceUpgrade;
  const target = (sample.rarity === 3 || sample.rarity === 4) && pc30001
    ? sample.masterpiece_grace_id : undefined;
  const revision = !upgrade ? sample.revisionPrediction : undefined;
  const stage = choice?.key === viewKey ? choice.stage : initial;
  const effects = previewEffects(sample, stage);
  const slotCount = upgrade || revision ? effects.length : sample.record_type ? Math.max(6, effects.length) : 6;
  const revised = stage === "revision";
  const change = sample.firstClearReplacement;
  const paintingSlot = revised ? (upgrade ?? revision)?.paintingSlot : undefined;
  const select = (event: React.MouseEvent, next: ScrollPreviewStage) => {
    event.stopPropagation();
    setChoice({key: viewKey, stage: next});
  };
  const predictionHelp = upgrade && localizeFormat("从零开始且不换词条，预计第 {finish} 次画龙点睛、第 {paint} 次添画成功。", {
    finish: upgrade.finishingAttempts, paint: upgrade.paintingAttempts,
  });
  const enemyDisplay = enemyDisplayState(sample);
  const effectMetadata = metadata ?? scrollEffectMetadata(effects);
  return (
    <article
      className={"scroll rarity-" + sample.rarity + (slotCount > 6 ? " scroll-extra-slots" : "")}
      data-scroll-stage={stage}
      aria-label={"绘卷 " + sample.seed}
    >
      <header>
        <div>
          <small>
            Lv.{sample.level || 180} <span>稀有度 {sample.rarity}</span>
          </small>
          <h2 className="scroll-title" title={scrollTitle}>{scrollTitle}</h2>
          {type && <p className="scroll-type"><span>{type.type}</span>{type.tier && <span>{type.tier}</span>}</p>}
        </div>
        <span className="rarity-mark">R{sample.rarity}</span>
      </header>
      <div className="scroll-hero">
        <div>
          <p>
            可挑战次数上限<strong>{sample.capacity}</strong>
          </p>
          <p>
            推荐等级<strong>{level}</strong>
          </p>
        </div>
      </div>
      <section>
        {upgrade ? (
          <h3 className="masterpiece-heading masterpiece-stages">
            <button type="button" data-stage="first_clear" aria-pressed={stage === "first_clear"}
              title={predictionHelp} onClick={(event) => select(event, "first_clear")}>
              R4 首通
            </button>
            {upgrade.finishingEffects && (
              <button type="button" data-stage="finishing_touches" aria-pressed={stage === "finishing_touches"}
                title={predictionHelp} onClick={(event) => select(event, "finishing_touches")}>
                {localizeFormat("R5 点睛 · {n}", {n: upgrade.finishingAttempts})}
              </button>
            )}
            <button type="button" data-stage="revision" aria-pressed={revised}
              title={predictionHelp} onClick={(event) => select(event, "revision")}>
              {localizeFormat("R5 添画 · {n}", {n: upgrade.paintingAttempts})}
            </button>
          </h3>
        ) : revision ? (
          <h3 className="masterpiece-heading">
            <span>{revised
              ? `${localize("R5 添画预测 · 第 %n% 次 · 不洗词条").replace("%n%", String(revision.paintingAttempts))}`
              : "R5 首通"}</span>
            <button type="button" aria-pressed={revised}
              title={localizeFormat("添画第 {paint} 次成功，不洗词条预测第 {slot} 槽。", {
                paint: revision.paintingAttempts,
                slot: revision.paintingSlot,
              })}
              onClick={(event) => select(event, revised ? "first_clear" : "revision")}>
              {revised ? "查看首通" : "查看添画"}
            </button>
          </h3>
        ) : <h3>{change ? "首通预测" : "特殊效果"}</h3>}
        {Array.from({ length: slotCount }, (_, i) => effects[i]).map((e, i) =>
          e ? (
            <div
              className={
                "effect-line " + (e.role === "恩宠" ? "grace-line" : "") + (wanted?.has(String(e.id)) ? " is-wanted" : "")
              }
              key={i}
              data-effect-id={e.id}
            >
              <span className="slot-mark" title={wanted?.has(String(e.id)) ? "符合搜索条件" : undefined}>{wanted?.has(String(e.id)) ? "✓" : i === 0 ? "◆" : "◇"}</span>
              <div>
                {target !== undefined && e.id === "1" && e.role === "成长词条" ? (
                  <span className="scroll-effect-label" data-masterpiece-goal={target}
                    title={scrollEffectName(e) + " · " + localize("画龙点睛目标") + " " + hex(String(target))}>
                    <span className="masterpiece-revision">{localize("画龙点睛目标")} R{sample.rarity + 1}</span>
                    {" "}{scrollEffectName({id: target, name: e.name})}
                  </span>
                ) : <ScrollEffectLabel effect={e} metadata={effectMetadata.get(Number(e.id))}>
                  {change && i + 1 === change.slot && (
                    <span className="masterpiece-revision" data-first-clear-slot={change.slot}
                      title={localizeFormat("首通按自动换星预测。原词条为“{name}”，未触发时保留。", {
                        name: scrollEffectName(change.original),
                      })}>首通</span>
                  )}
                  {i + 1 === paintingSlot &&
                    <span className="masterpiece-revision">添画</span>}
                  {e.star === true && (e.role === "主词条" || e.role === "副词条") &&
                    <span className="scroll-effect-star" role="img" aria-label="星号词条"><span aria-hidden="true">★</span></span>}
                </ScrollEffectLabel>}
                {showIds && (
                  <small>
                    {hex(e.id)} · {e.role}
                  </small>
                )}
              </div>
              <strong title="数值评分：100 为最高档。同名词条分数越高，数值档位越高；不是实际加成百分比。">
                {e.role === "恩宠"
                  ? "恩宠"
                  : e.role === "成长词条"
                    ? "成长"
                    : !pc30001 && sample.playthrough && sample.playthrough !== 3
                      ? "原始数值 " + e.raw
                      : "评分 " + e.roll + "/100"}
              </strong>
            </div>
          ) : (
            <div className="effect-line empty-line" key={i}>
              空槽
            </div>
          ),
        )}
      </section>
      <section>
        <h3>
          出现敌人
        </h3>
        <div className="enemy-lines" data-enemy-preview={enemyDisplay.kind}>
          <EnemyRows state={enemyDisplay} variant={sample.enemyVariant} />
        </div>
      </section>
      <section>
        <h3>特殊规则</h3>
        {Array.from({ length: 3 }, (_, i) => sample.rules[i]).map((r, i) =>
          r ? (
            <p className="scroll-rule" key={i}>
              <span title={r.name}>{r.name}</span>
              <strong>{ruleValueLabel(r.key,r.value)}</strong>
            </p>
          ) : (
            <p className="scroll-rule empty-line" key={i}>
              空槽
            </p>
          ),
        )}
      </section>
      <div className="scroll-terrain">
        <span>地形影响</span>
        <strong>
          {data.terrains.find(
            (t) => sample.terrainId ? sample.terrainId===t.option_id :
              !t.aggregate &&
              t.effect_keys.length === sample.terrainKeys.length &&
              t.effect_keys.every((k) => sample.terrainKeys.includes(k)),
          )?.name || "未解析"}
        </strong>
      </div>
      <footer>
        <span>绘卷 ID</span>
        <strong>{sample.seed}</strong>
        <button
          aria-label="复制绘卷ID"
          onClick={() => void copyText(sample.seed)}
        >
          复制
        </button>
      </footer>
    </article>
  );
}
