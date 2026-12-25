import type {SkillCapacityResult, SkillPoint, SkillReward} from "../desktop/src/skill-capacity-api";

export const eras = [
  {name: "战国", folder: "sengoku", marker: 0x96},
  {name: "平安", folder: "heian", marker: 0xb1},
  {name: "幕末", folder: "bakumatsu", marker: 0xe0},
  {name: "江户", folder: "edo", marker: 0x35},
  {name: "岛原 (DLC2)", folder: "shimabara", marker: 0xea},
] as const;
export type Era = (typeof eras)[number];
export type Report = SkillCapacityResult["skill_capacity"];
export type Bounds = SkillCapacityResult["map_calibration"]["regions"][number];
export type Surface = SkillCapacityResult["map_calibration"]["eras"][string];
export type RegionKey = number | `stage:${number}`;
export type Source = "pickup" | "mission" | "object" | "chest" | "corpse" | "mujina" | "exploration" | "other";

export const sourceLabels: Record<Source, string> = {
  pickup: "大地图拾取", mission: "主线/关卡点位", object: "地图对象", chest: "宝箱",
  corpse: "尸体", mujina: "貉宝箱", exploration: "探索奖励", other: "其他来源",
};
const kindToSource = new Map(Object.entries(sourceLabels).map(([key, label]) => [label, key as Source]));

type TargetData = {key: string; region: RegionKey; reward: SkillReward; completed: boolean};
export type Target = TargetData & (
  {kind: "point"; source: Exclude<Source, "exploration">; point: SkillPoint} |
  {kind: "exploration"; source: "exploration"; level: number; tier: number}
);
export type Region = {key: RegionKey; name: string; bounds?: Bounds; targets: Target[]};
export type EraIndex = {
  era: Era; eligible: boolean; regions: Region[]; targets: Target[];
  completed: number; missing: number;
};

export const isEraEligible = (era: Era, dlc2: boolean) => era.folder !== "shimabara" || dlc2;

// PC 3.0.2.0/3.1.1.0 mission placements have stage names but no exploration score.
const stages = new Map<number, {era: Era["folder"]; name: string}>([
  [332257, {era: "heian", name: "鞍马山"}],
  [358378, {era: "heian", name: "八坂神社"}],
  [4052641, {era: "bakumatsu", name: "岛原游廓"}],
]);

function pointRegion(point: SkillPoint, bounds: Bounds[]): Bounds | undefined {
  const hits = bounds.filter(row =>
    point.x > row.min_x && point.x < row.max_x && point.z > row.min_z && point.z < row.max_z);
  if (hits.length === 1) return hits[0];
  // Match PR #66 for overlapping rectangles and points outside the boxes.
  let nearest: Bounds | undefined;
  let distance = Infinity;
  for (const row of bounds) {
    const dx = point.x - row.cx, dz = point.z - row.cz;
    const squared = dx * dx + dz * dz;
    if (squared < distance) {
      nearest = row;
      distance = squared;
    }
  }
  return nearest;
}

export function capacityIndex(report: SkillCapacityResult): EraIndex[] {
  const progress = report.skill_capacity;
  return eras.map(era => {
    const eligible = isEraEligible(era, progress.dlc2);
    const bounds = eligible ? report.map_calibration.regions.filter(row => row.era === era.name) : [];
    const regions = new Map<RegionKey, Region>(bounds.map(row => [
      row.id, {key: row.id, name: row.name, bounds: row, targets: []},
    ]));
    if (eligible) {
      for (const row of progress.regions.filter(row => row.era === era.name)) {
        const region = regions.get(row.id) ?? {key: row.id, name: row.name, targets: []};
        regions.set(row.id, region);
        for (const entry of row.rewards) {
          region.targets.push({
            key: `exploration:${row.id}:${entry.tier}`, kind: "exploration", source: "exploration",
            region: row.id, level: row.level, tier: entry.tier, reward: entry.reward, completed: entry.claimed,
          });
        }
      }
      for (const point of progress.map_points.filter(point => point.era === era.name)) {
        const stage = stages.get(point.object_id);
        const nearby = pointRegion(point, bounds);
        const region: Region | undefined = stage?.era === era.folder
          ? {key: `stage:${point.object_id}`, name: stage.name, targets: []}
          : nearby && regions.get(nearby.id);
        if (!region) continue;
        regions.set(region.key, region);
        const source = kindToSource.get(point.kind);
        region.targets.push({
          key: `point:${point.object_id}`, kind: "point", point, reward: point,
          region: region.key, source: source && source !== "exploration" ? source : "other", completed: point.opened,
        });
      }
    }
    const groups = [...regions.values()];
    const targets = groups.flatMap(region => region.targets);
    const missing = targets.filter(target => !target.completed).length;
    return {era, eligible, regions: groups, targets, missing, completed: targets.length - missing};
  });
}

export function firstMissingEra(index: EraIndex[]): Era {
  return index.find(entry => entry.eligible && entry.missing)?.era ?? eras[0];
}

export const sourceGroup = (target: Target) => `${target.region}:${target.source}`;
export const project = (surface: Surface, x: number, z: number) => ({
  x: (x - surface.fit.x0) * surface.fit.s,
  y: (z - surface.fit.z0) * surface.fit.s,
});

type ShopOffer = Report["shops"][number];
export type ShopPlaythrough = 1 | 2 | 3 | 4;
export type ShopItem = Pick<ShopOffer, "category" | "item_type" | "bought"> & {
  playthrough: ShopPlaythrough;
  limit: number | null;
};

export function shopPlaythrough({group, price}: Pick<ShopOffer, "group" | "price">): ShopPlaythrough {
  if (group === 2) return 4;
  if (group === 0 && price === 2) return 2;
  if (group === 0 && price === 4) return 3;
  return 1;
}

export function shopItems(offers: Report["shops"]): ShopItem[] {
  const items = new Map<string, ShopItem>();
  for (const {group, price, category, item_type, bought, remaining} of offers) {
    if (!(group === 1 || ((group === 0 || group === 2) && item_type === "note") || bought > 0)) continue;
    const playthrough = shopPlaythrough({group, price});
    const key = `${playthrough}:${category}:${item_type}`;
    const item = items.get(key) ?? {playthrough, category, item_type, bought: 0, limit: 0};
    item.bought += bought;
    // The save report exposes the native stock remainder rather than the catalog limit.
    item.limit = remaining === null || item.limit === null ? null : item.limit + bought + remaining;
    items.set(key, item);
  }
  return [...items.values()].sort((a, b) => a.playthrough - b.playthrough);
}

export function sudamaScope(shops: ShopItem[], playthrough: string, missingOnly: boolean) {
  const scoped = shops.filter(shop => !playthrough || String(shop.playthrough) === playthrough);
  const missing = scoped.filter(shop => shop.limit !== null && shop.bought < shop.limit).length;
  const visible = missingOnly ? scoped.filter(shop => shop.limit === null || shop.bought < shop.limit) : scoped;
  return {missing, total: scoped.length, visible};
}
