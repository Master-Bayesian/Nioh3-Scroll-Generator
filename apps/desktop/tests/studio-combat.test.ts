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
    changes:0,versatile:true,core:200,ending:1,phases:[0,1,9].map((phase,i)=>({phase,before:1200-600*i,cost:600,after:600-600*i})),
    first:10,six:60,hits:6,total:60,window:60,split:Array.from({length:6},(_,i)=>[9,1,Number(i>0)])};
  const report:CombatReport={kind:"result",route:null,family:2,style:0,hand:1,changed_weapon:true,defense:2636,prior:0,base:0,
    goals:(["window","opening","duration"] as const).map(goal=>({goal,best:0,same_cores:0,same_gear:0,minimal:0,same_sets:0})),
    recipes:[base],coverage:"bounded",volume:"123456789123456789",evaluated:96,skipped:0,set_seeds:18,slots:Array(13).fill(3)};
  return {menu,report,base};
}

test("A verified report belongs to the exact snapshot, hand and goal",()=>{
  const {menu,report,base}=sample();
  checkMenu(menu);const q=initial(menu);assert.ok(q);
  checkReport(menu,q,report);
  assert.equal(metric(base,"window"),60);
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
    if (fault==="split")p.split[1][0]=12;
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
    if(fault==="coverage")report.coverage="exact";
    if(fault==="goal")report.goals[2].goal="opening";
    if(fault==="reduction")retained.sets[0].reduced=true;
    assert.throws(()=>checkReport(menu,q,report),/INVALID_LOADOUT_RESULT/,fault);
  }
});

test("Each neutral series is bound to its class, start, payments and exact ordered impacts",()=>{
  for (const fault of ["mode","balance","contacts","stacks","order","steps","lock","prior","prefix"]) {
    const {menu,report,base}=sample();
    const q=initial(menu); assert.ok(q);
    const route={start:25238,action:18,paid:true,enabled:true,templates:20};
    menu.families[2].routes=[route];
    q.attack={kind:"series",start:25238};
    report.route=25238;
    report.goals=report.goals.filter(x=>x.goal!=="opening");
    base.ending=0;
    for(const h of base.split)h[2]=0;
    base.phases.forEach((x,i)=>Object.assign(x,{contacts:[0,4,2][i],ticks:i+1,carry:0}));
    checkMenu(menu);
    checkReport(menu,q,report);
    if(fault==="mode")report.route=25308;
    if(fault==="balance")base.phases[1].before++;
    if(fault==="contacts")base.phases[0].contacts=2;
    if(fault==="stacks")base.split[1][2]=1;
    if(fault==="order")base.phases[0].phase=1;
    if(fault==="steps")base.phases[1].carry=3;
    if(fault==="lock")route.enabled=false;
    if(fault==="prior")q.prior=1;
    if(fault==="prefix")base.window--;
    assert.throws(()=>checkReport(menu,q,report),/INVALID_LOADOUT_RESULT/,fault);
  }
});

test("Fixed templates use every contact with no fabricated debit",()=>{
  const {menu,report,base}=sample();
  const q=initial(menu); assert.ok(q);
  const route={start:25036,action:18,paid:false,enabled:true,templates:2};
  menu.families[2].routes=[route];
  q.attack={kind:"series",start:route.start};
  report.route=route.start;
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
