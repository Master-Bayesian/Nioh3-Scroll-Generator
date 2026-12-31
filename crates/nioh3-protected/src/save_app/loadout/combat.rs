//! Read-only combat trial. No path, inventory key, serial, raw record, or write
//! token crosses this boundary. A row number belongs only to this snapshot.
use super::read_scope::{Disposition, Scope};
use super::*;
use nioh3_pc30001::{
    combat::{
        action::{is_bare_handed, style, Book},
        contact::{status_multiplier_for, Ailments, Art, PlayerHp, Scenario, Stance},
        direct::Model,
        equipment::{Builder, Skipped},
        groups::{LockedSet, REDUCTION},
        hit::{Correction, REFERENCE_DEFENSE},
        profile::{read_spirits, Actor},
        rank::{Goal, Line, Trial},
        search::{Bag, Engine, Entry, LoadCap, Policy, ToughnessCap},
        series::{Route, Series, ROUTES},
        solver::{Execution, Pick, Plan},
        tables::Tables,
        water::{History, Tariff},
        Issue,
    },
    Catalog, Locale,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::atomic::AtomicBool,
};

const DEFAULT_TRUE: fn() -> bool = || true;

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum LoadCapWire {
    #[default]
    NoOverload,
    AgilityB,
    AgilityA,
    Unlimited,
}
impl LoadCapWire {
    fn into_cap(self) -> LoadCap {
        match self {
            Self::NoOverload => LoadCap::NoOverload,
            Self::AgilityB => LoadCap::AgilityB,
            Self::AgilityA => LoadCap::AgilityA,
            Self::Unlimited => LoadCap::Unlimited,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::NoOverload => "no_overload",
            Self::AgilityB => "agility_b",
            Self::AgilityA => "agility_a",
            Self::Unlimited => "unlimited",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ToughnessCapWire {
    #[default]
    Unlimited,
    GradeB,
    GradeA,
    #[serde(rename = "grade_aa")]
    GradeAA,
}
impl ToughnessCapWire {
    fn into_cap(self) -> ToughnessCap {
        match self {
            Self::Unlimited => ToughnessCap::Unlimited,
            Self::GradeB => ToughnessCap::GradeB,
            Self::GradeA => ToughnessCap::GradeA,
            Self::GradeAA => ToughnessCap::GradeAA,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Unlimited => "unlimited",
            Self::GradeB => "grade_b",
            Self::GradeA => "grade_a",
            Self::GradeAA => "grade_aa",
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct LockedSetWire {
    marker: u16,
    pieces: u8,
    #[serde(default)]
    plus: bool,
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum StanceWire {
    #[default]
    High,
    Mid,
    Low,
}
impl StanceWire {
    fn into_stance(self) -> Stance {
        match self {
            Self::High => Stance::High,
            Self::Mid => Stance::Mid,
            Self::Low => Stance::Low,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Mid => "mid",
            Self::Low => "low",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum PlayerHpWire {
    #[default]
    Full,
    Normal,
    Critical,
}
impl PlayerHpWire {
    fn into_hp(self) -> PlayerHp {
        match self {
            Self::Full => PlayerHp::Full,
            Self::Normal => PlayerHp::Normal,
            Self::Critical => PlayerHp::Critical,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Normal => "normal",
            Self::Critical => "critical",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AilmentsInput {
    #[serde(default)]
    scorched: bool,
    #[serde(default)]
    saturated: bool,
    #[serde(default)]
    electrified: bool,
    #[serde(default)]
    blustered: bool,
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioInput {
    defense: Option<u32>,
    stance: Option<StanceWire>,
    player_hp: Option<PlayerHpWire>,
    target_full_hp: Option<bool>,
    low_ki: Option<bool>,
    ailments: Option<AilmentsInput>,
    death_dancer: Option<u8>,
    rock_solid: Option<u8>,
    arts_proficiency: Option<bool>,
    arts_history: Option<u8>,
    rear_hit: Option<bool>,
    extra_positive: Option<u8>,
    empowered_onmyo: Option<bool>,
    empowered_summoning: Option<bool>,
    summon_slot: Option<u8>,
    faint_infernal_glow: Option<bool>,
}
impl ScenarioInput {
    fn resolve(self) -> Result<(Scenario, Value)> {
        let defense = self.defense.unwrap_or(REFERENCE_DEFENSE);
        if !(1..=20_000).contains(&defense) {
            return Err(ReadIssue::CombatAction.error());
        }
        let stance = self.stance.unwrap_or_default();
        let player_hp = self.player_hp.unwrap_or_default();
        let target_full_hp = self.target_full_hp.unwrap_or(true);
        let low_ki = self.low_ki.unwrap_or(false);
        let ail = self.ailments.unwrap_or_default();
        let death_dancer = self.death_dancer.unwrap_or(0);
        let rock_solid = self.rock_solid.unwrap_or(0);
        let arts_history = self.arts_history.unwrap_or(0);
        let extra_positive = self.extra_positive.unwrap_or(0);
        if death_dancer > 9 || rock_solid > 9 || arts_history > 10 || extra_positive > 14 {
            return Err(ReadIssue::CombatAction.error());
        }
        let arts_proficiency = self.arts_proficiency.unwrap_or(false);
        let rear_hit = self.rear_hit.unwrap_or(false);
        let empowered_onmyo = self.empowered_onmyo.unwrap_or(false);
        let empowered_summoning = self.empowered_summoning.unwrap_or(false);
        if !matches!(
            (empowered_summoning, self.summon_slot),
            (false, None) | (true, Some(1..=6))
        ) {
            return Err(ReadIssue::CombatAction.error());
        }
        let faint_infernal_glow = self.faint_infernal_glow.unwrap_or(false);
        let scenario = Scenario {
            defense,
            stance: stance.into_stance(),
            player_hp: player_hp.into_hp(),
            target_full_hp,
            low_ki,
            ailments: Ailments {
                scorched: ail.scorched,
                saturated: ail.saturated,
                electrified: ail.electrified,
                blustered: ail.blustered,
            },
            death_dancer,
            rock_solid,
            arts_proficiency,
            arts_history,
            rear_hit,
            extra_positive,
            empowered_onmyo,
            summon_slot: self.summon_slot,
            faint_infernal_glow,
            compat_ninja_stance: false,
            compat_keep_target_full: false,
        };
        let echoed = json!({
            "defense": defense,
            "stance": stance.as_str(),
            "player_hp": player_hp.as_str(),
            "target_full_hp": target_full_hp,
            "low_ki": low_ki,
            "ailments": {
                "scorched": ail.scorched,
                "saturated": ail.saturated,
                "electrified": ail.electrified,
                "blustered": ail.blustered,
            },
            "death_dancer": death_dancer,
            "rock_solid": rock_solid,
            "arts_proficiency": arts_proficiency,
            "arts_history": arts_history,
            "rear_hit": rear_hit,
            "extra_positive": extra_positive,
            "empowered_onmyo": empowered_onmyo,
            "empowered_summoning": empowered_summoning,
            "summon_slot": self.summon_slot,
            "faint_infernal_glow": faint_infernal_glow,
        });
        Ok((scenario, echoed))
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Menu {
        #[serde(default)]
        locale: Option<Locale>,
        #[serde(default)]
        include_storage: bool,
    },
    Search {
        family: u8,
        attack: Attack,
        prior: u8,
        #[serde(default = "DEFAULT_TRUE")]
        different_cores: bool,
        freeze_cores: bool,
        keep_worn: bool,
        cap: Option<u16>,
        weapon: Option<u16>,
        #[serde(default)]
        include_storage: bool,
        #[serde(default)]
        load_cap: LoadCapWire,
        #[serde(default)]
        toughness_cap: ToughnessCapWire,
        #[serde(default)]
        locked_sets: Vec<LockedSetWire>,
        #[serde(default)]
        scenario: ScenarioInput,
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
    stored: usize,
    include_storage: bool,
    ambiguous: usize,
    stale_worn: usize,
    omitted: usize,
    tails: usize,
    other: usize,
    positions: Vec<usize>,
    storage: Vec<bool>,
}

struct ActorSummary {
    actor: Actor,
    shura_attack: u32,
    shura_defense: u32,
    clan_bonuses: [usize; 2],
    mystic_arts: usize,
}

fn read_mystic_assignments(raw: &[u8]) -> Result<[[u16; 2]; 16]> {
    // Verified PC 3.1.1.0 0xE6DE8251 (4B count=27 + 27 x 20B rows -> player+0x6110):
    // Each 20B row has nested tag 0x601F2285 (4B), len 12 (4B), count 4 (4B), and 4 x u16 lanes.
    if raw.len() != 4 + 27 * 20 || long(raw, 0) != 27 {
        return Err(ReadIssue::CombatActor.error());
    }
    let mut out = [[0u16; 2]; 16];
    for (idx, row) in raw[4..].as_chunks::<20>().0.iter().enumerate() {
        if long(row, 0) != 0x601f2285 || long(row, 4) != 12 || long(row, 8) != 4 {
            return Err(ReadIssue::CombatActor.error());
        }
        if idx < 16 {
            out[idx] = [word(row, 12), word(row, 14)];
        }
    }
    Ok(out)
}

fn read_clan_lines(raw: &[u8], r: &Resources) -> Result<[Vec<(u16, u32)>; 2]> {
    // Verified PC 3.1.1.0 0x32AF52F6 (4 x 46B rows -> player+0x63B0, 2 per style):
    // 0xBA6279E7 (2B group_id at +8), 0x9FBCCAB5 (4B raw value at +18),
    // 0x15C9A99D (4B at +30), 0x512062D6 (4B at +42).
    if raw.len() != 4 + 4 * 46 || long(raw, 0) != 4 {
        return Err(ReadIssue::CombatActor.error());
    }
    let mut style_lines = [Vec::new(), Vec::new()];
    for (idx, row) in raw[4..].as_chunks::<46>().0.iter().enumerate() {
        let valid_tags = long(row, 0) == 0xba6279e7
            && long(row, 4) == 2
            && long(row, 10) == 0x9fbccab5
            && long(row, 14) == 4
            && long(row, 22) == 0x15c9a99d
            && long(row, 26) == 4
            && long(row, 34) == 0x512062d6
            && long(row, 38) == 4;
        if !valid_tags {
            return Err(ReadIssue::CombatActor.error());
        }
        let group = word(row, 8);
        let value = long(row, 18);
        if group != 0 && (value as i32) > 0 && value <= 1_000_000 && r.group(group).is_ok() {
            style_lines[idx / 2].push((group, value));
        }
    }
    Ok(style_lines)
}

fn read_u32_actor_field(bytes: &[u8]) -> Result<u32> {
    let raw: [u8; 4] = bytes
        .try_into()
        .map_err(|_| ReadIssue::CombatActor.error())?;
    Ok(u32::from_le_bytes(raw))
}

struct RequiredActorTags<'a> {
    spirits: &'a [u8],
    clans: &'a [u8],
    shura_count_b: u32,
    unarmed_level: u32,
    unarmed_upgrade: u32,
    mystic_assignments: [[u16; 2]; 16],
}

fn read_required_actor_tags<'a>(
    ranges: &std::collections::BTreeMap<u32, std::ops::Range<usize>>,
    plain: &'a [u8],
) -> Result<RequiredActorTags<'a>> {
    let req = |k: u32| {
        ranges
            .get(&k)
            .and_then(|v| plain.get(v.clone()))
            .ok_or_else(|| ReadIssue::CombatActor.error())
    };
    Ok(RequiredActorTags {
        spirits: req(0x618d6712)?,
        clans: req(0x32af52f6)?,
        shura_count_b: read_u32_actor_field(req(0x62918096)?)?,
        unarmed_level: read_u32_actor_field(req(0x6df759e5)?)?,
        unarmed_upgrade: read_u32_actor_field(req(0x2ec1e76c)?)?,
        mystic_assignments: read_mystic_assignments(req(0xe6de8251)?)?,
    })
}

fn active_actor(s: &ReadOnlySnapshot, r: &Resources, plain: &[u8]) -> Result<ActorSummary> {
    let ranges = tag_ranges(plain).map_err(|_| ReadIssue::Stage.error())?;
    let stage_field = |k| {
        ranges
            .get(&k)
            .and_then(|v| plain.get(v.clone()))
            .ok_or_else(|| ReadIssue::Stage.error())
    };
    let stage = match stage_field(0xa6c2d359)? {
        [n] => *n,
        _ => return Err(ReadIssue::Stage.error()),
    };
    let threshold = u16::from_le_bytes(
        stage_field(0x2441b18a)?
            .try_into()
            .map_err(|_| ReadIssue::Stage.error())?,
    );
    let a = &s.active;
    // Fail closed on any missing or malformed PC 3.1.1.0 actor record (spirits, Shura Jade
    // cumulative count_b, selected clans, unarmed level/upgrade, Mystic Arts); never silently
    // substitute defaults. Do not couple read-only combat projection to the Shura Jade write
    // editor's held-stack cap (0x6a7f <= 9999), which native 0x3191F2..0x319261 never reads.
    let tags = read_required_actor_tags(&ranges, plain)?;
    let roster =
        read_spirits(a.guardians, tags.spirits).map_err(|_| ReadIssue::CombatActor.error())?;
    let mut extra_lines = Vec::new();
    // Verified PC 3.1.1.0 Shura Blood Jade collector (0x3191F2..0x319261, ord 990):
    // 100 cumulative thresholds against O+5E78 (tag 0x62918096, count_b) alternating
    // +3 to 0x6A7C (Attack) and 0x4BB6 (Defense).
    let reached = nioh3_domain::shura_jade::THRESHOLDS
        .iter()
        .filter(|&&t| t <= tags.shura_count_b)
        .count() as u32;
    let shura_attack = reached.div_ceil(2) * nioh3_domain::shura_jade::BONUS_PER_TIER;
    let shura_defense = (reached / 2) * nioh3_domain::shura_jade::BONUS_PER_TIER;
    if shura_attack > 0 {
        extra_lines.push((0x6a7c, shura_attack));
    }
    if shura_defense > 0 {
        extra_lines.push((0x4bb6, shura_defense));
    }
    let style_lines = read_clan_lines(tags.clans, r)?;
    let clan_bonuses = [style_lines[0].len(), style_lines[1].len()];
    let unarmed_level = tags.unarmed_level;
    let unarmed_upgrade = tags.unarmed_upgrade;
    let mystic_assignments = tags.mystic_assignments;
    let mystic_arts = mystic_assignments
        .iter()
        .flatten()
        .filter(|&&k| k != 0)
        .count();
    Ok(ActorSummary {
        actor: Actor {
            stage,
            level: a.level,
            attributes: a.attributes,
            threshold,
            roster,
            prestige: a.config.prestige.clone(),
            ranks: a.config.skills.clone(),
            extra_lines,
            style_lines,
            unarmed_level,
            unarmed_upgrade,
            mystic_assignments,
        },
        shura_attack,
        shura_defense,
        clan_bonuses,
        mystic_arts,
    })
}

fn inventory(s: &ReadOnlySnapshot, builder: &Builder<'_>, include_storage: bool) -> Result<Stock> {
    let r = builder.r;
    let scope = Scope::resolve_with(s, include_storage).map_err(ReadIssue::error)?;
    let mut data = Stock {
        include_storage,
        ..Stock::default()
    };
    for (ordinal, row) in s.inventory.iter().enumerate() {
        let (scroll, is_storage) = match row.bank {
            Bank::Storage => {
                data.stored += 1;
                if !include_storage {
                    continue;
                }
                (false, true)
            }
            Bank::Held => {
                data.held += 1;
                (false, false)
            }
            Bank::ScrollMain => {
                data.scrolls += 1;
                (true, false)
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
            } => {}
            Disposition::Candidate { .. } => {}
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
        data.storage.push(is_storage);
        data.bag.entries.push(entry);
        if matches!(kind, Disposition::Candidate { stale_worn: true }) {
            data.stale_worn += 1;
        }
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
        Issue::Budget => ReadIssue::CombatBudget,
        Issue::Cancelled => ReadIssue::CombatCancelled,
        Issue::Infeasible => ReadIssue::CombatInfeasible,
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
        let idx = usize::from(id);
        let x = self.bag.get(id).map_err(|e| reason(e).error())?;
        let gear = &x.gear;
        Ok(json!({
            "row": id,
            "position": self.positions[idx],
            "item": gear.id,
            "level": gear.level,
            "plus": gear.reinforcement,
            "marker": gear.marker_effect,
            "upgraded": gear.plus,
            "reducer": gear.lines().any(|(key, _)| key == REDUCTION),
            "storage": self.storage[idx],
        }))
    }
}

// The catalog has an English sentinel for skill key zero. A normal swing
// needs its own action type, never the message for a null parent.
fn move_label(name: &str, locale: Locale) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.to_ascii_uppercase().contains("DUMMY") {
        return false;
    }
    match locale {
        Locale::Chinese => trimmed
            .chars()
            .any(|c| matches!(c, '\u{3400}'..='\u{9fff}')),
        Locale::Japanese => trimmed
            .chars()
            .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')),
        Locale::English => {
            !matches!(trimmed, "None" | "-") && trimmed.chars().any(|c| c.is_ascii_alphabetic())
        }
    }
}

fn lock_tiers(row: &[u8; 220]) -> BTreeSet<(u8, bool)> {
    (52..220)
        .step_by(24)
        .filter_map(|off| {
            let threshold = long(row, off);
            let plus = long(row, off + 4) & 1 != 0;
            (word(row, off + 8) != 0
                && (2..=7).contains(&threshold)
                && (!plus || long(row, 16) != 0))
                .then_some((threshold as u8, plus))
        })
        .collect()
}

fn fixed_summons(data: &Stock, actor: &Actor) -> [Option<u32>; 6] {
    let yin = std::array::from_fn(|i| {
        let id = data.bag.active[i + 24]?;
        data.bag.entries.get(usize::from(id)).map(|e| &e.gear)
    });
    nioh3_pc30001::combat::equipment::summon_sources(yin, actor.attributes[6])
}

fn menu(
    data: &Stock,
    builder: &Builder<'_>,
    summary: &ActorSummary,
    exe: &Path,
    locale: Locale,
) -> Result<Value> {
    let actor = builder.actor;
    let books = Book::all(exe, builder.tables).map_err(|_| ReadIssue::CombatMotions.error())?;
    let catalog = Catalog::load(exe, locale).map_err(|_| ReadIssue::Catalog.error())?;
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
                .find(|s| move_label(s, locale))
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
                .map(|h| {
                    json!({"ordinal": h.ordinal, "frame": h.first_frame, "unarmed": h.uses_unarmed})
                })
                .collect::<Vec<_>>();
            actions.push(json!({
                "index": a.index,
                "name": name,
                "kind": kind,
                "enabled": known,
                "air": a.airborne,
                "hits": hits
            }));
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
            routes.push(json!({
                "start": route.start,
                "action": first.index,
                "paid": route.paid(),
                "templates": route.templates(),
                "enabled": enabled
            }));
        }
        families.push(json!({
            "family": family,
            "style": style,
            "weapons": weapons,
            "actions": actions,
            "routes": routes
        }));
    }
    let mut owned_sets = [Vec::new(), Vec::new()];
    for (style_idx, out) in owned_sets.iter_mut().enumerate() {
        let style_mask: u32 = 0x7FFu32 << (style_idx * 11);
        let mut by_side: BTreeMap<u16, (u16, u16, BTreeSet<u16>, BTreeSet<u16>)> = BTreeMap::new();
        for entry in &data.bag.entries {
            let g = &entry.gear;
            let page_slots = (entry.slots & style_mask) >> (style_idx * 11);
            if page_slots == 0
                || !g.permitted
                || g.marker == 0
                || g.marker_effect == 0
                || g.level == 0
            {
                continue;
            }
            let Some(row) = builder.tables.set(g.marker) else {
                continue;
            };
            let is_fixed = long(row, 16) != 0;
            if is_fixed && !(0..7).any(|i| word(row, 24 + 4 * i) == g.id) {
                continue;
            }
            let acc = by_side
                .entry(g.marker)
                .or_insert_with(|| (g.marker_effect, 0, BTreeSet::new(), BTreeSet::new()));
            acc.1 |= page_slots as u16;
            if is_fixed {
                acc.2.insert(g.id);
                if g.plus {
                    acc.3.insert(g.id);
                }
            }
        }
        let mut rows_vec = Vec::new();
        for (side, (marker, slot_mask, members, plus_members)) in by_side {
            let Some(set_row) = builder.tables.set(side) else {
                continue;
            };
            let is_fixed = long(set_row, 16) != 0;
            let max_pieces = if is_fixed {
                members.len().min(7) as u8
            } else {
                slot_mask.count_ones().min(7) as u8
            };
            let max_plus = if is_fixed {
                plus_members.len().min(7) as u8
            } else {
                0
            };
            let tiers = lock_tiers(set_row);
            if max_pieces == 0 || tiers.is_empty() {
                continue;
            }
            rows_vec.push((
                std::cmp::Reverse(max_pieces),
                marker,
                json!({
                    "marker": marker,
                    "max_pieces": max_pieces,
                    "max_plus": max_plus,
                    "tiers": tiers
                        .into_iter()
                        .map(|(pieces, plus)| json!({"pieces": pieces, "plus": plus}))
                        .collect::<Vec<_>>(),
                }),
            ));
        }
        rows_vec.sort_by_key(|(mp, mk, _)| (*mp, *mk));
        *out = rows_vec.into_iter().map(|(_, _, v)| v).collect();
    }
    Ok(json!({
        "kind": "menu",
        "held": data.held,
        "scrolls": data.scrolls,
        "stored": data.stored,
        "include_storage": data.include_storage,
        "admitted": data.bag.entries.len(),
        "ambiguous": data.ambiguous,
        "stale_worn": data.stale_worn,
        "summon_sources": fixed_summons(data, actor),
        "excluded": data.omitted,
        "tails": data.tails,
        "other": data.other,
        "water": owns(actor, 0x98cf),
        "upgrade": owns(actor, 0x2e74),
        "versatile_skill": actor.has_skill(0x8781),
        "shura_attack": summary.shura_attack,
        "shura_defense": summary.shura_defense,
        "clan_bonuses": summary.clan_bonuses,
        "unarmed_level": actor.unarmed_level,
        "unarmed_upgrade": actor.unarmed_upgrade,
        "unarmed_base": builder.unarmed_base,
        "arts_secret": actor.has_skill(0xfa29),
        "mystic_arts": summary.mystic_arts,
        "active": data.bag.active,
        "families": families,
        "sets": owned_sets
    }))
}

fn metrics(e: Line) -> Value {
    json!({"first": e.first, "six": e.six, "total": e.total, "hits": e.hits, "window": e.window})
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
                tiers.push(json!({
                    "count": t.threshold,
                    "plus": t.plus_only,
                    "group": t.key,
                    "without": without
                }));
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
                    if g.permitted && g.marker == entry.side && g.level != 0 {
                        alias = g.marker_effect;
                        positions.push(i);
                    }
                }
            }
            if alias == 0 || entry.count() == 0 {
                continue;
            }
            sets.push(json!({
                "marker": alias,
                "count": entry.count(),
                "plus": entry.enhanced(),
                "foreign": foreign,
                "reduced": set.reduction,
                "positions": positions,
                "tiers": tiers
            }));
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
            let score = s
                .trace(a, v, engine.window, |step| {
                    if step.ticks > 0 {
                        phases.push(json!({
                            "phase": step.phase,
                            "before": step.before,
                            "cost": step.cost,
                            "after": step.after,
                            "contacts": step.count,
                            "ticks": step.ticks,
                            "carry": step.carry
                        }));
                    }
                    for h in &step.hits[..step.count] {
                        split.push([h.physical, h.element, 0]);
                    }
                })
                .map_err(|e| reason(e).error())?;
            if score.total != p.line.total
                || score.window != p.line.window
                || score.six != p.line.six
            {
                return Err(ReadIssue::CombatReplay.error());
            }
        }
        Trial::Contact {
            model,
            action,
            hit,
            prior,
            scenario,
        } => {
            let (status, positive) =
                status_multiplier_for(model.r, model.actor, a, *prior, *scenario)
                    .map_err(|e| reason(e).error())?;
            let hit = model
                .contact_with(a, v, action, hit, positive, *scenario, true)
                .and_then(|d| d.settle(status))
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
    Ok(json!({
        "gear": gear,
        "hand": p.hand,
        "sets": sets,
        "reduction": active.reduction,
        "without_reduction": without_reduction,
        "hp": v.hp,
        "ki": v.ki,
        "attack": a.attack,
        "defense": v.defense,
        "agility": v.agility,
        "toughness": v.toughness,
        "toughness_grade": v.toughness_grade,
        "weight": a.weight,
        "capacity": v.capacity,
        "first": p.line.first,
        "six": p.line.six,
        "hits": p.line.hits,
        "window": p.line.window,
        "total": p.line.total,
        "changes": p.changes,
        "versatile": a.groups.lookup(0x8235).is_some(),
        "core": core,
        "ending": ending,
        "phases": phases,
        "split": split
    }))
}

fn solve(
    data: &Stock,
    engine: &Engine<'_>,
    load_cap: LoadCapWire,
    toughness_cap: ToughnessCapWire,
    locked_sets: &[LockedSetWire],
    scenario_json: Value,
    cancel: Option<&AtomicBool>,
) -> Result<Value> {
    let report = engine
        .run_with(Execution::default(), cancel)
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
        let best = add(g.best)?;
        let minimal = add(g.minimal)?;
        let same_sets = g.same_sets.map(&mut add).transpose()?;
        let same_gear = g.same_gear.map(&mut add).transpose()?;
        let same_cores = g.same_cores.map(&mut add).transpose()?;
        goals.push(json!({
            "goal": goal,
            "best": best,
            "minimal": minimal,
            "same_sets": same_sets,
            "same_gear": same_gear,
            "same_cores": same_cores
        }));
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
    Ok(json!({
        "kind": "result",
        "route": route,
        "action": action,
        "contact": contact,
        "family": engine.family.family,
        "hand": engine.baseline.hand,
        "style": engine.baseline.style,
        "changed_weapon": engine.baseline.changed_weapon,
        "defense": engine.trial.scenario().defense,
        "prior": engine.trial.prior(),
        "load_cap": load_cap.as_str(),
        "toughness_cap": toughness_cap.as_str(),
        "locked_sets": locked_sets,
        "base_feasible": report.base_feasible,
        "include_storage": data.include_storage,
        "scenario": scenario_json,
        "base": base,
        "goals": goals,
        "recipes": recipes,
        "coverage": coverage,
        "volume": report.volume.to_string(),
        "proof": {
            "method": "mask_dp_v1",
            "scored": proof.leaves.to_string(),
            "equivalent": proof.equivalent.to_string(),
            "dominated": proof.dominated.to_string(),
            "pruned": proof.bounded.to_string(),
            "infeasible": proof.infeasible.to_string(),
            "diagrams": report.diagrams,
            "nodes": report.nodes,
            "branches": report.branches.to_string()
        },
        "slots": engine.domain.slots.each_ref().map(Vec::len)
    }))
}

pub(super) fn project(
    s: &ReadOnlySnapshot,
    r: &Resources,
    plain: &[u8],
    exe: &Path,
    input: &Value,
    cancel: Option<&AtomicBool>,
) -> Result<Value> {
    let request: Request =
        serde_json::from_value(input.clone()).map_err(|_| ReadIssue::CombatAction.error())?;
    let include_storage = match &request {
        Request::Menu {
            include_storage, ..
        }
        | Request::Search {
            include_storage, ..
        } => *include_storage,
    };
    let summary = active_actor(s, r, plain)?;
    let tables = Tables::read(exe, r).map_err(|_| ReadIssue::Tables.error())?;
    let builder = Builder::read(r, &tables, &summary.actor).map_err(|e| reason(e).error())?;
    let data = inventory(s, &builder, include_storage)?;
    match request {
        Request::Menu { locale, .. } => menu(
            &data,
            &builder,
            &summary,
            exe,
            locale.unwrap_or(Locale::Chinese),
        ),
        Request::Search {
            family,
            attack,
            prior,
            different_cores,
            freeze_cores,
            keep_worn,
            cap,
            weapon,
            load_cap,
            toughness_cap,
            locked_sets,
            scenario,
            ..
        } => {
            if prior > 9
                || style(family).is_err()
                || (is_bare_handed(family) && weapon.is_some())
                || locked_sets.len() > 4
            {
                return Err(ReadIssue::CombatAction.error());
            }
            let mut resolved_locked = Vec::with_capacity(locked_sets.len());
            let mut seen_sides = BTreeSet::new();
            for req in &locked_sets {
                if !(2..=7).contains(&req.pieces) {
                    return Err(ReadIssue::CombatAction.error());
                }
                let alias = r
                    .effect(req.marker)
                    .map_err(|_| ReadIssue::CombatAction.error())?;
                let key = word(alias, 2);
                if key == 0 {
                    return Err(ReadIssue::CombatAction.error());
                }
                let grp = r.group(key).map_err(|_| ReadIssue::CombatAction.error())?;
                let side = word(grp, 8);
                let Some(set_row) = tables.set(side) else {
                    return Err(ReadIssue::CombatAction.error());
                };
                if !lock_tiers(set_row).contains(&(req.pieces, req.plus)) {
                    return Err(ReadIssue::CombatAction.error());
                }
                if !seen_sides.insert(side) {
                    return Err(ReadIssue::CombatAction.error());
                }
                resolved_locked.push(LockedSet {
                    side,
                    threshold: u32::from(req.pieces),
                    plus_only: req.plus,
                });
            }
            let (scenario, scenario_json) = scenario.resolve()?;
            if let Some(slot) = scenario.summon_slot {
                if fixed_summons(&data, builder.actor)[usize::from(slot - 1)].is_none() {
                    return Err(ReadIssue::CombatAction.error());
                }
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
                        .all(|a| a.art.kind == Art::None || owns(&summary.actor, a.art.key))
                    {
                        return Err(ReadIssue::CombatAction.error());
                    }
                    Trial::Series(Series {
                        program,
                        model: Model {
                            r,
                            actor: &summary.actor,
                            correction: &correction,
                        },
                        tariff: &tariff,
                        scenario,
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
                            actor: &summary.actor,
                            correction: &correction,
                        },
                        action,
                        hit,
                        prior,
                        scenario,
                    }
                }
            };
            let policy = Policy {
                weapon,
                cap,
                keep_worn,
                freeze_cores,
                different_cores,
                load_cap: load_cap.into_cap(),
                toughness_cap: toughness_cap.into_cap(),
                locked_sets: resolved_locked,
            };
            let engine = Engine::bind(&builder, &data.bag, family, policy, trial)
                .map_err(|e| reason(e).error())?;
            solve(
                &data,
                &engine,
                load_cap,
                toughness_cap,
                &locked_sets,
                scenario_json,
                cancel,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{move_label, Request};
    use nioh3_pc30001::Locale;

    #[test]
    fn lock_tier_and_cast_input_are_exact() {
        let mut row = [0u8; 220];
        row[16] = 1;
        row[52] = 5;
        row[60] = 1;
        row[76] = 6;
        row[80] = 1;
        row[84] = 1;
        row[100] = 3;
        assert_eq!(super::lock_tiers(&row), [(5, false), (6, true)].into());
        row[16] = 0;
        assert_eq!(super::lock_tiers(&row), [(5, false)].into());
        for enabled in [false, true] {
            for slot in [None, Some(0), Some(1), Some(6), Some(7)] {
                let s = super::ScenarioInput {
                    empowered_summoning: Some(enabled),
                    summon_slot: slot,
                    ..Default::default()
                };
                assert_eq!(
                    s.resolve().is_ok(),
                    matches!((enabled, slot), (false, None) | (true, Some(1..=6)))
                );
            }
        }
    }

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
    fn defaults_enforce_no_overload_and_distinct_cores(
    ) -> std::result::Result<(), serde_json::Error> {
        let req: Request = serde_json::from_str(
            r#"{"mode":"search","family":2,"attack":{"kind":"direct","action":0,"contact":0},"prior":0,"freeze_cores":false,"keep_worn":false,"cap":null,"weapon":null}"#,
        )?;
        assert!(matches!(
            req,
            Request::Search {
                different_cores: true,
                load_cap: super::LoadCapWire::NoOverload,
                toughness_cap: super::ToughnessCapWire::Unlimited,
                include_storage: false,
                ..
            }
        ));
        for (wire, expected) in [
            ("unlimited", super::ToughnessCapWire::Unlimited),
            ("grade_b", super::ToughnessCapWire::GradeB),
            ("grade_a", super::ToughnessCapWire::GradeA),
            ("grade_aa", super::ToughnessCapWire::GradeAA),
        ] {
            let parsed: super::ToughnessCapWire = serde_json::from_str(&format!("\"{wire}\""))?;
            assert_eq!(parsed, expected);
            assert_eq!(parsed.as_str(), wire);
            assert_eq!(serde_json::to_string(&parsed)?, format!("\"{wire}\""));
        }
        let full: Request = serde_json::from_str(
            r#"{"mode":"search","family":2,"attack":{"kind":"direct","action":0,"contact":0},"prior":0,"freeze_cores":false,"keep_worn":false,"cap":null,"weapon":null,"toughness_cap":"grade_aa","locked_sets":[{"marker":26650,"pieces":6,"plus":true}],"scenario":{"empowered_onmyo":true,"empowered_summoning":true,"summon_slot":1,"faint_infernal_glow":true}}"#,
        )?;
        assert!(matches!(
            full,
            Request::Search {
                toughness_cap: super::ToughnessCapWire::GradeAA,
                ref locked_sets,
                ..
            } if locked_sets.len() == 1
                && locked_sets[0].marker == 26650
                && locked_sets[0].pieces == 6
                && locked_sets[0].plus
        ));
        Ok(())
    }

    #[test]
    fn placeholders_do_not_rename_weapon_actions() {
        assert!(!move_label("", Locale::Chinese));
        assert!(!move_label("SKILL NAME DUMMY", Locale::Chinese));
        assert!(!move_label("SKILL NAME DUMMY", Locale::English));
        assert!(!move_label("None", Locale::English));
        assert!(move_label("\u{6c34}\u{5f62}\u{5251}", Locale::Chinese));
        assert!(move_label("Water Sword", Locale::English));
        assert!(move_label("\u{304b}\u{306a}\u{6280}", Locale::Japanese));
    }

    #[test]
    fn required_actor_save_fields_fail_closed_when_missing_or_malformed() {
        let mut mystic = Vec::with_capacity(4 + 27 * 20);
        mystic.extend_from_slice(&27u32.to_le_bytes());
        for i in 0..27u16 {
            mystic.extend_from_slice(&0x601f_2285u32.to_le_bytes());
            mystic.extend_from_slice(&12u32.to_le_bytes());
            mystic.extend_from_slice(&4u32.to_le_bytes());
            let prim = if i == 0 { 0xd609u16 } else { 0 };
            mystic.extend_from_slice(&prim.to_le_bytes());
            mystic.extend_from_slice(&0u16.to_le_bytes());
            mystic.extend_from_slice(&0u32.to_le_bytes());
        }
        let entries: [(u32, Vec<u8>); 6] = [
            (0x618d_6712, vec![0u8; 8580]),
            (0x32af_52f6, vec![0u8; 4 + 4 * 46]),
            (0x6291_8096, 870u32.to_le_bytes().to_vec()),
            (0x6df7_59e5, 200u32.to_le_bytes().to_vec()),
            (0x2ec1_e76c, 53u32.to_le_bytes().to_vec()),
            (0xe6de_8251, mystic),
        ];
        let mut plain = Vec::new();
        let mut full_ranges = std::collections::BTreeMap::new();
        for (tag, bytes) in &entries {
            let start = plain.len();
            plain.extend_from_slice(bytes);
            full_ranges.insert(*tag, start..plain.len());
        }
        // Complete save tags succeed with exact decoded values (no fixture substitution).
        let ok = super::read_required_actor_tags(&full_ranges, &plain);
        assert!(ok.is_ok());
        if let Ok(parsed) = ok {
            assert_eq!(parsed.shura_count_b, 870);
            assert_eq!(parsed.unarmed_level, 200);
            assert_eq!(parsed.unarmed_upgrade, 53);
            assert_eq!(parsed.mystic_assignments[0], [0xd609, 0]);
        }
        // Removing ANY required tag fails closed with LOADOUT_OPT_ACTOR.
        for &(tag, _) in &entries {
            let mut missing = full_ranges.clone();
            missing.remove(&tag);
            let err = super::read_required_actor_tags(&missing, &plain)
                .err()
                .map(|e| e.code);
            assert_eq!(err.flatten(), Some("LOADOUT_OPT_ACTOR"));
        }
        // Truncating shura_count_b, unarmed_level, unarmed_upgrade, or mystic_assignments fails closed.
        for tag in [0x6291_8096, 0x6df7_59e5, 0x2ec1_e76c, 0xe6de_8251] {
            let mut truncated = full_ranges.clone();
            if let Some(r) = truncated.get_mut(&tag) {
                r.end = r.start + 2;
            }
            let err = super::read_required_actor_tags(&truncated, &plain)
                .err()
                .map(|e| e.code);
            assert_eq!(err.flatten(), Some("LOADOUT_OPT_ACTOR"));
        }
    }
}
