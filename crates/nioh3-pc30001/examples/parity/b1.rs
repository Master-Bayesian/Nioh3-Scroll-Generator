//! Replay every named B1 block against its native projection, including RNG state.
use super::*;
use nioh3_pc30001::{
    equipment_rules::{context_bytes, stage_mask, Grade},
    scroll_engine::*,
};
use serde::de::DeserializeOwned;

fn input<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn id(s: &str) -> Result<u16> {
    u16::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| e.to_string())
}
fn revision(rev: Revision) -> u8 {
    match rev {
        Revision::Original => 1,
        Revision::Expanded => 2,
    }
}
fn boolean(b: bool) -> Value {
    json!(u8::from(b))
}
const P: u32 = 0x1a000000;
fn sample_slots(n: usize) -> [[u8; 24]; 7] {
    let mut slots = [[0; 24]; 7];
    for (i, s) in slots.iter_mut().take(n).enumerate() {
        s[0] = i as u8 + 1;
        s[4] = if i == 4 { 1 } else { i as u8 + 7 }
    }
    slots
}
fn compare(r: &Resources, addresses: &BTreeMap<usize, usize>, k: &str, v: &Value) -> Result<Value> {
    let math = &r.scroll_math;
    let result = match k {
        "lcg" => {
            let mut g = Stream::new(input(v)?);
            let x = g.high_word();
            json!([x, g.state(), (x as f32 / 65536.0).to_bits()])
        }
        "context" => {
            let (sel, flag, depth): (u8, u32, u8) = input(v)?;
            let mut state = [0; 0x264];
            for (j, base) in [1000u32, 7000, 8000].into_iter().enumerate() {
                for i in 0..=5 {
                    let off = 0x204 + 32 * j + 4 * i;
                    state[off..off + 4].copy_from_slice(&(base + i as u32).to_le_bytes());
                }
            }
            let [a, b, c, d] = playthrough_vector(&state, sel)?;
            let [x, y, z] = context_bytes(stage_mask(flag << 26, depth));
            json!([CALAMITY, 5, 0x12345678, 4, a, b, c, d, 2, 0, 0, 0, 0, x, y, z])
        }
        "incomplete" => {
            let mut slots = [[0; 24]; 7];
            if let Some(s) = slots.get_mut(input::<usize>(v)?) {
                s[14] = 128;
            }
            boolean(incomplete(&slots))
        }
        "effective_level" => {
            let (l, f): (u16, u32) = input(v)?;
            json!(effective_level(l, f << 21))
        }
        "type" => json!(playthrough(id(&input::<String>(v)?)?)?),
        "seed_flags" => {
            let (s, seed, e): (String, u32, u8) = input(v)?;
            json!(assembly_seed(id(&s)?, seed, e != 0))
        }
        "revision" => json!(revision(assembly_revision(input(v)?)?)),
        "rarity_cap" => {
            let (g, f): (u8, u8) = input(v)?;
            let x = assembly_grade(g, f != 0);
            json!([x, x])
        }
        "bonus_knot" => {
            let (i, key, pos, ch): (usize, u16, i32, u16) = input(v)?;
            let row = r.bonus_curve.row(i)?;
            ensure(
                (u16at(row, 80), u32at(row, 4) as i32) == (key, pos),
                "bonus knot identity",
            )?;
            json!(r.bonus_value(key, pos, ch)?.to_bits())
        }
        "optional" => {
            let (key, i): (u32, usize) = input(v)?;
            ensure(r.option_index(key)? == i, "optional index")?;
            json!(r.param(key)?.to_bits())
        }
        "bonus_count" => {
            let (g, x) = input(v)?;
            json!(r.bonus_count(g, x))
        }
        "mode_gate" => {
            let (f, m, mask, c, h): (u32, u16, u8, u32, u8) = input(v)?;
            boolean(mode_gate(f, m, c, h != 0, mask))
        }
        "scroll_mode" => {
            let s = input(v)?;
            json!([seed_mask(s), s & DISPLAY_MASK])
        }
        "slot_selector" => {
            let (item, mode, choice): (u16, u8, u8) = input(v)?;
            json!(r.weight_slot(item, mode, choice != 0)?)
        }
        "weight_synthetic" => {
            let (col, ng, rarity, selector) = input(v)?;
            let mut x = [0; 216];
            for (i, f) in [1f32, 2., 3., 4., 5., 6.].into_iter().enumerate() {
                x[40 + 4 * i..44 + 4 * i].copy_from_slice(&f.to_le_bytes())
            }
            for (i, f) in [2f32, 3., 4.].into_iter().enumerate() {
                x[68 + 4 * i..72 + 4 * i].copy_from_slice(&f.to_le_bytes())
            }
            x[80] = 7;
            x[86] = 123;
            for i in 0..5 {
                x[206 + 2 * i] = 11 + i as u8
            }
            json!(r.effect_weight(
                &x,
                col,
                WeightContext {
                    ng,
                    rarity,
                    selector,
                    progress: [9999; 4]
                }
            )?)
        }
        "lookup" => {
            let (i, key): (usize, u16) = input(v)?;
            let index = r.effect_index(key)?;
            ensure(i == index, "effect order")?;
            json!(addresses[&0xc8] + 216 * index)
        }
        "weight_captured" => {
            let (i, col, ng, rarity) = input(v)?;
            json!(r.effect_weight(
                r.effect.row(i)?,
                col,
                WeightContext {
                    ng,
                    rarity,
                    selector: 0,
                    progress: [9999; 4]
                }
            )?)
        }
        "roll" => {
            let (grade, seed) = input(v)?;
            let mut g = Stream::new(seed);
            json!([r.roll(Grade::new(grade)?, &mut g)?, g.state()])
        }
        "terrain" => {
            let (ng, rev, seed) = input(v)?;
            let rev = Revision::read(rev)?;
            let (mode, t) = math.native_mode_terrain(rev, ng, seed)?;
            json!([math.attempts(rev, seed), mode, t])
        }
        "rules" => {
            let (ng, rev, seed, blocked): (u8, u8, u32, Vec<u16>) = input(v)?;
            let sel = math.native_select(Revision::read(rev)?, ng, seed, &blocked)?;
            let mut g = Stream::new(seed & DISPLAY_MASK);
            for _ in 0..sel.draws {
                g.high_word();
            }
            json!([sel.keys, g.state()])
        }
        "roster_table" => {
            let off = match Revision::read(input(v)?)? {
                Revision::Original => 0xa80,
                Revision::Expanded => 0xaa8,
            };
            json!(addresses[&off])
        }
        "roster_pools" => {
            let (ng, rev, seed, terrain, selector, gate, kind): (u8, u8, u32, u8, u8, u8, u8) =
                input(v)?;
            json!(r.roster_pools(RosterContext {
                revision: Revision::read(rev)?,
                ng,
                seed,
                terrain,
                selector,
                terrain_gate: gate != 0,
                kind: kind != 0,
                database: EnemyDatabase::Base
            })?)
        }
        "blocked_producer" => {
            let (rev, i, key): (u8, usize, u16) = input(v)?;
            let rev = Revision::read(rev)?;
            ensure(u16at(&r.roster(rev)[i], 12) == key, "aux binding")?;
            let b = r.blocked(rev, i)?;
            json!([b.payload, b.flag, b.key, 2])
        }
        "b10_external" => {
            let (k, i): (u16, usize) = input(v)?;
            let x = r.external_b10.row(i)?;
            ensure(u16at(x, 16) == k, "b10 index")?;
            json!([u32at(x, 4), u32at(x, 8), x[19] & 1])
        }
        "database" => {
            let db = EnemyDatabase::from_manager(u8::from(input::<usize>(v)? == 0x40))?;
            json!(addresses[&db.offset()])
        }
        "wraith" => {
            type Input = (u8, u8, u8, u32, Vec<(u32, u8)>, u32);
            let (off, rev, fallback, seed, items, t): Input = input(v)?;
            ensure(
                t == r.param(if rev == 1 { 0xae65 } else { 0x8442 })? as u32,
                "wraith threshold",
            )?;
            let mut g = Stream::new(seed);
            let j = r.wraith(
                EnemyDatabase::from_manager(u8::from(off == 64))?,
                Revision::read(rev)?,
                fallback != 0,
                &items,
                &mut g,
            )?;
            let mut out = vec![0; items.len()];
            if let Some(i) = j {
                out[i] = 1
            }
            json!([out, g.state()])
        }
        "flags_empty_selector_list" => {
            let (rev, seed, mode) = input(v)?;
            json!(r.empty_selector_flags(Revision::read(rev)?, seed, mode)?)
        }
        "eligibility" => {
            let (_, grade, n): (u16, u8, usize) = input(v)?;
            boolean(r.painting_eligible(grade, n))
        }
        "painting_ticket" | "painting_reject" | "painting_target" => {
            let (seed, pity) = input(v)?;
            let t = r.painting_ticket(seed, pity)?;
            if k == "painting_ticket" {
                json!([t.draw, t.threshold, t.state])
            } else if t.accepted() {
                json!(painting_target([false; 7]))
            } else {
                let mut record = [0; 232];
                record[50] = pity;
                record[32..36].copy_from_slice(&seed.to_le_bytes());
                json!(hex(&record))
            }
        }
        "pity" => json!(failed_pity(input(v)?)),
        "reroll_seed" => {
            let (_, grade, slot, c, seed, ids, rolls): (u16, u8, u8, u16, u32, [u32; 7], [u8; 7]) =
                input(v)?;
            let (state, g) = reroll_seed(
                seed,
                Grade::new(grade)?,
                slot,
                c,
                std::array::from_fn(|i| (ids[i], rolls[i])),
            )?;
            json!([state, g.state()])
        }
        "completion_skip" | "completion_dispatch" => {
            let mask = input::<u8>(v)?;
            let mut slots = [[0; 24]; 7];
            slots[0][0] = 1;
            slots[0][13] = mask & 64;
            slots[0][14] = mask & 6;
            if let Some(i) = first_clear(&slots) {
                json!([P, i, 1])
            } else {
                let mut record = [0; 232];
                record[52..220].copy_from_slice(slots.as_flattened());
                json!(hex(&record))
            }
        }
        "normalize" => {
            let (i, roll) = input(v)?;
            let x = r.normalize_slot(u16at(r.effect.row(i)?, 0), roll, 200, false, false)?;
            json!([x.group, x.value, x.roll, x.category | 192])
        }
        "capacities" => {
            let (_, g): (u16, u8) = input(v)?;
            json!(r.capacities(Grade::new(g)?))
        }
        "pool" | "replacement" => {
            let (item, grade, choice, mode, seed): (u16, u8, u8, u8, u32) = input(&Value::Array(
                v.as_array().ok_or("pool arguments")?[..5].to_vec(),
            ))?;
            let ctx = ScrollContext::new(item, grade)?;
            let mut candidates = r
                .effect
                .rows()
                .iter()
                .skip(1)
                .filter(|x| x[206..214].iter().any(|&b| b != 0));
            let old = u16at(candidates.next().ok_or("old")?, 0);
            let prior = candidates.next().ok_or("prior")?;
            let pool = r.candidates(
                ctx,
                CandidateFilter {
                    column: r.weight_slot(item, mode, choice != 0)?,
                    old: Some(old),
                    prior_groups: &[u16at(prior, 2)],
                    caps: &r.capacities(ctx.grade),
                    slot: nioh3_pc30001::scroll_engine::CandidateSlot::replacement(0),
                },
            )?;
            if k == "pool" {
                ensure(v[5] == old && v[6] == u16at(prior, 0), "pool fixture")?;
                json!(pool)
            } else {
                let mut g = Stream::new(seed);
                let (id, x) = r.replacement(&pool, ctx.grade, 180, &mut g)?;
                json!([x.group, id, x.value, x.roll, g.state()])
            }
        }
        "enemy_draw" => {
            let (off, seed, style, budget): (u16, u32, u8, f32) = input(v)?;
            let rev = if off == 0xa80 {
                Revision::Original
            } else {
                Revision::Expanded
            };
            let indices: Vec<_> = r
                .roster(rev)
                .iter()
                .enumerate()
                .filter(|(_, x)| {
                    if style == 1 {
                        matches!(x[21], 4 | 5)
                    } else {
                        x[21] < 4
                    }
                })
                .map(|(i, _)| i)
                .collect();
            let mut g = Stream::new(seed);
            json!([
                r.enemy_draw(rev, &indices, budget, style == 1, &mut g)?,
                g.state()
            ])
        }
        "position_parent" => {
            type Input = (u8, u8, Vec<(u16, u8, u8, u16)>);
            let (_, first, data): Input = input(v)?;
            let rows: Vec<_> = data
                .into_iter()
                .map(|(mask, terrain, sync, flags)| Position {
                    mask,
                    terrain,
                    sync,
                    flags,
                })
                .collect();
            let mut g = Stream::new(0x123456);
            json!([position_parent(&rows, 9, first != 0, &mut g), g.state()])
        }
        "assemble" | "canonical_context" => {
            let (item, g, rev, extra, ent): (u16, u8, u8, u8, u8) =
                input(&Value::Array(v.as_array().ok_or("assembly")?[..5].to_vec()))?;
            let rev = assembly_revision(rev)?;
            let seed = assembly_seed(item, 11, extra != 0);
            let grade = assembly_grade(g, ent != 0);
            if k == "assemble" {
                json!([
                    item,
                    200,
                    revision(rev),
                    seed,
                    grade,
                    grade,
                    0,
                    math.attempts(rev, seed)
                ])
            } else {
                json!([item, grade.min(4), seed, revision(rev), 1])
            }
        }
        "generate_entry" | "calamity_slot" => {
            let (item, g) = input(v)?;
            let ctx = ScrollContext::new(item, g)?;
            if k == "generate_entry" {
                let w = ctx.weight()?;
                json!([
                    0x1000000b & DISPLAY_MASK,
                    r.stage_count(ctx.grade)?,
                    w.ng,
                    w.progress[0],
                    w.progress[1],
                    w.progress[2],
                    w.progress[3]
                ])
            } else {
                let mut request = SlotRequest::default();
                ctx.mark_slot(&mut request);
                boolean(request.special)
            }
        }
        "grace_pool" | "grace_draw" => {
            let (rarity, mask, kind) =
                input(&Value::Array(v.as_array().ok_or("grace")?[..3].to_vec()))?;
            let pool = r.grace_pool(
                WeightContext {
                    ng: 4,
                    rarity,
                    selector: 0,
                    progress: [9999; 4],
                },
                mask,
                kind,
                false,
            )?;
            if k == "grace_pool" {
                json!(pool)
            } else {
                let mut g = Stream::new(input(&v[3])?);
                json!([draw_weighted(&pool, &mut g)?, g.state()])
            }
        }
        "descriptor_args" => {
            let (item, s): (u16, u32) = input(v)?;
            json!([playthrough(item)?, 2, s, 1, P + 4096])
        }
        "grace_mode" => {
            let (item, s) = input(v)?;
            json!([grace_mask(item, s), s & DISPLAY_MASK])
        }
        "r4_dispatch" | "r4_fill" | "r4_at_capacity" => {
            let (_, n): (u16, usize) = input(v)?;
            match r4_fill(&sample_slots(n)) {
                FirstClear::Keep => json!([4, 4]),
                FirstClear::Fill {
                    temporary_grade,
                    placeholder,
                    target,
                    ..
                } => {
                    if k == "r4_dispatch" {
                        json!([temporary_grade, placeholder, 1])
                    } else {
                        json!([target, 0])
                    }
                }
            }
        }
        "wrapper_dispatch" => {
            let (_, idx): (u16, usize) = input(v)?;
            let mut slots = sample_slots(6);
            for s in &mut slots[..idx] {
                s[4] = 1
            }
            ensure(!prior_ids(&slots, idx).contains(&1), "prior placeholder")?;
            json!([P, idx, 1])
        }
        "attempt_preservation" => {
            let (seed, t) = input(v)?;
            boolean(preserve_attempt(seed, 37, t))
        }
        "stage_random_slots" => {
            let (item, grade, pattern, seed, n): (u16, u8, u8, u32, usize) = input(v)?;
            let ctx = ScrollContext::new(item, grade)?;
            let mut reqs = vec![SlotRequest::default(); n];
            reqs[0].bonus = pattern == 1;
            ctx.mark_slot(&mut reqs[1]);
            let mut g = Stream::new(seed);
            let fields: Vec<_> = r
                .stage_random_slots(ctx, &reqs, &mut g)?
                .into_iter()
                .map(|s| s.map_or((u32::MAX, 0, 0), |x| (u32::from(x.id), x.roll, x.category)))
                .collect();
            json!([fields, g.state()])
        }
        "category_fixed" => {
            let (_, _, ids): (u16, u8, Vec<u16>) = input(v)?;
            json!(ids
                .into_iter()
                .map(|i| r.fixed_category(i, 192))
                .collect::<Result<Vec<_>>>()?)
        }
        "category_pool" | "category_draw" => {
            let (grade, seed, n) = input(v)?;
            let grade = Grade::new(grade)?;
            let mut used = [0; 32];
            used[13] = n;
            if k == "category_pool" {
                json!(r.category_pool(grade, &used)?)
            } else {
                let mut g = Stream::new(seed);
                json!([
                    r.category_allocator(grade, &mut used, 192, &mut g)?,
                    used,
                    g.state()
                ])
            }
        }
        "painting_index" => {
            let n = input::<usize>(v)?;
            json!([painting_target(std::array::from_fn(|i| i < n)), 0])
        }
        "painting_bit" => {
            let (_, filled): (usize, u8) = input(v)?;
            json!(painting_flags(0, filled != 0))
        }
        _ => return Err(format!("unhandled group {k}")),
    };
    Ok(result)
}
pub fn run(r: &Resources, addresses: &BTreeMap<usize, usize>, proof: &Value) -> Result<()> {
    let groups = proof["cases"].as_object().ok_or("B1 groups")?;
    let mut passed = 0;
    for (name, list) in groups {
        let cases = list.as_array().ok_or("cases")?;
        ensure(proof["counts"][name] == cases.len(), "B1 case count")?;
        for case in cases {
            let v = &case["inputs"];
            let actual = compare(r, addresses, name, v).map_err(|e| format!("{name} {v} {e}"))?;
            if actual != case["native"] {
                return Err(format!(
                    "{name} {v} got {actual} expected {}",
                    case["native"]
                ));
            }
            passed += 1;
        }
    }
    ensure(passed == 8179 && groups.len() == 60, "B1 coverage")?;
    println!(
        "B1 {passed}/8179 native projections across {} groups.",
        groups.len()
    );
    Ok(())
}
