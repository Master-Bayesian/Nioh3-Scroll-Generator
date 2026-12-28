//! Installed-only PC 3.00.01. The worker owns the snapshot and binds every
//! preview and search to it. No legacy resource index participates.
use crate::{
    collector::MaterializedCandidate,
    engine::{self, ComposedPreview, EngineError},
    grace_map::GraceOutputMap,
    model::{Candidate, CandidateEffect, RecordStage},
    payload,
    query::SearchQuery,
    recommended_level::RecommendedLevelCurve,
};
use nioh3_domain::effect::GraceMap;
use nioh3_pc30001::{
    scroll_engine::{self as sc, ScrollContext, Stream},
    Catalog, Locale, Resources, Revision,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};
mod generation;
mod roster;
mod search;
pub(crate) use search::{bench::run as run_fused_bench, Factory};
type Result<T> = std::result::Result<T, String>;
type Output = (Candidate, Value, Value, ComposedPreview);

/// A fresh, reveal-enabled clear followed by the no-swap route. None of
/// these projections is an installation record or part of its identity.
#[derive(Default)]
struct Projections {
    first_clear: Option<Vec<CandidateEffect>>,
    finished: Option<Vec<CandidateEffect>>,
    revision: Option<generation::R5RevisionPrediction>,
}

impl Projections {
    fn for_search(
        self,
        q: &SearchQuery,
        payload: &mut Value,
    ) -> Result<Option<Vec<CandidateEffect>>> {
        if q.include_revision_prediction {
            if q.rarity != 5 {
                return Err(
                    "REVISION_PREDICTION_UNSUPPORTED: R5 Revision prediction requires rarity 5"
                        .into(),
                );
            }
            let projected = self
                .revision
                .ok_or("R5 Revision prediction unavailable for candidate")?;
            payload["search_stage"] = json!("revision");
            return Ok(Some(projected.effects));
        }
        if q.rarity == 4
            && !q.masterpiece_grace_ids.is_empty()
            && payload["masterpiece_grace_id"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .is_some_and(|id| q.masterpiece_grace_ids.contains(&id))
        {
            let effects = self
                .finished
                .ok_or("Finishing Touches prediction unavailable for candidate")?;
            payload["search_stage"] = json!("finishing_touches");
            return Ok(Some(effects));
        }
        payload["search_stage"] = json!("first_clear");
        Ok(self.first_clear)
    }
}
pub(crate) fn invalid(e: String) -> EngineError {
    EngineError::new("INVALID_REQUEST", e)
}
fn mismatch(e: String) -> EngineError {
    EngineError::new("RESOURCE_MISMATCH", e)
}
fn num<T: TryFrom<i64>>(v: &Value, key: &str, default: T) -> Result<T> {
    let Some(value) = v.get(key) else {
        return Ok(default);
    };
    crate::schema::integral(value)
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| format!("invalid {key}"))
}
fn word(r: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([r[i], r[i + 1]])
}
fn long(r: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]])
}
fn float(r: &[u8], i: usize) -> f32 {
    f32::from_bits(long(r, i))
}
fn index(v: u32, n: u32) -> u32 {
    ((v as f32 / 65536.0 * n as f32) as u32).min(n - 1)
}

#[derive(Clone, Copy)]
struct Profile {
    ctx: ScrollContext,
    revision: Revision,
    category: u8,
    seed: u32,
    mask: u8,
    level: u16,
}
impl Profile {
    fn parse(v: &Value) -> Result<Self> {
        let supplied = num(v, "playthrough", 3u8)?;
        let item = num(
            v,
            "record_type",
            *crate::grace_map::CATEGORY_TO_TYPE
                .get(supplied as usize)
                .ok_or("invalid playthrough")?,
        )?;
        let ng = sc::playthrough(item)?;
        let category = if item == sc::CALAMITY { 5 } else { ng };
        if v.get("playthrough").is_some() && supplied != category && supplied != ng {
            return Err("scroll type and playthrough disagree".into());
        }
        let ctx = ScrollContext::new(item, num(v, "rarity", 0)?)?;
        let revision = sc::assembly_revision(num(v, "revision", 2)?)?;
        let extra = match v.get("calamity_extra") {
            None => false,
            Some(value) => value.as_bool().ok_or("invalid Calamity mode")?,
        };
        let level = num(v, "level", 200u16)?;
        if !(1..=200).contains(&level) {
            return Err("invalid level".into());
        }
        if extra && item != sc::CALAMITY {
            return Err("extra mode requires Calamity".into());
        }
        let seed = sc::assembly_seed(item, num(v, "seed", 0)?, extra);
        if item != sc::CALAMITY && seed & 0x30000000 != 0 {
            return Err("Calamity bits on ordinary scroll".into());
        }
        Ok(Self {
            ctx,
            revision,
            category,
            seed,
            mask: sc::grace_mask(item, seed),
            level,
        })
    }
    /// Input for the read-only completion evaluator after reveal. Only the
    /// header fields it consumes and the seven physical slots are populated.
    /// Reserved bytes, ownership, counters, flags and pity start at zero. No
    /// serial, installation template or transfer is created from this view.
    fn forecast_record(self, effects: &[CandidateEffect], attempts: i32) -> Result<String> {
        if !(1..=7).contains(&effects.len()) {
            return Err("invalid first-clear occupancy".into());
        }
        let mut record = [0u8; crate::model::SCROLL_RECORD_SIZE];
        record[..2].copy_from_slice(&self.ctx.item.to_le_bytes());
        record[6..8].copy_from_slice(&self.level.to_le_bytes());
        record[8..10].copy_from_slice(&self.level.to_le_bytes());
        record[15] = self.revision_number();
        record[32..36].copy_from_slice(&self.seed.to_le_bytes());
        record[48] = self.ctx.grade.get();
        record[49] = self.ctx.grade.get();
        record[51] = u8::try_from(attempts).map_err(|_| "invalid initial attempts")?;
        for (i, dest) in record[52..220]
            .as_chunks_mut::<24>()
            .0
            .iter_mut()
            .enumerate()
        {
            match effects.get(i) {
                Some(effect) if effect.slot as usize == i + 1 && effect.prefix as u16 != 0 => {
                    dest.copy_from_slice(&effect.slot_bytes());
                }
                Some(_) => return Err("invalid first-clear position".into()),
                // This is an empty effect, not an unknown ID at a zero prefix.
                None => dest[4..8].fill(0xff),
            }
        }
        Ok(crate::context::hex_lower(&record))
    }

    fn revision_number(self) -> u8 {
        match self.revision {
            Revision::Original => 1,
            Revision::Expanded => 2,
        }
    }
}
fn query_params(q: &SearchQuery, seed: u32) -> Value {
    let mut v = json!({"playthrough":q.playthrough,"rarity":q.rarity,"level":q.level,"revision":q.revision,"calamity_extra":q.calamity_extra,"seed":seed});
    if let Some(id) = q.record_type {
        v["record_type"] = json!(id);
    }
    v
}
pub(crate) struct Installed {
    pub r: Resources,
    path: PathBuf,
    digest: String,
    maps: BTreeMap<(u16, u8, u8), GraceMap>,
    catalogs: Mutex<BTreeMap<String, Catalog>>,
    fused_resources: std::sync::OnceLock<bool>,
}
impl Installed {
    pub fn load(digest: &str) -> Result<Self> {
        let (path, r) = nioh3_data::installed_pc30001()?;
        let mut maps = BTreeMap::new();
        for (item, mask) in [
            (0x1e82, 1),
            (0x516d, 1),
            (0xe604, 1),
            (0xdd82, 1),
            (sc::CALAMITY, 2),
            (sc::CALAMITY, 4),
        ] {
            for g in [4, 5] {
                if let Some(map) = nioh3_data::pc30001_grace_map(&r, item, g, mask)? {
                    maps.insert((item, g, mask), map);
                }
            }
        }
        Ok(Self {
            r,
            path,
            digest: digest.into(),
            maps,
            catalogs: Default::default(),
            fused_resources: Default::default(),
        })
    }
    fn has_fused_resources(&self) -> bool {
        use sha2::{Digest, Sha256};
        *self.fused_resources.get_or_init(|| {
            std::fs::File::open(&self.path).is_ok_and(|mut executable| {
                let mut digest = Sha256::new();
                std::io::copy(&mut executable, &mut digest).is_ok()
                    && is_qualified_fused_pair(
                        &format!("{:x}", digest.finalize()),
                        self.r.parameter_digest(),
                    )
            })
        })
    }
    fn map(&self, p: Profile) -> Option<&GraceMap> {
        self.maps.get(&(p.ctx.item, p.ctx.grade.get(), p.mask))
    }
    fn masterpiece_map(&self, p: Profile) -> Option<&GraceMap> {
        let target = match p.ctx.grade.get() {
            3 => 4,
            4 if p.revision == Revision::Expanded && self.map(p).is_some() => 5,
            _ => return None,
        };
        self.maps.get(&(p.ctx.item, target, p.mask))
    }
    pub fn check_map(&self, m: &GraceOutputMap, v: &Value) -> Result<()> {
        let mask = num(v, "mode_mask", 1u8)?;
        let map = self
            .maps
            .get(&(m.record_type, m.rarity, mask))
            .ok_or("unknown Grace mode")?;
        if m.playthrough != map.capture_state
            || m.effect_slot != map.effect_slot
            || m.to_domain_map()?.ranges != map.ranges
        {
            return Err("Cache differs from verified installed Grace partition".into());
        }
        Ok(())
    }
    pub fn resolve(&self, q: &mut SearchQuery) -> Result<()> {
        self.resolve_query(q).map_err(|error| error.message)
    }

    pub(crate) fn resolve_query(
        &self,
        q: &mut SearchQuery,
    ) -> std::result::Result<(), crate::collector::CollectorError> {
        use crate::collector::CollectorError;
        let p = Profile::parse(&query_params(q, 0))
            .map_err(|error| CollectorError::new("INVALID_REQUEST", error))?;
        q.installed = true;
        q.playthrough = p.category;
        q.record_type = Some(p.ctx.item);
        for id in q.primary_effect_ids.iter().copied().chain(
            q.effect_occurrences
                .iter()
                .filter(|requirement| requirement.scope == crate::query::OccurrenceScope::Primary)
                .flat_map(|requirement| {
                    requirement
                        .alternatives
                        .iter()
                        .map(|effect| effect.effect_id)
                }),
        ) {
            if u16::try_from(id)
                .ok()
                .and_then(|id| self.r.effect(id).ok())
                .is_some_and(|row| long(row, 28) & 0x0400 != 0)
            {
                return Err(CollectorError::new(
                    crate::feasibility::QUERY_INFEASIBLE,
                    "Effect cannot appear in Slot 1",
                ));
            }
        }
        for id in q.grace_effect_ids.iter().chain(q.grace_effect_id.iter()) {
            if !self
                .map(p)
                .is_some_and(|m| m.ranges.iter().any(|a| a.effect_id == *id))
            {
                return Err(CollectorError::new(
                    "INVALID_REQUEST",
                    "Grace outside selected rarity or mode",
                ));
            }
        }
        for id in &q.masterpiece_grace_ids {
            if !self
                .masterpiece_map(p)
                .is_some_and(|m| m.ranges.iter().any(|a| a.effect_id == *id))
            {
                return Err(CollectorError::new(
                    "MASTERPIECE_GRACE_UNSUPPORTED",
                    "MASTERPIECE_GRACE_UNSUPPORTED: Finishing Touches Grace outside the next rarity pool",
                ));
            }
        }
        let rows = roster::terrains(&self.r, p.revision);
        for option in &q.terrain_selection_ids {
            let i = rows
                .iter()
                .position(|row| roster::option_id(row) == *option)
                .ok_or_else(|| {
                    CollectorError::new("INVALID_REQUEST", "unknown installed terrain")
                })?;
            q.auxiliary.terrain_row_indices.push(i as u32);
        }
        if q.enemy_variant == crate::query::EnemyVariant::Expedition {
            return Err(CollectorError::new(
                "INVALID_REQUEST",
                "Expedition substitution is not verified for this version",
            ));
        }
        Ok(())
    }
    pub fn materialize(
        &self,
        q: &SearchQuery,
        seed: u32,
        trial: u64,
    ) -> Result<MaterializedCandidate> {
        let ((candidate, mut payload, _, composition), projections) =
            self.compose_inner(&query_params(q, seed), Some(trial))?;
        let projected_effects = projections.for_search(q, &mut payload)?;
        let evaluated = projected_effects.as_deref().unwrap_or(&candidate.effects);
        let ordinary: Vec<_> = evaluated
            .iter()
            .filter(|e| e.metadata & 0x20000 == 0 && e.effect_id != 1)
            .collect();
        let roll_ok = |e: &&CandidateEffect| {
            q.minimum_roll_percent_by_effect_id
                .iter()
                .chain(&q.grouped_rolls)
                .all(|(id, min)| e.effect_id != *id || e.roll_percent.is_some_and(|n| n >= *min))
        };
        let offset = usize::from(!q.primary_effect_ids.is_empty());
        let contains = |id: &u32| {
            ordinary
                .iter()
                .skip(offset)
                .any(|e| e.effect_id == *id && roll_ok(e))
        };
        let matches = (offset == 0
            || ordinary
                .first()
                .is_some_and(|e| q.primary_effect_ids.contains(&e.effect_id) && roll_ok(e)))
            && q.required_secondary_ids.iter().all(|id| {
                (crate::feasibility::is_conditional_secondary(q, *id)
                    && ordinary
                        .first()
                        .is_some_and(|e| e.effect_id == *id && roll_ok(e)))
                    || contains(id)
            })
            && q.required_secondary_id_groups
                .iter()
                .all(|g| g.iter().any(contains))
            && (q.initial_challenge_counts.is_empty()
                || q.initial_challenge_counts
                    .contains(&(composition.initial_challenge_capacity as u8)))
            && engine::auxiliary_criteria_match(q, &composition.auxiliary);
        Ok(MaterializedCandidate {
            candidate,
            payload,
            auxiliary_match: Some(matches),
            enemy_occurrence_match: Some(engine::enemy_occurrence_groups_match(q, &composition)),
            projected_effects,
        })
    }
    pub fn compose(&self, v: &Value, trial: Option<u64>) -> Result<Output> {
        self.compose_inner(v, trial).map(|(output, _)| output)
    }
    fn compose_inner(&self, v: &Value, trial: Option<u64>) -> Result<(Output, Projections)> {
        let p = Profile::parse(v)?;
        let composition = roster::compose(&self.r, p)?;
        let generation = generation::Generation {
            r: &self.r,
            p,
            mode: composition.auxiliary.mode,
        };
        let stage = generation.stage(self.map(p))?;
        // Keep the shipped transfer contract. R4 pairs the finalized preview
        // with stage one. R3 and R5 transfer their unchanged original slots.
        let cleared = generation.finalize(&stage)?;
        let mut projections = Projections::default();
        let effects = if p.ctx.grade.get() != 4 && cleared != stage {
            projections.first_clear = Some(cleared);
            stage.clone()
        } else {
            cleared
        };
        let candidate = Candidate {
            seed: p.seed,
            rarity: p.ctx.grade.get(),
            playthrough: Some(p.category),
            record_stage: RecordStage::InstalledPreview {
                revision: p.revision_number(),
                level: p.level,
            },
            record: Vec::new(),
            installation_record: None,
            effects,
            joint_search_trial: trial,
        };
        let mut data = payload::candidate_payload_json(&candidate, &self.digest, &composition);
        let mut transfer = payload::transfer_json(&candidate, &self.digest, p.level);
        for obj in [&mut data, &mut transfer] {
            obj["revision"] = json!(p.revision_number());
            obj["record_type"] = json!(p.ctx.item);
            obj["mode_mask"] = json!(p.mask);
            obj["installable"] = json!(true);
            obj["stage_one_effects"] =
                json!(stage.iter().map(payload::effect_json).collect::<Vec<_>>());
        }
        let first_clear = projections
            .first_clear
            .as_deref()
            .unwrap_or(&candidate.effects);
        if let Some(revealed) = &projections.first_clear {
            let changed = revealed
                .iter()
                .zip(&stage)
                .find(|(new, old)| new != old)
                .ok_or("missing first-clear change")?
                .0;
            data["first_clear"] = json!({
                "replacement_slot": changed.slot,
                "effects": revealed.iter().map(payload::effect_json).collect::<Vec<_>>(),
            });
        }
        projections.revision = generation.predict_r5_revision(first_clear)?;
        if let Some(prediction) = &projections.revision {
            data["revision_prediction"] = json!({
                "painting_attempts": prediction.painting_attempts,
                "painting_slot": prediction.painting_slot,
                "effects": prediction
                    .effects
                    .iter()
                    .map(payload::effect_json)
                    .collect::<Vec<_>>(),
            });
        }
        if let Some(map) = self.masterpiece_map(p) {
            if stage.iter().any(|e| e.effect_id == 1) {
                if let Some((word, attempts)) = self.r.finishing_ticket(p.seed)? {
                    let id = map
                        .grace_id_for_first_u16(word)
                        .ok_or("Finishing Touches Grace gap")?;
                    // This is a prediction only. The transferred item still has ID 1.
                    data["masterpiece_grace_id"] = json!(id);
                    if p.ctx.grade.get() == 4 && candidate.effects.len() > stage.len() {
                        let upgrade =
                            generation.upgraded_effects(&candidate.effects, id as u16, attempts)?;
                        data["masterpiece_upgrade"] = upgrade.payload();
                        projections.finished = Some(upgrade.finishing_effects);
                    }
                }
            }
        }
        data["evidence"] = json!("bounded_installed_replay");
        data["auxiliary"]["mode"] = json!(composition.auxiliary.mode);
        data["auxiliary"]["selector"] = json!(composition.auxiliary.descriptor_selector);
        data["auxiliary"]["descriptor_flags"] = json!(composition.auxiliary.descriptor_flags);
        if trial.is_none() {
            if v["forecast"] == true {
                data["forecast_record"] =
                    json!(p.forecast_record(first_clear, composition.initial_challenge_capacity)?);
            }
            // The ordinary completion API takes the current physical effects.
            // Fresh reveal predictions have their own field and must never
            // change a hypothetical reroll on the original inventory record.
            data["completion"] = generation.predict(
                &candidate.effects,
                v,
                composition.initial_challenge_capacity,
            )?;
        }
        Ok(((candidate, data, transfer, composition), projections))
    }
    pub fn catalog(
        &self,
        v: &Value,
        level: &RecommendedLevelCurve,
    ) -> std::result::Result<Value, EngineError> {
        let p = Profile::parse(v).map_err(invalid)?;
        let locale = v["locale"].as_str().unwrap_or_default();
        let mut catalogs = self.catalogs.lock().unwrap_or_else(|e| e.into_inner());
        if !catalogs.contains_key(locale) {
            let loc = match locale {
                "en-US" => Locale::English,
                "zh-CN" => Locale::Chinese,
                "ja-JP" => Locale::Japanese,
                _ => return Err(invalid("unsupported locale".into())),
            };
            catalogs.insert(
                locale.into(),
                Catalog::load(&self.path, loc).map_err(mismatch)?,
            );
        }
        let c = &catalogs[locale];
        let ng = sc::playthrough(p.ctx.item).map_err(invalid)?;
        let mut ids = BTreeMap::new();
        for column in 59..=62 {
            for bonus in [true, false] {
                for special in [false, true] {
                    if special && p.ctx.item != sc::CALAMITY {
                        continue;
                    }
                    let pool = self
                        .r
                        .candidates(
                            p.ctx,
                            sc::CandidateFilter {
                                column,
                                old: None,
                                prior_groups: &[],
                                caps: &self.r.capacities(p.ctx.grade),
                                slot: sc::CandidateSlot::Stage(sc::SlotRequest { bonus, special }),
                            },
                        )
                        .map_err(mismatch)?;
                    ids.extend(pool.into_iter().map(|x| (x.0, special)));
                }
            }
        }
        let effect = |id: u16| {
            let entry = c.effects.get(&id);
            json!({"effect_id":id,"name":entry.map_or_else(||format!("{id:04X}"), |e|e.name.clone()),
                "raw_rarity_tier":entry.map(|e|e.raw_rarity_tier),"journey_start":entry.and_then(|e|e.journey_start),"display_tier":"unknown"})
        };
        let end =
            self.r.stage_count(p.ctx.grade).map_err(mismatch)? - usize::from(self.map(p).is_some());
        let ordinary = ids
            .into_iter()
            .map(|(id, special)| {
                let positions: Vec<_> = (1..=end)
                    .filter(|&slot| special == (p.ctx.item == sc::CALAMITY && slot == 2))
                    .collect();
                let mut row = effect(id);
                row["allowed_positions"] = json!(positions);
                row
            })
            .collect::<Vec<_>>();
        let grace_ids = |map: &GraceMap| {
            map.ranges
                .iter()
                .map(|a| a.effect_id as u16)
                .collect::<std::collections::BTreeSet<_>>()
        };
        let grace = self
            .map(p)
            .into_iter()
            .flat_map(grace_ids)
            .map(effect)
            .collect::<Vec<_>>();
        let masterpiece_graces = self
            .masterpiece_map(p)
            .into_iter()
            .flat_map(grace_ids)
            .map(effect)
            .collect::<Vec<_>>();
        let mut profiles = BTreeMap::<u16, Vec<_>>::new();
        for (&(item, rarity, mode_mask), map) in &self.maps {
            for id in grace_ids(map) {
                profiles
                    .entry(id)
                    .or_default()
                    .push(json!({"record_type":item,"rarity":rarity,"mode_mask":mode_mask}));
            }
        }
        let grace_roster = profiles
            .into_iter()
            .map(|(id, profiles)| {
                let mut row = effect(id);
                row["profiles"] = json!(profiles);
                row
            })
            .collect::<Vec<_>>();
        let enemies = self
            .r
            .roster(p.revision)
            .iter()
            .filter(|r| r[18] & (1 << (ng - 1)) != 0)
            .map(|r| {
                let id = long(r, 4);
                json!({"lookup_key":id,"role":r[21],"name":resolve_enemy_name(&c.enemy_names, id)})
            })
            .collect::<Vec<_>>();
        let terrain = roster::terrains(&self.r, p.revision).iter().map(|row| {
            let keys = roster::keys(row);
            let name = if keys.is_empty() {
                match c.locale {
                    Locale::Chinese => "无地形效果",
                    Locale::English => "No terrain effects",
                    Locale::Japanese => "地形効果なし",
                }.to_owned()
            } else {
                keys.iter().map(|key| c.terrain_effect_names[key].as_str()).collect::<Vec<_>>().join(" + ")
            };
            json!({"option_id":roster::option_id(row),"name":name,"effect_keys":keys,"aggregate":false})
        }).collect::<Vec<_>>();
        let bit = if ng == 4 { p.mask << 1 } else { 0 };
        let mut families: BTreeMap<&str, Vec<u16>> = BTreeMap::new();
        let rules = c
            .rules
            .iter()
            .filter(|e| {
                (!e.expanded || p.revision == Revision::Expanded)
                    && e.weights[ng as usize - 1] > 0
                    && e.flags & 1 != 0
                    && (e.flags & 14 == 0 || e.flags & bit != 0)
            })
            .map(|e| {
                families.entry(&e.name).or_default().push(e.id);
                json!({"key":e.id,"name":e.name,"variant":e})
            })
            .collect::<Vec<_>>();
        let families = families
            .into_iter()
            .map(|(name, keys)| json!({"name":name,"keys":keys}))
            .collect::<Vec<_>>();
        Ok(
            json!({"context_digest":self.digest,"ordinary_effects":ordinary,"grace_effects":grace,"masterpiece_graces":masterpiece_graces,"grace_roster":grace_roster,"terrain_options":terrain,"enemy_options":enemies,"special_rule_options":rules,"special_rule_families":families,"recommended_level":level.metadata(),"record_type":p.ctx.item,"revision":p.revision_number(),"mode_mask":p.mask}),
        )
    }
}
fn resolve_enemy_name(enemy_names: &BTreeMap<u32, String>, id: u32) -> String {
    enemy_names
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("{id:X}"))
}

pub(crate) fn cache_matches(m: &GraceOutputMap, q: &SearchQuery) -> bool {
    m.rarity == q.rarity
        && Some(m.record_type) == q.record_type
        && m.playthrough
            == format!(
                "installed-mode-{}",
                if q.playthrough == 5 {
                    if q.calamity_extra {
                        4
                    } else {
                        2
                    }
                } else {
                    1
                }
            )
}

/// Qualified `(executable_sha256, parameter_digest)` pairs approved for PC 3.x fused GPU search.
const QUALIFIED_FUSED_PAIRS: [(&str, &str); 2] = [
    // PC 3.0.2.0
    (
        "1756a19a31bad186c96e5e2fbefd4513aeaaa83a428cca127b1e742ada4c19f2",
        "b9d673c9fe3539c3e8ec70bd9e6cdf26e50aa32cf6f0cfbae9df9938653223d6",
    ),
    // PC 3.1.1.0
    (
        "0c72e515813d2da37f52497d124803a3172e9d3b2829075795505c81c40a5f06",
        "e389a513d15e5034f71f4ec6b85e3b4f9100e9f082af77fae2ca83dd21a50b83",
    ),
];

pub(crate) fn is_qualified_fused_pair(executable_sha256: &str, parameter_digest: &str) -> bool {
    QUALIFIED_FUSED_PAIRS
        .iter()
        .any(|&(exe, params)| executable_sha256 == exe && parameter_digest == params)
}

#[cfg(test)]
mod enemy_name_tests {
    use super::*;

    #[test]
    fn fused_resource_qualification_accepts_302_and_311_pairs_and_rejects_mismatches() {
        let (exe_302, params_302) = QUALIFIED_FUSED_PAIRS[0];
        let (exe_311, params_311) = QUALIFIED_FUSED_PAIRS[1];
        assert!(is_qualified_fused_pair(exe_302, params_302));
        assert!(is_qualified_fused_pair(exe_311, params_311));
        assert!(!is_qualified_fused_pair(exe_302, params_311));
        assert!(!is_qualified_fused_pair(exe_311, params_302));
        assert!(!is_qualified_fused_pair(
            "0".repeat(64).as_str(),
            params_311
        ));
        assert!(!is_qualified_fused_pair(exe_311, "0".repeat(64).as_str()));
    }

    #[test]
    fn forecast_uses_revealed_slots_and_preserves_the_install_pair() -> Result<()> {
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            return Ok(());
        }
        let pc = Installed::load("forecast test")?;
        for (rarity, seed, extra) in [
            (3, 0x13579, true),
            (4, 441187179, false),
            (5, 0x13579, true),
        ] {
            let mut params = json!({"playthrough":5,"revision":2,"rarity":rarity,"level":190,
                "calamity_extra":extra,"seed":seed});
            let (_, mut ordinary, original, _) = pc.compose(&params, None)?;
            assert!(ordinary.get("forecast_record").is_none());
            params["forecast"] = json!(true);
            let ((_, candidate, transfer, _), projections) = pc.compose_inner(&params, None)?;
            assert_eq!(transfer, original);
            assert_eq!(transfer["record_stage"], "effect_sequence_only");
            assert_eq!(transfer["record_hex"], "");
            assert!(transfer.get("forecast_record").is_none());
            let hex = candidate["forecast_record"]
                .as_str()
                .ok_or("forecast missing")?;
            assert_eq!(hex.len(), crate::model::SCROLL_RECORD_SIZE * 2);
            let source = candidate["first_clear"]
                .get("effects")
                .unwrap_or(&candidate["effects"]);
            for (i, effect) in source
                .as_array()
                .ok_or("effects missing")?
                .iter()
                .enumerate()
            {
                let offset = 2 * (52 + 24 * i);
                for (word, key) in [
                    "prefix",
                    "effect_id",
                    "value",
                    "metadata",
                    "tail_0",
                    "tail_1",
                ]
                .iter()
                .enumerate()
                {
                    let start = offset + 8 * word;
                    let value = effect[*key].as_i64().ok_or("missing word")? as u32;
                    assert_eq!(
                        &hex[start..start + 8],
                        crate::context::hex_lower(&value.to_le_bytes())
                    );
                }
            }
            if rarity == 4 {
                assert_eq!(candidate["seed"], 441187179);
                assert_eq!(&hex[64..72], "6bfb4b1a");
                assert_eq!(
                    transfer["stage_one_effects"].as_array().map(Vec::len),
                    Some(5)
                );
                assert_eq!(source.as_array().map(Vec::len), Some(6));
                assert_eq!(source[4]["effect_id"], 1);
            } else if projections.first_clear.is_some() {
                assert_ne!(source, &transfer["effects"]);
            }
            ordinary["forecast_record"] = candidate["forecast_record"].clone();
            assert_eq!(candidate, ordinary);
        }
        Ok(())
    }

    #[test]
    fn resolve_enemy_name_covers_original_only_keys_without_hex() {
        let keys = [0x3EC8A_u32, 0x6F167, 0x594DC, 0x91A67];
        for label in ["见越入道", "Mikoshi Nyudo", "見越し入道"] {
            let index: BTreeMap<u32, String> =
                keys.into_iter().map(|k| (k, label.into())).collect();
            for key in keys {
                let resolved = resolve_enemy_name(&index, key);
                assert_eq!(resolved, label);
                assert_ne!(resolved, format!("{key:X}"));
            }
        }
        assert_eq!(resolve_enemy_name(&BTreeMap::new(), 0x594DC), "594DC");
    }
}
