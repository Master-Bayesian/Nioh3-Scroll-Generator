//! Installed PC 3.00.01 equipment projection. The cache owns one verified image.
//! Only equipment consumes the projected tables. Scrolls use Resources directly.
use crate::HostError;
use nioh3_domain::{
    effect::{EffectResourceBytes, EffectTableBytes, EffectTableIndex},
    equipment::{EquipmentRules, Finding, LegalValue},
    equipment_generation::{EquipmentGenerator, PlayerState},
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
pub(crate) fn word(r: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([r[i], r[i + 1]])
}
pub(crate) fn long(r: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]])
}

pub struct Equipment {
    pub r: Resources,
    bytes: EffectResourceBytes,
    index: EffectTableIndex,
    rolls: [[f64; 101]; 6],
    pub skills: std::collections::BTreeSet<u16>,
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
    fn load(path: &Path) -> Result<Self, String> {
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
        Ok(Self {
            r,
            bytes,
            index,
            rolls,
            skills,
        })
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
    pub fn projected(
        &self,
        p: &Value,
        state: PlayerState,
    ) -> Result<EffectResourceBytes, HostError> {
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
        let mut data = self.bytes.clone();
        // The shared Hell preparation accepts at most grade four. Its generator
        // branches on >=4 and reads all grade-specific inputs from these three
        // tables. Project grade five into that lane only for this preparation.
        let fifth = hell && rarity == 5;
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
        Ok(data)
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
        let mut slots = [[0; 24]; 7];
        for (s, from) in slots
            .iter_mut()
            .zip(record[52..220].as_chunks::<24>().0.iter())
        {
            s.copy_from_slice(from);
            if long(s, 4) != u32::MAX {
                self.r
                    .normalize_slot(
                        word(s, 4),
                        s[12],
                        grade.value_level(level),
                        false,
                        eq::secondary(item),
                    )?
                    .apply(s);
            }
        }
        self.r.exchange(id, &mut slots)?;
        record[52..220].copy_from_slice(slots.as_flattened());
        Ok(())
    }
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
        let row = self.r.item(item).map_err(HostError::rejected)?;
        if !matches!(row[386], 1..=3 | 9) {
            return Err(HostError::rejected("Unsupported equipment class"));
        }
        let invalid = if hell {
            !eq::hell_eligible(row, flags, true) || !self.hell_skills(item, level).contains(&skill)
        } else {
            skill != 0
        };
        if invalid {
            return Err(HostError::rejected(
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
        let row = self.r.item(item).map_err(HostError::rejected)?;
        if row[386] != 1 {
            return Err(HostError::coded(
                "INVALID_ENHANCED_SKILL",
                "Enhanced martial arts are only valid on melee weapons",
            ));
        }
        if rarity < 5 {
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
        let row = self.r.item(id).map_err(HostError::rejected)?;
        let item = self
            .rules()
            .item(id)
            .ok_or_else(HostError::invalid_request)?;
        let level = patch.level.unwrap_or(fields.level);
        let grade =
            Grade::new(patch.rarity.unwrap_or(fields.rarity)).map_err(HostError::rejected)?;
        if level > 200
            || patch.level_before_forge.is_some_and(|l| l > 200)
            || patch
                .plus
                .is_some_and(|n| n > 120 || grade.get() < 3 && n != 0)
        {
            return Err(HostError::invalid_request());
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
                level,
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
        for e in &mut patch.effects {
            if e.index >= 7 {
                return Err(HostError::invalid_request());
            }
            if e.effect_id == u32::MAX {
                e.familiarity_applied = Some(false);
                e.skill_slot = Some(false);
                continue;
            }
            let key = u16::try_from(e.effect_id).map_err(|_| HostError::invalid_request())?;
            let roll = e.roll.unwrap_or(record[64 + 24 * e.index]);
            let v = self
                .r
                .normalize_slot(
                    key,
                    roll,
                    grade.value_level(level),
                    familiar,
                    eq::secondary(row),
                )
                .map_err(HostError::rejected)?;
            if key == 0 || v.category >= 64 {
                return Err(HostError::invalid_request());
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
        Ok(())
    }

    /// Apply PC3 value and post-acquisition rules before serializing the verdict.
    pub fn audit(&'static self, record: &[u8], replayed: bool) -> Value {
        use crate::equipment_rules::{finding_json, record_audit_json, AuditPolicy};
        use nioh3_domain::equipment::SPECIAL_RECORD_FLAGS;

        let rules = self.rules();
        let mut audit = rules.audit(record);
        let Ok(record) = <&[u8; 240]>::try_from(record) else {
            return record_audit_json(&audit);
        };
        let item_id = word(record, 0);
        let level = word(record, 6);
        let plus = word(record, 10);
        let grade = record[0x30];
        let flags = long(record, 0x18);
        let hell = flags & 0x10_0000 != 0;
        let hell_skill = word(record, 0x10);
        let enhanced_skill = word(record, 0x12);
        let policy = if replayed {
            AuditPolicy::SeedReplay
        } else {
            AuditPolicy::Constraints
        };

        if !(1..=eq::STORED_LEVEL_CAP).contains(&level) {
            audit.findings.push(Finding::InvalidLevel);
        }
        if plus > 120 || plus > 0 && grade < 3 {
            audit.findings.push(Finding::InvalidPlus);
        }
        if (hell || hell_skill != 0)
            && self
                .check_hell(item_id, level, hell, hell_skill, flags)
                .is_err()
        {
            audit.findings.push(Finding::InvalidHellSkill);
        }
        let mut info = Vec::new();
        if enhanced_skill != 0 {
            if self
                .check_enhanced_skill(item_id, grade, hell, enhanced_skill, flags)
                .is_err()
            {
                audit.findings.push(Finding::InvalidEnhancedSkill);
            } else if matches!(enhanced_skill, 0x0606 | 0x6EB6) {
                info.push(finding_json(&Finding::EnhancedSkillDeadRoll));
            }
        }
        let item = self.r.item(item_id);
        review_defiled_state(&mut audit, item.as_ref().ok().copied(), flags, record[0x0E]);
        if let (Ok(item), Ok(rarity)) = (item, Grade::new(grade)) {
            match eq::set_bonus_plus_check(item, grade, flags) {
                eq::SetBonusPlusCheck::Invalid => audit.findings.push(Finding::InvalidSetBonusPlus),
                eq::SetBonusPlusCheck::Missing => {
                    audit.unverified.push(Finding::SetBonusPlusMissing)
                }
                eq::SetBonusPlusCheck::Valid => {}
            }
            let cap = eq::familiarity_cap(item, grade);
            let familiarity = long(record, 0x14);
            let active = cap > 0 && (familiarity > 0 || flags & 1 != 0);
            if familiarity > cap {
                audit.findings.push(Finding::InvalidFamiliarity);
            }
            let domain_value = |finding: &Finding| {
                matches!(
                    finding,
                    Finding::ValueNotNatural { .. } | Finding::ValueAboveFormula { .. }
                )
            };
            audit.findings.retain(|finding| !domain_value(finding));
            audit.unverified.retain(|finding| !domain_value(finding));
            let entries = record[0x34..0xDC].as_chunks::<24>().0;
            review_crucible_effect_count(&mut audit, entries, grade, hell && item[386] == 1);
            let effective = eq::effective_level(item, level, flags);
            let mut tempered = [false; 7];
            for (slot, entry) in entries.iter().enumerate() {
                let Ok(id) = u16::try_from(long(entry, 4)) else {
                    continue;
                };
                let Ok(effect) = self.r.effect(id) else {
                    continue;
                };
                tempered[slot] = eq::may_be_blacksmith_result_pc3(&self.r, record, slot);
                if effect[28] & 2 != 0
                    && !self.grace_allows(item, effect, grade, hell)
                    && !audit.findings.contains(&Finding::NotInPool { slot })
                {
                    audit.findings.push(Finding::NotInPool { slot });
                }
                let matches = |value_level| {
                    self.r
                        .normalize_slot(
                            id,
                            entry[12],
                            value_level,
                            active && entry[14] & 16 != 0,
                            eq::secondary(item),
                        )
                        .is_ok_and(|value| eq::slot_matches(entry, value))
                };
                if entry[12] > 100
                    || !(matches(rarity.value_level(effective))
                        || tempered[slot]
                        || flags & SPECIAL_RECORD_FLAGS != 0 && matches(effective))
                {
                    audit.findings.push(Finding::ValueNotNatural {
                        slot,
                        value: long(entry, 8),
                    });
                }
            }
            for finding in std::mem::take(&mut audit.findings) {
                if matches!(finding, Finding::NotInPool { slot } if tempered[slot]) {
                    continue;
                }
                let carried = eq::secondary(item) && matches!(grade, 4 | 5)
                    && rules.item(item_id).is_some_and(|def| {
                        crate::equipment_rules::penance_carry(rules, def, record, &audit.roles, &finding)
                            || matches!(finding, Finding::NotInPool { slot }
                                if u16::try_from(long(&entries[slot], 4)).ok()
                                    .and_then(|id| self.r.effect(id).ok())
                                    .is_some_and(|effect| effect[28] & 2 != 0
                                        && (0..grade).any(|old| self.grace_allows(item, effect, old, hell))))
                    });
                if carried {
                    audit.unverified.push(finding);
                } else {
                    audit.findings.push(finding);
                }
            }
        }
        if policy == AuditPolicy::SeedReplay && audit.findings.is_empty() {
            audit.unverified.push(Finding::UnverifiedAcquisition);
        }
        let mut out = record_audit_json(&audit);
        out["affixes_replayed"] = json!(replayed && audit.findings.is_empty());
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

fn review_defiled_state(
    audit: &mut nioh3_domain::equipment::RecordAudit,
    item: Option<&[u8; 416]>,
    flags: u32,
    level: u8,
) {
    use nioh3_domain::equipment::DEFILED_RECORD_FLAG;

    if flags & DEFILED_RECORD_FLAG == 0 && level == 0 {
        return;
    }
    let eligible = item.is_some_and(|row| matches!(row[386], 1..=3) && !eq::secondary(row));
    if eligible && (1..=3).contains(&level) {
        audit.unverified.push(Finding::DefiledStateUnverified);
    } else {
        audit.findings.push(Finding::InvalidDefiledState);
    }
}

fn review_crucible_effect_count(
    audit: &mut nioh3_domain::equipment::RecordAudit,
    entries: &[[u8; 24]],
    rarity: u8,
    crucible_weapon: bool,
) {
    if rarity != 5
        || !crucible_weapon
        || entries
            .iter()
            .filter(|entry| long(*entry, 4) != u32::MAX)
            .count()
            != 5
    {
        return;
    }
    let count = Finding::EffectCount {
        expected: 6,
        actual: 5,
    };
    if !audit.findings.contains(&count) && !audit.unverified.contains(&count) {
        return;
    }
    audit.findings.retain(|finding| *finding != count);
    audit.unverified.retain(|finding| *finding != count);
    if entries
        .iter()
        .filter(|entry| long(*entry, 4) != u32::MAX)
        .any(|entry| nioh3_domain::equipment::is_fixed_entry(entry))
    {
        audit.findings.push(count);
    } else {
        audit.unverified.push(Finding::CrucibleR5FiveEffectWindow);
    }
}

pub fn query(root: &Path, op: &str, p: &Value) -> Result<Value, HostError> {
    let pc = Some(installed()?);
    match op {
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
    fn defiled_state_requires_eligible_equipment_and_valid_level() {
        use crate::equipment_rules::record_audit_json;
        use nioh3_domain::equipment::{RecordAudit, DEFILED_RECORD_FLAG};

        for (mode, category, eligible) in [
            (1, 0u32, true),
            (2, 0, true),
            (3, 0, true),
            (3, 0x2d32, false),
            (9, 0, false),
            (0x12, 0, false),
        ] {
            let mut item = [0; 416];
            item[386] = mode;
            item[96..100].copy_from_slice(&category.to_le_bytes());
            for (flags, level) in [
                (DEFILED_RECORD_FLAG, 0),
                (0, 1),
                (DEFILED_RECORD_FLAG, 2),
                (DEFILED_RECORD_FLAG, 3),
                (DEFILED_RECORD_FLAG, 4),
            ] {
                let mut audit = RecordAudit::default();
                review_defiled_state(&mut audit, Some(&item), flags, level);
                let result = record_audit_json(&audit);
                if eligible && (1..=3).contains(&level) {
                    assert_eq!(result["verdict"], "unverified", "mode={mode} category={category} level={level}");
                    assert_eq!(result["unverified"][0]["code"], "defiled_state_unverified");
                } else {
                    assert_eq!(result["verdict"], "unnatural", "mode={mode} category={category} level={level}");
                    assert_eq!(result["findings"][0]["code"], "invalid_defiled_state");
                }
            }
        }
    }

    #[test]
    fn crucible_promotion_window_and_legacy_count_stay_consistent() {
        let mut entries = [[0; 24]; 7];
        for (i, entry) in entries.iter_mut().enumerate() {
            entry[0] = 1;
            entry[4..8]
                .copy_from_slice(&(if i < 5 { i as u32 + 1 } else { u32::MAX }).to_le_bytes());
        }
        let count = Finding::EffectCount {
            expected: 6,
            actual: 5,
        };
        let mut audit = nioh3_domain::equipment::RecordAudit {
            findings: vec![count.clone()],
            ..Default::default()
        };
        review_crucible_effect_count(&mut audit, &entries, 5, true);
        let result = crate::equipment_rules::record_audit_json(&audit);
        assert_eq!(result["verdict"], "unverified");
        assert_eq!(result["natural"], false);
        assert_eq!(
            result["unverified"][0]["code"],
            "crucible_r5_five_effect_window"
        );

        entries[0][13] = 0x40;
        audit = nioh3_domain::equipment::RecordAudit {
            unverified: vec![count],
            ..Default::default()
        };
        review_crucible_effect_count(&mut audit, &entries, 5, true);
        let result = crate::equipment_rules::record_audit_json(&audit);
        assert_eq!(result["verdict"], "unnatural");
        assert_eq!(result["natural"], false);
        assert_eq!(result["findings"][0]["code"], "effect_count");
    }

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
                    r[386] == mode
                        && (family.is_none() || eq::melee_family_index(r) == family)
                })
                .map(|r| word(r, 338))
                .ok_or_else(|| format!("item exists for mode={mode} family={family:?}"))
        };
        let katana = e
            .r
            .item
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
        assert!(e.check_enhanced_skill(hatchets, 5, false, 0x6EB6, 0).is_ok());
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
}
