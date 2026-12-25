//! Snapshot-bound read job. Only the registration and immutable resource handles
//! cross the application lock. Continuations contain coverage, never save bytes.
use super::*;
use crate::equipment_seeds::{self as seeds, EquipmentGenerationContext, Materializer};
use crate::pc30001::Equipment;
use nioh3_domain::equipment_generation::{EquipmentGenerator, PreparedItem, EMPTY_ENTRY};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

type ResultOf<T> = Result<T, HostError>;
fn err(code: &'static str) -> HostError {
    HostError::coded(code, code)
}
#[derive(Default)]
struct Coverage {
    next: u32,
    empty: u32,
    matches: u32,
    best: Vec<Value>,
    dirty: bool,
    skills: Vec<u16>,
}
pub(super) struct Resume {
    expires: Instant,
    token: String,
    key: Value,
    work: Work,
}
// A cursor owns the immutable scope, projected tables and a rotating preparation
// frontier. PreparedItem borrows a generator and stays local to a single pass.
#[derive(Default)]
struct Work {
    scope: Option<Scope>,
    routes: BTreeMap<u16, (Vec<u16>, bool)>,
    tables: BTreeMap<(Vec<u16>, bool), nioh3_domain::effect::EffectResourceBytes>,
    items: BTreeMap<u16, Coverage>,
    resolved: BTreeSet<u16>,
}
impl Scope {
    fn prioritize(&mut self, resolved: &BTreeSet<u16>, coverage: &BTreeMap<u16, Coverage>) {
        // Stable ties keep the rotation made at the previous deadline.
        self.ids
            .sort_by_key(|id| (resolved.contains(id), coverage.get(id).map(|c| c.next)));
    }
    fn advance(ids: &mut [u16], last: Option<u16>) {
        if let Some(i) = last.and_then(|id| ids.iter().position(|v| *v == id)) {
            ids.rotate_left(i + 1);
        }
    }
}
impl Work {
    fn pending(&self) -> usize {
        self.scope.as_ref().map_or(0, |s| {
            s.ids
                .iter()
                .filter(|id| {
                    !self.resolved.contains(id) && self.items.get(id).is_none_or(|c| c.next < 65536)
                })
                .count()
        })
    }
}
fn check_source(path: &Path, expected: &Value) -> ResultOf<()> {
    let digest = sha256_file(path).map_err(|_| err("SOURCE_STALE"))?;
    if *expected != digest {
        return Err(err("SOURCE_STALE"));
    }
    Ok(())
}
pub(super) type Cache = Arc<Mutex<Option<Resume>>>;
struct Source {
    path: PathBuf,
    root: PathBuf,
    pc: Option<&'static Equipment>,
    exe: Option<PathBuf>,
    cache: Cache,
}
impl SaveApplication {
    pub(super) fn affix_snapshot(&self, p: Value) -> ResultOf<crate::app::AffixJob> {
        self.source.authorize_operation("equipment_affix_search")?;
        let id = param_str(&p, "save_id")?;
        let snapshot = self.snapshots.get(&id).ok_or_else(|| err("SOURCE_STALE"))?;
        if p["snapshot_id"] != snapshot.snapshot_id
            || p["source_sha256"] != snapshot.source_sha256
            || p["context_digest"] != self.context_payload()["context_digest"]
        {
            return Err(err("SOURCE_STALE"));
        }
        self.source
            .layout_gate(snapshot.inventory.decrypted().layout(), true)?;
        let installed = self.source.installed();
        let version = match self.source.generation()? {
            EngineContext::Production(c) => {
                installed.map_or(c.game_file_version, |i| i.file_version)
            }
            EngineContext::LegacyTest(_) => return Err(err("UNSUPPORTED_ROUTE")),
        };
        if !matches!(
            version,
            GameFileVersion(2, 0, 2, 0) | GameFileVersion(3, 0, 2, 0) | GameFileVersion(3, 1, 1, 0)
        ) || p["version"] != version.dotted()
            || installed.is_some() != matches!(p["version"].as_str(), Some("3.0.2.0" | "3.1.1.0"))
        {
            return Err(err("UNSUPPORTED_ROUTE"));
        }
        let source = Source {
            path: self.save_path(&id)?,
            root: self.data_root.clone(),
            pc: installed.map(|s| s.equipment),
            exe: installed.map(|s| s.executable.clone()),
            cache: self.affix_resume.clone(),
        };
        let inventory = snapshot.inventory.clone();
        Ok(Box::new(move |ctx| {
            source.run(p, ctx, inventory.decrypted())
        }))
    }
}
#[derive(Clone, Copy)]
struct Policy {
    seeds: u32,
    evaluations: u32,
    millis: u32,
    items: usize,
    alternatives: usize,
}
impl Policy {
    fn read(p: &Value) -> ResultOf<Self> {
        let bound = |key: &str, default: u64, min: u64, max: u64| {
            let n = p["policy"].get(key).map_or(Some(default), Value::as_u64);
            n.filter(|n| (min..=max).contains(n))
                .map(|n| n as u32)
                .ok_or_else(|| err("INVALID_BUDGET"))
        };
        Ok(Self {
            seeds: bound("seeds", 4096, 1, 65536)?,
            evaluations: bound("evaluations", 500000, 1, 2000000)?,
            millis: bound("millis", 5000, 1, 15000)?,
            items: bound("items", 40, 1, 100)? as usize,
            alternatives: bound("alternatives", 0, 0, 3)? as usize,
        })
    }
}
#[derive(Default)]
struct Reasons {
    placeholders: u32,
    unknown: u32,
    excluded: u32,
    unsupported: u32,
    blocked: u32,
}
struct Scope {
    ids: Vec<u16>,
    reasons: Reasons,
}
static CATALOG: OnceLock<nioh3_pc30001::Catalog> = OnceLock::new();
const TYPES: &str = include_str!("../../../../packages/contracts/equipment-taxonomy.json");
const NAMES: &str = include_str!("../../../../apps/workshop/item-names.json");

impl Source {
    fn scope(&self, p: &Value) -> ResultOf<Scope> {
        let mut reasons = Reasons::default();
        let mut ids = Vec::new();
        let names: Value =
            serde_json::from_str(NAMES).map_err(|_| err("GENERATION_UNAVAILABLE"))?;
        let labels: Vec<Value> =
            serde_json::from_str(TYPES).map_err(|_| err("GENERATION_UNAVAILABLE"))?;
        let mut admit = |id: u16,
                         mode: u8,
                         key: u32,
                         school: u32,
                         set: u16,
                         core: bool,
                         placeholder: bool,
                         accessory: bool| {
            if placeholder || matches!(id, 32935 | 48324 | 28098 | 45919 | 55092 | 51892) {
                reasons.placeholders += 1;
                return;
            }
            let old = &names["items"][id.to_string()];
            let major = match mode {
                1 | 2 => "weapon",
                3 if accessory && key == 0x2d32 => "accessory",
                3 if key != 0x2d32 => "armor",
                9 if core => "core",
                _ => {
                    reasons.unknown += 1;
                    return;
                }
            };
            if p["major"] != major
                || p.get("set_id").is_some_and(|v| *v != set)
                || p.get("school").is_some_and(|v| *v != school)
            {
                return;
            }
            if let Some(i) = p["subtype"].as_u64() {
                let Some(label) = labels.get(i as usize - 1) else {
                    return;
                };
                if major == "accessory" {
                    if label["label"]
                        != old[2]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("通用饰品")
                    {
                        return;
                    }
                } else if label["mode"] != mode || label["key"] != key || key == 0 {
                    return;
                }
            }
            ids.push(id);
        };
        if let Some(exe) = &self.exe {
            if CATALOG.get().is_none() {
                let catalog = nioh3_pc30001::Catalog::load(exe, nioh3_pc30001::Locale::Chinese)
                    .map_err(|_| err("GENERATION_UNAVAILABLE"))?;
                let _ = CATALOG.set(catalog);
            }
            for item in CATALOG
                .get()
                .ok_or_else(|| err("GENERATION_UNAVAILABLE"))?
                .items
                .values()
            {
                admit(
                    item.id,
                    item.mode,
                    item.subtype,
                    item.school,
                    item.set_id,
                    item.core,
                    item.placeholder || item.name.trim().is_empty(),
                    item.accessory,
                )
            }
        } else {
            let g = seeds::generator(&self.root)?;
            for (key, n) in names["items"]
                .as_object()
                .ok_or_else(|| err("GENERATION_UNAVAILABLE"))?
            {
                let Ok(id) = key.parse() else { continue };
                let Some((mode, subtype, school, set)) = g.item_facets(id) else {
                    continue;
                };
                if !matches!(
                    (mode, n[1].as_str()),
                    (1 | 2, Some("武器"))
                        | (3, Some("防具" | "饰品" | "防具或饰品"))
                        | (9, Some("魂核"))
                ) {
                    continue;
                }
                admit(
                    id,
                    mode,
                    subtype,
                    school,
                    set,
                    mode == 9,
                    n[0].as_str().is_none_or(str::is_empty),
                    subtype == 0x2d32,
                )
            }
        }
        ids.sort_unstable();
        Ok(Scope { ids, reasons })
    }
}
#[derive(Default)]
struct Index {
    bits: BTreeMap<u32, Vec<u64>>,
    graces: BTreeSet<u32>,
}
impl Index {
    fn add(&mut self, i: usize, count: usize, item: &PreparedItem<'_, '_>) {
        for id in item.possible_effects().filter(|n| *n > 0 && *n <= 65535) {
            self.bits
                .entry(id)
                .or_insert_with(|| vec![0; count.div_ceil(64)])[i / 64] |= 1 << (i % 64);
        }
        self.graces.extend(item.possible_graces());
    }
    fn possible(&self, i: usize, groups: &[Vec<u32>]) -> bool {
        groups.iter().all(|group| {
            group.iter().any(|id| {
                self.bits
                    .get(id)
                    .is_some_and(|b| b[i / 64] & (1 << (i % 64)) != 0)
            })
        })
    }
}
struct Lane<'a> {
    generator: &'a EquipmentGenerator<'a>,
    prepared: PreparedItem<'a, 'a>,
    coverage: Coverage,
    end: u32,
}
struct Scan<'a> {
    material: Materializer<'a>,
    wanted: Vec<Vec<u32>>,
    grace: Option<u32>,
    policy: Policy,
    deadline: Instant,
    started: Instant,
    ctx: &'a JobContext,
}
impl Scan<'_> {
    fn stop(&self) -> bool {
        self.ctx.cancelled() || Instant::now() >= self.deadline
    }
    fn chunk(&self, lane: &mut Lane<'_>, limit: u32) -> ResultOf<u32> {
        let c = &mut lane.coverage;
        let from = c.next;
        let end = (from + limit).min(lane.end);
        while c.next < end {
            if (c.next - from).is_multiple_of(64) && self.stop() {
                break;
            }
            let seed = c.next as u16;
            let entries = lane.prepared.generate(seed);
            c.next += 1;
            if entries.iter().all(|v| v.effect_id == EMPTY_ENTRY) {
                c.empty += 1;
                continue;
            }
            if !seeds::matches_groups(&entries, &self.wanted) {
                continue;
            }
            let quality = seeds::quality(lane.generator, &entries);
            let (record, digest) = self.material.build(&lane.prepared, &entries, seed)?;
            let effects = seeds::record_effects(lane.generator, &record);
            if !self.wanted.iter().all(|group| {
                effects
                    .iter()
                    .any(|e| group.iter().any(|id| e["effect_id"] == *id))
            }) || self.grace.is_some_and(|id| {
                !effects
                    .iter()
                    .any(|e| e["effect_id"] == id && e["role"] == "grace")
            }) {
                continue;
            }
            let mut hit = seeds::comparison(&record)?;
            let predicate = &self.material.params["set_plus"];
            if (*predicate == "required" && hit["set_bonus_plus"] != true)
                || (*predicate == "excluded" && hit["set_bonus_plus"] != false)
            {
                continue;
            }
            c.matches += 1;
            let rank = |h: &Value| {
                (
                    std::cmp::Reverse(h["quality"].as_u64().unwrap_or_default()),
                    h["seed"].as_u64().unwrap_or_default(),
                )
            };
            hit["roles"] = Value::Array(effects.iter().map(|e| e["role"].clone()).collect());
            hit["candidate_digest"] = json!(digest);
            hit["quality"] = json!(quality);
            let pos = c.best.partition_point(|old| rank(old) < rank(&hit));
            if pos <= self.policy.alternatives {
                c.best.insert(pos, hit);
                c.best.truncate(1 + self.policy.alternatives);
                c.dirty = true;
            }
        }
        Ok(c.next - from)
    }
}

struct Queue<'a> {
    todo: VecDeque<Lane<'a>>,
    done: Vec<Lane<'a>>,
    remaining: u32,
    completed: u32,
    hits: usize,
    last: Instant,
}
impl<'a> Queue<'a> {
    fn run(mut lanes: Vec<Lane<'a>>, scan: &Scan<'_>) -> ResultOf<(Vec<Lane<'a>>, &'static str)> {
        lanes.sort_by_key(|l| (l.coverage.next, l.prepared.item_id()));
        let pool = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .saturating_sub(1)
            .clamp(1, 4);
        let shared = Mutex::new(Self {
            todo: lanes.into(),
            done: vec![],
            remaining: scan.policy.evaluations,
            completed: 0,
            hits: 0,
            last: scan.started,
        });
        let lock = || shared.lock().map_err(|_| err("AFFIX_WORKER_FAILED"));
        std::thread::scope(|s| -> ResultOf<()> {
            let mut workers = Vec::new();
            for _ in 0..pool {
                workers.push(s.spawn(|| -> ResultOf<()> {
                loop{
                    let (mut lane,n)={
                        let mut q=lock()?;
                        if scan.stop()||q.remaining==0||q.hits>=scan.policy.items{break}
                        let Some(l)=q.todo.pop_front() else{break};
                        let n=256.min(l.end-l.coverage.next).min(q.remaining);
                        q.remaining-=n;
                        (l,n)
                    };
                    let was_dirty=lane.coverage.dirty;
                    let completed=scan.chunk(&mut lane,n)?;
                    let mut q=lock()?;
                    if scan.ctx.cancelled(){break}
                    q.completed+=completed;
                    if lane.coverage.dirty&&!was_dirty{q.hits+=1}
                    if lane.coverage.next<lane.end{q.todo.push_back(lane)}else{q.done.push(lane)}
                    if q.last.elapsed()>=Duration::from_millis(200){
                        scan.ctx.progress(json!({"phase":"scan","scanned":q.completed,"budget":scan.policy.evaluations,
                            "elapsed_ms":scan.started.elapsed().as_millis(),"matched":q.hits}));
                        q.last=Instant::now();
                    }
                }
                Ok(())
            }));
            }
            for worker in workers {
                worker.join().map_err(|_| err("AFFIX_WORKER_FAILED"))??
            }
            Ok(())
        })?;
        let mut q = shared
            .into_inner()
            .map_err(|_| err("AFFIX_WORKER_FAILED"))?;
        let stop = if scan.ctx.cancelled() {
            "cancelled"
        } else if scan.stop() {
            "time_limit"
        } else if q.hits >= scan.policy.items {
            "result_limit"
        } else if q.remaining == 0 {
            "work_limit"
        } else {
            "pass_limit"
        };
        q.done.extend(q.todo);
        Ok((q.done, stop))
    }
}
fn identity(p: &Value) -> Value {
    let mut key = p.clone();
    if let Some(obj) = key.as_object_mut() {
        obj.remove("cursor");
    }
    key
}
fn resume(cache: &Cache, p: &Value) -> ResultOf<Work> {
    let mut guard = cache.lock().map_err(|_| err("AFFIX_BUSY"))?;
    if let Some(token) = p.get("cursor") {
        if !guard.as_ref().is_some_and(|v| {
            v.expires > Instant::now() && v.token == *token && v.key == identity(p)
        }) {
            return Err(err("CURSOR_STALE"));
        }
        return guard
            .take()
            .map(|v| v.work)
            .ok_or_else(|| err("CURSOR_STALE"));
    }
    if p["action"] != "verify" {
        *guard = None
    }
    Ok(Work::default())
}
impl Source {
    fn run(self, p: Value, ctx: &JobContext, save: &DecryptedSave) -> ResultOf<Value> {
        let started = Instant::now();
        let policy = Policy::read(&p)?;
        let deadline = started + Duration::from_millis(u64::from(policy.millis));
        ctx.progress(
            json!({"phase":"prepare","scanned":0,"budget":policy.evaluations,"elapsed_ms":0}),
        );
        let catalog = p["action"] == "catalog";
        let verify = p["action"] == "verify";
        let hell = p["hell"] == true;
        let level = param_u64(&p, "level")? as u16;
        let rarity = param_u64(&p, "rarity")? as u8;
        let plus = param_u64(&p, "plus")? as u16;
        let grace = p["grace"].as_u64().map(|v| v as u32);
        let mut wanted: Vec<Vec<u32>> =
            serde_json::from_value(p["want"].clone()).map_err(|_| err("AFFIX_QUERY_INVALID"))?;
        if let Some(id) = grace {
            wanted.push(vec![id])
        }
        if wanted.len() > 7
            || (!catalog && wanted.is_empty() && p["set_plus"] == "any")
            || verify != p.get("pick").is_some()
            || (p["action"] != "search" && p.get("cursor").is_some())
            || (!hell && p.get("hell_skill").is_some())
            || (p.get("school").is_some() && p["major"] != "armor")
            || (hell && p["major"] != "weapon")
            || (p["major"] == "core" && (grace.is_some() || p["set_plus"] != "any"))
        {
            return Err(err("AFFIX_QUERY_INVALID"));
        }
        if self.pc.is_some() {
            crate::pc30001::validate(&p).map_err(|_| err("AFFIX_BOUNDS"))?;
        } else if level > 180 || p.get("mode_mask").is_some() || p["set_plus"] != "any" {
            return Err(err("UNSUPPORTED_ROUTE"));
        }
        check_source(&self.path, &p["source_sha256"])?;
        let plain = save.as_bytes();
        let progress = nioh3_save::character::generation_progress(plain);
        let state = seeds::state_from_save(progress.as_ref(), &p)
            .map_err(|_| err("PROGRESS_UNAVAILABLE"))?;
        let skills = match self.pc {
            Some(e) => nioh3_save::character::learned_skill_keys(plain)
                .map(|s| s.intersection(&e.skills).copied().collect()),
            None => nioh3_save::character::admitted_accessory_skills(plain),
        };
        let context = EquipmentGenerationContext::for_hell(hell);
        let scan = Scan {
            material: Materializer {
                pc: self.pc,
                state,
                context,
                level,
                plus,
                rarity,
                params: &p,
            },
            wanted,
            grace,
            policy,
            started,
            deadline,
            ctx,
        };
        let mut work = resume(&self.cache, &p)?;
        let cancelled = || {
            json!({"equipment_affix":{"job_id":ctx.id,"query":p,"progress":state.progress,
            "generation_context":context.name(),"termination":"cancelled","advanced":false,"cursor":null,
            "rows":[],"choices":[],"graces":[],"counts":{"scope":0,"excluded":0,"unknown":0,"placeholders":0,
            "unsupported":0,"blocked":0,"pending":0,"exhausted":0,"scanned":0,"total":0,"matched":0,
            "elapsed_ms":started.elapsed().as_millis()}}})
        };
        if ctx.cancelled() {
            return Ok(cancelled());
        }
        if work.scope.is_none() {
            let mut scope = self.scope(&p)?;
            if verify {
                scope.ids.retain(|id| p["pick"]["item_id"] == *id);
            }
            scope.ids.dedup();
            work.scope = Some(scope);
        }
        if ctx.cancelled() {
            return Ok(cancelled());
        }
        let routes_before = work.routes.len();
        let before = work.resolved.len() + work.items.len();
        let scanned_before = work.items.values().map(|c| c.next).sum::<u32>();
        let Work {
            scope: roster,
            routes: projected,
            tables,
            items: coverage,
            resolved,
        } = &mut work;
        let roster = roster
            .as_mut()
            .ok_or_else(|| err("GENERATION_UNAVAILABLE"))?;
        roster.prioritize(resolved, coverage);
        let Scope { ids, reasons } = roster;
        let scope = ids.len();
        let prep_limit = started + Duration::from_millis(u64::from(policy.millis)) / 2;
        let mut params = p.clone();
        let mut routes = Vec::new();
        let rules = if let Some(pc) = self.pc {
            pc.rules()
        } else {
            crate::equipment_rules::rules(&self.root)
                .ok_or_else(|| err("GENERATION_UNAVAILABLE"))?
        };
        if scan
            .wanted
            .iter()
            .flatten()
            .any(|&effect| effect > 65535 || rules.effect(effect as u16).is_none())
        {
            return Err(err("AFFIX_QUERY_INVALID"));
        }
        for &id in ids.iter() {
            if resolved.contains(&id) || coverage.get(&id).is_some_and(|c| c.next == 65536) {
                continue;
            }
            if scan.stop() || (!catalog && !routes.is_empty() && Instant::now() >= prep_limit) {
                break;
            }
            if let Some(key) = projected.get(&id) {
                routes.push((id, key.clone()));
                continue;
            }
            if rules.item(id).is_none() {
                resolved.insert(id);
                reasons.unsupported += 1;
                continue;
            }
            if skills.is_none()
                && rules
                    .item(id)
                    .is_some_and(|i| i.needs_random_slot_skill_state())
            {
                resolved.insert(id);
                reasons.blocked += 1;
                continue;
            }
            params["item_id"] = json!(id);
            let key = if let Some(pc) = self.pc {
                let Ok(key) = pc.projection_key(&params, state) else {
                    resolved.insert(id);
                    reasons.unsupported += 1;
                    continue;
                };
                // A projection changes exactly the Grace membership and fifth-grade Hell lane.
                if !tables.contains_key(&key) {
                    if tables.len() >= 8 {
                        return Err(err("GENERATION_UNAVAILABLE"));
                    }
                    tables.insert(key.clone(), pc.project_tables(&key.0, key.1));
                }
                key
            } else {
                (vec![], false)
            };
            projected.insert(id, key.clone());
            routes.push((id, key));
        }
        let gens: BTreeMap<_, _> = tables
            .iter()
            .take_while(|_| !scan.stop())
            .filter_map(|(k, t)| self.pc.map(|pc| (k, pc.generator(t))))
            .collect();
        let mut lanes = Vec::new();
        let mut index = Index::default();
        let mut candidates = Vec::new();
        let mut last_prepared = None;
        for (id, key) in routes {
            if scan.stop() || (!catalog && !candidates.is_empty() && Instant::now() >= prep_limit) {
                break;
            }
            last_prepared = Some(id);
            let generator = if self.pc.is_some() {
                gens.get(&key)
                    .ok_or_else(|| err("GENERATION_UNAVAILABLE"))?
            } else {
                seeds::generator(&self.root)?
            };
            let grade = if hell && self.pc.is_some() {
                rarity.min(4)
            } else {
                rarity
            };
            let Ok(prepared) =
                seeds::prepare_with_skills(generator, id, grade, state, context, skills.as_ref())
            else {
                resolved.insert(id);
                reasons.unsupported += 1;
                continue;
            };
            let mut hell_skills = vec![];
            if hell {
                hell_skills = self.pc.map_or_else(
                    || seeds::natural_hell_skills(&self.root, id, level),
                    |e| e.hell_skills(id, level),
                );
                if hell_skills.is_empty()
                    || p.get("hell_skill")
                        .is_some_and(|s| !hell_skills.iter().any(|v| *s == *v))
                {
                    resolved.insert(id);
                    reasons.unsupported += 1;
                    continue;
                }
            }
            if let Some(pc) = self.pc {
                let item = pc.r.item(id).map_err(HostError::rejected)?;
                let eligible =
                    nioh3_pc30001::equipment_rules::set_bonus_plus_eligible(item, rarity);
                if (p["set_plus"] == "required" && !eligible)
                    || (p["set_plus"] == "excluded" && eligible)
                {
                    resolved.insert(id);
                    reasons.excluded += 1;
                    continue;
                }
            }
            if grace.is_some_and(|v| !prepared.possible_graces().any(|n| n == v)) {
                resolved.insert(id);
                reasons.excluded += 1;
                continue;
            }
            index.add(candidates.len(), scope, &prepared);
            candidates.push((id, generator, prepared, hell_skills));
        }
        Scope::advance(ids, last_prepared);
        let catalog_count = candidates.len();
        let catalog_incomplete = catalog && candidates.len() + resolved.len() < scope;
        for (i, (id, generator, prepared, skills)) in candidates.into_iter().enumerate() {
            if !catalog && !index.possible(i, &scan.wanted) {
                resolved.insert(id);
                reasons.excluded += 1;
                continue;
            }
            if catalog || coverage.get(&id).is_some_and(|c| c.next == 65536) {
                continue;
            }
            let mut c = coverage.remove(&id).unwrap_or_default();
            c.skills = skills;
            if verify {
                c.next = p["pick"]["seed"]
                    .as_u64()
                    .ok_or_else(|| err("AFFIX_QUERY_INVALID"))? as u32;
            }
            let end = (c.next + if verify { 1 } else { policy.seeds }).min(65536);
            lanes.push(Lane {
                generator,
                prepared,
                coverage: c,
                end,
            });
        }
        let (lanes, mut termination) = Queue::run(lanes, &scan)?;
        for lane in lanes {
            if ctx.cancelled() {
                break;
            }
            coverage.insert(lane.prepared.item_id(), lane.coverage);
        }
        let mut rows = vec![];
        let mut count_bytes = 0;
        let mut order: Vec<_> = coverage.iter_mut().filter(|(_, c)| c.dirty).collect();
        order.sort_by_key(|(id, c)| {
            (
                std::cmp::Reverse(c.best[0]["quality"].as_u64()),
                **id,
                c.best[0]["seed"].as_u64(),
            )
        });
        for (id, c) in order.into_iter().take(policy.items) {
            if ctx.cancelled() {
                break;
            }
            let row = json!({"item_id":id,"covered":c.next,"matches":c.matches,"empty":c.empty,"outcomes":c.best,"hell_skills":c.skills});
            count_bytes += row.to_string().len();
            if count_bytes > 480 * 1024 {
                break;
            }
            rows.push(row);
            c.dirty = false;
        }
        let classified = resolved.len() + coverage.len();
        let advanced = projected.len() > routes_before
            || classified > before
            || !rows.is_empty()
            || coverage.values().map(|c| c.next).sum::<u32>() > scanned_before;
        let exhausted = coverage.values().filter(|c| c.next == 65536).count();
        let matched = coverage.values().filter(|c| !c.best.is_empty()).count();
        let scanned = coverage.values().map(|c| c.next).sum::<u32>();
        let mut cursor = None;
        let mut choices = vec![];
        let mut graces = vec![];
        if ctx.cancelled() {
            return Ok(cancelled());
        }
        check_source(&self.path, &p["source_sha256"])?;
        let counts = json!({"scope":scope,"excluded":reasons.excluded,"unknown":reasons.unknown,"placeholders":reasons.placeholders,
            "unsupported":reasons.unsupported,"blocked":reasons.blocked,"exhausted":exhausted,
            "scanned":scanned,"total":scope*65536,"matched":matched,"elapsed_ms":started.elapsed().as_millis()});
        let blocked = reasons.blocked + reasons.unsupported > 0;
        let dirty = coverage.values().any(|c| c.dirty);
        let pending = if catalog {
            scope - classified - catalog_count
        } else {
            work.pending()
        };
        if ctx.cancelled() {
            return Ok(cancelled());
        }
        let mut continuation = None;
        if catalog {
            termination = if catalog_incomplete {
                "time_limit"
            } else {
                "catalog"
            };
            choices = index
                .bits
                .iter()
                .map(|(id, b)| [*id, b.iter().map(|n| n.count_ones()).sum()])
                .collect();
            graces = index.graces.into_iter().collect();
        } else if verify {
            if rows.first().is_none_or(|row| {
                row["outcomes"][0]["candidate_digest"] != p["pick"]["candidate_digest"]
            }) {
                return Err(err("AFFIX_PREVIEW"));
            }
            termination = "verified";
        } else if pending == 0 && !dirty {
            termination = if blocked { "blocked" } else { "exhausted" };
        } else {
            let token = new_snapshot_id();
            continuation = Some(Resume {
                token: token.clone(),
                expires: Instant::now() + Duration::from_secs(300),
                key: identity(&p),
                work,
            });
            cursor = Some(token);
        }
        let mut result = json!({"equipment_affix":{"job_id":ctx.id,"query":p,"progress":state.progress,"generation_context":context.name(),
        "termination":termination,"cursor":cursor,"rows":rows,"choices":choices,"graces":graces,
        "advanced":advanced,"counts":counts}});
        result["equipment_affix"]["counts"]["pending"] = json!(pending);
        if result.to_string().len() > 512 * 1024 {
            return Err(err("AFFIX_BOUNDS"));
        }
        if ctx.cancelled() {
            return Ok(cancelled());
        }
        if let Some(next) = continuation {
            *self.cache.lock().map_err(|_| err("AFFIX_BUSY"))? = Some(next);
        }
        Ok(result)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use nioh3_domain::equipment_generation::PlayerState;
    #[test]
    fn affix_short_preparation_resumes_at_unseen_identity() -> ResultOf<()> {
        let cache = Cache::default();
        let p = json!({"cursor":"short","policy":{"millis":1}});
        let mut work = Work::default();
        let mut ids = vec![1, 2, 3, 4];
        // The deadline interrupts preparation after two lanes. One finished
        // classification, and one has a partially scanned seed interval.
        Scope::advance(&mut ids, Some(2));
        work.resolved.insert(1);
        work.items.insert(
            2,
            Coverage {
                next: 64,
                ..Coverage::default()
            },
        );
        work.routes.insert(2, (vec![], false));
        work.scope = Some(Scope {
            ids,
            reasons: Reasons::default(),
        });
        *cache.lock().unwrap() = Some(Resume {
            expires: Instant::now() + Duration::from_secs(1),
            token: "short".into(),
            key: identity(&p),
            work,
        });
        let mut next = resume(&cache, &p)?;
        assert_eq!(next.pending(), 3);
        let scope = next.scope.as_mut().unwrap();
        scope.prioritize(&next.resolved, &next.items);
        assert_eq!(scope.ids, [3, 4, 2, 1]);
        assert_eq!(next.items[&2].next, 64);
        assert!(next.routes.contains_key(&2));
        Ok(())
    }
    #[test]
    fn affix_pending_is_unique_and_io_is_path_free() {
        let mut work = Work {
            scope: Some(Scope {
                ids: vec![9],
                reasons: Reasons::default(),
            }),
            ..Work::default()
        };
        assert_eq!(work.pending(), 1);
        work.items.insert(
            9,
            Coverage {
                next: 1,
                ..Coverage::default()
            },
        );
        assert_eq!(work.pending(), 1);
        work.items.get_mut(&9).unwrap().next = 65536;
        assert_eq!(work.pending(), 0);
        let error = check_source(
            &std::env::temp_dir().join("SENTINEL-ACCOUNT/missing.bin"),
            &Value::Null,
        )
        .unwrap_err();
        assert_eq!(error.job_code(), "SOURCE_STALE");
        assert_eq!(error.message, "SOURCE_STALE");
    }
    #[test]
    fn affix_cursor_expiry_cancellation_and_bounds() -> ResultOf<()> {
        let cache = Cache::default();
        let p = json!({"cursor":"a","snapshot_id":"s1","want":[[2,3],[3]],"mode_mask":2});
        let saved = |expires| {
            Some(Resume {
                expires,
                token: "a".into(),
                key: identity(&p),
                work: Work::default(),
            })
        };
        *cache.lock().unwrap() = saved(Instant::now() + Duration::from_secs(1));
        for field in ["snapshot_id", "want", "mode_mask", "cursor"] {
            let mut changed = p.clone();
            changed[field] = json!("changed");
            assert!(resume(&cache, &changed).is_err());
        }
        resume(&cache, &p)?;
        assert!(resume(&cache, &p).is_err());
        *cache.lock().unwrap() = saved(Instant::now());
        assert!(resume(&cache, &p).is_err());
        assert!(Policy::read(&json!({"policy":{"seeds":65537}})).is_err());
        let ctx = JobContext::affix_fixture(Arc::new(AtomicBool::new(true)));
        assert!(ctx.cancelled());
        Ok(())
    }
    #[test]
    fn affix_fixture_search_resume_verify_and_stale_source() -> ResultOf<()> {
        use nioh3_save::{codec::patch_user_checksum, crypto::encrypt_container, USER_SAVE_BYTES};
        let mut plain = vec![0u8; USER_SAVE_BYTES];
        plain[..6].copy_from_slice(b"RNNUSR");
        let mut tags = vec![0x59, 0xd3, 0xc2, 0xa6, 1, 0, 0, 0, 2];
        for (field, value) in [
            (0xd35eeef8u32, 6510u32),
            (0xcee5fd21, 7710),
            (0xb687d380, 0),
        ] {
            tags.extend(field.to_le_bytes());
            tags.extend([36, 0, 0, 0, 8, 0, 0, 0]);
            for i in 0..8 {
                tags.extend(if i == 4 { value } else { 0 }.to_le_bytes());
            }
        }
        plain[256..256 + tags.len()].copy_from_slice(&tags);
        let progress = nioh3_save::character::generation_progress(&plain).unwrap();
        assert_eq!(progress.highest_played(), 4);
        patch_user_checksum(&mut plain).unwrap();
        let bytes = encrypt_container(&plain).unwrap();
        let path = std::env::temp_dir().join(format!("affix-{}.bin", new_snapshot_id()));
        std::fs::write(&path, &bytes).unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let cache = Cache::default();
        let exe = crate::pc30001_test_input::game();
        let pc = exe
            .as_ref()
            .map(|file| {
                Equipment::load(file)
                    .map(|e| &*Box::leak(Box::new(e)))
                    .map_err(HostError::rejected)
            })
            .transpose()?;
        let source = || Source {
            path: path.clone(),
            root: root.clone(),
            pc,
            exe: exe.clone(),
            cache: cache.clone(),
        };
        let version = match (&pc, &exe) {
            (Some(_), Some(file)) => {
                let (a, b, c, d) = nioh3_runtime::file_version(file.to_str().unwrap())
                    .map_err(HostError::from_runtime)?
                    .tuple();
                GameFileVersion(a, b, c, d).dotted()
            }
            _ => "2.0.2.0".to_owned(),
        };
        let mut p = json!({"version":version,"context_digest":"b".repeat(64),
            "source_sha256":sha256_file(&path)?,"snapshot_id":"test","save_id":"test","target":"save","revision":1,"major":"weapon","subtype":1,
            "action":"catalog","level":170,"plus":0,"difficulty":4,"rarity":4,"hell":false,"set_plus":"any","want":[],
            "policy":{"seeds":256,"millis":15000,"items":2,"evaluations":65536,"alternatives":1}});
        if pc.is_some() {
            p["mode_mask"] = json!(1)
        }
        let contract = crate::Contract::load(&root.join("../packages/contracts")).unwrap();
        let save = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        let call = |p: &Value| -> ResultOf<Value> {
            let ctx = JobContext::affix_fixture(Arc::new(AtomicBool::new(false)));
            let result = source().run(p.clone(), &ctx, &save)?;
            let frame = json!({"protocol":1,"id":"test","ok":true,"result":result});
            assert!(contract.response_valid(&frame));
            let page = &result["equipment_affix"];
            eprintln!(
                "{} {} bytes {} termination={}",
                p["action"],
                result.to_string().len(),
                page["counts"],
                page["termination"]
            );
            Ok(page.clone())
        };
        let cancelled = JobContext::affix_fixture(Arc::new(AtomicBool::new(true)));
        let stopped = source().run(p.clone(), &cancelled, &save)?;
        assert_eq!(stopped["equipment_affix"]["termination"], "cancelled");
        assert!(cache.lock().unwrap().is_none());
        let catalog = call(&p)?;
        assert_eq!(catalog["termination"], "catalog");
        // A feasible union member is not necessarily drawn in this bounded pass.
        let state = seeds::state_from_save(Some(&progress), &p)?;
        let mut seed_owner = p.clone();
        seed_owner["item_id"] = json!(0x27bf);
        let tables;
        let local;
        let g = if let Some(e) = pc {
            tables = e.projected(&seed_owner, state)?;
            local = e.generator(&tables);
            &local
        } else {
            seeds::generator(&root)?
        };
        let prepared = seeds::prepare_with_skills(
            g,
            0x27bf,
            4,
            state,
            EquipmentGenerationContext::for_hell(false),
            None,
        )?;
        let known = prepared
            .generate(0)
            .iter()
            .find(|e| e.effect_id != EMPTY_ENTRY)
            .unwrap()
            .effect_id;
        assert!(catalog["choices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row[0] == known));
        p["action"] = json!("search");
        p["want"] = json!([[known]]);

        let page = call(&p)?;
        assert!(!page["rows"].as_array().unwrap().is_empty());
        let mut next = p.clone();
        next["cursor"] = page["cursor"].clone();
        let resumed = call(&next)?;
        assert!(resumed["counts"]["scanned"].as_u64() > page["counts"]["scanned"].as_u64());
        assert_eq!(resumed["advanced"], true);
        if pc.is_some() {
            for set in [42913, 44682, 24986] {
                let mut q = p.clone();
                q.as_object_mut().unwrap().remove("subtype");
                q["major"] = json!("armor");
                q["set_id"] = json!(set);
                let roster = source().scope(&q)?;
                assert!(!roster.ids.is_empty());
                for id in roster.ids {
                    assert_eq!(CATALOG.get().unwrap().items[&id].set_id, set);
                }
            }
        }
        let mut short = p.clone();
        short["policy"]["millis"] = json!(1);
        let short_page = call(&short)?;
        assert!(short_page["counts"]["pending"].as_u64() <= short_page["counts"]["scope"].as_u64());
        short["cursor"] = short_page["cursor"].clone();
        let again = call(&short)?;
        assert!(again["counts"]["pending"].as_u64() <= again["counts"]["scope"].as_u64());
        assert!(cache.lock().unwrap().as_ref().unwrap().work.scope.is_some());
        assert_eq!(again["advanced"], false);
        let best = &page["rows"][0]["outcomes"][0];
        p["action"] = json!("verify");
        p["pick"] = json!({"seed":best["seed"],"item_id":best["item_id"],"candidate_digest":best["candidate_digest"]});
        assert_eq!(&call(&p)?["rows"][0]["outcomes"][0], best);
        p["pick"]["candidate_digest"] = json!("0".repeat(64));
        assert_eq!(call(&p).unwrap_err().code, Some("AFFIX_PREVIEW"));
        p["source_sha256"] = json!("A".repeat(64));
        assert_eq!(call(&p).unwrap_err().code, Some("SOURCE_STALE"));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(&path).unwrap();
        Ok(())
    }

    #[test]
    fn affix_exhaustive_oracle() -> ResultOf<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let pc = crate::pc30001_test_input::game()
            .map(|path| Equipment::load(&path).map_err(HostError::rejected))
            .transpose()?;
        for engine in [None, pc.as_ref()] {
            if engine.is_none() && pc.is_none() {
                eprintln!("PC2 fixture only")
            }
            let state = PlayerState {
                type_class: 3,
                progress: [6510, 7710, 0, 7710],
            };
            let id = 0x27bfu16;
            let mut p = json!({"item_id":id,"rarity":4,"level":170,"plus":0,"difficulty":3,"progress":state.progress,"limit":4,"set_plus":"any"});
            if engine.is_some() {
                p["mode_mask"] = json!(1);
            }
            let projected;
            let local;
            let generator = if let Some(e) = engine {
                projected = e.projected(&p, state)?;
                local = e.generator(&projected);
                &local
            } else {
                seeds::generator(&root)?
            };
            let context = EquipmentGenerationContext::for_hell(false);
            let prepared = seeds::prepare_with_skills(generator, id, 4, state, context, None)?;
            let mut index = Index::default();
            index.add(0, 1, &prepared);
            let effect = prepared
                .generate(0)
                .iter()
                .find(|e| e.effect_id != EMPTY_ENTRY)
                .unwrap()
                .effect_id;
            let wanted = vec![vec![65534, effect], vec![effect]];
            assert!(index.possible(0, &wanted));
            p["want"] = json!(wanted);
            let expected = seeds::equipment_seeds_json_for(&root, &p, engine)?;
            let cancel = Arc::new(AtomicBool::new(false));
            let ctx = JobContext::affix_fixture(cancel.clone());
            let started = Instant::now();
            let scan = Scan {
                material: Materializer {
                    pc: engine,
                    state,
                    context,
                    level: 170,
                    plus: 0,
                    rarity: 4,
                    params: &p,
                },
                wanted,
                grace: None,
                policy: Policy {
                    alternatives: 3,
                    ..Policy::read(&p)?
                },
                started,
                deadline: started + Duration::from_secs(180),
                ctx: &ctx,
            };
            let mut lane = Lane {
                generator,
                prepared,
                coverage: Coverage::default(),
                end: 65536,
            };
            assert_eq!(scan.chunk(&mut lane, 256)?, 256);
            cancel.store(true, Ordering::SeqCst);
            assert_eq!(scan.chunk(&mut lane, 256)?, 0);
            cancel.store(false, Ordering::SeqCst);
            let (lanes, _) = Queue::run(vec![lane], &scan)?;
            let c = &lanes[0].coverage;
            assert_eq!(c.next, 65536);
            assert_eq!(expected["empty"], c.empty);
            assert_eq!(expected["matches"], c.matches);
            assert_eq!(expected["outcomes"].as_array().unwrap().len(), c.best.len());
            for (n, hit) in c.best.iter().enumerate() {
                assert_eq!(
                    hit["candidate_digest"],
                    expected["outcomes"][n]["candidate_digest"]
                );
                assert_eq!(hit["seed"], expected["outcomes"][n]["seed"]);
                let mut request = p.clone();
                for key in ["seed", "level", "plus", "candidate_digest"] {
                    request[key] = hit[key].clone()
                }
                request["generation_context"] = json!(context.name());
                request["generation_progress"] = json!(state.progress);
                request["generation_level"] = json!(170);
                let raw =
                    seeds::generated_record_with_skills_for(&root, &request, state, None, engine)?;
                assert_eq!(seeds::comparison(&raw)?["slots"], hit["slots"]);
            }
            eprintln!(
                "pc3={} matched={} empty={} verified={} elapsed_ms={}",
                engine.is_some(),
                c.matches,
                c.empty,
                c.best.len(),
                started.elapsed().as_millis()
            );
            if pc.is_none() {
                break;
            }
        }
        Ok(())
    }
}
