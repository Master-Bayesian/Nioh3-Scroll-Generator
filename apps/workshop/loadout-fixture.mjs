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
  const currentSha = () => (generation + 10).toString(16).toUpperCase().padStart(64,"0");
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
      i===8 ? {effect_id:21460,value:1,group:0,roll:1,category:0,role:0,fixed:false,star:false,skill:false,familiarity:false} : null,
      null,null,null,null,null,
    ],
    coverage:[],audit:{status:"unverified",evidence_kind:"snapshot",reason_codes:["local_audit_required"]},
  }]:[]);
  const pkg = {schema:"nioh3-loadout/v1",game:"Nioh3",build:"3.0.2.0",origin:"active",
    character,styles,cores,records,coverage:["unavailable_shortcuts"],
    configuration:{bindings:[],controls:[],skills:[],prestige:[],allocations:[],benefits:[]}};
  let active = structuredClone(pkg);

  // Rebuild portable ordinals after a move or removal. Gear comes from the
  // request, but Soul Cores, shortcuts and the profile stay with the recipient.
  // A sealed scroll stays in the bag, so the worn scroll keeps its slot.
  function applyEquipment(before, requested, sealed = false) {
    const after = structuredClone(before);
    const refs = new Map();
    after.records = [];
    const add = (source, ref) => {
      if (ref === null) return null;
      const record = source.records.find(r => r.ref === ref);
      const key = record.kind + ":" + ref;
      if (!refs.has(key)) {
        const ordinal = "r" + String(after.records.length + 1).padStart(2,"0");
        refs.set(key,ordinal);
        after.records.push({...structuredClone(record),ref:ordinal});
      }
      return refs.get(key);
    };
    after.styles.forEach((style,i)=>style.positions.forEach((slot,j)=>{
      const ref = requested.styles[i].positions[j].ref;
      slot.ref = sealed && ref && slot.code===15 ? add(before,before.styles[i].positions[j].ref) : add(requested,ref);
    }));
    after.cores.forEach(core=>{ core.ref = add(before,core.ref); });
    return after;
  }

  // The fixture has distinct recipes, no Hell bindings and first-slot selectors.
  function previewEquipment(before, after) {
    const recipe = (source, ref) => {
      if (ref === null) return null;
      const {kind,item_id,fields,effects} = source.records.find(r=>r.ref===ref);
      return JSON.stringify([kind,item_id,fields,effects]);
    };
    const preview = {positions_written:0,equipment_changed:0,scrolls_changed:0,
      hell_bindings_updated:0,active_melee_clamped:false,soul_cores_untouched:true};
    after.styles.forEach(({positions},i)=>{
      if (!positions[0].ref && positions[1].ref) preview.active_melee_clamped = true;
      positions.forEach(({ref,code},j)=>{
        if (ref) preview.positions_written++;
        if (recipe(before,before.styles[i].positions[j].ref) !== recipe(after,ref)) {
          if (code===15) preview.scrolls_changed++;
          else preview.equipment_changed++;
        }
      });
    });
    return preview;
  }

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
  // The "items_batches" scenario remembers what each write added.
  const added = new Set();
  let review = null;
  const plans = new Map();
  const receipts = new Map();
  function consumeReview(params) {
    if (!review || params.save_id!==save_id || params.source_sha256!==currentSha() ||
        params.source_sha256!==review.sha || params.review_ref!==review.ref) throw Error("LOADOUT_STALE");
    const consumed = review;
    review = null;
    return consumed;
  }
  const full = () => ["preset_full","equip_full","items_to_equip"].includes(window.__loadoutScenario);
  const headers = () => presets.map(({index,occupied,name,level,utc_seconds})=>({
    index,occupied:full() || occupied,name,level,utc_seconds,
  }));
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
          snapshot_ref:live ? "f".repeat(64) : sha,
          source_sha256:live?null:sha,
          build:pkg.build,
          active:character,
          presets:headers(),
          coverage:pkg.coverage,
          capabilities:live?["inspect","export"]:["inspect","export","review","prepare_items","prepare_preset","prepare_equip"],
        }};
        case "runtime.loadout_detail":
        case "save.loadout_detail": {
          if (!live && params.snapshot_ref!==sha) throw Error("LOADOUT_STALE");
          const preset = params.selection.kind==="preset";
          const header = preset ? presets[params.selection.index] : null;
          const source = preset ? header?.pkg ?? pkg : live ? pkg : active;
          const view = {...source,origin:preset?"shrine":"active",character:{...character,level:preset?(header?.level ?? 180):200}};
          if (!preset && !live) window.lastActiveDetail = structuredClone(view);
          return {loadout_detail:{selection:params.selection,summary:{character:view.character,default_branch_skills:live?null:17,prestige_cost:live?null:50},
            styles:view.styles,cores:view.cores,coverage:view.coverage,package:view,
            bindings:view.records.map(({ref},i)=>({ref,status:preset&&i===0?"storage_only":"same_source_identity",drift:preset&&i===1})),
            audits:view.records.map(({ref})=>({ref,status:"natural"}))}};
        }
        case "save.loadout_review": {
          if (params.save_id!==save_id || params.source_sha256!==sha) throw Error("LOADOUT_STALE");
          const requested = JSON.parse(params.package);
          const {records} = requested;
          const scenario = window.__loadoutScenario;
          const batches = scenario==="items_batches";
          const sealed = scenario==="scroll_sealed";
          const mixed = scenario==="items_missing" || batches;
          const missing = mixed || scenario==="items_to_preset" || scenario==="items_to_equip";
          const ambiguous = scenario==="items_missing" || scenario==="items_to_preset" || scenario==="equip_choice";
          const storage = mixed || ["items_to_preset","preset_ready","preset_full"].includes(scenario);
          const talisman = scenario==="items_missing" ? requested.cores.find(core=>core.polarity==="yin" && core.ref)?.ref : null;
          const rows = records.map(({ref,kind},i)=>{
            if (sealed && kind==="scroll") return {ref,status:"unsupported",eligible:null,exclusion:"ineligible",
              choices:[],audit:"natural",markers_repaired:false};
            const eligible = batches && added.has(ref) ? null : mixed && kind==="scroll" ? "scroll"
              : ref===talisman ? null
              : (missing && i===0) || (mixed && i>=records.length-2) ? "equipment" : null;
            const choice = params.choices.find(c=>c.ref===ref)?.choice_ref;
            const status = eligible ? "missing"
              : ambiguous && i===1 ? (!choice ? "ambiguous" : choice==="e".repeat(64) ? "storage_only" : "equivalent_local_recipe")
              : storage && i===2 ? "storage_only" : mixed && i===3 ? "unsupported" : "equivalent_local_recipe";
            const other = eligible && params.scope!=="all" && params.scope!==eligible;
            return {ref,status,eligible:other?null:eligible,exclusion:other?"other_family":status==="unsupported"?"ineligible":null,
              choices:status==="ambiguous"?["d".repeat(64),"e".repeat(64)]:[],
              audit:mixed&&i===records.length-1?"modded":eligible?"replayed":status==="ambiguous"||status==="unsupported"?"unverified":"natural",
              ...(ref===talisman && !eligible ? {talisman_core:{item_id:2669,level:190,plus:50}} : {}),
              markers_repaired:i===records.length-1};
          });
          const count = status => rows.filter(row=>row.status===status).length;
          const counts = {matched:count("equivalent_local_recipe"),storage:count("storage_only"),missing:count("missing"),
            eligible:rows.filter(row=>row.eligible).length,ambiguous:count("ambiguous")};
          const emptySlots = headers().filter(p=>!p.occupied).map(p=>p.index);
          const after = applyEquipment(active,requested,sealed);
          const preview = previewEquipment(active,after);
          const gearRefs = new Set(requested.styles.flatMap(style=>style.positions.map(p=>p.ref)).filter(Boolean));
          const blockers = rows => [...new Set(rows.flatMap(row=>({
            ambiguous:["ambiguous_matches"],missing:["missing_items"],unsupported:["ineligible_items"],
          })[row.status] ?? []))];
          const presetIssues = blockers(rows);
          if (!emptySlots.length) presetIssues.push("no_empty_preset_slot");
          const occupied = preview.positions_written + requested.cores.filter(c=>c.ref).length;
          if (!occupied) presetIssues.push("empty_loadout");
          const gearRows = rows.filter(row=>gearRefs.has(row.ref));
          const equipIssues = blockers(gearRows.filter(row=>!(sealed && row.exclusion==="ineligible")));
          if (gearRows.some(row=>row.status==="storage_only")) equipIssues.push("items_in_storage");
          if (!equipIssues.length && !preview.equipment_changed && !preview.scrolls_changed)
            equipIssues.push(preview.positions_written ? "no_changes" : "missing_items");
          const resolvedScrolls = rows.filter((r,i)=>r.status==="equivalent_local_recipe" && records[i].kind==="scroll").length;
          const locked = Math.min(4,counts.matched+counts.storage);
          const readiness = {
            empty_preset_slots:emptySlots,occupied_positions_count:occupied,
            resolved_held_count:counts.matched-resolvedScrolls,resolved_storage_count:counts.storage,
            resolved_scroll_count:resolvedScrolls,already_locked_count:locked,to_lock_count:counts.matched+counts.storage-locked,
            preset_ready:presetIssues.length===0,preset_blockers:presetIssues,
            equip_ready:equipIssues.length===0,equip_blockers:equipIssues,
          };
          review = {ref:String(++token).padStart(64,"0"),sha,requested,after,preview,readiness,rows};
          return {loadout_review:{review_ref:review.ref,expires_in_seconds:300,rows,counts,
            blocked:counts.ambiguous>0,unsupported:rows.filter(r=>r.exclusion).map(r=>r.ref),
            unchanged:rows.filter(r=>!r.eligible).map(r=>r.ref),eligible_families:mixed?["equipment","scroll"]:missing?["equipment"]:[],
            write_readiness:readiness}};
        }
        case "save.prepare_loadout_items": {
          const {rows} = consumeReview(params);
          if (!params.selected_refs.length || params.selected_refs.some(ref=>!rows.some(row=>row.ref===ref && row.eligible===params.family)))
            throw Error("LOADOUT_REFERENCE");
          const planId = "plan-items-"+(++token);
          plans.set(planId,{kind:"items",params});
          return {plan_id:planId,kind:params.family==="scroll"?"install_many":"edit",
            save_id,source_sha256:sha,expires_in_seconds:300,preview:{loadout:{family:params.family,selected_refs:params.selected_refs,count:params.selected_refs.length}}};
        }
        case "save.prepare_loadout_preset": {
          const {requested,readiness} = consumeReview(params);
          if (!params.lock_referenced_items || !readiness.preset_ready || !readiness.empty_preset_slots.includes(params.preset_index))
            throw Error("LOADOUT_UNSUPPORTED");
          const planId = "plan-preset-"+(++token);
          plans.set(planId,{kind:"preset",params,requested});
          return {
            plan_id:planId,
            kind:"edit",
            save_id,
            source_sha256:sha,
            expires_in_seconds:300,
            preview:{loadout_preset:{
              preset_index:params.preset_index,
              preset_name:params.preset_name,
              positions_written:readiness.occupied_positions_count,
              distinct_items:requested.records.length,
              held_items:readiness.resolved_held_count,
              storage_items:readiness.resolved_storage_count,
              scroll_items:readiness.resolved_scroll_count,
              items_newly_locked:readiness.to_lock_count,
              items_already_locked:readiness.already_locked_count,
              profile_source:"target_save",
            }},
          };
        }
        case "save.prepare_loadout_equip": {
          const {after,preview,readiness} = consumeReview(params);
          if (!readiness.equip_ready) throw Error("LOADOUT_UNSUPPORTED");
          const planId = "plan-equip-"+(++token);
          plans.set(planId,{kind:"equip",params,after});
          const echo = window.__loadoutFault==="bad_echo"
            ? {...preview,positions_written:preview.positions_written+1} : preview;
          return {plan_id:planId,kind:"edit",save_id,source_sha256:sha,expires_in_seconds:300,preview:{loadout_equip:echo}};
        }
        case "save.discard": {
          plans.delete(params.plan_id);
          return {discarded:true};
        }
        case "save.commit": {
          const plan = plans.get(params.plan_id);
          if (!plan || plan.params.source_sha256!==sha) throw Error("LOADOUT_STALE");
          plans.delete(params.plan_id);
          if (window.__loadoutFault==="pre_intent")
            return {failure:{code:"SAVE_PRE_INTENT_REFUSED",message:"Could not read the selected save"}};
          if (plan.kind==="preset") {
            const index = plan.params.preset_index;
            presets[index] = {index,occupied:true,name:plan.params.preset_name || null,level:character.level,
              utc_seconds:"1735000000",pkg:plan.requested};
          } else if (plan.kind==="equip") {
            active = plan.after;
          } else if (plan.kind==="items" && window.__loadoutScenario==="items_batches") {
            for (const ref of plan.params.selected_refs) added.add(ref);
          } else if (plan.kind==="items") {
            window.__loadoutScenario = window.__loadoutScenario==="items_to_equip" ? "equip_full" : "preset_ready";
          }
          generation++;
          const receipt = {operation_id:params.plan_id,save_id,commit_status:"committed",
            details:{installed_sha256:currentSha().toLowerCase(),reviewed_source_sha256:sha,
              backup_id:"backup-"+generation,core_outcome:"committed"},
            warning:window.__loadoutFault==="warning"?"Fixture recovery warning":null};
          if (window.__loadoutFault==="drift") generation++;
          receipts.set(params.plan_id,receipt);
          if (plan.kind==="items") {
            return {operation_id:params.plan_id,save_id,commit_status:"unknown",details:{core_outcome:"uncertain"},warning:null};
          }
          return receipt;
        }
        case "save.operation": {
          const receipt = receipts.get(params.plan_id);
          if (!receipt) throw Error("Unknown operation ID");
          // Receipt inspection only projects the existing installation.
          return {...receipt,details:{...receipt.details,resolution:"proven",resolution_message:"Fixture output verified"}};
        }
        default: throw Error("Unexpected loadout operation: " + method);
      }
    }};
  const execute = window.operations.execute;
  window.operations.execute = async command => {
    const result = await execute(command);
    if (!command.method.includes("loadout") && !["save.commit","save.operation"].includes(command.method)) return result;
    return {job_id:"job-"+calls.length,kind:command.method,state:result.failure?"failed":"completed",sequence:1,
      cancellable:false,error:result.failure ?? null,progress:null,result:result.failure?null:result};
  };
  window.importFixture = structuredClone(pkg);
  window.importFixture.records[0].effects[0].value = 24;
  const moved = structuredClone(window.importFixture);
  moved.styles[1].positions[10].ref = moved.styles[0].positions[10].ref;
  moved.styles[0].positions[10].ref = null;
  window.equipFixture = applyEquipment(pkg,moved);
  window.clearFixture = structuredClone(pkg);
  for (const style of window.clearFixture.styles) for (const slot of style.positions) slot.ref = null;
  for (const core of window.clearFixture.cores) core.ref = null;
  window.clearFixture.records = [];
}
