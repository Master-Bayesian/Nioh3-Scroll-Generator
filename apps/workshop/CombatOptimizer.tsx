import React,{useEffect,useMemo,useReducer,useRef,useState} from "react";
import type {
  Attack,CombatItem,CombatRecipe,CombatReport,CombatRequest,CombatRoute,CombatSet,ComparisonRequest,Leaders,
  Metrics,Move,Objective,WeaponClass,
} from "../../packages/contracts/combat";
import { saveObserver } from "./save-workspace";
import { bonusSets, rewardGroups, slotLabels } from "./loadout-model";
import { itemCatalog } from "./equipment-facets";
import { ReadFeedback, readStatus } from "./ReadFeedback";
import { WaterOptimizer } from "./WaterOptimizer";
import { checkMenu,checkReport,delta,familyNames,firstAttack,indexLabel,metric,moveName,
  objectives,rowSlots,same,transition,type PreviewState,type Run } from "./combat-model";
import "./combat.css";

type Props={saveId:string;snapshot:string;level:number;close:()=>void};
const number=(x:number)=>x.toLocaleString("zh-CN");
function title(q:CombatItem|null) {return q ? itemCatalog[q.item]?.[0]||"未收录物品" : "空位";}
function stats(q:CombatItem) {return q.level+" 级"+(q.plus?" ＋"+q.plus:"");}
function itemName(q:CombatItem) {return title(q)+" · "+stats(q);}
function setName(k:number) {return bonusSets[k]?.["zh-CN"] || "组合效果";}
function slot(i:number) {return i<22 ? slotLabels[i%11] : i<24?"阳座 "+(i-21):"阴座 "+(i-23);}
function reward(id:number) {
  const name=rewardGroups[id]?.["zh-CN"];
  return name?.replace(/\^09~BUFF~\{[^}]*\}\^09~~/g,"增益")
    .replace(/\^09~DEBUFF~\{[^}]*\}\^09~~/g,"异常")
    .replace(/\{[0-9]*\}/g,"指定条件").trim() || "组合附加效果";
}

function selected(f:WeaponClass,x:Attack) {return x.kind==="direct" ? f.actions.find(a=>a.index===x.action) : undefined;}
function routeName(f:WeaponClass,s:CombatRoute) {
  const a=f.actions.find(a=>a.index===s.action)!;
  const name=moveName(a);
  return name+" · "+(s.paid?"连续技":s.templates+" 击")+(s.enabled||!a.enabled?"":" · 未启用");
}
function actionTitle(f:WeaponClass,x:Attack,upgrade:boolean) {
  if(x.kind==="series")return routeName(f,f.routes.find(s=>s.start===x.start)!);
  const a=selected(f,x);
  if(x.kind==="water")return "水形剑"+(upgrade?" · 含贰段":"")+" · 持续至收招";
  return a?moveName(a)+" · 动作 "+(a.index+1)+" · 命中点 "+(x.contact+1):"单次命中";
}

function Filters({run,edit,submit,busy,ready}:{run:Run;edit:(q:ComparisonRequest)=>void;submit:()=>void;busy:boolean;ready:boolean}){
  const {menu,query:q}=run;
  const f=menu.families[q.family];
  const a=selected(f,q.attack);
  const [filter,search]=useState("");
  const list=useMemo(()=>f.actions.filter(x=>indexLabel(x).includes(filter.trim())),[f,filter]);
  const water=f.family===2&&menu.water;
  const attack=q.attack;
  const activeRoute=attack.kind==="series"?f.routes.find(x=>x.start===attack.start):undefined;
  const first=f.routes.find(r=>r.enabled);
  const set=(patch:Partial<ComparisonRequest>)=>edit({...q,...patch});
  function pick(next:Move){
    const h=next.hits.find(x=>!x.unarmed)??next.hits[0];
    set({attack:{kind:"direct",action:next.index,contact:h.ordinal}});
  }
  return <div className="co-options">
    <fieldset disabled={busy}>
      <legend>比较目标</legend>
      <label>武器种类
        <select value={q.family} aria-label="武器种类" onChange={e=>{
          const family=Number(e.target.value);
          search("");set({family,weapon:null,attack:firstAttack(menu.families[family],menu)});
        }}>
          {menu.families.map(x=><option key={x.family} disabled={!x.weapons.length} value={x.family}>
            {x.style===0?"武士":"忍者"} · {familyNames[x.family]}（{x.weapons.length}）
          </option>)}
        </select>
      </label>
      <label>主用武器
        <select value={q.weapon??""} aria-label="主用武器" onChange={e=>set({weapon:e.target.value===""?null:Number(e.target.value)})}>
          <option value="">自动比较全部{familyNames[q.family]}</option>
          {f.weapons.map(w=><option value={w.row} key={w.row}>{itemName(w)} · 第 {w.position+1} 件</option>)}
        </select>
      </label>
      {(water||f.routes.length>0)&&<div className="co-tabs co-modes">
        {water&&<button type="button" aria-pressed={attack.kind==="water"} onClick={()=>set({attack:{kind:"water"}})}>水形剑全程</button>}
        {!!f.routes.length&&<button type="button" aria-pressed={!!activeRoute} disabled={!first}
          onClick={()=>first&&set({attack:{kind:"series",start:first.start},prior:0})}>多段招式</button>}
        <button type="button" aria-pressed={!!a} onClick={()=>pick(f.actions.find(x=>x.enabled&&!!x.name)??f.actions[0])}>单次命中</button>
      </div>}
      {f.routes.length>0&&!first&&<small>本类多段招式尚未启用。</small>}
      {activeRoute&&<>
        <label>多段招式
          <select aria-label="选择多段招式" value={activeRoute.start} onChange={e=>set({attack:{kind:"series",start:Number(e.target.value)},prior:0})}>
            {f.routes.map(s=><option key={s.start} value={s.start} disabled={!s.enabled}>{routeName(f,s)}</option>)}
          </select>
        </label>
        <small>{activeRoute.paid?"按指定节奏逐次扣精，计算到招式结束。":"按指定顺序结算全部命中点，不推算耗精。"}此模式不预叠或追加多才多艺层数。</small>
      </>}
      {a && q.attack.kind==="direct"&&<>
        <label>筛选招式
          <input type="search" value={filter} placeholder="招式名或动作序号" onChange={e=>search(e.target.value)}/>
        </label>
        <label>动作{filter&&" · 匹配 "+list.length+" 项"}
          <select aria-label="动作" value={a.index} onChange={e=>{const next=f.actions.find(x=>x.index===Number(e.target.value));if(next)pick(next);}}>
            {!list.includes(a)&&<option value={a.index}>已选 · {indexLabel(a)}</option>}
            {list.map(x=><option key={x.index} value={x.index}>{indexLabel(x)}</option>)}
          </select>
        </label>
        <label>命中点
          <select value={q.attack.contact} aria-label="命中点" onChange={e=>set({attack:{kind:"direct",action:a.index,contact:Number(e.target.value)}})}>
            {a.hits.map(h=><option key={h.ordinal} value={h.ordinal}>第 {h.ordinal+1} 点 · 第 {h.frame} 帧{h.unarmed?" · 空手":""}</option>)}
          </select>
        </label>
        <small>只结算选中的一次命中。同名招式的不同动作可能对应不同分支。</small>
        {!a.enabled&&<small className="co-warn">此招式未在技能配置中启用。只比较招式数值，不保证能直接使用。</small>}
        {a.hits.some(x=>x.unarmed&&q.attack.kind==="direct"&&x.ordinal===q.attack.contact)&&<small className="co-warn">空手命中使用固定的 180 级 ＋30 参考值。</small>}
      </>}
      {!activeRoute&&<><label>起手前不同武技数
        <select value={q.prior} aria-label="起手前不同武技数" onChange={e=>set({prior:Number(e.target.value)})}>
          {Array.from({length:10},(_,i)=><option key={i} value={i}>{i===0?"0 · 从零起手":i+" · 假设已触发"}</option>)}
        </select>
      </label>
      <small>只给已具备对应效果的方案叠层。此前武技与本次不同，假设持续时间未结束。</small></>}
    </fieldset>
    <fieldset disabled={busy}>
      <legend>允许替换</legend>
      <label className="co-check"><input type="checkbox" checked={q.freeze_cores} onChange={e=>set({freeze_cores:e.target.checked})}/>保留两枚阳座魂核</label>
      <label className="co-check"><input type="checkbox" checked={q.different_cores} disabled={q.freeze_cores} onChange={e=>set({different_cores:e.target.checked})}/>换入魂核不与其他座位同种</label>
      <label className="co-check"><input type="checkbox" checked={q.keep_worn} onChange={e=>set({keep_worn:e.target.checked})}/>保留对照装备，只补空位</label>
      <label>换入装备和魂核的＋值上限
        <input type="number" min={0} max={65535} step={1} aria-label="换入强化上限" value={q.cap??""} placeholder="不限" onChange={e=>set({cap:e.target.value===""?null:Math.min(65535,Math.max(0,Math.trunc(Number(e.target.value))))})}/>
      </label>
      <small>另一形态和六个阴座始终不动。只读背包和可穿戴绘卷，不搜仓库。</small>
    </fieldset>
    <button type="button" className="primary co-run" onClick={submit} disabled={busy||ready}>{busy?"正在搜索…":ready?"已完成比较":"开始比较"}</button>
    <details className="co-note">
      <summary>读取范围 · 可用 {number(menu.admitted)} 件</summary>
      <div>背包 {number(menu.held)} 件，绘卷 {number(menu.scrolls)} 张。只保留可识别且有对应装备位置的物品。</div>
      {menu.ambiguous>0&&<div>有 {menu.ambiguous} 件仅按当前穿戴位置识别。</div>}
      {menu.excluded>0&&<div>另有 {menu.excluded} 件归属或数据不完整，未参与推荐。</div>}
      {menu.tails>0&&<div>已跳过 {menu.tails} 行空白占位，保留同件装备的其他词条。</div>}
    </details>
  </div>;
}

type Options=Exclude<keyof Leaders,"goal">;
const options:Record<Options,string>={best:"最高伤害",minimal:"少换装备",same_gear:"仅换阳座",same_cores:"保留阳座",same_sets:"保留套装档位"};
const comparison:Record<Options,string>={
  best:"本次搜索中该目标得分最高的方案。",
  minimal:"在本次最高值的 99% 以上，优先选择更换件数少的方案。",
  same_sets:"可更换具体物品，保留对照中本形态已激活的全部套装与恩宠档位。奖励数值可能随装备等级变化。",
  same_gear:"保持对照装备和绘卷，最多更换两枚阳座魂核。",
  same_cores:"保持两枚阳座魂核，比较武器、防具、饰品和绘卷。",
};
function impact(p:Metrics,w:Metrics|null,goal:Objective,single:boolean) {
  if(!w)return "无法单独复算";
  if(goal==="window"&&(!p.window||!w.window))return "可打击数发生变化";
  const key=single?"first":goal==="opening"?"six":goal==="window"?"window":"total";
  const d=p[key]-w[key];
  return !d?"此项不变":(d>0?"增加 ":"减少 ")+number(Math.abs(d));
}
function withoutReduction(p:CombatRecipe,goal:Objective,single:boolean){
  const w=p.without_reduction;
  if(!w)return "该目标无法单独复算";
  if(goal==="window"&&(!p.window||!w.window))return "可达到的击数改变";
  const key=single?"first":goal==="opening"?"six":goal==="window"?"window":"total";
  const d=p[key]-w[key];
  return d ? "伤害"+(d>0?"减少 ":"增加 ")+number(Math.abs(d))+" 点" : "该目标伤害不变";
}
function TierTable({piece,p,goal,single}:{piece:CombatSet;p:CombatRecipe;goal:Objective;single:boolean}){
  const order=[...piece.tiers].sort((a,b)=>b.count-a.count||Number(b.plus)-Number(a.plus));
  const top=order[0];
  return <details className="co-tier" data-set={piece.marker}>
    <summary>
      <b>{setName(piece.marker)}</b>
      <span>{piece.foreign?"另一形态 · ":""}{piece.count} 件{piece.reduced?"（需求 −1）":""}
      {top?" → "+top.count+" 件档"+(top.plus?"＋":""):" · 未达门槛"}</span>
      {top&&<span className="co-tier-name">{reward(top.group)}</span>}
    </summary>
    <div className="co-detail">
      <small>{piece.positions.map(slot).join("、")}{piece.plus>0?" · 加强版 "+piece.plus+" 件":""}</small>
      {order.map((x,i)=><div className="co-factor" key={i}>
        <span>{x.count} 件{x.plus?"＋":""}　{reward(x.group)}</span><b>{impact(p,x.without,goal,single)}</b>
      </div>)}
      {top&&<small>单独撤掉该档奖励后复算当前目标。各档相互影响，差值不能直接相加。</small>}
    </div>
  </details>;
}
function Sets({p,heading,goal,single,style}:{p:CombatRecipe;heading:string;goal:Objective;single:boolean;style:number}){
  const ordered=[...p.sets].sort((a,b)=>Number(a.foreign)-Number(b.foreign)||b.count-a.count||b.tiers.length-a.tiers.length);
  const prominent=ordered.filter(s=>s.count>1 || s.tiers.length>0);
  const rest=ordered.filter(s=>!prominent.includes(s));
  const sources=p.gear.flatMap((v,i)=>v?.reducer&&Math.floor(i/11)===style?[slot(i)+" · "+title(v)]:[]);
  const hasScroll=p.sets.some(s=>!s.foreign&&s.positions.includes(style*11+10));
  return <section className="co-sets">
    <h4>{heading}</h4>
    <div className="co-source">{p.reduction?<><b>组合效果的所需装备数 −1</b><small>{sources.length?sources.join("、"):"已激活"}{sources.length>1?"（仅生效一次）":""}</small>
      <span className="co-impact">单独取消减一后，{withoutReduction(p,goal,single)}</span></>:<span>组合效果所需件数未减少</span>}</div>
    {hasScroll&&<small>已计入本形态的绘卷。</small>}
    {prominent.map((s,i)=><TierTable key={i} piece={s} p={p} goal={goal} single={single}/>)}
    {!prominent.length&&<small>没有已达到的组合档位。</small>}
    {!!rest.length&&<details className="co-other"><summary>未达门槛的单件（{rest.length}）</summary>{rest.map((s,i)=><TierTable key={i} piece={s} p={p} goal={goal} single={single}/>)}</details>}
    {p.versatile||p.core>0?<small className="co-event">{p.versatile?"多才多艺 · 首击 "+p.split[0][2]+" 层"+(single?"":"，末击 "+p.split[p.hits-1][2]+" 层"):"多才多艺未激活"}
      {p.core>0?(p.versatile?"，多艺真髓需叠层后生效。":"，多艺真髓未计入增伤。"):""}</small>:null}
  </section>;
}

function GearCell({item}:{item:CombatItem|null}){
  if(!item)return <span className="co-empty">空位</span>;
  return <><span>{title(item)}</span><small>{stats(item)} · 记录 {item.position+1}</small>
    {!!item.marker&&<small>{setName(item.marker)}{item.upgraded?" ＋":""}</small>}
    {item.reducer&&<small>组合效果所需件数 −1</small>}</>;
}

function Differences({base,p,r}:{base:CombatRecipe;p:CombatRecipe;r:CombatReport}){
  const [showAll,toggle]=useState(false);
  const changed=rowSlots(r.style).filter(i=>!same(base.gear[i],p.gear[i]));
  const paired=p.gear[22]&&p.gear[23]&&p.gear[22].item===p.gear[23].item;
  const shared=p.gear.slice(22,24).some(y=>y&&p.gear.slice(24).some(q=>q?.item===y.item));
  return <section>
    <div className="co-row">
      <h3>更换清单 <span>{changed.length} 件</span></h3>
      <label className="co-check"><input type="checkbox" checked={showAll} onChange={e=>toggle(e.target.checked)}/>显示未更换栏位</label>
    </div>
    {paired&&<p className="co-caution">两个阳座使用背包中同名的两枚魂核，记录不同。{shared?"阴座也有同名魂核。":""}尚未实机确认同名魂核能否同时装备。</p>}
    {shared&&!paired&&<p className="co-caution">阳座与阴座有同种魂核，记录不同。可勾选“换入魂核不与其他座位同种”再比较。</p>}
    {!changed.length&&!showAll?<p>该目标下可以保留对照配装。</p>:
    <table className="co-gear"><thead><tr><th>栏位</th><th>对照</th><th>推荐</th></tr></thead>
      <tbody>{(showAll?rowSlots(r.style):changed).map(i=><tr key={i} data-change={changed.includes(i)}>
        <td>{slot(i)}{i===r.style*11+r.hand&&<small>主用</small>}</td>
        <td><GearCell item={base.gear[i]}/></td><td><GearCell item={p.gear[i]}/></td>
      </tr>)}</tbody>
    </table>}
  </section>;
}
function Trace({base,p}:{base:CombatRecipe;p:CombatRecipe}){
  const left=base.split,right=p.split;
  const water=p.phases.length>0&&p.phases[0].contacts===undefined;
  const pair=(row:number[]|undefined)=>row?number(row[0]+row[1]):"—";
  return <details className="co-checks">
    <summary>逐击核对 · 物理伤害、属性伤害与多才多艺层数</summary>
    <table><thead><tr><th>击次</th><th>对照</th><th>推荐</th><th>物理</th><th>属性</th><th>层数</th>{water&&<th>扣精</th>}</tr></thead>
      <tbody>{Array.from({length:Math.max(left.length,right.length)},(_,i)=>{
        const line=right[i],phase=water?p.phases[Math.floor(i/2)]:undefined;
        return <tr key={i}><td>{i+1}</td><td>{pair(left[i])}</td><td>{pair(line)}</td>
          <td>{line?number(line[0]):"—"}</td><td>{line?number(line[1]):"—"}</td><td>{line?.[2]??"—"}</td>
          {water&&<td>{phase&&i%2===0?phase.cost.toFixed(1):"—"}</td>}
        </tr>;
      })}</tbody>
    </table>
  </details>;
}

function Payments({p}:{p:CombatRecipe}){
  return <details className="co-checks co-payments">
    <summary>推荐方案逐段扣精 · {p.phases.length} 段</summary>
    <p className="co-explain">每段按实际扣除的精力显示。持续扣精和收招时，扣精次数可能与命中次数不同。</p>
    <table><thead><tr><th>段次</th><th>段前精力</th><th>实际扣精</th><th>段后精力</th><th>扣精次数</th><th>命中次数</th></tr></thead>
      <tbody>{p.phases.map((s,i)=><tr key={i}>
        <td>{i+1}</td><td>{s.before.toFixed(1)}</td><td>{(s.before-s.after).toFixed(1)}</td>
        <td>{s.after.toFixed(1)}</td><td>{s.ticks}</td><td>{s.contacts}</td>
      </tr>)}</tbody>
    </table>
  </details>;
}
function Report({run,r}:{run:Run;r:CombatReport}){
  const single=run.query.attack.kind==="direct";
  const series=run.query.attack.kind==="series";
  const fixed=series&&r.goals.length===1;
  const [which,choose]=useState<Objective>(single||fixed?"opening":"window");
  const [option,setOption]=useState<Options>("best");
  const goal=r.goals.find(g=>g.goal===which)??r.goals[0];
  const base=r.recipes[r.base],p=r.recipes[goal[option]],best=r.recipes[goal.best];
  const held=r.hand+r.style*11;
  const v=metric(p,which),b=metric(base,which);
  const gap=metric(best,which)-metric(r.recipes[goal.minimal],which);
  const reached=p.hits>=base.hits;
  const titleText=single?"单次命中":fixed?"连段总伤害":series&&which==="duration"?"全程总伤害":which==="window"?"前 "+base.hits+" 击伤害":objectives[which];
  const lines:[string,keyof Metrics][] = single?[["命中伤害","first"]]:
    [["首击","first"],[Math.min(p.hits,base.hits)<6?"至多六击":"前六击","six"],["前 "+base.hits+" 击","window"],["全程总伤害","total"]];
  const panel:[string, keyof Pick<CombatRecipe,"attack"|"hp"|"ki"|"defense"|"agility">][]=[
    ["攻击力","attack"],["体力","hp"],["精力","ki"],["防御力","defense"],["敏捷值","agility"]];
  const profile=run.menu.families[r.family];
  return <div className="co-results" data-goal={which} data-choice={option}>
    <div className="co-row">
      <h3>{familyNames[r.family]} · {actionTitle(profile,run.query.attack,run.menu.upgrade)}</h3>
      <span className="co-count" data-coverage={r.coverage}>{r.coverage==="exact"?"已穷举":"已比较"} {number(r.evaluated)} 套</span>
    </div>
    <div className="co-sub">对照{r.changed_weapon?"只将"+slot(held)+"换为":"使用当前"}{itemName(base.gear[held]!)}，其余穿戴不变。</div>
    {r.goals.length>1&&<div className="co-tabs co-goals">
      {(["window","opening","duration"] as Objective[]).filter(g=>r.goals.some(x=>x.goal===g)).map(g=>
        <button key={g} type="button" aria-pressed={which===g} onClick={()=>{choose(g);setOption("best");}}>{series&&g==="duration"?"全程总伤害":objectives[g]}</button>)}
    </div>}
    <section className="co-metric">
      <div><span>{titleText}</span><strong>{number(b)}<span aria-hidden="true"> → </span>{number(v)}</strong></div>
      <div className="co-uplift" data-up={v>b}>{delta(v,b)}</div>
    </section>
    <div className="co-tabs co-choices">
      {(Object.keys(options) as Options[]).map(k=><button type="button" key={k} aria-pressed={option===k}
        onClick={()=>setOption(k)}>{options[k]} <span>· {r.recipes[goal[k]].changes} 件</span></button>)}
    </div>
    <p className="co-sub">{comparison[option]}{option==="best"&&best.changes>r.recipes[goal.minimal].changes&&<>
      <button type="button" className="co-link" onClick={()=>setOption("minimal")}>
        少换 {best.changes-r.recipes[goal.minimal].changes} 件，{gap?"只少 "+number(gap)+" 点":"伤害相同"}</button>
    </>}</p>
    {fixed&&<div className="co-columns co-fixed">
      {p.split.map(([x,y],i)=><div key={i}><small>第 {i+1} 击</small>
        <b>{number(x+y)}</b><small>对照 {number(base.split[i][0]+base.split[i][1])}</small></div>)}
    </div>}
    {!single&&!fixed&&<div className="co-columns">
      {lines.map(([label,k])=><div key={k}>
        <small>{label}</small>
        <b>{k==="window"&&!reached?"未打满":number(p[k])}</b>
        <small>对照 {number(base[k])}</small>
      </div>)}
    </div>}
    {!single&&!fixed&&<div className="co-paid"><span>{series?"招式全程":"整条精力"}　{base.hits} 击 → <b>{p.hits} 击</b></span>
      <span>{series?"按指定节奏比较，未计算走位与命中率":reached?p.hits===base.hits?"双方均含收招":"前 "+base.hits+" 击时推荐方案尚未收招":"推荐方案提前收招，不外推剩余伤害"}</span></div>}
    <div className="co-assume">满血、满精起手 · 固定目标防御 {number(r.defense)} · {single?"单次命中":"全部命中，不回精"} · 不预设其他临时增益</div>
    {series&&<p className="co-caution">多段对照按零层计算，未模拟命中后追加的临时增益。</p>}
    <h3>套装与恩宠 <span>展开查看来源和各档影响</span></h3>
    <p className="co-explain">各档按当前目标分别复算。伤害不变可能是触发条件未满足、效果未模拟，或奖励只影响其他属性。</p>
    <div className="co-duo">
      <Sets p={base} heading="对照" goal={which} single={single} style={r.style}/>
      <Sets p={p} heading="推荐" goal={which} single={single} style={r.style}/>
    </div>
    <Differences p={p} r={r} base={base}/>
    <details className="co-checks">
      <summary>角色面板与装备重量</summary>
      <table><thead><tr><th>项目</th><th>对照</th><th>推荐</th></tr></thead><tbody>
        {panel.map(([label,k])=><tr key={k}><td>{label}</td><td>{number(base[k])}</td><td>{number(p[k])}</td></tr>)}
        <tr><td>负重比例</td>{[base,p].map((x,i)=><td key={i}>{x.capacity?(100*x.weight/x.capacity).toFixed(1)+"%":"—"}</td>)}</tr>
      </tbody></table>
    </details>
    {series&&!fixed&&<Payments p={p}/>}
    <Trace base={base} p={p}/>
    <div className="co-foot" role="note">
      {r.coverage==="exact"?"已检查当前限制下全部可选组合。":"本次结果来自有限搜索，未证明全局最优。"}
      {r.skipped>0&&"另有 "+number(r.skipped)+" 套无法结算。"}
      {r.set_seeds>0&&"其中有 "+number(r.set_seeds)+" 套按套装门槛组合后复算。"}
      只计算当前条件能触发的效果。未模拟敌人异常、闪避、化解、外部增益及实战覆盖率。物品来自存档，未验证自然掉落。
    </div>
  </div>;
}

function Progress({state}:{state:"reading"|"searching"}) {
  return <div role="status" className="co-state">
    <div className="co-progress" aria-hidden="true"/>
    <b>{state==="reading"?"正在读取穿戴、背包和本机招式…":"正在比较背包配装…"}</b>
    <small>{state==="reading"?"使用当前已打开的存档":"按套装门槛组合装备，再逐击结算伤害"}</small>
  </div>;
}
function Native({saveId,snapshot,level,close,legacy}:Props&{legacy:()=>void}){
  const dialog=useRef<HTMLDialogElement>(null);
  const [s,dispatch]=useReducer(transition,{phase:"reading"} as PreviewState);
  const busy=s.phase==="reading"||s.phase==="searching";
  useEffect(()=>{
    const el=dialog.current!;
    el.showModal();
    return ()=>el.close();
  },[]);
  useEffect(()=>{
    if(s.phase!=="reading"&&s.phase!=="searching")return;
    let disposed=false;
    const read=async()=>{
      const combat:CombatRequest=s.phase==="reading"?{mode:"menu"}:s.query;
      const result=await saveObserver!.run(()=>window.operations.execute({
        method:"save.loadout_detail",params:{save_id:saveId,snapshot_ref:snapshot,selection:{kind:"active"},combat},
      }));
      if(disposed)return;
      if(!result||!("loadout_detail" in result)||result.loadout_detail.selection?.kind!=="active")
        throw Error("INVALID_LOADOUT_RESULT");
      const reply=result.loadout_detail.combat;
      if(s.phase==="reading"&&reply?.kind==="menu"){
        checkMenu(reply);dispatch({type:"read",menu:reply});return;
      }
      if(s.phase==="searching"&&reply?.kind==="result"){
        checkReport(s.menu,s.query,reply);
        dispatch({type:"finish",result:reply});return;
      }
      throw Error("INVALID_LOADOUT_RESULT");
    };
    void read().catch(error=>{if(!disposed)dispatch({type:"error",status:readStatus(s.phase==="reading"?"optimizer":"search",error)});});
    return ()=>{disposed=true;};
  },[s,saveId,snapshot]);
  const ready=s.phase==="ready";
  return <dialog className="wo-dialog co-dialog" lang="zh-CN" aria-label="装备优化器" ref={dialog} onCancel={close} data-phase={s.phase}>
    <header className="co-header">
      <div><h2>装备优化器</h2>
        <div className="co-sub">当前存档 · {level} 级　只读预览{"menu" in s&&<>　背包 {number(s.menu.held)} 件　绘卷 {s.menu.scrolls} 张</>}</div>
      </div>
      <div className="co-actions"><button type="button" onClick={legacy} disabled={busy}>旧版词条对照</button>
        <button type="button" onClick={close}>关闭</button></div>
    </header>
    {s.phase==="reading"?<Progress state="reading"/>:
      s.phase==="failed"?<div className="co-state"><ReadFeedback status={s.status}/></div>:
      s.phase==="unavailable"?<p className="co-state">背包中未找到可用的近战武器。</p>:
      <div className="co-work">
        <Filters run={s} edit={query=>dispatch({type:"edit",query})} submit={()=>dispatch({type:"run"})} busy={busy} ready={ready}/>
        <div className="co-main" key={s.phase}>
          {s.phase==="searching"?<Progress state="searching"/>:s.phase==="editing"?
            <div className="co-state">比较条件已更改。选择“开始比较”重新计算。</div>:
            s.phase==="rejected"?<ReadFeedback status={s.status}/>:s.phase==="ready"?
            <Report run={s} r={s.result}/>:null}
        </div>
      </div>}
  </dialog>;
}

export function CombatOptimizer(props:Props) {
  const [legacy,show]=useState(false);
  return legacy?<WaterOptimizer {...props} close={()=>show(false)}/>:<Native {...props} legacy={()=>show(true)}/>;
}
