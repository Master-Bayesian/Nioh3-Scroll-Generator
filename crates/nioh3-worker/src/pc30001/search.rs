//! CUDA and DirectCompute Natural invert the same 69069*x+1 and test the
//! displayed low 28 bits. Calamity flags are added only after enumeration.
//! R4Primary hardcodes Grace, one promotion trial and five source slots.
//! The effect-preimage DLL's fixed-draw PrimaryPivot uses only affine inversion
//! and explicit promotion intervals here. A promoted family admits both normal
//! and star lotteries, with exact shuffle and secondary rolls decided forward.
//! Never use the fused auxiliary path (512-row ceiling, old row layout and
//! one-word rules), or the fused effect mask (hardwired special-mode/finalizer
//! and no Calamity destination flag). Both would discard valid candidates.
//! The legacy EffectPreimage verifier also owns a PC2 EffectTableIndex.
use super::*;
use crate::{
    collector::*,
    effect_path::{self, PrimaryPivotFamily, U16Run},
    feasibility::{installed_star_supply, STAR_EFFECT_UNAVAILABLE},
    native_search::{
        ExecutionPolicy, NativeSearchError, PivotMatch, PivotWindow, R4PrimaryPivotSpec,
    },
    search_backend::{
        NativePivotQuery as Pivot, PageRequest, PrimaryPivotFamilySpec, SearchBackend,
    },
};
use crate::{direct_seed::SeedBackendPreference, native_search::pc3};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub(crate) mod bench;
#[cfg(test)]
mod pc3_gpu_fused_differential;
mod plan;
mod window;

pub(crate) struct Factory {
    legacy: Option<Arc<SearchBackend>>,
    source: Arc<engine::Materializer>,
    root: PathBuf,
    cuda_override: Option<PathBuf>,
    device: OnceLock<Option<Arc<pc3::Device>>>,
}
fn candidate_backends(pref: SeedBackendPreference) -> &'static [pc3::Backend] {
    use pc3::Backend::{Cuda, DirectCompute};
    match pref {
        SeedBackendPreference::Auto => &[DirectCompute, Cuda],
        SeedBackendPreference::Cuda => &[Cuda],
        SeedBackendPreference::DirectCompute => &[DirectCompute],
    }
}

impl Factory {
    pub fn new(root: &Path, path: Option<&Path>, source: Arc<engine::Materializer>) -> Self {
        Self {
            legacy: SearchBackend::load(root, path).map(Arc::new),
            source,
            root: root.to_owned(),
            cuda_override: path.map(Path::to_owned),
            device: OnceLock::new(),
        }
    }

    fn device(&self) -> Option<Arc<pc3::Device>> {
        self.device
            .get_or_init(|| {
                let allowed = candidate_backends(SeedBackendPreference::from_environment()?);
                allowed
                    .iter()
                    .find_map(|&backend| {
                        pc3::Device::load(&self.root, self.cuda_override.as_deref(), backend)
                    })
                    .map(Arc::new)
            })
            .clone()
    }
}
struct Scan {
    backend: Option<Arc<SearchBackend>>,
    fused: Option<(Arc<pc3::Device>, plan::Plan)>,
    continuation: Option<String>,
    pivot: Pivot,
    source: Arc<engine::Materializer>,
}
fn failed(e: impl std::fmt::Debug) -> CollectorError {
    CollectorError::new("SEARCH_FAILED", format!("{e:?}"))
}
fn star_supply(r: &Resources, p: Profile) -> Result<bool> {
    installed_star_supply(r, p.ctx, generation::promotion(r, p.ctx)?)
}

impl SearchFactory for Factory {
    fn feasibility(&self, q: &SearchQuery) -> Option<std::result::Result<(), String>> {
        if !q.require_star_effect {
            return None;
        }
        let pc = self.source.pc().ok()?;
        let p = Profile::parse(&query_params(q, 0)).ok()?;
        Some(if star_supply(&pc.r, p).ok()? {
            Ok(())
        } else {
            Err(STAR_EFFECT_UNAVAILABLE.into())
        })
    }

    fn collector(
        &self,
        q: &SearchQuery,
    ) -> std::result::Result<Arc<dyn SearchCollector>, CollectorError> {
        let pc = self.source.pc().map_err(failed)?;
        let p = Profile::parse(&query_params(q, 0)).map_err(failed)?;
        if q.require_star_effect && !star_supply(&pc.r, p).map_err(failed)? {
            return Err(CollectorError::new(
                "INVALID_REQUEST",
                STAR_EFFECT_UNAVAILABLE,
            ));
        }
        let pivot = compile(
            &pc.r,
            p,
            q,
            pc.map(p),
            self.legacy.as_ref().is_some_and(|b| b.preimage().is_ok()),
        )
        .map_err(failed)?;
        // The shipped fused shader only knows the original R4 Grace. ID 1
        // also changes first-clear rerolls and can add a sixth slot. Keep the
        // native pivot, then replay candidates with the installed Rust tables.
        let replaces_grace =
            q.rarity == 4 && p.revision == Revision::Expanded && pc.map(p).is_some();
        // The fused R3 placeholder is unconditional, so it cannot filter ID 1.
        let fused =
            if !replaces_grace && q.masterpiece_grace_ids.is_empty() && pc.has_fused_resources() {
                self.device()
                    .map(|device| {
                        plan::Plan::compile(&pc.r, p, q, &pivot, pc.map(p))
                            .map(|plan| (device, plan))
                    })
                    .transpose()
                    .map_err(failed)?
            } else {
                None
            };
        let continuation = fused.as_ref().map(|(_, plan)| plan.identity());
        Ok(Arc::new(Scan {
            backend: self.legacy.clone(),
            fused,
            continuation,
            pivot,
            source: self.source.clone(),
        }))
    }
}

fn lottery(r: &Resources, p: Profile, bonus: bool) -> Result<Vec<u32>> {
    let pool = r.candidates(
        p.ctx,
        sc::CandidateFilter {
            column: 59,
            old: None,
            prior_groups: &[],
            caps: &r.capacities(p.ctx.grade),
            stage: Some(sc::SlotRequest {
                bonus,
                special: false,
            }),
        },
    )?;
    if pool.is_empty() {
        if bonus {
            return lottery(r, p, false);
        }
        return Err("empty primary lottery".into());
    }
    let total = pool
        .iter()
        .try_fold(1u32, |sum, row| sum.checked_add(row.1))
        .ok_or("primary lottery weight overflow")?;
    let mut i = 0;
    let mut upper = pool[0].1;
    Ok((0..65536)
        .map(|v| {
            let ticket = index(v, total);
            while ticket > upper {
                i += 1;
                upper += pool[i].1;
            }
            u32::from(pool[i].0)
        })
        .collect())
}
pub(super) fn compile(
    r: &Resources,
    p: Profile,
    q: &SearchQuery,
    map: Option<&GraceMap>,
    preimage_available: bool,
) -> Result<Pivot> {
    let wanted = |id| {
        q.grace_effect_ids.contains(&id)
            || (q.grace_effect_ids.is_empty() && q.grace_effect_id == Some(id))
    };
    // Finishing Touches restarts the masked seed. Its first-word ranges
    // also work for R3, where the original first draw decides promotion.
    let finished = if q.masterpiece_grace_ids.is_empty() {
        None
    } else {
        nioh3_data::pc30001_grace_map(r, p.ctx.item, p.ctx.grade.get() + 1, p.mask)?
    };
    let unrestricted = q.grace_effect_ids.is_empty()
        && q.grace_effect_id.is_none()
        && q.masterpiece_grace_ids.is_empty();
    let values = (0..=u16::MAX)
        .filter(|v| {
            unrestricted
                || map
                    .and_then(|m| m.grace_id_for_first_u16(*v))
                    .is_some_and(wanted)
                || finished
                    .as_ref()
                    .and_then(|m| m.grace_id_for_first_u16(*v))
                    .is_some_and(|id| q.masterpiece_grace_ids.contains(&id))
        })
        .collect::<Vec<_>>();
    if values.is_empty() {
        return Err("no matching Grace buckets".into());
    }
    let (trials, threshold) = generation::promotion(r, p.ctx)?;
    if !q.primary_effect_ids.is_empty() && trials == 1 && sc::playthrough(p.ctx.item)? >= 3 {
        let normal = lottery(r, p, false)?;
        let star = lottery(r, p, true)?;
        let cut = (0..65536)
            .find(|&v| index(v, 10000) >= threshold)
            .unwrap_or(65536);
        if q.rarity == 4 && map.is_some() && r.stage_count(p.ctx.grade)? == 5 {
            let bytes = |v: Vec<u32>| v.into_iter().flat_map(u32::to_le_bytes).collect();
            return Ok(Pivot::R4Primary {
                values,
                spec: R4PrimaryPivotSpec {
                    allowed_effect_ids: q.primary_effect_ids.clone(),
                    context_count: 1,
                    context_by_first_u16: vec![0; 65536],
                    normal_lookups: bytes(normal),
                    promoted_lookups: bytes(star),
                    promotion_success_lookup: (0..65536).map(|i| u8::from(i < cut)).collect(),
                    random7_lookup: (0..65536).map(|i| index(i, 7) as u8).collect(),
                },
            });
        }
        if preimage_available && values.len() == 65536 && (1..65536).contains(&cut) {
            let draw = 1 + u32::from(map.is_some());
            let mut families = vec![];
            for (promoted, lo, hi) in [(false, cut, 65535), (true, 0, cut - 1)] {
                let allowed = (0..=u16::MAX)
                    .filter(|&i| {
                        q.primary_effect_ids.contains(&normal[i as usize])
                            || promoted && q.primary_effect_ids.contains(&star[i as usize])
                    })
                    .fold(Vec::<U16Run>::new(), |mut runs, i| {
                        match runs.last_mut() {
                            Some(last) if last.end.checked_add(1) == Some(i) => last.end = i,
                            _ => runs.push(U16Run { start: i, end: i }),
                        }
                        runs
                    });
                if allowed.is_empty() {
                    continue;
                }
                let family = PrimaryPivotFamily {
                    promoted_states: if promoted { vec![Some(0)] } else { vec![None] },
                    pivot_draw_index: draw + 1 + 7 * u32::from(promoted),
                    pivot_allowed_u16: allowed,
                    promotion_draw_index: draw,
                    promotion_u16_runs: vec![U16Run {
                        start: lo as u16,
                        end: hi as u16,
                    }],
                };
                let plan = effect_path::primary_pivot_native_plan(&family)
                    .map_err(|e| format!("{e:?}"))?;
                families.push(PrimaryPivotFamilySpec {
                    values: plan.values,
                    descriptors: plan.descriptors,
                    params: plan.params,
                    promotion_u16_runs: family.promotion_u16_runs,
                });
            }
            if !families.is_empty()
                && families.iter().map(|f| f.values.len()).sum::<usize>() < 65536
            {
                return Ok(Pivot::PrimaryPivot {
                    families: Arc::new(families),
                });
            }
        }
    }
    Ok(Pivot::Natural { values })
}

impl Scan {
    fn cpu(
        &self,
        start: u64,
        end: u64,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<(Vec<PivotMatch>, u64), CollectorError> {
        let window = PivotWindow {
            start_index: start,
            stop_index: end,
            draw_index: 1,
            low16_stride: self.pivot.low16_stride(),
        };
        let mut cursor = start;
        let mut hits = vec![];
        while cursor < end && hits.len() < limit && !cancelled() {
            cursor += 1;
            let seed = match &self.pivot {
                Pivot::PrimaryPivot { families } => {
                    let seed = crate::search_backend::replay_primary_pivot_seed(families, cursor)
                        .map_err(failed)?;
                    let mut local = cursor - 1;
                    let f = families
                        .iter()
                        .find(|f| {
                            if local < f.pivot_state_count() {
                                true
                            } else {
                                local -= f.pivot_state_count();
                                false
                            }
                        })
                        .ok_or_else(|| failed("invalid family"))?;
                    let mut rng = Stream::new(seed);
                    let mut word = 0;
                    for _ in 0..f.params.promotion_draw_index {
                        word = rng.high_word();
                    }
                    if !f.promotion_u16_runs.iter().any(|a| a.contains(word as u16)) {
                        continue;
                    }
                    seed
                }
                Pivot::Natural { values } | Pivot::R4Primary { values, .. } => {
                    SearchBackend::replay_pivot_seed(values, &window, cursor).map_err(failed)?
                }
                _ => return Err(failed("incompatible installed pivot")),
            };
            if seed <= sc::DISPLAY_MASK && seed as u16 != 0 {
                hits.push(PivotMatch {
                    seed,
                    trial: cursor,
                });
            }
        }
        Ok((hits, cursor))
    }
}
impl SearchCollector for Scan {
    fn continuation_identity(&self) -> Option<&str> {
        self.continuation.as_deref()
    }

    fn native_unit_trials(&self) -> Option<u64> {
        Some(if self.fused.is_some() {
            pc3::WINDOW_TRIALS
        } else {
            65_536
        })
    }
    fn collect(
        &self,
        b: &BatchRequest<'_>,
        progress: &mut dyn FnMut(&IntersectionReport),
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<SearchBatch, CollectorError> {
        if let Some((device, plan)) = &self.fused {
            return self.collect_fused(device, plan, b, progress, cancelled);
        }
        let size = self.pivot.family_size();
        let start = b.start_after_trial.min(size);
        let end = start.saturating_add(b.max_trials_per_batch).min(size);
        let mut cursor = start;
        let limit = b.result_count.max(4096);
        let mut matches = vec![];
        let mut report = IntersectionReport {
            start_after_trial: start,
            inspected_through_trial: start,
            family_size: size,
            fixed_seed_count: 0,
            stages: vec![],
            complete_match_count: 0,
            exhausted_family: start == size,
        };
        while cursor < end && matches.len() < b.result_count && !cancelled() {
            let chunk = (end - cursor).min(self.pivot.max_chunk_trials());
            let page = self
                .backend
                .as_ref()
                .ok_or(NativeSearchError::Unavailable)
                .and_then(|backend| {
                    let _pin = backend.pin_policy(ExecutionPolicy::from_allow_cpu_fallback(
                        b.allow_cpu_fallback,
                    ))?;
                    let _preimage = backend.pin_preimage_policy(
                        crate::preimage::PreimagePolicy::from_allow_cpu_fallback(
                            b.allow_cpu_fallback,
                        ),
                    );
                    backend.collect_page(
                        &self.pivot,
                        &PageRequest::chunk(cursor, chunk, chunk, limit),
                        cancelled,
                    )
                });
            let (raw, next) = match page {
                Ok(page) => (page.matches, page.next_cursor),
                Err(
                    e
                    @ (NativeSearchError::Unavailable | NativeSearchError::PreimageUnavailable(_)),
                ) => {
                    if !b.allow_cpu_fallback {
                        return Err(CollectorError::unavailable(format!("{e:?}")));
                    }
                    self.cpu(cursor, cursor + chunk, limit, cancelled)?
                }
                Err(e) => return Err(failed(e)),
            };
            if next <= cursor {
                if cancelled() {
                    break;
                }
                return Err(failed("pivot page made no progress"));
            }
            cursor = next;
            let mut interrupted = false;
            for hit in raw {
                if cancelled() {
                    cursor = hit.trial - 1;
                    interrupted = true;
                    break;
                }
                report.fixed_seed_count += 1;
                let verified = self
                    .source
                    .materialize(b.query, hit.seed, hit.trial, None)?;
                if crate::jobs::accepts(b.query, &verified) {
                    matches.push(hit);
                    if matches.len() == b.result_count {
                        cursor = hit.trial;
                        break;
                    }
                }
            }
            report.inspected_through_trial = cursor;
            report.complete_match_count = matches.len() as u64;
            report.exhausted_family = cursor == size;
            progress(&report);
            if interrupted {
                break;
            }
        }
        Ok(SearchBatch {
            matches,
            next_start_after_trial: Some(cursor),
            intersection_report: Some(report),
            streamed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw_star(r: &Resources, effect: &CandidateEffect) -> bool {
        !matches!(effect.effect_id, 1 | u32::MAX)
            && effect.metadata & 0x0002_0000 == 0
            && r.effect(effect.effect_id as u16).unwrap()[32] & 8 != 0
    }

    fn check_r3_masterpieces(pc: &Installed, mut raw: Value) {
        raw["rarity"] = json!(3);
        // Gozu Tenno is an R5 Grace. Finishing an R3 scroll only reaches R4.
        assert!(pc
            .resolve(&mut SearchQuery::for_version(&raw, true).unwrap())
            .is_err());
        raw["masterpiece_grace_ids"] = json!([52840, 61162]);
        for revision in [1, 2] {
            raw["revision"] = json!(revision);
            let mut q = SearchQuery::for_version(&raw, true).unwrap();
            pc.resolve(&mut q).unwrap();
            let p = Profile::parse(&query_params(&q, 0)).unwrap();
            let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
            // Gate values 998 and 999 on draw 14 (ordinary) and 21 (shuffle).
            for (seed, grace) in [
                (805317065, Some(61162)),
                (805317807, None),
                (805311075, Some(52840)),
                (805435327, None),
            ] {
                let m = pc.materialize(&q, seed, 1).unwrap();
                let effects = &m.candidate.effects;
                assert_eq!(effects.len(), 4 + usize::from(grace.is_some()));
                assert_eq!(effects.get(4).map(|e| e.effect_id), grace.map(|_| 1));
                assert_eq!(m.payload["masterpiece_grace_id"], json!(grace));
                assert_eq!(crate::jobs::accepts(&q, &m), grace.is_some());
                if let Some(id) = grace {
                    let word = Stream::new(seed & sc::DISPLAY_MASK).high_word() as u16;
                    assert!(pivot.values().contains(&word));
                    let mut other = q.clone();
                    other.masterpiece_grace_ids.retain(|&v| v != id);
                    assert!(!crate::jobs::accepts(&other, &m));
                }
            }
        }
    }

    #[test]
    fn installed_masterpiece_graces() {
        let Some(game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .arg("installed_masterpiece_graces")
                .status()
                .unwrap()
                .success());
            return;
        }
        let pc = Installed::load("masterpiece test").unwrap();
        let mut raw = json!({
            "playthrough":5, "calamity_extra":true, "revision":2, "rarity":4, "level":200,
            "primary_effect_ids":[], "required_secondary_ids":[], "required_secondary_id_groups":[],
            "grace_effect_id":null, "masterpiece_grace_ids":[20120],
            "minimum_roll_percent_by_effect_id":[],
            "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
                "required_special_rule_keys":[],"required_special_rule_key_groups":[],
                "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}
        });
        check_r3_masterpieces(&pc, raw.clone());
        let mut q = SearchQuery::for_version(&raw, true).unwrap();
        pc.resolve(&mut q).unwrap();
        let p = Profile::parse(&query_params(&q, 0)).unwrap();
        let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
        assert_eq!(pivot.values().first(), Some(&59711));
        assert_eq!(pivot.values().last(), Some(&62623));
        // Without and with the shuffle, 998 succeeds and 999 fails.
        for (seed, hit) in [
            (805324277, true),
            (805306538, false),
            (805332271, true),
            (805318977, false),
        ] {
            let (_, data, transfer, _) = pc.compose(&query_params(&q, seed), None).unwrap();
            assert_eq!(data["stage_one_effects"][4]["effect_id"] == 1, hit);
            assert_eq!(data["stage_one_effects"], transfer["stage_one_effects"]);
            assert_eq!(
                data["effects"].as_array().unwrap().len(),
                if hit { 6 } else { 5 }
            );
            assert_eq!(data.get("masterpiece_upgrade").is_some(), hit);
        }
        let replay = |q: &SearchQuery, seed| pc.materialize(q, seed, 1).unwrap();
        // No swaps. The first clear shows ID 1. After Finishing Touches
        // and Revision, compare all seven slots to the observed R5 record.
        let (_, preview, transfer, _) = pc.compose(&query_params(&q, 1070826639), None).unwrap();
        let result = replay(&q, 1070826639);
        assert!(crate::jobs::accepts(&q, &result));
        assert_eq!(preview["effects"], result.payload["effects"]);
        assert_eq!(preview["effects"][4]["effect_id"], 1);
        assert_eq!(preview["effects"][2]["roll_percent"], 81);
        assert_eq!(preview["effects"][5]["effect_id"], 45955);
        assert_eq!(preview["effects"][5]["roll_percent"], 93);
        assert_eq!(transfer["stage_one_effects"].as_array().unwrap().len(), 5);
        let mut filtered = q.clone();
        filtered.required_secondary_ids = vec![45955];
        assert!(crate::jobs::accepts(
            &filtered,
            &replay(&filtered, 1070826639)
        ));
        filtered.required_secondary_ids = vec![56096];
        assert!(!crate::jobs::accepts(
            &filtered,
            &replay(&filtered, 1070826639)
        ));
        assert_eq!(transfer["stage_one_effects"][4]["effect_id"], 1);
        assert!(transfer.get("masterpiece_upgrade").is_none());
        let upgraded = &preview["masterpiece_upgrade"];
        assert_eq!(upgraded, &result.payload["masterpiece_upgrade"]);
        assert_eq!(upgraded["finishing_attempts"], 2);
        assert_eq!(upgraded["painting_attempts"], 1);
        assert_eq!(upgraded["painting_slot"], 6);
        let expected = [
            (46611, 95, 150),
            (20781, 97, 0),
            (64974, 92, 99),
            (40610, 91, 99),
            (45955, 93, 57),
            (56096, 96, 58),
            (20120, 0, 0),
        ];
        assert_eq!(
            upgraded["effects"].as_array().unwrap().len(),
            expected.len()
        );
        for (index, (id, roll, value)) in expected.into_iter().enumerate() {
            let e = &upgraded["effects"][index];
            assert_eq!(e["slot"], index + 1);
            assert_eq!(e["effect_id"], id);
            assert_eq!(e["roll_percent"], roll);
            assert_eq!(e["value"], value);
        }
        let delayed = replay(&q, 805324277);
        let later = &delayed.payload["masterpiece_upgrade"];
        assert_eq!(later["finishing_attempts"], 5);
        assert_eq!(later["painting_attempts"], 4);
        assert_eq!(later["effects"][5]["effect_id"], 55135);

        let yes = replay(&q, 957651848);
        let no = replay(&q, 805363025); // same R5 bucket, missed the R4 gate
        let other = replay(&q, 805324277); // ID 1 but a different future Grace
        assert_eq!(yes.payload["masterpiece_grace_id"], 20120);
        assert_eq!(yes.candidate.effects[4].effect_id, 1);
        assert!(crate::jobs::accepts(&q, &yes));
        assert!(no.payload.get("masterpiece_upgrade").is_none());
        assert!(!crate::jobs::accepts(&q, &no));
        assert!(!crate::jobs::accepts(&q, &other));
        q.grace_effect_ids = vec![32462];
        assert!(crate::jobs::accepts(&q, &yes));
        assert!(crate::jobs::accepts(&q, &no));
        q.masterpiece_grace_ids.clear();
        assert!(!crate::jobs::accepts(&q, &yes));
        raw["calamity_extra"] = json!(false);
        assert!(pc
            .resolve(&mut SearchQuery::for_version(&raw, true).unwrap())
            .is_err());
        raw["revision"] = json!(1);
        assert!(SearchQuery::for_version(&raw, true).is_err());
        q.revision = 1;
        let old = replay(&q, 957651848);
        assert_eq!(old.candidate.effects[4].effect_id, 32462);
        assert!(old.payload.get("masterpiece_grace_id").is_none());
    }

    #[test]
    fn installed_pivot_differential() {
        let Some(ref game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .args(["installed_pivot_differential", "--nocapture"])
                .status()
                .unwrap()
                .success());
            return;
        }
        let root = Path::new("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "test",
            Some(nioh3_data::PC30001_VERSION),
        ));
        let pc = source.pc().unwrap();
        let backend = SearchBackend::load(root, None).map(Arc::new);
        let available = backend.as_ref().is_some_and(|b| b.preimage().is_ok());
        let native_pivot = backend.as_ref().is_some_and(|b| {
            let caps = b.capabilities();
            caps.cuda_seed_acceleration || caps.directcompute_seed_acceleration
        });
        if !native_pivot {
            eprintln!("Skipped native Natural/R4Primary: no CUDA or DirectCompute seed backend");
        }
        let mut secondary_star = None;
        let mut rejected_before_first_star = None;
        for rarity in [4, 5, 3] {
            let mut q=SearchQuery::for_version(&json!({"playthrough":5,"calamity_extra":true,"revision":2,"rarity":rarity,"level":200,"primary_effect_ids":[],"required_secondary_ids":[],"required_secondary_id_groups":[],"grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],"auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],"required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}}),true).unwrap();
            pc.resolve(&mut q).unwrap();
            let p = Profile::parse(&query_params(&q, 0)).unwrap();
            let sample = pc.compose(&query_params(&q, 0x13579), Some(1)).unwrap().0;
            if rarity == 3 {
                q.required_secondary_ids = vec![sample.effects[1].effect_id];
            } else if rarity == 4 {
                // Use a witness from the first fixed window so the R4 test exercises
                // a positive star with both a named primary and a selected Grace.
                let natural = Pivot::Natural {
                    values: (0..=u16::MAX).collect(),
                };
                let window = PivotWindow {
                    start_index: 0,
                    stop_index: 4096,
                    draw_index: 1,
                    low16_stride: natural.low16_stride(),
                };
                let witness = (1..=window.stop_index)
                    .map(|trial| {
                        SearchBackend::replay_pivot_seed(natural.values(), &window, trial).unwrap()
                    })
                    .filter(|seed| *seed <= sc::DISPLAY_MASK && *seed as u16 != 0)
                    .map(|seed| pc.compose(&query_params(&q, seed), Some(1)).unwrap().0)
                    .find(|candidate| {
                        candidate.effects.iter().any(|e| raw_star(&pc.r, e))
                            && candidate
                                .effects
                                .iter()
                                .any(|e| e.metadata & 0x0002_0000 != 0)
                    })
                    .expect("R4 positive star witness");
                q.primary_effect_ids = vec![witness.effects[0].effect_id];
                q.grace_effect_ids = vec![
                    witness
                        .effects
                        .iter()
                        .find(|effect| effect.metadata & 0x0002_0000 != 0)
                        .unwrap()
                        .effect_id,
                ];
                q.effect_occurrences.push(crate::query::EffectOccurrence {
                    scope: crate::query::OccurrenceScope::Primary,
                    alternatives: vec![crate::query::EffectAlternative {
                        effect_id: witness.effects[0].effect_id,
                        minimum_roll_percent: 0,
                    }],
                });
                eprintln!(
                    "R4 starred preset with selected Grace: {:08x}",
                    witness.seed
                );
            } else {
                q.primary_effect_ids = vec![sample.effects[0].effect_id];
            }
            let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
            if rarity == 5 {
                assert!(matches!(
                    compile(&pc.r, p, &q, pc.map(p), false).unwrap(),
                    Pivot::Natural { .. }
                ));
            }
            assert!(
                matches!(
                    (rarity, &pivot),
                    (4, Pivot::R4Primary { .. })
                        | (5, Pivot::PrimaryPivot { .. })
                        | (3, Pivot::Natural { .. })
                ),
                "rarity {rarity}"
            );
            let scan = Scan {
                fused: None,
                continuation: None,
                backend: if (rarity == 5 && !available) || (rarity != 5 && !native_pivot) {
                    None
                } else {
                    backend.clone()
                },
                pivot,
                source: source.clone(),
            };
            let mut offsets = vec![0];
            if let Pivot::PrimaryPivot { families } = &scan.pivot {
                assert_eq!(families.len(), 2);
                offsets.push(families[0].pivot_state_count());
            }
            for offset in offsets {
                let end = offset + 4096;
                let window = PivotWindow {
                    start_index: 0,
                    stop_index: end,
                    draw_index: 1,
                    low16_stride: scan.pivot.low16_stride(),
                };
                let mut expected = vec![];
                let mut expected_starred = vec![];
                for trial in offset + 1..=end {
                    let seed = match &scan.pivot {
                        Pivot::PrimaryPivot { families } => {
                            crate::search_backend::replay_primary_pivot_seed(families, trial)
                                .unwrap()
                        }
                        Pivot::Natural { values } | Pivot::R4Primary { values, .. } => {
                            SearchBackend::replay_pivot_seed(values, &window, trial).unwrap()
                        }
                        _ => unreachable!(),
                    };
                    if seed > sc::DISPLAY_MASK || seed as u16 == 0 {
                        continue;
                    }
                    // A seed has exactly one promotion branch. Decide it from the forward
                    // RNG and rarity threshold, independently of the compiled intervals.
                    if rarity == 5 {
                        let mut rng = Stream::new(seed);
                        rng.high_word();
                        let promoted = index(rng.high_word(), 10000)
                            < generation::promotion(&pc.r, p.ctx).unwrap().1;
                        if promoted != (offset != 0) {
                            continue;
                        }
                    }
                    let c = pc.compose(&query_params(&q, seed), Some(trial)).unwrap().0;
                    // A matching R4 primary can carry a masterpiece instead of the selected Grace.
                    if !q.grace_effect_ids.is_empty()
                        && !c.effects.iter().any(|e| {
                            e.metadata & 0x0002_0000 != 0
                                && q.grace_effect_ids.contains(&e.effect_id)
                        })
                    {
                        continue;
                    }
                    if if rarity == 3 {
                        c.effects
                            .iter()
                            .any(|e| e.effect_id == q.required_secondary_ids[0])
                    } else {
                        c.effects[0].effect_id == q.primary_effect_ids[0]
                    } {
                        let hit = PivotMatch { seed, trial };
                        expected.push(hit);
                        let has_star = |e: &CandidateEffect| raw_star(&pc.r, e);
                        if c.effects.iter().any(has_star) {
                            expected_starred.push(hit);
                            if !has_star(&c.effects[0]) {
                                secondary_star.get_or_insert(seed);
                            }
                        }
                    }
                }
                let collect = |scan: &Scan, query: &SearchQuery, start, count| {
                    scan.collect(
                        &BatchRequest {
                            query,
                            level: 200,
                            result_count: count,
                            max_trials_per_batch: end - start,
                            start_after_trial: start,
                            allow_cpu_fallback: scan.backend.is_none(),
                        },
                        &mut |_| {},
                        &|| false,
                    )
                    .unwrap()
                };
                let batch = collect(&scan, &q, offset, if rarity == 3 { 100 } else { 4096 });
                eprintln!(
                    "rarity {rarity} native={} expected={} actual={}",
                    scan.backend.is_some(),
                    expected.len(),
                    batch.matches.len()
                );
                assert_eq!(batch.next_start_after_trial, Some(end));
                assert_eq!(batch.matches, expected);
                assert!(!expected.is_empty());
                if rarity == 3 {
                    let first = collect(&scan, &q, 0, 1);
                    let cursor = first.next_start_after_trial.unwrap();
                    assert_eq!(cursor, expected[0].trial);
                    let rest = collect(&scan, &q, cursor, 100);
                    assert_eq!(rest.next_start_after_trial, Some(end));
                    assert_eq!(rest.matches, expected[1..]);
                }
                let mut starred = q.clone();
                starred.require_star_effect = true;
                let cpu = Scan {
                    fused: None,
                    continuation: None,
                    backend: None,
                    pivot: compile(&pc.r, p, &starred, pc.map(p), true).unwrap(),
                    source: source.clone(),
                };
                let baseline_cpu = collect(&cpu, &q, offset, 4096);
                assert_eq!(baseline_cpu.matches, expected);
                let full = collect(&cpu, &starred, offset, 4096);
                if rarity == 4 {
                    assert!(!full.matches.is_empty(), "R4 with named primary and Grace");
                }
                assert_eq!(full.matches, expected_starred);
                assert_eq!(full.next_start_after_trial, Some(end));
                if scan.backend.is_some() {
                    let native = collect(&scan, &starred, offset, 4096);
                    assert_eq!(native.matches, full.matches);
                    assert_eq!(native.next_start_after_trial, full.next_start_after_trial);
                }
                if let Some(first_hit) = expected_starred.first() {
                    let first = collect(&cpu, &starred, offset, 1);
                    assert_eq!(first.matches, expected_starred[..1]);
                    assert_eq!(first.next_start_after_trial, Some(first_hit.trial));
                    assert_eq!(first.intersection_report.unwrap().complete_match_count, 1);
                    let rest = collect(&cpu, &starred, first_hit.trial, 4096);
                    assert_eq!(rest.matches, expected_starred[1..]);
                    assert_eq!(rest.next_start_after_trial, Some(end));
                    let unique = full
                        .matches
                        .iter()
                        .map(|hit| hit.seed)
                        .collect::<std::collections::BTreeSet<_>>();
                    assert_eq!(unique.len(), full.matches.len());
                    if expected[0].trial < first_hit.trial {
                        rejected_before_first_star
                            .get_or_insert((expected[0].seed, first_hit.seed));
                    }
                }
                eprintln!("PC3 star differential R{rarity}, offset {offset}: {} of {} accepted, native={}",
                    expected_starred.len(), expected.len(), scan.backend.is_some());
            }
        }
        eprintln!(
            "Unstarred primary with secondary star: {:08x}",
            secondary_star.unwrap()
        );
        eprintln!(
            "Rejected hit before first star: {:?}",
            rejected_before_first_star.unwrap()
        );
        if !available {
            eprintln!("Skipped native PrimaryPivot: installed effect-preimage backend unavailable");
        }
    }

    #[test]
    fn candidate_backends_prefers_direct_compute_on_auto() {
        use pc3::Backend::{Cuda, DirectCompute};
        assert_eq!(
            candidate_backends(SeedBackendPreference::Auto),
            &[DirectCompute, Cuda]
        );
        assert_eq!(candidate_backends(SeedBackendPreference::Cuda), &[Cuda]);
        assert_eq!(
            candidate_backends(SeedBackendPreference::DirectCompute),
            &[DirectCompute]
        );
    }
}
