//! Installed PC 3.00.01 equipment projection. The cache owns one verified image.
//! Only equipment consumes the projected tables. Scrolls use Resources directly.
use crate::HostError;
use nioh3_domain::{
    effect::{EffectResourceBytes, EffectTableBytes, EffectTableIndex},
    equipment::{EquipmentRules, LegalValue},
    equipment_generation::{EquipmentGenerator, PlayerState, SET_BONUS_PLUS_FLAG},
};
use nioh3_pc30001::{
    equipment_rules::{self as eq, Grade},
    scroll_engine::WeightContext,
    Resources,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};
#[path = "pc30001_lifecycle.rs"]
pub(crate) mod lifecycle;

pub(crate) fn word(r: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([r[i], r[i + 1]])
}
pub(crate) fn long(r: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]])
}

pub struct Equipment {
    pub r: Resources,
    pub(crate) definitions: OnceLock<Value>,
    pub(crate) comparisons: std::sync::Mutex<BTreeMap<(u16, bool), Value>>,
    bytes: EffectResourceBytes,
    index: EffectTableIndex,
    rolls: [[f64; 101]; 6],
    pub skills: std::collections::BTreeSet<u16>,
    set_effects: std::collections::BTreeSet<u16>,
    starred_effects: Vec<u16>,
    known_effect_ranges: Vec<[u16; 2]>,
    column_scopes: [u8; 64],
    payload_groups: BTreeMap<u16, u16>,
}
static CACHE: OnceLock<(PathBuf, Equipment)> = OnceLock::new();

pub fn installed() -> Result<&'static Equipment, HostError> {
    let path = std::env::var_os("NIOH3_PC30001_EXECUTABLE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| HostError::rejected("PC30001_SOURCE_MISSING"))?;
    if CACHE.get().is_none() {
        static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = INIT
            .lock()
            .map_err(|_| HostError::rejected("PC3 cache unavailable"))?;
        if CACHE.get().is_none() {
            let loaded = Equipment::load(&path).map_err(HostError::rejected)?;
            let _ = CACHE.set((path.clone(), loaded));
        }
    }
    CACHE
        .get()
        .filter(|(p, _)| *p == path)
        .map(|(_, e)| e)
        .ok_or_else(|| HostError::rejected("PC30001_SOURCE_CHANGED"))
}

pub fn mask(p: &Value) -> Result<u8, HostError> {
    match (p.get("mode_mask"), p.get("grace_mask")) {
        (None, None) => Ok(1),
        (Some(a), Some(b)) if a != b => Err(HostError::invalid_request()),
        (Some(v), _) | (_, Some(v)) => v
            .as_u64()
            .filter(|v| matches!(v, 1 | 2 | 4))
            .map(|v| v as u8)
            .ok_or_else(HostError::invalid_request),
    }
}
pub fn validate(p: &Value) -> Result<(), HostError> {
    mask(p)?;
    let rarity = p["rarity"]
        .as_u64()
        .filter(|g| *g <= 5)
        .ok_or_else(HostError::invalid_request)?;
    if ["level", "generation_level"].iter().any(|k| {
        p.get(*k)
            .is_some_and(|n| n.as_u64().is_none_or(|v| !(1..=200).contains(&v)))
    }) || p.get("plus").is_some_and(|value| {
        value
            .as_u64()
            .is_none_or(|n| n > 120 || n > 0 && rarity < 3)
    }) {
        return Err(HostError::invalid_request());
    }
    Ok(())
}
impl Equipment {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let r = Resources::load(path)?;
        fn table<const N: usize>(t: &nioh3_pc30001::resources::Table<N>) -> EffectTableBytes {
            EffectTableBytes {
                row_size: N,
                rows: t.raw().to_vec(),
            }
        }
        // The domain equipment index shares strides except for the unused PC2
        // scroll selector. Enumerate the theoretical union of progress gates here.
        // Seed generation always uses the requested or save-derived player vector.
        let mut bytes = EffectResourceBytes {
            schema: nioh3_data::PC30001_DIRECTORY.into(),
            item: table(&r.item),
            effect: table(&r.effect),
            effect_group: table(&r.effect_group),
            category: table(&r.category),
            category_count_multiplier: table(&r.category_count_multiplier),
            level_curve: table(&r.level_curve),
            rarity_roll: table(&r.rarity_roll),
            optional_multiplier: table(&r.optional_multiplier),
            special_context: EffectTableBytes {
                row_size: 48,
                rows: vec![],
            },
            bonus_curve_rows: vec![],
            bonus_curve_index: vec![],
            playthrough_progress: vec![255; 6 * 16],
            grace_maps: vec![],
        };
        // PC3 repurposes +50 for the Grace mask. The shared equipment kernel
        // reads its journey-five multiplier there, so project +44 into that lane.
        for x in bytes.effect.rows.as_chunks_mut::<216>().0 {
            x.copy_within(68..72, 80);
        }
        let index = EffectTableIndex::from_resource(&bytes)
            .map_err(|e| format!("PC3 equipment tables: {e:?}"))?;
        let mut draws = [0u32; 46];
        for v in 0..=u16::MAX {
            draws[(u32::from(v) * 46 / 65536) as usize] += 1;
        }
        let mut rolls = [[0.; 101]; 6];
        for (g, dist) in rolls.iter_mut().enumerate() {
            let row = r.rarity(g as u8)?;
            let (lo, hi) = (long(row, 28), long(row, 32));
            if lo > hi || hi > 100 {
                return Err("invalid roll window".into());
            }
            for (a, n) in draws.iter().enumerate() {
                for (b, m) in draws.iter().enumerate() {
                    let v = a + b + 10 * usize::from(a == b);
                    let roll = (lo as f32 + ((hi - lo) * v as u32) as f32 / 100.) as usize;
                    dist[roll] += f64::from(*n) * f64::from(*m) / 4294967296.;
                }
            }
        }
        let skills = r.restricted_skills()?.into_keys().collect();
        let set_effects: std::collections::BTreeSet<u16> = r
            .item
            .rows()
            .iter()
            .map(|row| word(row, 0x154))
            .filter(|&id| id != 0)
            .collect();
        let mut starred_effects: Vec<u16> = r
            .effect
            .rows()
            .iter()
            .filter(|row| row[0x20] & 8 != 0)
            .map(|row| word(row, 0))
            .filter(|&id| id != 0)
            .collect();
        starred_effects.sort_unstable();
        starred_effects.dedup();
        let mut known_ids: Vec<u16> = r
            .effect
            .rows()
            .iter()
            .map(|row| word(row, 0))
            .filter(|&id| id != 0)
            .collect();
        known_ids.sort_unstable();
        known_ids.dedup();
        let known_effect_ranges =
            known_ids
                .into_iter()
                .fold(Vec::<[u16; 2]>::new(), |mut acc, id| {
                    match acc.last_mut() {
                        Some(last) if last[1].checked_add(1) == Some(id) => last[1] = id,
                        _ => acc.push([id, id]),
                    }
                    acc
                });
        let mut column_scopes = [0u8; 64];
        for row in r.item.rows() {
            let mode = row[0x182];
            let subtype = match mode {
                1 => long(row, 0x58),
                2 => long(row, 0x5c),
                3 => long(row, 0x60),
                _ => 0,
            };
            let bit = match mode {
                1 => nioh3_pc30001::EFFECT_SCOPE_MELEE,
                2 => nioh3_pc30001::EFFECT_SCOPE_RANGED,
                3 if subtype == 0x2d32 => nioh3_pc30001::EFFECT_SCOPE_ACCESSORY,
                3 => nioh3_pc30001::EFFECT_SCOPE_ARMOR,
                9 => nioh3_pc30001::EFFECT_SCOPE_SOUL_CORE,
                _ => 0,
            };
            let col = long(row, 0x15c);
            if bit != 0 && col < 64 {
                column_scopes[col as usize] |= bit;
            }
        }
        let mut payload_members: BTreeMap<&[u8], Vec<u16>> = BTreeMap::new();
        for row in r.effect.rows() {
            payload_members
                .entry(&row[2..216])
                .or_default()
                .push(word(row, 0));
        }
        let mut dup_groups: Vec<Vec<u16>> = payload_members
            .into_values()
            .filter(|ids| ids.len() >= 2)
            .map(|mut ids| {
                ids.sort_unstable();
                ids
            })
            .collect();
        dup_groups.sort_by_key(|ids| ids[0]);
        let mut payload_groups = BTreeMap::new();
        for (idx, ids) in dup_groups.into_iter().enumerate() {
            let gid = (idx + 1) as u16;
            for id in ids {
                payload_groups.insert(id, gid);
            }
        }
        Ok(Self {
            definitions: OnceLock::new(),
            comparisons: Default::default(),
            r,
            bytes,
            index,
            rolls,
            skills,
            set_effects,
            starred_effects,
            known_effect_ranges,
            column_scopes,
            payload_groups,
        })
    }

    pub(crate) fn effect_metadata_json(&self, id: u16) -> Option<Value> {
        let row = self.r.effect(id).ok()?;
        let flags = long(row, 28);
        let journey_start = [(1u8, 68usize), (3, 72), (4, 76)]
            .into_iter()
            .find_map(|(ng, off)| (f32::from_bits(long(row, off)) > 0.0).then_some(ng));
        Some(json!({
            "raw_rarity_tier": long(row, 36),
            "star": long(row, 32) & 8 != 0,
            "hell": flags & 0x10 != 0,
            "grace": flags & 2 != 0,
            "journey_start": journey_start,
            "scope": nioh3_pc30001::effect_scope_mask(row, &self.column_scopes),
            "payload_group": self.payload_groups.get(&id).copied(),
        }))
    }

    pub(crate) fn starred_effect_ids(&self) -> &[u16] {
        &self.starred_effects
    }

    pub(crate) fn known_effect_ranges(&self) -> &[[u16; 2]] {
        &self.known_effect_ranges
    }

    /// Shared Set/Grace/Ordinary classifier used by both `Equipment::patch`
    /// and `lifecycle::adjudicate`. Returns `(role, template_set_mismatch)`.
    pub(crate) fn classify_effect_role(
        &self,
        template: &[u8; 416],
        effect_id: u16,
    ) -> Result<(nioh3_save::character::SlotRole, bool), HostError> {
        let unsupported = || {
            HostError::coded(
                "EQUIPMENT_EFFECT_ID_UNSUPPORTED",
                format!("Unsupported effect {effect_id:#06x}"),
            )
        };
        if effect_id == 0 {
            return Err(unsupported());
        }
        let effect = self.r.effect(effect_id).map_err(|_| unsupported())?;
        let is_grace = long(effect, 0x1C) & 2 != 0;
        let template_set = word(template, 0x154);
        let is_local_innate =
            word(template, 0x158) == effect_id || word(template, 0x15A) == effect_id;
        // PC 3.0.2.0 0x202573..0x202A83: when a template declares an effect as a
        // local innate (+0x158/+0x15A) rather than its own Set (+0x154), the
        // native builder writes it without a role marker bit even if another
        // template declares the same ID at +0x154 (e.g. 0xF6B6 on 16 yokai weapons).
        if is_local_innate && template_set != effect_id && !is_grace {
            return Ok((nioh3_save::character::SlotRole::Ordinary, false));
        }
        let is_set = self.set_effects.contains(&effect_id);
        if is_grace && is_set {
            return Err(HostError::coded(
                "EQUIPMENT_EFFECT_ROLE_AMBIGUOUS",
                format!("Effect {effect_id:#06x} is marked as both Set and Grace"),
            ));
        }
        if is_grace {
            Ok((nioh3_save::character::SlotRole::Grace, false))
        } else if is_set {
            Ok((
                nioh3_save::character::SlotRole::Set,
                template_set != effect_id,
            ))
        } else {
            Ok((nioh3_save::character::SlotRole::Ordinary, false))
        }
    }
    pub fn rules(&'static self) -> &'static EquipmentRules<'static> {
        static RULES: OnceLock<EquipmentRules<'static>> = OnceLock::new();
        // The cache is process-scoped, and rules never reference caller-owned data.
        RULES.get_or_init(|| {
            // Identify Grace slots before checking the item's school and rarity.
            let graces = self
                .r
                .effect
                .rows()
                .iter()
                .filter(|row| row[28] & 2 != 0)
                .map(|row| u32::from(word(row, 0)));
            EquipmentRules::new(&self.index, &self.bytes.item, graces)
        })
    }
    pub fn hell_skills(&self, item: u16, level: u16) -> Vec<u16> {
        self.r
            .item(item)
            .map(|row| {
                self.r
                    .hell_martial_skills()
                    .filter(|s| s.matches(row, level))
                    .map(|s| s.skill)
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn enhanced_skills(&self, item: u16) -> Vec<eq::EnhancedSkill> {
        self.r
            .item(item)
            .map(|row| self.r.enhanced_skills_for_item(row))
            .unwrap_or_default()
    }
    /// Eligible Blacksmith-temperable Grace effect IDs for R4/R5 non-set,
    /// non-soul-core weapons and armor. Keeps `graces()` strictly natural-drop.
    pub fn blacksmith_graces(&self, item: &[u8; 416], rarity: u8, hell: bool) -> Vec<u16> {
        if !matches!(rarity, 4 | 5)
            || word(item, 0x154) != 0
            || !nioh3_domain::grace_seeker::supported_family(item[386], long(item, 0x60))
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        for g in nioh3_domain::grace_seeker::blacksmith_catalog() {
            if eq::blacksmith_grace_table_eligible(&self.r, item, g.effect, g.group, hell, 7) {
                out.push(g.effect);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn graces(
        &self,
        item: &[u8; 416],
        g: u8,
        m: u8,
        hell: bool,
        state: PlayerState,
    ) -> Result<Vec<u16>, HostError> {
        let ctx = WeightContext {
            ng: state.type_class,
            rarity: g,
            selector: 0,
            progress: state.progress.map(|v| v.min(i32::MAX as u32) as i32),
        };
        self.r
            .grace_pool(ctx, m, eq::item_grace_kind(long(item, 176)), hell)
            .map(|pool| pool.into_iter().map(|(id, _)| id).collect())
            .map_err(HostError::rejected)
    }
    pub(crate) fn projection_key(
        &self,
        p: &Value,
        state: PlayerState,
    ) -> Result<(Vec<u16>, bool), HostError> {
        validate(p)?;
        let rarity = p["rarity"]
            .as_u64()
            .ok_or_else(HostError::invalid_request)? as u8;
        let hell = p["hell"] == true;
        let id = p["item_id"]
            .as_u64()
            .and_then(|x| u16::try_from(x).ok())
            .ok_or_else(HostError::invalid_request)?;
        let item = self.r.item(id).map_err(HostError::rejected)?;
        let graces = self.graces(item, rarity, mask(p)?, hell, state)?;

        if !matches!(item[386], 1..=3 | 9) {
            return Err(HostError::rejected("Unsupported equipment class"));
        }
        if hell {
            if !eq::hell_eligible(item, 0, true) {
                return Err(HostError::rejected("Item is not Hell eligible"));
            }
            // Bound the theoretical conversion by progress. This is not a claim
            // that this player owns the DLC or has triggered the conversion.
            let grade = Grade::new(rarity).map_err(HostError::rejected)?;
            let possible = self
                .r
                .hell_grade(
                    grade,
                    state.progress.map(|n| n.min(i32::MAX as u32) as i32),
                    2,
                    true,
                )
                .map_err(HostError::rejected)?;
            if possible != grade {
                return Err(HostError::rejected("Hell grade exceeds progress"));
            }
        }

        Ok((graces, hell && rarity == 5))
    }
    pub fn projected(
        &self,
        p: &Value,
        state: PlayerState,
    ) -> Result<EffectResourceBytes, HostError> {
        let (graces, fifth) = self.projection_key(p, state)?;
        Ok(self.project_tables(&graces, fifth))
    }
    pub(crate) fn project_tables(&self, graces: &[u16], fifth: bool) -> EffectResourceBytes {
        let mut data = self.bytes.clone();
        // The shared Hell preparation accepts at most grade four. Its generator
        // branches on >=4 and reads all grade-specific inputs from these three
        // tables. Project grade five into that lane only for this preparation.
        if fifth {
            data.rarity_roll.rows.copy_within(5 * 248..6 * 248, 4 * 248);
            for row in data.category.rows.as_chunks_mut::<108>().0 {
                row.copy_within(34..36, 32);
            }
        }
        for row in data.effect.rows.as_chunks_mut::<216>().0 {
            if fifth {
                row.copy_within(60..64, 56);
            }
            if row[28] & 2 != 0 && !graces.contains(&word(row, 0)) {
                row[28] &= !2;
            }
        }
        data
    }
    pub(crate) fn soul_generator(&self) -> EquipmentGenerator<'_> {
        self.generator(&self.bytes)
    }
    pub fn generator<'a>(&'a self, data: &'a EffectResourceBytes) -> EquipmentGenerator<'a> {
        EquipmentGenerator::new(data, &self.index)
    }
    pub fn values(
        &self,
        id: u16,
        item: Option<u16>,
        g: u8,
        level: u16,
        familiar: bool,
    ) -> Result<Vec<LegalValue>, String> {
        let grade = Grade::new(g)?;
        let row = item.map(|i| self.r.item(i)).transpose()?;
        let acc = row.is_some_and(eq::secondary);
        let fam = familiar && row.is_some_and(|i| eq::familiarity_cap(i, g) > 0);
        let mut by = BTreeMap::new();
        for (roll, &probability) in self.rolls[g as usize].iter().enumerate() {
            if probability == 0. {
                continue;
            }
            let roll = roll as u8;
            let value = self
                .r
                .normalize_slot(id, roll, grade.value_level(level), fam, acc)?
                .value;
            let v = by.entry(value).or_insert(LegalValue {
                value,
                roll_min: roll,
                roll_max: roll,
                probability: 0.,
                top_fraction: 0.,
            });
            v.roll_max = roll;
            v.probability += probability;
        }
        let mut out: Vec<_> = by.into_values().collect();
        out.sort_by_key(|x| x.roll_max);
        let mut sum = 0.;
        for v in out.iter_mut().rev() {
            sum += v.probability;
            v.top_fraction = sum;
        }
        Ok(out)
    }
    pub fn normalize(&self, record: &mut [u8; 240], level: u16, rarity: u8) -> Result<(), String> {
        let id = word(record, 0);
        record[48] = rarity;
        let grade = Grade::new(rarity)?;
        let item = self.r.item(id)?;
        record[6..8].copy_from_slice(&level.to_le_bytes());
        let flags = long(record, 0x18) & !SET_BONUS_PLUS_FLAG
            | if eq::set_bonus_plus_eligible(item, rarity) {
                SET_BONUS_PLUS_FLAG
            } else {
                0
            };
        record[0x18..0x1C].copy_from_slice(&flags.to_le_bytes());
        let value_level = lifecycle::birth_value_level(item[0x182], level, flags, grade);
        let mut slots = [[0; 24]; 7];
        for (s, from) in slots
            .iter_mut()
            .zip(record[52..220].as_chunks::<24>().0.iter())
        {
            s.copy_from_slice(from);
            if long(s, 4) != u32::MAX {
                self.r
                    .normalize_slot(word(s, 4), s[12], value_level, false, eq::secondary(item))?
                    .apply(s);
            }
        }
        self.r.exchange(id, &mut slots)?;
        record[52..220].copy_from_slice(slots.as_flattened());
        Ok(())
    }
}

pub(crate) fn reject_legacy_set_bonus_plus(
    patch: &nioh3_save::character::EquipmentPatch,
) -> Result<(), HostError> {
    if patch.set_bonus_plus.is_some() {
        return Err(HostError::coded(
            "EQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED",
            "Set Bonus+ requires PC 3.x",
        ));
    }
    Ok(())
}

impl Equipment {
    /// Resource facts only. A recipe row or price does not authorize a transaction.
    pub fn facts(&self, item: u16, g: u8, level: u16) -> Result<Value, String> {
        let grade = Grade::new(g)?;
        let row = self.r.item(item)?;
        let rarity = self.r.rarity(g)?;
        let price = self.r.soul_price(grade, level, 0, 1)?;
        let core = self.r.soul_cores()?.into_iter().find(|x| x.item == item);
        let recipes = self
            .r
            .recipes()
            .filter(|x| x.item == item)
            .map(|x| json!({"key":x.key,"level_override":x.level_override,"materials":x.materials}))
            .collect::<Vec<_>>();
        Ok(json!({
            "level_cap":eq::STORED_LEVEL_CAP,"value_level":grade.value_level(level),
            "roll_window":[long(rarity,28),long(rarity,32)],
            "plus_caps":eq::PLUS_CAPS,"shrine_increase_caps":eq::SHRINE_INCREASE_CAPS,
            "direct_base":eq::DIRECT_BASE,"penance_floors":eq::PENANCE_FLOORS,
            "item_range":eq::item_range(row,grade),
            "soul_core":core.map(|c|[u32::from(c.yokai),c.price_parameter]),
            "soul_price_base":price.base,"soul_price_level":price.level,
            "soul_plus_prices":self.r.soul_levels().take(121).map(|x|x.plus_cost).collect::<Vec<_>>(),
            "forge_recipes":recipes,
            "temper_level":matches!(row[386],1..=3).then_some(level),
            "temper_coefficient":self.r.param(0xb339)?,
            "restricted_skill_keys":self.skills
        }))
    }

    pub fn check_hell(
        &self,
        item: u16,
        level: u16,
        hell: bool,
        skill: u16,
        flags: u32,
    ) -> Result<(), HostError> {
        let row = self
            .r
            .item(item)
            .map_err(|error| HostError::coded("EQUIPMENT_HELL_COMBINATION_UNSUPPORTED", error))?;
        if !matches!(row[386], 1..=3 | 9) {
            return Err(HostError::coded(
                "EQUIPMENT_HELL_COMBINATION_UNSUPPORTED",
                "Unsupported equipment class",
            ));
        }
        let invalid = if hell {
            !eq::hell_eligible(row, flags, true) || !self.hell_skills(item, level).contains(&skill)
        } else {
            skill != 0
        };
        if invalid {
            return Err(HostError::coded(
                "EQUIPMENT_HELL_COMBINATION_UNSUPPORTED",
                "Invalid Hell conversion or martial skill",
            ));
        }
        Ok(())
    }
    pub fn check_enhanced_skill(
        &self,
        item: u16,
        rarity: u8,
        hell: bool,
        enhanced_skill: u16,
        flags: u32,
    ) -> Result<(), HostError> {
        if enhanced_skill == 0 {
            return Ok(());
        }
        let row = self
            .r
            .item(item)
            .map_err(|error| HostError::coded("INVALID_ENHANCED_SKILL", error))?;
        if row[386] != 1 {
            return Err(HostError::coded(
                "INVALID_ENHANCED_SKILL",
                "Enhanced martial arts are only valid on melee weapons",
            ));
        }
        if rarity != 5 {
            return Err(HostError::coded(
                "INVALID_ENHANCED_SKILL",
                "Enhanced martial arts require rarity 5",
            ));
        }
        if hell || (flags & 0x10_0000) != 0 {
            return Err(HostError::coded(
                "INVALID_ENHANCED_SKILL",
                "Hell weapons cannot carry an enhanced martial art",
            ));
        }
        if !self
            .r
            .enhanced_skills_for_item(row)
            .iter()
            .any(|s| s.skill == enhanced_skill)
        {
            return Err(HostError::coded(
                "INVALID_ENHANCED_SKILL",
                "Selected enhanced martial art is not legal for this weapon family",
            ));
        }
        Ok(())
    }
    pub fn patch(
        &'static self,
        record: &[u8],
        patch: &mut nioh3_save::character::EquipmentPatch,
    ) -> Result<(), HostError> {
        let fields =
            nioh3_save::character::equipment_fields(record).map_err(HostError::from_save)?;
        let id = fields.item_id;
        let unsupported_item = || {
            HostError::coded(
                "EQUIPMENT_TEMPLATE_UNSUPPORTED",
                format!("Unknown equipment template {id:#06x}"),
            )
        };
        let row = self.r.item(id).map_err(|_| unsupported_item())?;
        let item = self.rules().item(id).ok_or_else(unsupported_item)?;
        let level = patch.level.unwrap_or(fields.level);
        let grade = Grade::new(patch.rarity.unwrap_or(fields.rarity))
            .map_err(|error| HostError::coded("EQUIPMENT_RARITY_UNSUPPORTED", error))?;
        if patch.level == Some(0) || patch.level_before_forge == Some(0) {
            return Err(HostError::coded(
                "EQUIPMENT_LEVEL_UNSUPPORTED",
                "Equipment levels must be positive",
            ));
        }
        if patch
            .familiarity
            .is_some_and(|value| value > i32::MAX as u32)
        {
            return Err(HostError::coded(
                "EQUIPMENT_FAMILIARITY_UNSUPPORTED",
                "Equipment familiarity exceeds the signed 32-bit range",
            ));
        }
        if patch.set_bonus_plus == Some(true) && !eq::set_bonus_plus_eligible(row, grade.get()) {
            return Err(HostError::coded(
                "EQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED",
                "Set Bonus+ requires rarity 5 equipment from a fixed set",
            ));
        }
        if patch.set_bonus_plus.is_none()
            && patch
                .rarity
                .is_some_and(|rarity| rarity < fields.rarity && rarity < 5)
            && fields.set_bonus_plus
        {
            patch.set_bonus_plus = Some(false);
        }
        if patch.hell == Some(false) && patch.hell_skill.is_none() {
            patch.hell_skill = Some(0);
        }
        let target_hell = patch.hell.unwrap_or(fields.hell);
        let target_flags = if target_hell {
            long(record, 24) | 0x10_0000
        } else {
            long(record, 24) & !0x10_0000
        };
        if patch.hell.is_some() || patch.hell_skill.is_some() || fields.hell {
            self.check_hell(
                id,
                level.min(eq::STORED_LEVEL_CAP),
                target_hell,
                patch.hell_skill.unwrap_or(fields.hell_skill),
                long(record, 24),
            )?;
        }
        let enhanced_eligible =
            row[386] == 1 && grade.get() >= 5 && !target_hell && (target_flags & 0x10_0000) == 0;
        if patch.enhanced_skill.is_none() && fields.enhanced_skill != 0 && !enhanced_eligible {
            patch.enhanced_skill = Some(0);
        }
        let target_enhanced = patch.enhanced_skill.unwrap_or(fields.enhanced_skill);
        if patch.enhanced_skill.is_some() || fields.enhanced_skill != 0 {
            self.check_enhanced_skill(id, grade.get(), target_hell, target_enhanced, target_flags)?;
        }
        let familiar = eq::familiarity_cap(row, grade.get()) != 0
            && (patch.familiarity.unwrap_or(fields.familiarity) > 0 || record[24] & 1 != 0);
        let skills = self.rules().skill_pool(item, grade.get());
        let ordinary = self.rules().random_pool(item, grade.get());
        use nioh3_save::character::{FixedMarker, SlotRole};
        // Resolve the complete destination before considering reordered innates.
        let mut target_ids: [u32; 7] = std::array::from_fn(|i| long(record, 0x38 + 24 * i));
        let mut seen = [false; 7];
        for e in &patch.effects {
            if seen
                .get_mut(e.index)
                .is_none_or(|slot| std::mem::replace(slot, true))
            {
                return Err(HostError::coded(
                    "EQUIPMENT_EFFECT_SLOT_INVALID",
                    format!("Effect slot {} is out of range or repeated", e.index),
                ));
            }
            target_ids[e.index] = e.effect_id;
        }
        let roles = self
            .rules()
            .slot_roles(item, grade.get(), target_hell)
            .unwrap_or_default();
        let innate_roles = eq::innate(row)
            .into_iter()
            .filter(|&id| id != 0)
            .zip(&roles);
        let mut soul_core_random_substantive_edit = false;
        for e in &mut patch.effects {
            let entry_offset = 0x34 + 24 * e.index;
            let existing_id = long(record, entry_offset + 4);
            let existing_value = long(record, entry_offset + 8);
            let existing_roll = record[entry_offset + 12];
            let same_id = existing_id == e.effect_id;
            if row[386] == 9
                && e.index >= 2
                && (!same_id
                    || e.value != existing_value
                    || e.roll.is_some_and(|r| r != existing_roll))
            {
                soul_core_random_substantive_edit = true;
            }
            e.fixed_marker = if same_id {
                FixedMarker::Preserve
            } else {
                FixedMarker::Clear
            };
            if e.effect_id == u32::MAX {
                e.role = Some(nioh3_save::character::SlotRole::Empty);
                e.star = Some(false);
                e.familiarity_applied = None;
                e.skill_slot = None;
                continue;
            }
            let unsupported_effect = || {
                HostError::coded(
                    "EQUIPMENT_EFFECT_ID_UNSUPPORTED",
                    format!("Unsupported effect {:#06x}", e.effect_id),
                )
            };
            let key = u16::try_from(e.effect_id)
                .ok()
                .filter(|key| *key != 0)
                .ok_or_else(unsupported_effect)?;
            let (role, _template_set_mismatch) = self.classify_effect_role(row, key)?;
            let effect_row = self.r.effect(key).map_err(|_| unsupported_effect())?;
            e.role = Some(role);
            if !same_id {
                e.fixed_marker = match role {
                    SlotRole::Set => FixedMarker::Set,
                    // Only an unambiguous local weapon innate occupies the fixed branch.
                    // A Hell replacement consumes the first innate, even after reordering.
                    SlotRole::Ordinary
                        if matches!(row[386], 1 | 2)
                            && key != word(row, 0x154)
                            && innate_roles.clone().any(|(id, &r)| {
                                id == key && r == nioh3_domain::equipment::SlotRole::Innate
                            })
                            && target_ids.iter().filter(|&&id| id == e.effect_id).count() == 1 =>
                    {
                        FixedMarker::Set
                    }
                    SlotRole::Ordinary | SlotRole::Grace | SlotRole::Empty => FixedMarker::Clear,
                };
            }
            if !same_id && e.star.is_none() {
                e.star = Some(effect_row[0x20] & 8 != 0);
            }
            let marker_only = same_id
                && e.value == existing_value
                // Supplying even the stored roll explicitly requests cache normalization.
                && e.roll.is_none()
                && patch.level.is_none()
                && patch.rarity.is_none()
                && patch.familiarity.is_none();
            if marker_only {
                e.roll = None;
                e.group = None;
                e.category = None;
                e.familiarity_applied = None;
                e.skill_slot = None;
                continue;
            }
            let roll = e.roll.unwrap_or(existing_roll);
            let v = self
                .r
                .normalize_slot(
                    key,
                    roll,
                    grade.value_level(level.min(eq::STORED_LEVEL_CAP)),
                    familiar,
                    eq::secondary(row),
                )
                .map_err(|_| unsupported_effect())?;
            if word(self.r.group(v.group).map_err(|_| unsupported_effect())?, 36) >= 64 {
                return Err(unsupported_effect());
            }
            e.group = Some(v.group);
            e.category = Some(v.category);
            e.familiarity_applied = Some(v.familiarity && v.value as u32 == e.value);
            let restricted = skills.iter().any(|x| x.effect_id == key)
                && self
                    .rules()
                    .effect_skill_key(key)
                    .is_some_and(|k| self.skills.contains(&k));
            e.skill_slot = Some(
                restricted
                    && (!ordinary.iter().any(|x| x.effect_id == key)
                        || fields.skill_slots[e.index]),
            );
        }
        // PC 3.0.2.0 Shrine Soul Core tempering (0xFE1AE4) unconditionally bumps
        // word(record, 0x0C) at 0x0FE22D8 after renormalizing all occupied slots
        // (0x0FE222C..0x0FE22D6) to grade.value_level(level), and Shrine level
        // enhancement (0x2353B9C -> 0x3475DC -> 0x347604) renormalizes all slots
        // without touching +0x0C.
        if row[386] == 9 && soul_core_random_substantive_edit && patch.reroll_count.is_none() {
            patch.reroll_count = Some(word(record, 0x0C).saturating_add(1));
        }
        if row[386] == 9
            && (soul_core_random_substantive_edit
                || patch.level.is_some()
                || patch.rarity.is_some())
        {
            let value_level = grade.value_level(level.min(eq::STORED_LEVEL_CAP));
            let secondary = eq::secondary(row);
            for (index, &already_patched) in seen.iter().enumerate() {
                if already_patched {
                    continue;
                }
                let entry_offset = 0x34 + 24 * index;
                let existing_id = long(record, entry_offset + 4);
                if existing_id == u32::MAX {
                    continue;
                }
                let Ok(key) = u16::try_from(existing_id) else {
                    continue;
                };
                if key == 0 || self.r.effect(key).is_err() {
                    continue;
                }
                let existing_roll = record[entry_offset + 12];
                if existing_roll > 100 {
                    continue;
                }
                let Ok(v) =
                    self.r
                        .normalize_slot(key, existing_roll, value_level, familiar, secondary)
                else {
                    continue;
                };
                if !self.r.group(v.group).is_ok_and(|g| word(g, 36) < 64) {
                    continue;
                }
                let normalized_value = v.value as u32;
                let existing_value = long(record, entry_offset + 8);
                let existing_familiarity = record[entry_offset + 14] & 0x10 != 0;
                if existing_value == normalized_value && existing_familiarity == v.familiarity {
                    continue;
                }
                patch
                    .effects
                    .push(nioh3_save::character::EquipmentEffectPatch {
                        index,
                        effect_id: existing_id,
                        value: normalized_value,
                        roll: None,
                        star: None,
                        role: None,
                        fixed_marker: FixedMarker::Preserve,
                        group: None,
                        category: None,
                        familiarity_applied: Some(v.familiarity),
                        skill_slot: None,
                    });
            }
        }
        Ok(())
    }

    pub fn audit(&'static self, record: &[u8], replayed: bool) -> Value {
        use crate::equipment_rules::{finding_json, record_audit_json};
        use nioh3_domain::equipment::Finding;

        let (mut audit, value_diags, blacksmith_grace_slots, candidate) =
            lifecycle::adjudicate_detailed(self, record);
        let purification = candidate.finalize(&mut audit, replayed);
        let mut out = record_audit_json(&audit);
        if let Some(slots) = record.get(0x34..0xdc) {
            out["unlocked_slots"] = json!(slots
                .as_chunks::<24>()
                .0
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (s[13] & 0x40 == 0).then_some(i))
                .collect::<Vec<_>>());
        }
        if !value_diags.is_empty() {
            for list_key in ["findings", "unverified"] {
                if let Some(items) = out[list_key].as_array_mut() {
                    for item in items.iter_mut() {
                        if item["code"] == "value_not_natural" {
                            if let Some(slot) = item["slot"].as_u64() {
                                if let Some(diag) =
                                    value_diags.iter().find(|d| d.slot as u64 == slot)
                                {
                                    item["lane"] = json!(diag.lane);
                                    item["roll"] = json!(diag.roll);
                                    item["expected_value"] = json!(diag.expected_value);
                                    item["familiarity_mismatch"] = json!(diag.familiarity_mismatch);
                                    item["out_of_range"] = json!(diag.out_of_range);
                                }
                            }
                        }
                    }
                }
            }
        }
        out["affixes_replayed"] = json!(replayed && audit.findings.is_empty());
        let mut info = Vec::new();
        if purification == lifecycle::Purification::Compatible {
            info.push(json!({"code":"crucible_r5_purification_five_affixes"}));
        }
        for slot in blacksmith_grace_slots {
            info.push(json!({ "code": "blacksmith_temperable_grace", "slot": slot }));
        }
        if record.len() >= 0x31 {
            let skill = word(record, 0x12);
            let flags = long(record, 0x18);
            if matches!(skill, 0x0606 | 0x6EB6)
                && self
                    .check_enhanced_skill(
                        word(record, 0),
                        record[0x30],
                        flags & (1 << 20) != 0,
                        skill,
                        flags,
                    )
                    .is_ok()
            {
                info.push(finding_json(&Finding::EnhancedSkillDeadRoll));
            }
        }
        if !info.is_empty() {
            out["info"] = json!(info);
        }
        out
    }

    fn grace_allows(
        &'static self,
        item: &[u8; 416],
        effect: &[u8; 216],
        rarity: u8,
        hell: bool,
    ) -> bool {
        eq::mode_gate(
            long(effect, 28),
            word(effect, 80),
            eq::item_grace_kind(long(item, 176)),
            hell,
            7,
        ) && self
            .rules()
            .effect(word(effect, 0))
            .is_some_and(|def| def.rarity_weight(rarity) > 0.0)
    }
}

pub fn query(root: &Path, op: &str, p: &Value) -> Result<Value, HostError> {
    let equipment = installed()?;
    let pc = Some(equipment);
    match op {
        "equipment_selection" => crate::equipment_rules::equipment_selection(root, p, equipment),
        "equipment_definitions" => Ok(crate::equipment_rules::equipment_definitions(equipment)),
        "equipment_rules" => crate::equipment_rules::equipment_rules_json_for(root, p, pc),
        "effect_values" => crate::equipment_rules::effect_values_json_for(root, p, pc),
        "equipment_seeds" => crate::equipment_seeds::equipment_seeds_json_for(root, p, pc),
        "equipment_grace_seeds" => {
            crate::equipment_seeds::equipment_grace_seeds_json_for(root, p, pc)
        }
        _ => Err(HostError::invalid_request()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        assert!(
            validate(&json!({"rarity":5,"level":200,"plus":120,"mode_mask":4,"grace_mask":4}))
                .is_ok()
        );
        assert!(validate(&json!({"rarity":2,"level":1,"plus":0})).is_ok());
        for p in [
            json!({}),
            json!({"rarity":5,"mode_mask":4,"grace_mask":2}),
            json!({"rarity":5,"plus":-1}),
            json!({"rarity":5,"plus":"1"}),
            json!({"rarity":5,"level":0}),
            json!({"rarity":6}),
            json!({"rarity":5,"level":201}),
            json!({"rarity":2,"plus":1}),
            json!({"rarity":4,"mode_mask":3}),
            json!({"rarity":3,"plus":121}),
        ] {
            assert!(validate(&p).is_err())
        }
        assert!(Equipment::load(Path::new("missing-pc30001.exe")).is_err());
    }
    #[test]
    fn installed_school_graces() -> Result<(), String> {
        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(exe)?));
        let state = PlayerState {
            type_class: 4,
            progress: [9999; 4],
        };
        for (school, count, samurai, ninja) in [
            (0x800, 19, true, false),
            (0x1000, 19, false, true),
            (0x1800, 20, true, true),
        ] {
            let item = if school == 0x800 {
                e.r.item(0x8d5b)?
            } else {
                e.r.temper_items()
                    .find(|i| long(*i, 176) & 0x1800 == school && word(*i, 340) == 0)
                    .ok_or("missing installed test data")?
            };
            assert_eq!(long(item, 176) & 0x1800, school);
            let pool = e
                .graces(item, 5, 1, false, state)
                .map_err(|_| "Grace pool failed")?;
            assert_eq!(pool.len(), count);
            for (id, allowed) in [(0xedde, samurai), (0x29af, ninja)] {
                assert_eq!(pool.contains(&id), allowed);
                // Isolate the Grace gate from unrelated missing ordinary affixes.
                let mut record = [0u8; 240];
                record[..2].copy_from_slice(&item[338..340]);
                record[6] = 200;
                record[48] = 5;
                for slot in record[52..220].as_chunks_mut::<24>().0 {
                    slot[4..8].fill(0xff);
                }
                let v =
                    e.r.normalize_slot(id, 100, 210, false, eq::secondary(item))?;
                record[52..54].copy_from_slice(&v.group.to_le_bytes());
                record[56..60].copy_from_slice(&u32::from(id).to_le_bytes());
                record[60..64].copy_from_slice(&(v.value as u32).to_le_bytes());
                record[64] = 100;
                record[65] = v.category;
                let audit = e.audit(&record, false);
                assert_eq!(
                    audit["findings"]
                        .as_array()
                        .ok_or("missing installed test data")?
                        .iter()
                        .any(|f| f["code"] == "not_in_pool" && f["slot"] == 0),
                    !allowed,
                    "{school:x} {id:x} {audit}"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn installed_tables() -> Result<(), String> {
        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Equipment::load(exe)?;
        let mut rng = nioh3_pc30001::scroll_engine::Stream::new(42);
        for g in 0..=5 {
            let grade = Grade::new(g)?;
            for _ in 0..4096 {
                let roll = e.r.roll(grade, &mut rng)?;
                assert!(e.rolls[g as usize][roll as usize] > 0.);
            }
        }
        assert_eq!(e.r.item.rows().len(), 3785);
        assert_eq!(e.r.effect.rows().len(), 3997);
        assert_eq!(e.r.hell_martial_skills().count(), 43);
        assert_eq!(e.skills.len(), 50);
        assert_eq!(e.r.soul_cores()?.len(), 96);
        assert_eq!(e.r.recipes().count(), 1063);
        assert_eq!(e.r.temper_items().count(), 1721);
        assert_eq!(e.r.soul_rarity_prices().count(), 6);
        assert_eq!(e.r.soul_levels().count(), 201);
        assert_eq!(e.r.campaign_thresholds().count(), 42);
        assert_eq!(e.r.soul_price(Grade::new(5)?, 200, 120, 5)?.level, 27025);
        assert_eq!(Grade::new(5)?.value_level(200), 210);
        for id in [0x09dd, 0xae01, 0xe121, 0x1d82, 0x4e98, 0x4eef] {
            assert_eq!(word(e.r.effect(id)?, 80) & 7, 4);
        }
        Ok(())
    }
    #[test]
    fn installed_modded_equipment_patch_preserves_exact_values_and_audits_them(
    ) -> Result<(), String> {
        use nioh3_save::character::{equipment_fields, patch_equipment, EquipmentPatch};

        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let equipment = Box::leak(Box::new(Equipment::load(exe)?));
        let mut raw = [0; 240];
        raw[..2].copy_from_slice(&0x8d5bu16.to_le_bytes());
        raw[6..8].copy_from_slice(&200u16.to_le_bytes());
        raw[8..10].copy_from_slice(&200u16.to_le_bytes());
        raw[48] = 5;
        for slot in raw[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }
        for (changes, finding) in [
            (json!({"plus":200}), "invalid_plus"),
            (json!({"plus":65535}), "invalid_plus"),
            (json!({"plus":50,"rarity":2}), "invalid_plus"),
            (
                json!({"level":250,"effects":[{"index":0,"effect_id":0x629d,"value":10}]}),
                "invalid_level",
            ),
            (json!({"level_before_forge":250}), "invalid_level"),
            (
                json!({"level":65535,"level_before_forge":65535}),
                "invalid_level",
            ),
            (json!({"familiarity":2147483647}), "invalid_familiarity"),
        ] {
            let mut patch: EquipmentPatch =
                serde_json::from_value(changes).map_err(|error| error.to_string())?;
            equipment
                .patch(&raw, &mut patch)
                .map_err(|error| error.to_string())?;
            let edited = patch_equipment(&raw, &patch).map_err(|error| error.to_string())?;
            let fields = equipment_fields(&edited).map_err(|error| error.to_string())?;
            assert_eq!(fields.plus, patch.plus.unwrap_or(0));
            assert_eq!(fields.level, patch.level.unwrap_or(200));
            assert_eq!(
                fields.level_before_forge,
                patch.level_before_forge.unwrap_or(200)
            );
            assert_eq!(fields.familiarity, patch.familiarity.unwrap_or(0));
            let audit = equipment.audit(&edited, false);
            assert_eq!(audit["verdict"], "unnatural", "{audit}");
            let findings = audit["findings"]
                .as_array()
                .ok_or("missing audit findings")?;
            assert!(
                findings.iter().any(|entry| entry["code"] == finding),
                "{audit}"
            );
            let mut metadata = EquipmentPatch {
                locked: Some(true),
                ..Default::default()
            };
            equipment
                .patch(&edited, &mut metadata)
                .map_err(|error| error.to_string())?;
            let preserved =
                patch_equipment(&edited, &metadata).map_err(|error| error.to_string())?;
            let preserved = equipment_fields(&preserved).map_err(|error| error.to_string())?;
            assert_eq!(preserved.level, fields.level);
            assert_eq!(preserved.level_before_forge, fields.level_before_forge);
        }
        for (changes, code) in [
            (json!({"rarity":6}), "EQUIPMENT_RARITY_UNSUPPORTED"),
            (
                json!({"familiarity":2147483648u32}),
                "EQUIPMENT_FAMILIARITY_UNSUPPORTED",
            ),
            (
                json!({"effects":[{"index":0,"effect_id":65536,"value":0}]}),
                "EQUIPMENT_EFFECT_ID_UNSUPPORTED",
            ),
            (
                json!({"effects":[{"index":7,"effect_id":0x629d,"value":0}]}),
                "EQUIPMENT_EFFECT_SLOT_INVALID",
            ),
            (
                json!({"hell":false,"hell_skill":1}),
                "EQUIPMENT_HELL_COMBINATION_UNSUPPORTED",
            ),
        ] {
            let mut patch = serde_json::from_value(changes).map_err(|error| error.to_string())?;
            let error = equipment
                .patch(&raw, &mut patch)
                .err()
                .ok_or("invalid patch was accepted")?;
            assert_eq!(error.code, Some(code));
        }
        Ok(())
    }

    #[test]
    fn installed_enhanced_skill_validation_and_transitions() -> Result<(), String> {
        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(exe)?));
        let find_item = |mode: u8, family: Option<u8>| -> Result<u16, String> {
            e.r.item
                .rows()
                .iter()
                .find(|r| {
                    r[386] == mode && (family.is_none() || eq::melee_family_index(r) == family)
                })
                .map(|r| word(r, 338))
                .ok_or_else(|| format!("item exists for mode={mode} family={family:?}"))
        };
        let katana =
            e.r.item
                .rows()
                .iter()
                .find(|r| eq::melee_family_index(r) == Some(0) && eq::hell_eligible(r, 0, true))
                .map(|r| word(r, 338))
                .ok_or("hell-eligible katana exists")?;
        let ninja_sword = find_item(1, Some(1))?;
        let hatchets = find_item(1, Some(9))?;
        let ranged = find_item(2, None)?;
        let armor = find_item(3, None)?;
        let core = find_item(9, None)?;

        // Legal choices include 0x0606 on ninja sword and 0x6EB6 on hatchets.
        assert!(e.check_enhanced_skill(katana, 5, false, 0x91B3, 0).is_ok());
        assert!(e
            .check_enhanced_skill(ninja_sword, 5, false, 0x0606, 0)
            .is_ok());
        assert!(e
            .check_enhanced_skill(hatchets, 5, false, 0x6EB6, 0)
            .is_ok());
        assert!(e.check_enhanced_skill(katana, 5, false, 0, 0).is_ok());
        assert!(e.check_enhanced_skill(armor, 5, false, 0, 0).is_ok());

        // Cross-family, wrong rarity, hell flag, and non-melee must all fail closed.
        assert!(e.check_enhanced_skill(katana, 5, false, 0x0606, 0).is_err());
        assert!(e.check_enhanced_skill(katana, 4, false, 0x91B3, 0).is_err());
        assert!(e.check_enhanced_skill(katana, 5, true, 0x91B3, 0).is_err());
        assert!(e
            .check_enhanced_skill(katana, 5, false, 0x91B3, 0x10_0000)
            .is_err());
        for other in [ranged, armor, core] {
            assert!(e.check_enhanced_skill(other, 5, false, 0x91B3, 0).is_err());
        }
        // Excluded child art (0xC95E 居合 贰) must fail closed.
        assert!(e.check_enhanced_skill(katana, 5, false, 0xC95E, 0).is_err());

        // Build a synthetic ordinary R5 katana record with enhanced_skill = 0x91B3.
        let mut record = [0u8; 240];
        record[..2].copy_from_slice(&katana.to_le_bytes());
        record[6..8].copy_from_slice(&200u16.to_le_bytes());
        record[0x12..0x14].copy_from_slice(&0x91B3u16.to_le_bytes());
        record[48] = 5;
        for slot in record[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }

        // Preserve-on-omit keeps enhanced_skill untouched.
        let mut preserve = nioh3_save::character::EquipmentPatch {
            level: Some(190),
            ..Default::default()
        };
        assert!(e.patch(&record, &mut preserve).is_ok());
        assert_eq!(preserve.enhanced_skill, None);

        // Downgrading rarity < 5 with omitted enhanced_skill auto-clears to Some(0).
        let mut downgrade = nioh3_save::character::EquipmentPatch {
            rarity: Some(4),
            ..Default::default()
        };
        assert!(e.patch(&record, &mut downgrade).is_ok());
        assert_eq!(downgrade.enhanced_skill, Some(0));

        // Downgrading rarity < 5 while explicitly keeping nonzero enhanced_skill rejects.
        let mut downgrade_bad = nioh3_save::character::EquipmentPatch {
            rarity: Some(4),
            enhanced_skill: Some(0x91B3),
            ..Default::default()
        };
        assert!(e.patch(&record, &mut downgrade_bad).is_err());

        // Converting to Hell with omitted enhanced_skill auto-clears to Some(0).
        let hell_skill = e.hell_skills(katana, 200)[0];
        let mut to_hell = nioh3_save::character::EquipmentPatch {
            hell: Some(true),
            hell_skill: Some(hell_skill),
            ..Default::default()
        };
        assert!(e.patch(&record, &mut to_hell).is_ok());
        assert_eq!(to_hell.enhanced_skill, Some(0));

        // Converting to Hell while explicitly requesting nonzero enhanced_skill rejects.
        let mut to_hell_bad = nioh3_save::character::EquipmentPatch {
            hell: Some(true),
            hell_skill: Some(hell_skill),
            enhanced_skill: Some(0x91B3),
            ..Default::default()
        };
        assert!(e.patch(&record, &mut to_hell_bad).is_err());

        // Audit reports invalid_enhanced_skill when +0x12 is illegal.
        let mut bad_record = record;
        bad_record[48] = 4;
        let audit = e.audit(&bad_record, false);
        assert!(audit["findings"]
            .as_array()
            .ok_or("missing findings array")?
            .iter()
            .any(|f| f["code"] == "invalid_enhanced_skill"));
        let good_audit = e.audit(&record, false);
        assert!(!good_audit["findings"]
            .as_array()
            .ok_or("missing findings array")?
            .iter()
            .any(|f| f["code"] == "invalid_enhanced_skill"));
        Ok(())
    }

    #[test]
    fn installed_role_sync_marker_repair_and_clear_semantics() -> Result<(), String> {
        use nioh3_save::character::{equipment_fields, patch_equipment, EquipmentPatch, SlotRole};

        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(exe)?));
        let armor_id = 0x8d5bu16;
        let armor_tpl = e.r.item(armor_id)?;
        let manual_id =
            e.r.item
                .rows()
                .iter()
                .filter(|row| row[386] == 3 && word(*row, 340) == 0)
                .map(|row| word(row, 338))
                .find(|id| *id != 0 && e.rules().item(*id).is_some())
                .ok_or("missing armor without set")?;
        let item = e.rules().item(manual_id).ok_or("missing armor")?;
        let roles = e
            .rules()
            .slot_roles(item, 5, false)
            .ok_or("missing slots")?;
        use nioh3_domain::equipment::SlotRole as TemplateRole;
        let random = roles
            .iter()
            .position(|r| *r == TemplateRole::Random)
            .ok_or("missing random")?;
        let grace = roles
            .iter()
            .position(|r| *r == TemplateRole::Grace)
            .ok_or("missing grace")?;
        for star in [Some(true), Some(false), None] {
            let ordinary = e
                .starred_effect_ids()
                .iter()
                .copied()
                .find(|&id| {
                    matches!(
                        e.classify_effect_role(armor_tpl, id),
                        Ok((SlotRole::Ordinary, _))
                    )
                })
                .ok_or("missing starred effect")?;
            let params = json!({"item_id":manual_id,"level":200,"rarity":5,"effects":[
                {"index":random,"effect_id":0xEDDE,"value":0,"star":true},
                {"index":grace,"effect_id":ordinary,"value":0,"star":star}
            ]});
            let new = crate::equipment_rules::new_equipment_for(
                std::path::Path::new("."),
                &params,
                Some(e),
            )
            .map_err(|err| err.to_string())?;
            let record = nioh3_save::character::build_equipment_record(&[0; 240], &new, 1, 2)
                .map_err(|err| err.to_string())?;
            assert_eq!(record[52 + random * 24 + 14] & 7, 6);
            assert_eq!(
                record[52 + grace * 24 + 14] & 7,
                if star == Some(false) { 0 } else { 4 }
            );
        }
        let mut raw = [0u8; 240];
        raw[..2].copy_from_slice(&armor_id.to_le_bytes());
        raw[6..8].copy_from_slice(&200u16.to_le_bytes());
        raw[8..10].copy_from_slice(&200u16.to_le_bytes());
        raw[48] = 5;
        for slot in raw[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xFF);
        }
        // Pre-populate slot 0 as an unmarked Grace (0xEDDE) with 0x08 lock bug bit + 0x40 skill bit.
        let grace_norm =
            e.r.normalize_slot(0xEDDE, 100, 210, false, eq::secondary(armor_tpl))?;
        let slot0 = 52;
        raw[slot0 + 4..slot0 + 8].copy_from_slice(&0xEDDEu32.to_le_bytes());
        raw[slot0 + 14] = 0x48; // high bits 0x48, low 3 bits = 0x00 (unmarked Grace!)
        let entry0 = <&mut [u8; 24]>::try_from(&mut raw[slot0..slot0 + 24])
            .map_err(|err| err.to_string())?;
        grace_norm.apply(entry0);
        // Pre-populate slot 1 as an ordinary effect with a stale Grace bit.
        let ord_id = 0x629du16;
        let ord_norm =
            e.r.normalize_slot(ord_id, 100, 210, false, eq::secondary(armor_tpl))?;
        let slot1 = 52 + 24;
        raw[slot1 + 4..slot1 + 8].copy_from_slice(&u32::from(ord_id).to_le_bytes());
        raw[slot1 + 14] = 0x02; // stale Grace marker
        let entry1 = <&mut [u8; 24]>::try_from(&mut raw[slot1..slot1 + 24])
            .map_err(|err| err.to_string())?;
        ord_norm.apply(entry1);
        let slot1_before = raw[slot1..slot1 + 24].to_vec();

        // Marker-only repair on slot 0 sets role = Grace (0x02) while preserving 0x48 high bits
        // and keeping slot 1 byte-identical.
        let mut repair: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{
                "index": 0,
                "effect_id": 0xEDDE,
                "value": grace_norm.value as u32,
            }]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&raw, &mut repair).map_err(|err| err.to_string())?;
        assert_eq!(repair.effects[0].role, Some(SlotRole::Grace));
        assert_eq!(repair.effects[0].group, None);
        let repaired = patch_equipment(&raw, &repair).map_err(|err| err.to_string())?;
        assert_eq!(repaired[slot0 + 14], 0x4A);
        assert_eq!(&repaired[slot1..slot1 + 24], slot1_before.as_slice());

        // Same-ID explicit star force both directions preserves role bits.
        let mut force_on: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{
                "index": 0,
                "effect_id": 0xEDDE,
                "value": grace_norm.value as u32,
                "star": true,
            }]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&repaired, &mut force_on)
            .map_err(|err| err.to_string())?;
        let starred = patch_equipment(&repaired, &force_on).map_err(|err| err.to_string())?;
        assert_eq!(starred[slot0 + 14], 0x4E);

        let mut force_off: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{
                "index": 0,
                "effect_id": 0xEDDE,
                "value": grace_norm.value as u32,
                "star": false,
            }]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&starred, &mut force_off)
            .map_err(|err| err.to_string())?;
        let unstarred = patch_equipment(&starred, &force_off).map_err(|err| err.to_string())?;
        assert_eq!(unstarred[slot0 + 14], 0x4A);

        // Clearing slot 0 forces low 3 bits = 0 while preserving 0x08 lock bit.
        let mut clear: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{
                "index": 0,
                "effect_id": u32::MAX,
                "value": 0,
            }]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&unstarred, &mut clear)
            .map_err(|err| err.to_string())?;
        assert_eq!(clear.effects[0].role, Some(SlotRole::Empty));
        let cleared = patch_equipment(&unstarred, &clear).map_err(|err| err.to_string())?;
        assert_eq!(
            equipment_fields(&cleared)
                .map_err(|err| err.to_string())?
                .effects[0]
                .0,
            u32::MAX
        );
        assert_eq!(cleared[slot0 + 14] & 0x07, 0);
        assert_eq!(cleared[slot0 + 14] & 0x08, 0x08);

        // Foreign set ID classifies as SlotRole::Set and reports template_set_mismatch = true.
        let some_set = *e.set_effects.iter().next().ok_or("missing set effect")?;
        let (role, mismatch) = e
            .classify_effect_role(armor_tpl, some_set)
            .map_err(|err| err.to_string())?;
        assert_eq!(role, SlotRole::Set);
        assert_eq!(mismatch, word(armor_tpl, 0x154) != some_set);

        // Verify compact starred_effect_ids and known_effect_ranges exist.
        assert!(!e.starred_effect_ids().is_empty());
        assert!(!e.known_effect_ranges().is_empty());
        Ok(())
    }

    #[test]
    fn fixed_marker_transitions_follow_target_roles_and_reject_bad_slots() -> Result<(), String> {
        use nioh3_save::character::{patch_equipment, EquipmentPatch};
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(&exe)?));
        let mut raw = [0u8; 240];
        raw[..2].copy_from_slice(&0x98d8u16.to_le_bytes());
        raw[6] = 188;
        raw[8] = 188;
        raw[48] = 5;
        for slot in raw[52..220].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }
        let edit = |record: &[u8], data: Value| -> Result<Vec<u8>, String> {
            let mut patch: EquipmentPatch =
                serde_json::from_value(data).map_err(|err| err.to_string())?;
            e.patch(record, &mut patch).map_err(|err| err.to_string())?;
            patch_equipment(record, &patch).map_err(|err| err.to_string())
        };
        // Foreign Set (Modded), smith Grace, ordinary innate, Hell, random and removal.
        let targets = [
            (0xf6b6u32, 64, 1),
            (0x4fa3, 0, 2),
            (0xfb3a, 64, 0),
            (0xe9b1, 0, 0),
            (0x6503, 0, 0),
            (u32::MAX, 0, 0),
        ];
        for (source, _, role) in targets {
            raw[0x98..0x9c].copy_from_slice(&source.to_le_bytes());
            for (target, fixed, role_bits) in targets {
                for high in [0u8, 64, 128, 192] {
                    raw[0xa1] = high | 3;
                    raw[0xa2] = 0xa8 | role;
                    let hell = target == 0xe9b1;
                    let result = edit(
                        &raw,
                        json!({"hell":hell,"hell_skill":if hell {0x99af}else{0},
                        "effects":[{"index":4,"effect_id":target,"value":0,"star":true}]}),
                    )?;
                    let expected = if source == target { high & 64 } else { fixed };
                    assert_eq!(
                        result[0xa1] & 0xc0,
                        (high & 128) | expected,
                        "{source:x}->{target:x}"
                    );
                    assert_eq!(
                        result[0xa2] & 0xaf,
                        0xa8 | role_bits | if target == u32::MAX { 0 } else { 4 }
                    );
                    assert_eq!(&raw[0x34..0x94], &result[0x34..0x94]);
                    assert_eq!(&raw[0xa3..], &result[0xa3..]);
                }
            }
        }
        raw[0x38..0x3c].copy_from_slice(&0xfb3au32.to_le_bytes());
        raw[0x41] = 0x40;
        let duplicate = edit(
            &raw,
            json!({"effects":[{"index":4,"effect_id":0xfb3a,"value":0}]}),
        )?;
        assert_eq!(duplicate[0xa1] & 64, 0);
        assert_eq!(duplicate[0x41] & 64, 64);
        let reordered = edit(
            &raw,
            json!({"effects":[{"index":4,"effect_id":0xfb3a,"value":0},{"index":0,"effect_id":0x6503,"value":0}]}),
        )?;
        assert_eq!(reordered[0xa1] & 64, 64);
        assert_eq!(reordered[0x41] & 64, 0);
        let converted = edit(
            &raw,
            json!({"hell":true,"hell_skill":0x99af,"effects":[{"index":0,"effect_id":0xe9b1,"value":80}]}),
        )?;
        assert_eq!(converted[0x41] & 64, 0);
        let restored = edit(
            &converted,
            json!({"hell":false,"effects":[{"index":0,"effect_id":0xfb3a,"value":0}]}),
        )?;
        assert_eq!(restored[0x41] & 64, 64);
        assert_eq!(&edit(&raw, json!({"rarity":4}))?[0x34..], &raw[0x34..]);
        for bad in [
            json!([{"index":7,"effect_id":1,"value":0}]),
            json!([{"index":0,"effect_id":0,"value":0}]),
            json!([{"index":0,"effect_id":0x6503,"value":0},{"index":0,"effect_id":0x6503,"value":0}]),
        ] {
            assert!(edit(&raw, json!({"effects":bad})).is_err());
        }
        Ok(())
    }

    #[test]
    fn yokai_weapon_f6b6_innate_collision_and_set_controls() -> Result<(), String> {
        use nioh3_save::character::{patch_equipment, EquipmentPatch, SlotRole};

        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(&exe)?));

        const AFFECTED_YOKAI: [u16; 16] = [
            49364, 3352, 10177, 30572, 23419, 29387, 24633, 40147, 27191, 23513, 15410, 65136,
            26256, 11794, 41176, 22823,
        ];
        const SET_CONTROLS: [u16; 3] = [64913, 8271, 44243];
        const EFFECT_F6B6: u16 = 0xF6B6;

        let build_record = |item_id: u16, role_byte: u8| -> Result<[u8; 240], String> {
            let tpl = e.r.item(item_id)?;
            let mut raw = [0u8; 240];
            raw[..2].copy_from_slice(&item_id.to_le_bytes());
            raw[6..8].copy_from_slice(&190u16.to_le_bytes());
            raw[8..10].copy_from_slice(&190u16.to_le_bytes());
            raw[48] = 5;
            for slot in raw[52..220].as_chunks_mut::<24>().0 {
                slot[4..8].fill(0xFF);
            }
            let norm =
                e.r.normalize_slot(EFFECT_F6B6, 100, 200, false, eq::secondary(tpl))?;
            let entry0 = <&mut [u8; 24]>::try_from(&mut raw[52..76]).map_err(|e| e.to_string())?;
            entry0[4..8].copy_from_slice(&u32::from(EFFECT_F6B6).to_le_bytes());
            entry0[14] = role_byte;
            norm.apply(entry0);
            Ok(raw)
        };

        for item_id in AFFECTED_YOKAI {
            let tpl = e.r.item(item_id)?;
            assert_eq!(word(tpl, 0x154), 0, "yokai {item_id} must have local set 0");
            assert_eq!(
                e.classify_effect_role(tpl, EFFECT_F6B6)
                    .map_err(|err| err.to_string())?,
                (SlotRole::Ordinary, false),
                "yokai {item_id}"
            );
            let ok_audit = e.audit(&build_record(item_id, 0x00)?, false);
            assert!(
                !ok_audit["findings"]
                    .as_array()
                    .ok_or("findings")?
                    .iter()
                    .any(|f| f["code"] == "role_marker_mismatch"),
                "yokai {item_id} role 0 must not trigger role_marker_mismatch: {ok_audit}"
            );
            for bad_role in [0x01u8, 0x02u8] {
                let bad_audit = e.audit(&build_record(item_id, bad_role)?, false);
                assert!(
                    bad_audit["findings"]
                        .as_array()
                        .ok_or("findings")?
                        .iter()
                        .any(|f| f["code"] == "role_marker_mismatch"
                            && f["expected"] == 0
                            && f["actual"] == bad_role),
                    "yokai {item_id} role {bad_role} must fail role_marker_mismatch: {bad_audit}"
                );
            }
        }

        for item_id in SET_CONTROLS {
            let tpl = e.r.item(item_id)?;
            assert_eq!(word(tpl, 0x154), EFFECT_F6B6);
            assert_eq!(
                e.classify_effect_role(tpl, EFFECT_F6B6)
                    .map_err(|err| err.to_string())?,
                (SlotRole::Set, false),
                "set control {item_id}"
            );
            let ok_audit = e.audit(&build_record(item_id, 0x01)?, false);
            assert!(
                !ok_audit["findings"]
                    .as_array()
                    .ok_or("findings")?
                    .iter()
                    .any(|f| f["code"] == "role_marker_mismatch"),
                "set control {item_id} role 1 must pass: {ok_audit}"
            );
            let bad_audit = e.audit(&build_record(item_id, 0x00)?, false);
            assert!(
                bad_audit["findings"]
                    .as_array()
                    .ok_or("findings")?
                    .iter()
                    .any(|f| f["code"] == "role_marker_mismatch" && f["expected"] == 1),
                "set control {item_id} role 0 must fail: {bad_audit}"
            );
        }

        // Verify patch (marker-only, same-ID star edit, replacement) shares the classifier
        // and leaves neighbor bytes unchanged.
        let mut raw = build_record(30572, 0x01)?;
        let neighbor_before = raw[76..100].to_vec();
        let val = long(&raw, 52 + 8);
        let mut marker_fix: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{"index": 0, "effect_id": EFFECT_F6B6, "value": val}]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&raw, &mut marker_fix)
            .map_err(|err| err.to_string())?;
        assert_eq!(marker_fix.effects[0].role, Some(SlotRole::Ordinary));
        let fixed = patch_equipment(&raw, &marker_fix).map_err(|err| err.to_string())?;
        assert_eq!(fixed[52 + 14] & 0x03, 0);
        assert_eq!(&fixed[76..100], neighbor_before.as_slice());

        let mut star_on: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{"index": 0, "effect_id": EFFECT_F6B6, "value": val, "star": true}]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&fixed, &mut star_on)
            .map_err(|err| err.to_string())?;
        let starred = patch_equipment(&fixed, &star_on).map_err(|err| err.to_string())?;
        assert_eq!(starred[52 + 14] & 0x07, 4);
        assert_eq!(&starred[76..100], neighbor_before.as_slice());

        // Replacement preserves slot role as Ordinary when switching back to F6B6.
        raw[52 + 4..52 + 8].copy_from_slice(&0x629Du32.to_le_bytes());
        let mut replaced: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{"index": 0, "effect_id": EFFECT_F6B6, "value": val}]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&raw, &mut replaced)
            .map_err(|err| err.to_string())?;
        assert_eq!(replaced.effects[0].role, Some(SlotRole::Ordinary));
        let out = patch_equipment(&raw, &replaced).map_err(|err| err.to_string())?;
        assert_eq!(out[52 + 14] & 0x03, 0);
        assert_eq!(out[52 + 13] & 0x40, 0x40);
        assert_eq!(&out[76..100], neighbor_before.as_slice());
        Ok(())
    }

    #[test]
    fn hell_saw_inari_grace_audit_and_blacksmith_graces_rules() -> Result<(), String> {
        use sha2::{Digest, Sha256};

        const HELL_SAW_HEX: &str = "ce3ace3a0100be00be002e0000000040000015783c86010085000200832e020001004b2800000000b6e6ad000000000005000000a58100006672000004000000644a00000000000000000000552d000013bb00000a0000005e9708000000000000000000e99a000027cb00005e0000005f920400000000000000000071580000a07600002d0000005c030000000000000000000067f200004b84000032000000631f00000000000000000000cf0d0000a34f000000000000630c0200000000000000000000000000ffffffff00000000000000000000000000000000000000000000000000000000";
        let bytes: Vec<u8> = HELL_SAW_HEX
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap_or("zz"), 16))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        assert_eq!(bytes.len(), 232);
        let digest = format!("{:x}", Sha256::digest(&bytes));
        assert_eq!(
            digest,
            "4f90841d5e8a7edb043574abffd190e2b19e1c22f0502b057f0e984693262b37"
        );

        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(&exe)?));
        let item = e.r.item(0x3ACE)?;

        let ids = crate::equipment_rules::definition_ids(e.rules());
        for id in [0x29af, 0xedde, 0x4e98, 0x4eef] {
            assert!(ids["grace"]
                .as_array()
                .ok_or("expected array")?
                .contains(&json!(id)));
        }
        assert!(ids["supported"]
            .as_array()
            .ok_or("expected array")?
            .contains(&json!(22237)));
        assert!(ids["fixed_zero"]
            .as_array()
            .ok_or("expected array")?
            .contains(&json!(22237)));
        assert!(ids["set"]
            .as_array()
            .ok_or("expected array")?
            .contains(&json!(63158)));
        assert!(!ids["fixed_zero"]
            .as_array()
            .ok_or("expected array")?
            .contains(&json!(63158)));
        for control in [64913, 8271, 44243] {
            let values = e.values(63158, Some(control), 5, 190, false)?;
            assert_eq!(values.len(), 1);
            assert_eq!(values[0].value, 60);
        }
        // Natural R5 graces MUST still exclude 0x4FA3 across masks 1, 2, 4.
        for m in [1u8, 2, 4] {
            let mut natural = std::collections::BTreeSet::new();
            for type_class in 1..=5 {
                natural.extend(
                    e.graces(
                        item,
                        5,
                        m,
                        false,
                        PlayerState {
                            type_class,
                            progress: [65535; 4],
                        },
                    )
                    .map_err(|err| err.to_string())?,
                );
            }
            assert!(
                !natural.contains(&0x4FA3),
                "natural R5 graces for mask {m} must exclude Inari 0x4FA3"
            );
        }

        // blacksmith_graces includes all 32 eligible catalog Graces on R5 non-set weapons,
        // including 0x4FA3, and is empty on R3, accessories, soul cores, and Set items.
        let smith = e.blacksmith_graces(item, 5, false);
        assert!(smith.contains(&0x4FA3));
        assert_eq!(smith.len(), 32);
        assert!(e.blacksmith_graces(item, 3, false).is_empty());

        let accessory =
            e.r.item
                .rows()
                .iter()
                .find(|r| eq::secondary(r))
                .ok_or("missing accessory")?;
        assert!(e.blacksmith_graces(accessory, 5, false).is_empty());

        let set_item =
            e.r.item
                .rows()
                .iter()
                .find(|r| r[386] == 1 && word(*r, 0x154) != 0)
                .ok_or("missing set weapon")?;
        assert!(e.blacksmith_graces(set_item, 5, false).is_empty());

        // Post-fix audit: ZERO hard findings, verdict natural, explicit info annotation.
        let audit = e.audit(&bytes, false);
        assert_eq!(audit["findings"], json!([]), "{audit}");
        assert_eq!(audit["verdict"], "natural", "{audit}");
        assert_eq!(
            audit["info"],
            json!([{"code": "blacksmith_temperable_grace", "slot": 5}]),
            "{audit}"
        );

        std::env::set_var("NIOH3_PC30001_EXECUTABLE", &exe);
        for roll in [0, 98, 99, 100] {
            let mut source = bytes.clone();
            source.extend_from_slice(&[0; 8]); // Owned records include the serial after the display bytes.
            source[0xac..0xae].copy_from_slice(&0xcfa6u16.to_le_bytes());
            source[0xb0..0xb4].copy_from_slice(&0xeb61u32.to_le_bytes());
            source[0xb8] = roll;
            source[0xb9] |= 0x40;
            let patch = || {
                serde_json::from_value::<nioh3_save::character::EquipmentPatch>(json!({
                    "effects":[{"index":5,"effect_id":0x4fa3,"value":0,"roll":99,"star":false}]
                }))
                .map_err(|err| err.to_string())
            };
            let mut save = patch()?;
            e.patch(&source, &mut save).map_err(|err| err.to_string())?;
            for result in [
                nioh3_save::character::patch_equipment(&source, &save)
                    .map_err(|err| err.to_string())?,
                crate::runtime_app::pc3_live_equipment_patch(&source, patch()?)
                    .map_err(|err| err.to_string())?,
            ] {
                assert_eq!(result[0xb8], 99);
                assert_eq!(&result[..232], bytes);
                assert_eq!(&result[232..], &source[232..]);
                let checked = e.audit(&result, false);
                assert_eq!(checked["findings"], json!([]));
                assert_eq!(checked["info"], audit["info"]);
            }
        }
        let mut locked = bytes.clone();
        locked[0xb9] |= 0x40;
        assert!(!e.audit(&locked, false)["unlocked_slots"]
            .as_array()
            .ok_or("expected array")?
            .contains(&json!(5)));

        // With replayed=true, keeps unverified_acquisition and affixes_replayed=true.
        let replayed = e.audit(&bytes, true);
        assert_eq!(replayed["findings"], json!([]), "{replayed}");
        assert_eq!(replayed["verdict"], "unverified", "{replayed}");
        assert_eq!(replayed["affixes_replayed"], true, "{replayed}");

        // Slot 1 byte 0x0E bit 0x08 toggle does not affect Grace eligibility.
        let mut toggled = bytes.clone();
        toggled[0x34 + 24 + 14] ^= 0x08;
        let toggled_audit = e.audit(&toggled, false);
        assert_eq!(toggled_audit["findings"], json!([]), "{toggled_audit}");
        assert_eq!(toggled_audit["verdict"], "natural", "{toggled_audit}");
        assert_eq!(toggled_audit["info"], audit["info"]);

        // Negative controls on the exact sample.
        let mut forged_group = bytes.clone();
        forged_group[0xAC..0xAE].copy_from_slice(&0xCFA6u16.to_le_bytes());
        assert!(
            !e.audit(&forged_group, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .is_empty(),
            "forged group must fail audit"
        );

        let mut wrong_role = bytes.clone();
        wrong_role[0xAC + 14] = 0x00;
        assert!(
            e.audit(&wrong_role, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .iter()
                .any(|f| f["code"] == "role_marker_mismatch"),
            "wrong role must fail audit"
        );

        let mut two_graces = bytes.clone();
        let off6 = 0x34 + 6 * 24;
        two_graces[off6..off6 + 2].copy_from_slice(&0xCFA6u16.to_le_bytes());
        two_graces[off6 + 4..off6 + 8].copy_from_slice(&0xEB61u32.to_le_bytes());
        two_graces[off6 + 12] = 99;
        two_graces[off6 + 13] = 0x0C;
        two_graces[off6 + 14] = 0x02;
        assert!(
            e.audit(&two_graces, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .iter()
                .any(|f| f["code"] == "multiple_graces"),
            "two graces must fail audit"
        );

        let mut bad_roll = bytes.clone();
        bad_roll[0xAC + 12] = 98;
        assert!(
            e.audit(&bad_roll, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .iter()
                .any(|f| f["code"] == "not_in_pool"),
            "roll 98 must lose blacksmith Grace exemption"
        );

        let mut bad_star = bytes.clone();
        bad_star[0xAC + 14] |= 0x04;
        assert!(
            !e.audit(&bad_star, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .is_empty(),
            "star-flagged Grace must fail audit"
        );

        let mut bad_value = bytes.clone();
        bad_value[0xAC + 8..0xAC + 12].copy_from_slice(&7u32.to_le_bytes());
        assert!(
            e.audit(&bad_value, false)["findings"]
                .as_array()
                .ok_or("findings")?
                .iter()
                .any(|f| f["code"] == "value_not_natural"),
            "invalid value must NOT be suppressed by blacksmith Grace exemption"
        );
        Ok(())
    }

    #[test]
    fn soul_core_legal_edit_bumps_reroll_count_and_renormalizes_whole_record() -> Result<(), String>
    {
        use nioh3_save::character::{patch_equipment, EquipmentPatch};

        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(Equipment::load(&exe)?));
        std::env::set_var("NIOH3_PC30001_EXECUTABLE", &exe);

        // Demon of Pride Soul Core (0xD7A6) has innate 0x89CB whose value differs
        // between CoreBirth (level 189 -> 20) and WholeRecordRenormalization (199 -> 21).
        const CORE_ID: u16 = 0xD7A6;
        const LEVEL: u16 = 189;
        let tpl = e.r.item(CORE_ID)?;
        assert_eq!(tpl[386], 9);
        let innates = eq::innate(tpl);
        assert_eq!(innates[0], 0x89CB);
        assert_ne!(innates[1], 0);
        let birth_val = e.r.normalize_slot(0x89CB, 100, LEVEL, false, false)?.value;
        let renorm_val =
            e.r.normalize_slot(0x89CB, 100, LEVEL + 10, false, false)?
                .value;
        assert_ne!(
            birth_val, renorm_val,
            "expected CoreBirth ({birth_val}) != WholeRecordRenormalization ({renorm_val})"
        );

        let item = e.rules().item(CORE_ID).ok_or("core rules item")?;
        let mut used_groups = vec![
            word(e.r.effect(innates[0])?, 2),
            word(e.r.effect(innates[1])?, 2),
        ];
        let mut used_cats: Vec<u16> = used_groups
            .iter()
            .map(|&g| e.r.group(g).map(|r| word(r, 36) & 63))
            .collect::<Result<_, _>>()?;
        let mut pick_effect = |want_star: bool| -> Result<u16, String> {
            for cand in e.rules().random_pool(item, 5) {
                let row = e.r.effect(cand.effect_id)?;
                let is_star = row[0x20] & 8 != 0;
                if is_star != want_star || long(row, 0x1C) & 0x200 != 0 {
                    continue;
                }
                let g = word(row, 2);
                let c = word(e.r.group(g)?, 36) & 63;
                if used_groups.contains(&g) || used_cats.contains(&c) {
                    continue;
                }
                used_groups.push(g);
                used_cats.push(c);
                return Ok(cand.effect_id);
            }
            Err(format!("missing soul core pool effect star={want_star}"))
        };

        let star1 = pick_effect(true)?;
        let star2 = pick_effect(true)?;
        let plain1 = pick_effect(false)?;
        let plain2 = pick_effect(false)?;
        let plain3 = pick_effect(false)?;

        // Build a fresh R5 CoreBirth Soul Core (word(record, 0x0C) == 0, 1 star in slot[2]).
        let mut fresh = [0u8; 240];
        fresh[..2].copy_from_slice(&CORE_ID.to_le_bytes());
        fresh[6..8].copy_from_slice(&LEVEL.to_le_bytes());
        fresh[8..10].copy_from_slice(&LEVEL.to_le_bytes());
        fresh[0x18..0x1C].copy_from_slice(&0x0000_0080u32.to_le_bytes());
        fresh[0x30] = 5;
        for entry in fresh[0x34..0xDC].as_chunks_mut::<24>().0 {
            entry[4..8].fill(0xFF);
        }
        for (idx, (eff_id, roll, fixed, star)) in [
            (innates[0], 100u8, true, false),
            (innates[1], 100u8, true, false),
            (star1, 95u8, false, true),
            (plain1, 96u8, false, false),
            (plain2, 97u8, false, false),
        ]
        .into_iter()
        .enumerate()
        {
            let slot = &mut fresh[0x34 + 24 * idx..][..24];
            let norm = e.r.normalize_slot(eff_id, roll, LEVEL, false, false)?;
            slot[..2].copy_from_slice(&norm.group.to_le_bytes());
            slot[4..8].copy_from_slice(&u32::from(eff_id).to_le_bytes());
            slot[8..12].copy_from_slice(&(norm.value as u32).to_le_bytes());
            slot[12] = roll;
            slot[13] = (norm.category & 0x3F) | if fixed { 0x40 } else { 0 };
            slot[14] = if star { 4 } else { 0 };
        }
        assert_eq!(word(&fresh, 0x0C), 0);
        assert_eq!(long(&fresh, 0x34 + 8), birth_val as u32);
        let fresh_audit = e.audit(&fresh, false);
        assert_eq!(fresh_audit["verdict"], "natural", "{fresh_audit}");

        // 1) Edit slot[3] to add a 2nd valid star affix -> both Save and Live paths bump +0x0C to 1,
        //    renormalize untouched innate slot[0] to val(199), and audit as natural (0 findings, 0 unverified).
        let star2_val =
            e.r.normalize_slot(star2, 94, LEVEL + 10, false, false)?
                .value as u32;
        let mk_star_patch = || -> Result<EquipmentPatch, String> {
            serde_json::from_value(json!({
                "effects": [{
                    "index": 3,
                    "effect_id": star2,
                    "value": star2_val,
                    "roll": 94,
                    "star": true
                }]
            }))
            .map_err(|err| err.to_string())
        };
        let mut save_patch = mk_star_patch()?;
        e.patch(&fresh, &mut save_patch)
            .map_err(|err| err.to_string())?;
        let save_edited = patch_equipment(&fresh, &save_patch).map_err(|err| err.to_string())?;
        let live_edited = crate::runtime_app::pc3_live_equipment_patch(&fresh, mk_star_patch()?)
            .map_err(|err| err.to_string())?;
        assert_eq!(save_edited, live_edited);
        assert_eq!(word(&save_edited, 0x0C), 1);
        assert_eq!(long(&save_edited, 0x34 + 8), renorm_val as u32);
        assert_eq!(save_edited[0x34 + 13] & 0x40, 0x40);
        let two_star_audit = e.audit(&save_edited, false);
        assert_eq!(two_star_audit["verdict"], "natural", "{two_star_audit}");
        assert_eq!(two_star_audit["findings"], json!([]));
        assert_eq!(two_star_audit["unverified"], json!([]));

        // 2) Edit slot[4] to a non-star effect -> whole record renormalizes, +0x0C becomes 1, audit natural.
        let plain3_val =
            e.r.normalize_slot(plain3, 95, LEVEL + 10, false, false)?
                .value as u32;
        let mut non_star_patch: EquipmentPatch = serde_json::from_value(json!({
            "effects": [{
                "index": 4,
                "effect_id": plain3,
                "value": plain3_val,
                "roll": 95,
                "star": false
            }]
        }))
        .map_err(|err| err.to_string())?;
        e.patch(&fresh, &mut non_star_patch)
            .map_err(|err| err.to_string())?;
        let non_star_edited =
            patch_equipment(&fresh, &non_star_patch).map_err(|err| err.to_string())?;
        assert_eq!(word(&non_star_edited, 0x0C), 1);
        assert_eq!(long(&non_star_edited, 0x34 + 8), renorm_val as u32);
        let non_star_audit = e.audit(&non_star_edited, false);
        assert_eq!(non_star_audit["verdict"], "natural", "{non_star_audit}");
        assert_eq!(non_star_audit["findings"], json!([]));
        assert_eq!(non_star_audit["unverified"], json!([]));

        // 3) Lock/favorite metadata-only edit does NOT bump +0x0C or alter CoreBirth values.
        let mut meta_patch = EquipmentPatch {
            locked: Some(true),
            favorite: Some(true),
            ..Default::default()
        };
        e.patch(&fresh, &mut meta_patch)
            .map_err(|err| err.to_string())?;
        assert_eq!(meta_patch.reroll_count, None);
        assert!(meta_patch.effects.is_empty());
        let meta_edited = patch_equipment(&fresh, &meta_patch).map_err(|err| err.to_string())?;
        assert_eq!(word(&meta_edited, 0x0C), 0);
        assert_eq!(long(&meta_edited, 0x34 + 8), birth_val as u32);
        assert_eq!(e.audit(&meta_edited, false)["verdict"], "natural");

        // 4) Modded untouched slot with roll > 100 is skipped safely without failing the patch.
        let mut modded = fresh;
        modded[0x34 + 4 * 24 + 12] = 200;
        let modded_val_before = long(&modded, 0x34 + 4 * 24 + 8);
        let mut modded_patch = mk_star_patch()?;
        e.patch(&modded, &mut modded_patch)
            .map_err(|err| err.to_string())?;
        let modded_edited =
            patch_equipment(&modded, &modded_patch).map_err(|err| err.to_string())?;
        assert_eq!(word(&modded_edited, 0x0C), 1);
        assert_eq!(long(&modded_edited, 0x34 + 8), renorm_val as u32);
        assert_eq!(modded_edited[0x34 + 4 * 24 + 12], 200);
        assert_eq!(long(&modded_edited, 0x34 + 4 * 24 + 8), modded_val_before);
        Ok(())
    }
}

#[cfg(test)]
#[path = "pc30001_save_audit.rs"]
mod save_audit;

#[cfg(test)]
#[path = "pc30001_lifecycle_tests.rs"]
mod lifecycle_tests;
