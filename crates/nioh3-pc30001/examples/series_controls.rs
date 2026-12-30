//! Private comparison helper for the complete assembly with original arithmetic controls.
use nioh3_pc30001::{
    combat::{
        action::Book,
        direct::Model,
        equipment::{Builder, Outfit},
        hit::Correction,
        profile::{read_spirits, Actor},
        series::{Route, Series},
        tables::Tables,
        water::Tariff,
    },
    Resources,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Owned {
    rows: Vec<Row>,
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
}
#[derive(Deserialize)]
struct Control {
    f: u8,
    name: String,
    refs: [Option<usize>; 30],
    hand: usize,
    start: u16,
    hits: Vec<[u32; 2]>,
    phases: Vec<Payment>,
}
type Payment = (u8, u16, u32, u32, u32, usize, u16, u32);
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
        extra_lines: Vec::new(),
        style_lines: [Vec::new(), Vec::new()],
        ..Actor::default()
    };
    let builder = Builder::read(&r, &t, &actor).map_err(|e| format!("builder {e:?}"))?;
    let mut gear = Vec::new();
    for (i, item) in owned.rows.iter().enumerate() {
        gear.push(
            builder
                .item(parse(&item.raw)?.as_slice().try_into()?)
                .map_err(|e| format!("item {i} {e:?}"))?,
        );
    }
    let mut errors = 0;
    let mut profiles = 0;
    let mut hits = 0;
    let mut ticks = 0usize;
    let mut phases = 0;
    let mut examples = Vec::new();
    let mut totals = BTreeMap::new();
    let books = Book::all(exe, &t).map_err(|e| format!("books {e:?}"))?;
    let correction = Correction::read(&r).map_err(|e| format!("corr {e:?}"))?;
    let tariff = Tariff::read(&r).map_err(|e| format!("cost {e:?}"))?;
    for control in BufReader::new(fs::File::open(&args[3])?).lines() {
        let c: Control = serde_json::from_str(&control?)?;
        let book = &books[usize::from(c.f)];
        let family = builder
            .select(c.f, book.style)
            .map_err(|e| format!("select {e:?}"))?;
        if c.refs.iter().flatten().any(|&j| j >= gear.len()) {
            return Err("control membership".into());
        }
        let outfit: Outfit = c.refs.map(|i| i.map(|n| &gear[n]));
        let a = family
            .assemble(&outfit, c.hand)
            .map_err(|e| format!("assemble {e:?}"))?;
        let v = a.vitals(&r, &actor).map_err(|e| format!("vitals {e:?}"))?;
        let program = Route::find(c.f, c.start)
            .and_then(|s| s.resolve(book))
            .map_err(|e| format!("route {} {e:?}", c.start))?;
        let series = Series {
            program,
            model: Model {
                r: &r,
                actor: &actor,
                correction: &correction,
            },
            tariff: &tariff,
            scenario: nioh3_pc30001::combat::contact::Scenario::oracle_fixture(),
        };
        let mut actual = Vec::new();
        let mut steps = Vec::new();
        let result = series
            .trace(&a, v, c.hits.len() as u32, |step| {
                if step.ticks > 0 {
                    ticks += usize::from(step.ticks);
                    steps.push((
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
                for hit in &step.hits[..step.count] {
                    actual.push([hit.physical, hit.element]);
                }
            })
            .map_err(|e| format!("trace {} {e:?}", c.name))?;
        let sum: u32 = c.hits.iter().flatten().sum();
        let bad = actual != c.hits
            || c.phases != steps
            || result.total != sum
            || result.window != sum
            || result.six != c.hits.iter().take(6).flatten().sum::<u32>();
        let stats = totals.entry((c.f, c.start)).or_insert([0; 3]);
        stats[0] += 1;
        stats[1] += if bad { 1 } else { 0 };
        stats[2] += actual.len();
        if bad {
            errors += 1;
            if examples.len() < 16 {
                let i = steps.iter().zip(&c.phases).position(|(s, p)| s != p);
                let j = actual.iter().zip(&c.hits).position(|(s, p)| s != p);
                examples.push(format!(
                    "{} phase {:?} vs {:?}, hit {:?} vs {:?}, size {} vs {}",
                    c.name,
                    i.map(|n| (n, steps[n])),
                    i.map(|n| c.phases[n]),
                    j.map(|n| (n, actual[n])),
                    j.map(|n| c.hits[n]),
                    actual.len(),
                    c.hits.len()
                ));
            }
        }
        profiles += 1;
        hits += actual.len();
        phases += steps.len();
    }
    fs::write(&args[4], examples.join("\n"))?;
    for (key, line) in &totals {
        println!("{} {} {} {} {}", key.0, key.1, line[0], line[1], line[2]);
    }
    println!("sequences={profiles} routes={} contacts={hits} phases={phases} ticks={ticks} differences={errors}",totals.len());
    if errors != 0 || profiles == 0 {
        return Err("comparison".into());
    }
    Ok(())
}
