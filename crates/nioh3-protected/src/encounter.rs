//! Resolve a temporary challenge entirely from the approved installed tables.
//! No role, timing, spawn, position or address is accepted from the renderer.
use crate::error::HostError;
use crate::pc30001::{long, word};
use nioh3_pc30001::{resources::EnemyDatabase, Resources, Revision};
use nioh3_runtime::mutation::trampoline::encounter::{Encounter, Occupant, Wave};
use serde_json::Value;

fn invalid() -> HostError {
    HostError::coded(
        "SCROLL_ENCOUNTER_INVALID",
        "Invalid temporary encounter or unavailable installed enemy",
    )
}

pub(crate) fn admit(profile: &Value) -> Result<(), HostError> {
    if profile.get("terrain_value").is_some_and(|v| !v.is_null()) {
        return Err(HostError::coded(
            "SCROLL_TERRAIN_LOCKED",
            "Temporary encounters keep the original terrain",
        ));
    }
    if let Some(encounter) = profile.get("encounter") {
        if !profile["enemy_keys"].as_array().is_some_and(Vec::is_empty)
            || profile
                .get("revision")
                .is_some_and(|r| r != &encounter["revision"])
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn byte(v: &Value) -> Result<u8, HostError> {
    v.as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(invalid)
}

pub(crate) fn resolve(r: &Resources, seed: u32, request: &Value) -> Result<Encounter, HostError> {
    if !r.exact_tables_match || request["version"] != 1 {
        return Err(invalid());
    }
    let revision = byte(&request["revision"])?;
    let rev = Revision::read(revision).map_err(|_| invalid())?;
    let difficulty = byte(&request["difficulty"])?;
    let (mode, terrain) = r
        .scroll_math
        .mode_terrain(rev, difficulty, seed)
        .map_err(|_| invalid())?;
    let recommended = request
        .get("recommended_level")
        .map(|v| {
            v.as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(invalid)
        })
        .transpose()?;
    let flag_option = |field: &str| match request.get(field) {
        None => Ok(false),
        Some(Value::Bool(enabled)) if request.get("waves").is_some() => Ok(*enabled),
        _ => Err(invalid()),
    };
    let wraith = flag_option("all_wraith")?;
    let skip_wait = flag_option("skip_wait")?;
    let spawn_interval = match request.get("spawn_interval") {
        None => 0,
        Some(value) if request.get("waves").is_some() => value
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(invalid)?,
        _ => return Err(invalid()),
    };
    let waves = request
        .get("waves")
        .map(|v| {
            let selector = r
                .selector_headers
                .rows()
                .iter()
                .find(|row| row[16] == mode)
                .ok_or_else(invalid)?;
            let mut result = Vec::new();
            let mut delay = 0.0;
            for (i, wave) in v.as_array().ok_or_else(invalid)?.iter().enumerate() {
                // Native group metadata comes from the final occupant with an aux row.
                // -1/clear is the game's own initial state when no such row exists.
                let mut payload = u32::MAX;
                let mut flag = 0;
                let mut enemies = Vec::new();
                let mut previous_role = 0;
                for id in wave.as_array().ok_or_else(invalid)? {
                    let key = id
                        .as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .filter(|&n| n != 0)
                        .ok_or_else(invalid)?;
                    let actor = r.enemy(EnemyDatabase::Alternate, key).ok_or_else(invalid)?;
                    if long(actor, 160) == 0 {
                        return Err(invalid());
                    }
                    let source = r
                        .roster(rev)
                        .iter()
                        .chain(r.roster_expanded.rows())
                        .chain(r.roster_original.rows())
                        .find(|row| long(*row, 4) == key);
                    // A database-only actor occupies an ordinary base slot. Its database
                    // type is not a scroll role and must never index the position mask.
                    let role = match source {
                        Some(row) => {
                            if let Some(aux) =
                                r.aux.rows().iter().find(|a| word(*a, 4) == word(row, 12))
                            {
                                payload = long(aux, 0);
                                flag = aux[6] & 1;
                            }
                            row[21]
                        }
                        None => 0,
                    };
                    if role > 5 {
                        return Err(invalid());
                    }
                    // Prefer an unused native position. A full first wave has only
                    // three eligible points, so reuse the least occupied point.
                    let position = r
                        .positions(rev)
                        .iter()
                        .filter(|p| {
                            p[2] == terrain
                                && p[3] != 0
                                && (i > 0 || word(*p, 4) & 1 == 0)
                                && word(*p, 0) & 1 != 0
                        })
                        .min_by_key(|p| {
                            (
                                enemies
                                    .iter()
                                    .filter(|e: &&Occupant| e.position == p[3])
                                    .count(),
                                word(*p, 0) & (1 << role) == 0,
                                p[3],
                            )
                        })
                        .map(|p| p[3])
                        .ok_or_else(invalid)?;
                    enemies.push(Occupant {
                        key,
                        role,
                        position,
                        wraith,
                    });
                    if previous_role < 4 {
                        previous_role = role;
                    }
                }
                let field = selector
                    .get(4 + i * 2..6 + i * 2)
                    .filter(|_| i < 5)
                    .ok_or_else(invalid)?;
                result.push(Wave {
                    enemies,
                    selector: word(field, 0),
                    delay: if skip_wait { 0.0 } else { delay },
                    spawn_interval,
                    payload,
                    flag,
                });
                delay = r
                    .param(match previous_role {
                        5 => 0xd13d,
                        4 => 0x2914,
                        _ => 0xb042,
                    })
                    .map_err(|_| invalid())?;
            }
            Ok::<_, HostError>(result)
        })
        .transpose()?;
    Ok(Encounter {
        seed,
        revision,
        difficulty,
        mode,
        terrain,
        waves,
        recommended,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use nioh3_runtime::{
        mutation::{FakeMemoryFactory, OverrideSession, FAKE_MODULE_BASE},
        profile::NativeRuntimeProfile,
    };
    use serde_json::json;

    const SITE: u64 = FAKE_MODULE_BASE + 0x24c0af1;
    const CALL: [u8; 5] = [0xe8, 0x4a, 0x4f, 0x98, 0xff];
    const RANK_SITE: u64 = FAKE_MODULE_BASE + 0xdd3dcf;
    const STORE: [u8; 5] = [0x41, 0x0f, 0x29, 0x72, 0x60];
    const TOKUGAWA: u32 = 0x41a50;
    const SHUTEN: u32 = 0xb68fa;
    const EXTRA: u32 = 0x65c66;

    #[test]
    fn terrain_and_mixed_profiles_fail_before_session_admission() {
        assert_eq!(
            admit(&json!({"terrain_value":0})).unwrap_err().code,
            Some("SCROLL_TERRAIN_LOCKED")
        );
        let mut p = json!({"terrain_value":null,"enemy_keys":[],"encounter":{"revision":2}});
        assert!(admit(&p).is_ok());
        p["revision"] = json!(1);
        assert!(admit(&p).is_err());
        p["revision"] = json!(2);
        p["enemy_keys"] = json!([TOKUGAWA]);
        assert!(admit(&p).is_err());
    }

    fn profile() -> NativeRuntimeProfile {
        NativeRuntimeProfile::from_research_profile_json(include_str!(
            "../../../data/game_versions/pc_v3_01_01.json"
        ))
        .unwrap()
    }

    // Optional private input for the bounded native replay. This fixture is
    // generated only in tests. No user save, game process or game code is read.
    fn replay_fixture(name: &str, plan: Encounter) {
        let factory = FakeMemoryFactory::new();
        let state = factory.state.clone();
        state.borrow_mut().seed(SITE, &CALL);
        state.borrow_mut().seed(RANK_SITE, &STORE);
        let rank_factory = FakeMemoryFactory {
            state: state.clone(),
            faults: factory.faults.clone(),
        };
        let mut rank = OverrideSession::mission_rank(&plan, 4242, profile(), rank_factory).unwrap();
        assert_eq!(rank.is_some(), plan.recommended.is_some_and(|v| v > 2350));
        if let Some(r) = rank.as_mut() {
            r.start().unwrap();
        }
        let mut session =
            OverrideSession::encounter(plan.clone(), 4242, profile(), factory).unwrap();
        session.start().unwrap();
        assert_eq!(session.hook_address(), SITE);
        if let Some(dir) = std::env::var_os("NIOH3_ENCOUNTER_EVIDENCE") {
            let code = |s: &OverrideSession<FakeMemoryFactory>| {
                state
                    .borrow()
                    .writes
                    .iter()
                    .find(|w| w.0 == s.allocation())
                    .unwrap()
                    .1
                    .clone()
            };
            let fixture = json!({
                "rank":rank.as_ref().map(|r|json!({"allocation":r.allocation(),"code":code(r),"patch":r.patch().unwrap()})),
                "name":name,"site":SITE,"patch":session.patch().unwrap(),"allocation":session.allocation(),
                "counter":session.counter_address(),"code":code(&session),
                "seed":plan.seed,"difficulty":plan.difficulty,"mode":plan.mode,"revision":plan.revision,"terrain":plan.terrain,
                "level":plan.recommended,
                "interval":plan.waves.as_ref().map_or(0,|w|w[0].spawn_interval),
                "delays":plan.waves.as_ref().map(|ws|ws.iter().map(|w|w.delay).collect::<Vec<_>>()),
                "all_wraith":plan.waves.iter().flatten().flat_map(|w|&w.enemies).any(|e|e.wraith),
                "waves":plan.waves.as_ref().map(|ws|ws.iter().map(|w|w.enemies.iter().map(|e|e.key).collect::<Vec<_>>()).collect::<Vec<_>>()),
            });
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("mission-{name}.json")),
                fixture.to_string(),
            )
            .unwrap();
        }
        session.stop().unwrap();
        if let Some(r) = rank.as_mut() {
            r.stop().unwrap();
        }
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);
    }

    #[test]
    fn grouped_encounter_rolls_back_rank_and_keeps_ambiguous_ownership() {
        use nioh3_runtime::mutation::RuntimeMutationHost;
        let factory = FakeMemoryFactory::new();
        let state = factory.state.clone();
        let plan = Encounter {
            seed: 77,
            revision: 2,
            difficulty: 4,
            mode: 125,
            terrain: 121,
            waves: Some(vec![
                Wave {
                    enemies: vec![
                        Occupant {
                            key: 7,
                            role: 5,
                            position: 1,
                            wraith: false
                        };
                        5
                    ],
                    selector: 0,
                    payload: u32::MAX,
                    delay: 0.0,
                    spawn_interval: 0,
                    flag: 0,
                };
                5
            ]),
            recommended: Some(3000),
        };
        let sessions = || {
            let memory = || FakeMemoryFactory {
                state: state.clone(),
                faults: factory.faults.clone(),
            };
            vec![
                OverrideSession::mission_rank(&plan, 4242, profile(), memory())
                    .unwrap()
                    .unwrap(),
                OverrideSession::encounter(plan.clone(), 4242, profile(), memory()).unwrap(),
            ]
        };
        let mut host = RuntimeMutationHost::new();
        state.borrow_mut().seed(RANK_SITE, &STORE);
        state.borrow_mut().seed(SITE, &[0; 5]);
        assert!(host.start_override(sessions()).is_err());
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert_eq!(state.borrow().bytes(SITE, 5), [0; 5]);
        assert!(host.safe_to_shutdown());

        state.borrow_mut().seed(SITE, &CALL);
        let status = host.start_override(sessions()).unwrap();
        assert_eq!(status.override_state, "armed_no_hit");
        assert!(!status.safe_to_shutdown);
        assert!(host.start_override(sessions()).is_err());
        let owned = state.borrow().bytes(SITE, 5);
        state.borrow_mut().seed(SITE, &[7; 5]);
        assert!(host.stop_override().is_err());
        assert_eq!(state.borrow().bytes(SITE, 5), [7; 5]);
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert!(!host.safe_to_shutdown());
        state.borrow_mut().seed(SITE, &owned);
        assert!(host.stop_override().unwrap().safe_to_shutdown);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);

        let mut invalid_plan = plan.clone();
        invalid_plan.waves.as_mut().unwrap()[0].spawn_interval = 1;
        assert!(OverrideSession::encounter(invalid_plan, 4242, profile(), factory).is_err());
    }

    // When the private browser receipt is supplied, run its exact profiles
    // through the real request validator and resolver before native replay.
    #[test]
    fn installed_encounter_editor_receipt() {
        let Some(path) = std::env::var_os("NIOH3_ENCOUNTER_EDITOR_PROFILES") else {
            return;
        };
        let exe = crate::pc30001_test_input::game().unwrap();
        let r = Resources::load(&exe).unwrap();
        let mut contract = crate::Contract::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )
        .unwrap();
        contract.enable_pc30001().unwrap();
        let receipt: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let profiles = receipt["profiles"].as_array().unwrap();
        let cases = [
            "editor-fill",
            "editor-mix",
            "editor-shuffle",
            "editor-level",
        ];
        assert_eq!(profiles.len(), cases.len());
        for (name, profile) in cases.into_iter().zip(profiles) {
            let request = json!({"protocol":1,"id":name,"method":"runtime.start_override",
                              "params":{"profile":profile}});
            assert!(contract.request_valid(&request));
            admit(profile).unwrap();
            assert_eq!(profile["seed"], receipt["seed"]);
            assert_eq!(profile["enemy_keys"], json!([]));
            assert!(
                profile["terrain_value"].is_null()
                    && profile["special_rule_keys"].is_null()
                    && profile["challenge_capacity"].is_null()
            );
            let seed = u32::try_from(profile["seed"].as_u64().unwrap()).unwrap();
            let plan = resolve(&r, seed, &profile["encounter"]).unwrap();
            assert_eq!(receipt["terrain"], plan.terrain);
            assert_eq!(receipt["mode"], plan.mode);
            if name == "editor-level" {
                assert!(plan.waves.is_none());
                assert_eq!(plan.recommended, Some(2351));
            } else {
                let waves = plan.waves.as_deref().unwrap();
                assert_eq!(waves.len(), 5);
                assert!(waves.iter().all(|w| w.enemies.len() == 5));
                for (index, wave) in waves.iter().enumerate() {
                    assert_eq!(
                        profile["encounter"]["waves"][index],
                        json!(wave.enemies.iter().map(|e| e.key).collect::<Vec<_>>())
                    );
                    assert!(wave
                        .enemies
                        .iter()
                        .all(|e| e.wraith && [TOKUGAWA, SHUTEN, EXTRA].contains(&e.key)));
                }
                assert_eq!(plan.recommended, Some(3950));
            }
            replay_fixture(name, plan);
        }
    }

    #[test]
    fn installed_encounter_projects_every_named_actor_without_changing_the_search_pool() {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return;
        };
        let r = Resources::load(&exe).unwrap();
        let catalog = nioh3_pc30001::Catalog::load(&exe, nioh3_pc30001::Locale::Chinese).unwrap();
        let keys = catalog
            .enemy_names
            .keys()
            .chain(catalog.encounter_extras.keys())
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), 1095);
        let named: std::collections::BTreeSet<u32> = r
            .enemy_db
            .rows()
            .iter()
            .filter(|a| long(*a, 160) != 0 && long(*a, 100) != 0)
            .map(|a| long(a, 100))
            .collect();
        assert_eq!(
            keys.iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            named
        );
        for revision in [1, 2] {
            for difficulty in 1..=4 {
                for (n, batch) in keys.chunks(25).enumerate() {
                    let waves = batch.chunks(5).collect::<Vec<_>>();
                    let req = json!({"version":1,"revision":revision,"difficulty":difficulty,"waves":waves});
                    let plan = resolve(&r, 0xdeb1_0ade + n as u32, &req).unwrap();
                    let rows = plan.waves.as_deref().unwrap();
                    assert_eq!(rows.len(), waves.len());
                    for (actual, expected) in rows.iter().zip(waves) {
                        assert_eq!(actual.enemies.len(), expected.len());
                        for (enemy, &key) in actual.enemies.iter().zip(expected) {
                            assert_eq!(enemy.key, key);
                            assert_eq!(
                                enemy.role,
                                catalog.encounter_roles.get(&key).copied().unwrap_or(0)
                            );
                        }
                    }
                    OverrideSession::encounter(plan, 4242, profile(), FakeMemoryFactory::new())
                        .unwrap();
                }
            }
        }
        assert_eq!(catalog.enemies.len(), 550);
        assert!(!catalog.enemy_names.contains_key(&EXTRA));
    }

    #[test]
    fn installed_encounter_runs_through_the_real_session_with_disposable_memory() {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return;
        };
        let r = Resources::load(&exe).unwrap();
        assert!(r.exact_tables_match);
        for key in [TOKUGAWA, SHUTEN, EXTRA, 0x1046e] {
            let row = r.enemy(EnemyDatabase::Alternate, key).unwrap();
            assert_eq!(long(row, 116) & 0x4000, 0);
        }
        if let Some(dir) = std::env::var_os("NIOH3_ENCOUNTER_EVIDENCE") {
            // The private replay checks this installed table against its pinned digest.
            let mut table = vec![0, 34, 4, 32, 43, 0, 0, 0];
            table.extend_from_slice(r.rank_curve.raw());
            std::fs::write(
                std::path::PathBuf::from(dir).join("rank.private.bin"),
                table,
            )
            .unwrap();
        }
        let seed = 0xdeb1_0ade;
        let mut req = json!({"version":1,"revision":2,"difficulty":4,"waves":vec![vec![TOKUGAWA;5];5],"recommended_level":3950});
        let plan = resolve(&r, seed, &req).unwrap();
        let waves = plan.waves.as_ref().unwrap();
        assert_eq!(waves.len(), 5);
        assert_eq!(waves[0].delay, 0.0);
        assert_eq!(waves[1].delay, 600.0);
        assert!(waves
            .iter()
            .all(|w| w.enemies.len() == 5
                && w.enemies.iter().all(|e| e.role == 5 && e.key == TOKUGAWA)));
        assert!(waves[0]
            .enemies
            .iter()
            .all(|e| (1..=3).contains(&e.position)));
        assert!(waves.iter().flat_map(|w| &w.enemies).all(|e| !e.wraith));
        replay_fixture("tokugawa", plan.clone());
        req["all_wraith"] = json!(true);
        let wraith = resolve(&r, seed, &req).unwrap();
        assert!(wraith
            .waves
            .iter()
            .flatten()
            .flat_map(|w| &w.enemies)
            .all(|e| e.wraith));
        replay_fixture("wraith", wraith);
        req.as_object_mut().unwrap().remove("all_wraith");
        req["skip_wait"] = json!(true);
        for (interval, name) in [(60, "stagger"), (180, "reinforcements")] {
            req["spawn_interval"] = json!(interval);
            let stagger = resolve(&r, seed, &req).unwrap();
            assert!(stagger
                .waves
                .as_ref()
                .unwrap()
                .iter()
                .all(|w| w.spawn_interval == interval && w.delay == 0.0));
            replay_fixture(name, stagger);
        }
        req.as_object_mut().unwrap().remove("skip_wait");
        req.as_object_mut().unwrap().remove("spawn_interval");
        let mut wrong = profile();
        wrong.display_version = String::from("PC v3.00.02");
        assert!(
            OverrideSession::encounter(plan.clone(), 4242, wrong, FakeMemoryFactory::new())
                .is_err()
        );
        let factory = FakeMemoryFactory::new();
        let state = factory.state.clone();
        state.borrow_mut().seed(SITE, &[0; 5]);
        let mut session = OverrideSession::encounter(plan, 4242, profile(), factory).unwrap();
        assert!(session.start().is_err());
        assert!(state.borrow().writes.is_empty());
        assert!(state.borrow().allocated.is_empty());

        req.as_object_mut().unwrap().remove("recommended_level");
        req["revision"] = json!(1);
        req["difficulty"] = json!(1);
        req["waves"] = json!([[SHUTEN, EXTRA, TOKUGAWA], [EXTRA], [TOKUGAWA, SHUTEN]]);
        let mixed = resolve(&r, seed, &req).unwrap();
        let first = &mixed.waves.as_ref().unwrap()[0].enemies;
        assert_eq!((first[0].role, first[1].role, first[2].role), (5, 0, 5));
        replay_fixture("mixed", mixed);
        req["waves"] = json!([[u32::MAX]]);
        assert!(resolve(&r, seed, &req).is_err());
        for bad in [
            json!([]),
            json!([[]]),
            json!(vec![vec![TOKUGAWA]; 6]),
            json!([vec![TOKUGAWA; 6]]),
        ] {
            req["waves"] = bad;
            assert!(resolve(&r, seed, &req)
                .and_then(|p| OverrideSession::encounter(
                    p,
                    4242,
                    profile(),
                    FakeMemoryFactory::new()
                )
                .map_err(|_| invalid()))
                .is_err());
        }
        req.as_object_mut().unwrap().remove("waves");
        for bad in [2349, 3951] {
            req["recommended_level"] = json!(bad);
            assert!(OverrideSession::encounter(
                resolve(&r, seed, &req).unwrap(),
                4242,
                profile(),
                FakeMemoryFactory::new()
            )
            .is_err());
        }
        for (level, name) in [(2350, "terminal"), (2351, "above"), (3000, "level")] {
            req["recommended_level"] = json!(level);
            let rank = resolve(&r, seed, &req).unwrap();
            assert!(rank.waves.is_none());
            replay_fixture(name, rank);
        }
    }
}
