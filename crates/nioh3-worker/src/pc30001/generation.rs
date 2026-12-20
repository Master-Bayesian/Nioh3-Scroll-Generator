use super::*;
use sc::{CandidateFilter, CandidateSlot, SlotRequest, SPECIAL_POOL_TAIL_BIT};
type Effect = CandidateEffect;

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
        let normalized = self.r.normalize_slot(
            id,
            roll,
            self.p.ctx.grade.value_level(self.p.level),
            false,
            false,
        )?;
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
        let mut req = vec![SlotRequest::default(); n];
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
        // The verified block expects the entire random-slot vector. Its suffix
        // after the reserved Grace position is never serialized or reused.
        let mut out = Vec::new();
        for (i, s) in self
            .r
            .stage_random_slots(ctx, &req, &mut rng)?
            .into_iter()
            .take(n - start)
            .enumerate()
        {
            let slot = s.ok_or_else(|| format!("empty stage pool at slot {i}"))?;
            let mut effect = self.effect(slot.id, slot.roll, i, 0)?;
            if req[i].special {
                effect.tail_1 |= SPECIAL_POOL_TAIL_BIT;
            }
            out.push(effect);
        }
        if let Some(id) = grace {
            out.push(self.effect(id as u16, 0, out.len(), 2)?);
        }
        if ctx.grade.get() == 3 {
            out.push(self.effect(1, 0, out.len(), 0x84)?);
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
    fn alternatives(&self, source: &[Effect], counter: u16, first: bool) -> Result<Vec<Effect>> {
        let raw = slots(source);
        let mut prior = vec![];
        for (i, e) in source.iter().enumerate() {
            if e.metadata & 0x24000 != 0 || e.effect_id == 1 {
                continue;
            }
            let candidate = self.replace(source, i, counter, &prior, true)?;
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
        if self.p.ctx.grade.get() == 4 {
            if let Some(e) = self.alternatives(stage, 0, true)?.first() {
                out[e.slot as usize - 1] = *e;
            }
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
                out.push(temporary.replace(&out, target, 0, &[], false)?);
            }
        }
        Ok(out)
    }
    pub fn predict(&self, source: &[Effect], v: &Value, attempts: i32) -> Result<Value> {
        let counter = num(v, "counter", 0u16)?;
        let next = counter.checked_add(1).ok_or("counter overflow")?;
        let pity = num(v, "pity", 0u8)?;
        let threshold = num(v, "preservation_threshold", 0)?;
        let preserved = sc::preserve_attempt(self.p.seed, counter, threshold);
        let choices = self.alternatives(source, counter, false)?;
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
            let i = after.len();
            let mut new = self.replace(&after, i, next, &[], false)?;
            let at = after
                .iter()
                .position(|e| e.metadata & 0x20000 != 0)
                .unwrap_or(i);
            new.slot = at as u32 + 1;
            after.insert(at, new);
            for (j, e) in after.iter_mut().enumerate() {
                e.slot = j as u32 + 1;
            }
            Some(new)
        } else {
            None
        };
        Ok(
            json!({"rerolls":choices.iter().map(payload::effect_json).collect::<Vec<_>>(),"attempt_preserved":preserved,"remaining_attempts":attempts-i32::from(!preserved),"next_counter":next,"effects":after.iter().map(payload::effect_json).collect::<Vec<_>>(),"painting":{"eligible":eligible,"target":target,"draw":ticket.draw,"threshold":ticket.threshold,"success":success,"effect":added.as_ref().map(payload::effect_json),"next_pity":if eligible&&!success{sc::failed_pity(pity)}else{pity},"flags":sc::painting_flags(0,success)}}),
        )
    }
}
