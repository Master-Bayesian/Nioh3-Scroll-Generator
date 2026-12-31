//! Bounded B1 consumers. Inputs at each boundary are explicit. In particular,
//! a completed preview never overwrites the stage-one slot array.
use crate::{
    catalog::{long, word},
    check,
    equipment_rules::{progress_bin, Grade, NormalizedSlot},
    resources::{float, EnemyDatabase, Resources},
    Result, Revision,
};
pub use crate::{equipment_rules::mode_gate, math::Stream};
pub const DISPLAY_MASK: u32 = 0x0fff_ffff;
pub const CALAMITY: u16 = 0xd523;
#[derive(Debug, Clone, Copy)]
pub struct GeneratedSlot {
    pub id: u16,
    pub roll: u8,
    pub category: u8,
}
pub type Pool = Vec<(u16, u32)>;
pub fn effective_level(level: u16, flags: u32) -> u16 {
    if flags & 0x200000 != 0 {
        0
    } else {
        level.min(200)
    }
}
pub fn playthrough(id: u16) -> Result<u8> {
    match id {
        0x1e82 => Ok(1),
        0x516d => Ok(2),
        0xe604 => Ok(3),
        0xdd82 | CALAMITY => Ok(4),
        _ => Err("unknown scroll".into()),
    }
}
pub fn playthrough_vector(state: &[u8], selector: u8) -> Result<[i32; 4]> {
    let index = match selector {
        6 => 4,
        0..=5 => usize::from(selector),
        _ => return Err("unsupported selector".into()),
    };
    let get = |p| crate::archive::read32(state, p + 4 * index).map(|v| v as i32);
    let (a, b, c) = (get(0x204)?, get(0x224)?, get(0x244)?);
    Ok([a, b, c, a.max(b).max(c)])
}
pub fn assembly_seed(id: u16, seed: u32, extra: bool) -> u32 {
    if id == CALAMITY {
        seed | 1 << 28 | u32::from(extra) << 29
    } else {
        seed
    }
}
pub fn assembly_grade(g: u8, gate9: bool) -> u8 {
    g.clamp(3, 4 + u8::from(gate9))
}
pub fn assembly_revision(rev: u8) -> Result<Revision> {
    Revision::read(if rev == 0 { 2 } else { rev })
}
pub fn seed_mask(seed: u32) -> u8 {
    if seed & 1 << 28 == 0 {
        1
    } else if seed & 1 << 29 == 0 {
        2
    } else {
        4
    }
}
pub fn grace_mask(id: u16, seed: u32) -> u8 {
    if id == CALAMITY {
        seed_mask(seed | 1 << 28)
    } else {
        1
    }
}
pub fn incomplete(slots: &[[u8; 24]; 7]) -> bool {
    slots.iter().any(|s| s[14] & 128 != 0)
}
/// Slots admitted by the first-clear loop, in record order. Stop when a
/// replacement sets bit 2. The caller owns the preallocated destination.
pub fn completion_candidates(slots: &[[u8; 24]; 7]) -> impl Iterator<Item = usize> + '_ {
    slots
        .iter()
        .enumerate()
        .filter(|(_, s)| word(*s, 0) != 0 && s[13] & 64 == 0 && s[14] & 6 == 0)
        .map(|(i, _)| i)
}
pub fn first_clear(slots: &[[u8; 24]; 7]) -> Option<usize> {
    completion_candidates(slots).next()
}
pub fn prior_ids(slots: &[[u8; 24]; 7], target: usize) -> Vec<u32> {
    slots
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != target && word(*s, 0) != 0)
        .map(|(_, s)| long(s, 4))
        .filter(|&k| k != 1 && k != u32::MAX)
        .collect()
}
#[derive(Debug, PartialEq, Eq)]
pub enum FirstClear {
    Keep,
    Fill {
        temporary_grade: u8,
        placeholder: usize,
        target: usize,
        restore_grade: u8,
    },
}
pub fn r4_fill(slots: &[[u8; 24]; 7]) -> FirstClear {
    let n = slots.iter().filter(|s| word(*s, 0) != 0).count();
    if n < 6 {
        if let Some(i) = slots
            .iter()
            .position(|s| word(s, 0) != 0 && long(s, 4) == 1)
        {
            return FirstClear::Fill {
                temporary_grade: 5,
                placeholder: i,
                target: n,
                restore_grade: 4,
            };
        }
    }
    FirstClear::Keep
}
pub fn reroll_seed(
    seed: u32,
    g: Grade,
    slot: u8,
    counter: u16,
    entries: [(u32, u8); 7],
) -> Result<(u32, Stream)> {
    check(slot < 7, "slot index")?;
    let d = seed & DISPLAY_MASK;
    let c = u32::from(counter);
    let i = u32::from(slot);
    let mut state = d
        .wrapping_add(c)
        .wrapping_add(u32::from(g.get()) * c * (d >> 16))
        .wrapping_add(7 * (i << 16));
    for (id, roll) in entries {
        state = state.wrapping_add(id.wrapping_mul(u32::from(roll.min(100))))
    }
    let mut rng = Stream::new(state);
    for _ in 0..((i + c) & 31) {
        rng.high_word();
    }
    Ok((state, rng))
}
/// The caller supplies the tested attempt-preservation gate's threshold.
pub fn preserve_attempt(seed: u32, counter: u16, threshold: u32) -> bool {
    if threshold == 0 {
        return false;
    }
    let z = (seed & DISPLAY_MASK) + 1 + u32::from(counter);
    let y = z * 9;
    let mut g = Stream::new((y ^ (y >> 11)).wrapping_mul(0x8001).wrapping_add(z >> 16));
    g.index(10000);
    g.index(10000) < threshold
}
#[derive(Debug, PartialEq, Eq)]
pub struct PaintingTicket {
    pub draw: u32,
    pub threshold: u32,
    pub state: u32,
}
impl PaintingTicket {
    pub fn accepted(&self) -> bool {
        self.draw < self.threshold
    }
}
pub fn painting_target(occupied: [bool; 7]) -> Option<usize> {
    let i = occupied.iter().filter(|&&b| b).count();
    (occupied.get(i) == Some(&false)).then_some(i)
}
pub fn painting_flags(flags: u32, filled: bool) -> u32 {
    flags | (u32::from(filled) << 29)
}
pub fn failed_pity(pity: u8) -> u8 {
    pity.saturating_add(1)
}
pub fn draw_weighted(pool: &[(u16, u32)], rng: &mut Stream) -> Result<u16> {
    let sum = pool
        .iter()
        .try_fold(1u32, |s, p| s.checked_add(p.1))
        .ok_or("weight overflow")?;
    check(!pool.is_empty(), "empty pool")?;
    let mut t = rng.index(sum);
    for &(id, w) in pool {
        if t <= w {
            return Ok(id);
        }
        t -= w
    }
    Err("invalid draw".into())
}
#[derive(Debug, Clone, Copy)]
pub struct WeightContext {
    pub ng: u8,
    pub rarity: u8,
    pub selector: u32,
    pub progress: [i32; 4],
}
#[derive(Debug, Clone, Copy)]
pub struct ScrollContext {
    pub item: u16,
    pub grade: Grade,
}
impl ScrollContext {
    pub fn new(item: u16, grade: u8) -> Result<Self> {
        playthrough(item)?;
        check(grade >= 3, "invalid scroll grade")?;
        Ok(Self {
            item,
            grade: Grade::new(grade)?,
        })
    }
    /// Mark the caller-selected slot in the generation array. The native
    /// instruction does not itself choose the index.
    pub fn mark_slot(self, slot: &mut SlotRequest) {
        slot.special = self.item == CALAMITY;
    }
    pub fn weight(self) -> Result<WeightContext> {
        Ok(WeightContext {
            ng: playthrough(self.item)?,
            rarity: self.grade.get(),
            selector: 0,
            progress: [9999; 4],
        })
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct SlotRequest {
    pub bonus: bool,
    pub special: bool,
}
/// Bit zero of the scroll slot word at +0x14 selects the special effect pool.
pub const SPECIAL_POOL_TAIL_BIT: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub enum CandidateSlot {
    Stage(SlotRequest),
    Replacement { special: bool },
}

impl CandidateSlot {
    pub fn replacement(tail_1: u32) -> Self {
        Self::Replacement {
            special: tail_1 & SPECIAL_POOL_TAIL_BIT != 0,
        }
    }

    pub fn matches(self, flags: u32, starred: bool) -> bool {
        let special = flags & 0x0400 != 0;
        match self {
            Self::Stage(request) => special == request.special && starred == request.bonus,
            Self::Replacement { special: requested } => special == requested,
        }
    }
}

#[derive(Debug)]
pub struct CandidateFilter<'a> {
    pub column: u16,
    pub old: Option<u16>,
    pub prior_groups: &'a [u16],
    pub caps: &'a [u8; 32],
    pub slot: CandidateSlot,
}
#[derive(Debug, Clone, Copy)]
pub struct RosterContext {
    pub revision: Revision,
    pub ng: u8,
    pub seed: u32,
    pub terrain: u8,
    pub selector: u8,
    pub terrain_gate: bool,
    pub kind: bool,
    pub database: EnemyDatabase,
}
#[derive(Debug, Clone, Copy)]
pub struct Blocked {
    pub payload: u32,
    pub flag: u8,
    pub key: u16,
}
#[derive(Debug, Clone, Copy)]
pub struct Position {
    pub mask: u16,
    pub terrain: u8,
    pub sync: u8,
    pub flags: u16,
}
impl From<&[u8; 6]> for Position {
    fn from(r: &[u8; 6]) -> Self {
        Self {
            mask: word(r, 0),
            terrain: r[2],
            sync: r[3],
            flags: word(r, 4),
        }
    }
}
pub fn position_parent(
    rows: &[Position],
    terrain: u8,
    first: bool,
    rng: &mut Stream,
) -> [usize; 6] {
    std::array::from_fn(|j| {
        let n = rows
            .iter()
            .filter(|r| {
                r.terrain == terrain
                    && r.sync != 0
                    && (!first || r.flags == 0)
                    && r.mask & (1 << j) != 0
            })
            .count();
        if n > 1 {
            rng.high_word();
        }
        n
    })
}
impl Resources {
    pub fn bonus_rows(&self, key: u16) -> &[[u8; 84]] {
        let rows = self.bonus_curve.rows();
        &rows[rows.partition_point(|r| word(r, 80) < key)
            ..rows.partition_point(|r| word(r, 80) <= key)]
    }
    pub fn bonus_value(&self, key: u16, pos: i32, ch: u16) -> Result<f32> {
        let rows = self.bonus_rows(key);
        // The last four bytes are the key and column count, never a float.
        if rows.iter().any(|row| !(1..=18).contains(&word(row, 82))) {
            return Err("invalid bonus column count".into());
        }
        let read = |r: &[u8; 84]| float(r, 8 + 4 * usize::from(ch.min(word(r, 82) - 1)));
        let i = rows.partition_point(|r| (long(r, 4) as i32) < pos);
        if i == 0 {
            return rows.first().map(read).ok_or("unknown bonus".into());
        }
        let a = &rows[i - 1];
        let x = long(a, 4) as i32;
        let Some(b) = rows.get(i) else {
            return Ok(read(a));
        };
        let t = (pos - x) as f32 / ((long(b, 4) as i32) - x) as f32;
        Ok(read(a) + (read(b) - read(a)) * t)
    }
    pub fn bonus_count(&self, grade: u8, exp: u32) -> u8 {
        if grade > 5 {
            return 0;
        }
        let v = |r: &[u8; 84]| float(r, 8 + 4 * usize::from(grade)) as u32;
        let n = self
            .bonus_rows(0x3464)
            .iter()
            .take_while(|r| exp >= v(r) * 100)
            .count();
        n.checked_sub(1)
            .and_then(|i| self.bonus_rows(0x5dc1).get(i))
            .map_or(0, |r| v(r) as u8)
    }
    pub fn roll(&self, g: Grade, rng: &mut Stream) -> Result<u8> {
        self.roll_from_indices(g, rng.index(46), rng.index(46))
    }
    /// Evaluate the roll once both 46-entry lottery indices are known.
    pub fn roll_from_indices(&self, g: Grade, j: u32, k: u32) -> Result<u8> {
        check(j < 46 && k < 46, "roll indices")?;
        let row = self.rarity(g.get())?;
        let (lo, hi) = (long(row, 28), long(row, 32));
        Ok((lo as f32 + ((hi - lo) * (j + k + 10 * u32::from(j == k))) as f32 / 100.0) as u8)
    }
    pub fn weight_slot(&self, id: u16, mode: u8, reveal: bool) -> Result<u16> {
        let row = self
            .selector_headers
            .rows()
            .iter()
            .find(|r| r[16] == mode)
            .ok_or("unknown mode")?;
        Ok(if row[17] & 1 != 0 {
            61 + u16::from(reveal)
        } else if reveal {
            60
        } else {
            word(self.item(id)?, 348)
        })
    }
    pub fn weight_factor(&self, x: &[u8; 216], ctx: WeightContext) -> Result<f32> {
        let need = i32::from(word(x, 84));
        if ctx.progress[progress_bin(need)] < need {
            return Ok(0.0);
        }
        let g = match ctx.rarity {
            0..=5 => float(x, 40 + 4 * usize::from(ctx.rarity)),
            255 => (0..4)
                .map(|i| float(x, 40 + 4 * i))
                .fold(f32::NEG_INFINITY, f32::max),
            _ => 1.0,
        };
        let mult = float(
            x,
            match ctx.ng {
                3 => 72,
                4 => 76,
                _ => 68,
            },
        );
        let selector = u32::from(word(x, 86));
        let adjust = if ctx.ng >= 5 && selector != 0 {
            self.param(if selector == ctx.selector {
                0x415
            } else {
                0xa6d1
            })?
        } else {
            1.0
        };
        Ok(mult * g * adjust)
    }
    pub fn effect_weight(&self, x: &[u8; 216], column: u16, ctx: WeightContext) -> Result<u32> {
        if column >= 64 {
            return Ok(0);
        }
        Ok((self.weight_factor(x, ctx)?
            * (100 * u32::from(word(x, 88 + 2 * usize::from(column)))) as f32) as u32)
    }
    pub fn grace_pool(&self, ctx: WeightContext, mask: u8, kind: u32, hell: bool) -> Result<Pool> {
        let mut out = vec![];
        for x in self.effect.rows() {
            let f = long(x, 28);
            if f & 2 != 0 && mode_gate(f, word(x, 80), kind, hell, mask) {
                let w = (self.weight_factor(x, ctx)? * 1000.0) as u32;
                if w > 0 {
                    out.push((word(x, 0), w))
                }
            }
        }
        Ok(out)
    }
    pub fn capacities(&self, g: Grade) -> [u8; 32] {
        let mut caps = [0; 32];
        for r in self.category.rows() {
            let c = usize::from(word(r, 8));
            let n = word(r, 24 + 2 * usize::from(g.get()));
            caps[c] = if c == 26 { n } else { n.min(word(r, 92)) } as u8;
        }
        caps
    }
    pub fn fixed_category(&self, id: u16, flags: u8) -> Result<u8> {
        Ok(flags & 192 | word(self.group(word(self.effect(id)?, 2))?, 36) as u8)
    }
    pub fn category_pool(&self, g: Grade, used: &[u8; 32]) -> Result<Pool> {
        let mut pool = vec![];
        for x in self.category.rows() {
            let c = word(x, 8);
            let count = used[usize::from(c)];
            if u16::from(count) >= word(x, 92).min(word(x, 24 + 2 * usize::from(g.get()))) {
                continue;
            }
            let m = self
                .category_count_multiplier
                .rows()
                .iter()
                .find(|r| word(*r, 28) == word(x, 94))
                .ok_or("unknown multiplier")?;
            check(count < 7, "category count")?;
            pool.push((
                c,
                (f32::from(word(x, 90)) * float(m, 4 * usize::from(count))) as u32,
            ));
        }
        Ok(pool)
    }
    pub fn category_allocator(
        &self,
        g: Grade,
        used: &mut [u8; 32],
        flags: u8,
        rng: &mut Stream,
    ) -> Result<u8> {
        let c = draw_weighted(&self.category_pool(g, used)?, rng)?;
        used[usize::from(c)] += 1;
        Ok(flags & 192 | c as u8)
    }
    pub fn candidates(&self, ctx: ScrollContext, filter: CandidateFilter<'_>) -> Result<Pool> {
        check(
            (59..=62).contains(&filter.column),
            "invalid scroll weight column",
        )?;
        let school = long(self.item(ctx.item)?, 176);
        let weight = ctx.weight()?;
        let mut out = vec![];
        'row: for x in self.effect.rows().iter().skip(1) {
            if !x[206..214].iter().any(|&b| b != 0) {
                continue;
            }
            let key = word(x, 2);
            let flags = long(x, 28);
            if Some(word(x, 0)) == filter.old
                || flags & 64 == 0
                || !filter.slot.matches(flags, x[32] & 8 != 0)
                || flags & 4 != 0 && school & 2048 == 0
                || flags & 8 != 0 && school & 4096 == 0
            {
                continue;
            }
            let group = self.group(key)?;
            if filter.caps[usize::from(word(group, 36))] == 0 {
                continue;
            }
            for &prior in filter.prior_groups {
                let p = self.group(prior)?;
                if key == prior || [84, 88].iter().any(|&k| long(p, k) & long(group, k) != 0) {
                    continue 'row;
                }
            }
            let w = self.effect_weight(x, filter.column, weight)?;
            if w != 0 {
                out.push((word(x, 0), w))
            }
        }
        Ok(out)
    }
    pub fn stage_count(&self, g: Grade) -> Result<usize> {
        Ok(long(self.rarity(g.get())?, 76) as usize)
    }
    pub fn stage_random_slots(
        &self,
        ctx: ScrollContext,
        requests: &[SlotRequest],
        rng: &mut Stream,
    ) -> Result<Vec<Option<GeneratedSlot>>> {
        // The B1 block can be replayed on its own (all slots), or after
        // 0x202814 reserved one slot for a Grace. Never roll a discarded suffix.
        let count = self.stage_count(ctx.grade)?;
        check(
            requests.len() == count || (ctx.grade.get() >= 4 && requests.len() + 1 == count),
            "stage slot count",
        )?;
        let mut groups = vec![];
        let mut caps = self.capacities(ctx.grade);
        let mut out = vec![];
        for &req in requests {
            let make = |stage| {
                self.candidates(
                    ctx,
                    CandidateFilter {
                        old: None,
                        column: 59,
                        prior_groups: &groups,
                        caps: &caps,
                        slot: CandidateSlot::Stage(stage),
                    },
                )
            };
            let mut pool = make(req)?;
            if pool.is_empty() && req.bonus {
                pool = make(SlotRequest {
                    bonus: false,
                    ..req
                })?
            }
            if pool.is_empty() {
                out.push(None);
                continue;
            }
            let id = draw_weighted(&pool, rng)?;
            let roll = self.roll(ctx.grade, rng)?;
            let group = word(self.effect(id)?, 2);
            let category = word(self.group(group)?, 36) as u8;
            groups.push(group);
            caps[usize::from(category)] -= 1;
            out.push(Some(GeneratedSlot { id, roll, category }));
        }
        Ok(out)
    }
    pub fn replacement(
        &self,
        pool: &[(u16, u32)],
        g: Grade,
        level: u16,
        rng: &mut Stream,
    ) -> Result<(u16, NormalizedSlot)> {
        let id = draw_weighted(pool, rng)?;
        Ok((
            id,
            self.normalize_slot(id, self.roll(g, rng)?, g.value_level(level), false, false)?,
        ))
    }
    pub fn painting_eligible(&self, g: u8, n: usize) -> bool {
        self.rarity(g)
            .is_ok_and(|r| n < (long(r, 76) as usize + usize::from(g >= 4)))
    }
    /// PC 3.0.1.0 RVA 0x25052D0, entered after the actual ordinary slots.
    /// The caller supplies ctx+0x20 as a fraction, not a percentage.
    pub fn is_unfinished_masterpiece(
        &self,
        revision: Revision,
        grade: Grade,
        bonus: f32,
        rng: &mut Stream,
    ) -> Result<bool> {
        if grade.get() > 3 + u8::from(revision == Revision::Expanded) {
            return Ok(false);
        }
        let threshold = ((self.param(0xd254)? * 0.01_f32 + bonus) * 10000.0) as u32;
        Ok(rng.index(10000) < threshold)
    }

    /// 0x24FF100 replays the first pity+1 draws. The subsequent Grace
    /// lottery at 0x2504E44 restarts the same stream, even after failures.
    /// Return the Grace word and the one-based success attempt from zero pity.
    pub fn finishing_ticket(&self, seed: u32) -> Result<Option<(u16, u16)>> {
        let base = self.param(0x60cb)? * 0.01_f32;
        let step = self.param(0x32e1)? * 0.01_f32;
        let cap = self.param(0x3534)? * 0.01_f32;
        let mut rng = Stream::new(seed & DISPLAY_MASK);
        // At the reader cap, a further failure repeats the same ticket.
        for pity in 0..=100u8 {
            let threshold = (cap.min(base + f32::from(pity) * step) * 10000.0) as u32;
            if rng.index(10000) < threshold {
                let word = Stream::new(seed & DISPLAY_MASK).high_word() as u16;
                return Ok(Some((word, u16::from(pity) + 1)));
            }
        }
        Ok(None)
    }
    /// Evaluate a single Finishing Touches (`画龙点睛`, 0x24FF100) lottery at
    /// the stored pity (`slot[id==1]+0x0C`, clamped to 0..=100 per 0x2502510).
    pub fn finishing_ticket_at(&self, seed: u32, pity: u8) -> Result<PaintingTicket> {
        let pity = pity.min(100);
        let base = self.param(0x60cb)? * 0.01_f32;
        let step = self.param(0x32e1)? * 0.01_f32;
        let cap = self.param(0x3534)? * 0.01_f32;
        let threshold = (cap.min(base + f32::from(pity) * step) * 10000.0) as u32;
        let mut rng = Stream::new(seed & DISPLAY_MASK);
        for _ in 0..pity {
            rng.high_word();
        }
        Ok(PaintingTicket {
            draw: rng.index(10000),
            threshold,
            state: rng.state(),
        })
    }
    pub fn painting_ticket(&self, seed: u32, pity: u8) -> Result<PaintingTicket> {
        let pct = |k| self.param(k).map(|x| x * 0.01);
        let threshold =
            (10000.0 * pct(0x3472)?.min(pct(0xd56f)? + f32::from(pity) * pct(0xaa65)?)) as u32;
        let mut g = Stream::new(!(seed & DISPLAY_MASK));
        for _ in 0..pity {
            g.high_word();
        }
        Ok(PaintingTicket {
            draw: g.index(10000),
            threshold,
            state: g.state(),
        })
    }
}

impl Resources {
    pub fn empty_selector_flags(
        &self,
        rev: Revision,
        seed: u32,
        mode: u8,
    ) -> Result<([u8; 4], u32)> {
        let (modes, keys) = match rev {
            Revision::Original => (&self.modes_original, [0x7b8f, 0x6313, 0xd1ee]),
            Revision::Expanded => (&self.modes_expanded, [0x5a, 0x383e, 0xe39]),
        };
        let row = modes
            .rows()
            .iter()
            .find(|r| r[24] == mode)
            .ok_or("unknown mode")?;
        let mut g = Stream::new(((seed >> 3) & 0x1e3c78f) | ((seed & 0xe1c387) << 4));
        let mut flags = [0; 4];
        for (i, k) in keys.into_iter().enumerate() {
            flags[i + 1] = u8::from(g.index(10000) < self.param(k)? as u32)
        }
        if row[25] == 0 {
            flags[3] = 0
        }
        Ok((flags, g.state()))
    }
    pub fn roster_pools(&self, c: RosterContext) -> Result<[Vec<usize>; 5]> {
        check((1..=5).contains(&c.ng), "unknown difficulty")?;
        let terrain = match c.revision {
            Revision::Original => &self.terrain_original,
            Revision::Expanded => &self.terrain_expanded,
        };
        let t = terrain
            .rows()
            .iter()
            .find(|x| x[8] == c.terrain)
            .ok_or("unknown terrain")?;
        let bad = u16::from(word(t, 4) != 0) | ((word(t, 6) & 3) << 1);
        let mut pools: [Vec<usize>; 5] = Default::default();
        for (i, x) in self.roster(c.revision).iter().enumerate() {
            let key = long(x, 4);
            let role = x[21];
            let special = matches!(role, 4 | 5);
            if (x[18] >> (c.ng - 1)) & 1 == 0
                || word(x, 16) & bad != 0
                || key == 0xbb7a1 && c.seed & (1 << 28) == 0
            {
                continue;
            }
            if c.selector != 0 && !special {
                if x[20] != c.selector {
                    continue;
                }
            } else {
                if c.terrain_gate && x[22] != 0 && x[22] != t[9] {
                    continue;
                }
                let matches = self
                    .enemy(c.database, key)
                    .map_or(c.kind, |e| matches!(long(e, 128), 0 | 3));
                if c.kind && !matches || !c.kind && matches && !special {
                    continue;
                }
            }
            if special {
                pools[usize::from(role - 3)].push(i)
            } else {
                pools[0].push(i);
                pools[if matches!(role, 0 | 2) { 3 } else { 4 }].push(i)
            }
        }
        Ok(pools)
    }
    pub fn blocked(&self, rev: Revision, index: usize) -> Result<Blocked> {
        let r = self.roster(rev).get(index).ok_or("roster index")?;
        let aux = self.aux.rows().iter().find(|a| word(*a, 4) == word(r, 12));
        Ok(Blocked {
            payload: aux.map_or(0, |a| long(a, 0)),
            flag: aux.map_or(0, |a| a[6] & 1),
            key: word(r, 14),
        })
    }
    /// The optional wave substitution count is zero for this consumer.
    pub fn enemy_draw(
        &self,
        rev: Revision,
        pool: &[usize],
        mut budget: f32,
        maximum: bool,
        parent: &mut Stream,
    ) -> Result<Vec<usize>> {
        let rows = self.roster(rev);
        check(
            budget.is_finite()
                && budget >= 0.0
                && pool
                    .iter()
                    .all(|&i| rows.get(i).is_some_and(|r| float(r, 8) > 0.0)),
            "invalid enemy budget or pool",
        )?;
        let mut local = Stream::new(parent.high_word());
        let mut out = vec![];
        while budget > 0.0 {
            let cost = |i: usize| float(&rows[i], 8);
            let mut fits: Vec<_> = pool
                .iter()
                .copied()
                .filter(|&i| cost(i) <= budget)
                .collect();
            if fits.is_empty() {
                break;
            }
            if maximum {
                let best = fits.iter().copied().map(cost).fold(0.0, f32::max);
                fits.retain(|&i| cost(i) == best);
            }
            let i = fits[local.high_word() as usize % fits.len()];
            out.push(i);
            if maximum {
                break;
            }
            let remaining = budget - cost(i);
            check(
                remaining < budget && out.len() <= 65536,
                "enemy budget exceeds bounds",
            )?;
            budget = remaining;
        }
        Ok(out)
    }
    pub fn wraith_gate(&self, db: EnemyDatabase, id: u32) -> bool {
        self.enemy(db, id).is_none_or(|r| {
            self.subtype
                .rows()
                .iter()
                .any(|s| word(s, 12) == word(r, 168) && s[20] & 1 == 0)
        })
    }
    pub fn wraith(
        &self,
        db: EnemyDatabase,
        rev: Revision,
        fallback: bool,
        items: &[(u32, u8)],
        rng: &mut Stream,
    ) -> Result<Option<usize>> {
        let threshold = self.param(match rev {
            Revision::Original => 0xae65,
            Revision::Expanded => 0x8442,
        })? as u32;
        for class in 0..=u8::from(fallback) {
            for (i, &(key, c)) in items.iter().enumerate() {
                if c == class && self.wraith_gate(db, key) && rng.index(10000) <= threshold {
                    return Ok(Some(i));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_pool_uses_only_tail_bit_zero_and_accepts_either_star_state() {
        for starred in [false, true] {
            assert!(CandidateSlot::replacement(0xF0).matches(0x0040, starred));
            assert!(!CandidateSlot::replacement(0xF0).matches(0x0540, starred));
            assert!(CandidateSlot::replacement(0xF1).matches(0x0540, starred));
            assert!(!CandidateSlot::replacement(0xF1).matches(0x0040, starred));
            assert_eq!(
                CandidateSlot::Stage(SlotRequest {
                    bonus: false,
                    special: true
                })
                .matches(0x0540, starred),
                !starred,
            );
        }
    }

    #[test]
    fn seed_overrides_and_grace_are_distinct() {
        for (seed, canonical, grace) in
            [(0, 1, 2), (1 << 28, 2, 2), (1 << 29, 1, 4), (3 << 28, 4, 4)]
        {
            assert_eq!(seed_mask(seed), canonical);
            assert_eq!(grace_mask(CALAMITY, seed), grace);
            assert_eq!(grace_mask(0xdd82, seed), 1);
        }
        assert!(!mode_gate(0x800, 7, 0, true, 4));
        assert!(!mode_gate(0, 8, 0, false, 8));
        assert!(mode_gate(0, 4, 0, false, 4));
    }
    #[test]
    fn signed_maximum_and_short_state() -> Result<()> {
        let mut state = [0; 0x264];
        for (i, x) in [-8i32, -2, -7].into_iter().enumerate() {
            let at = 0x214 + 32 * i;
            state[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        assert_eq!(playthrough_vector(&state, 6)?, [-8, -2, -7, -2]);
        assert!(playthrough_vector(&state[..0x250], 4).is_err());
        assert!(playthrough_vector(&state, 255).is_err());
        Ok(())
    }
    #[test]
    fn reroll_and_stream_boundaries() -> Result<()> {
        let grade = Grade::new(5)?;
        let entries = [(u32::MAX, 255); 7];
        let (state, g) = reroll_seed(u32::MAX, grade, 1, u16::MAX, entries)?;
        assert_eq!(state, g.state());
        assert_eq!(
            state,
            reroll_seed(DISPLAY_MASK, grade, 1, u16::MAX, [(u32::MAX, 100); 7])?.0
        );
        assert!(reroll_seed(0, grade, 7, 0, entries).is_err());
        let mut g = Stream::new(0);
        assert!(draw_weighted(&[], &mut g).is_err());
        assert!(draw_weighted(&[(1, u32::MAX)], &mut g).is_err());
        assert_eq!(g.state(), 0);
        assert_eq!(draw_weighted(&[(2, 1), (3, 1)], &mut g)?, 2);
        assert_eq!(g.state(), 1);
        Ok(())
    }
    #[test]
    fn completion_and_painting_guards() {
        let mut slots = [[0; 24]; 7];
        for slot in &mut slots[..5] {
            slot[0] = 1;
            slot[13] = 64;
        }
        slots[4][4] = 1;
        assert_eq!(first_clear(&slots), None);
        assert_eq!(
            r4_fill(&slots),
            FirstClear::Fill {
                temporary_grade: 5,
                placeholder: 4,
                target: 5,
                restore_grade: 4
            }
        );
        slots[5][0] = 1;
        assert_eq!(first_clear(&slots), Some(5));
        assert_eq!(r4_fill(&slots), FirstClear::Keep);
        assert_eq!(painting_target([true; 7]), None);
        assert_eq!(
            painting_target([false, true, false, false, false, false, false]),
            None
        );
        assert!(!PaintingTicket {
            draw: 3000,
            threshold: 3000,
            state: 1
        }
        .accepted());
        assert_eq!(failed_pity(255), 255);
    }
}
