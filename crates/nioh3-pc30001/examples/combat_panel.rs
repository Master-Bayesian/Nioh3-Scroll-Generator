//! Private comparison helper for the complete assembly with original arithmetic controls.
use nioh3_pc30001::{
    combat::{
        action::Book,
        equipment::{Builder, Outfit},
        profile::{read_spirits, Actor},
        tables::Tables,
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
    f: u8,
    t: String,
    p: Panel,
    g: [Vec<(u16, u32, u16)>; 2],
    b: [BTreeMap<usize, u32>; 2],
    a: [[u32; 6]; 6],
    s: [Vec<SetSample>; 2],
}
type SetSample = (u16, u32, u32, u32, Vec<u32>);
#[derive(Deserialize)]
struct Panel {
    refs: [Option<usize>; 30],
    hand: usize,
    attack: u32,
    defense: u32,
    hp: u32,
    ki: u32,
    agility: u32,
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
    let books = Book::all(exe, &t).map_err(|e| format!("books {e:?}"))?;
    let total = books[..16].iter().map(Book::count).sum::<usize>();
    println!(
        "families={} weapon_direct={total} bare_direct={}",
        books.len(),
        books[16].count()
    );
    if books.len() != 18 || total != 8342 || books[16].count() != 72 {
        return Err("action catalog".into());
    }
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
    let mut mismatches = 0usize;
    for control in BufReader::new(fs::File::open(&args[3])?).lines() {
        let c: Control = serde_json::from_str(&control?)?;
        let style = usize::from(
            !c.p.refs[c.p.hand].is_some_and(|i| gear[i].weapon.is_some_and(|w| w.family == c.f)),
        );
        let family = builder
            .select(c.f, style as u8)
            .map_err(|e| format!("select {e:?}"))?;
        let outfit: Outfit = c.p.refs.map(|i| i.and_then(|n| gear.get(n)));
        let a = family
            .assemble(&outfit, c.p.hand)
            .map_err(|e| format!("assemble {} {e:?}", c.t))?;
        let v = a.vitals(&r, &actor).map_err(|e| format!("vitals {e:?}"))?;
        let computed = [v.hp, v.ki, v.defense, v.agility];
        let groups = a.groups.rows().collect::<Vec<_>>();
        let map = |values: &[(u16, u32, u16)]| {
            values
                .iter()
                .map(|&(k, v, n)| (k, (v, n)))
                .collect::<BTreeMap<_, _>>()
        };
        let actual = map(&groups);
        let expected = map(&c.g[style]);
        let mut diff = BTreeMap::new();
        for k in actual.keys().chain(expected.keys()) {
            if actual.get(k) != expected.get(k) {
                diff.insert(format!("{k:x}"), (expected.get(k), actual.get(k)));
            }
        }
        let weight = c.b[1].get(&0x7b8).copied().unwrap_or(0);
        profiles += 1;
        mismatches += usize::from(a.attack != c.p.attack);
        errors += usize::from(a.attack != c.p.attack || !diff.is_empty() || weight != a.weight);
        let vitals = [c.p.hp, c.p.ki, c.p.defense, c.p.agility];
        errors += usize::from(
            computed != vitals || c.b[1].get(&0x7b4).copied().unwrap_or(0) != v.capacity,
        );
        let sets = a.sets.each_ref().map(|set| {
            set.pieces
                .iter()
                .map(|p| (format!("{:x}", p.side), p.count(), p.enhanced()))
                .collect::<Vec<_>>()
        });
        let set_match = a.sets.iter().zip(&c.s).all(|(set, expected)| {
            set.pieces.len() == expected.len()
                && set.pieces.iter().zip(expected).all(|(p, q)| {
                    p.side == q.0
                        && p.count() == q.1
                        && p.enhanced() == q.2
                        && u32::from(set.reduction) == q.3
                })
        });
        let class_match = a.weapon.impact as u32 == c.a[c.p.hand][3];
        let unarmed = c.a[5][0] + c.a[5][2];
        let held = &books[usize::from(c.f)];
        errors += usize::from(
            !set_match
                || !class_match
                || unarmed != a.unarmed
                || groups != c.g[style]
                || usize::from(held.style) != style
                || held.token != a.weapon.token,
        );
        writeln!(
            out,
            "{}",
            json!({"set_match":set_match,"class_match":class_match,"unarmed":[unarmed,a.unarmed],"f":c.f,"t":c.t,"attack":[c.p.attack,a.attack],"vitals":vitals,"defense":a.defense,
              "computed":computed,"capacity":v.capacity,"weight":[weight,a.weight],"diff":diff,"order":groups==c.g[style],"sets":sets,"repeat":a.repeated})
        )?;
    }
    out.flush()?;
    println!("checked={profiles} attack mismatches={mismatches} errors={errors}");
    if errors == 0 && profiles > 0 {
        Ok(())
    } else {
        Err("profile differences".into())
    }
}
