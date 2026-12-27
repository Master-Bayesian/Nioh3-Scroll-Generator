use super::*;
use sc::{CandidateFilter, CandidateSlot, SlotRequest, SPECIAL_POOL_TAIL_BIT};
type Effect = CandidateEffect;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplacementPass {
    FirstClear,
    Reroll,
    TemporaryFill,
}

pub(super) struct MasterpiecePrediction {
    pub finishing_attempts: u16,
    pub finishing_effects: Vec<Effect>,
    pub painted: R5RevisionPrediction,
}

impl MasterpiecePrediction {
    pub fn payload(&self) -> Value {
        json!({
            "finishing_attempts": self.finishing_attempts,
            "finishing_effects": self.finishing_effects.iter().map(payload::effect_json).collect::<Vec<_>>(),
            "painting_attempts": self.painted.painting_attempts,
            "painting_slot": self.painted.painting_slot,
            "effects": self.painted.effects.iter().map(payload::effect_json).collect::<Vec<_>>(),
        })
    }
}

pub(super) struct R5RevisionPrediction {
    pub painting_attempts: u16,
    pub painting_slot: u32,
    pub effects: Vec<Effect>,
}

pub(super) struct Generation<'a> {
    pub r: &'a Resources,
    pub p: Profile,
    pub mode: u8,
}

fn slots(effects: &[Effect]) -> [[u8; 24]; 7] {
    let mut slots = [[0; 24]; 7];
    for (s, e) in slots.iter_mut().zip(effects) {
        *s = e.slot_bytes();
    }
    slots
}
pub(super) fn promotion(r: &Resources, ctx: ScrollContext) -> Result<(u32, u32)> {
    let row = r.rarity(ctx.grade.get())?;
    Ok((long(row, 0x58), (float(row, 0xdc) * 100.0) as u32))
}
impl Generation<'_> {
    fn effect(&self, id: u16, roll: u8, slot: usize, flags: u8) -> Result<Effect> {
        self.effect_at(
            id,
            roll,
            slot,
            flags,
            self.p.ctx.grade.value_level(self.p.level),
        )
    }
    fn effect_at(
        &self,
        id: u16,
        roll: u8,
        slot: usize,
        flags: u8,
        value_level: u16,
    ) -> Result<Effect> {
        let normalized = self.r.normalize_slot(id, roll, value_level, false, false)?;
        let category = normalized.category | if slot == 0 { 64 } else { 0 };
        let star = (self.r.effect(id)?[32] >> 1) & 4;
        Ok(Effect::from_generated(
            slot as u8 + 1,
            id.into(),
            normalized.value,
            roll,
            category,
            flags | star,
            normalized.group,
        ))
    }
    pub fn stage(&self, map: Option<&GraceMap>) -> Result<Vec<Effect>> {
        // The assembly builder reads the stored level directly at 0x24FF072.
        let level = self.p.level;
        let ctx = self.p.ctx;
        let mut rng = Stream::new(self.p.seed & sc::DISPLAY_MASK);
        let grace = map
            .map(|m| {
                m.grace_id_for_first_u16(rng.high_word() as u16)
                    .ok_or("Grace gap")
            })
            .transpose()?;
        let start = usize::from(grace.is_some());
        let n = self.r.stage_count(ctx.grade)?;
        let mut req = vec![SlotRequest::default(); n - start];
        // Native slot two is the second random request in the B1 stage block.
        ctx.mark_slot(&mut req[1]);
        let (trials, threshold) = promotion(self.r, ctx)?;
        let count = (0..trials)
            .filter(|_| index(rng.high_word(), 10000) < threshold)
            .count();
        if count > 0 && sc::playthrough(ctx.item)? >= 3 {
            let mut order = [0, 1, 2, 3, 4, 5, 6];
            for i in 0..7 {
                order.swap(i, index(rng.high_word(), 7) as usize);
            }
            for i in order
                .into_iter()
                .filter(|i| (*i >= start) && *i < n)
                .take(count)
            {
                req[i - start].bonus = true;
            }
        }
        // 0x202C06 skips occupied slots before drawing a lottery and two rolls.
        let mut out = Vec::new();
        for (i, s) in self
            .r
            .stage_random_slots(ctx, &req, &mut rng)?
            .into_iter()
            .enumerate()
        {
            let slot = s.ok_or_else(|| format!("empty stage pool at slot {i}"))?;
            let mut effect = self.effect_at(slot.id, slot.roll, i, 0, level)?;
            if req[i].special {
                effect.tail_1 |= SPECIAL_POOL_TAIL_BIT;
            }
            out.push(effect);
        }
        // R3 has no initial Grace draw. The same gate fills its first empty
        // slot, or replaces the reserved R4 Grace. Assume zero drop bonus.
        if (ctx.grade.get() == 3 || grace.is_some())
            && self
                .r
                .is_unfinished_masterpiece(self.p.revision, ctx.grade, 0.0, &mut rng)?
        {
            out.push(self.effect_at(1, 0, out.len(), 0x80, level)?);
        } else if let Some(id) = grace {
            out.push(self.effect_at(id as u16, 0, out.len(), 2, level)?);
        }
        Ok(out)
    }
    fn replace(
        &self,
        source: &[Effect],
        target: usize,
        counter: u16,
        prior: &[Effect],
        reveal: bool,
    ) -> Result<Effect> {
        let ctx = self.p.ctx;
        let entries = std::array::from_fn(|i| {
            source
                .get(i)
                .map_or((u32::MAX, 0), |e| (e.effect_id, e.metadata as u8))
        });
        let (_, mut rng) = sc::reroll_seed(self.p.seed, ctx.grade, target as u8, counter, entries)?;
        let mut caps = self.r.capacities(ctx.grade);
        let mut used = [0; 32];
        let mut groups = Vec::new();
        for (i, e) in source.iter().enumerate() {
            if i == target {
                continue;
            }
            groups.push(e.prefix as u16);
            if e.metadata & 0x30000 == 0 {
                let c = ((e.metadata >> 8) & 63) as usize;
                caps[c] = caps[c].saturating_sub(1);
                used[c] += 1;
            }
        }
        groups.extend(prior.iter().map(|e| e.prefix as u16));
        // Only a cleared slot within the occupied prefix enters the allocation pass.
        if target < source.len() && !self.r.category_pool(ctx.grade, &used)?.is_empty() {
            self.r
                .category_allocator(ctx.grade, &mut used, 0, &mut rng)?;
        }
        let original = source.get(target);
        let pool = self.r.candidates(
            ctx,
            CandidateFilter {
                column: self.r.weight_slot(ctx.item, self.mode, reveal)?,
                old: original.map(|s| s.effect_id as u16),
                prior_groups: &groups,
                caps: &caps,
                slot: CandidateSlot::replacement(original.map_or(0, |s| s.tail_1)),
            },
        )?;
        let (id, n) = self
            .r
            .replacement(&pool, ctx.grade, self.p.level, &mut rng)?;
        let mut replacement = self.effect(id, n.roll, target, 0)?;
        if let Some(original) = original {
            replacement.tail_0 = original.tail_0;
            replacement.tail_1 = original.tail_1;
        }
        Ok(replacement)
    }
    fn alternatives(
        &self,
        source: &[Effect],
        counter: u16,
        pass: ReplacementPass,
    ) -> Result<Vec<Effect>> {
        let first = pass == ReplacementPass::FirstClear;
        let reveal = pass != ReplacementPass::TemporaryFill;
        let raw = slots(source);
        let mut prior = vec![];
        for (i, e) in source.iter().enumerate() {
            if e.metadata & 0x24000 != 0 || e.effect_id == 1 {
                continue;
            }
            let candidate = self.replace(source, i, counter, &prior, reveal)?;
            prior.push(candidate);
            if first
                && sc::completion_candidates(&raw).any(|j| j == i)
                && candidate.metadata & 0x40000 != 0
            {
                return Ok(vec![candidate]);
            }
        }
        if first {
            prior.clear();
        }
        Ok(prior)
    }
    pub fn finalize(&self, stage: &[Effect]) -> Result<Vec<Effect>> {
        let mut out = stage.to_vec();
        // On a fresh enabled clear the first starred replacement runs before
        // the grade check (PC 3.1.1.0, 0x2372967). Only the fill is R4-specific.
        if let Some(e) = self
            .alternatives(stage, 0, ReplacementPass::FirstClear)?
            .first()
        {
            out[e.slot as usize - 1] = *e;
        }
        if self.p.ctx.grade.get() == 4 {
            if let sc::FirstClear::Fill {
                temporary_grade,
                target,
                ..
            } = sc::r4_fill(&slots(&out))
            {
                let mut p = self.p;
                p.ctx = ScrollContext::new(p.ctx.item, temporary_grade)?;
                let temporary = Generation {
                    p,
                    r: self.r,
                    mode: self.mode,
                };
                // 0x2500013 calls 0x24FF3B0, which generates earlier alternatives
                // with reveal=false. Their groups exclude conflicting fill rolls.
                let prior = temporary.alternatives(&out, 0, ReplacementPass::TemporaryFill)?;
                out.push(temporary.replace(&out, target, 0, &prior, false)?);
            }
        }
        Ok(out)
    }
    /// Fresh R4 masterpiece prediction, keeping all existing effects on each clear.
    /// Preserves unchanged entries' group, flags, tails (including SPECIAL_POOL_TAIL_BIT),
    /// and value unless Finishing Touches draws a strictly higher R5 roll.
    pub fn upgraded_effects(
        &self,
        source: &[Effect],
        grace: u16,
        finishing_attempts: u16,
    ) -> Result<MasterpiecePrediction> {
        let mut p = self.p;
        p.ctx = ScrollContext::new(p.ctx.item, 5)?;
        let upgraded = Generation {
            p,
            r: self.r,
            mode: self.mode,
        };
        // 0x250008C skips Grace and keeps the better of the old and R5 rolls.
        let d = p.seed & sc::DISPLAY_MASK;
        let mut rng = Stream::new((d + 5).wrapping_shl(16) + 5 + (d >> 16));
        let mut effects = Vec::with_capacity(7);
        for e in source {
            if e.effect_id == 1 {
                continue;
            }
            let old_roll = e.metadata as u8;
            let new_roll = self.r.roll(p.ctx.grade, &mut rng)?;
            let mut next = *e;
            next.slot = effects.len() as u32 + 1;
            if new_roll > old_roll {
                let normalized = self.r.normalize_slot(
                    e.effect_id as u16,
                    new_roll,
                    p.ctx.grade.value_level(p.level),
                    false,
                    false,
                )?;
                next.value = normalized.value;
                next.metadata = (e.metadata & !0xFF) | u32::from(new_roll);
                next.roll_percent = Some(u32::from(new_roll));
            }
            effects.push(next);
        }
        effects.push(upgraded.effect(grace, 0, effects.len(), 0x82)?);

        // Revision uses its own pity. The no-swap route advances the
        // completion counter on every attempt, including failed tickets.
        for pity in 0..=u8::MAX {
            if self.r.painting_ticket(p.seed, pity)?.accepted() {
                // 0x24FF0AD calls 0x24FF688 directly, with an empty prior list.
                let painting_attempts = u16::from(pity) + 1;
                let finishing_effects = effects.clone();
                let painted =
                    upgraded.add_painting(&mut effects, finishing_attempts + painting_attempts)?;
                return Ok(MasterpiecePrediction {
                    finishing_attempts,
                    finishing_effects,
                    painted: R5RevisionPrediction {
                        painting_attempts,
                        painting_slot: painted.slot,
                        effects,
                    },
                });
            }
        }
        Err("no successful Revision ticket".into())
    }

    /// Predict the first no-swap R5 Revision (`添画`) 7th-slot addition.
    pub(super) fn predict_r5_revision(
        &self,
        source: &[Effect],
    ) -> Result<Option<R5RevisionPrediction>> {
        let grade = self.p.ctx.grade.get();
        if grade != 5 || source.len() != 6 {
            return Ok(None);
        }
        let target = sc::painting_target(std::array::from_fn(|i| i < source.len()));
        if target != Some(6) || !self.r.painting_eligible(grade, source.len()) {
            return Ok(None);
        }
        let mut pity = 0u8;
        for step in 0..=u8::MAX {
            if self.r.painting_ticket(self.p.seed, pity)?.accepted() {
                let painting_attempts = u16::from(step) + 1;
                let mut projected = source.to_vec();
                let painted = self.add_painting(&mut projected, painting_attempts)?;
                if projected.len() != 7 {
                    return Err("R5 Revision prediction produced unexpected slot count".into());
                }
                return Ok(Some(R5RevisionPrediction {
                    painting_attempts,
                    painting_slot: painted.slot,
                    effects: projected,
                }));
            }
            pity = sc::failed_pity(pity);
        }
        Err("no successful R5 Revision ticket".into())
    }

    fn add_painting(&self, effects: &mut Vec<Effect>, counter: u16) -> Result<Effect> {
        let i = effects.len();
        let mut new = self.replace(effects, i, counter, &[], false)?;
        let at = effects
            .iter()
            .position(|e| e.metadata & 0x20000 != 0)
            .unwrap_or(i);
        new.slot = at as u32 + 1;
        effects.insert(at, new);
        for (j, e) in effects.iter_mut().enumerate() {
            e.slot = j as u32 + 1;
        }
        Ok(new)
    }

    pub fn predict(&self, source: &[Effect], v: &Value, attempts: i32) -> Result<Value> {
        let counter = num(v, "counter", 0u16)?;
        let next = counter.checked_add(1).ok_or("counter overflow")?;
        let pity = num(v, "pity", 0u8)?;
        let threshold = num(v, "preservation_threshold", 0)?;
        let preserved = sc::preserve_attempt(self.p.seed, counter, threshold);
        let choices = self.alternatives(source, counter, ReplacementPass::Reroll)?;
        let mut after = source.to_vec();
        if v.get("reroll_slot").is_some() {
            let i = num(v, "reroll_slot", 0usize)?;
            *after.get_mut(i).ok_or("invalid reroll slot")? = *choices
                .iter()
                .find(|e| e.slot as usize == i + 1)
                .ok_or("slot cannot be rerolled")?;
        }
        let ticket = self.r.painting_ticket(self.p.seed, pity)?;
        let target = sc::painting_target(std::array::from_fn(|i| i < after.len()));
        let eligible = target.is_some()
            && self
                .r
                .painting_eligible(self.p.ctx.grade.get(), after.len());
        let success = eligible && ticket.accepted();
        let added = if success {
            Some(self.add_painting(&mut after, next)?)
        } else {
            None
        };
        Ok(
            json!({"rerolls":choices.iter().map(payload::effect_json).collect::<Vec<_>>(),"attempt_preserved":preserved,"remaining_attempts":attempts-i32::from(!preserved),"next_counter":next,"effects":after.iter().map(payload::effect_json).collect::<Vec<_>>(),"painting":{"eligible":eligible,"target":target,"draw":ticket.draw,"threshold":ticket.threshold,"success":success,"effect":added.as_ref().map(payload::effect_json),"next_pity":if eligible&&!success{sc::failed_pity(pity)}else{pity},"flags":sc::painting_flags(0,success)}}),
        )
    }
}

#[cfg(test)]
#[test]
fn r5_replacement_keeps_grade_value_level() -> Result<()> {
    let Some(path) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return Ok(());
    };
    let r = Resources::load(std::path::Path::new(&path))?;
    let p = Profile::parse(&json!({"playthrough":5,"rarity":5,"seed":0x1912b0f0,"level":200}))?;
    let generator = Generation { r: &r, p, mode: 0 };
    assert_eq!(generator.effect(41127, 94, 4, 0)?.value, 407);
    Ok(())
}
