// Installed PC3 resources and user files are never opened by this bridge.
export function installLoadoutFixture({locale,scale}) {
  localStorage.removeItem("nioh3-workshop-cached-loadouts-v1");
  localStorage.removeItem("nioh3-workshop-pinned-effects-v1");
  localStorage.removeItem("nioh3-workshop-common-effects-v1");
  localStorage.setItem("nioh3-ui-locale",locale);
  localStorage.setItem("nioh3-font-scale",String(scale));
  const save_id = "fixture", account_id = "fixture-account";
  const selected = {save_id,account_id,path:"fixture-only",save_slot:2,summary_unavailable:"fixture"};
  let generation = 0;
  const currentSha = () => (generation === 0 ? "a" : generation === 1 ? "b" : "c").repeat(64);
  const currentInventory = () => ({
    save_id,
    source_sha256: currentSha(),
    account_id,
    snapshot_id: "snapshot-" + generation,
    entries: [],
    empty_slots: 10,
  });
  const character = {level:200,attributes:[35,40,45,30,20,15,25]};
  const items = [171,202,12297,342,646,null,886,364,1642,2169,54563,457,2190,13901,1028,309,null,1139,217,null,null,null,2669,4639,5397,25807];
  const position = i => items[i] ? "r"+String(items.slice(0,i+1).filter(Boolean).length).padStart(2,"0") : null;
  const styles = ["samurai","ninja"].map((style,i)=>({style,guardian_id:i ? 380 : 37,
    positions:[0,1,13,4,5,6,7,8,9,10,15].map((code,j)=>({code,ref:position(i*11+j)})),
    shortcuts:Array.from({length:16},()=>({item_id:null,count:null}))}));
  const cores = Array.from({length:8},(_,slot)=>({slot,polarity:slot<2?"yang":"yin",ref:position(22+slot)}));
  const records = items.flatMap((item_id,i)=>item_id ? [{
    ref:position(i),item_id,kind:i===10?"scroll":i>=22?"soul_core":"equipment",
    fields:{level:200,rarity:5,seed:1,...(i===10
      ? {revision:1,playthrough:3,recommended_level:200,completion_salt:0,transfer_count:0,attempts:5,finished:true,mirror_rarity:5}
      : {plus:10,appearance_id:item_id,quantity:1,level_before_forge:200,familiarity:0,hell:false,hell_skill:0,enhanced_skill:0,set_bonus_plus:i===6})},
    effects:[
      {effect_id:15,value:12,group:0,roll:1,category:0,role:0,fixed:true,star:i===0,skill:false,familiarity:false},
      i===8 ? {effect_id:21460,value:-1,group:0,roll:1,category:0,role:0,fixed:false,star:false,skill:false,familiarity:false} : null,
      null,null,null,null,null,
    ],
    coverage:[],audit:{status:"unverified",evidence_kind:"snapshot",reason_codes:["local_audit_required"]},
  }]:[]);
  const pkg = {schema:"nioh3-loadout/v1",game:"Nioh3",build:"3.0.2.0",origin:"active",
    character,styles,cores,records,coverage:["unavailable_shortcuts"],
    configuration:{bindings:[],controls:[],skills:[],prestige:[],allocations:[],benefits:[]}};
  const presets = Array.from({length:20},(_,index)=>({
    index,
    occupied:index===5||index===19,
    name:index===5?"Dawn":null,
    level:180,
    utc_seconds:"1728400000",
  }));
  const calls = window.fixtureCalls = [];
  window.exportCalls = [];
  window.revealCalls = 0;
  window.__exportLoadoutMode = "native";
  window.__exportMockPath = "C:\\Users\\PlayerOne\\Documents\\Nioh3\\Builds\\VeryLongLoadoutExportFolderNameForWrappingCheck\\2026-DLC2-Endgame\\nioh3-loadout-preset-6.json";
  window.__loadoutScenario = "items_missing";
  let token = 0;
  let activeReviewRef = null;
  let activeReviewSha = null;
  const plans = new Map();
  const canned = async () => ({});
  const methods = new Proxy({}, {get:()=>canned});
  window.nioh = methods;
  window.review = {update:async()=>({phase:"current",canApply:true}),windowAction:canned,favorites:async()=>[],log:canned,
    copyLog:canned,openLink:canned,copyText:canned,release:canned,retain:canned,preview:canned,auxiliary:canned,
    dataDirectory:canned,gameInstallation:async()=>null,exportFeedback:canned,
    exportLoadout:async params=>{
      window.exportCalls.push(params);
      if (window.__exportLoadoutMode === "cancel") return {saved:false};
      return {saved:true,path:window.__exportMockPath};
    },
    revealExportedLoadout:async ()=>{
      window.revealCalls += 1;
      if (window.__exportLoadoutMode === "reveal_error") throw Error("EXPORTED_LOADOUT_NOT_FOUND");
      return {revealed:true};
    }};
  window.preferences = {getLocale:async()=>locale,setLocale:canned};
  window.support = {diagnostics:async()=>({version:"0.8.23"}),exportDiagnostics:canned};
  window.operations = {current:async()=>({job:null,busy:false}),snapshot:canned,cancel:canned,
    execute:async({method,params})=>{
      calls.push({method,params});
      const live = method.startsWith("runtime.");
      const sha = currentSha();
      switch (method) {
        case "save.discover": return {saves:[selected]};
        case "save.inventory": return currentInventory();
        case "save.operations": return {operations:[]};
        case "runtime.compatibility": return {compatibility:{present:true,reference_match:true,warning:false,game_version:"3.0.2.0"}};
        case "runtime.menu_selection": return {menu_open:false};
        case "runtime.character_snapshot":
        case "save.character": return {source:live?"runtime":"save",process_id:123,save_id,source_sha256:sha,
          game_version:"3.0.2.0",equipment_slots:0,equipment:[],items:[],currencies:{amrita:100,gold:500}};
        case "runtime.loadout_index":
        case "save.loadout_index": return {loadout_index:{
          source_kind:live?"runtime":"save",
          snapshot_ref:(live ? "f" : sha[0]).repeat(64),
          source_sha256:live?null:sha,
          build:pkg.build,
          active:character,
          presets:structuredClone(presets),
          coverage:pkg.coverage,
          capabilities:live?["inspect","export"]:["inspect","export","review","prepare_items","prepare_preset","prepare_equip"],
        }};
        case "runtime.loadout_detail":
        case "save.loadout_detail": {
          const preset = params.selection.kind==="preset";
          const header = preset ? presets[params.selection.index] : null;
          const view = {...pkg,origin:preset?"shrine":"active",character:{...character,level:preset?(header?.level ?? 180):200}};
          return {loadout_detail:{selection:params.selection,summary:{character:view.character,default_branch_skills:live?null:17,prestige_cost:live?null:50},
            styles,cores,coverage:view.coverage,package:view,
            bindings:records.map(({ref},i)=>({ref,status:preset&&i===0?"storage_only":"same_source_identity",drift:preset&&i===1})),
            audits:records.map(({ref})=>({ref,status:"natural"}))}};
        }
        case "save.loadout_review": {
          const scenario = window.__loadoutScenario || "items_missing";
          const emptySlots = scenario === "preset_full"
            ? []
            : presets.filter(p => !p.occupied).map(p => p.index);
          if (scenario === "preset_ready" || scenario === "preset_full" || scenario === "equip_ready") {
            const isEquipReady = scenario === "equip_ready";
            const rows = records.map(({ref},i)=>({
              ref,
              status:!isEquipReady && i===2?"storage_only":"equivalent_local_recipe",
              eligible:null,
              exclusion:null,
              choices:[],
              audit:"natural",
              markers_repaired:i===records.length-1,
            }));
            const ready = emptySlots.length > 0;
            const reviewRef = String(++token).padStart(64,"0");
            activeReviewRef = reviewRef;
            activeReviewSha = sha;
            return {loadout_review:{
              review_ref:reviewRef,
              expires_in_seconds:300,
              rows,
              counts:{matched:isEquipReady?rows.length:rows.length-1,storage:isEquipReady?0:1,missing:0,eligible:0,ambiguous:0},
              blocked:false,
              unsupported:[],
              unchanged:rows.map(r=>r.ref),
              eligible_families:[],
              write_readiness:{
                empty_preset_slots:emptySlots,
                occupied_positions_count:records.length,
                resolved_held_count:isEquipReady?records.length-1:records.length-2,
                resolved_storage_count:isEquipReady?0:1,
                resolved_scroll_count:1,
                already_locked_count:4,
                to_lock_count:records.length-4,
                preset_ready:ready,
                preset_blockers:ready?[]:["no_empty_preset_slot"],
                equip_ready:isEquipReady,
                equip_blockers:isEquipReady?[]:["items_in_storage"],
              },
            }};
          }
          const resolved = params.choices.length===1;
          const rows = records.map(({ref,kind},i)=>{
            const eligible = kind==="scroll"?"scroll":(i===0||i===records.length-2||i===records.length-1)?"equipment":null;
            const status = eligible?"missing":i===1&&!resolved?"ambiguous":i===2?"storage_only":i===3?"unsupported":"equivalent_local_recipe";
            const other = eligible && params.scope!=="all" && params.scope!==eligible;
            return {ref,status,eligible:other?null:eligible,exclusion:other?"other_family":i===3?"ineligible":null,choices:status==="ambiguous"?["d".repeat(64),"e".repeat(64)]:[],audit:i===records.length-1?"modded":eligible?"replayed":status==="ambiguous"||status==="unsupported"?"unverified":"natural",markers_repaired:i===records.length-1};
          });
          const matchedCount = rows.filter(r=>r.status==="equivalent_local_recipe").length;
          const reviewRef = String(++token).padStart(64,"0");
          activeReviewRef = reviewRef;
          activeReviewSha = sha;
          return {loadout_review:{review_ref:reviewRef,expires_in_seconds:300,rows,
            counts:{matched:matchedCount,storage:1,missing:4,eligible:rows.filter(r=>r.eligible).length,ambiguous:resolved?0:1},
            blocked:!resolved,unsupported:rows.filter(r=>r.exclusion).map(r=>r.ref),unchanged:rows.filter(r=>!r.eligible).map(r=>r.ref),eligible_families:["equipment","scroll"],
            write_readiness:{
              empty_preset_slots:emptySlots,
              occupied_positions_count:records.length,
              resolved_held_count:matchedCount,
              resolved_storage_count:1,
              resolved_scroll_count:0,
              already_locked_count:2,
              to_lock_count:Math.max(0,matchedCount-1),
              preset_ready:false,
              preset_blockers:resolved?["missing_items","ineligible_items"]:["ambiguous_matches","missing_items","ineligible_items"],
              equip_ready:false,
              equip_blockers:resolved?["missing_items","ineligible_items","items_in_storage"]:["ambiguous_matches","missing_items","ineligible_items","items_in_storage"],
            }}};
        }
        case "save.prepare_loadout_items": {
          if (params.review_ref !== activeReviewRef || params.source_sha256 !== activeReviewSha) {
            throw Error("LOADOUT_STALE");
          }
          activeReviewRef = null;
          activeReviewSha = null;
          const planId = "plan-items-"+(++token);
          plans.set(planId,{kind:"items",params});
          return {plan_id:planId,kind:params.family==="scroll"?"install_many":"edit",
            save_id,source_sha256:sha,expires_in_seconds:300,preview:{loadout:{family:params.family,selected_refs:params.selected_refs,count:params.selected_refs.length}}};
        }
        case "save.prepare_loadout_preset": {
          if (params.lock_referenced_items !== true) throw Error("LOADOUT_UNSUPPORTED");
          if (params.source_sha256 !== sha || params.review_ref !== activeReviewRef || activeReviewSha !== sha) {
            throw Error("LOADOUT_STALE");
          }
          activeReviewRef = null;
          activeReviewSha = null;
          const planId = "plan-preset-"+(++token);
          plans.set(planId,{kind:"preset",params});
          return {
            plan_id:planId,
            kind:"edit",
            save_id,
            source_sha256:sha,
            expires_in_seconds:300,
            preview:{loadout_preset:{
              preset_index:params.preset_index,
              preset_name:params.preset_name,
              positions_written:records.length,
              distinct_items:records.length,
              held_items:records.length-2,
              storage_items:1,
              scroll_items:1,
              items_newly_locked:records.length-4,
              items_already_locked:4,
              profile_source:"target_save",
            }},
          };
        }
        case "save.prepare_loadout_equip": {
          if (params.source_sha256 !== sha || params.review_ref !== activeReviewRef || activeReviewSha !== sha) {
            throw Error("LOADOUT_STALE");
          }
          activeReviewRef = null;
          activeReviewSha = null;
          const planId = "plan-equip-"+(++token);
          plans.set(planId,{kind:"equip",params});
          return {
            plan_id:planId,
            kind:"edit",
            save_id,
            source_sha256:sha,
            expires_in_seconds:300,
            preview:{loadout_equip:{
              positions_written:22,
              equipment_changed:3,
              scrolls_changed:1,
              hell_bindings_updated:1,
              active_melee_clamped:true,
              soul_cores_untouched:true,
            }},
          };
        }
        case "save.discard": {
          plans.delete(params.plan_id);
          return {discarded:true};
        }
        case "save.commit": {
          const plan = plans.get(params.plan_id);
          if (plan?.kind === "preset") {
            const idx = plan.params.preset_index;
            presets[idx] = {
              index:idx,
              occupied:true,
              name:plan.params.preset_name || null,
              level:200,
              utc_seconds:"1735000000",
            };
            generation += 1;
            return {operation_id:params.plan_id,save_id,commit_status:"committed",details:{},warning:null};
          }
          if (plan?.kind === "equip") {
            generation += 1;
            return {operation_id:params.plan_id,save_id,commit_status:"committed",details:{},warning:null};
          }
          return {operation_id:params.plan_id,save_id,commit_status:"unknown",details:{},warning:null};
        }
        case "save.operation": {
          const plan = plans.get(params.plan_id);
          if (plan?.kind === "items") {
            generation += 1;
            window.__loadoutScenario = "preset_ready";
          }
          return {operation_id:params.plan_id,save_id,commit_status:"committed",details:{},warning:null};
        }
        default: return {};
      }
    }};
  const execute = window.operations.execute;
  window.operations.execute = async command => {
    const result = await execute(command);
    if (!command.method.includes("loadout") && !["save.commit","save.operation"].includes(command.method)) return result;
    return {job_id:"job-"+calls.length,kind:command.method,state:"completed",sequence:1,
      cancellable:false,error:null,progress:null,result};
  };
  window.importFixture = structuredClone(pkg);
  window.importFixture.records[0].item_id = 202;
  window.importFixture.records[0].effects[0].value = 24;
}
