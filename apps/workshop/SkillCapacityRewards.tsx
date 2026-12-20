import React from "react";
import type {Report, Era, EraIndex, ShopItem} from "./skill-capacity-model";
import {itemName, shopPlaythroughLabel, Reward} from "./skill-capacity-labels";
import {currentLocale, localize, localizeFormat} from "./presentation";

// PC 3.0.2.0 placement IDs joined to the official enemy and location messages.
const enemyNames = new Map([
  [9077457, {name: "下针金作", location: "原城 · 恐惧城塞"}],
  [9082692, {name: "夜枭", location: "比冥海更深的地狱 · 岛原湾遗迹"}],
  [9046228, {name: "诡计多端的伊格纳西奥", location: "日野江 · 西国无双的慈父之心"}],
]);

const rewardStatuses = {
  claimed: {glyph: "✓", label: "已领取"},
  unclaimed: {glyph: "◆", label: "未领取"},
  unknown: {glyph: "?", label: "领取状态未知"},
};
type RewardStatus = keyof typeof rewardStatuses;
const claimStatus = (claimed: boolean | null): RewardStatus =>
  claimed === null ? "unknown" : claimed ? "claimed" : "unclaimed";

function Status({status, label}: {status: RewardStatus; label?: string}) {
  const copy = rewardStatuses[status];
  return <span className="capacity-reward-status" data-status={status}>
    <span aria-hidden="true">{copy.glyph}</span><span>{label ?? copy.label}</span>
  </span>;
}

export function MissionRewards({index, report, era, allEras, playthrough, search, missingOnly, empty}: {
  index: EraIndex[]; report: Report; era: Era; allEras: boolean; playthrough: string;
  search: string; missingOnly: boolean; empty: (missing: number, visible: number) => React.ReactNode;
}) {
  const scope = index.filter(entry => entry.eligible && (allEras || entry.era === era));
  const inScope = report.missions.filter(mission => scope.some(entry => entry.era.name === mission.era));
  const query = search.trim().toLocaleLowerCase();
  const matchesName = (name: string) => localize(name).toLocaleLowerCase().includes(query);
  const slots = inScope.filter(mission => matchesName(mission.name)).map(mission => ({
    ...mission,
    slots: mission.slots.filter(slot => (!playthrough || String(slot.playthrough) === playthrough) && (!missingOnly || !slot.cleared)),
  })).filter(mission => mission.slots.length)
    .sort((a,b) => localize(a.name).localeCompare(localize(b.name), currentLocale()));
  // Enemy rewards are a separate source, with neither mission names nor playthrough slots.
  const enemies = scope.some(entry => entry.era.folder === "shimabara") ? report.enemies : [];
  const visibleEnemies = !query && !playthrough
    ? enemies.filter(enemy => !missingOnly || enemy.defeated !== true)
    : [];
  const missing = inScope.reduce((sum, mission) => sum + mission.slots.filter(slot => !slot.cleared).length, 0) +
    enemies.filter(enemy => enemy.defeated === false).length;
  return <div className="capacity-reward-list">
    {empty(missing, slots.reduce((total, mission) => total + mission.slots.length, 0) + visibleEnemies.length)}
    {scope.map(({era}) => {
      const missions = slots.filter(mission => mission.era === era.name);
      const enemyRows = era.folder === "shimabara" ? visibleEnemies : [];
      if (!missions.length && !enemyRows.length) return null;
      return <section key={era.folder}>
        <h3>{era.name}</h3>
        {missions.map(mission => <section className="capacity-reward-group" key={mission.id}>
          <h4>{mission.name}</h4>
          {mission.slots.map(slot => <div className="capacity-reward-row capacity-mission-row" key={slot.playthrough}>
            <span className="capacity-reward-label">{localizeFormat("第 {count} 周目", {count: slot.playthrough})}</span>
            <span className="capacity-reward-items">
              {slot.items.map((reward, index) => <Reward key={index} reward={reward} />)}
            </span>
            <Status status={claimStatus(slot.cleared)} />
          </div>)}
        </section>)}
        {enemyRows.length > 0 && <section className="capacity-reward-group">
          <h4>岛原敌人奖励</h4>
          {enemyRows.map(enemy => {
            const encounter = enemyNames.get(enemy.id);
            return <div className="capacity-reward-row capacity-mission-row" key={enemy.id}>
              <span className="capacity-reward-label">
                <strong>{encounter?.name ?? "敌人奖励"}</strong>
                {encounter && <small>{encounter.location}</small>}
              </span>
              <span className="capacity-reward-items">
                {enemy.items.map((reward, index) => <Reward key={index} reward={reward} />)}
              </span>
              <Status status={claimStatus(enemy.defeated)} />
            </div>;
          })}
        </section>}
      </section>;
    })}
  </div>;
}

export function SudamaRewards({shops, playthrough, missingOnly, empty}: {
  shops: ShopItem[]; playthrough: string; missingOnly: boolean;
  empty: (missing: number, visible: number) => React.ReactNode;
}) {
  const playthroughs = [...new Set(shops.map(shop => shop.playthrough))];
  const visible = shops.filter(shop => (!playthrough || String(shop.playthrough) === playthrough) &&
    (!missingOnly || shop.limit === null || shop.bought < shop.limit));
  const missing = shops.filter(shop => shop.limit !== null && shop.bought < shop.limit).length;
  return <div className="capacity-reward-list">
    {empty(missing, visible.length)}
    {playthroughs.map(count => {
      const rows = visible.filter(shop => shop.playthrough === count);
      if (!rows.length) return null;
      return <section key={count} className="capacity-reward-group">
        <h3>{shopPlaythroughLabel(count)}</h3>
        {rows.map(shop => {
          const remaining = shop.limit === null ? null : shop.limit - shop.bought;
          return <div className="capacity-reward-row capacity-shop-row" key={shop.category + ":" + shop.item_type}>
            <strong className="capacity-reward-label">{itemName(shop)}</strong>
            <span className="capacity-reward-items">{shop.limit === null
              ? localizeFormat("已兑换 {count}", {count: shop.bought})
              : localizeFormat("已兑换 {bought}/{limit}", {bought: shop.bought, limit: shop.limit})}</span>
            <Status status={claimStatus(remaining === null ? null : remaining === 0)}
              label={remaining === null ? "剩余数量未知" : remaining === 0 ? "已兑完" : localizeFormat("剩余 {count}", {count: remaining})} />
          </div>;
        })}
      </section>;
    })}
  </div>;
}
