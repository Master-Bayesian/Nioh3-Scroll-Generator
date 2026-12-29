//! Read-only combat trial. No path, inventory key, serial, raw record, or write
//! token crosses this boundary. A row number belongs only to this snapshot.
use super::read_scope::{Disposition, Scope};
use super::*;
use nioh3_pc30001::{
    combat::{
        action::{style, Book},
        contact::Art,
        direct::Model,
        equipment::{Builder, Skipped},
        groups::REDUCTION,
        hit::{Correction, REFERENCE_DEFENSE},
        profile::{read_spirits, Actor},
        rank::{Goal, Line, Trial},
        search::{Bag, Engine, Entry, Policy},
        series::{Route, Series, ROUTES},
        solver::{Execution, Pick, Plan},
        tables::Tables,
        water::{History, Tariff},
        Issue,
    },
    Catalog, Locale,
};
use std::path::Path;

#[derive(serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Menu,
    Search {
        family: u8,
        attack: Attack,
        prior: u8,
        #[serde(default)]
        different_cores: bool,
        freeze_cores: bool,
        keep_worn: bool,
        cap: Option<u16>,
        weapon: Option<u16>,
    },
}
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Attack {
    Series { start: u16 },
    Direct { action: u16, contact: u16 },
}

#[derive(Default)]
struct Stock {
    bag: Bag,
    held: usize,
    scrolls: usize,
    ambiguous: usize,
    omitted: usize,
    tails: usize,
    other: usize,
    positions: Vec<usize>,
}
fn active_actor(s: &ReadOnlySnapshot, plain: &[u8]) -> Result<Actor> {
    let ranges = tag_ranges(plain).map_err(|_| ReadIssue::Stage.error())?;
    let field = |k| {
        ranges
            .get(&k)
            .and_then(|v| plain.get(v.clone()))
            .ok_or_else(|| ReadIssue::Stage.error())
    };
    let stage = match field(0xa6c2d359)? {
        [n] => *n,
        _ => return Err(ReadIssue::Stage.error()),
    };
    let threshold = u16::from_le_bytes(
        field(0x2441b18a)?
            .try_into()
            .map_err(|_| ReadIssue::Stage.error())?,
    );
    let a = &s.active;
    let roster = read_spirits(a.guardians, field(0x618d6712)?)
        .map_err(|_| ReadIssue::CombatActor.error())?;
    Ok(Actor {
        stage,
        level: a.level,
        attributes: a.attributes,
        threshold,
        roster,
        prestige: a.config.prestige.clone(),
        ranks: a.config.skills.clone(),
    })
}
fn inventory(s: &ReadOnlySnapshot, builder: &Builder<'_>) -> Result<Stock> {
    let r = builder.r;
    let scope = Scope::resolve(s).map_err(ReadIssue::error)?;
    let mut data = Stock::default();
    for (ordinal, row) in s.inventory.iter().enumerate() {
        let scroll = match row.bank {
            Bank::Storage => continue,
            Bank::Held => {
                data.held += 1;
                false
            }
            Bank::ScrollMain => {
                data.scrolls += 1;
                true
            }
        };
        let p = &row.payload;
        let kind = scope.get(ordinal);
        let worn = kind.slots();
        let mut mask = 0u32;
        for pos in 0..30 {
            if scroll == matches!(pos, 10 | 21)
                && p.preset_eligible(ItemRole::at(pos))
                && r.item_fits_slot_and_style(p.id(), pos)
            {
                mask |= 1 << pos;
            }
        }
        if worn & !mask != 0 {
            return Err(ReadIssue::Role.error());
        }
        if mask == 0 {
            continue;
        }
        match kind {
            Disposition::Exclude => {
                data.omitted += 1;
                continue;
            }
            Disposition::Active {
                physical_only: true,
                ..
            } => {
                mask = worn;
                data.ambiguous += 1;
            }
            Disposition::Active {
                physical_only: false,
                ..
            }
            | Disposition::Candidate => {}
        }
        let gear = match builder.item(&p.0) {
            Ok(gear) => gear,
            Err(_) if worn == 0 => {
                data.omitted += 1;
                continue;
            }
            Err(e) => return Err(reason(e).error()),
        };
        for skipped in gear.omissions.iter().flatten() {
            match skipped {
                Skipped::EmptyTail => data.tails += 1,
                Skipped::Wide | Skipped::Unknown | Skipped::Value => data.other += 1,
            }
        }
        let entry = Entry { gear, slots: mask };
        if !entry.known() {
            if worn != 0 {
                return Err(ReadIssue::CombatEffect.error());
            }
            data.omitted += 1;
            continue;
        }
        let id = u16::try_from(data.bag.entries.len()).map_err(|_| ReadIssue::Pool.error())?;
        for (pos, v) in data.bag.active.iter_mut().enumerate() {
            if worn & (1 << pos) != 0 {
                *v = Some(id);
            }
        }
        data.positions.push(row.index);
        data.bag.entries.push(entry);
    }
    if data
        .bag
        .active
        .iter()
        .zip(&s.active.positions)
        .any(|(a, b)| a.is_none() != b.is_none())
    {
        return Err(ReadIssue::Links.error());
    }
    data.bag.check().map_err(|e| reason(e).error())?;
    Ok(data)
}
fn reason(e: Issue) -> ReadIssue {
    match e {
        Issue::Layout => ReadIssue::Tables,
        Issue::UnknownItem => ReadIssue::CombatItem,
        Issue::Range | Issue::Growth => ReadIssue::CombatGrowth,
        Issue::Unsupported => ReadIssue::CombatEffect,
        Issue::Conflict => ReadIssue::CombatReplay,
        Issue::Eligibility => ReadIssue::CombatAction,
    }
}
fn owns(a: &Actor, k: u16) -> bool {
    k != 0
        && a.ranks
            .iter()
            .any(|&[id, n, on]| id == k && n != 0 && on != 0)
}
impl Stock {
    fn row(&self, id: u16) -> Result<Value> {
        let x = self.bag.get(id).map_err(|e| reason(e).error())?;
        let gear = &x.gear;
        Ok(
            json!({"row":id,"position":self.positions[usize::from(id)],"item":gear.id,
            "level":gear.level,"plus":gear.reinforcement,"marker":gear.marker_effect,
            "upgraded":gear.plus,"reducer":gear.lines().any(|(key,_)|key==REDUCTION)}),
        )
    }
}
// The catalog has an English sentinel for skill key zero. A normal swing
// needs its own action type, never the message for a null parent.
fn move_label(name: &str) -> bool {
    name.chars().any(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
        && !name.to_ascii_uppercase().contains("DUMMY")
}
fn menu(data: &Stock, builder: &Builder<'_>, exe: &Path) -> Result<Value> {
    let actor = builder.actor;
    let books = Book::all(exe, builder.tables).map_err(|_| ReadIssue::CombatMotions.error())?;
    let catalog = Catalog::load(exe, Locale::Chinese).map_err(|_| ReadIssue::Catalog.error())?;
    let mut families = Vec::new();
    for book in books {
        let style = book.style;
        let family = book.family;
        let weapons = data
            .bag
            .weapons(family, None)
            .map_err(|e| reason(e).error())?
            .into_iter()
            .map(|i| data.row(i))
            .collect::<Result<Vec<_>>>()?;
        let mut actions = Vec::new();
        for a in book.actions.iter().filter(|a| !a.contacts.is_empty()) {
            let name = [a.art.key, a.art.parent]
                .into_iter()
                .filter(|&k| k != 0)
                .filter_map(|k| catalog.skills.get(&k))
                .find(|s| move_label(s))
                .map_or("", String::as_str);
            let kind = match a.art.kind {
                Art::Normal => "skill",
                Art::Modified => "variant",
                Art::Hell => "hell",
                Art::None if a.attack_kind & 2 != 0 => "heavy",
                Art::None if a.attack_kind & 1 != 0 => "quick",
                Art::None => "other",
            };
            let known =
                a.art.kind == Art::None || owns(actor, a.art.key) || owns(actor, a.art.parent);
            let hits = a
                .contacts
                .iter()
                .map(
                    |h| json!({"ordinal":h.ordinal,"frame":h.first_frame,"unarmed":h.uses_unarmed}),
                )
                .collect::<Vec<_>>();
            actions.push(json!({"index":a.index,"name":name,"kind":kind,"enabled":known,"air":a.airborne,"hits":hits}));
        }
        let mut routes = Vec::new();
        for route in ROUTES
            .into_iter()
            .filter(|q| q.family == family && !q.paid())
        {
            let program = route
                .resolve(&book)
                .map_err(|_| ReadIssue::CombatMotions.error())?;
            let first = program
                .actions()
                .next()
                .ok_or(ReadIssue::CombatMotions.error())?;
            let enabled = program
                .actions()
                .all(|a| a.art.kind == Art::None || owns(actor, a.art.key));
            routes.push(json!({"start":route.start,"action":first.index,"paid":route.paid(),"templates":route.templates(),"enabled":enabled}));
        }
        families.push(json!({"family":family,"style":style,"weapons":weapons,"actions":actions,"routes":routes}));
    }
    Ok(
        json!({"kind":"menu","held":data.held,"scrolls":data.scrolls,"admitted":data.bag.entries.len(),
        "ambiguous":data.ambiguous,"excluded":data.omitted,"tails":data.tails,"other":data.other,
        "water":owns(actor,0x98cf),"upgrade":owns(actor,0x2e74),"active":data.bag.active,"families":families}),
    )
}

fn metrics(e: Line) -> Value {
    json!({"first":e.first,"six":e.six,"total":e.total,"hits":e.hits,"window":e.window})
}
fn preview(data: &Stock, engine: &Engine<'_>, p: Pick) -> Result<Value> {
    let eval = engine
        .evaluate_at(p.key, p.hand, None)
        .map_err(|e| reason(e).error())?;
    if eval.line != p.line {
        return Err(ReadIssue::CombatReplay.error());
    }
    let a = &eval.assembly;
    let style = usize::from(a.style);
    let active = &a.sets[style];
    let refs = data.bag.references(engine.baseline, p.key);
    let gear = refs
        .iter()
        .map(|id| match id {
            Some(i) => data.row(*i),
            None => Ok(Value::Null),
        })
        .collect::<Result<Vec<_>>>()?;
    let mut sets = Vec::new();
    for page in [style, 1 - style] {
        let foreign = page != style;
        let set = &a.sets[page];
        let rewards = set
            .rewards(engine.model.tables, foreign)
            .map_err(|e| reason(e).error())?;
        for entry in &set.pieces {
            let mut tiers = Vec::new();
            for t in rewards.iter().filter(|r| r.id.side == entry.side) {
                let without = engine
                    .evaluate_at(p.key, p.hand, Some(t.id))
                    .ok()
                    .map(|e| metrics(e.line));
                tiers.push(
                    json!({"count":t.threshold,"plus":t.plus_only,"group":t.key,"without":without}),
                );
            }
            if foreign && tiers.is_empty() {
                continue;
            }
            let mut positions = Vec::new();
            let mut alias = 0;
            for (i, slot) in
                refs.iter()
                    .enumerate()
                    .skip(page * 11)
                    .take(if foreign { 10 } else { 11 })
            {
                if let Some(id) = slot {
                    let g = &data.bag.get(*id).map_err(|e| reason(e).error())?.gear;
                    if g.marker == entry.side && g.level != 0 {
                        alias = g.marker_effect;
                        positions.push(i);
                    }
                }
            }
            if alias == 0 || entry.count() == 0 {
                continue;
            }
            sets.push(
                json!({"marker":alias,"count":entry.count(),"plus":entry.enhanced(),
                "foreign":foreign,"reduced":set.reduction,"positions":positions,"tiers":tiers}),
            );
        }
    }
    let v = eval.vitals;
    let mut phases = Vec::new();
    let mut split = Vec::new();
    let ending = 0;
    let core = a.groups.get(0xe2cd);
    let prior = engine.trial.prior();
    let history = History::new(&a.groups, prior).map_err(|e| reason(e).error())?;
    match &engine.trial {
        Trial::Water(_) => return Err(ReadIssue::CombatAction.error()),
        Trial::Series(s) => {
            let score=s.trace(a,v,engine.window,|step|{
                if step.ticks>0{
                    phases.push(json!({"phase":step.phase,"before":step.before,"cost":step.cost,"after":step.after,
                        "contacts":step.count,"ticks":step.ticks,"carry":step.carry}));
                }
                for h in &step.hits[..step.count]{split.push([h.physical,h.element,0]);}
            }).map_err(|e|reason(e).error())?;
            if score.total != p.line.total
                || score.window != p.line.window
                || score.six != p.line.six
            {
                return Err(ReadIssue::CombatReplay.error());
            }
        }
        Trial::Contact {
            model, action, hit, ..
        } => {
            let positive =
                u8::from(history.damage_stacks() > 0) + u8::from(history.cost_stacks() > 0);
            let hit = model
                .contact(a, v, action, hit, positive)
                .and_then(|d| d.settle(history.coefficient(core as f32 * 0.001)))
                .map_err(|e| reason(e).error())?;
            split.push([
                hit.physical,
                hit.element,
                u32::from(history.damage_stacks()),
            ]);
        }
    }
    if split.len() != p.line.hits as usize
        || split
            .iter()
            .map(|h| u64::from(h[0]) + u64::from(h[1]))
            .sum::<u64>()
            != u64::from(p.line.total)
    {
        return Err(ReadIssue::CombatReplay.error());
    }
    let without_reduction = if active.reduction {
        engine.without_reduction(p.key, p.hand).ok().map(metrics)
    } else {
        None
    };
    Ok(
        json!({"gear":gear,"hand":p.hand,"sets":sets,"reduction":active.reduction,"without_reduction":without_reduction,"hp":v.hp,"ki":v.ki,
        "attack":a.attack,"defense":v.defense,"agility":v.agility,"weight":a.weight,"capacity":v.capacity,
        "first":p.line.first,"six":p.line.six,"hits":p.line.hits,"window":p.line.window,"total":p.line.total,
        "changes":p.changes,"versatile":a.groups.lookup(0x8235).is_some(),"core":core,"ending":ending,
        "phases":phases,"split":split}),
    )
}

fn solve(data: &Stock, engine: &Engine<'_>) -> Result<Value> {
    let report = engine
        .run(Execution::default())
        .map_err(|e| reason(e).error())?;
    let mut recipes = Vec::new();
    let mut seen = BTreeMap::<(Plan, usize), usize>::new();
    let mut add = |pick: Pick| -> Result<usize> {
        if let Some(&i) = seen.get(&(pick.key, pick.hand)) {
            return Ok(i);
        }
        let i = recipes.len();
        recipes.push(preview(data, engine, pick)?);
        seen.insert((pick.key, pick.hand), i);
        Ok(i)
    };
    let base = add(report.base)?;
    let mut goals = Vec::new();
    for g in report.leads {
        let goal = match g.goal {
            Goal::Window => "window",
            Goal::Opening => "opening",
            Goal::Duration => "duration",
            Goal::Length => return Err(ReadIssue::CombatAction.error()),
        };
        goals.push(json!({"goal":goal,"best":add(g.best)?,"minimal":add(g.minimal)?,
            "same_sets":add(g.same_sets)?,"same_gear":add(g.same_gear)?,"same_cores":add(g.same_cores)?}));
    }
    let (route, action, contact) = match &engine.trial {
        Trial::Series(s) if !s.program.route.paid() => (Some(s.program.route.start), None, None),
        Trial::Contact { action, hit, .. } => (None, Some(action.index), Some(hit.ordinal)),
        Trial::Series(_) | Trial::Water(_) => return Err(ReadIssue::CombatAction.error()),
    };
    report
        .proof
        .verify(report.volume)
        .map_err(|_| ReadIssue::CombatReplay.error())?;
    if report.volume == 0 || report.diagrams == 0 || report.nodes == 0 || report.branches == 0 {
        return Err(ReadIssue::CombatReplay.error());
    }
    let coverage = if data.omitted == 0 && data.ambiguous == 0 {
        "exact"
    } else {
        "restricted"
    };
    let proof = report.proof;
    Ok(
        json!({"kind":"result","route":route,"action":action,"contact":contact,"family":engine.family.family,"hand":engine.baseline.hand,
        "style":engine.baseline.style,"changed_weapon":engine.baseline.changed_weapon,
        "defense":REFERENCE_DEFENSE,"prior":engine.trial.prior(),"base":base,"goals":goals,"recipes":recipes,
        "coverage":coverage,"volume":report.volume.to_string(),
        "proof":{"method":"mask_dp_v1","scored":proof.leaves.to_string(),
            "equivalent":proof.equivalent.to_string(),"dominated":proof.dominated.to_string(),
            "pruned":proof.bounded.to_string(),"diagrams":report.diagrams,"nodes":report.nodes,
            "branches":report.branches.to_string()},
        "slots":engine.domain.slots.each_ref().map(Vec::len)}),
    )
}

pub(super) fn project(
    s: &ReadOnlySnapshot,
    r: &Resources,
    plain: &[u8],
    exe: &Path,
    input: &Value,
) -> Result<Value> {
    let request: Request =
        serde_json::from_value(input.clone()).map_err(|_| ReadIssue::CombatAction.error())?;
    let actor = active_actor(s, plain)?;
    let tables = Tables::read(exe, r).map_err(|_| ReadIssue::Tables.error())?;
    let builder = Builder::read(r, &tables, &actor).map_err(|e| reason(e).error())?;
    let data = inventory(s, &builder)?;
    match request {
        Request::Menu => menu(&data, &builder, exe),
        Request::Search {
            family,
            attack,
            prior,
            different_cores,
            freeze_cores,
            keep_worn,
            cap,
            weapon,
        } => {
            if prior > 9 || style(family).is_err() {
                return Err(ReadIssue::CombatAction.error());
            }
            let correction = Correction::read(r).map_err(|e| reason(e).error())?;
            let tariff = Tariff::read(r).map_err(|e| reason(e).error())?;
            let book;
            let trial = match attack {
                Attack::Series { start } => {
                    if prior != 0 {
                        return Err(ReadIssue::CombatAction.error());
                    }
                    let definition =
                        Route::find(family, start).map_err(|_| ReadIssue::CombatAction.error())?;
                    book = Book::load(exe, &tables, family)
                        .map_err(|_| ReadIssue::CombatMotions.error())?;
                    if definition.paid() {
                        return Err(ReadIssue::CombatAction.error());
                    }
                    let program = definition
                        .resolve(&book)
                        .map_err(|_| ReadIssue::CombatMotions.error())?;
                    if !program
                        .actions()
                        .all(|a| a.art.kind == Art::None || owns(&actor, a.art.key))
                    {
                        return Err(ReadIssue::CombatAction.error());
                    }
                    Trial::Series(Series {
                        program,
                        model: Model {
                            r,
                            actor: &actor,
                            correction: &correction,
                        },
                        tariff: &tariff,
                    })
                }
                Attack::Direct { action, contact } => {
                    book = Book::load(exe, &tables, family)
                        .map_err(|_| ReadIssue::CombatMotions.error())?;
                    let action = book
                        .action(action)
                        .map_err(|_| ReadIssue::CombatAction.error())?;
                    let hit = action
                        .contact(contact)
                        .map_err(|_| ReadIssue::CombatAction.error())?;
                    Trial::Contact {
                        model: Model {
                            r,
                            actor: &actor,
                            correction: &correction,
                        },
                        action,
                        hit,
                        prior,
                    }
                }
            };
            let policy = Policy {
                weapon,
                cap,
                keep_worn,
                freeze_cores,
                different_cores,
            };
            let engine = Engine::bind(&builder, &data.bag, family, policy, trial)
                .map_err(|e| reason(e).error())?;
            solve(&data, &engine)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::move_label;
    #[test]
    fn route_queries_carry_no_client_timing_or_damage() {
        let parse = |raw: &str| serde_json::from_str::<super::Attack>(raw).is_ok();
        assert!(!parse(r#"{"kind":"water"}"#));
        assert!(parse(r#"{"kind":"series","start":25036}"#));
        assert!(!parse(r#"{"kind":"series","start":25263,"hits":200}"#));
        assert!(!parse(r#"{"kind":"series","start":-1}"#));
        assert!(!parse(r#"{"kind":"series"}"#));
    }
    #[test]
    fn placeholders_do_not_rename_weapon_actions() {
        assert!(!move_label(""));
        assert!(!move_label("SKILL NAME DUMMY"));
        assert!(move_label("\u{6c34}\u{5f62}\u{5251}"));
    }
}
