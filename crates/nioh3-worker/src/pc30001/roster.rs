use super::*;
use nioh3_domain::{
    auxiliary::{SpecialRuleEntry, SpecialRuleResult},
    enemy::{MissionVariant, Possession},
    preview::*,
};
use nioh3_pc30001::{resources::EnemyDatabase, rule_presentation, RulePresentation};

pub(super) fn terrains(r: &Resources, rev: Revision) -> &[[u8; 12]] {
    match rev {
        Revision::Original => r.terrain_original.rows(),
        Revision::Expanded => r.terrain_expanded.rows(),
    }
}
pub(super) fn option_id(row: &[u8; 12]) -> String {
    format!("terrain:{:02X}", row[8])
}
pub(super) fn keys(row: &[u8; 12]) -> Vec<u16> {
    let mut keys = vec![];
    if word(row, 4) != 0 {
        keys.push(0x24)
    }
    if let Some((_, key)) = nioh3_domain::auxiliary::TERRAIN_DISPLAY_SPECIAL_KEYS
        .iter()
        .find(|(id, _)| *id == row[8])
    {
        keys.push(*key)
    }
    keys
}

fn waves(
    r: &Resources,
    c: sc::RosterContext,
    mode: &[u8; 32],
    skip: bool,
    parent: &mut Stream,
) -> Result<Vec<EnemyGroupPreview>> {
    let [general, mut four, mut five, common, special] = r.roster_pools(c)?;
    let rows = r.roster(c.revision);
    let cost = |i: usize| float(&rows[i], 8);
    let sibling = |i: usize, j: usize| rows[i][19] != 0 && rows[i][19] == rows[j][19];
    let budgets = (0..5)
        .map(|i| float(mode, 4 + i * 4))
        .take_while(|x| *x > 0.0)
        .collect::<Vec<_>>();
    let n = budgets.len();
    let mut result = Vec::new();
    let branch = mode[25];
    for step in 0..n {
        let budget = budgets[if branch == 2 { step } else { n - 1 - step }];
        let mut selected = Vec::new();
        if branch == 0 {
            let key = match c.revision {
                Revision::Original => 0xc54d,
                Revision::Expanded => 0x17d4,
            };
            let use_five = !five.is_empty()
                && (step == 0 || index(parent.high_word(), 10000) >= r.param(key)? as u32);
            let pool = if use_five { &five } else { &four };
            selected = r.enemy_draw(c.revision, pool, budget, true, parent)?;
            for &i in &selected {
                four.retain(|&j| i != j && !sibling(i, j));
                five.retain(|&j| i != j && !sibling(i, j));
            }
        } else {
            let highest = branch == 1 && step == 0;
            let mut work = general.clone();
            let mut remaining = budget;
            if !highest && !skip {
                let mut pick = |pool: &[usize], limit: f32| {
                    let ticket = parent.high_word() as usize;
                    let fits = pool
                        .iter()
                        .copied()
                        .filter(|&i| cost(i) <= limit)
                        .collect::<Vec<_>>();
                    fits.get(ticket % fits.len().max(1)).copied()
                };
                if let Some(i) = pick(&special, remaining) {
                    selected.push(i);
                    remaining -= cost(i);
                }
                if let Some(i) = pick(&common, remaining) {
                    let mut cycle = std::iter::once(i)
                        .chain(general.iter().copied().filter(|&j| j != i && sibling(i, j)))
                        .cycle();
                    for j in &mut work {
                        if matches!(rows[*j][21], 0 | 2) {
                            *j = cycle.next().unwrap();
                        }
                    }
                }
            }
            selected.extend(r.enemy_draw(
                c.revision,
                if highest { &five } else { &work },
                remaining,
                highest,
                parent,
            )?);
        }
        let mut entries = vec![];
        for i in selected {
            entries.push(EnemyEntryPreview {
                row_index: i,
                lookup_key: long(&rows[i], 4),
                role: rows[i][21],
                scratch_rule_key: r.blocked(c.revision, i)?.key,
            });
        }
        result.push(EnemyGroupPreview {
            entries,
            source_budget: budget,
        });
    }
    if branch != 2 {
        result.reverse();
    }
    Ok(result)
}

pub(super) fn compose(r: &Resources, p: Profile) -> Result<ComposedPreview> {
    let ng = sc::playthrough(p.ctx.item)?;
    let rev = p.revision;
    let seed = p.seed;
    let (mode, terrain) = r.scroll_math.mode_terrain(rev, ng, seed)?;
    let modes = match rev {
        Revision::Original => r.modes_original.rows(),
        Revision::Expanded => r.modes_expanded.rows(),
    };
    let row = modes.iter().find(|x| x[24] == mode).ok_or("mode absent")?;
    let idx = terrains(r, rev)
        .iter()
        .position(|x| x[8] == terrain)
        .ok_or("terrain absent")?;
    let terrain_row = &terrains(r, rev)[idx];
    // 236e574 follows the first three flags with a revision-specific
    // selector lottery. A singleton has no linked-list ordering ambiguity.
    let (mut flags, state) = r.empty_selector_flags(rev, seed, mode)?;
    let mut selectors = r.roster(rev).iter().map(|r| r[20]).filter(|v| *v != 0);
    if let Some(first) = selectors.next() {
        let key = match rev {
            Revision::Original => 0x9b70,
            Revision::Expanded => 0x982e,
        };
        if row[25] != 0 && index(Stream::new(state).high_word(), 10000) < r.param(key)? as u32 {
            if selectors.any(|v| v != first) {
                return Err("selector list order required".into());
            }
            flags[0] = first;
            if row[25] == 2 {
                flags[1] = 0;
                flags[2] = 0;
            }
        }
    }
    let database = EnemyDatabase::Alternate;
    let c = sc::RosterContext {
        revision: rev,
        ng,
        seed,
        terrain,
        selector: flags[0],
        terrain_gate: flags[1] != 0,
        kind: flags[2] != 0,
        database,
    };
    let mut parent = Stream::new(seed & sc::DISPLAY_MASK);
    let groups = waves(r, c, row, flags[3] != 0, &mut parent)?;
    let blocked = groups
        .iter()
        .flat_map(|g| &g.entries)
        .map(|e| e.scratch_rule_key)
        .collect::<Vec<_>>();
    let sel = r.scroll_math.select(rev, ng, seed, &blocked)?;
    let rules = match rev {
        Revision::Original => r.rules_original.rows(),
        Revision::Expanded => r.rules_expanded.rows(),
    };
    let mut entries = vec![];
    for key in sel.keys.into_iter().filter(|k| *k != 0) {
        let i = rules
            .iter()
            .position(|x| word(x, 8) == key)
            .ok_or("rule absent")?;
        let detail = r
            .selector_rows
            .rows()
            .iter()
            .find(|d| word(*d, 24) == key)
            .ok_or("rule detail absent")?;
        let presentation = rule_presentation(word(&rules[i], 20), detail)?;
        let offset = presentation.source_offset(detail);
        let (display_value, display_unit, display_grade) = match presentation {
            RulePresentation::Percent(value) => (Some(value.into()), Some("percent"), None),
            RulePresentation::Seconds(value) => (Some(value.into()), Some("seconds"), None),
            RulePresentation::Grade(grade) => (None, Some("grade"), Some(grade)),
            RulePresentation::None => (None, None, None),
        };
        let (qualifier_kind, qualifier_key) = [
            ("text", long(detail, 4)),
            ("item", u32::from(word(detail, 26))),
            ("enemy", long(detail, 0)),
            ("effect", u32::from(word(detail, 28))),
        ]
        .into_iter()
        .find(|(_, key)| *key != 0)
        .unzip();
        entries.push(SpecialRuleEntry {
            key,
            row_index: i,
            raw_value: offset.map(|offset| float(detail, offset)),
            display_value,
            display_unit,
            display_grade,
            value_source_offset: offset,
            qualifier_kind,
            qualifier_key,
        });
    }
    let positions = r
        .positions(rev)
        .iter()
        .map(sc::Position::from)
        .collect::<Vec<_>>();
    let mut occurrences = vec![];
    for (wave_index, g) in groups.iter().enumerate() {
        sc::position_parent(&positions, terrain, wave_index == 0, &mut parent);
        for (position, e) in g.entries.iter().enumerate() {
            occurrences.push(EnemyStateOccurrence {
                wave_index,
                position,
                lookup_key: e.lookup_key,
                role: e.role,
                source_row_index: e.row_index,
                availability: OccurrenceAvailability::Base,
                native_spawn_key: 3000 + occurrences.len() as u32,
                possessed: Possession::No,
                curse_if_fresh_null_source_selector_runs: CurseConditional::Unknown,
            });
        }
    }
    let items = occurrences
        .iter()
        .map(|e| (e.lookup_key, 0))
        .collect::<Vec<_>>();
    if let Some(i) = r.wraith(database, rev, false, &items, &mut parent)? {
        occurrences[i].possessed = Possession::Yes;
    }
    let solo = EnemyStatePreview {
        seed,
        playthrough: p.category,
        variant: MissionVariant::Solo,
        terrain: Some(terrain),
        occurrences,
        possessed_complete: true,
        missing_inputs: vec![],
        curse_scope: "unknown",
    };
    let expedition = EnemyStatePreview {
        variant: MissionVariant::Expedition,
        occurrences: vec![],
        possessed_complete: false,
        missing_inputs: vec!["wave_substitution".into()],
        ..solo.clone()
    };
    Ok(ComposedPreview {
        initial_challenge_capacity: sel.attempts.into(),
        enemy_states: Some([solo, expedition]),
        auxiliary: AuxiliaryPreview {
            mode,
            mode_branch: row[25],
            terrain: TerrainPreview {
                value: terrain,
                display_effect_keys: keys(terrain_row),
                scoped_seed: ((seed >> 14) & 0x3fff) | ((seed & 0x3fff) << 14),
                used_filtered_pool: row[25] != 2,
                selected_row_index: idx,
            },
            descriptor_selector: flags[0],
            descriptor_flags: [flags[1] != 0, flags[2] != 0, flags[3] != 0],
            enemy_groups: groups,
            special_rules: SpecialRuleResult {
                keys: sel.keys,
                entries,
                scoped_seed: seed & sc::DISPLAY_MASK,
                target_budget: 1 + index(Stream::new(seed & sc::DISPLAY_MASK).high_word(), 5) as u8,
                random_draws: sel.draws.into(),
            },
        },
    })
}
