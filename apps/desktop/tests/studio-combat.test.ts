import { strict as assert } from "node:assert";
import { test } from "node:test";
import type { CombatItem, CombatMenu, CombatRecipe, CombatReport } from "../../../packages/contracts/combat";
import {
  checkMenu,checkReport,initial,transition,moveName,type PreviewState,delta,metric,
} from "../../workshop/combat-model";

const item=(row:number):CombatItem=>({row,position:row,item:row+1,level:180,plus:30,upgraded:false,marker:0,reducer:false});
function sample(){
  const gear:(CombatItem|null)[]=Array.from({length:30},(_,i)=>i===1?null:item(i));
  const menu:CombatMenu={kind:"menu",held:34,scrolls:2,admitted:36,ambiguous:0,excluded:0,tails:3,other:0,
    water:true,upgrade:true,active:gear.map(x=>x?.row??null),
    families:Array.from({length:16},(_,family)=>({family,style:0,routes:[],weapons:family===2?[item(1)]:[],
      actions:[{index:18,name:"",kind:"quick",enabled:true,air:false,hits:[{ordinal:1,frame:45,unarmed:false}]}]}))};
  gear[1]=item(1);
  const base:CombatRecipe={gear,sets:[],reduction:false,without_reduction:null,hp:2500,ki:1200,attack:4000,defense:2000,agility:50,weight:20,capacity:45,
    hand:1,changes:0,versatile:true,core:200,ending:0,phases:[],
    first:10,six:10,hits:1,total:10,window:10,split:[[9,1,0]]};
  const report:CombatReport={kind:"result",route:null,family:2,style:0,hand:1,changed_weapon:true,defense:2636,prior:0,base:0,
    action:18,contact:1,
    goals:[{goal:"opening",best:0,same_cores:0,same_gear:0,minimal:0,same_sets:0}],
    recipes:[base],coverage:"exact",volume:"123456789123456789",
    proof:{method:"mask_dp_v1",scored:"96",equivalent:"4",dominated:"0",pruned:"123456789123456689",diagrams:2,nodes:10,branches:"180"},
    slots:Array(13).fill(25)};
  return {menu,report,base};
}

test("A verified report belongs to the exact snapshot, hand and goal",()=>{
  const {menu,report,base}=sample();
  checkMenu(menu);const q=initial(menu);assert.ok(q);
  checkReport(menu,q,report);
  assert.equal(metric(base,"window"),10);
  assert.equal(delta(105126,105126),"0.00%");
  assert.equal(delta(129014,105126),"+22.72%");
  assert.throws(()=>checkReport(menu,{...q,family:3},report));
  assert.throws(()=>checkReport(menu,q,{...report,changed_weapon:false}));
  assert.throws(()=>checkReport(menu,q,{...report,hand:0}));
});

test("Frozen Yin, the other page, duplicate physical items and false totals are rejected",()=>{
  for (const fault of ["yin","foreign","alias","split","threshold","window","core"]) {
    const {menu,report,base}=sample();
    const q=initial(menu);assert.ok(q);
    const p=structuredClone(base);
    report.recipes.push(p);
    if (fault==="yin"){p.gear[24]=item(31);p.changes=1;}
    if (fault==="foreign"){p.gear[12]=item(32);p.changes=1;}
    if (fault==="alias"){p.gear[9]=item(8);p.changes=1;}
    if (fault==="split")p.split[0][0]=12;
    if (fault==="window")p.window=77;
    if (fault==="core"){p.gear[22]=item(33);p.changes=1;q.freeze_cores=true;}
    if (fault==="threshold"){
      p.sets.push({marker:0,positions:[3,4,5,6,7],foreign:false,count:5,reduced:true,plus:0,
        tiers:[{count:7,plus:false,group:12,without:null}]});
    }
    assert.throws(()=>checkReport(menu,q,report),/INVALID_LOADOUT_RESULT/,fault);
  }
});

test("A non-dual family without a paid route is still available; choices cannot overlap",()=>{
  const {menu}=sample();
  menu.families[2].weapons=[];
  menu.families[0].weapons.push(item(0));
  checkMenu(menu);const q=initial(menu);
  assert.deepEqual(q?.attack,{kind:"direct",action:18,contact:1});
  menu.families[1].weapons.push(item(0));
  assert.throws(()=>checkMenu(menu));
  menu.families[1].weapons=[];menu.families[0].weapons=[];
  assert.equal(initial(menu),null);
  assert.equal(transition({phase:"reading"},{type:"read",menu}).phase,"unavailable");
});

test("Editing discards the old preview and no late completion can finish an edited query",()=>{
  const {menu,report}=sample();
  const q=initial(menu);assert.ok(q);
  const begin:PreviewState={phase:"reading"};
  const search=transition(begin,{type:"read",menu});
  assert.equal(search.phase,"searching");
  assert.equal(transition(search,{type:"edit",query:q}),search);
  const shown=transition(search,{type:"finish",result:report});
  assert.equal(shown.phase,"ready");
  const edited=transition(shown,{type:"edit",query:{...q,prior:2}});
  assert.equal(edited.phase,"editing");assert.ok(!("result" in edited));
  assert.equal(transition(edited,{type:"finish",result:report}),edited);
  const run=transition(edited,{type:"run"});
  const fail=transition(run,{type:"error",status:{stage:"search",code:"LOADOUT_OPT_ACTION",reason:"Unavailable"}});
  assert.equal(fail.phase,"rejected");
  assert.equal(transition(fail,{type:"run"}).phase,"searching");
});

test("An unnamed ordinary swing never shows the null skill label",()=>{
  const x=sample().menu.families[1].actions[0];
  assert.equal(moveName({...x,name:"SKILL NAME DUMMY"}),"速攻击");
  assert.equal(moveName({...x,name:"水形剑"}),"水形剑");
});

test("Tier-preserving plans must keep the exact reward, side, threshold and grade",()=>{
  for (const fault of ["grade","key","missing","coverage","goal","reduction"]){
    const {menu,report,base}=sample();
    const q=initial(menu);assert.ok(q);
    for(const i of [4,5]){
      const v=base.gear[i];assert.ok(v);v.marker=17;v.upgraded=true;
    }
    base.sets=[{marker:17,positions:[4,5],count:2,plus:2,reduced:false,foreign:false,
      tiers:[{count:2,plus:true,group:99,without:null}]}];
    const retained=structuredClone(base);report.recipes.push(retained);
    report.goals[0].same_sets=1;
    checkReport(menu,q,report);
    if(fault==="grade")retained.sets[0].tiers[0].plus=false;
    if(fault==="key")retained.sets[0].tiers[0].group=23;
    if(fault==="missing")retained.sets=[];
    if(fault==="coverage")report.coverage="restricted";
    if(fault==="goal")report.goals[0].goal="duration";
    if(fault==="reduction")retained.sets[0].reduced=true;
    assert.throws(()=>checkReport(menu,q,report),/INVALID_LOADOUT_RESULT/,fault);
  }
});

test("A missing branch, a mismatched hit or an unavailable paid route cannot be displayed",()=>{
  for(const fault of ["lost","rounded","number","leading","overflow","omitted","unknown","action","contact","method","missing","paid"]){
    const {menu,report}=sample();
    const q=initial(menu);assert.ok(q);
    assert.deepEqual(q.attack,{kind:"direct",action:18,contact:1});
    checkReport(menu,q,report);
    if(fault==="lost")report.proof.equivalent="3";
    if(fault==="rounded")report.volume=String(Number(report.volume));
    if(fault==="number")Object.assign(report.proof,{pruned:1});
    if(fault==="leading")report.proof.scored="096";
    if(fault==="overflow")report.proof.pruned=(1n<<128n).toString();
    if(fault==="omitted")menu.excluded=1;
    if(fault==="unknown")menu.ambiguous=1;
    if(fault==="action")report.action=17;
    if(fault==="contact")report.contact=0;
    if(fault==="method")Object.assign(report.proof,{method:"local"});
    if(fault==="missing")Object.assign(report,{proof:undefined});
    if(fault==="paid"){
      menu.families[2].routes=[{start:25238,action:18,paid:true,templates:20,enabled:true}];
      assert.throws(()=>checkMenu(menu));
      q.attack={kind:"series",start:25238};report.route=25238;report.action=report.contact=null;
    }
    assert.throws(()=>checkReport(menu,q,report),/INVALID_LOADOUT_RESULT/,fault);
    if(menu.ambiguous||menu.excluded){report.coverage="restricted";checkReport(menu,q,report);}
  }
});

test("Fixed templates use every contact with no fabricated debit",()=>{
  const {menu,report,base}=sample();
  const q=initial(menu); assert.ok(q);
  const route={start:25036,action:18,paid:false,enabled:true,templates:2};
  menu.families[2].routes=[route];
  q.attack={kind:"series",start:route.start};
  report.route=route.start;report.action=report.contact=null;
  report.goals=report.goals.filter(x=>x.goal==="opening");
  Object.assign(base,{ending:0,hits:2,total:20,six:20,window:20,phases:[],split:[[9,1,0],[10,0,0]]});
  checkMenu(menu);checkReport(menu,q,report);
  route.templates=3;
  assert.throws(()=>checkReport(menu,q,report));
  menu.families[2].routes.push({...route});
  assert.throws(()=>checkMenu(menu));
});

test("Incoming core types can be constrained independently of physical identity",()=>{
  for(const target of [22,25]){
    const {menu,report,base}=sample();
    const q=initial(menu); assert.ok(q);
    const r=structuredClone(base);
    r.gear[23]={...item(34),item:target+1};
    r.changes=1;
    report.recipes.push(r);
    checkReport(menu,q,report);
    q.different_cores=true;
    assert.throws(()=>checkReport(menu,q,report));
    r.gear[23].item=339;
    checkReport(menu,q,report);
    const slot=base.gear[23];
    assert.ok(slot);
    slot.item=target+1;
    checkReport(menu,q,report);
  }
});

test("A hand switch needs no physical changes and a Yang-only result keeps the original hand",()=>{
  const {menu,report,base}=sample();
  const q=initial(menu);assert.ok(q);
  const left=structuredClone(base);
  left.hand=0;
  report.recipes.push(left);
  report.goals[0].best=1;
  assert.throws(()=>checkReport(menu,q,report));
  menu.families[2].weapons.push(item(0));
  checkReport(menu,q,report);
  assert.throws(()=>checkReport(menu,{...q,weapon:1},report));
  report.goals[0].same_gear=1;
  assert.throws(()=>checkReport(menu,q,report));
});
test("Removal changes one position, is subject to locks, and cannot remove the attacking hand",()=>{
  const {menu,report,base}=sample();
  const q=initial(menu);assert.ok(q);
  const lighter=structuredClone(base);
  lighter.gear[3]=null;lighter.changes=1;
  report.recipes.push(lighter);
  report.goals[0].same_cores=1;
  checkReport(menu,q,report);
  assert.throws(()=>checkReport(menu,{...q,keep_worn:true},report));
  lighter.gear[3]=base.gear[3];lighter.gear[1]=null;
  assert.throws(()=>checkReport(menu,q,report));
});
