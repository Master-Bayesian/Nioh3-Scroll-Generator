//! Resolve a temporary challenge entirely from the approved installed tables.
//! No role, timing, spawn, position or address is accepted from the renderer.
use crate::error::HostError;
use crate::pc30001::{long, word};
use nioh3_pc30001::{resources::EnemyDatabase, Resources, Revision};
use nioh3_runtime::mutation::trampoline::encounter::{
    self, Encounter, Growth, Occupant, Wave, RANK_OFFSET,
};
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

// The native display curve has gaps and plateaus below 750. Pick the first
// raw value reaching the request. Above 750 keep the exact unit slope.
fn combat_rank(r: &Resources, level: u32) -> Result<u32, HostError> {
    if level >= 750 {
        return level.checked_add(RANK_OFFSET).ok_or_else(invalid);
    }
    (1..=1000)
        .find(|raw| r.scroll_math.displayed(*raw) >= level as i32)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(invalid)
}

pub(crate) fn verify_growth_table() -> Result<(), HostError> {
    let exe = std::env::var_os("NIOH3_PC30001_EXECUTABLE").ok_or_else(invalid)?;
    nioh3_pc30001::resources::combat_growth(std::path::Path::new(&exe))
        .map(|_| ())
        .map_err(|_| {
            HostError::coded(
                "SCROLL_ENCOUNTER_UNSUPPORTED",
                "Unsupported combat growth table",
            )
        })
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
    let growth = match request.get("growth") {
        None => Growth::Native,
        Some(v) if request.get("enemy_levels").is_some() => match v.as_str() {
            Some("native") => Growth::Native,
            Some("full") => Growth::Full,
            _ => return Err(invalid()),
        },
        _ => return Err(invalid()),
    };
    let mut ranks = if let Some(levels) = request.get("enemy_levels") {
        let rows = levels.as_array().ok_or_else(invalid)?;
        let limit = encounter::schema();
        let bounds = &limit["properties"]["enemy_levels"]["items"];
        let levels = bounds["minimum"].as_u64().ok_or_else(invalid)?
            ..=bounds["maximum"].as_u64().ok_or_else(invalid)?;
        if request.get("waves").is_none() || rows.iter().all(Value::is_null) {
            return Err(invalid());
        }
        let resolved = rows
            .iter()
            .map(|v| {
                if v.is_null() {
                    return Ok(None);
                }
                let value = v
                    .as_u64()
                    .filter(|v| levels.contains(v))
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(invalid)?;
                combat_rank(r, value).map(Some)
            })
            .collect::<Result<Vec<_>, HostError>>()?;
        Some(resolved.into_iter())
    } else {
        None
    };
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
                        combat_rank: match &mut ranks {
                            Some(values) => values.next().ok_or_else(invalid)?,
                            None => None,
                        },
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
    if ranks.is_some_and(|mut remaining| remaining.next().is_some()) {
        return Err(invalid());
    }
    let plan = Encounter {
        seed,
        revision,
        difficulty,
        mode,
        terrain,
        waves,
        recommended,
        growth,
    };
    if growth == Growth::Full && !plan.full_growth() {
        return Err(invalid());
    }
    Ok(plan)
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
    const SPAWN_SITE: u64 = FAKE_MODULE_BASE + 0x1e2a5bb;
    const SPAWN_CALL: [u8; 5] = [0xe8, 0xd0, 0xb1, 0x8c, 0xfe];
    const GROWTH_SITE: u64 = FAKE_MODULE_BASE + 0x315cb1;
    const GROWTH_LOAD: [u8; 5] = [0x8b, 0xce, 0x41, 0x8b, 0xf8];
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
        state.borrow_mut().seed(SPAWN_SITE, &SPAWN_CALL);
        let memory = || FakeMemoryFactory {
            state: state.clone(),
            faults: factory.faults.clone(),
        };
        let rank = OverrideSession::mission_rank(&plan, 4242, profile(), memory()).unwrap();
        let spawn = OverrideSession::combatant(&plan, 4242, profile(), memory()).unwrap();
        assert_eq!(rank.is_some(), plan.recommended.is_some_and(|v| v > 2350));
        state.borrow_mut().seed(GROWTH_SITE, &GROWTH_LOAD);
        let ranks = plan
            .waves
            .iter()
            .flatten()
            .flat_map(|w| w.enemies.iter().map(|e| e.combat_rank))
            .collect::<Vec<_>>();
        assert_eq!(spawn.is_some(), ranks.iter().any(Option::is_some));
        let mut sessions = Vec::new();
        sessions.extend(rank);
        sessions.extend(spawn);
        if plan.full_growth() {
            sessions.push(OverrideSession::growth(&plan, 4242, profile(), memory()).unwrap());
        }
        sessions.push(OverrideSession::encounter(plan.clone(), 4242, profile(), factory).unwrap());
        use nioh3_runtime::mutation::{OverrideGroup, SessionSite};
        let mut group = OverrideGroup::new(sessions);
        group.start().unwrap();
        let rank = group
            .sessions()
            .iter()
            .find(|s| s.site() == SessionSite::MissionRank);
        let spawn = group
            .sessions()
            .iter()
            .find(|s| s.site() == SessionSite::MissionCombatant);
        let growth = group
            .sessions()
            .iter()
            .find(|s| s.site() == SessionSite::MissionGrowth);
        let session = group.sessions().last().unwrap();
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
                "combatant":spawn.map(|s|json!({"allocation":s.allocation(),"code":code(s),"patch":s.patch().unwrap(),"binding":s.counter_address(),"gate":state.borrow().bytes(s.counter_address()-8,8)})),
                "growth":growth.map(|s|json!({"allocation":s.allocation(),"code":code(s),"patch":s.patch().unwrap()})),
                "actor_ranks":ranks,
                "rank":rank.map(|r|json!({"allocation":r.allocation(),"code":code(r),"patch":r.patch().unwrap()})),
                "name":name,"site":SITE,"patch":session.patch().unwrap(),"allocation":session.allocation(),
                "counter":session.counter_address(),"code":code(session),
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
        if let Some(spawn) = spawn {
            state
                .borrow_mut()
                .seed(spawn.counter_address(), &0x5678u64.to_le_bytes());
            assert_eq!(group.hit_count().unwrap(), 0);
        }
        group.stop().unwrap();
        assert_eq!(state.borrow().bytes(GROWTH_SITE, 5), GROWTH_LOAD);
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);
    }

    fn full_growth_plan() -> Encounter {
        Encounter {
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
                            combat_rank: Some(300250),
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
            growth: Growth::Full,
        }
    }

    fn full_growth_sessions(
        plan: &Encounter,
        factory: &FakeMemoryFactory,
    ) -> Vec<OverrideSession<FakeMemoryFactory>> {
        let memory = || FakeMemoryFactory {
            state: factory.state.clone(),
            faults: factory.faults.clone(),
        };
        vec![
            OverrideSession::mission_rank(plan, 4242, profile(), memory())
                .unwrap()
                .unwrap(),
            OverrideSession::combatant(plan, 4242, profile(), memory())
                .unwrap()
                .unwrap(),
            OverrideSession::growth(plan, 4242, profile(), memory()).unwrap(),
            OverrideSession::encounter(plan.clone(), 4242, profile(), memory()).unwrap(),
        ]
    }

    fn readback_failure(sites: usize) -> FakeMemoryFactory {
        use nioh3_runtime::mutation::Faults;
        // Two reads and two data writes per site, plus one of each for
        // enabling the shared switch. Fail that site's patch readback,
        // then the group's first write to close the switch.
        let factory = FakeMemoryFactory::with_faults(Faults {
            fail_read_call: Some(2 * sites + 1),
            fail_write_call: Some(2 * sites + 2),
            ..Faults::default()
        });
        {
            let mut state = factory.state.borrow_mut();
            state.seed(RANK_SITE, &STORE);
            state.seed(SPAWN_SITE, &SPAWN_CALL);
            state.seed(GROWTH_SITE, &GROWTH_LOAD);
            state.seed(SITE, &CALL);
        }
        factory
    }

    #[test]
    fn unverified_install_keeps_every_site_until_the_shared_switch_closes() {
        use nioh3_runtime::mutation::RuntimeMutationHost;
        let plan = full_growth_plan();
        for (sites, last) in [(4, SITE), (3, GROWTH_SITE), (2, SPAWN_SITE)] {
            let factory = readback_failure(sites);
            let mut host = RuntimeMutationHost::new();
            let error = host
                .start_override(full_growth_sessions(&plan, &factory))
                .unwrap_err();
            assert!(matches!(
                error,
                nioh3_runtime::error::RuntimeError::MemoryRead { address, .. } if address == last
            ));
            let status = host.status();
            assert_eq!(status.override_state, "unknown");
            assert!(!status.safe_to_shutdown);
            let gate = factory.state.borrow().allocated[1] + 4080;
            {
                let state = factory.state.borrow();
                assert_eq!(state.bytes(gate, 8), 1u64.to_le_bytes());
                assert_eq!(state.code_writes.len(), sites);
                assert_eq!(state.closed, 0);
                assert_eq!(state.code_writes.last().unwrap().0, last);
                for (site, patch) in &state.code_writes {
                    assert_eq!(state.bytes(*site, 5), *patch);
                }
            }
            assert!(host
                .start_override(full_growth_sessions(&plan, &factory))
                .is_err());
            assert!(host.stop_override().unwrap().safe_to_shutdown);
            let state = factory.state.borrow();
            assert_eq!(state.closed, sites);
            assert_eq!(state.bytes(gate, 8), 0u64.to_le_bytes());
            assert_eq!(state.bytes(SITE, 5), CALL);
            assert_eq!(state.bytes(GROWTH_SITE, 5), GROWTH_LOAD);
            assert_eq!(state.bytes(SPAWN_SITE, 5), SPAWN_CALL);
            assert_eq!(state.bytes(RANK_SITE, 5), STORE);
            let written: Vec<_> = state.code_writes.iter().map(|(site, _)| *site).collect();
            assert_eq!(written.len(), 2 * sites);
            assert!(written[..sites].iter().rev().eq(written[sites..].iter()));
        }
    }

    #[test]
    fn unverified_group_cannot_reenter_start_or_report_hits_before_recovery() {
        use nioh3_runtime::mutation::OverrideGroup;
        let factory = readback_failure(4);
        let mut group = OverrideGroup::new(full_growth_sessions(&full_growth_plan(), &factory));
        assert!(group.start().is_err());
        assert!(group.hit_count().is_err());
        assert!(group.start().is_err());
        assert_eq!(factory.state.borrow().code_writes.len(), 4);
        assert!(group.stop().is_err());
        assert!(group.start().is_err());
        assert_eq!(factory.state.borrow().code_writes.len(), 4);
        group.stop().unwrap();
        assert_eq!(factory.state.borrow().closed, 4);
        group.start().unwrap();
        assert_eq!(group.hit_count().unwrap(), 0);
        group.stop().unwrap();
        assert_eq!(factory.state.borrow().closed, 8);
    }

    #[test]
    fn grouped_encounter_rolls_back_rank_and_keeps_ambiguous_ownership() {
        use nioh3_runtime::mutation::RuntimeMutationHost;
        let factory = FakeMemoryFactory::new();
        let state = factory.state.clone();
        let plan = full_growth_plan();
        let sessions = || full_growth_sessions(&plan, &factory);
        let mut host = RuntimeMutationHost::new();
        state.borrow_mut().seed(RANK_SITE, &STORE);
        state.borrow_mut().seed(SPAWN_SITE, &SPAWN_CALL);
        state.borrow_mut().seed(SITE, &CALL);
        let mut orphan = sessions().pop().unwrap();
        let mut orphan_growth = sessions().remove(2);
        assert!(orphan_growth.start().is_err());
        assert!(orphan.start().is_err());
        assert!(state.borrow().writes.is_empty());
        state.borrow_mut().seed(GROWTH_SITE, &[0; 5]);
        assert!(host.start_override(sessions()).is_err());
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert!(host.safe_to_shutdown());
        state.borrow_mut().seed(GROWTH_SITE, &GROWTH_LOAD);
        let mut missing_growth = sessions();
        missing_growth.remove(2);
        assert!(host.start_override(missing_growth).is_err());
        assert!(host.safe_to_shutdown());
        let mut mismatch = sessions();
        let mut wrong = plan.clone();
        wrong.revision = 1;
        mismatch[3] = OverrideSession::encounter(
            wrong,
            4242,
            profile(),
            FakeMemoryFactory {
                state: state.clone(),
                faults: factory.faults.clone(),
            },
        )
        .unwrap();
        assert!(host.start_override(mismatch).is_err());
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);
        assert!(host.safe_to_shutdown());
        state.borrow_mut().seed(SITE, &[0; 5]);
        assert!(host.start_override(sessions()).is_err());
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert_eq!(state.borrow().bytes(SITE, 5), [0; 5]);
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert!(host.safe_to_shutdown());

        state.borrow_mut().seed(SITE, &CALL);
        let status = host.start_override(sessions()).unwrap();
        assert_eq!(status.override_state, "armed_no_hit");
        assert!(!status.safe_to_shutdown);
        assert!(host.start_override(sessions()).is_err());
        let owned = state.borrow().bytes(SITE, 5);
        let gate = state
            .borrow()
            .allocated
            .iter()
            .rev()
            .nth(2)
            .copied()
            .unwrap()
            + 4080;
        assert_eq!(state.borrow().bytes(gate, 8), 1u64.to_le_bytes());
        state.borrow_mut().seed(gate, &7u64.to_le_bytes());
        assert!(host.stop_override().is_err());
        assert_eq!(host.status().override_state, "unknown");
        assert_eq!(state.borrow().bytes(gate, 8), 7u64.to_le_bytes());
        assert_eq!(state.borrow().bytes(SITE, 5), owned);
        state.borrow_mut().seed(gate, &1u64.to_le_bytes());
        state.borrow_mut().seed(SITE, &[7; 5]);
        assert!(host.stop_override().is_err());
        assert_eq!(state.borrow().bytes(SITE, 5), [7; 5]);
        assert_eq!(state.borrow().bytes(gate, 8), 0u64.to_le_bytes());
        assert_eq!(host.status().override_state, "unknown");
        assert_eq!(state.borrow().bytes(GROWTH_SITE, 5), GROWTH_LOAD);
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert_eq!(state.borrow().bytes(RANK_SITE, 5), STORE);
        assert!(!host.safe_to_shutdown());
        state.borrow_mut().seed(SITE, &owned);
        assert!(host.stop_override().unwrap().safe_to_shutdown);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);

        host.start_override(sessions()).unwrap();
        let gate = state
            .borrow()
            .allocated
            .iter()
            .rev()
            .nth(2)
            .copied()
            .unwrap()
            + 4080;
        let owned_growth = state.borrow().bytes(GROWTH_SITE, 5);
        state.borrow_mut().seed(GROWTH_SITE, &[0xcc; 5]);
        assert!(host.stop_override().is_err());
        assert_eq!(state.borrow().bytes(gate, 8), 0u64.to_le_bytes());
        assert_eq!(state.borrow().bytes(GROWTH_SITE, 5), [0xcc; 5]);
        assert_eq!(state.borrow().bytes(SITE, 5), CALL);
        assert_eq!(state.borrow().bytes(SPAWN_SITE, 5), SPAWN_CALL);
        assert_eq!(host.status().override_state, "unknown");
        state.borrow_mut().seed(GROWTH_SITE, &owned_growth);
        assert!(host.stop_override().unwrap().safe_to_shutdown);
        assert_eq!(state.borrow().bytes(GROWTH_SITE, 5), GROWTH_LOAD);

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
            assert_eq!(plan.full_growth(), name == "editor-mix");
            let ranks = plan
                .waves
                .iter()
                .flatten()
                .flat_map(|w| w.enemies.iter().map(|e| e.combat_rank))
                .collect::<Vec<_>>();
            if matches!(name, "editor-mix" | "editor-shuffle") {
                let mut expected = vec![Some(300250); 25];
                if name == "editor-mix" {
                    expected[7] = Some(3250);
                }
                assert_eq!(ranks, expected);
            } else {
                assert!(ranks.iter().all(Option::is_none));
            }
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
            let growth = nioh3_pc30001::resources::combat_growth(&exe).unwrap();
            let mut curve = vec![0, 34, 4, 32, 206, 13, 0, 0];
            curve.extend_from_slice(growth.raw());
            std::fs::write(
                std::path::PathBuf::from(&dir).join("growth.private.bin"),
                curve,
            )
            .unwrap();
            let shuten = r.enemy(EnemyDatabase::Alternate, SHUTEN).unwrap();
            std::fs::write(
                std::path::PathBuf::from(&dir).join("shuten.private.bin"),
                shuten,
            )
            .unwrap();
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
        let mut extreme = req.clone();
        extreme["enemy_levels"] = json!(vec![300000; 25]);
        replay_fixture("extreme-swarm", resolve(&r, seed, &extreme).unwrap());
        extreme["growth"] = json!("full");
        replay_fixture("full-swarm", resolve(&r, seed, &extreme).unwrap());
        extreme.as_object_mut().unwrap().remove("recommended_level");
        extreme["waves"] = json!([[SHUTEN]]);
        extreme["enemy_levels"] = json!([300000]);
        replay_fixture("full-duel", resolve(&r, seed, &extreme).unwrap());
        extreme["growth"] = json!("native");
        replay_fixture("extreme", resolve(&r, seed, &extreme).unwrap());
        for bad in [
            json!([1000001]),
            json!([0]),
            json!([]),
            json!([null]),
            json!([1, 2]),
            json!([-2]),
            json!(1),
        ] {
            extreme["enemy_levels"] = bad;
            assert!(resolve(&r, seed, &extreme).is_err());
        }
        extreme["growth"] = json!("full");
        extreme["enemy_levels"] = json!([65285]);
        assert!(resolve(&r, seed, &extreme).is_err());
        extreme["waves"] = json!([
            [SHUTEN, SHUTEN, SHUTEN],
            [TOKUGAWA, SHUTEN],
            [EXTRA, SHUTEN, SHUTEN]
        ]);
        extreme["enemy_levels"] = json!([1, null, 760, 65285, 65286, 1000000, 300000, 3000]);
        let mix = resolve(&r, seed, &extreme).unwrap();
        assert_eq!(
            mix.waves
                .iter()
                .flatten()
                .flat_map(|w| w.enemies.iter().map(|e| e.combat_rank))
                .collect::<Vec<_>>(),
            [
                Some(1),
                None,
                Some(1010),
                Some(65535),
                Some(65536),
                Some(1000250),
                Some(300250),
                Some(3250)
            ]
        );
        replay_fixture("full-mixed", mix);
        for level in 1..750 {
            let raw = combat_rank(&r, level).unwrap() as i32;
            assert!(
                r.scroll_math.displayed(raw) >= level as i32
                    && r.scroll_math.displayed(raw - 1) < level as i32
            );
        }
        extreme.as_object_mut().unwrap().remove("waves");
        assert!(resolve(&r, seed, &extreme).is_err());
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
