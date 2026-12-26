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
pub fn write_error(e: WriteError) -> HostError {
    fail(match e {
        WriteError::Layout => "LOADOUT_LAYOUT",
        WriteError::Reference => "LOADOUT_REFERENCE",
        WriteError::Field => "LOADOUT_FIELD",
        WriteError::Ambiguous => "LOADOUT_AMBIGUOUS",
        WriteError::Capacity => "LOADOUT_CAPACITY",
        WriteError::Unsupported => "LOADOUT_UNSUPPORTED",
        WriteError::Stale => "LOADOUT_STALE",
        WriteError::PresetOccupied => "LOADOUT_PRESET_OCCUPIED",
        WriteError::PresetNameInvalid => "LOADOUT_PRESET_NAME_INVALID",
        WriteError::PresetFull => "LOADOUT_PRESET_FULL",
        WriteError::MissingItems => "LOADOUT_MISSING_ITEMS",
        WriteError::CoverageIncomplete => "LOADOUT_COVERAGE_INCOMPLETE",
        WriteError::ItemsInStorage => "LOADOUT_ITEM_IN_STORAGE",
        WriteError::EquipIncompatible => "LOADOUT_EQUIP_INCOMPATIBLE",
        WriteError::NoChanges => "LOADOUT_EQUIP_NO_CHANGES",
    })
}
pub fn write_readiness_json(r: &WriteReadiness) -> Value {
    json!({
        "empty_preset_slots": r.empty_preset_slots,
        "occupied_positions_count": r.occupied_positions_count,
        "resolved_held_count": r.resolved_held_count,
        "resolved_storage_count": r.resolved_storage_count,
        "resolved_scroll_count": r.resolved_scroll_count,
        "already_locked_count": r.already_locked_count,
        "to_lock_count": r.to_lock_count,
        "preset_ready": r.preset_ready,
        "preset_blockers": r.preset_blockers.iter().map(|b| b.as_str()).collect::<Vec<_>>(),
        "equip_ready": r.equip_ready,
        "equip_blockers": r.equip_blockers.iter().map(|b| b.as_str()).collect::<Vec<_>>(),
        "equip_all_ready": r.equip_all_ready,
        "equip_all_blockers": r.equip_all_blockers.iter().map(|b| b.as_str()).collect::<Vec<_>>(),
    })
}
pub fn preset_preview_json(p: &PresetWritePreview) -> Value {
    json!({
        "loadout_preset": {
            "preset_index": p.preset_index,
            "preset_name": p.preset_name,
            "positions_written": p.positions_written,
            "distinct_items": p.distinct_items,
            "held_items": p.held_items,
            "storage_items": p.storage_items,
            "scroll_items": p.scroll_items,
            "items_newly_locked": p.items_newly_locked,
            "items_already_locked": p.items_already_locked,
            "profile_source": p.profile_source,
        }
    })
}
pub fn equip_preview_json(p: &EquipWritePreview) -> Value {
    let mut preview = json!({
            "positions_written": p.positions_written,
            "equipment_changed": p.equipment_changed,
            "scrolls_changed": p.scrolls_changed,
            "hell_bindings_updated": p.hell_bindings_updated,
            "active_melee_clamped": p.active_melee_clamped,
            "soul_cores_untouched": p.soul_cores_untouched,
    });
    if !p.soul_cores_untouched {
        preview["soul_cores_changed"] = json!(p.soul_cores_changed);
        preview["prepared_onmyo_written"] = json!(p.prepared_onmyo_written);
        preview["serials_consumed"] = json!(p.serials_consumed);
        preview["seen_items_updated"] = json!(p.seen_items_updated);
    }
    json!({"loadout_equip":preview})
}

/// The runtime index and saves without the extra core maps keep their
/// existing capability sets.
pub fn advertise_core_equip(index: &mut Value) -> Result<()> {
    let save = &mut index["loadout_index"];
    if save["source_kind"] != "save" {
        return Err(unsupported());
    }
    let capabilities = save["capabilities"]
        .as_array_mut()
        .ok_or_else(unsupported)?;
    capabilities.push(json!("prepare_equip_with_cores"));
    Ok(())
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
        // A zero prefix is dormant even with a physical ID. Carry the ID and
        // roll for reroll seeding, without advertising any active effect flags.
        effects.push(
            if r == Role::Scroll && e.prefix_id() == 0 && !e.is_empty() && e.raw_id != 0 {
                json!({
                    "effect_id": e.raw_id, "group": 0, "value": 0,
                    "roll": e.roll_percent, "category": 0, "role": 0,
                    "fixed": false, "star": false, "skill": false, "familiarity": false
                })
            } else if e.is_empty() || (r == Role::Scroll && e.prefix_id() == 0) {
                Value::Null
            } else {
                json!({
                    "effect_id": e.raw_id, "group": e.prefix_id(), "value": e.value as u32,
                    "roll": e.roll_percent, "category": e.category(), "role": e.effect_flags & 3,
                    "fixed": e.category_and_flags & 64 != 0, "star": e.effect_flags & 4 != 0,
                    "skill": e.effect_flags & 64 != 0, "familiarity": e.effect_flags & 16 != 0
                })
            },
        );
    }
    Ok(json!({"kind":kind(r),"item_id":p.id(),"fields":fields,"effects":effects}))
}
pub(crate) fn occupied_scroll_effect(effect: &Value) -> bool {
    !effect.is_null() && effect["group"] != 0
}

pub(crate) fn exact_scroll(a: &Value, b: &Value) -> bool {
    ["kind", "item_id", "fields", "effects"]
        .iter()
        .all(|k| a[*k] == b[*k])
}

/// Compare two portable recipes for build-relevant equivalence.
///
/// For equipment and Soul Cores, playable build identity (`kind`, `item_id`,
/// `rarity`, `level`, `plus`, `hell`, `hell_skill`, `enhanced_skill`,
/// `set_bonus_plus`, and each occupied effect's `effect_id`, `group`,
/// `category`, `value`, `star`, `role`) must match, while instance history
/// (`seed`, `familiarity`, `appearance_id`, `level_before_forge`, `quantity`,
/// hidden `roll`, `fixed`, `skill`, and `familiarity` slot flags) is ignored.
/// Scrolls compare the played build. History and table markers only break ties.
pub fn equivalent(a: &Value, b: &Value) -> bool {
    equivalent_inner(a, b, true)
}

/// Compare two portable recipes ignoring only table-derived internal slot
/// markers (`group`, `category`, `role`) on equipment and Soul Cores.
///
/// Used alongside `record_markers_clean` so dirty-marker equipment/Soul Cores
/// (for example unmarked Grace `role=0` or stale `group` from `ReplacedEffect`)
/// can be cleanly rebuilt or matched to a clean local item without relaxing
/// `effect_id`, `value`, `star`, header fields, slot layout, or scroll build identity.
pub fn equivalent_build(a: &Value, b: &Value) -> bool {
    equivalent_inner(a, b, false)
}

fn equivalent_inner(a: &Value, b: &Value, check_markers: bool) -> bool {
    if a["kind"] != b["kind"] || a["item_id"] != b["item_id"] {
        return false;
    }
    match a["kind"].as_str() {
        Some("equipment" | "soul_core") => {
            let (af, bf) = (&a["fields"], &b["fields"]);
            let fields_match = [
                "rarity",
                "level",
                "plus",
                "hell",
                "hell_skill",
                "enhanced_skill",
                "set_bonus_plus",
            ]
            .iter()
            .all(|k| af[*k] == bf[*k]);
            if !fields_match {
                return false;
            }
            let (Some(ae), Some(be)) = (a["effects"].as_array(), b["effects"].as_array()) else {
                return false;
            };
            if ae.len() != 7 || be.len() != 7 {
                return false;
            }
            ae.iter().zip(be.iter()).all(|(x, y)| match (x, y) {
                (Value::Null, Value::Null) => true,
                (Value::Object(_), Value::Object(_)) => {
                    let core_ok = ["effect_id", "value", "star"]
                        .iter()
                        .all(|k| x[*k] == y[*k]);
                    core_ok
                        && (!check_markers
                            || ["group", "category", "role"].iter().all(|k| x[*k] == y[*k]))
                }
                _ => false,
            })
        }
        Some("scroll") => {
            let (Some(ae), Some(be)) = (a["effects"].as_array(), b["effects"].as_array()) else {
                return false;
            };
            ["rarity", "level", "playthrough"]
                .iter()
                .all(|k| a["fields"][*k] == b["fields"][*k])
                && ae.len() == 7
                && be.len() == 7
                && ae.iter().zip(be).all(|(x, y)| {
                    match (occupied_scroll_effect(x), occupied_scroll_effect(y)) {
                        (false, false) => true,
                        (true, true) => ["effect_id", "value", "star", "fixed"]
                            .iter()
                            .all(|k| x[*k] == y[*k]),
                        (true, false) | (false, true) => false,
                    }
                })
        }
        _ => false,
    }
}

/// Verify that an equipment or Soul Core portable recipe carries clean,
/// table-derived internal `(group, category, role)` markers for every occupied
/// effect slot. Scrolls use separate pool checks.
pub fn record_markers_clean(pc: &Equipment, row: &Value) -> bool {
    if !matches!(row["kind"].as_str(), Some("equipment" | "soul_core")) {
        return false;
    }
    let Some(item_id) = row["item_id"].as_u64().and_then(|n| u16::try_from(n).ok()) else {
        return false;
    };
    let Ok(template) = pc.r.item(item_id) else {
        return false;
    };
    let Some(effects) = row["effects"].as_array().filter(|a| a.len() == 7) else {
        return false;
    };
    for slot in effects {
        if slot.is_null() {
            continue;
        }
        if !slot.is_object() {
            return false;
        }
        let Some(key) = slot["effect_id"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|&k| k != 0)
        else {
            return false;
        };
        let Ok(effect_row) = pc.r.effect(key) else {
            return false;
        };
        let expected_group = crate::pc30001::word(effect_row, 2);
        let Ok(group_row) = pc.r.group(expected_group) else {
            return false;
        };
        let expected_category = crate::pc30001::word(group_row, 36) & 63;
        let Ok((expected_role, _)) = pc.classify_effect_role(template, key) else {
            return false;
        };
        if slot["group"].as_u64() != Some(u64::from(expected_group))
            || slot["category"].as_u64() != Some(u64::from(expected_category))
            || slot["role"].as_u64() != Some(u64::from(expected_role.flag_bits()))
        {
            return false;
        }
    }
    true
}
pub fn audit(pc: &'static Equipment, p: &Payload, r: Role) -> &'static str {
    if r == Role::Scroll {
        return "unverified";
    }
    audit_label(&pc.audit(&p.0, false))
}
pub(crate) fn audit_label(a: &Value) -> &'static str {
    match a["verdict"].as_str() {
        Some("natural") if a["natural"] == true => "natural",
        Some("unnatural") => "unnatural",
        Some("unknown") => "unknown",
        _ => "unverified",
    }
}
fn coverage(v: &ReadOnlySnapshot, d: &Detail, runtime_active: bool) -> Vec<&'static str> {
    let mut out = vec!["opaque_configuration"];
    if v.coverage == Coverage::Partial {
        out.push("partial_inventory")
    }
    if d.incomplete {
        out.push("reserved_data")
    }
    if d.quantities.is_none() {
        out.push(if runtime_active {
            "unavailable_shortcuts"
        } else {
            "shortcut_counts_unavailable"
        })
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
#[cfg(test)]
pub fn project(
    v: &ReadOnlySnapshot,
    params: &Value,
    snapshot: &str,
    source: Option<&str>,
    pc: &'static Equipment,
    exe: &Path,
) -> Result<Value> {
    project_for_build(v, params, snapshot, source, pc, exe, BUILD)
}
pub fn project_for_build(
    v: &ReadOnlySnapshot,
    params: &Value,
    snapshot: &str,
    source: Option<&str>,
    pc: &'static Equipment,
    exe: &Path,
    build: &str,
) -> Result<Value> {
    if !is_supported_build(build) {
        return Err(unsupported());
    }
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
            caps.extend(["review", "prepare_items", "prepare_preset", "prepare_equip"])
        }
        return Ok(json!({"loadout_index":{
            "source_kind": if save {"save"} else {"runtime"}, "snapshot_ref": snapshot,
            "source_sha256": source, "build": build, "active": character(&v.active),
            "presets": presets, "coverage": coverage(v,&v.active,!save), "capabilities": caps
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
                // Repeated references to the same local identity must still
                // agree on scroll history. Build matching is import-only.
                let same = if r == Role::Scroll {
                    exact_scroll(&portable.records[j], &row)
                } else {
                    equivalent(&portable.records[j], &row)
                };
                if key != p.key() || !same {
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
    let runtime_active = !save && v.selected.is_none();
    let styles = styles(&portable, d, runtime_active);
    let cores = (0..8)
        .map(|i| {
            json!({
                "slot": i, "polarity": if i<2 {"yang"} else {"yin"},
                "ref": portable.positions[22+i].map(ordinal)
            })
        })
        .collect::<Vec<_>>();
    let cov = coverage(v, d, runtime_active);
    let cfg = &d.config;
    let package = json!({
        "schema": "nioh3-loadout/v1", "game": "Nioh3", "build": build,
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
        assert!(parse(&raw.replacen("\"3.0.2.0\"", "\"3.1.1.0\"", 1)).is_ok());
        assert!(parse(&raw.replacen("\"3.0.2.0\"", "\"3.0.1.0\"", 1)).is_err());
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
    #[test]
    fn loadout_build_relevant_equivalence_and_shortcut_coverage() -> Result<()> {
        let base = json!({
            "kind": "equipment",
            "item_id": 0x98d8,
            "fields": {
                "appearance_id": 0x98d8, "quantity": 1,
                "level": 200, "level_before_forge": 180,
                "plus": 50, "familiarity": 999, "seed": 12345, "rarity": 5,
                "hell": true, "hell_skill": 0x99af, "enhanced_skill": 0,
                "set_bonus_plus": false
            },
            "effects": [
                {"effect_id": 100, "group": 10, "value": 55, "roll": 94, "category": 3, "role": 0, "fixed": true, "star": true, "skill": false, "familiarity": true},
                {"effect_id": 200, "group": 20, "value": 0, "roll": 0, "category": 12, "role": 2, "fixed": false, "star": false, "skill": false, "familiarity": false},
                null, null, null, null, null
            ]
        });
        // Instance history differences stay equivalent for equipment and soul_core.
        let mut history_variant = base.clone();
        history_variant["fields"]["seed"] = json!(54321);
        history_variant["fields"]["familiarity"] = json!(0);
        history_variant["fields"]["appearance_id"] = json!(0x1234);
        history_variant["fields"]["level_before_forge"] = json!(200);
        history_variant["fields"]["quantity"] = json!(2);
        history_variant["effects"][0]["roll"] = json!(100);
        history_variant["effects"][0]["fixed"] = json!(false);
        history_variant["effects"][0]["skill"] = json!(true);
        history_variant["effects"][0]["familiarity"] = json!(false);
        assert!(equivalent(&base, &history_variant));

        let mut core_a = base.clone();
        core_a["kind"] = json!("soul_core");
        let mut core_b = history_variant.clone();
        core_b["kind"] = json!("soul_core");
        assert!(equivalent(&core_a, &core_b));

        // Build-relevant changes break equivalence.
        for (ptr, val) in [
            ("/item_id", json!(0xED80)),
            ("/fields/rarity", json!(4)),
            ("/fields/level", json!(199)),
            ("/fields/plus", json!(49)),
            ("/fields/hell", json!(false)),
            ("/fields/hell_skill", json!(0)),
            ("/fields/enhanced_skill", json!(123)),
            ("/fields/set_bonus_plus", json!(true)),
            ("/effects/0/effect_id", json!(101)),
            ("/effects/0/value", json!(54)),
            ("/effects/0/star", json!(false)),
            ("/effects/1/role", json!(0)),
            ("/effects/1", Value::Null),
        ] {
            let mut changed = base.clone();
            *changed.pointer_mut(ptr).ok_or_else(invalid)? = val;
            assert!(!equivalent(&base, &changed), "expected mismatch for {ptr}");
            if ptr != "/effects/1/role" {
                assert!(
                    !equivalent_build(&base, &changed),
                    "expected equivalent_build mismatch for {ptr}"
                );
            }
        }

        // Table-derived internal markers (group, category, role) break strict equivalent()
        // but stay allowed by equivalent_build() on equipment and soul_core only.
        for (ptr, val) in [
            ("/effects/0/group", json!(0xDEAD)),
            ("/effects/0/category", json!(63)),
            ("/effects/1/role", json!(0)),
            ("/effects/0/role", json!(1)),
        ] {
            let mut dirty = base.clone();
            *dirty.pointer_mut(ptr).ok_or_else(invalid)? = val.clone();
            assert!(!equivalent(&base, &dirty), "strict mismatch for {ptr}");
            assert!(
                equivalent_build(&base, &dirty),
                "equivalent_build should allow dirty marker {ptr}"
            );
            let mut dirty_core = core_a.clone();
            *dirty_core.pointer_mut(ptr).ok_or_else(invalid)? = val;
            assert!(!equivalent(&core_a, &dirty_core));
            assert!(equivalent_build(&core_a, &dirty_core));
        }

        // Scroll history is not build identity.
        let scroll = json!({
            "kind": "scroll", "item_id": 0xe604,
            "fields": {"seed": 1, "revision": 2, "rarity": 4, "level": 200, "playthrough": 3, "recommended_level": 100, "completion_salt": 0, "transfer_count": 2, "attempts": 3, "finished": false, "mirror_rarity": 4},
            "effects": [
                {"effect_id": 100, "group": 10, "value": 55, "roll": 94, "category": 3, "role": 0, "fixed": true, "star": false, "skill": false, "familiarity": false},
                null, null, null, null, null, null
            ]
        });
        let mut scroll2 = scroll.clone();
        scroll2["fields"]["seed"] = json!(2);
        for key in [
            "completion_salt",
            "attempts",
            "recommended_level",
            "revision",
            "mirror_rarity",
            "transfer_count",
        ] {
            scroll2["fields"][key] = json!(7);
        }
        scroll2["fields"]["finished"] = json!(true);
        scroll2["effects"][0]["roll"] = json!(3);
        scroll2["effects"][0]["group"] = json!(99);
        assert!(equivalent(&scroll, &scroll2));
        assert!(equivalent_build(&scroll, &scroll2));
        for (path, value) in [
            ("/fields/playthrough", json!(2)),
            ("/fields/level", json!(199)),
            ("/fields/rarity", json!(3)),
            ("/effects/0/effect_id", json!(101)),
            ("/effects/0/value", json!(54)),
            ("/effects/0/fixed", json!(false)),
            ("/effects/0/star", json!(true)),
            ("/effects/0", Value::Null),
        ] {
            let mut changed = scroll2.clone();
            *changed.pointer_mut(path).ok_or_else(invalid)? = value;
            assert!(!equivalent(&scroll, &changed), "{path}");
        }

        // FB-07 coverage distinguishes runtime active (no shortcut items) from sources that carry item_ids without counts.
        let detail_no_counts = Detail {
            level: 1,
            shortcuts: [1; 32],
            quantities: None,
            ..Detail::default()
        };
        let detail_with_counts = Detail {
            quantities: Some([5; 32]),
            ..detail_no_counts.clone()
        };
        let snap = ReadOnlySnapshot {
            coverage: Coverage::Complete,
            headers: Vec::new(),
            active: detail_no_counts.clone(),
            selected: None,
            inventory: Vec::new(),
            equipment: [[0; 17]; 2],
            cores: [0; 10],
            current_style: 0,
        };
        assert_eq!(
            coverage(&snap, &detail_no_counts, true),
            vec!["opaque_configuration", "unavailable_shortcuts"]
        );
        assert_eq!(
            coverage(&snap, &detail_no_counts, false),
            vec!["opaque_configuration", "shortcut_counts_unavailable"]
        );
        assert_eq!(
            coverage(&snap, &detail_with_counts, false),
            vec!["opaque_configuration"]
        );
        Ok(())
    }
}
