//! Private comparison helper for the complete assembly with original arithmetic controls.
use nioh3_pc30001::{
    combat::{
        contact::{Condition, Modifiers},
        equipment::{Builder, Outfit},
        hit::Correction,
        profile::{read_spirits, Actor},
        tables::Tables,
        water::{Tariff, Water},
    },
    Resources,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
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
    refs: [Option<usize>; 30],
    hand: usize,
    prior: u8,
    name: String,
    #[serde(default)]
    enhanced: Option<u16>,
    extra: Vec<(u16, u32)>,
    steps: Vec<(u8, f32, f32, f32)>,
    damage: Vec<u32>,
    split: Vec<(u32, u32)>,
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
    let mut out = std::io::BufWriter::new(fs::File::create(&args[4])?);
    let mut errors = 0usize;
    let mut profiles = 0usize;
    let correction = Correction::read(&r).map_err(|e| format!("math {e:?}"))?;
    let tariff = Tariff::read(&r).map_err(|e| format!("tariff {e:?}"))?;
    let mut contacts = 0usize;
    let mut debit_checks = 0usize;
    for control in BufReader::new(fs::File::open(&args[3])?).lines() {
        let c: Control = serde_json::from_str(&control?)?;
        let family = builder.select(2, 0).map_err(|e| format!("select {e:?}"))?;

        let outfit: Outfit = c.refs.map(|i| i.and_then(|n| gear.get(n)));
        let mut a = family
            .assemble(&outfit, c.hand)
            .map_err(|e| format!("assemble {e:?}"))?;
        if let Some(key) = c.enhanced {
            a.weapon.enhanced = key;
        }
        a.groups
            .collect(&r, &actor.attributes, &c.extra)
            .map_err(|e| format!("control {e:?}"))?;
        let v = a.vitals(&r, &actor).map_err(|e| format!("vitals {e:?}"))?;
        let model = Water {
            r: &r,
            actor: &actor,
            correction: &correction,
            tariff: &tariff,
            prior: c.prior,
            upgraded: true,
        };
        let mut damage = Vec::new();
        let mut split = Vec::new();
        let mut steps = Vec::new();
        let mut stamps = Vec::new();
        let line = model
            .trace(&a, v, |z| {
                steps.push((z.phase, z.before, z.cost, z.after));
                stamps.extend(z.stacks);
                for hit in z.hits {
                    damage.push(hit.total() as u32);
                    split.push((hit.physical, hit.element));
                }
            })
            .map_err(|e| format!("trace {} {e:?}", c.name))?;
        let src = Modifiers::prepare(&r, &actor, &a, v, Condition::WATER)
            .and_then(|x| x.at(&r, 0))
            .map_err(|e| format!("mods {e:?}"))?;
        let ok = damage == c.damage && steps == c.steps && (c.split.is_empty() || split == c.split);
        errors += usize::from(!ok);
        profiles += 1;
        contacts += damage.len();
        debit_checks += steps.len();
        writeln!(
            out,
            "{}",
            json!({"name":c.name,"total":line.total,"six":line.six,"attack":a.attack,
            "equipment":[src.physical,src.element,src.imbue as f32],"ok":ok,"steps":steps,
            "damage":damage,"split":split,"stacks":stamps,"groups":a.groups.rows().collect::<Vec<_>>()})
        )?;
    }
    out.flush()?;
    println!("traces={profiles} contacts={contacts} charges={debit_checks} mismatches={errors}");
    if errors > 0 || profiles == 0 {
        return Err("paid differences".into());
    }
    Ok(())
}
