//! Private comparison helper for the complete assembly with original arithmetic controls.
use nioh3_pc30001::{
    combat::{
        action::Book,
        direct::Model,
        equipment::Builder,
        hit::Correction,
        profile::{read_spirits, Actor},
        rank::Trial,
        search::{Bag, Engine, Entry, Policy, References},
        series::{Route, Series},
        solver::{Limit, Pick},
        tables::Tables,
        water::{Tariff, Water},
    },
    Resources,
};
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Owned {
    rows: Vec<Row>,
    active: References,
    fields: BTreeMap<String, String>,
    guardians: [u32; 2],
    stats: [u32; 7],
    skills: Vec<[u16; 3]>,
    prestige: Vec<[u16; 2]>,
    level: u32,
}
#[derive(Deserialize)]
struct Row {
    raw: String,
    slots: Vec<usize>,
}
#[derive(Deserialize)]
struct Control {
    family: u8,
    action: Option<[u16; 2]>,
    weapon: Option<u16>,
    cap: Option<u16>,
    #[serde(default)]
    different_cores: bool,
    route: Option<u16>,
    #[serde(default)]
    prior: u8,
    #[serde(default)]
    freeze: bool,
    #[serde(default)]
    keep: bool,
    limit: Option<usize>,
    threads: Option<usize>,
}
fn parse(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return Err("invalid fixture".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&s[i..i + 2], 16)?))
        .collect()
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 5 {
        return Err("expected game, local fixture, comparison and output".into());
    }
    let exe = Path::new(&args[1]);
    let owned: Owned = serde_json::from_slice(&fs::read(&args[2])?)?;
    let r = Resources::load(exe)?;
    let t = Tables::read(exe, &r).map_err(|e| format!("catalog {e:?}"))?;
    let field = |k: &str| parse(owned.fields.get(k).ok_or("missing field")?);
    let roster =
        read_spirits(owned.guardians, &field("618d6712")?).map_err(|e| format!("{e:?}"))?;
    let actor = Actor {
        stage: field("a6c2d359")?[0],
        level: owned.level,
        attributes: owned.stats,
        roster,
        threshold: u16::from_le_bytes(field("2441b18a")?.as_slice().try_into()?),
        prestige: owned.prestige.clone(),
        ranks: owned.skills.clone(),
    };
    let builder = Builder::read(&r, &t, &actor).map_err(|e| format!("builder {e:?}"))?;

    let mut bag = Bag {
        active: owned.active,
        entries: Vec::new(),
    };
    for (i, item) in owned.rows.iter().enumerate() {
        let gear = builder
            .item(parse(&item.raw)?.as_slice().try_into()?)
            .map_err(|e| format!("item {i} {e:?}"))?;
        let slots = item.slots.iter().fold(0u32, |v, j| v | (1 << j));
        bag.entries.push(Entry { gear, slots });
    }
    bag.check().map_err(|e| format!("input {e:?}"))?;
    let correction = Correction::read(&r).map_err(|e| format!("math {e:?}"))?;
    let tariff = Tariff::read(&r).map_err(|e| format!("tariff {e:?}"))?;
    let controls: Vec<Control> = serde_json::from_slice(&fs::read(&args[3])?)?;
    let books = Book::all(exe, &t).map_err(|e| format!("books {e:?}"))?;
    let mut output = Vec::new();
    for c in controls {
        let book = books.get(usize::from(c.family)).ok_or("family")?;
        let policy = Policy {
            weapon: c.weapon,
            different_cores: c.different_cores,
            cap: c.cap,
            keep_worn: c.keep,
            freeze_cores: c.freeze,
        };
        let trial = if let Some(start) = c.route {
            if c.prior != 0 || c.action.is_some() {
                return Err("neutral route".into());
            }
            let program = Route::find(c.family, start)
                .and_then(|v| v.resolve(book))
                .map_err(|e| format!("route {} {e:?}", start))?;
            Trial::Series(Series {
                program,
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                tariff: &tariff,
            })
        } else if let Some([i, j]) = c.action {
            let action = if i == u16::MAX {
                book.actions
                    .iter()
                    .find(|a| !a.contacts.is_empty())
                    .ok_or("empty")?
            } else {
                book.action(i).map_err(|_| "action")?
            };
            let hit = if j == u16::MAX {
                action.contacts.first().ok_or("first")?
            } else {
                action.contact(j).map_err(|_| "contact")?
            };
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action,
                hit,
                prior: c.prior,
            }
        } else {
            Trial::Water(Water {
                r: &r,
                actor: &actor,
                correction: &correction,
                tariff: &tariff,
                prior: c.prior,
                upgraded: actor
                    .ranks
                    .iter()
                    .any(|&[k, n, on]| k == 0x2e74 && n != 0 && on != 0),
            })
        };
        if bag
            .weapons(c.family, c.cap)
            .map_err(|_| "family")?
            .is_empty()
        {
            eprintln!("no weapon {}", c.family);
            continue;
        }
        let engine = Engine::bind(&builder, &bag, c.family, policy, trial)
            .map_err(|e| format!("bound {e:?}"))?;
        let mut limits = Limit::default();
        if let Some(n) = c.limit {
            limits.proposals = n;
        }
        if let Some(n) = c.threads {
            limits.threads = n;
        }
        let start = Instant::now();
        let results = engine
            .run(limits)
            .map_err(|e| format!("solver {} {e:?}", c.family))?;
        let duration = start.elapsed().as_millis();
        let mut picks = Vec::new();
        let mut record = |label: String, p: Pick| -> Result<()> {
            let refs = bag.references(engine.baseline, p.key);
            let e = engine.evaluate(p.key, None).map_err(|_| "evaluation")?;
            let a = e.assembly;
            let v = e.vitals;
            let set = &a.sets[usize::from(book.style)];
            let sides = set
                .pieces
                .iter()
                .map(|z| [u32::from(z.side), z.count(), z.enhanced()])
                .collect::<Vec<_>>();
            let tiers = set
                .rewards(&t, false)
                .map_err(|_| "tiers")?
                .iter()
                .map(|z| [u32::from(z.id.side), z.threshold, u32::from(z.key), z.raw])
                .collect::<Vec<_>>();
            let mut damage = Vec::new();
            let mut split = Vec::new();
            let mut payments = Vec::new();
            if let Trial::Water(w) = &engine.trial {
                w.trace(&a, v, |pair| damage.extend(pair.hits.map(|h| h.total())))
                    .map_err(|_| "replay")?;
                if damage.iter().sum::<u64>() != u64::from(p.line.total) {
                    return Err("sum".into());
                }
            }
            if let Trial::Series(s) = &engine.trial {
                let eval = s
                    .trace(&a, v, engine.window, |step| {
                        for h in &step.hits[..step.count] {
                            damage.push(h.total());
                            split.push([h.physical, h.element]);
                        }
                        if step.ticks != 0 {
                            payments.push((
                                step.phase,
                                step.ticks,
                                step.before.to_bits(),
                                step.cost.to_bits(),
                                step.after.to_bits(),
                                step.count,
                                step.carry,
                                step.per.to_bits(),
                            ));
                        }
                    })
                    .map_err(|_| "sequence")?;
                if damage.iter().sum::<u64>() != u64::from(eval.total) || eval.hits != p.line.hits {
                    return Err("sequence sum".into());
                }
            }
            picks.push(json!({"label":label,"payments":payments,"split":split,"refs":refs,"atk":a.attack,"hp":v.hp,"ki":v.ki,
                "defense":v.defense,"agility":v.agility,"weight":a.weight,"capacity":v.capacity,
                "sets":sides,"tiers":tiers,"reduced":set.reduction,"damage":damage,
                "window":p.line.window,"first":p.line.first,"six":p.line.six,"total":p.line.total,"hits":p.line.hits,
                "groups":a.groups.rows().collect::<Vec<_>>()}));
            Ok(())
        };
        record("base".to_owned(), results.base)?;
        for l in &results.leads {
            for (label, pick) in [
                ("best", l.best),
                ("cores", l.same_cores),
                ("page", l.same_gear),
                ("minimal", l.minimal),
                ("sets", l.same_sets),
            ] {
                record(format!("{:?}-{label}", l.goal), pick)?;
            }
        }
        eprintln!("level={} family={} time={duration}ms checked={} rejected={} seeds={} sides={} base={} best={} total={}",
            actor.level,c.family,results.evaluated,results.skipped,results.set_seeds,results.sides,results.base.line.six,
            results.leads[0].best.line.six,results.leads.get(1).unwrap_or(&results.leads[0]).best.line.total);
        output.push(json!({"f":c.family,"route":c.route,"action":c.action,"prior":c.prior,"frozen":c.freeze,"keep":c.keep,"cap":c.cap,
            "duration":duration,"hand":engine.baseline.hand,"count":results.volume.map(|v|v.to_string()),
            "tested":results.evaluated,"excluded":results.skipped,"sets":results.sides,"seeds":results.set_seeds,"pairs":results.pair_seeds,
            "slots":engine.domain.slots.each_ref().map(Vec::len),"picks":picks}));
    }
    serde_json::to_writer(fs::File::create(&args[4])?, &output)?;
    Ok(())
}
