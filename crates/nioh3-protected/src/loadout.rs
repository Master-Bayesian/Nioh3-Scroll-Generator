//! The portable boundary is an allowlist. Only the package is shareable.
use crate::{pc30001::Equipment, HostError};
use nioh3_domain::{loadout::*, record::ScrollRecordBytes};
use nioh3_pc30001::resources::LoadoutTables;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::OnceLock,
};
type Result<T> = std::result::Result<T, HostError>;
pub fn fail(code: &'static str) -> HostError {
    HostError::coded(code, code)
}
pub fn invalid() -> HostError {
    fail("LOADOUT_PACKAGE")
}
pub fn stale() -> HostError {
    fail("LOADOUT_STALE")
}
pub fn unsupported() -> HostError {
    fail("LOADOUT_UNSUPPORTED")
}
pub fn decode_error(e: Error) -> HostError {
    fail(match e {
        Error::Layout => "LOADOUT_LAYOUT",
        Error::Reference => "LOADOUT_REFERENCE",
        Error::Field => "LOADOUT_FIELD",
        Error::Ambiguous => "LOADOUT_AMBIGUOUS",
    })
}
pub fn selection(p: &Value) -> Result<SourceSelection> {
    match p["selection"]["kind"].as_str() {
        Some("preset") => p["selection"]["index"]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .and_then(PresetIndex::new)
            .map(SourceSelection::Preset)
            .ok_or_else(invalid),
        Some("active") => Ok(SourceSelection::Active),
        None if p.get("selection").is_none() => Ok(SourceSelection::Active),
        _ => Err(invalid()),
    }
}
pub fn status(b: Binding) -> &'static str {
    match b {
        Binding::SameSourceIdentity => "same_source_identity",
        Binding::EquivalentLocalRecipe => "equivalent_local_recipe",
        Binding::StorageOnly => "storage_only",
        Binding::Ambiguous => "ambiguous",
        Binding::Missing => "missing",
        Binding::UnverifiedCoverage => "unverified_coverage",
        Binding::Unsupported => "unsupported",
    }
}
pub fn kind(r: Role) -> &'static str {
    match r {
        Role::Equipment => "equipment",
        Role::SoulCore => "soul_core",
        Role::Scroll => "scroll",
    }
}
pub fn role(r: &Value) -> Result<Role> {
    match r["kind"].as_str() {
        Some("equipment") => Ok(Role::Equipment),
        Some("soul_core") => Ok(Role::SoulCore),
        Some("scroll") => Ok(Role::Scroll),
        _ => Err(invalid()),
    }
}
pub fn ordinal(i: usize) -> String {
    format!("r{:02}", i + 1)
}
/// Check the catalog before interpreting +02/+04/+14 as equipment fields.
/// Neither a shrine position nor the package's kind is authoritative.
pub fn fits(pc: &Equipment, id: u16, i: usize) -> bool {
    if Role::at(i) == Role::Scroll {
        return nioh3_save::UserLayout::Pc30001.difficulty(id).is_some();
    }
    let Ok(item) = pc.r.item(id) else {
        return false;
    };
    let mode = item[0x182];
    if i >= 22 {
        return mode == 9
            && pc
                .r
                .core_items()
                .any(|row| crate::pc30001::word(row, 338) == id);
    }
    match i % 11 {
        0 | 1 => mode == 1,
        2 => mode == 2,
        j @ 3..=9 => {
            mode == 3
                && crate::pc30001::long(item, 96)
                    == [0xdf9, 0x2b2f, 0x7b7, 0x403b, 0x9a9, 0x2d32, 0x2d32][j - 3]
        }
        _ => false,
    }
}
pub fn recipe(p: &Payload, r: Role) -> Result<Value> {
    let b = &p.0;
    let record = ScrollRecordBytes::from_slice(b).map_err(|_| unsupported())?;
    let fields = match r {
        Role::Scroll => {
            json!({
                "seed": record.displayed_seed(), "revision": b[15], "rarity": record.rarity(),
                "level": record.level(), "playthrough": nioh3_save::UserLayout::Pc30001.difficulty(p.id()),
                "recommended_level": record.recommended_level(), "completion_salt": record.completion_salt(),
                "transfer_count": record.transfer_count(), "attempts": b[51],
                "finished": b[27] & 16 != 0, "mirror_rarity": b[49]
            })
        }
        Role::Equipment | Role::SoulCore => {
            let f = nioh3_save::character::equipment_payload(b).map_err(|_| unsupported())?;
            json!({
                "appearance_id": f.appearance_id, "quantity": f.quantity,
                "level": f.level, "level_before_forge": f.level_before_forge,
                "plus": f.plus, "familiarity": f.familiarity, "seed": f.seed, "rarity": f.rarity,
                "hell": f.hell, "hell_skill": f.hell_skill, "enhanced_skill": f.enhanced_skill,
                "set_bonus_plus": f.set_bonus_plus
            })
        }
    };
    let mut effects = Vec::new();
    for i in 0..7 {
        let e = record.slot(i).map_err(|_| unsupported())?;
        effects.push(if e.is_empty() {
            Value::Null
        } else {
            json!({
                "effect_id": e.raw_id, "group": e.prefix_id(), "value": e.value as u32,
                "roll": e.roll_percent, "category": e.category(), "role": e.effect_flags & 3,
                "fixed": e.category_and_flags & 64 != 0, "star": e.effect_flags & 4 != 0,
                "skill": e.effect_flags & 64 != 0, "familiarity": e.effect_flags & 16 != 0
            })
        });
    }
    Ok(json!({"kind":kind(r),"item_id":p.id(),"fields":fields,"effects":effects}))
}
pub fn equivalent(a: &Value, b: &Value) -> bool {
    ["kind", "item_id", "fields", "effects"]
        .iter()
        .all(|k| a[*k] == b[*k])
}
pub fn audit(pc: &'static Equipment, p: &Payload, r: Role) -> &'static str {
    if r == Role::Scroll {
        return "unverified";
    }
    let a = pc.audit(&p.0, false);
    match a["verdict"].as_str() {
        Some("natural") if a["natural"] == true => "natural",
        Some("unnatural") => "unnatural",
        Some("unknown") => "unknown",
        _ => "unverified",
    }
}
fn coverage(v: &ReadOnlySnapshot, d: &Detail) -> Vec<&'static str> {
    let mut out = vec!["opaque_configuration"];
    if v.coverage == Coverage::Partial {
        out.push("partial_inventory")
    }
    if d.incomplete {
        out.push("reserved_data")
    }
    if d.quantities.is_none() {
        out.push("unavailable_shortcuts")
    }
    out
}
fn character(d: &Detail) -> Value {
    json!({"attributes":d.attributes,"level":d.level})
}
fn styles(v: &LoadoutV1<Value>, d: &Detail, runtime_active: bool) -> Value {
    let style = |i: usize| {
        let positions = CODES
            .iter()
            .enumerate()
            .map(|(j, c)| json!({"code": *c as u8, "ref": v.positions[i*11+j].map(ordinal)}))
            .collect::<Vec<_>>();
        let shortcuts = (i*16..i*16+16).map(|j| {
            json!({"item_id": (!runtime_active).then_some(d.shortcuts[j]), "count": d.quantities.map(|q|q[j])})
        }).collect::<Vec<_>>();
        json!({
            "style": (["samurai","ninja"][i]), "guardian_id": d.guardians[i],
            "positions": positions, "shortcuts": shortcuts
        })
    };
    json!([style(0), style(1)])
}
pub fn project(
    v: &ReadOnlySnapshot,
    params: &Value,
    snapshot: &str,
    source: Option<&str>,
    pc: &'static Equipment,
    exe: &Path,
) -> Result<Value> {
    let save = source.is_some();
    if params.get("selection").is_none() {
        let presets = v
            .headers
            .iter()
            .enumerate()
            .map(|(i, h)| {
                json!({
                    "index": i, "occupied": h.occupied, "level": h.level, "name": h.name,
                    "utc_seconds": h.utc_seconds.to_string()
                })
            })
            .collect::<Vec<_>>();
        let mut caps = vec!["inspect", "export"];
        if save {
            caps.extend(["review", "prepare_items"])
        }
        return Ok(json!({"loadout_index":{
            "source_kind": if save {"save"} else {"runtime"}, "snapshot_ref": snapshot,
            "source_sha256": source, "build": BUILD, "active": character(&v.active),
            "presets": presets, "coverage": coverage(v,&v.active), "capabilities": caps
        }}));
    }
    if params["snapshot_ref"] != snapshot {
        return Err(stale());
    }
    let d = v.selected.as_ref().unwrap_or(&v.active);
    let mut portable = LoadoutV1 {
        positions: [None; 30],
        records: Vec::new(),
    };
    let mut seen = BTreeMap::new();
    let mut bindings = Vec::new();
    let mut audits = Vec::new();
    for (i, entry) in d.positions.iter().enumerate() {
        let Some(p) = entry else { continue };
        if !fits(pc, p.id(), i) {
            return Err(fail("LOADOUT_FIELD"));
        }
        let r = Role::at(i);
        let mut row = recipe(p, r)?;
        let index = portable.records.len();
        if p.identity().0 != 0 {
            if let Some(&(j, key)) = seen.get(&p.identity()) {
                if key != p.key() || !equivalent(&portable.records[j], &row) {
                    return Err(fail("LOADOUT_AMBIGUOUS"));
                }
                portable.positions[i] = Some(j);
                continue;
            }
            seen.insert(p.identity(), (index, p.key()));
        }
        let id = ordinal(index);
        let binding = v.bind(p, r);
        let drift = v
            .inventory
            .iter()
            .find(|x| x.payload.identity() == p.identity())
            .is_some_and(|x| {
                x.payload.key() != p.key() || recipe(&x.payload, r).ok().as_ref() != Some(&row)
            });
        bindings.push(json!({"ref":id,"status":status(binding),"drift":drift}));
        audits.push(json!({"ref":id,"status":audit(pc,p,r)}));
        row["ref"] = json!(id);
        row["audit"] = json!({"status":"unverified","evidence_kind":"snapshot","reason_codes":["local_audit_required"]});
        row["coverage"] = json!(["unverified_history"]);
        portable.records.push(row);
        portable.positions[i] = Some(index);
    }
    let styles = styles(&portable, d, !save && v.selected.is_none());
    let cores = (0..8)
        .map(|i| {
            json!({
                "slot": i, "polarity": if i<2 {"yang"} else {"yin"},
                "ref": portable.positions[22+i].map(ordinal)
            })
        })
        .collect::<Vec<_>>();
    let cov = coverage(v, d);
    let cfg = &d.config;
    let package = json!({
        "schema": "nioh3-loadout/v1", "game": "Nioh3", "build": BUILD,
        "origin": if v.selected.is_some() {"shrine"} else {"active"},
        "coverage": cov, "character": character(d), "styles": styles,
        "cores": cores, "records": portable.records,
        "configuration": {
            "bindings": cfg.bindings, "controls": cfg.controls, "skills": cfg.skills,
            "prestige": cfg.prestige, "allocations": cfg.allocations, "benefits": cfg.benefits
        }
    });
    validate_refs(&package)?;
    let tables = if save || v.selected.is_some() {
        LoadoutTables::load(exe).ok()
    } else {
        None
    };
    let summary = json!({
        "character": character(d),
        "default_branch_skills": tables.as_ref().and_then(|t|t.default_skill_count(&cfg.skills)),
        "prestige_cost": tables.as_ref().and_then(|t|t.prestige_cost(&cfg.prestige))
    });
    Ok(json!({"loadout_detail":{
        "selection": params["selection"], "summary": summary, "styles": styles,
        "cores": cores, "coverage": cov, "bindings": bindings, "audits": audits, "package": package
    }}))
}

// Preserve the original UTF-8 document up to this point. Parsing into Value
// before checking object keys would silently accept last-key-wins imports.
#[derive(Clone, Copy)]
struct Strict(usize);
impl<'de> DeserializeSeed<'de> for Strict {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> std::result::Result<Value, D::Error> {
        if self.0 > MAX_DEPTH {
            return Err(de::Error::custom("depth"));
        }
        d.deserialize_any(Self(self.0 + 1))
    }
}
impl<'de> Visitor<'de> for Strict {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("loadout JSON")
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Value, A::Error> {
        let mut v = Vec::new();
        while let Some(x) = a.next_element_seed(self)? {
            v.push(x)
        }
        Ok(Value::Array(v))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> std::result::Result<Value, A::Error> {
        let mut v = serde_json::Map::new();
        while let Some(k) = a.next_key::<String>()? {
            if v.contains_key(&k) {
                return Err(de::Error::custom("duplicate"));
            }
            v.insert(k, a.next_value_seed(self)?);
        }
        Ok(Value::Object(v))
    }
}
pub fn parse(raw: &str) -> Result<Value> {
    if raw.len() > MAX_BYTES {
        return Err(invalid());
    }
    let mut de = serde_json::Deserializer::from_str(raw);
    let v = Strict(1).deserialize(&mut de).map_err(|_| invalid())?;
    de.end().map_err(|_| invalid())?;
    static SCHEMA: OnceLock<Option<jsonschema::Validator>> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| {
        jsonschema::validator_for(
            &serde_json::from_str(include_str!(
                "../../../packages/contracts/loadout-package-v1.schema.json"
            ))
            .ok()?,
        )
        .ok()
    });
    if !schema.as_ref().is_some_and(|s| s.is_valid(&v)) {
        return Err(invalid());
    }
    validate_refs(&v)?;
    if v["configuration"]["benefits"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .any(|x| x[1].as_u64().is_none_or(|n| n > 65535))
    {
        return Err(invalid());
    }
    for key in ["skills", "prestige"] {
        let mut seen = BTreeSet::new();
        for row in v["configuration"][key].as_array().ok_or_else(invalid)? {
            if row[0] == 0 || !seen.insert(row[0].as_u64()) || key == "prestige" && row[1] == 0 {
                return Err(invalid());
            }
        }
    }
    Ok(v)
}
pub fn references(v: &Value, i: usize) -> &Value {
    if i >= 22 {
        &v["cores"][i - 22]["ref"]
    } else {
        &v["styles"][i / 11]["positions"][i % 11]["ref"]
    }
}
fn validate_refs(v: &Value) -> Result<()> {
    let records = v["records"].as_array().ok_or_else(invalid)?;
    let mut seen = BTreeMap::new();
    let mut second = BTreeSet::new();
    for i in 0..30 {
        if i >= 22 {
            let core = &v["cores"][i - 22];
            if core["slot"] != i - 22 || core["polarity"] != if i < 24 { "yang" } else { "yin" } {
                return Err(invalid());
            }
        } else {
            let style = &v["styles"][i / 11];
            if style["style"] != ["samurai", "ninja"][i / 11]
                || style["positions"][i % 11]["code"] != CODES[i % 11] as u8
            {
                return Err(invalid());
            }
        }
        let id = references(v, i);
        if id.is_null() {
            continue;
        }
        let name = id.as_str().ok_or_else(invalid)?;
        if let Some(&j) = seen.get(name) {
            if i >= 22
                || j >= 11
                || i < 11
                || !second.insert(name)
                || !(i % 11 == j || matches!((i % 11, j), (0 | 1, 0 | 1) | (8 | 9, 8 | 9)))
            {
                return Err(invalid());
            }
        } else {
            let n = seen.len();
            if name != ordinal(n)
                || v["records"][n]["ref"] != *id
                || role(&v["records"][n])? != Role::at(i)
            {
                return Err(invalid());
            }
            seen.insert(name, i);
        }
    }
    if seen.len() != records.len() {
        return Err(invalid());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loadout_no_account_words() -> Result<()> {
        let mut p = Payload([0; 232]);
        p.0[0..2].copy_from_slice(&0xe604u16.to_le_bytes());
        let before = recipe(&p, Role::Scroll)?;
        p.0[2..4].copy_from_slice(&52341u16.to_le_bytes());
        p.0[4..6].copy_from_slice(&47293u16.to_le_bytes());
        p.0[20..24].copy_from_slice(&3187265914u32.to_le_bytes());
        p.0[40..48].fill(123);
        p.0[28..32].fill(42);
        assert_eq!(before, recipe(&p, Role::Scroll)?);
        for s in ["52341", "47293", "3187265914"] {
            assert!(!before.to_string().contains(s));
            assert!(!invalid().message.contains(s))
        }
        Ok(())
    }
    #[test]
    fn loadout_diagnostic_canary_is_valid_before_unknown_field() {
        let raw = include_str!("../../../apps/desktop/tests/loadout-canary.json")
            .replace("\"styles\":", &format!("\"styles\":{}", " ".repeat(900000)));
        assert!(
            raw.len() < MAX_BYTES
                && raw[..100].contains("710427163")
                && raw[raw.len() - 100..].contains("710427163")
        );
        assert!(parse(&raw).is_ok());
        assert!(parse(&raw.replacen('{', "{\"private\":true,", 1)).is_err());
    }
    #[test]
    fn loadout_strict_parse() {
        for raw in [
            "{\"a\":1,\"a\":2}",
            &"[".repeat(20),
            &" ".repeat(MAX_BYTES + 1),
        ] {
            assert_eq!(parse(raw), Err(invalid()))
        }
    }
}
