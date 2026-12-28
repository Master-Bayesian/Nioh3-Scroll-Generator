//! Compile the installed snapshot and query to the native PC3 word schema.
use super::*;
use crate::query::{Availability, EnemyStateFilter, OccurrenceScope};
use nioh3_pc30001::resources::EnemyDatabase;
use std::collections::{BTreeMap, BTreeSet};

const ABI_VERSION: u32 = 3;
const PC3_QUERY_FLAG_REQUIRE_STAR_EFFECT: u32 = 2;
const PC3_PLAN_FLAG_TOTAL_AUXILIARY: u32 = 4;
const PC3_PLAN_FLAG_R4_PRIMARY_PIVOT: u32 = 8;
const PC3_PLAN_FLAG_FIRST_CLEAR_REVEAL: u32 = 16;
const PC3_PLAN_FLAG_R5_REVISION: u32 = 32;
const PC3_PLAN_FLAG_MASTERPIECE_CHECK: u32 = 64;
const PC3_PLAN_FLAG_MASTERPIECE_UPGRADE: u32 = 128;
const SECTION_COUNT: usize = 21;
const MAX_PLAN_WORDS: usize = 4_194_304;
const STRIDES: [usize; SECTION_COUNT] = [
    16, 1, 8, 1, 1, 1, 12, 11, 1, 8, 6, 8, 1, 7, 1, 4, 4, 3, 1, 1, 1,
];

#[derive(Clone, Copy)]
#[repr(usize)]
enum Section {
    Config,
    PivotWords,
    Families,
    PromotionRanges,
    Grace,
    PrimaryLookups,
    Effects,
    Categories,
    Rolls,
    Modes,
    Terrain,
    Enemies,
    Traits,
    Rules,
    Blocked,
    Positions,
    Criteria,
    Alternatives,
    FillWeights,
    RevealWeights,
    FillCategories,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    Grace = 1,
    Primary,
    Secondary,
    TerrainKey,
    TerrainRow,
    Rule,
    Enemy,
    Attempts,
    EffectOccurrence,
    EnemyOccurrence,
    GroupedRoll,
}

pub(super) struct Plan(Vec<u32>);
impl Plan {
    pub fn identity(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for &word in &self.0 {
            hash.update(word.to_le_bytes());
        }
        format!("{:x}", hash.finalize())
    }

    pub fn words(&self) -> &[u32] {
        &self.0
    }

    fn set(&mut self, section: Section, rows: impl IntoIterator<Item = u32>) {
        let offset = self.0.len();
        self.0.extend(rows);
        let n = self.0.len() - offset;
        let stride = STRIDES[section as usize];
        assert_eq!(n % stride, 0);
        if n != 0 {
            let i = 16 + 2 * section as usize;
            self.0[i] = offset as u32;
            self.0[i + 1] = (n / stride) as u32;
        }
    }

    #[cfg(test)]
    pub fn compile(
        r: &Resources,
        p: Profile,
        q: &SearchQuery,
        pivot: &Pivot,
        map: Option<&GraceMap>,
    ) -> Result<Self> {
        let mp_map = if !q.masterpiece_grace_ids.is_empty() {
            let target = match p.ctx.grade.get() {
                3 => Some(4),
                4 if p.revision == Revision::Expanded && map.is_some() => Some(5),
                _ => None,
            };
            target
                .map(|g| nioh3_data::pc30001_grace_map(r, p.ctx.item, g, p.mask))
                .transpose()?
                .flatten()
        } else {
            None
        };
        Self::compile_for_device(r, p, q, pivot, map, mp_map.as_ref(), true)
    }

    pub fn compile_for_device(
        r: &Resources,
        p: Profile,
        q: &SearchQuery,
        pivot: &Pivot,
        map: Option<&GraceMap>,
        mp_map: Option<&GraceMap>,
        full_projection: bool,
    ) -> Result<Self> {
        let mut plan = Self(vec![0; 16 + SECTION_COUNT * 2]);
        let ng = sc::playthrough(p.ctx.item)?;
        let grade = p.ctx.grade.get();
        let r4 = grade == 4;
        let first_clear_reveal = full_projection;
        let r5_revision = full_projection && q.include_revision_prediction && grade == 5;
        let mp_check = full_projection
            && (grade == 3 || (grade == 4 && p.revision == Revision::Expanded && map.is_some()));
        let mp_upgrade = full_projection && !q.masterpiece_grace_ids.is_empty() && mp_map.is_some();

        let mp_cut = if mp_check {
            ((r.param(0xd254)? * 0.01_f32) * 10000.0_f32) as u32
        } else {
            0
        };
        let (ticket_base, ticket_step, ticket_cap_cut) = if r5_revision {
            (
                r.param(0xd56f)? * 0.01_f32,
                r.param(0xaa65)? * 0.01_f32,
                ((r.param(0x3472)? * 0.01_f32) * 10000.0_f32) as u32,
            )
        } else if mp_upgrade {
            (
                r.param(0x60cb)? * 0.01_f32,
                r.param(0x32e1)? * 0.01_f32,
                ((r.param(0x3534)? * 0.01_f32) * 10000.0_f32) as u32,
            )
        } else {
            (0.0_f32, 0.0_f32, 0u32)
        };

        let mut plan_flags = u32::from(map.is_some())
            | (u32::from(q.require_star_effect) * PC3_QUERY_FLAG_REQUIRE_STAR_EFFECT);
        if first_clear_reveal {
            plan_flags |= PC3_PLAN_FLAG_FIRST_CLEAR_REVEAL;
        }
        if r5_revision {
            plan_flags |= PC3_PLAN_FLAG_R5_REVISION;
        }
        if mp_check {
            plan_flags |= PC3_PLAN_FLAG_MASTERPIECE_CHECK;
        }
        if mp_upgrade {
            plan_flags |= PC3_PLAN_FLAG_MASTERPIECE_UPGRADE;
        }

        plan.0[..16].copy_from_slice(&[
            ABI_VERSION,
            0,
            p.revision_number().into(),
            p.ctx.item.into(),
            p.category.into(),
            ng.into(),
            grade.into(),
            p.level.into(),
            p.mask.into(),
            p.seed & 0x3000_0000,
            if matches!(pivot, Pivot::PrimaryPivot { .. }) {
                2
            } else {
                1
            },
            pivot.low16_stride().into(),
            SECTION_COUNT as u32,
            plan_flags,
            ticket_base.to_bits(),
            ticket_step.to_bits(),
        ]);
        plan.pivot(pivot)?;
        let (trials, cut) = generation::promotion(r, p.ctx)?;
        let [mode, attempts_min, attempts_max] = r.scroll_math.search_thresholds(p.revision);
        let keys = match p.revision {
            Revision::Original => [0x7b8f, 0x6313, 0xd1ee, 0x9b70, 0xc54d, 0xae65],
            Revision::Expanded => [0x5a, 0x383e, 0xe39, 0x982e, 0x17d4, 0x8442],
        };
        let [d1, d2, d3, selector_cut, five_cut, wraith] =
            keys.map(|key| r.param(key).map(|v| v as u32));
        let selector: BTreeSet<_> = r
            .roster(p.revision)
            .iter()
            .map(|row| row[20])
            .filter(|&v| v != 0)
            .collect();
        if selector.len() > 1 {
            return Err("PC3 compile requires a singleton or absent roster selector".into());
        }
        plan.set(
            Section::Config,
            [
                r.stage_count(p.ctx.grade)? as u32,
                trials,
                cut,
                mode,
                d1?,
                d2?,
                d3?,
                selector_cut?,
                five_cut?,
                selector.first().copied().unwrap_or(0).into(),
                attempts_min,
                attempts_max,
                wraith?,
                0,
                u32::from(r4),
                (ticket_cap_cut << 16) | (mp_cut & 0xFFFF),
            ],
        );
        let cur_graces = map
            .map(|map| {
                (0..=u16::MAX)
                    .map(|v| {
                        map.grace_id_for_first_u16(v)
                            .ok_or_else(|| "incomplete Grace partition".to_owned())
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        let mp_graces = if mp_upgrade {
            mp_map
                .map(|map| {
                    (0..=u16::MAX)
                        .map(|v| {
                            map.grace_id_for_first_u16(v).ok_or_else(|| {
                                "incomplete Finishing Touches Grace partition".to_owned()
                            })
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let packed_graces = match (cur_graces.is_empty(), mp_graces.is_empty()) {
            (false, false) => cur_graces
                .iter()
                .zip(&mp_graces)
                .map(|(&c, &m)| (c & 0xFFFF) | ((m & 0xFFFF) << 16))
                .collect(),
            (false, true) => cur_graces.clone(),
            (true, false) => mp_graces.clone(),
            (true, true) => Vec::new(),
        };
        if !q.primary_effect_ids.is_empty() {
            plan.set(
                Section::PrimaryLookups,
                lottery(r, p, false)?
                    .into_iter()
                    .chain(lottery(r, p, true)?),
            );
        }
        plan.effects(
            r,
            p,
            &cur_graces,
            &mp_graces,
            first_clear_reveal,
            r5_revision,
        )?;
        plan.set(Section::Grace, packed_graces);
        plan.auxiliary(r, p, ng)?;
        plan.criteria(q, mp_upgrade)?;
        if matches!(pivot, Pivot::R4Primary { .. }) {
            plan.0[13] |= PC3_PLAN_FLAG_R4_PRIMARY_PIVOT;
        }
        if plan.0.len() > MAX_PLAN_WORDS {
            return Err("PC3 plan exceeds the native word limit".into());
        }
        plan.0[1] = plan.0.len() as u32;
        Ok(plan)
    }

    fn pivot(&mut self, pivot: &Pivot) -> Result<()> {
        match pivot {
            Pivot::Natural { values } | Pivot::R4Primary { values, .. } => {
                self.set(Section::PivotWords, values.iter().copied().map(u32::from));
            }
            Pivot::PrimaryPivot { families } => {
                let mut rows = Vec::new();
                let mut values = Vec::new();
                let mut ranges = Vec::new();
                for f in families.iter() {
                    rows.extend([
                        values.len() as u32,
                        f.values.len() as u32,
                        f.params.pivot_draw_index,
                        f.params.promotion_draw_index,
                        ranges.len() as u32,
                        f.promotion_u16_runs.len() as u32,
                        0,
                        0,
                    ]);
                    values.extend(f.values.iter().copied().map(u32::from));
                    ranges.extend(
                        f.promotion_u16_runs
                            .iter()
                            .map(|r| u32::from(r.start) | (u32::from(r.end) << 16)),
                    );
                }
                self.set(Section::PivotWords, values);
                self.set(Section::Families, rows);
                self.set(Section::PromotionRanges, ranges);
            }
            _ => return Err("PC3 plan received an incompatible pivot".into()),
        }
        Ok(())
    }

    fn effects(
        &mut self,
        r: &Resources,
        p: Profile,
        graces: &[u32],
        mp_graces: &[u32],
        first_clear_reveal: bool,
        r5_revision: bool,
    ) -> Result<()> {
        let r4 = p.ctx.grade.get() == 4;
        let needs_reveal = r4 || first_clear_reveal;
        let needs_fill = r4 || r5_revision;
        let fill = ScrollContext::new(p.ctx.item, 5)?;
        let caps = r.capacities(p.ctx.grade);
        let fill_caps = r.capacities(fill.grade);
        let pool = |ctx: ScrollContext, column, slot| -> Result<BTreeMap<u16, u32>> {
            Ok(r.candidates(
                ctx,
                sc::CandidateFilter {
                    column,
                    slot,
                    old: None,
                    prior_groups: &[],
                    caps: &r.capacities(ctx.grade),
                },
            )?
            .into_iter()
            .collect())
        };
        let mut stage = BTreeMap::new();
        for bonus in [false, true] {
            for special in [false, true] {
                stage.extend(pool(
                    p.ctx,
                    59,
                    sc::CandidateSlot::Stage(sc::SlotRequest { bonus, special }),
                )?);
            }
        }
        let ordinary = sc::CandidateSlot::replacement(0);
        let reveal_pool = |column| -> Result<BTreeMap<u16, u32>> {
            let mut weights = pool(p.ctx, column, ordinary)?;
            if p.ctx.item == sc::CALAMITY {
                weights.extend(pool(p.ctx, column, sc::CandidateSlot::replacement(1))?);
            }
            Ok(weights)
        };
        let fill_pool = |column| -> Result<BTreeMap<u16, u32>> {
            let mut weights = pool(fill, column, ordinary)?;
            if p.ctx.item == sc::CALAMITY {
                weights.extend(pool(fill, column, sc::CandidateSlot::replacement(1))?);
            }
            Ok(weights)
        };
        let (reveal, reveal_alt) = if needs_reveal {
            (reveal_pool(60)?, reveal_pool(62)?)
        } else {
            Default::default()
        };
        let (fill_default, fill_alt) = if needs_fill {
            (fill_pool(word(r.item(p.ctx.item)?, 348))?, fill_pool(61)?)
        } else {
            Default::default()
        };
        let fixed: BTreeSet<_> = graces
            .iter()
            .copied()
            .chain(mp_graces.iter().copied())
            .chain([1])
            .collect();
        let mut rows = Vec::new();
        let mut alternate_fill = Vec::new();
        let mut alternate_reveal = Vec::new();
        let mut fill_categories = Vec::new();
        for effect in r.effect.rows() {
            let id = word(effect, 0);
            let weights = [&stage, &reveal, &fill_default, &fill_alt, &reveal_alt]
                .map(|m| m.get(&id).copied().unwrap_or(0));
            if weights == [0; 5] && !fixed.contains(&u32::from(id)) {
                continue;
            }
            let group = word(effect, 2);
            let g = r.group(group)?;
            let category = r
                .normalize_slot(id, 0, p.ctx.grade.value_level(p.level), false, false)?
                .category;
            rows.extend([
                id.into(),
                group.into(),
                word(g, 36).into(),
                long(g, 84),
                long(g, 88),
                category.into(),
                0,
                u32::from(effect[32] & 8 != 0) | (u32::from(long(effect, 28) & 1024 != 0) << 1),
                weights[0],
                weights[1],
                weights[2],
                0,
            ]);
            if needs_fill {
                alternate_fill.push(weights[3]);
            }
            if needs_reveal {
                alternate_reveal.push(weights[4]);
            }
            if r4 {
                fill_categories.push(u32::from(
                    r.normalize_slot(id, 0, fill.grade.value_level(p.level), false, false)?
                        .category,
                ));
            }
        }
        self.set(Section::Effects, rows);
        self.set(Section::FillWeights, alternate_fill);
        self.set(Section::RevealWeights, alternate_reveal);
        self.set(Section::FillCategories, fill_categories);
        let mut categories = Vec::new();
        for row in r.category.rows() {
            let id = usize::from(word(row, 8));
            let cap = word(row, 92).min(word(row, 24 + 2 * usize::from(p.ctx.grade.get())));
            let multiplier = r
                .category_count_multiplier
                .rows()
                .iter()
                .find(|m| word(*m, 28) == word(row, 94))
                .ok_or("unknown multiplier")?;
            categories.extend([id as u32, caps[id].into(), cap.into()]);
            categories.extend(
                (0..7).map(|i| (f32::from(word(row, 90)) * float(multiplier, i * 4)) as u32),
            );
            categories.push(if needs_fill { fill_caps[id].into() } else { 0 });
        }
        self.set(Section::Categories, categories);
        let mut rolls = (0..65536).map(|v| index(v, 46)).collect::<Vec<_>>();
        for grade in [p.ctx.grade, fill.grade]
            .into_iter()
            .take(1 + usize::from(r4))
        {
            for j in 0..46 {
                for k in 0..46 {
                    rolls.push(u32::from(r.roll_from_indices(grade, j, k)?));
                }
            }
        }
        self.set(Section::Rolls, rolls);
        Ok(())
    }

    fn auxiliary(&mut self, r: &Resources, p: Profile, ng: u8) -> Result<()> {
        let (modes, rules) = match p.revision {
            Revision::Original => (&r.modes_original, &r.rules_original),
            Revision::Expanded => (&r.modes_expanded, &r.rules_expanded),
        };
        let mut mode_rows = Vec::new();
        for row in modes.rows() {
            let id = row[24];
            let header = r
                .selector_headers
                .rows()
                .iter()
                .find(|h| h[16] == id)
                .ok_or("missing mode header")?;
            mode_rows.extend([
                id.into(),
                row[25].into(),
                long(row, 4),
                long(row, 8),
                long(row, 12),
                long(row, 16),
                long(row, 20),
                (header[17] & 1).into(),
            ]);
        }
        self.set(Section::Modes, mode_rows);
        self.set(
            Section::Terrain,
            roster::terrains(r, p.revision).iter().flat_map(|row| {
                let keys = roster::keys(row);
                [
                    row[8].into(),
                    word(row, 4).into(),
                    word(row, 6).into(),
                    row[9].into(),
                    keys.first().copied().unwrap_or(0).into(),
                    keys.get(1).copied().unwrap_or(0).into(),
                ]
            }),
        );
        let rule_keys = rules
            .rows()
            .iter()
            .map(|r| word(r, 8))
            .collect::<BTreeSet<_>>();
        let enemies = r.roster(p.revision);
        let blocked = enemies
            .iter()
            .map(|row| word(row, 14))
            .filter(|key| rule_keys.contains(key))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        self.set(Section::Blocked, blocked.iter().copied().map(u32::from));
        self.set(
            Section::Enemies,
            enemies.iter().flat_map(|row| {
                let key = word(row, 14);
                [
                    long(row, 4),
                    long(row, 8),
                    key.into(),
                    blocked.binary_search(&key).map_or(u32::MAX, |i| i as u32),
                    word(row, 16).into(),
                    row[18].into(),
                    long(row, 19),
                    0,
                ]
            }),
        );
        self.set(
            Section::Traits,
            enemies.iter().map(|row| {
                let key = long(row, 4);
                let db = EnemyDatabase::Alternate;
                let traits = r
                    .enemy(db, key)
                    .map_or(0, |e| 1 | (u32::from(matches!(long(e, 128), 0 | 3)) << 1));
                traits | (u32::from(r.wraith_gate(db, key)) << 2)
            }),
        );
        self.set(
            Section::Rules,
            rules.rows().iter().flat_map(|row| {
                let [a, b] = [word(row, 20), word(row, 22)];
                let active = |key| u32::from(r.scroll_math.rule_conflict_active(p.revision, key));
                [
                    word(row, 8).into(),
                    long(row, 4),
                    word(row, 10 + 2 * usize::from(ng - 1)).into(),
                    row[24].into(),
                    a.into(),
                    b.into(),
                    active(a) | (active(b) << 1),
                ]
            }),
        );
        if auxiliary_is_total(r, p, ng, modes.rows(), rules.rows()) {
            self.0[13] |= PC3_PLAN_FLAG_TOTAL_AUXILIARY;
        }
        self.set(
            Section::Positions,
            r.positions(p.revision)
                .iter()
                .map(sc::Position::from)
                .flat_map(|row| {
                    [
                        row.terrain.into(),
                        row.mask.into(),
                        row.sync.into(),
                        row.flags.into(),
                    ]
                }),
        );
        Ok(())
    }

    fn criteria(&mut self, q: &SearchQuery, include_mp_grace: bool) -> Result<()> {
        let mut groups = Vec::new();
        let mut alternatives = Vec::new();
        let mut add = |kind: Kind, scope, mut rows: Vec<[u32; 3]>| {
            rows.sort_unstable();
            rows.dedup();
            groups.extend([
                kind as u32,
                scope,
                alternatives.len() as u32 / 3,
                rows.len() as u32,
            ]);
            alternatives.extend(rows.into_iter().flatten());
        };
        let ids = |ids: &[u32]| ids.iter().map(|&id| [id, 0, 0]).collect();
        let graces = if q.grace_effect_ids.is_empty() {
            q.grace_effect_id.into_iter().collect()
        } else {
            q.grace_effect_ids.clone()
        };
        if !graces.is_empty() {
            add(Kind::Grace, 0, ids(&graces));
        }
        if include_mp_grace && !q.masterpiece_grace_ids.is_empty() {
            add(Kind::Grace, 1, ids(&q.masterpiece_grace_ids));
        }
        let minimum = |id| {
            q.minimum_roll_percent_by_effect_id
                .iter()
                .chain(&q.grouped_rolls)
                .filter(|&&(k, _)| k == id)
                .map(|&(_, m)| m)
                .max()
                .unwrap_or(0)
        };
        let rolls = |ids: &[u32]| ids.iter().map(|&id| [id, minimum(id), 0]).collect();
        if !q.primary_effect_ids.is_empty() {
            add(Kind::Primary, 0, rolls(&q.primary_effect_ids));
        }
        for &id in &q.required_secondary_ids {
            debug_assert!(!crate::feasibility::is_conditional_secondary(q, id));
            add(Kind::Secondary, 0, rolls(&[id]));
        }
        for group in &q.required_secondary_id_groups {
            add(Kind::Secondary, 0, rolls(group));
            if !q.grouped_rolls.is_empty() {
                add(
                    Kind::GroupedRoll,
                    0,
                    group
                        .iter()
                        .map(|&id| {
                            [
                                id,
                                q.grouped_rolls
                                    .iter()
                                    .find(|&&(k, _)| k == id)
                                    .map_or(0, |&(_, m)| m),
                                0,
                            ]
                        })
                        .collect(),
                );
            }
        }
        let a = &q.auxiliary;
        for (kind, singles, unions) in [
            (
                Kind::TerrainKey,
                &a.required_terrain_effect_keys,
                &a.required_terrain_effect_key_groups,
            ),
            (
                Kind::Rule,
                &a.required_special_rule_keys,
                &a.required_special_rule_key_groups,
            ),
            (
                Kind::Enemy,
                &a.required_enemy_lookup_keys,
                &a.required_enemy_lookup_key_groups,
            ),
        ] {
            if matches!(kind, Kind::Enemy) && !q.enemy_occurrence_groups.is_empty() {
                continue;
            }
            for &id in singles {
                add(kind, 0, ids(&[id]));
            }
            for group in unions {
                add(kind, 0, ids(group));
            }
        }
        if !a.terrain_row_indices.is_empty() {
            add(Kind::TerrainRow, 0, ids(&a.terrain_row_indices));
        }
        if !q.initial_challenge_counts.is_empty() {
            add(
                Kind::Attempts,
                0,
                q.initial_challenge_counts
                    .iter()
                    .map(|&n| [n.into(), 0, 0])
                    .collect(),
            );
        }
        for group in &q.effect_occurrences {
            let scope = match group.scope {
                OccurrenceScope::Any => 0,
                OccurrenceScope::Primary => 1,
                OccurrenceScope::Secondary => 2,
            };
            add(
                Kind::EffectOccurrence,
                scope,
                group
                    .alternatives
                    .iter()
                    .map(|a| [a.effect_id, a.minimum_roll_percent, 0])
                    .collect(),
            );
        }
        for group in &q.enemy_occurrence_groups {
            let mut rows = Vec::new();
            for item in group {
                let state = match item.state {
                    EnemyStateFilter::Any => 0,
                    EnemyStateFilter::Possessed => 1,
                    EnemyStateFilter::Curse => return Err("unsupported PC3 Curse criterion".into()),
                };
                let availability = match item.availability {
                    Availability::Any => 0,
                    Availability::Base => 1,
                    Availability::ExpeditionOnly => {
                        return Err("unsupported PC3 expedition criterion".into())
                    }
                };
                rows.extend(
                    item.lookup_keys
                        .iter()
                        .map(|&key| [key, 0, state | (availability << 8)]),
                );
            }
            add(Kind::EnemyOccurrence, 0, rows);
        }
        self.set(Section::Criteria, groups);
        self.set(Section::Alternatives, alternatives);
        Ok(())
    }
}

fn auxiliary_is_total(
    r: &Resources,
    p: Profile,
    ng: u8,
    modes: &[[u8; 32]],
    rules: &[[u8; 28]],
) -> bool {
    // Every reachable branch has a mode and an admissible terrain.
    let terrains = roster::terrains(r, p.revision);
    if (0..=2).any(|branch| {
        !modes.iter().any(|m| m[25] == branch)
            || !terrains.iter().any(|t| {
                let flags = word(t, 6);
                flags & 0x100 == 0
                    && (flags & 0x200 == 0 || ng >= 4)
                    && (branch == 2 || flags & 2 == 0)
            })
    }) {
        return false;
    }

    // A fitting positive cost leaves a nonnegative budget. At this ratio,
    // binary32 rounding cannot reduce a decrement below half the cost.
    let budgets = modes
        .iter()
        .flat_map(|m| (0..5).map(|i| float(m, 4 + i * 4)));
    let costs = r.roster(p.revision).iter().map(|e| float(e, 8));
    if !budgets.clone().all(f32::is_finite) || !costs.clone().all(|c| c.is_finite() && c > 0.0) {
        return false;
    }
    let max_budget = budgets.fold(0.0, f32::max);
    let min_cost = costs.fold(f32::INFINITY, f32::min);
    if 2.0 * f64::from(max_budget) / f64::from(min_cost) >= 65_536.0 {
        return false;
    }

    // Rule materialization can fail only on a missing selected detail.
    // Include every selectable column row regardless of Calamity gates.
    let details: BTreeSet<_> = r
        .selector_rows
        .rows()
        .iter()
        .map(|row| word(row, 24))
        .collect();
    rules.iter().all(|row| {
        let key = word(row, 8);
        key == 0
            || row[24] & 1 == 0
            || word(row, 10 + 2 * usize::from(ng - 1)) == 0
            || details.contains(&key)
    })
}
