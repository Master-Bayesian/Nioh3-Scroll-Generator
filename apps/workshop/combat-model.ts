import type {
  Attack, ComparisonRequest, CombatItem, CombatMenu, CombatRecipe, CombatReport, Move, Objective, WeaponClass,
} from "../../packages/contracts/combat";
import type { ReadStatus } from "./ReadFeedback";

export const familyNames = ["刀","忍刀","双刀","忍双刀","枪","斧","锁镰","大太刀","旋棍","手斧","薙刀镰","机关棍","手甲","手甲钩","盾矛","忍盾矛"];
export const objectives:Record<Objective,string> = { window:"同击数伤害", opening:"前六击伤害", duration:"整条精力总伤害" };
const moveNames:Record<Move["kind"],string> = {skill:"武技",variant:"衍生武技",hell:"地狱武技",heavy:"强攻击",quick:"速攻击",other:"其他攻击"};
export function moveName(a:Move) {
  const name = a.name.replace(/\^[0-9a-z]+~[^~]*~/gi,"").trim();
  const localized = /[\u3400-\u9fff]/u.test(name) && !/dummy/i.test(name);
  return (localized ? name : moveNames[a.kind]) + (a.air?" · 空中":"") + (a.enabled?"":" · 未启用");
}
export function indexLabel(a:Move) {
  return moveName(a) + " · 动作 " + (a.index+1) + " · " + a.hits.length + " 个命中点";
}
export function firstAttack(f:WeaponClass, menu:CombatMenu):Attack {
  if (f.family===2&&menu.water) return {kind:"water"};
  const a=f.actions.find(x=>x.enabled&&!x.air&&x.kind==="quick"&&x.hits.some(h=>!h.unarmed)) ??
    f.actions.find(x=>x.enabled&&x.hits.some(h=>!h.unarmed)) ?? f.actions[0];
  const h=a.hits.find(x=>!x.unarmed)??a.hits[0];
  return {kind:"direct",action:a.index,contact:h.ordinal};
}
export function initial(menu:CombatMenu):ComparisonRequest|null {
  const possible=menu.families.filter(x=>x.weapons.length);
  const f=possible.find(x=>x.family===2 && menu.water) ??
    possible.find(x=>x.weapons.some(w=>menu.active.slice(x.style*11,x.style*11+2).includes(w.row))) ?? possible[0];
  return f ? {mode:"search",family:f.family,attack:firstAttack(f,menu),prior:0,freeze_cores:false,different_cores:false,
    keep_worn:false,cap:null,weapon:null} : null;
}
function requireValue(value:unknown):asserts value {
  if (!value) throw Error("INVALID_LOADOUT_RESULT");
}
export function checkMenu(menu:CombatMenu){
  requireValue(menu.kind==="menu" && menu.active.length===30 && menu.families.length===16);
  const rows=new Set<number>();
  for (const [i,f] of menu.families.entries()) {
    requireValue(f.family===i && f.actions.length>0 && f.actions.every(a=>a.hits.length));
    requireValue(new Set(f.routes.map(r=>r.start)).size===f.routes.length);
    for(const r of f.routes){
      requireValue(f.actions.some(a=>a.index===r.action) && (r.paid||r.templates<=6));
    }
    for(const w of f.weapons) {
      requireValue(w.row<menu.admitted && !rows.has(w.row));
      rows.add(w.row);
    }
  }
}
export function metric(recipe:CombatRecipe,objective:Objective) {
  switch(objective) {
    case "window": return recipe.window;
    case "opening": return recipe.six;
    case "duration": return recipe.total;
  }
}
export function delta(value:number,base:number) {
  return base>0 ? (value>base?"+":"") + ((value/base-1)*100).toFixed(2)+"%" : "—";
}
export function same(a:CombatItem|null,b:CombatItem|null) {return a?.row===b?.row;}
export function rowSlots(page:number) {
  return [...Array.from({length:11},(_,i)=>page*11+i),22,23];
}
export function checkReport(menu:CombatMenu,request:ComparisonRequest,r:CombatReport) {
  const f=menu.families[request.family], spec=request.attack;
  const route=spec.kind==="series"?f.routes.find(x=>x.start===spec.start):undefined;
  if (spec.kind==="series") requireValue(route?.enabled && spec.start===r.route && !request.prior);
  else requireValue(r.route===null);
  if (spec.kind==="water") requireValue(menu.water&&f.family===2);
  requireValue(r.kind==="result" && r.family===f.family && r.style===f.style && r.prior===request.prior);
  const expected=spec.kind==="water"?["opening","window","duration"]:route?.paid?["window","duration"]:["opening"];
  requireValue(r.goals.length===expected.length && r.evaluated>0 && r.slots.length===13);
  requireValue(expected.every(k=>r.goals.some(g=>g.goal===k)));
  requireValue(r.coverage!=="exact"||(r.volume===String(r.evaluated)&&r.skipped===0&&menu.excluded===0));
  const base=r.recipes[r.base],held=r.hand+r.style*11;
  requireValue(base && base.gear[held] && base.changes===0);
  const ids=(x:CombatItem|null)=>x?.row??null;
  const eligible=new Set(rowSlots(r.style));
  requireValue(r.changed_weapon===(ids(base.gear[held])!==menu.active[held]));
  for (const p of r.recipes) {
    requireValue(p.gear.length===30 && p.split.length===p.hits && p.hits>0);
    if (spec.kind==="water") {
      requireValue(p.phases.length*2===p.hits && p.phases[0]?.phase===0 &&
        p.phases[p.phases.length-1]?.phase===9 && p.phases.every(step=>step.phase<=9&&step.contacts===undefined));
    } else if (route?.paid) {
      requireValue(p.phases[0]?.phase===0 && p.phases.length<=2048);
      let count=0,ticks=0;
      for (const step of p.phases) {
        requireValue(step.contacts!==undefined && step.ticks!==undefined && step.carry!==undefined && step.carry<step.ticks);
        count+=step.contacts;ticks+=step.ticks;
      }
      requireValue(count===p.hits && ticks<=20000);
    } else requireValue(p.phases.length===0 && p.hits===(route?.templates??1));
    for(const [n,step] of p.phases.entries()){
      requireValue(step.before===(n?p.phases[n-1].after:p.ki) && step.cost>0 && step.before>step.after);
    }
    if(route) requireValue(p.ending===0&&p.split.every(h=>h[2]===0));
    const sum=(n:number)=>p.split.slice(0,n).reduce((s,[a,b])=>s+a+b,0);
    requireValue(sum(1)===p.first && sum(6)===p.six && sum(p.hits)===p.total);
    requireValue(p.window===(p.hits<base.hits?0:sum(base.hits)));
    requireValue(p.changes===p.gear.filter((item,i)=>!same(item,base.gear[i])).length);
    requireValue(f.weapons.some(w=>same(w,p.gear[held])) && (request.weapon===null||ids(p.gear[held])===request.weapon));
    for(const [i,q] of p.gear.entries()){
      if(i!==held)requireValue(ids(base.gear[i])===menu.active[i]);
      if(!eligible.has(i)||(request.freeze_cores&&i>=22)||(request.keep_worn&&i<22&&base.gear[i])){
        requireValue(same(q,base.gear[i]));
      }
      if(q) {
        requireValue(q.row<menu.admitted && (request.cap===null || q.plus<=request.cap || same(q,base.gear[i])));
      } else requireValue(base.gear[i]===null);
    }
    for(const a of [p.gear.slice(0,11),p.gear.slice(11,22),p.gear.slice(22)]) {
      const rows=a.flatMap(q=>q ? [q.row] : []);
      requireValue(new Set(rows).size===rows.length);
    }
    if(request.different_cores){
      for(const i of [22,23]){
        const core=p.gear[i];
        if(core&&!same(core,base.gear[i]))requireValue(!p.gear.some((x,j)=>j>=22&&i!==j&&x?.item===core.item));
      }
    }
    requireValue(p.reduction || p.without_reduction===null);
    for(const s of p.sets){
      requireValue(s.foreign || s.reduced===p.reduction);
      requireValue(s.positions.length>=s.count && s.plus<=s.count && s.positions.every(i=>p.gear[i]?.marker===s.marker));
      requireValue(s.tiers.every(t=>t.count<=(t.plus?s.plus:s.count)+Number(s.reduced)));
    }
  }
  for(const goal of r.goals) {
    const best=r.recipes[goal.best], minimal=r.recipes[goal.minimal], page=r.recipes[goal.same_gear], cores=r.recipes[goal.same_cores];
    const retained=r.recipes[goal.same_sets];
    requireValue(best && minimal && page && cores && retained && metric(best,goal.goal)>=metric(base,goal.goal));
    requireValue([minimal,page,cores,retained].every(p=>metric(best,goal.goal)>=metric(p,goal.goal)));
    requireValue(metric(retained,goal.goal)>=metric(base,goal.goal));
    for(const set of base.sets.filter(s=>!s.foreign&&s.tiers.length)){
      const candidate=retained.sets.find(x=>!x.foreign&&x.marker===set.marker);
      requireValue(candidate && set.tiers.every(a=>candidate.tiers.some(b=>
        a.group===b.group&&a.count===b.count&&a.plus===b.plus)));
    }
    requireValue(metric(minimal,goal.goal)*100>=metric(best,goal.goal)*99 && minimal.changes<=best.changes);
    requireValue(page.gear.slice(0,22).every((v,i)=>same(v,base.gear[i])));
    requireValue(cores.gear.slice(22).every((v,i)=>same(v,base.gear[i+22])));
  }
}

export type Run = {menu:CombatMenu; query:ComparisonRequest};
export type PreviewState =
  | {phase:"reading"} | {phase:"unavailable"; menu:CombatMenu} | {phase:"failed"; status:ReadStatus}
  | ({phase:"searching"|"editing"}&Run)
  | ({phase:"rejected"; status:ReadStatus}&Run)
  | ({phase:"ready"; result:CombatReport}&Run);
export type Event =
  | {type:"read"; menu:CombatMenu} | {type:"error"; status:ReadStatus}
  | {type:"edit"; query:ComparisonRequest} | {type:"run"}
  | {type:"finish"; result:CombatReport};
export function transition(s:PreviewState,e:Event):PreviewState {
  switch(e.type){
    case "read": {
      if(s.phase!=="reading")return s;
      const query=initial(e.menu);
      return query?{phase:"searching",menu:e.menu,query}:{phase:"unavailable",menu:e.menu};
    }
    case "error":
      if(s.phase==="reading")return {phase:"failed",status:e.status};
      if(s.phase==="searching")return {phase:"rejected",status:e.status,menu:s.menu,query:s.query};
      return s;
    case "edit":
      return "query" in s&&s.phase!=="searching"?{phase:"editing",menu:s.menu,query:e.query}:s;
    case "run":
      return s.phase==="editing"||s.phase==="rejected"?{phase:"searching",menu:s.menu,query:s.query}:s;
    case "finish":
      return s.phase==="searching"?{phase:"ready",menu:s.menu,query:s.query,result:e.result}:s;
  }
}
