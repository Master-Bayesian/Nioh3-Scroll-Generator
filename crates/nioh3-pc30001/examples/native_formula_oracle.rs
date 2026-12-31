//! Repeatable non-compat PC 3.1.1.0 formula oracle for direct Unicorn x64 cross-checking.
//! Reads JSON test cases from argv[2], evaluates each through `nioh3_pc30001::combat`,
//! and writes JSON results to argv[3] without any legacy compatibility flags enabled.
use nioh3_pc30001::{
    combat::{
        action::{Action, ArtLink, Book, Contact, Element},
        contact::{status_multiplier_for, Ailments, Art, Motion, PlayerHp, Scenario, Stance},
        direct::Model,
        equipment::{Builder, Gear, Outfit},
        hit::Correction,
        item::Record,
        profile::Actor,
        tables::Tables,
    },
    Resources,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

type AnyResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct InputBundle {
    cases: Vec<OracleCase>,
}

#[derive(Deserialize)]
struct SyntheticContact {
    motion_phys: u16,
    motion_elem: u16,
    uses_unarmed: bool,
    impact: u8,
    ignore_style: bool,
    element: Option<u8>,
    fixed_only: bool,
    second: bool,
    pierce: bool,
    attack_kind: u8,
    art_kind: u8,
    martial: bool,
    airborne: bool,
    assassination: bool,
    shield_rear: bool,
    inherits: bool,
    arts_eligible: bool,
    #[serde(default)]
    arts_history_eligible: bool,
}

#[derive(Deserialize)]
struct OracleCase {
    id: String,
    style: u8,
    family: u8,
    #[serde(default)]
    attributes: [u32; 7],
    #[serde(default = "default_stage")]
    stage: u8,
    #[serde(default = "default_level")]
    level: u32,
    #[serde(default = "default_unarmed_level")]
    unarmed_level: u32,
    #[serde(default = "default_unarmed_upgrade")]
    unarmed_upgrade: u32,
    #[serde(default)]
    ranks: Vec<[u16; 3]>,
    #[serde(default)]
    mystic_assignments: Vec<(usize, u16, u16)>,
    weapon_hex: Option<String>,
    #[serde(default)]
    extra_items: Vec<(usize, String)>,
    #[serde(default)]
    extra_groups: Vec<(u16, u32)>,
    action_index: Option<u16>,
    contact_ordinal: Option<u16>,
    contact_reference: Option<u16>,
    synthetic: Option<SyntheticContact>,
    #[serde(default)]
    prior: u8,
    positive_override: Option<u8>,
    #[serde(default = "default_defense")]
    defense: u32,
    #[serde(default)]
    stance: u8,
    #[serde(default)]
    player_hp: u8,
    #[serde(default = "default_true")]
    target_full_hp: bool,
    #[serde(default)]
    low_ki: bool,
    #[serde(default)]
    ailments: [bool; 4],
    #[serde(default)]
    death_dancer: u8,
    #[serde(default)]
    rock_solid: u8,
    #[serde(default)]
    arts_proficiency: bool,
    #[serde(default)]
    arts_history: u8,
    #[serde(default)]
    rear_hit: bool,
    #[serde(default)]
    extra_positive: u8,
    #[serde(default)]
    empowered_onmyo: bool,
    #[serde(default)]
    empowered_summoning: bool,
    #[serde(default)]
    summon_slot: Option<u8>,
    #[serde(default)]
    faint_infernal_glow: bool,
}

fn default_stage() -> u8 {
    3
}
fn default_level() -> u32 {
    400
}
fn default_unarmed_level() -> u32 {
    180
}
fn default_unarmed_upgrade() -> u32 {
    30
}
fn default_defense() -> u32 {
    2636
}
fn default_true() -> bool {
    true
}

#[derive(Serialize)]
struct OracleOutput {
    id: String,
    attack: u32,
    unarmed: u32,
    agility: u32,
    toughness: u32,
    toughness_grade: u8,
    weight: u32,
    capacity: u32,
    red_count: u8,
    status: f32,
    positive: u8,
    raw_phys: f32,
    raw_elem: f32,
    terms_phys: f32,
    terms_elem: f32,
    summon_attack: Option<u32>,
    unrounded_phys: f32,
    unrounded_elem: f32,
    hit_phys: u32,
    hit_elem: u32,
    total: u64,
}

#[derive(Serialize)]
struct OutputBundle {
    results: Vec<OracleOutput>,
}

fn parse_record(hex_str: &str) -> AnyResult<Record> {
    if hex_str.len() != 464 || !hex_str.is_ascii() {
        return Err(format!("expected 464 hex chars, got {}", hex_str.len()).into());
    }
    let mut rec = [0u8; 232];
    for (i, dst) in rec.iter_mut().enumerate() {
        *dst = u8::from_str_radix(&hex_str[2 * i..2 * i + 2], 16)?;
    }
    Ok(rec)
}

fn parse_stance(code: u8) -> Stance {
    match code {
        0 => Stance::High,
        1 => Stance::Mid,
        2 => Stance::Low,
        _ => Stance::None,
    }
}

fn parse_hp(code: u8) -> PlayerHp {
    match code {
        0 => PlayerHp::Full,
        1 => PlayerHp::Normal,
        _ => PlayerHp::Critical,
    }
}

fn parse_art(code: u8) -> Art {
    match code {
        1 => Art::Normal,
        2 => Art::Modified,
        3 => Art::Hell,
        _ => Art::None,
    }
}

fn parse_element(code: Option<u8>) -> Option<Element> {
    match code {
        Some(0) => Some(Element::Fire),
        Some(1) => Some(Element::Water),
        Some(2) => Some(Element::Lightning),
        Some(22) => Some(Element::Wind),
        _ => None,
    }
}

fn main() -> AnyResult<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 4 {
        return Err("usage: native_formula_oracle <NIOH3.exe> <cases.json> <out.json>".into());
    }
    let exe = Path::new(&args[1]);
    let bundle: InputBundle = serde_json::from_slice(&fs::read(&args[2])?)?;
    let r = Resources::load(exe)?;
    let t = Tables::read(exe, &r).map_err(|e| format!("tables: {e:?}"))?;
    let books = Book::all(exe, &t).map_err(|e| format!("books: {e:?}"))?;
    let correction = Correction::read(&r).map_err(|e| format!("correction: {e:?}"))?;

    let mut results = Vec::with_capacity(bundle.cases.len());
    for c in bundle.cases {
        let attributes = if c.attributes == [0; 7] {
            [100, 25, 50, 200, 130, 25, 82]
        } else {
            c.attributes
        };
        let mut mystic_assignments = [[0u16; 2]; 16];
        for &(fam_idx, p, s) in &c.mystic_assignments {
            if fam_idx < 16 {
                mystic_assignments[fam_idx] = [p, s];
            }
        }
        let actor = Actor {
            stage: c.stage,
            level: c.level,
            attributes,
            roster: [[1, 1], [1, 1]],
            threshold: 0,
            prestige: Vec::new(),
            ranks: c.ranks.clone(),
            extra_lines: c.extra_groups.clone(),
            style_lines: [Vec::new(), Vec::new()],
            unarmed_level: c.unarmed_level,
            unarmed_upgrade: c.unarmed_upgrade,
            mystic_assignments,
        };
        let builder =
            Builder::read(&r, &t, &actor).map_err(|e| format!("{}: builder {e:?}", c.id))?;
        let mut owned_gear: Vec<(usize, Gear)> = Vec::new();
        let wpos = usize::from(c.style) * 11;
        if let Some(ref whex) = c.weapon_hex {
            let rec = parse_record(whex)?;
            let g = builder
                .item(&rec)
                .map_err(|e| format!("{}: weapon {e:?}", c.id))?;
            owned_gear.push((wpos, g));
        }
        for &(slot, ref hex_str) in &c.extra_items {
            let rec = parse_record(hex_str)?;
            let g = builder
                .item(&rec)
                .map_err(|e| format!("{}: slot {slot} {e:?}", c.id))?;
            owned_gear.push((slot, g));
        }
        let mut outfit: Outfit<'_> = [None; 30];
        for (slot, gear) in &owned_gear {
            if *slot < 30 {
                outfit[*slot] = Some(gear);
            }
        }
        let fam = builder
            .select(c.family, c.style)
            .map_err(|e| format!("{}: select {e:?}", c.id))?;
        let assembly = fam
            .assemble(&outfit, 0)
            .map_err(|e| format!("{}: assemble {e:?}", c.id))?;
        let vitals = assembly
            .vitals(&r, &actor)
            .map_err(|e| format!("{}: vitals {e:?}", c.id))?;
        let scenario = Scenario {
            defense: c.defense,
            stance: parse_stance(c.stance),
            player_hp: parse_hp(c.player_hp),
            target_full_hp: c.target_full_hp,
            low_ki: c.low_ki,
            ailments: Ailments {
                scorched: c.ailments[0],
                saturated: c.ailments[1],
                electrified: c.ailments[2],
                blustered: c.ailments[3],
            },
            death_dancer: c.death_dancer,
            rock_solid: c.rock_solid,
            arts_proficiency: c.arts_proficiency,
            arts_history: c.arts_history,
            rear_hit: c.rear_hit,
            extra_positive: c.extra_positive,
            empowered_onmyo: c.empowered_onmyo,
            summon_slot: c.empowered_summoning.then_some(c.summon_slot.unwrap_or(1)),
            faint_infernal_glow: c.faint_infernal_glow,
            compat_ninja_stance: false,
            compat_keep_target_full: false,
        };
        let (status, computed_pos) =
            status_multiplier_for(&r, &actor, &assembly, c.prior, scenario)
                .map_err(|e| format!("{}: status {e:?}", c.id))?;
        let positive = c.positive_override.unwrap_or(computed_pos);
        let model = Model {
            r: &r,
            actor: &actor,
            correction: &correction,
        };
        let (direct, hit) = if let Some(ref syn) = c.synthetic {
            let contact = Contact {
                ordinal: 0,
                reference: 0,
                motion: Motion {
                    physical: syn.motion_phys,
                    element: syn.motion_elem,
                },
                first_frame: 0,
                uses_unarmed: syn.uses_unarmed,
                impact: syn.impact,
                ignore_style: syn.ignore_style,
                element: parse_element(syn.element),
                fixed_only: syn.fixed_only,
                second: syn.second,
                pierce: syn.pierce,
            };
            let mut art = ArtLink::default();
            art.kind = parse_art(syn.art_kind);
            art.martial = syn.martial;
            let action = Action {
                index: 0,
                number: 0,
                cost: 0,
                duration: 0,
                trigger: 0,
                art,
                airborne: syn.airborne,
                assassination: syn.assassination,
                shield_rear: syn.shield_rear,
                inherits: syn.inherits,
                attack_kind: syn.attack_kind,
                arts_eligible: syn.arts_eligible,
                arts_history_eligible: syn.arts_history_eligible,
                contacts: vec![contact.clone()],
            };
            let d = model
                .contact_with(
                    &assembly,
                    vitals,
                    &action,
                    &contact,
                    positive,
                    scenario,
                    c.target_full_hp,
                )
                .map_err(|e| format!("{}: contact {e:?}", c.id))?;
            let h = d
                .settle(status)
                .map_err(|e| format!("{}: settle {e:?}", c.id))?;
            (d, h)
        } else {
            let book = books
                .get(usize::from(c.family))
                .ok_or_else(|| format!("{}: bad family", c.id))?;
            let act_idx = c.action_index.ok_or("missing action_index")?;
            let action = book
                .action(act_idx)
                .map_err(|e| format!("{}: action {e:?}", c.id))?;
            let contact = if let Some(con_ref) = c.contact_reference {
                action
                    .contacts
                    .iter()
                    .find(|x| x.reference == con_ref)
                    .ok_or_else(|| format!("{}: contact ref {con_ref} not found", c.id))?
            } else {
                let con_ord = c.contact_ordinal.ok_or("missing contact_ordinal")?;
                action
                    .contact(con_ord)
                    .map_err(|e| format!("{}: contact ord {e:?}", c.id))?
            };
            let d = model
                .contact_with(
                    &assembly,
                    vitals,
                    action,
                    contact,
                    positive,
                    scenario,
                    c.target_full_hp,
                )
                .map_err(|e| format!("{}: contact {e:?}", c.id))?;
            let h = d
                .settle(status)
                .map_err(|e| format!("{}: settle {e:?}", c.id))?;
            (d, h)
        };
        let unrounded = direct.unrounded(status);
        results.push(OracleOutput {
            id: c.id,
            attack: assembly.attack,
            unarmed: assembly.unarmed,
            agility: vitals.agility,
            toughness: vitals.toughness,
            toughness_grade: vitals.toughness_grade,
            weight: assembly.weight,
            capacity: vitals.capacity,
            red_count: assembly.red_count,
            status,
            positive,
            raw_phys: direct.raw.physical,
            raw_elem: direct.raw.element,
            terms_phys: direct.terms.physical,
            terms_elem: direct.terms.element,
            summon_attack: scenario
                .summon_slot
                .and_then(|slot| assembly.summon_sources[usize::from(slot - 1)]),
            unrounded_phys: unrounded[0],
            unrounded_elem: unrounded[1],
            hit_phys: hit.physical,
            hit_elem: hit.element,
            total: hit.total(),
        });
    }
    fs::write(
        &args[3],
        serde_json::to_vec_pretty(&OutputBundle { results })?,
    )?;
    Ok(())
}
