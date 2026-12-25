import React from "react";
import {isUnpurchasableBug, type Report, type Era, type EraIndex, type ShopItem, type sudamaScope} from "./skill-capacity-model";
import {itemName, shopRegionLabel, shopSharedHeading, Reward} from "./skill-capacity-labels";
import {currentLocale, localize, localizeFormat} from "./presentation";

// PC 3.0.2.0/3.1.1.0 placement IDs joined to the official enemy and location messages.
const enemyNames = new Map([
  [9077457, {name: "下针金作", location: "原城 · 恐惧城塞"}],
  [9082692, {name: "夜枭", location: "比冥海更深的地狱 · 岛原湾遗迹"}],
  [9046228, {name: "诡计多端的伊格纳西奥", location: "日野江 · 西国无双的慈父之心"}],
]);

const rewardStatuses = {
  claimed: {glyph: "✓", label: "已领取"},
  unclaimed: {glyph: "◆", label: "未领取"},
  unknown: {glyph: "?", label: "领取状态未知"},
  bug: {glyph: "!", label: "游戏数据缺陷（3.0.2.0 / 3.1.1.0 mask=0，当前版本商店不刷新）"},
};
type RewardStatus = keyof typeof rewardStatuses;
const claimStatus = (claimed: boolean | null): RewardStatus =>
  claimed === null ? "unknown" : claimed ? "claimed" : "unclaimed";

function Status({status, label}: {status: RewardStatus; label?: string}) {
  const copy = rewardStatuses[status];
  return <span
    className={status === "bug" ? "capacity-reward-status capacity-bug-badge" : "capacity-reward-status"}
    data-status={status}
  >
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

function ShopRow({shop}: {shop: ShopItem}) {
  const remaining = shop.limit === null ? null : shop.limit - shop.bought;
  const bug = isUnpurchasableBug(shop);
  return <div className="capacity-reward-row capacity-shop-row" data-shop-key={shop.shop_key}>
    <strong className="capacity-reward-label">{itemName(shop)}</strong>
    <span className="capacity-reward-items">{shop.limit === null
      ? localizeFormat("已兑换 {count}", {count: shop.bought})
      : localizeFormat("已兑换 {bought}/{limit}", {bought: shop.bought, limit: shop.limit})}</span>
    {bug
      ? <Status status="bug" />
      : <Status status={claimStatus(remaining === null ? null : remaining === 0)}
        label={remaining === null ? "剩余数量未知" : remaining === 0 ? "已兑完" : localizeFormat("剩余 {count}", {count: remaining})} />}
  </div>;
}

export function SudamaRewards({scope, empty}: {
  scope: ReturnType<typeof sudamaScope>;
  empty: (missing: number, visible: number, total: number) => React.ReactNode;
}) {
  const {missing, total, visible} = scope;
  const shared = visible.filter(shop => shop.scope === "shared");
  const regional = visible.filter(shop => shop.scope === "regional");
  const sharedPlaythroughs = [...new Set(shared.map(shop => shop.playthrough))];
  const regionalGroups = new Map<string, {era: string | null; region: string | null; rows: ShopItem[]}>();
  for (const shop of regional) {
    const key = `${shop.group}:${shop.era ?? ""}:${shop.region ?? ""}`;
    const bucket = regionalGroups.get(key) ?? {era: shop.era, region: shop.region, rows: []};
    bucket.rows.push(shop);
    regionalGroups.set(key, bucket);
  }
  return <div className="capacity-reward-list">
    <p className="capacity-sudama-note">江户与岛原区域魑魅的技能容量道具全周目共享限购 1 次</p>
    {empty(missing, visible.length, total)}
    {sharedPlaythroughs.map(count => {
      const rows = shared.filter(shop => shop.playthrough === count);
      if (!rows.length) return null;
      return <section key={`shared:${count}`} className="capacity-reward-group">
        {React.createElement("h3", null, shopSharedHeading(count))}
        {rows.map(shop => <ShopRow key={shop.key} shop={shop} />)}
      </section>;
    })}
    {[...regionalGroups.entries()].map(([key, group]) => (
      <section key={key} className="capacity-reward-group" data-sudama-region={group.region ?? group.era ?? ""}>
        {React.createElement("h3", null, shopRegionLabel(group.era, group.region))}
        {group.rows.map(shop => <ShopRow key={shop.key} shop={shop} />)}
      </section>
    ))}
  </div>;
}
