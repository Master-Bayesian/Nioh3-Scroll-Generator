//! Fixed campaign soul-core sources and the separate collection-group grade draw.
use crate::equipment_drop_rng::{bin, draw, find_origin, Reinforcement};
use crate::equipment_reward::DropHeader;
use nioh3_domain::rng::LcgStream;
use std::sync::OnceLock;

type Reward = (u16, u16, u16, u8);
type LuckInterval = ([u32; 2], [Option<u32>; 8], u32);
type ProfileRow = (
    [u32; 6],
    u32,
    [u32; 5],
    [u16; 4],
    f32,
    [i16; 5],
    [u32; 6],
    [u32; 6],
    [f32; 2],
    Vec<LuckInterval>,
    u8,
);
type Catalog = (Vec<[u32; 8]>, Vec<Reward>, Vec<CoreProfile>);

struct CoreProfile {
    class: u8,
    mission: u16,
    challenge: u16,
    reward: u16,
    grade_weights: [u32; 5],
    base_level: u16,
    level_cap: u16,
    initial_cap: u16,
    plus_cap: u16,
    base_plus: f32,
    grade_offsets: [i16; 5],
    level_weights: [u32; 6],
    plus_weights: [u32; 6],
    correction_offset: f32,
    correction_width: f32,
    intervals: Vec<LuckInterval>,
    content: u8,
}

impl From<ProfileRow> for CoreProfile {
    fn from(
        (
            identity,
            _,
            grade_weights,
            limits,
            base_plus,
            grade_offsets,
            level_weights,
            plus_weights,
            correction,
            intervals,
            content,
        ): ProfileRow,
    ) -> Self {
        Self {
            class: identity[0] as u8,
            mission: identity[1] as u16,
            challenge: identity[2] as u16,
            reward: identity[4] as u16,
            grade_weights,
            base_level: limits[0],
            level_cap: limits[1],
            initial_cap: limits[2],
            plus_cap: limits[3],
            base_plus,
            grade_offsets,
            level_weights,
            plus_weights,
            correction_offset: correction[0],
            correction_width: correction[1],
            intervals,
            content,
        }
    }
}

fn catalog() -> Option<&'static Catalog> {
    static TABLE: OnceLock<Option<Catalog>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let (grades, rewards, rows): (Vec<[u32; 8]>, Vec<Reward>, Vec<ProfileRow>) =
                serde_json::from_slice(include_bytes!("pc202_soul_drop_sources.json")).ok()?;
            Some((
                grades,
                rewards,
                rows.into_iter().map(CoreProfile::from).collect(),
            ))
        })
        .as_ref()
}

/// Native menu costs for the conservative case where all requested levels
/// are already covered by the acquired group level or the character statistic.
type MenuTable = (Vec<[u32; 3]>, Vec<(u32, u32, f32)>, Vec<(u16, u32)>);

pub fn menu_cost(
    group: u16,
    covered_level: u16,
    birth_level: u16,
    header: DropHeader,
    menu_journey: u8,
    final_count: u16,
    commits: u16,
) -> Option<u64> {
    static TABLE: OnceLock<Option<MenuTable>> = OnceLock::new();
    let (levels, grades, groups) = TABLE
        .get_or_init(|| serde_json::from_slice(include_bytes!("pc202_soul_menu_prices.json")).ok())
        .as_ref()?;
    let &(refresh, commit_base, factor) = grades.get(usize::from(header.rarity))?;
    let displayed = header.level;
    let plus_cap = [0u16, 5, 15, 30, 45, 120]
        .get(usize::from(menu_journey))
        .copied()?;
    let refreshes = final_count.wrapping_sub(commits);
    let level_price = levels.get(usize::from(displayed.min(180)))?[1];
    let plus_price = levels.get(usize::from(header.plus.min(plus_cap)))?[2];
    let each_commit = u64::from(commit_base)
        + if header.rarity > 2 {
            u64::from(level_price) + u64::from(plus_price)
        } else {
            0
        };
    let mut cost = u64::from(refreshes) * u64::from(refresh) + u64::from(commits) * each_commit;
    if birth_level == displayed {
        return Some(cost);
    }
    if birth_level > displayed || displayed > covered_level {
        return None;
    }
    let i = groups.binary_search_by_key(&group, |&(id, _)| id).ok()?;
    let mult = groups[i].1;
    for target in birth_level + 1..=displayed {
        let delta = levels.get(usize::from(target))?[0]
            .checked_sub(levels.get(usize::from(target - 1))?[0])?;
        cost += u64::from((delta.checked_mul(mult)? as f32 * factor) as u32);
    }
    Some(cost)
}

#[derive(Clone, Copy)]
pub struct CoreSource {
    profile: &'static CoreProfile,
    reward: Reward,
}

#[derive(Clone, Copy)]
pub struct CoreDropState {
    pub rank: u8,
    pub max_plus: u16,
    pub divine: bool,
    pub highest_grade: u8,
    pub seen: [u8; 4],
}

pub fn sources(item: u16, class: u8) -> impl Iterator<Item = CoreSource> {
    catalog()
        .into_iter()
        .flat_map(move |(_, rewards, profiles)| {
            profiles
                .iter()
                .filter(move |p| p.class == class)
                .flat_map(move |profile| {
                    rewards
                        .iter()
                        .copied()
                        .filter(move |r| r.1 == item && r.0 == profile.reward)
                        .map(move |reward| CoreSource { profile, reward })
                })
        })
}

/// Fixed campaign tasks are traversed by unsigned spawn key. Removing a chosen
/// 16-byte task pair preserves the order of every remaining weight interval.
fn campaign_elites(seed: u32) -> Option<Vec<u32>> {
    use nioh3_domain::rng::Mt19937;
    static WEIGHTS: OnceLock<Option<Vec<(u32, u32)>>> = OnceLock::new();
    let mut weights = WEIGHTS
        .get_or_init(|| {
            serde_json::from_slice(include_bytes!("pc202_campaign_elite_weights.json")).ok()
        })
        .as_ref()?
        .clone();
    let mut mt = Mt19937::new(seed);
    mt.u32();
    mt.u32();
    let count = if mt.inclusive(33) < 27 { 3 } else { 2 };
    let mut selected = Vec::with_capacity(count);
    for _ in 0..count {
        let sum: u32 = weights.iter().map(|r| r.1).sum();
        let ticket = mt.inclusive(sum.checked_sub(1)?);
        let i = bin(ticket, &weights.iter().map(|r| r.1).collect::<Vec<_>>())?;
        selected.push(weights.remove(i).0);
    }
    Some(selected)
}

impl CoreSource {
    pub fn normal_placement(self, world_seed: Option<u32>) -> bool {
        match (
            self.profile.mission,
            self.profile.class,
            self.profile.challenge,
        ) {
            (0xb3fe, 2, 340) => true,
            (0x0f7f, 3, 416) => world_seed
                .filter(|&s| s != 0)
                .and_then(campaign_elites)
                .is_some_and(|elites| !elites.contains(&95657)),
            _ => false,
        }
    }

    pub fn mission(self) -> u16 {
        self.profile.mission
    }
    pub fn challenge(self) -> u16 {
        self.profile.challenge
    }
    pub fn required_content(self) -> Option<u8> {
        (self.profile.content != 0).then_some(self.profile.content)
    }
    pub fn group(self) -> u16 {
        self.reward.2
    }

    /// Replay the provisional grade, reinforcement, level, fixed reward and
    /// descending collection-grade trials on the same 32-bit parent stream.
    fn issue(
        self,
        start: u32,
        state: CoreDropState,
        floor: u32,
        force: u32,
        chance: u32,
    ) -> Option<(DropHeader, u32, u32)> {
        let p = self.profile;
        let class = p.class;
        let mut rng = LcgStream::new(start);
        if draw(&mut rng, 10000) >= chance {
            return None;
        }
        let forced = state.divine && force > 0 && draw(&mut rng, 10000) < force;
        let ticket = floor + draw(&mut rng, 10001 - floor);
        let mut sum = 0;
        let normal = p.grade_weights.iter().position(|&weight| {
            sum += weight;
            weight > 0 && ticket <= sum
        })?;
        let provisional = if forced {
            4
        } else if state.divine {
            normal
        } else {
            normal.min(3)
        };
        let mut plus = Reinforcement {
            base: p.base_plus,
            initial_cap: p.initial_cap,
            absolute_cap: p.plus_cap,
            offset: p.correction_offset,
            half_width: p.correction_width,
            correction: state.rank >= class,
            statistic: state.max_plus,
        }
        .roll(&mut rng, &p.plus_weights)?;
        let shift = bin(draw(&mut rng, 10000), &p.level_weights[..5])? as i32 - 2;
        let mut level = (i32::from(p.base_level) + i32::from(p.grade_offsets[provisional]) + shift)
            .clamp(1, i32::from(p.level_cap)) as u16;
        if draw(&mut rng, 10000) < p.level_weights[5] {
            level += 10;
        }
        rng.u16(); // The one-entry reward table consumes its weight draw.
        let table = &catalog()?.0;
        let mut rarity = 0;
        for i in (1..=state.highest_grade).rev() {
            let row = table.get(usize::from(i))?;
            let count = if i <= 3 {
                u32::from(state.seen[usize::from(i - 1)])
            } else {
                0
            };
            let extra = u32::from(count >= 2) * row[2]
                + u32::from(count >= 3) * row[3]
                + u32::from(count >= 4) * row[4]
                + count.saturating_sub(4) * row[5];
            let threshold = if self.reward.3 != 0 && class >= 3 {
                row[7]
            } else {
                row[1]
            };
            if draw(&mut rng, 10001 - floor) < threshold + extra.min(row[6]) {
                rarity = i;
                break;
            }
        }
        let seed = rng.u16();
        let issued = rng.state();
        if rarity < 3 {
            plus = 0;
        }
        if rarity == 3 && plus > 0 {
            rng.u16();
        } // The R3 post-roll excludes mode 9 from clearing +.
        Some((
            DropHeader {
                seed,
                level,
                plus,
                rarity,
            },
            issued,
            rng.state(),
        ))
    }

    /// The optional force may change the number of draws. Each feasible clock
    /// must have a witness for this character. Within one clock both rarity
    /// lotteries are monotone in the luck floor; test both ends of its domain.
    pub fn admits(self, header: DropHeader, state: CoreDropState, stone_bonus: u32) -> bool {
        if state.highest_grade > 4
            || header.rarity > state.highest_grade
            || header.level > self.profile.level_cap + 10
            || header.plus > self.profile.plus_cap
            || (header.rarity < 3 && header.plus != 0)
        {
            return false;
        }
        let covers = |low: u32, high: u32| {
            !self.profile.intervals.is_empty()
                && self
                    .profile
                    .intervals
                    .iter()
                    .all(|(floors, prior, chance)| {
                        find_origin(
                            header.seed,
                            &[11, 9, 10, 12, 13, 14, 15, 8, 7, 6],
                            0..=u16::MAX,
                            |start, end| {
                                campaign_prefix(start, prior).is_some()
                                    && floors.iter().all(|&floor| {
                                        [low, high].into_iter().all(|force| {
                                            self.issue(start, state, floor, force, *chance)
                                                .is_some_and(|(out, at_seed, _)| {
                                                    out == header && at_seed == end
                                                })
                                        })
                                    })
                            },
                        )
                        .is_some()
                    })
        };
        if !state.divine {
            return covers(0, 0);
        }
        if stone_bonus == 0 {
            covers(0, 0) && covers(1, 525)
        } else {
            covers(stone_bonus, stone_bonus + 525)
        }
    }
}

/// Reach the selected slot from slot zero of this placed enemy. Empty reward
/// keys skip the draw. A present zero-probability key still advances the stream.
fn campaign_prefix(mut before: u32, prior: &[Option<u32>; 8]) -> Option<u32> {
    use crate::equipment_drop_rng::scaled;
    use nioh3_domain::rng::A_INV;
    for &threshold in prior.iter().rev().flatten() {
        if scaled((before >> 16) as u16, 10000) < threshold {
            return None;
        }
        before = before.wrapping_sub(1).wrapping_mul(A_INV);
    }
    Some(before)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_same_placed_enemy_changes_elite_status_with_the_saved_world_seed() {
        let examples: Vec<(u32, Vec<u32>, bool)> = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_campaign_elite_v202.json"
        ))
        .unwrap();
        let source = sources(0x3da6, 3).next().unwrap();
        for (seed, selected, normal) in examples {
            assert_eq!(campaign_elites(seed), Some(selected));
            assert_eq!(source.normal_placement(Some(seed)), normal);
        }
        assert!(source.normal_placement(Some(0xae0e0001)));
        assert!(!source.normal_placement(Some(0x000f0001)));
        assert!(!source.normal_placement(None));
    }

    #[test]
    fn two_native_campaign_items_retain_the_exact_parent_clock() {
        let evidence: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_ranked_issuance_v202.json"
        ))
        .unwrap();
        let cases: Vec<[u32; 12]> = serde_json::from_value(evidence["core"].clone()).unwrap();
        assert_eq!(cases.len(), 40);
        for [item, seed, challenge, interval, root, start, force, floor, level, plus, at_seed, after] in
            cases
        {
            let (class, seen) = match challenge {
                416 => (3, [1, 1, 2, 0]),
                340 => (2, [1, 1, 1, 0]),
                _ => panic!("unsupported fixture"),
            };
            let source = sources(item as u16, class).next().unwrap();
            let state = CoreDropState {
                rank: 3,
                max_plus: 8,
                divine: true,
                highest_grade: 3,
                seen,
            };
            let expected = DropHeader {
                seed: seed as u16,
                rarity: 3,
                level: level as u16,
                plus: plus as u16,
            };
            assert_eq!(u32::from(source.challenge()), challenge);
            let (_, prior, chance) = &source.profile.intervals[interval as usize];
            assert_eq!(campaign_prefix(start, prior), Some(root));
            assert_eq!(
                source.issue(start, state, floor, force, *chance),
                Some((expected, at_seed, after))
            );
            assert_ne!(
                source.issue(
                    start,
                    CoreDropState {
                        highest_grade: 2,
                        ..state
                    },
                    floor,
                    force,
                    *chance
                ),
                Some((expected, at_seed, after))
            );
        }
    }

    #[test]
    fn paid_refreshes_level_change_and_commit_share_one_wallet() {
        let header = DropHeader {
            seed: 0x3b90,
            rarity: 3,
            level: 170,
            plus: 0,
        };
        let check = |count, commits| menu_cost(0x4611, 170, 167, header, 3, count, commits);
        assert_eq!(check(0, 0), Some(37440));
        assert_eq!(check(70, 0), Some(37440 + 70 * 15000));
        assert_eq!(check(71, 1), Some(37440 + 70 * 15000 + 24252));
        assert_eq!(menu_cost(0x4611, 166, 167, header, 3, 71, 1), None);
    }
}
