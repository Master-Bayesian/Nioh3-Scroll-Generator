import { strict as assert } from "node:assert";
import { test } from "node:test";
import { contacts, modifiers, search, positions, goals } from "../../workshop/water-search";
import type { WaterItem, WaterPool } from "../../../packages/contracts/loadout";

test("Ordinary paid Water Sword reproduces the four PC 3.1.1.0 reference contact counts", () => {
  for (const [melee, arts, expected] of [[0,0,36],[125,0,40],[0,50,38],[125,50,44]]) {
    const {factor} = modifiers(new Map([[0x30a6,melee],[0x0bf9,arts],[0x0fb2,36]]));
    assert.equal(contacts(factor),expected);
  }
  assert.equal(modifiers(new Map([[0x0bf9,990]])).factor,Math.fround(0.1));
});

function fixture() {
  const row = (mask: number, group=0, value=0): WaterItem => ({
    mask, item:42, level:190, plus:80, enhanced:false, lines:[{id:42,group,value}],
  });
  const pool: WaterPool = {
    held:8, scrolls:0, current:Array(30).fill(null),
    rows:[row(3,0xaf2c,100),row(3,0x0bf9,180),row(1,0xaf2c,900),row(6144,0xaf2c,400),
      row(6144,0xaf2c,20),row(6144),row(768,0xeb7a,60),row(768)],
  };
  pool.current[0]=0;
  pool.current[11]=2;
  pool.current[24]=3;
  return pool;
}
test("Fixed page, reserved Yin, hand normalization, stowed weapon and resolved item identity", async () => {
  const pool = fixture();
  const before = structuredClone(pool);
  const result = await search(pool,null,()=>false);
  assert(result);
  assert.equal(result.hand,0);
  assert.equal(result.choices.伤害词条优先.picks[1],0);
  assert.equal(result.choices.节省精力优先.picks[1],1);
  assert.equal(result.choices.伤害词条优先.arts,520);
  for (const goal of goals) {
    const recommendation = result.choices[goal];
    const damage = result.choices.伤害词条优先;
    assert(result.choices.节省精力优先.factor <= recommendation.factor);
    assert(damage.arts + damage.melee >= recommendation.arts + recommendation.melee);
    const picks: WaterPool['current'] = result.choices[goal].picks;
    const chosen: number[] = positions.map(pos => picks[pos]).filter(id=>id!==null);
    assert.equal(new Set(chosen).size,chosen.length);
    assert(!chosen.includes(3));
    assert.deepEqual(picks.slice(24),pool.current.slice(24));
    assert.deepEqual(picks.slice(11,22),pool.current.slice(11,22));
  }
  assert.deepEqual(pool,before);
  assert.equal((await search(pool,0,()=>false))?.choices.节省精力优先.picks[1],0);
  assert.equal(await search(pool,null,()=>true),null);
  await assert.rejects(search(pool,2,()=>false),/NO_DUAL/);
});
