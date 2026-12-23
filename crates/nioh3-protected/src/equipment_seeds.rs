//! Seeded equipment generation for adding natural items (PC v2.02 tables).
//!
//! Every item the game can drop comes from one of 65,536 seeds. For one item,
//! rarity and player state this module runs the game's generator over all of
//! them, reports how many produce the effects the player wants, and builds the
//! exact record of the seed the player picks.

use std::path::Path;
use std::sync::OnceLock;

use nioh3_domain::effect::{EffectResourceBytes, EffectTableIndex};
use nioh3_domain::equipment_generation::{
    DropAffixContext, DropGracePreference, DropPromotion, EffectEnvironment, EquipmentGenerator,
    EquipmentRewardAttempt, GeneratedEntry, GenerationError, PlayerState, PreparedItem,
    RewardEdition, EMPTY_ENTRY, GENERATED_RECORD_BYTES, SEED_COUNT, SET_BONUS_PLUS_FLAG,
};
use nioh3_save::character::{EquipmentDropHistory, GenerationProgress};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::HostError;

static GENERATOR: OnceLock<Option<EquipmentGenerator<'static>>> = OnceLock::new();
static SCROLL_GRACE_PROFILES: OnceLock<Option<[Vec<DropGracePreference>; 5]>> = OnceLock::new();

/// Outcomes listed for one search, best first.
const DEFAULT_LIMIT: usize = 40;
const MAX_LIMIT: usize = 200;

/// Supported effect-generation contexts. Skill selection is independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EquipmentGenerationContext {
    RewardZeroFlags,
    HellConversionZeroFlags,
}

impl EquipmentGenerationContext {
    pub(crate) fn for_hell(hell: bool) -> Self {
        if hell {
            Self::HellConversionZeroFlags
        } else {
            Self::RewardZeroFlags
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::RewardZeroFlags => "reward_zero_flags",
            Self::HellConversionZeroFlags => "hell_conversion_zero_flags",
        }
    }
}

/// Legacy ordinary requests remain compatible. New reviewed candidates bind
/// the complete effect-generation input and the generated record before skill,
/// serial and inventory-key selection by the existing save transaction.
#[derive(Debug, Clone, Copy)]
enum CandidateBinding<'a> {
    LegacyOrdinary,
    Reviewed {
        digest: &'a str,
        generation_level: u16,
    },
}

fn candidate_binding(
    requested: &Value,
    context: EquipmentGenerationContext,
    state: PlayerState,
) -> Result<CandidateBinding<'_>, HostError> {
    let bound = [
        "candidate_digest",
        "generation_context",
        "generation_progress",
        "generation_level",
    ]
    .iter()
    .any(|field| requested.get(field).is_some());
    if !bound {
        return match context {
            EquipmentGenerationContext::RewardZeroFlags => Ok(CandidateBinding::LegacyOrdinary),
            EquipmentGenerationContext::HellConversionZeroFlags => Err(HostError::rejected(
                "Choose a searched hell weapon before adding it",
            )),
        };
    }
    let digest = requested
        .get("candidate_digest")
        .and_then(Value::as_str)
        .filter(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        .ok_or_else(|| {
            HostError::rejected("The searched equipment candidate is incomplete; search again")
        })?;
    if requested.get("generation_context").and_then(Value::as_str) != Some(context.name())
        || requested.get("generation_progress") != Some(&json!(state.progress))
    {
        return Err(HostError::rejected(
            "The equipment generation conditions changed; search again",
        ));
    }
    let generation_level = param_u64(requested, "generation_level", u64::from(u16::MAX))? as u16;
    Ok(CandidateBinding::Reviewed {
        digest,
        generation_level,
    })
}

fn candidate_digest(
    context: EquipmentGenerationContext,
    state: PlayerState,
    record: &[u8; GENERATED_RECORD_BYTES],
) -> String {
    let mut digest = Sha256::new();
    digest.update(b"nioh3-equipment-effect-candidate-v1\0");
    digest.update(context.name().as_bytes());
    digest.update([state.type_class]);
    for value in state.progress {
        digest.update(value.to_le_bytes());
    }
    digest.update(record);
    format!("{:x}", digest.finalize())
}

fn load(data_root: &Path) -> Option<EquipmentGenerator<'static>> {
    let resource: &'static EffectResourceBytes = Box::leak(Box::new(
        nioh3_data::load_effect_resource_for_file_version(data_root, (2, 0, 2, 0)).ok()?,
    ));
    let index: &'static EffectTableIndex =
        Box::leak(Box::new(EffectTableIndex::from_resource(resource).ok()?));
    Some(EquipmentGenerator::new(resource, index))
}

pub(crate) fn generator(
    data_root: &Path,
) -> Result<&'static EquipmentGenerator<'static>, HostError> {
    GENERATOR
        .get_or_init(|| load(data_root))
        .as_ref()
        .ok_or_else(|| {
            HostError::rejected("Equipment generation is unavailable for this game version")
        })
}

pub(crate) fn generation_error(error: GenerationError) -> HostError {
    match error {
        GenerationError::UnknownItem(_) | GenerationError::NotEquipment(_) => {
            HostError::rejected("This item cannot be generated: it is not equipment")
        }
        GenerationError::UnsupportedRarity(_) => {
            HostError::rejected("This item cannot be generated at this rarity")
        }
        GenerationError::UnsupportedDifficulty(_) => {
            HostError::rejected("The difficulty must be 1 to 5")
        }
        GenerationError::RestrictedSkillPool(_) => {
            HostError::rejected("This accessory's effect pool needs the character's skill state")
        }
        GenerationError::NotForgeable(_) => {
            HostError::rejected("This item is outside the blacksmith's forge item modes")
        }
        GenerationError::NotHellCapable(_) => {
            HostError::rejected("This item never becomes a hell weapon")
        }
        GenerationError::UnsupportedHellRarity(_) => {
            HostError::rejected("A hell weapon has the rarity the character's progress gives it")
        }
        GenerationError::Table(error) => HostError::rejected(format!("{error:?}")),
    }
}

fn param_u64(params: &Value, key: &str, max: u64) -> Result<u64, HostError> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .filter(|value| *value <= max)
        .ok_or_else(|| HostError::rejected(format!("{key} is missing or out of range")))
}

/// The state a request names: a difficulty and its progress vector.
fn requested_state(params: &Value) -> Result<PlayerState, HostError> {
    let type_class = param_u64(params, "difficulty", 5)? as u8;
    let progress = params
        .get("progress")
        .and_then(Value::as_array)
        .filter(|values| values.len() == 4)
        .ok_or_else(HostError::invalid_request)?;
    let mut vector = [0u32; 4];
    for (slot, value) in vector.iter_mut().zip(progress) {
        *slot = value
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(HostError::invalid_request)?;
    }
    Ok(PlayerState {
        type_class,
        progress: vector,
    })
}

/// The `generation` block of `save.character`: the difficulty the character
/// is on, the progress of each difficulty an item could have dropped on, and
/// the admitted kind-2 skill keys for skill-restricted accessories.
pub fn generation_json(
    progress: Option<&GenerationProgress>,
    admitted_skills: Option<&std::collections::BTreeSet<u16>>,
) -> Value {
    let Some(progress) = progress else {
        return Value::Null;
    };
    let mut object = json!({
        "difficulty": progress.difficulty,
        "difficulties": progress
            .difficulties()
            .into_iter()
            .map(|difficulty| json!({
                "difficulty": difficulty,
                "progress": progress.progress(difficulty),
            }))
            .collect::<Vec<_>>(),
    });
    if let Some(skills) = admitted_skills {
        object["admitted_skills"] = json!(skills.iter().copied().collect::<Vec<_>>());
    }
    object
}

fn requested_admitted_skills(
    params: &Value,
) -> Result<Option<std::collections::BTreeSet<u16>>, HostError> {
    let Some(values) = params.get("admitted_skills") else {
        return Ok(None);
    };
    let array = values.as_array().ok_or_else(HostError::invalid_request)?;
    if array.len() > 64 {
        return Err(HostError::invalid_request());
    }
    let mut skills = std::collections::BTreeSet::new();
    for value in array {
        let skill = value
            .as_u64()
            .and_then(|v| u16::try_from(v).ok())
            .ok_or_else(HostError::invalid_request)?;
        skills.insert(skill);
    }
    Ok(Some(skills))
}

/// The state a saved add uses, re-read from the save itself: the requested
/// difficulty must be one the character could have played.
pub fn state_from_save(
    progress: Option<&GenerationProgress>,
    requested: &Value,
) -> Result<PlayerState, HostError> {
    let progress = progress.ok_or_else(|| {
        HostError::rejected("The save's difficulty and progress could not be read")
    })?;
    let difficulty = requested
        .get("difficulty")
        .and_then(Value::as_u64)
        .map_or(progress.difficulty, |value| value.min(255) as u8);
    if !progress.difficulties().contains(&difficulty) {
        return Err(HostError::rejected(
            "The character has not played this difficulty",
        ));
    }
    Ok(PlayerState {
        type_class: difficulty,
        progress: progress.progress(difficulty),
    })
}

fn role(generator: &EquipmentGenerator<'_>, entry: &GeneratedEntry) -> &'static str {
    if generator.is_hell_effect(entry.effect_id) {
        "hell"
    } else if entry.flags & 1 != 0 {
        "set"
    } else if entry.flags & 2 != 0 {
        "grace"
    } else if entry.marker & 0x40 != 0 {
        "innate"
    } else {
        "random"
    }
}

/// How good a seed's drawn effects are: their rolls, and a star above any roll.
pub(crate) fn quality(generator: &EquipmentGenerator<'_>, entries: &[GeneratedEntry; 7]) -> u32 {
    entries
        .iter()
        .filter(|entry| {
            entry.effect_id != EMPTY_ENTRY && matches!(role(generator, entry), "random" | "hell")
        })
        .map(|entry| u32::from(entry.roll) + if entry.flags & 4 != 0 { 200 } else { 0 })
        .sum()
}

/// The effects of a built record, in the order the game stores them.
pub(crate) fn record_effects(
    generator: &EquipmentGenerator<'_>,
    record: &[u8; GENERATED_RECORD_BYTES],
) -> Vec<Value> {
    (0..7)
        .filter_map(|index| {
            let at = 0x34 + index * 0x18;
            let entry = &record[at..at + 0x18];
            let effect_id = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
            if effect_id == EMPTY_ENTRY {
                return None;
            }
            let generated = GeneratedEntry {
                effect_id,
                roll: entry[0x0C],
                marker: entry[0x0D],
                flags: entry[0x0E],
            };
            Some(json!({
                "effect_id": effect_id,
                "value": i32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]),
                "roll": entry[0x0C],
                "star": entry[0x0E] & 4 != 0,
                "role": role(generator, &generated),
            }))
        })
        .collect()
}

pub(crate) fn matches_groups(entries: &[GeneratedEntry; 7], wanted: &[Vec<u32>]) -> bool {
    wanted
        .iter()
        .all(|any| entries.iter().any(|entry| any.contains(&entry.effect_id)))
}

/// Both discovery and live review retain all physical positions, including empty ones.
pub(crate) fn comparison(record: &[u8]) -> Result<Value, HostError> {
    use crate::pc30001::{long, word};
    if record.len() != GENERATED_RECORD_BYTES {
        return Err(HostError::coded("AFFIX_PREVIEW", "AFFIX_PREVIEW"));
    }
    let slots = record[52..220]
        .as_chunks::<24>()
        .0
        .iter()
        .enumerate()
        .map(|(index, s)| {
            json!({
                "index":index,"effect_id":long(s,4),"value":long(s,8) as i32,"roll":s[12],
                "marker":s[13],"flags":s[14],"star":s[14]&4!=0
            })
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"item_id":word(record,0),"level":word(record,6),"plus":word(record,10),"rarity":record[48],
        "seed":word(record,0x22),"slots":slots,"set_bonus_plus":long(record,0x18)&SET_BONUS_PLUS_FLAG!=0}),
    )
}

pub(crate) struct Materializer<'a> {
    pub pc: Option<&'a crate::pc30001::Equipment>,
    pub state: PlayerState,
    pub context: EquipmentGenerationContext,
    pub level: u16,
    pub plus: u16,
    pub rarity: u8,
    pub params: &'a Value,
}
impl Materializer<'_> {
    pub fn build(
        &self,
        prepared: &PreparedItem<'_, '_>,
        entries: &[GeneratedEntry; 7],
        seed: u16,
    ) -> Result<([u8; GENERATED_RECORD_BYTES], String), HostError> {
        let mut record = prepared
            .build_record(entries, seed, self.level, self.plus)
            .map_err(generation_error)?;
        if let Some(e) = self.pc {
            e.normalize(&mut record, self.level, self.rarity)
                .map_err(HostError::rejected)?;
        }
        let digest = bound_digest(self.pc, self.context, self.state, &record, self.params)?;
        Ok((record, digest))
    }
}
struct Search {
    matches: u32,
    empty: u32,
    best: Vec<(u32, u16)>,
}

fn search(
    generator: &EquipmentGenerator<'_>,
    prepared: &PreparedItem<'_, '_>,
    wanted: &[Vec<u32>],
    limit: usize,
) -> Search {
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(1, 16);
    let chunk = (SEED_COUNT as usize).div_ceil(threads);
    let parts: Vec<Search> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|part| {
                scope.spawn(move || {
                    let mut found = Search {
                        matches: 0,
                        empty: 0,
                        best: Vec::new(),
                    };
                    let start = part * chunk;
                    let end = ((part + 1) * chunk).min(SEED_COUNT as usize);
                    for seed in start..end {
                        let entries = prepared.generate(seed as u16);
                        if entries.iter().all(|entry| entry.effect_id == EMPTY_ENTRY) {
                            found.empty += 1;
                            continue;
                        }
                        if !matches_groups(&entries, wanted) {
                            continue;
                        }
                        found.matches += 1;
                        found.best.push((quality(generator, &entries), seed as u16));
                        if found.best.len() > limit * 4 {
                            found
                                .best
                                .sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                            found.best.truncate(limit);
                        }
                    }
                    found
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or(Search {
                    matches: 0,
                    empty: 0,
                    best: Vec::new(),
                })
            })
            .collect()
    });
    let mut total = Search {
        matches: 0,
        empty: 0,
        best: Vec::new(),
    };
    for part in parts {
        total.matches += part.matches;
        total.empty += part.empty;
        total.best.extend(part.best);
    }
    total
        .best
        .sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    total.best.truncate(limit);
    total
}

/// `runtime.equipment_seeds`: which seeds give one item every wanted effect.
pub fn equipment_seeds_json(data_root: &Path, params: &Value) -> Result<Value, HostError> {
    equipment_seeds_json_for(data_root, params, None)
}
pub(crate) fn equipment_seeds_json_for(
    data_root: &Path,
    params: &Value,
    pc: Option<&crate::pc30001::Equipment>,
) -> Result<Value, HostError> {
    let item_id = param_u64(params, "item_id", u64::from(u16::MAX))? as u16;
    let rarity = param_u64(params, "rarity", 5)? as u8;
    let level = param_u64(params, "level", u64::from(u16::MAX))? as u16;
    let plus = params
        .get("plus")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u64::from(u16::MAX)) as u16;
    let state = requested_state(params)?;
    let projected;
    let local;
    let generator = if let Some(e) = pc {
        projected = e.projected(params, state)?;
        local = e.generator(&projected);
        &local
    } else {
        generator(data_root)?
    };
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_LIMIT, |value| (value as usize).clamp(1, MAX_LIMIT));
    // Each wanted entry is an effect id, or ids that read the same (any one
    // of them counts).
    let id = |value: &Value| {
        value
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(HostError::invalid_request)
    };
    let wanted = params
        .get("want")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .map(|value| match value.as_array() {
                    Some(any) if !any.is_empty() && any.len() <= 16 => {
                        any.iter().map(id).collect::<Result<Vec<_>, _>>()
                    }
                    Some(_) => Err(HostError::invalid_request()),
                    None => id(value).map(|id| vec![id]),
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    if wanted.len() > 7 {
        return Err(HostError::rejected("Ask for at most seven effects"));
    }
    let hell = params.get("hell").and_then(Value::as_bool) == Some(true);
    let admitted_skills = requested_admitted_skills(params)?;
    if let Some(e) = pc {
        if admitted_skills
            .as_ref()
            .is_some_and(|keys| !keys.is_subset(&e.skills))
        {
            return Err(HostError::rejected("Unknown PC3 accessory skill"));
        }
    }
    let context = EquipmentGenerationContext::for_hell(hell);
    let prepared = prepare_with_skills(
        generator,
        item_id,
        if pc.is_some() && hell {
            rarity.min(4)
        } else {
            rarity
        },
        state,
        context,
        admitted_skills.as_ref(),
    )?;
    let header = prepared
        .build_record(&[GeneratedEntry::EMPTY; 7], 0, level, plus)
        .map_err(generation_error)?;
    let stored_level = if pc.is_some() {
        level
    } else {
        u16::from_le_bytes([header[6], header[7]])
    };
    let stored_plus = u16::from_le_bytes([header[0x0A], header[0x0B]]);
    let found = search(generator, &prepared, &wanted, limit);
    let mut outcomes = Vec::new();
    for (_, seed) in &found.best {
        let entries = prepared.generate(*seed);
        let (record, digest) = Materializer {
            pc,
            state,
            context,
            level,
            plus,
            rarity,
            params,
        }
        .build(&prepared, &entries, *seed)?;
        let mut outcome = json!({
            "seed": seed,
            "candidate_digest": digest,
            "effects": record_effects(generator, &record),
        });
        if pc.is_some() {
            outcome["set_bonus_plus"] =
                json!(crate::pc30001::long(&record, 0x18) & SET_BONUS_PLUS_FLAG != 0);
        }
        outcomes.push(outcome);
    }
    Ok(json!({
        "item_id": item_id,
        "rarity": rarity,
        "level": stored_level,
        "generation_level": level,
        "plus": stored_plus,
        "difficulty": state.type_class,
        "progress": state.progress,
        "hell": hell,
        "generation_context": context.name(),
        "hell_skills": if hell {pc.map_or_else(||natural_hell_skills(data_root,item_id,stored_level),|e|e.hell_skills(item_id,stored_level))} else { Vec::new() },
        "seeds": SEED_COUNT,
        "empty": found.empty,
        "matches": found.matches,
        "outcomes": outcomes,
    }))
}

/// Grace candidates for live preview. These cannot be used as generated save records.
pub fn equipment_grace_seeds_json(data_root: &Path, params: &Value) -> Result<Value, HostError> {
    equipment_grace_seeds_json_for(data_root, params, None)
}
pub(crate) fn equipment_grace_seeds_json_for(
    data_root: &Path,
    params: &Value,
    pc: Option<&crate::pc30001::Equipment>,
) -> Result<Value, HostError> {
    let item_id = param_u64(params, "item_id", u64::from(u16::MAX))? as u16;
    let rarity = param_u64(params, "rarity", 5)? as u8;
    let grace_id = param_u64(params, "grace_id", u64::from(u16::MAX))? as u32;
    let state = requested_state(params)?;
    let projected;
    let local;
    let generator = if let Some(e) = pc {
        projected = e.projected(params, state)?;
        local = e.generator(&projected);
        &local
    } else {
        generator(data_root)?
    };
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_LIMIT, |value| (value as usize).clamp(1, MAX_LIMIT));
    let lottery = generator
        .restricted_accessory_grace_lottery(item_id, rarity, state)
        .ok_or_else(|| HostError::rejected("This item has no skill-restricted grace draw"))?;
    let mut matches = 0;
    let mut candidate_seeds = Vec::new();
    for seed in 0..=u16::MAX {
        if lottery.draw_for_seed(seed) == Some(grace_id) {
            matches += 1;
            if candidate_seeds.len() < limit {
                candidate_seeds.push(seed);
            }
        }
    }
    Ok(json!({
        "kind": "live_grace_seeds",
        "grace_id": grace_id,
        "difficulty": state.type_class,
        "seeds": SEED_COUNT,
        "matches": matches,
        "candidate_seeds": candidate_seeds,
    }))
}

/// The in-memory record the game builds for one seed, for a saved add.
pub fn generated_record(
    data_root: &Path,
    requested: &Value,
    state: PlayerState,
) -> Result<[u8; GENERATED_RECORD_BYTES], HostError> {
    generated_record_with_skills(data_root, requested, state, None)
}

/// The in-memory record the game builds for one seed, using the save's
/// reconstructed admitted skill keys when generating a skill-restricted accessory.
pub fn generated_record_with_skills(
    data_root: &Path,
    requested: &Value,
    state: PlayerState,
    admitted_skills: Option<&std::collections::BTreeSet<u16>>,
) -> Result<[u8; GENERATED_RECORD_BYTES], HostError> {
    generated_record_with_skills_for(data_root, requested, state, admitted_skills, None)
}
pub(crate) fn generated_record_with_skills_for(
    data_root: &Path,
    requested: &Value,
    state: PlayerState,
    admitted_skills: Option<&std::collections::BTreeSet<u16>>,
    pc: Option<&crate::pc30001::Equipment>,
) -> Result<[u8; GENERATED_RECORD_BYTES], HostError> {
    let item_id = param_u64(requested, "item_id", u64::from(u16::MAX))? as u16;
    let projected;
    let local;
    let generator = if let Some(e) = pc {
        projected = e.projected(requested, state)?;
        local = e.generator(&projected);
        &local
    } else {
        generator(data_root)?
    };
    let rarity = param_u64(requested, "rarity", 5)? as u8;
    let level = param_u64(requested, "level", u64::from(u16::MAX))? as u16;
    let plus = requested
        .get("plus")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u64::from(u16::MAX)) as u16;
    let seed = param_u64(requested, "seed", u64::from(u16::MAX))? as u16;
    let hell = requested.get("hell").and_then(Value::as_bool) == Some(true);
    let context = EquipmentGenerationContext::for_hell(hell);
    let binding = candidate_binding(requested, context, state)?;
    let generation_level = match binding {
        CandidateBinding::LegacyOrdinary => level,
        CandidateBinding::Reviewed {
            generation_level, ..
        } => generation_level,
    };
    let prepared = prepare_with_skills(
        generator,
        item_id,
        if pc.is_some() && hell {
            rarity.min(4)
        } else {
            rarity
        },
        state,
        context,
        admitted_skills,
    )?;
    let entries = prepared.generate(seed);
    if entries.iter().all(|entry| entry.effect_id == EMPTY_ENTRY) {
        return Err(HostError::rejected(
            "This seed gives the item no effects; choose another",
        ));
    }
    let mut record = prepared
        .build_record(&entries, seed, generation_level, plus)
        .map_err(generation_error)?;
    if let Some(e) = pc {
        e.normalize(&mut record, generation_level, rarity)
            .map_err(HostError::rejected)?;
    }
    if let CandidateBinding::Reviewed { digest, .. } = binding {
        let stored_level = u16::from_le_bytes([record[6], record[7]]);
        let stored_plus = u16::from_le_bytes([record[0x0A], record[0x0B]]);
        if stored_level != level
            || stored_plus != plus
            || bound_digest(pc, context, state, &record, requested)? != digest
            || requested.get("effects").is_some()
        {
            return Err(HostError::rejected(
                "The searched equipment candidate changed; search again",
            ));
        }
    }
    let enhanced_skill = requested
        .get("enhanced_skill")
        .map(|value| {
            value
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(HostError::invalid_request)
        })
        .transpose()?;
    if pc.is_some() {
        record[0x12..0x14].fill(0);
    }
    if !hell {
        if let Some(skill) = enhanced_skill {
            if let Some(e) = pc {
                e.check_enhanced_skill(item_id, rarity, false, skill, 0)?;
            } else if skill != 0 {
                return Err(HostError::coded(
                    "INVALID_ENHANCED_SKILL",
                    "Enhanced martial arts require PC 3.x",
                ));
            }
            record[0x12..0x14].copy_from_slice(&skill.to_le_bytes());
        }
        return Ok(record);
    }
    if enhanced_skill.unwrap_or(0) != 0 {
        return Err(HostError::coded(
            "INVALID_ENHANCED_SKILL",
            "Hell weapons cannot carry an enhanced martial art",
        ));
    }
    if let Some(e) = pc {
        let skill = param_u64(requested, "hell_skill", 65535)? as u16;
        e.check_hell(item_id, level, true, skill, 0)?;
        record[16..18].copy_from_slice(&skill.to_le_bytes());
        record[26] |= 16;
        return Ok(record);
    }
    let skill = requested
        .get("hell_skill")
        .and_then(Value::as_u64)
        .and_then(|skill| u16::try_from(skill).ok())
        .filter(|skill| {
            natural_hell_skills(
                data_root,
                item_id,
                u16::from_le_bytes([record[6], record[7]]),
            )
            .contains(skill)
        })
        .ok_or_else(|| {
            HostError::rejected("Choose a hell martial skill this weapon can have at this level")
        })?;
    prepared
        .build_hell_record(&entries, seed, generation_level, plus, skill)
        .map_err(generation_error)
}

pub(crate) fn bound_digest(
    pc: Option<&crate::pc30001::Equipment>,
    context: EquipmentGenerationContext,
    state: PlayerState,
    record: &[u8; GENERATED_RECORD_BYTES],
    p: &Value,
) -> Result<String, HostError> {
    let base = candidate_digest(context, state, record);
    if pc.is_none() {
        return Ok(base);
    }
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("pc30001:{}:{base}", crate::pc30001::mask(p)?))
    ))
}
pub(crate) fn prepare_with_skills<'g, 'a>(
    generator: &'g EquipmentGenerator<'a>,
    item_id: u16,
    rarity: u8,
    state: PlayerState,
    context: EquipmentGenerationContext,
    admitted_skills: Option<&std::collections::BTreeSet<u16>>,
) -> Result<PreparedItem<'g, 'a>, HostError> {
    match (context, admitted_skills) {
        (EquipmentGenerationContext::RewardZeroFlags, Some(skills)) => {
            generator.prepare_reward_with_skills(item_id, rarity, state, skills)
        }
        (EquipmentGenerationContext::RewardZeroFlags, None) => {
            generator.prepare(item_id, rarity, state)
        }
        (EquipmentGenerationContext::HellConversionZeroFlags, _) => {
            generator.prepare_hell(item_id, rarity, state)
        }
    }
    .map_err(generation_error)
}

/// Hell martial skills +0x2286D6C can draw for this weapon at this level.
pub(crate) fn natural_hell_skills(data_root: &Path, item_id: u16, level: u16) -> Vec<u16> {
    crate::equipment_rules::rules(data_root)
        .and_then(|rules| {
            let item = rules.item(item_id)?;
            Some(rules.hell_skills(item, level))
        })
        .unwrap_or_default()
}

/// Promotion bits passed by native ordinary drops and hell conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum NativeDropPromotion {
    Default = 0,
    DifficultyMultiplier = 1,
    SourceBonus = 2,
    SourceBonusAndDifficultyMultiplier = 3,
}

impl NativeDropPromotion {
    fn for_difficulty(self, difficulty: u8) -> Result<DropPromotion, GenerationError> {
        // PC v2.02 archive_03 entry 351, resource key 0x3EF8.
        // The native promotion reader indexes the six rows by type class.
        const MULTIPLIERS: [f32; 6] = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0];
        let multiplier = MULTIPLIERS.get(usize::from(difficulty)).copied();
        DropPromotion::from_native_flags(self as u32, 0, multiplier)
            .ok_or(GenerationError::UnsupportedDifficulty(difficulty))
    }
}

/// A native source and the player stat actually consumed by the affix lottery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NativeAffixRoute {
    source: NativeAffixSource,
    preference: Option<DropGracePreference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeAffixSource {
    Forge,
    CampaignSoul,
    Drop(NativeDropPromotion),
    HellConversion(NativeDropPromotion),
    ScrollReward {
        attempt: EquipmentRewardAttempt,
        subtype: u8,
        edition: RewardEdition,
    },
}

impl NativeAffixSource {
    fn supports_preference(self, class: u8, preference: Option<DropGracePreference>) -> bool {
        match self {
            Self::ScrollReward {
                attempt, subtype, ..
            } => {
                nioh3_data::equipment_reward::witness(class, subtype, preference, attempt).is_some()
            }
            Self::Forge | Self::CampaignSoul => preference.is_none(),
            Self::Drop(_) | Self::HellConversion(_) => true,
        }
    }

    fn lacks_content_grant(self, history: Option<&EquipmentDropHistory>) -> bool {
        match self {
            Self::ScrollReward { edition, .. } => !edition
                .is_available(|id| history.is_some_and(|snapshot| snapshot.previously_granted(id))),
            Self::Forge | Self::CampaignSoul | Self::HellConversion(_) | Self::Drop(_) => false,
        }
    }

    fn prepare<'g, 'a>(
        self,
        generator: &'g EquipmentGenerator<'a>,
        item_id: u16,
        rarity: u8,
        player: PlayerState,
    ) -> Result<PreparedItem<'g, 'a>, GenerationError> {
        let environment = EffectEnvironment::Standard;
        match self {
            Self::Forge => generator.prepare_forge(item_id, rarity, player),
            Self::CampaignSoul => generator.prepare_drop(
                item_id,
                rarity,
                player,
                DropAffixContext {
                    area_selector: 0,
                    environment,
                    promotion: NativeDropPromotion::Default.for_difficulty(player.type_class)?,
                },
            ),
            Self::Drop(promotion) => generator.prepare_drop(
                item_id,
                rarity,
                player,
                DropAffixContext {
                    area_selector: 0,
                    environment,
                    promotion: promotion.for_difficulty(player.type_class)?,
                },
            ),
            Self::ScrollReward { attempt, .. } => generator.prepare_drop(
                item_id,
                rarity,
                player,
                DropAffixContext {
                    area_selector: 0,
                    environment,
                    promotion: DropPromotion::Override(attempt.threshold()),
                },
            ),
            Self::HellConversion(promotion) => generator.prepare_hell_drop(
                item_id,
                rarity,
                player,
                environment,
                promotion.for_difficulty(player.type_class)?,
            ),
        }
    }
}

fn scroll_grace_profiles(data_root: &Path, difficulty: u8) -> &[DropGracePreference] {
    SCROLL_GRACE_PROFILES
        .get_or_init(|| {
            let rules =
                nioh3_data::load_special_rule_tables_for_file_version(data_root, (2, 0, 2, 0))
                    .ok()?;
            (1..=5)
                .map(|class| {
                    nioh3_domain::auxiliary::scroll_drop_grace_preferences(class, &rules).ok()
                })
                .collect::<Option<Vec<_>>>()?
                .try_into()
                .ok()
        })
        .as_ref()
        .and_then(|profiles| {
            difficulty
                .checked_sub(1)
                .and_then(|index| profiles.get(usize::from(index)))
        })
        .map_or(&[], Vec::as_slice)
}

pub(crate) fn equipment_content_available(
    data_root: &Path,
    record: &[u8],
    unlocks: Option<&EquipmentDropHistory>,
) -> Option<bool> {
    let item = u16::from_le_bytes(*record.first_chunk::<2>()?);
    let edition = generator(data_root).ok()?.content_requirement(item)?;
    Some(edition.is_available(|id| unlocks.is_some_and(|h| h.previously_granted(id))))
}

pub(crate) fn may_be_blacksmith_result(data_root: &Path, record: &[u8], slot: usize) -> bool {
    generator(data_root).is_ok_and(|g| g.may_be_blacksmith_result(record, slot))
}

/// Positive affix evidence for the saved seed. A miss leaves open original
/// progression, other source contexts and later affix-changing operations.
pub fn replays_from_seed(
    data_root: &Path,
    record: &[u8],
    progress: Option<&GenerationProgress>,
) -> bool {
    replay_native_source(data_root, record, progress, None, ReplayStep::Generated).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeWriter {
    Generated,
    SoulCoreCommit,
    BlacksmithCommit,
    PenanceReturn,
}

impl NativeWriter {
    pub(crate) fn operation(self) -> Option<&'static str> {
        match self {
            Self::Generated => None,
            Self::SoulCoreCommit => Some("soul_core_commit"),
            Self::BlacksmithCommit => Some("blacksmith_commit"),
            Self::PenanceReturn => Some("penance_return"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AffixReachability {
    Verified(NativeWriter),
    AcquisitionPending(NativeWriter),
    RequiresContent,
    Unverified,
}

struct LocatedRoute {
    route: NativeAffixRoute,
    acquisition: bool,
}

pub(crate) fn affix_reachability(
    data_root: &Path,
    record: &[u8],
    progress: Option<&GenerationProgress>,
    unlocks: Option<&EquipmentDropHistory>,
) -> AffixReachability {
    let Some(item_id) = record.first_chunk::<2>().map(|id| u16::from_le_bytes(*id)) else {
        return AffixReachability::Unverified;
    };
    let Some(item) = crate::equipment_rules::rules(data_root).and_then(|r| r.item(item_id)) else {
        return AffixReachability::Unverified;
    };
    let Some(edition) = generator(data_root)
        .ok()
        .and_then(|g| g.content_requirement(item_id))
    else {
        return AffixReachability::Unverified;
    };
    let needs_grant = !edition.is_available(|id| unlocks.is_some_and(|h| h.previously_granted(id)));
    let mut best = AffixReachability::Unverified;
    let mut consider = |located: Option<LocatedRoute>, writer| {
        if let Some(found) = located {
            if needs_grant || found.route.source.lacks_content_grant(unlocks) {
                best = AffixReachability::RequiresContent;
            } else if found.acquisition {
                best = AffixReachability::Verified(writer);
                return true;
            } else if best == AffixReachability::Unverified {
                best = AffixReachability::AcquisitionPending(writer);
            }
        }
        false
    };
    let direct = replay_native_source(data_root, record, progress, unlocks, ReplayStep::Generated);
    let only_suffix = direct.is_some()
        && unlocks.is_none_or(|h| !h.can_reach_reward_mission(3) && h.forge_inventory().is_none());
    if consider(direct, NativeWriter::Generated) || only_suffix {
        return best;
    }
    if item.accessory()
        && matches!(record.get(0x30), Some(4 | 5))
        && consider(
            penance_route(data_root, record, progress, unlocks),
            NativeWriter::PenanceReturn,
        )
    {
        return best;
    }
    let (step, writer) = if item.soul_core() {
        (ReplayStep::SoulCoreCommit, NativeWriter::SoulCoreCommit)
    } else {
        (ReplayStep::BlacksmithCommit, NativeWriter::BlacksmithCommit)
    };
    consider(
        replay_native_source(data_root, record, progress, unlocks, step),
        writer,
    );
    best
}

#[derive(Clone, Copy)]
enum ReplayStep {
    Generated,
    SoulCoreCommit,
    BlacksmithCommit,
    Penance(PenancePrecursor),
}

#[derive(Clone, Copy)]
struct PenancePrecursor {
    rarity: u8,
    level: u16,
    plus: u16,
}

fn penance_route(
    data_root: &Path,
    record: &[u8],
    progress: Option<&GenerationProgress>,
    history: Option<&EquipmentDropHistory>,
) -> Option<LocatedRoute> {
    let r: &[u8; GENERATED_RECORD_BYTES] = record.try_into().ok()?;
    let rarity = r[0x30];
    let stages = history?.stone_stages(progress?.difficulty);
    if !stages
        .iter()
        .any(|&(c, _)| if c <= 3 { rarity == 4 } else { rarity == 5 })
    {
        return None;
    }
    let target_plus = u16::from_le_bytes([r[10], r[11]]);
    let max_plus = [0, 5, 15, 30, 45, 120]
        .get(usize::from(progress?.difficulty))
        .copied()?;
    if target_plus > max_plus || r[0x20..0x22] != 1u16.to_le_bytes() {
        return None;
    }
    // The return takes max(old level, cycle floor) before the builder clips
    // the displayed level. A source at the ordinary floor gives a concrete
    // preimage without inferring the actual lost level from a high return.
    let source_level = u16::from_le_bytes([r[6], r[7]]).min(170);
    let mut partial = None;
    for prior in 0..=rarity.min(4) {
        let high = if prior < 3 { 0 } else { target_plus };
        for plus in (0..=high).rev() {
            let source = PenancePrecursor {
                rarity: prior,
                level: source_level,
                plus,
            };
            if let Some(route) = replay_native_source(
                data_root,
                record,
                progress,
                history,
                ReplayStep::Penance(source),
            ) {
                if route.acquisition
                    || history.is_none_or(|h| {
                        !h.can_reach_reward_mission(3) && h.forge_inventory().is_none()
                    })
                {
                    return Some(route);
                }
                if partial.is_none() {
                    partial = Some(route);
                }
            }
        }
    }
    partial
}

/// A path retains each paid smith choice in actual menu order. A soul path
/// records its own counter; the shrine's refresh and commit pricing is separate.
#[derive(Default)]
struct MenuPath {
    commits: u16,
    smith: Vec<nioh3_data::equipment_temper::SlotChange>,
}

impl ReplayStep {
    fn matches(
        self,
        generator: &EquipmentGenerator<'_>,
        before: [u8; GENERATED_RECORD_BYTES],
        target: &[u8; GENERATED_RECORD_BYTES],
        player: PlayerState,
        history: Option<&EquipmentDropHistory>,
        progress: &GenerationProgress,
    ) -> Option<MenuPath> {
        let smith_access = progress.difficulty;
        match self {
            Self::Generated => return same_affixes(&before, target).then(MenuPath::default),
            Self::Penance(_) => {
                return history
                    .is_some_and(|h| penance_returns_match(generator, before, target, h, progress))
                    .then(MenuPath::default)
            }
            Self::BlacksmithCommit | Self::SoulCoreCommit => {}
        }
        let search = PostReplay {
            step: self,
            generator,
            target,
            player,
            history,
            smith_access,
        };
        search.matches_generated_predecessor(before)
    }
}

/// A deposit preserves the multiset of occupied effect IDs, roles and rolls.
/// This prunes only histories that cannot reach these particular saved slots.
fn retained_by_stone(
    before: &[u8; GENERATED_RECORD_BYTES],
    target: &[u8; GENERATED_RECORD_BYTES],
) -> bool {
    let mut claimed = [false; 7];
    for old in before[0x34..0xdc]
        .as_chunks::<24>()
        .0
        .iter()
        .filter(|e| e[4..8] != EMPTY_ENTRY.to_le_bytes())
    {
        let Some(i) = target[0x34..0xdc]
            .as_chunks::<24>()
            .0
            .iter()
            .enumerate()
            .position(|(i, e)| {
                !claimed[i] && old[4..8] == e[4..8] && old[12] == e[12] && old[14] & 3 == e[14] & 3
            })
        else {
            return false;
        };
        claimed[i] = true;
    }
    true
}

fn penance_returns_match(
    generator: &EquipmentGenerator<'_>,
    before: [u8; GENERATED_RECORD_BYTES],
    target: &[u8; GENERATED_RECORD_BYTES],
    history: &EquipmentDropHistory,
    progress: &GenerationProgress,
) -> bool {
    use nioh3_domain::equipment_generation::PenanceDeposit;
    use std::collections::{HashMap, HashSet, VecDeque};
    if !retained_by_stone(&before, target) {
        return false;
    }
    let max_plus = u16::from_le_bytes([target[10], target[11]]);
    let max_level = u16::from_le_bytes([target[8], target[9]]);
    let item = u16::from_le_bytes([target[0], target[1]]);
    let stages = history.stone_stages(progress.difficulty);
    let mut tables = HashMap::new();
    for class in progress.difficulties() {
        let world = PlayerState {
            type_class: class,
            progress: progress.progress(class),
        };
        for rarity in 4..=target[48] {
            if let Ok(prepared) = generator.prepare(item, rarity, world) {
                tables.insert((class, rarity), prepared);
            }
        }
    }
    let mut visited = HashSet::from([before]);
    let mut queue = VecDeque::from([before]);
    while let Some(old) = queue.pop_front() {
        for &(cycle, stage) in &stages {
            let mut headers = HashSet::new();
            for ambient_seed in [1, 0x1234_5678, 0xDEAD_BEEF, 0x8000_0000] {
                let deposit = PenanceDeposit {
                    cycle,
                    stage,
                    ambient_seed,
                };
                let Some(header @ (rarity, level, plus)) =
                    deposit.return_header(&old, progress.difficulty)
                else {
                    continue;
                };
                if rarity > target[48]
                    || level > max_level
                    || plus > max_plus
                    || !headers.insert(header)
                {
                    continue;
                }
                let Some(prepared) = tables.get(&(cycle, rarity)) else {
                    continue;
                };
                let Some(out) = prepared.stone_append(&old, level, plus) else {
                    continue;
                };
                if out[6..12] == target[6..12]
                    && out[48] == target[48]
                    && same_affixes(&out, target)
                {
                    return true;
                }
                if retained_by_stone(&out, target) && visited.insert(out) {
                    queue.push_back(out);
                }
            }
        }
    }
    false
}

struct PostReplay<'a, 'data> {
    step: ReplayStep,
    generator: &'a EquipmentGenerator<'data>,
    target: &'a [u8; GENERATED_RECORD_BYTES],
    player: PlayerState,
    history: Option<&'a EquipmentDropHistory>,
    smith_access: u8,
}

impl PostReplay<'_, '_> {
    fn matches_generated_predecessor(
        &self,
        mut before: [u8; GENERATED_RECORD_BYTES],
    ) -> Option<MenuPath> {
        let mut difference = 0;
        for slot in 0..7 {
            if same_slot(&before, self.target, slot) {
                continue;
            }
            let at = 0x34 + 24 * slot;
            if before[at + 13] & 0x40 != 0
                || before[at + 13] & 0xC0 != self.target[at + 13] & 0xC0
                || before[at + 14] != self.target[at + 14]
                || before[at + 4..at + 8] == EMPTY_ENTRY.to_le_bytes()
                || self.target[at + 4..at + 8] == EMPTY_ENTRY.to_le_bytes()
            {
                return None;
            }
            difference += 1;
        }
        if difference == 0 {
            return None;
        }
        // The scope has at least one commit per changed slot. Soul-core menus
        // may pass through one intermediate option on a slot. A search miss
        // never proves an unavailable, longer or differently refreshed history.
        match self.step {
            ReplayStep::Generated | ReplayStep::Penance(_) => None,
            ReplayStep::BlacksmithCommit => {
                if before[12..14] != self.target[12..14] {
                    return None;
                }
                self.follow(&before, difference)
            }
            ReplayStep::SoulCoreCommit => {
                self.history.and_then(EquipmentDropHistory::soul_groups)?;
                let count = u16::from_le_bytes([self.target[12], self.target[13]]);
                (difference..=difference + 1).find_map(|steps| {
                    before[12..14].copy_from_slice(&count.wrapping_sub(steps as u16).to_le_bytes());
                    self.follow(&before, steps)
                })
            }
        }
    }

    fn follow(&self, before: &[u8; GENERATED_RECORD_BYTES], remaining: usize) -> Option<MenuPath> {
        if remaining == 0 {
            return same_affixes(before, self.target).then(MenuPath::default);
        }
        let changed: Vec<_> = (0..7)
            .filter(|&s| !same_slot(before, self.target, s))
            .collect();
        if changed.len() > remaining || changed.is_empty() {
            return None;
        }
        // All native options are physical single-slot writes. When every next
        // step is needed, the selected slot must reach its final value now.
        let must_finish_slot = changed.len() == remaining;
        for slot in changed {
            let at = 0x34 + slot * 0x18;
            let wanted = u16::from_le_bytes([self.target[at + 4], self.target[at + 5]]);
            let accepts = |after: &[u8; GENERATED_RECORD_BYTES]| {
                if must_finish_slot && !same_slot(after, self.target, slot) {
                    return None;
                }
                let mut path = self.follow(after, remaining - 1)?;
                path.commits += 1;
                Some(path)
            };
            match self.step {
                ReplayStep::Generated | ReplayStep::Penance(_) => return None,
                ReplayStep::BlacksmithCommit => {
                    if let Some(after) = self.generator.blacksmith_commit(
                        before,
                        slot,
                        wanted,
                        self.player,
                        Some(self.smith_access),
                        self.history
                            .map_or(&[], EquipmentDropHistory::smith_manuals),
                    ) {
                        if let Some(mut path) = accepts(&after) {
                            let change = nioh3_data::equipment_temper::SlotChange::from_records(
                                before, &after, slot,
                            )?;
                            path.smith.insert(0, change);
                            return Some(path);
                        }
                    }
                }
                ReplayStep::SoulCoreCommit => {
                    let groups = self.history.and_then(EquipmentDropHistory::soul_groups)?;
                    let request = nioh3_domain::equipment_generation::SoulCoreReplacement {
                        record: before,
                        slot,
                        player: self.player,
                        environment: EffectEnvironment::Standard,
                        unlocked_groups: groups,
                    };
                    if let Some(path) = self
                        .generator
                        .soul_core_successors(request)
                        .iter()
                        .find_map(accepts)
                    {
                        return Some(path);
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
fn native_affix_route(
    data_root: &Path,
    record: &[u8],
    progress: Option<&GenerationProgress>,
    unlocks: Option<&EquipmentDropHistory>,
) -> Option<NativeAffixRoute> {
    replay_native_source(data_root, record, progress, unlocks, ReplayStep::Generated)
        .map(|matched| matched.route)
}

fn replay_native_source(
    data_root: &Path,
    record: &[u8],
    progress: Option<&GenerationProgress>,
    unlocks: Option<&EquipmentDropHistory>,
    step: ReplayStep,
) -> Option<LocatedRoute> {
    let generator = generator(data_root).ok()?;
    let progress = progress?;
    let record: &[u8; GENERATED_RECORD_BYTES] = record.try_into().ok()?;
    let word = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]);
    let item_id = word(0);
    // These native item builders store the full RNG seed as (draw << 16) | 1.
    if word(0x20) != 1 {
        return None;
    }
    let seed = word(0x22);
    let (level, raw_level, plus, rarity) = match step {
        ReplayStep::Penance(source) => (source.level, source.level, source.plus, source.rarity),
        ReplayStep::Generated | ReplayStep::BlacksmithCommit | ReplayStep::SoulCoreCommit => {
            (word(6), word(8), word(10), record[0x30])
        }
    };
    let flags = u32::from_le_bytes(record[0x18..0x1C].try_into().ok()?);
    if flags & nioh3_domain::equipment::SPECIAL_RECORD_FLAGS != 0 {
        return None;
    }
    let hell = record[0x1A] & 0x10 != 0;
    let forged = flags & 0x100 != 0;
    if !hell && word(0x10) != 0 {
        return None;
    }
    if hell && !natural_hell_skills(data_root, item_id, level).contains(&word(0x10)) {
        return None;
    }
    use NativeDropPromotion::{
        Default, DifficultyMultiplier, SourceBonus, SourceBonusAndDifficultyMultiplier,
    };
    let sources = [
        Default,
        SourceBonus,
        DifficultyMultiplier,
        SourceBonusAndDifficultyMultiplier,
    ]
    .map(|promotion| {
        if hell {
            NativeAffixSource::HellConversion(promotion)
        } else {
            NativeAffixSource::Drop(promotion)
        }
    });
    let replay_matches = |prepared: &PreparedItem<'_, '_>, player: PlayerState| {
        let entries = prepared.generate(seed);
        if !entries.iter().any(|entry| entry.effect_id != EMPTY_ENTRY) {
            return None;
        }
        let original = prepared
            .build_record(&entries, seed, raw_level, plus)
            .ok()?;
        let birth_level = u16::from_le_bytes([original[6], original[7]]);
        let built = if birth_level == level {
            original
        } else {
            prepared.shrine_level_after(&entries, &original, level)?
        };
        if built[10..12] != plus.to_le_bytes() {
            return None;
        }
        let path = step.matches(generator, built, record, player, unlocks, progress)?;
        Some(ReplayedWriter {
            birth_level,
            path,
            same_template: built[2..4] == record[2..4],
        })
    };
    let can_use_scroll_grace =
        rarity >= 4 && (0..7).any(|slot| record[0x34 + slot * 0x18 + 0x0E] & 2 != 0);
    let mut conditional = None;
    let mut partial = None;
    for difficulty in progress.difficulties() {
        // 0x550A18 and 0x9E689B bound this source's raw level before
        // 0x5515FC clips the displayed level. A later independent level
        // writer needs its own witness when those two fields diverge.
        let direct_level_cap = [0, 160, 170, 180, 190, 210][usize::from(difficulty)];
        let allowed_plus = [0, 5, 15, 30, 45, 120][usize::from(difficulty)];
        // Forge levels follow the smith's menu rank. Crucible conversion can
        // raise a predecessor beyond the usual drop level of that journey.
        // Their acquisition witnesses validate their own final headers.
        if raw_level == 0
            || (!hell && !forged && raw_level > direct_level_cap)
            || plus > allowed_plus
        {
            continue;
        }
        let player = PlayerState {
            type_class: difficulty,
            progress: progress.progress(difficulty),
        };
        // The actual challenge-561 source emits 2000 on the weighted attempt.
        // Its clock, level and reinforcement must also allow this exact seed.
        let reward_candidate = (!hell && !forged && rarity == 4)
            .then(|| {
                generator.scroll_reward_candidate(
                    item_id,
                    player,
                    561,
                    unlocks.is_some_and(|history| history.acquired(item_id)),
                )
            })
            .flatten();
        let rewards = reward_candidate.into_iter().flat_map(|(subtype, edition)| {
            [
                EquipmentRewardAttempt::Guaranteed,
                EquipmentRewardAttempt::DifficultyThreshold,
            ]
            .map(|attempt| NativeAffixSource::ScrollReward {
                attempt,
                subtype,
                edition,
            })
        });
        let forged_source = (forged && !hell).then_some(NativeAffixSource::Forge);
        let campaign_core = (!hell
            && !forged
            && unlocks.is_some()
            && nioh3_data::equipment_core_drop::sources(item_id, difficulty)
                .next()
                .is_some())
        .then_some(NativeAffixSource::CampaignSoul);
        let drops = sources.iter().copied().filter(|_| !forged);
        for source in forged_source
            .into_iter()
            .chain(campaign_core)
            .chain(drops)
            .chain(rewards)
        {
            let prepared = match source.prepare(generator, item_id, rarity, player) {
                Ok(prepared) => prepared,
                Err(GenerationError::RestrictedSkillPool(_))
                    if matches!(
                        source,
                        NativeAffixSource::Drop(NativeDropPromotion::Default)
                    ) =>
                {
                    let Some(skills) = unlocks.and_then(|h| h.admitted_accessory_skills()) else {
                        continue;
                    };
                    let Ok(prepared) =
                        generator.prepare_reward_with_skills(item_id, rarity, player, skills)
                    else {
                        continue;
                    };
                    prepared
                }
                Err(_) => continue,
            };
            let mut prepared = prepared;
            let may_witness_acquisition = unlocks.is_some_and(|h| match source {
                NativeAffixSource::Forge => h.forge_inventory().is_some(),
                NativeAffixSource::CampaignSoul => h.core_drop_enabled(difficulty),
                NativeAffixSource::ScrollReward { .. }
                | NativeAffixSource::Drop(NativeDropPromotion::DifficultyMultiplier) => {
                    h.can_reach_reward_mission(difficulty)
                }
                NativeAffixSource::HellConversion(_) | NativeAffixSource::Drop(_) => false,
            });
            // A scroll can carry B11A when the item has no grace slot. It
            // still selects the encounter, actor and source clock for that item.
            let search_scene_preferences = may_witness_acquisition
                && matches!(
                    source,
                    NativeAffixSource::ScrollReward { .. }
                        | NativeAffixSource::Drop(NativeDropPromotion::DifficultyMultiplier)
                );
            let graces = if can_use_scroll_grace || search_scene_preferences {
                scroll_grace_profiles(data_root, difficulty)
            } else {
                &[]
            };
            let mut eligible_header = None;
            for preference in std::iter::once(None).chain(graces.iter().copied().map(Some)) {
                if !source.supports_preference(difficulty, preference)
                    || preference
                        .is_some_and(|p| !prepared.bind_drop_grace(p) && can_use_scroll_grace)
                {
                    continue;
                }
                let Some(writer) = replay_matches(&prepared, player) else {
                    continue;
                };
                if let NativeAffixSource::ScrollReward {
                    attempt,
                    subtype,
                    edition,
                } = source
                {
                    let found = *eligible_header.get_or_insert_with(|| {
                        generator
                            .reward_ticket_561(
                                item_id,
                                subtype,
                                player,
                                rarity,
                                |id| unlocks.is_some_and(|h| h.acquired(id)),
                                |e| {
                                    e == edition
                                        || e.is_available(|id| {
                                            unlocks.is_some_and(|h| h.previously_granted(id))
                                        })
                                },
                            )
                            .and_then(|t| {
                                nioh3_data::equipment_reward::reward_header_preimage(
                                    difficulty,
                                    attempt,
                                    nioh3_data::equipment_reward::DropHeader {
                                        seed,
                                        rarity,
                                        level: raw_level,
                                        plus,
                                    },
                                    t,
                                    8000,
                                )
                            })
                            .is_some()
                    });
                    // A complete saved-state search uses the actual high-water
                    // rank, which can supply a different plus and seed.
                    if !found && !may_witness_acquisition {
                        break;
                    }
                }
                let route = NativeAffixRoute { source, preference };
                let header = nioh3_data::equipment_reward::DropHeader {
                    seed,
                    rarity,
                    level: raw_level,
                    plus,
                };
                let reserve =
                    nioh3_data::equipment_temper::WorkshopReserve::for_path(&writer.path.smith);
                let acquisition = may_witness_acquisition
                    && word(4) == 1
                    && writer.same_template
                    && post_admitted(
                        step,
                        source,
                        record,
                        player.type_class,
                        progress.difficulty,
                        &writer,
                        unlocks,
                    )
                    && reserve.as_ref().is_some_and(|reserve| {
                        verified_pickup(
                            data_root,
                            generator,
                            route,
                            (item_id, header),
                            player,
                            unlocks,
                            reserve,
                        )
                    });
                let located = LocatedRoute { route, acquisition };
                if source.lacks_content_grant(unlocks) {
                    conditional = Some(located);
                    break;
                }
                if acquisition {
                    return Some(located);
                }
                if partial.is_none() {
                    partial = Some(located);
                }
                if !may_witness_acquisition {
                    break;
                }
            }
        }
    }
    conditional.or(partial)
}

struct ReplayedWriter {
    birth_level: u16,
    path: MenuPath,
    same_template: bool,
}

/// The slot writer and the acquisition witness must share one affordable history.
fn post_admitted(
    step: ReplayStep,
    source: NativeAffixSource,
    record: &[u8; GENERATED_RECORD_BYTES],
    class: u8,
    menu_journey: u8,
    writer: &ReplayedWriter,
    history: Option<&EquipmentDropHistory>,
) -> bool {
    let word = |at| u16::from_le_bytes([record[at], record[at + 1]]);
    let count = word(12);
    if source != NativeAffixSource::CampaignSoul {
        return count == 0
            && !matches!(step, ReplayStep::SoulCoreCommit)
            && (!matches!(step, ReplayStep::BlacksmithCommit) || !writer.path.smith.is_empty());
    }
    if !matches!(step, ReplayStep::SoulCoreCommit | ReplayStep::Generated) {
        return false;
    }
    if writer.birth_level == word(6) && count == 0 && writer.path.commits == 0 {
        return true;
    }
    let Some(history) = history else {
        return false;
    };
    let (Some(funds), Some(stats)) = (history.soul_funds(), history.equipment_stats()) else {
        return false;
    };
    nioh3_data::equipment_core_drop::sources(word(0), class).any(|s| {
        let Some(group) = history.soul_group_history(s.group()) else {
            return false;
        };
        let covered = group.level.max(stats.core_level.saturating_sub(10));
        let header = nioh3_data::equipment_reward::DropHeader {
            seed: word(0x22),
            rarity: record[0x30],
            level: word(6),
            plus: word(10),
        };
        nioh3_data::equipment_core_drop::menu_cost(
            s.group(),
            covered,
            writer.birth_level,
            header,
            menu_journey,
            count,
            writer.path.commits,
        )
        .is_some_and(|fee| u64::from(funds) >= fee)
    })
}

fn verified_pickup(
    data_root: &Path,
    generator: &EquipmentGenerator<'_>,
    route: NativeAffixRoute,
    pickup: (u16, nioh3_data::equipment_reward::DropHeader),
    player: PlayerState,
    history: Option<&EquipmentDropHistory>,
    reserve: &nioh3_data::equipment_temper::WorkshopReserve,
) -> bool {
    let (item, header) = pickup;
    let Some(history) = history else {
        return false;
    };
    let stock = history.forge_inventory();
    if !reserve.funded(stock.map_or(0, |s| s.gold), |id| {
        stock.map_or(0, |s| s.quantity(id))
    }) {
        return false;
    }
    if route.source == NativeAffixSource::Forge {
        return stock.is_some_and(|stock| {
            nioh3_data::equipment_forge::admits(
                item,
                header,
                stock.maximum_challenge,
                stock.gold - reserve.gold,
                |key| stock.campaign_count(key),
                |key| stock.learned(key),
                |id| stock.quantity(id).saturating_sub(reserve.material(id)),
            )
        });
    }
    if route.source == NativeAffixSource::CampaignSoul {
        let class = player.type_class;
        let (Some(rank), Some(stats)) = (history.reinforcement_rank(), history.equipment_stats())
        else {
            return false;
        };
        return history.core_drop_enabled(class)
            && nioh3_data::equipment_core_drop::sources(item, class)
                .filter(|s| {
                    history.completed_mission(s.mission(), class)
                        && s.normal_placement(history.mission_world_seed(class))
                        && s.required_content()
                            .is_none_or(|id| history.previously_granted(id))
                })
                .any(|s| {
                    let Some(collected) = history.soul_group_history(s.group()) else {
                        return false;
                    };
                    let inputs = nioh3_data::equipment_core_drop::CoreDropState {
                        rank,
                        max_plus: stats.core_plus,
                        divine: history.divine_drops(class),
                        highest_grade: collected.rarity,
                        seen: collected.counts,
                    };
                    std::iter::once(0)
                        .chain(
                            history
                                .stone_stages(class)
                                .into_iter()
                                .filter(|s| s.0 == class)
                                .map(|(_, stage)| 100 * (u32::from(stage) + 1)),
                        )
                        .any(|bonus| s.admits(header, inputs, bonus))
                });
    }
    let Some((subtype, edition)) =
        generator.enemy_pool_candidate(item, player, 561, history.acquired(item), header.rarity)
    else {
        return false;
    };
    if !edition.is_available(|id| history.previously_granted(id)) {
        return false;
    }
    let attempt = match route.source {
        NativeAffixSource::ScrollReward { attempt, .. } => Some(attempt),
        NativeAffixSource::Drop(NativeDropPromotion::DifficultyMultiplier)
            if player.type_class == 3 =>
        {
            None
        }
        NativeAffixSource::Forge
        | NativeAffixSource::CampaignSoul
        | NativeAffixSource::Drop(_)
        | NativeAffixSource::HellConversion(_) => return false,
    };
    let Some(ticket) = generator.reward_ticket_561(
        item,
        subtype,
        player,
        header.rarity,
        |id| history.acquired(id),
        |e| e.is_available(|id| history.previously_granted(id)),
    ) else {
        return false;
    };
    let class = player.type_class;
    if !history.can_reach_reward_mission(class) {
        return false;
    }
    let (Some(highest_journey), Some(stats)) =
        (history.reinforcement_rank(), history.equipment_stats())
    else {
        return false;
    };
    let rank = nioh3_data::equipment_reward::EquipmentRank {
        highest_journey,
        maximum_plus: stats.equipment_plus,
    };
    nioh3_data::equipment_reward::ordinary_mission_sources(
        data_root,
        class,
        subtype,
        route.preference,
        history.completed_mission(0x0034, class),
    )
    .iter()
    .any(|mission| match attempt {
        Some(attempt) => nioh3_data::equipment_reward::ranked_reward_preimage(
            attempt,
            header,
            ticket,
            mission.preference_rate,
            rank,
        )
        .is_some(),
        None => {
            let stages = history.stone_stages(class);
            std::iter::once(0)
                .chain(
                    stages
                        .iter()
                        .filter(|(tier, _)| *tier == class)
                        .map(|&(_, stage)| 100 * (u32::from(stage) + 1)),
                )
                .any(|stone_bonus| {
                    let settings = nioh3_data::equipment_reward::OrdinaryDropSettings {
                        divine: history.divine_drops(class),
                        stone_bonus,
                        rank,
                    };
                    mission.actors.iter().any(|&actor| {
                        nioh3_data::equipment_reward::ordinary_header_preimage(
                            actor,
                            header,
                            ticket,
                            settings,
                            mission.preference_rate,
                        )
                        .is_some()
                    })
                })
        }
    })
}

pub(crate) fn check_pc3_install_parity(
    expected: &[u8; GENERATED_RECORD_BYTES],
    stored: &[u8; GENERATED_RECORD_BYTES],
) -> Result<(), HostError> {
    if !same_affixes(expected, stored) {
        return Err(HostError::rejected(
            "PC3 seeded addition failed affix replay",
        ));
    }
    if (crate::pc30001::long(expected, 0x18) ^ crate::pc30001::long(stored, 0x18))
        & SET_BONUS_PLUS_FLAG
        != 0
    {
        return Err(HostError::rejected(
            "PC3 seeded addition failed Set Bonus+ replay",
        ));
    }
    Ok(())
}

pub(crate) fn same_affixes(
    left: &[u8; GENERATED_RECORD_BYTES],
    right: &[u8; GENERATED_RECORD_BYTES],
) -> bool {
    (0..7).all(|index| same_slot(left, right, index))
}

fn same_slot(
    left: &[u8; GENERATED_RECORD_BYTES],
    right: &[u8; GENERATED_RECORD_BYTES],
    index: usize,
) -> bool {
    let at = 0x34 + index * 0x18;
    // Original initializer 0x551314 / 0x551340 preserves the caller's
    // padding at 2..4, 0x0F, 0x13 and the high seven bits of 0x12.
    left[at..at + 2] == right[at..at + 2]
        && left[at + 4..at + 0x0F] == right[at + 4..at + 0x0F]
        && left[at + 0x10..at + 0x12] == right[at + 0x10..at + 0x12]
        && (left[at + 0x12] ^ right[at + 0x12]) & 1 == 0
        && left[at + 0x14..at + 0x18] == right[at + 0x14..at + 0x18]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn data_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn a_search_counts_every_seed_and_lists_the_best() {
        let owner = json!({
            "item_id": 0x27BF, "rarity": 4, "level": 170, "difficulty": 3,
            "progress": [6510, 7710, 0, 7710], "limit": 5,
        });
        let started = std::time::Instant::now();
        let all = equipment_seeds_json(&data_root(), &owner).unwrap();
        assert!(
            started.elapsed().as_secs() < 20,
            "a search takes {:?}",
            started.elapsed()
        );
        let matches = all["matches"].as_u64().unwrap();
        let empty = all["empty"].as_u64().unwrap();
        assert_eq!(matches + empty, u64::from(SEED_COUNT));
        let outcomes = all["outcomes"].as_array().unwrap();
        assert_eq!(outcomes.len(), 5);
        // Asking for an effect of the best outcome finds it again.
        let first = &outcomes[0]["effects"][0]["effect_id"];
        let mut narrowed = owner.clone();
        narrowed["want"] = json!([first]);
        let some = equipment_seeds_json(&data_root(), &narrowed).unwrap();
        assert!(some["matches"].as_u64().unwrap() > 0);
        assert!(some["matches"].as_u64().unwrap() <= matches);
        // An effect no equipment carries is reported as absent.
        narrowed["want"] = json!([0xFFFE]);
        let none = equipment_seeds_json(&data_root(), &narrowed).unwrap();
        assert_eq!(none["matches"], 0);
        assert!(none["outcomes"].as_array().unwrap().is_empty());
    }

    fn owner_progress() -> GenerationProgress {
        GenerationProgress {
            difficulty: 3,
            counters: [
                [0, 6510, 6510, 6510, 0, 0, 0, 0],
                [0, 7710, 7710, 7710, 0, 0, 0, 0],
                [0; 8],
            ],
        }
    }

    /// An isolated builder reproduces its slots, and a changed roll fails.
    /// A positive inventory verdict additionally needs a public acquisition.
    #[test]
    fn seeded_records_replay_affixes_and_require_a_public_source() {
        let root = data_root();
        let generator = generator(&root).unwrap();
        let progress = owner_progress();
        let state = PlayerState {
            type_class: 3,
            progress: progress.progress(3),
        };
        let resource =
            nioh3_data::load_effect_resource_for_file_version(&root, (2, 0, 2, 0)).unwrap();
        let items: Vec<u16> = resource
            .item
            .rows
            .chunks(resource.item.row_size)
            .filter(|row| matches!(row[0x182], 1 | 2 | 3 | 9))
            .map(|row| u16::from_le_bytes([row[0x152], row[0x153]]))
            .collect();
        let mut free = vec![0u8; GENERATED_RECORD_BYTES];
        for index in 0..7 {
            free[0x38 + index * 0x18..0x3C + index * 0x18].fill(0xFF);
        }
        let mut checked = 0;
        let mut replayed = 0;
        for (n, item) in items.iter().enumerate().step_by(5) {
            for rarity in 0..=5u8 {
                let Ok(prepared) = generator.prepare(*item, rarity, state) else {
                    continue;
                };
                let seed = (n as u16).wrapping_mul(977) ^ u16::from(rarity);
                let entries = prepared.generate(seed);
                if entries.iter().all(|entry| entry.effect_id == EMPTY_ENTRY) {
                    continue;
                }
                let built = prepared.build_record(&entries, seed, 170, 0).unwrap();
                let record = nioh3_save::character::build_generated_equipment_record(
                    &free, &built, 0x100, 0x5000,
                )
                .unwrap();
                let audit =
                    crate::equipment_rules::audit_json_replayed(&root, &record, Some(&progress));
                assert_eq!(
                    audit["verdict"], "unverified",
                    "item {item:#x} rarity {rarity} seed {seed:#x}: {audit}"
                );
                assert_eq!(audit["natural"], false);
                checked += 1;
                if audit["affixes_replayed"] == true {
                    replayed += 1;
                }
                if let Some(slot) = (0..7).find(|slot| {
                    let at = 0x34 + slot * 0x18;
                    record[at + 0x0D] & 0x40 == 0 && record[at + 4..at + 8] != [0xFF; 4]
                }) {
                    let mut changed = record.clone();
                    changed[0x34 + slot * 0x18 + 0x0C] ^= 1;
                    assert!(!replays_from_seed(&root, &changed, Some(&progress)));
                }
            }
        }
        assert!(checked > 1000, "{checked}");
        assert_eq!(replayed, checked);
    }

    #[test]
    fn inventory_replays_scroll_grace_with_archive_bound_promotions() {
        let root = data_root();
        let progress = GenerationProgress {
            difficulty: 3,
            counters: [
                [0, 0, 0, 6510, 0, 0, 0, 0],
                [0, 0, 0, 7710, 0, 0, 0, 0],
                [0; 8],
            ],
        };
        let profiles = scroll_grace_profiles(&root, 3);
        assert_eq!(profiles.len(), 60);
        assert!(profiles.contains(&DropGracePreference {
            effect_id: 0x47EC,
            threshold: 1500
        }));

        let inventory: Value = serde_json::from_str(include_str!(
            "../../nioh3-data/tests/fixtures/equipment_natural_v202.json"
        ))
        .unwrap();
        let cases = [
            (0x4BF7, 0x04BE),
            (0x9C3C, 0x1536),
            (0x67F8, 0x47A2),
            (0xF523, 0x86C4),
            (0x5095, 0xFBF4),
            (0x1B0F, 0xA8A9),
            (0x9BB6, 0x682F),
            (0xE61E, 0x2A6B),
            (0xE29B, 0x6EAB),
            (0x01A8, 0xD974),
        ];
        for (item, seed) in cases {
            let record = inventory["records"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|entry| {
                    let raw = entry["record"].as_str()?;
                    let record = (0..raw.len())
                        .step_by(2)
                        .map(|offset| u8::from_str_radix(&raw[offset..offset + 2], 16).ok())
                        .collect::<Option<Vec<_>>>()?;
                    (u16::from_le_bytes([record[0], record[1]]) == item
                        && u16::from_le_bytes([record[0x22], record[0x23]]) == seed)
                        .then_some(record)
                })
                .unwrap();
            let witness = native_affix_route(&root, &record, Some(&progress), None);
            match item {
                0x9BB6 => assert!(
                    matches!(
                        witness,
                        Some(NativeAffixRoute {
                            source: NativeAffixSource::ScrollReward {
                                attempt: EquipmentRewardAttempt::Guaranteed,
                                subtype: 22,
                                edition: RewardEdition::BASE
                            },
                            preference: Some(_)
                        })
                    ),
                    "{witness:?}"
                ),
                0xE29B => assert!(matches!(
                    witness,
                    Some(NativeAffixRoute {
                        source: NativeAffixSource::Drop(
                            NativeDropPromotion::SourceBonusAndDifficultyMultiplier
                        ),
                        preference: Some(_)
                    })
                )),
                _ => assert!(
                    matches!(
                        witness,
                        Some(NativeAffixRoute {
                            preference: Some(_),
                            ..
                        })
                    ),
                    "{item:#06x}: {witness:?}"
                ),
            }
            let audit =
                crate::equipment_rules::audit_json_replayed(&root, &record, Some(&progress));
            assert_eq!(audit["verdict"], "unverified", "{item:04x} {audit}");
            assert_eq!(audit["affixes_replayed"], true, "{audit}");
        }
    }

    #[test]
    fn replay_checks_every_native_owned_affix_bit() {
        // Derived by running the original initializer on opposite scratch patterns.
        const WRITTEN: [u8; 24] = [
            255, 255, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 255, 255, 1,
            0, 255, 255, 255, 255,
        ];
        let generated = [0u8; GENERATED_RECORD_BYTES];
        for slot in 0..7 {
            for (field, written) in WRITTEN.iter().enumerate() {
                for bit in 0..8 {
                    let mask = 1 << bit;
                    let mut changed = generated;
                    changed[0x34 + slot * 24 + field] ^= mask;
                    assert_eq!(
                        same_affixes(&generated, &changed),
                        written & mask == 0,
                        "slot {slot}, byte {field:#04x}, bit {bit}"
                    );
                }
            }
        }
    }

    #[test]
    fn inventory_audit_proves_difficulty_adjusted_drops() {
        let root = data_root();
        let generator = generator(&root).unwrap();
        let progress = GenerationProgress {
            difficulty: 3,
            counters: [[0; 8]; 3],
        };
        let player = PlayerState {
            type_class: 3,
            progress: progress.progress(3),
        };
        let routes = [
            NativeAffixSource::Drop(NativeDropPromotion::Default),
            NativeAffixSource::Drop(NativeDropPromotion::SourceBonus),
            NativeAffixSource::Drop(NativeDropPromotion::DifficultyMultiplier),
            NativeAffixSource::Drop(NativeDropPromotion::SourceBonusAndDifficultyMultiplier),
        ];
        let prepared = routes.map(|route| route.prepare(generator, 0x3DA6, 3, player).unwrap());
        for index in 2..prepared.len() {
            let expected = &prepared[index];
            let (seed, affixes) = (0..=u16::MAX)
                .map(|seed| (seed, expected.generate(seed)))
                .find(|(seed, affixes)| {
                    affixes.iter().any(|entry| entry.effect_id != EMPTY_ENTRY)
                        && prepared[..index]
                            .iter()
                            .all(|other| other.generate(*seed) != *affixes)
                })
                .unwrap();
            let record = expected.build_record(&affixes, seed, 170, 0).unwrap();
            assert_eq!(
                native_affix_route(&root, &record, Some(&progress), None),
                Some(NativeAffixRoute {
                    source: routes[index],
                    preference: None
                })
            );
        }
    }

    #[test]
    fn inventory_audit_accepts_the_source_bonus_and_keeps_misses_pending() {
        let root = data_root();
        let generator = generator(&root).unwrap();
        let progress = GenerationProgress {
            difficulty: 3,
            counters: [
                [0, 0, 0, 6510, 0, 0, 0, 0],
                [0, 0, 0, 7710, 0, 0, 0, 0],
                [0; 8],
            ],
        };
        let player = PlayerState {
            type_class: 3,
            progress: progress.progress(3),
        };
        let item = 0x4BF7;
        let rarity = 3;
        let ordinary = NativeAffixSource::Drop(NativeDropPromotion::Default)
            .prepare(generator, item, rarity, player)
            .unwrap();
        let bonus = NativeAffixSource::Drop(NativeDropPromotion::SourceBonus)
            .prepare(generator, item, rarity, player)
            .unwrap();
        let seed = (0..=u16::MAX)
            .find(|&seed| ordinary.generate(seed) != bonus.generate(seed))
            .unwrap();
        let record = bonus
            .build_record(&bonus.generate(seed), seed, 170, 0)
            .unwrap();
        assert_eq!(
            native_affix_route(&root, &record, Some(&progress), None),
            Some(NativeAffixRoute {
                source: NativeAffixSource::Drop(NativeDropPromotion::SourceBonus),
                preference: None
            })
        );
        let audit = crate::equipment_rules::audit_json_replayed(&root, &record, Some(&progress));
        assert_eq!(audit["affixes_replayed"], true, "{audit}");
        assert_eq!(audit["verdict"], "unverified", "{audit}");

        let mut changed = record;
        let different_seed = (0..=u16::MAX)
            .find(|&other| {
                let expected = bonus.generate(seed);
                ordinary.generate(other) != expected && bonus.generate(other) != expected
            })
            .unwrap();
        changed[0x22..0x24].copy_from_slice(&different_seed.to_le_bytes());
        let audit = crate::equipment_rules::audit_json_replayed(&root, &changed, Some(&progress));
        assert_eq!(audit["verdict"], "unverified", "{audit}");
        assert_eq!(audit["natural"], false, "{audit}");
        assert_eq!(
            audit["unverified"][0]["code"], "unverified_route",
            "{audit}"
        );
        let no_progress = crate::equipment_rules::audit_json_replayed(&root, &record, None);
        assert_eq!(no_progress["verdict"], "unverified", "{no_progress}");

        let at = (0..7)
            .map(|index| 0x34 + index * 0x18)
            .find(|&at| record[at + 4..at + 8] != EMPTY_ENTRY.to_le_bytes())
            .unwrap();
        for (field, mask) in [(8, 1), (0x0D, 0x40), (0x0E, 0x80), (0x14, 1)] {
            changed = record;
            changed[at + field] ^= mask;
            assert!(!replays_from_seed(&root, &changed, Some(&progress)));
        }
        changed = record;
        changed[0x20] ^= 2;
        assert!(!replays_from_seed(&root, &changed, Some(&progress)));
    }

    /// Natural hell weapons from the owner's saves (2026-10-11/13): item, seed,
    /// level, the difficulty they replay on, skill, and the stored effects and
    /// rolls. The normal route reproduces none of them.
    type HellVector = (u16, u16, u16, u8, u16, &'static [(u32, u8)]);
    const OWNER_HELL_WEAPONS: [HellVector; 12] = [
        (
            0x145e,
            0x3edf,
            170,
            3,
            0xd6f9,
            &[
                (0x5b7f, 95),
                (0xe34e, 88),
                (0x6826, 92),
                (0x76d8, 94),
                (0x7bea, 0),
            ],
        ),
        (
            0xb881,
            0x1ecd,
            170,
            3,
            0xdd8a,
            &[
                (0x8641, 93),
                (0x48de, 89),
                (0x6800, 89),
                (0x1a1b, 83),
                (0xce68, 0),
            ],
        ),
        (
            0x3172,
            0xaad0,
            146,
            1,
            0x26d6,
            &[
                (0xe9b1, 87),
                (0xd8ea, 88),
                (0xbb13, 89),
                (0x776d, 84),
                (0xb24f, 0),
            ],
        ),
        (
            0x5b65,
            0x7bd1,
            149,
            1,
            0x8d12,
            &[
                (0x4feb, 95),
                (0xdc17, 87),
                (0x5305, 85),
                (0x6800, 91),
                (0x4fa3, 0),
            ],
        ),
        (
            0xa7cd,
            0x68fa,
            147,
            1,
            0x26d6,
            &[
                (0x21d3, 94),
                (0x1a2c, 93),
                (0x76d8, 95),
                (0xebf5, 94),
                (0x4fa3, 0),
            ],
        ),
        (
            0xbba1,
            0xb89c,
            148,
            1,
            0xdd8a,
            &[
                (0x3a53, 90),
                (0x4bd3, 82),
                (0x794b, 93),
                (0xc4c3, 90),
                (0x4fa3, 0),
            ],
        ),
        (
            0x166a,
            0x5073,
            147,
            1,
            0x3fb9,
            &[
                (0x89c2, 81),
                (0x36e6, 93),
                (0xdc17, 93),
                (0x510b, 88),
                (0x8ccc, 0),
            ],
        ),
        (
            0x7543,
            0xde64,
            150,
            1,
            0x6f70,
            &[
                (0xcaad, 88),
                (0xbb28, 88),
                (0x5305, 92),
                (0x510b, 83),
                (0x2ae6, 0),
            ],
        ),
        (
            0xd1fe,
            0xca06,
            144,
            1,
            0xb623,
            &[
                (0x4feb, 85),
                (0x510b, 88),
                (0x517d, 84),
                (0x88a9, 88),
                (0x23e5, 0),
            ],
        ),
        (
            0x825b,
            0xb67a,
            148,
            1,
            0x6122,
            &[
                (0x8641, 93),
                (0x3743, 84),
                (0x54f1, 93),
                (0xc07e, 87),
                (0xb24f, 0),
            ],
        ),
        (
            0xa696,
            0x42b5,
            148,
            1,
            0x99c0,
            &[
                (0x4feb, 91),
                (0xf437, 96),
                (0x6800, 90),
                (0x4ad3, 89),
                (0x590c, 0),
            ],
        ),
        (
            0x4877,
            0x2141,
            175,
            1,
            0xdd8a,
            &[
                (0x3c4a, 91),
                (0x76d8, 93),
                (0x6800, 83),
                (0xdc17, 86),
                (0xe8eb, 0),
            ],
        ),
    ];

    fn stored_effects(record: &[u8; GENERATED_RECORD_BYTES]) -> Vec<(u32, u8)> {
        (0..7)
            .map(|index| {
                let at = 0x34 + index * 0x18;
                let id = u32::from_le_bytes(record[at + 4..at + 8].try_into().unwrap());
                (id, record[at + 0x0C])
            })
            .filter(|(id, _)| *id != EMPTY_ENTRY)
            .collect()
    }

    #[test]
    fn the_hell_conversion_reproduces_natural_hell_weapons() {
        let root = data_root();
        let generator = generator(&root).unwrap();
        let progress = owner_progress();
        for (item, seed, level, difficulty, skill, stored) in OWNER_HELL_WEAPONS {
            let state = PlayerState {
                type_class: difficulty,
                progress: progress.progress(difficulty),
            };
            let hell = generator.prepare_hell(item, 4, state).unwrap();
            let entries = hell.generate(seed);
            let record = hell
                .build_hell_record(&entries, seed, level, 0, skill)
                .unwrap();
            assert_eq!(
                stored_effects(&record),
                stored,
                "item {item:#x} seed {seed:#x}"
            );
            assert!(generator.is_hell_effect(stored[0].0));
            assert_eq!(u16::from_le_bytes([record[0x10], record[0x11]]), skill);
            assert_eq!(record[0x1A] & 0x10, 0x10);
            assert!(
                replays_from_seed(&root, &record, Some(&progress)),
                "item {item:04X} seed {seed:04X} level {level} skill {skill:04X}"
            );
            let normal = generator.prepare(item, 4, state).unwrap();
            let built = normal
                .build_record(&normal.generate(seed), seed, level, 0)
                .unwrap();
            assert_ne!(stored_effects(&built), stored);
        }
    }

    /// The hell Bizen katana `0x4BF7` the game's own converter built on
    /// 2026-09-26 (seed `0x698C`, owner on difficulty 1 or 2): lightning
    /// imbue, strong-attack Ki cost, hell-weapon drop rate, mid-stance
    /// martial-art Ki damage and Hotei's grace, as the owner saw in game.
    #[test]
    fn the_natively_converted_bizen_katana_replays() {
        let root = data_root();
        let generator = generator(&root).unwrap();
        let progress = owner_progress();
        for difficulty in [1, 2] {
            let state = PlayerState {
                type_class: difficulty,
                progress: progress.progress(difficulty),
            };
            let hell = generator.prepare_hell(0x4BF7, 4, state).unwrap();
            let record = hell
                .build_hell_record(&hell.generate(0x698C), 0x698C, 170, 22, 0x3435)
                .unwrap();
            let effects: Vec<u32> = stored_effects(&record).iter().map(|e| e.0).collect();
            assert_eq!(effects, [0x8641, 0x511C, 0x9982, 0xD7EF, 0x590C]);
        }
    }

    #[test]
    fn a_hell_search_and_add_follow_the_conversion() {
        let root = data_root();
        let request = json!({
            "item_id": 0x4BF7, "rarity": 4, "level": 170, "difficulty": 3,
            "progress": [6510, 7710, 0, 7710], "limit": 3, "hell": true, "plus": 20,
            "want": [0x8641],
        });
        let found = equipment_seeds_json(&root, &request).unwrap();
        assert_eq!(found["hell"], true);
        assert_eq!(found["hell_skills"], json!([0xC0C1, 0x3435, 0xAC06]));
        assert!(found["matches"].as_u64().unwrap() > 0);
        let outcome = &found["outcomes"][0];
        assert!(outcome["effects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|effect| effect["effect_id"] == 0x8641 && effect["role"] == "hell"));
        let state = PlayerState {
            type_class: 3,
            progress: [6510, 7710, 0, 7710],
        };
        let mut add = request.clone();
        add["seed"] = outcome["seed"].clone();
        add["candidate_digest"] = outcome["candidate_digest"].clone();
        add["generation_context"] = found["generation_context"].clone();
        add["generation_progress"] = found["progress"].clone();
        add["generation_level"] = found["generation_level"].clone();
        add["plus"] = json!(20);
        add["hell_skill"] = json!(0x3435);
        let record = generated_record(&root, &add, state).unwrap();
        assert_eq!(u16::from_le_bytes([record[0x10], record[0x11]]), 0x3435);
        assert_eq!(record[0x1A] & 0x10, 0x10);
        assert!(replays_from_seed(&root, &record, Some(&owner_progress())));
        // A skill of another weapon type, a rarity the conversion never
        // gives and armor are refused.
        add["hell_skill"] = json!(0x8D12);
        assert!(generated_record(&root, &add, state).is_err());
        add.as_object_mut().unwrap().remove("hell_skill");
        assert!(generated_record(&root, &add, state).is_err());
        let mut rare = request.clone();
        rare["rarity"] = json!(5);
        assert!(equipment_seeds_json(&root, &rare).is_err());
        let generator = generator(&root).unwrap();
        let resource =
            nioh3_data::load_effect_resource_for_file_version(&root, (2, 0, 2, 0)).unwrap();
        let armor = resource
            .item
            .rows
            .chunks(resource.item.row_size)
            .find(|row| row[0x182] == 3)
            .map(|row| u16::from_le_bytes([row[0x152], row[0x153]]))
            .unwrap();
        assert!(!generator.hell_capable(armor));
        assert!(generator.prepare_hell(armor, 4, state).is_err());
    }
}
