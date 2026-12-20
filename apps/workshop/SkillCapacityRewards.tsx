import React from "react";
import type {Report, Era, EraIndex} from "./skill-capacity-model";
import {itemName, Reward} from "./skill-capacity-labels";
import {currentLocale, localize, localizeFormat} from "./presentation";

export function MissionRewards({index, report, era, allEras, playthrough, search, missingOnly, empty}: {
  index: EraIndex[]; report: Report; era: Era; allEras: boolean; playthrough: string;
  search: string; missingOnly: boolean; empty: (missing: number, visible: number, unknown?: number) => React.ReactNode;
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
    {empty(missing, slots.length + visibleEnemies.filter(enemy => enemy.defeated !== null).length, enemies.filter(enemy => enemy.defeated === null).length)}
    {scope.map(({era}) => {
      const missions = slots.filter(mission => mission.era === era.name);
      const enemyRows = era.folder === "shimabara" ? visibleEnemies : [];
      if (!missions.length && !enemyRows.length) return null;
      return <section key={era.folder}>
        <h3>{era.name}</h3>
        {missions.map(mission => <section className="capacity-reward-group" key={mission.id}>
          <h4>{mission.name}</h4>
          {mission.slots.map(slot => <div className="capacity-reward-row" key={slot.playthrough}>
            <span>{localizeFormat("第 {count} 周目", {count: slot.playthrough})}</span>
            <span className="capacity-reward-items">
              {slot.items.map((reward, index) => <Reward key={index} reward={reward} />)}
            </span>
            <small>{slot.cleared ? "已领取" : "未领取"}</small>
          </div>)}
        </section>)}
        {enemyRows.length > 0 && <section className="capacity-reward-group">
          <h4>岛原敌人奖励</h4>
          {enemyRows.map(enemy => <div className="capacity-reward-row" key={enemy.id}>
            <span>{localizeFormat("敌人 {id}", {id: enemy.id})}</span>
            <span className="capacity-reward-items">
              {enemy.items.map((reward, index) => <Reward key={index} reward={reward} />)}
            </span>
            <small>{enemy.defeated === null ? "领取状态未知" : enemy.defeated ? "已领取" : "未领取"}</small>
          </div>)}
        </section>}
      </section>;
    })}
  </div>;
}

export function SudamaRewards({shops, group, missingOnly, empty}: {
  shops: Report["shops"]; group: string; missingOnly: boolean;
  empty: (missing: number, visible: number, unknown?: number) => React.ReactNode;
}) {
  const groups = [...new Set(shops.map(shop => shop.group))].sort((a,b) => a - b);
  const visible = shops.filter(shop => (!group || String(shop.group) === group) && (!missingOnly || shop.remaining !== 0));
  const missing = shops.filter(shop => (shop.remaining ?? 0) > 0).length;
  return <div className="capacity-reward-list">
    {empty(missing, visible.filter(shop => shop.remaining !== null).length, shops.filter(shop => shop.remaining === null).length)}
    {groups.map(group => {
      const rows = visible.filter(shop => shop.group === group);
      if (!rows.length) return null;
      return <section key={group} className="capacity-reward-group">
        <h3>{localizeFormat("交换组 {group}", {group})}</h3>
        {rows.map(shop => <div className="capacity-reward-row capacity-shop-row" key={shop.id}>
          <strong>{itemName(shop)}</strong>
          <span>{localizeFormat("价格 {count}", {count: shop.price})}</span>
          <span>{localizeFormat("已兑换 {count}", {count: shop.bought})}</span>
          <small>{shop.remaining === null ? "剩余数量未知" : localizeFormat("剩余 {count}", {count: shop.remaining})}</small>
        </div>)}
      </section>;
    })}
  </div>;
}
