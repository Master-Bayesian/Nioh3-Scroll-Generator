//! Private comparison helper for the complete assembly with original arithmetic controls.
use nioh3_pc30001::{
    combat::{
        action::Book,
        contact::Scenario,
        direct::Model,
        equipment::{Builder, Outfit},
        hit::Correction,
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
    name: String,
    refs: [Option<usize>; 30],
    hand: usize,
    rows: Vec<Reference>,
}
type Reference = (u16, u16, u16, u16, u32, u16, u32, u32, [f32; 2], [u8; 3]);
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
    let books = Book::all(exe, &t).map_err(|e| format!("books {e:?}"))?;
    let correction = Correction::read(&r).map_err(|e| format!("corr {e:?}"))?;
    let model = Model {
        r: &r,
        actor: &actor,
        correction: &correction,
    };
    let mut tags = 0usize;
    let mut inputs = 0usize;
    let mut raw_errors = 0usize;
    let mut rows = 0usize;
    let mut written = 0usize;
    for control in BufReader::new(fs::File::open(&args[3])?).lines() {
        let c: Control = serde_json::from_str(&control?)?;
        let book = &books[usize::from(c.f)];
        let family = builder
            .select(c.f, book.style)
            .map_err(|e| format!("select {e:?}"))?;
        let outfit: Outfit = c.refs.map(|i| i.and_then(|n| gear.get(n)));
        let a = family
            .assemble(&outfit, c.hand)
            .map_err(|e| format!("assemble {e:?}"))?;
        let v = a.vitals(&r, &actor).map_err(|e| format!("vitals {e:?}"))?;
        if c.rows.len() != book.count() {
            return Err("incomplete control".into());
        }
        profiles += 1;
        let mut by_case = 0;
        for (i, num, j, slot, power, skill, ph, el, raw, flags) in c.rows {
            let act = book.action(i).map_err(|_| "action")?;
            let target = act.contact(j).map_err(|_| "selector")?;
            if act.number != num
                || act.art.key != skill
                || target.uses_unarmed != (slot == 5)
                || (!target.uses_unarmed && slot as usize != c.hand)
            {
                return Err("input mismatch".into());
            }
            let d = model
                .contact_with(&a, v, act, target, 0, Scenario::oracle_fixture(), true)
                .map_err(|e| format!("{} {} {i} {j}: {e:?}", c.f, c.name))?;
            let hit = d.settle(1.0).map_err(|e| format!("settle {e:?}"))?;
            let expected = [ph, el];
            let actual = [hit.physical, hit.element];
            let unrounded = d.unrounded(1.0);
            let real_tags = [
                u8::from(a.weapon.crucible),
                u8::from(act.art.kind == nioh3_pc30001::combat::contact::Art::Hell),
                u8::from(d.enhanced),
            ];
            rows += 1;
            inputs += usize::from(power != d.power);
            tags += usize::from(flags != real_tags);
            raw_errors += usize::from(raw != unrounded);
            if expected == actual && flags == real_tags && power == d.power {
                if raw == unrounded {
                    continue;
                }
            } else {
                errors += 1;
            }
            by_case += 1;
            if written >= 110_000 {
                continue;
            }
            written += 1;
            writeln!(
                out,
                "{}",
                json!([
                    c.f,
                    c.name,
                    i,
                    j,
                    expected,
                    actual,
                    flags,
                    real_tags,
                    raw,
                    unrounded,
                    [d.raw.physical, d.raw.element],
                    [d.terms.physical, d.terms.element, d.terms.imbue as f32],
                    [d.impact, d.style, d.skill[0], d.skill[1]],
                    a.weapon.impact,
                    a.weapon.familiarity,
                    a.weapon.rarity
                ])
            )?;
        }
        if by_case > 0 {
            writeln!(
                out,
                "{}",
                json!({"f":c.f,"name":c.name,"miss":by_case,"ref":c.refs[usize::from(book.style)*11+c.hand],"class":a.weapon.impact,"groups":a.groups.rows().collect::<Vec<_>>()})
            )?;
        }
    }
    out.flush()?;
    println!("profiles={profiles} direct={rows} damage_or_flags={errors} tag_mismatches={tags} input_mismatches={inputs} float_differences={raw_errors}");
    if errors == 0 && raw_errors == 0 && rows > 0 {
        Ok(())
    } else {
        Err("contact mismatch".into())
    }
}
