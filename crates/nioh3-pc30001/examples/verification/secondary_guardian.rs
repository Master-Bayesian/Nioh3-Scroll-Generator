//! Test the structural branch for the zero-valued five-piece unlock.
//! Only the in-memory clone gets artificial set membership. This does not
//! describe an obtainable loadout or participate in either real-save result.
use super::{
    compare_small, Actor, Bag, Book, Builder, Correction, Engine, Execution, Model, Policy, Result,
    Trial,
};
use nioh3_pc30001::combat::groups::BOTH_SPIRITS;
use serde_json::{json, Value};

const SIDE: u16 = 0xcd36;
const MEMBERS: [u16; 5] = [42340, 7557, 18743, 52988, 61631];

pub(super) fn run<'a>(
    builder: &'a Builder<'a>,
    source: &Bag,
    books: &'a [Book],
    actor: &'a Actor,
    correction: &'a Correction,
) -> Result<Vec<Value>> {
    let mut output = Vec::new();
    for b in books {
        let f = b.family;
        let mut policy = Policy::default();
        let mut bag = source.clone();
        let base = bag.baseline(f, &policy).map_err(|_| "baseline")?;
        if !nioh3_pc30001::combat::action::is_bare_handed(f) {
            policy.weapon = Some(base.key[base.hand]);
        }
        let d = bag
            .domain(builder.tables, f, base, &policy)
            .map_err(|_| "positions")?;
        let mut target = d.base;
        for (j, id) in MEMBERS.into_iter().enumerate() {
            let slot = j + 3;
            let orig = *d.slots[slot]
                .iter()
                .find(|&&i| usize::from(i) < bag.entries.len())
                .ok_or("armor")?;
            let mut item = bag.entries[usize::from(orig)].clone();
            item.gear.marker = SIDE;
            item.gear.id = id;
            item.gear.level = 220;
            item.gear.permitted = true;
            item.slots = 1 << base.position(slot);
            target[slot] = u16::try_from(bag.entries.len())?;
            bag.entries.push(item);
        }
        let action = b
            .actions
            .iter()
            .find(|a| !a.contacts.is_empty())
            .ok_or("contact")?;
        let trial = Trial::Contact {
            model: Model {
                r: builder.r,
                actor,
                correction,
            },
            action,
            hit: &action.contacts[0],
            prior: 0,
            scenario: nioh3_pc30001::combat::contact::Scenario::default(),
        };
        let mut engine =
            Engine::bind(builder, &bag, f, policy, trial).map_err(|x| format!("bind {x:?}"))?;
        for (i, ids) in engine.domain.slots.iter_mut().enumerate() {
            ids.retain(|&id| id == base.key[i] || id == target[i]);
        }
        let active = engine
            .evaluate(target, None)
            .map_err(|x| format!("assembly {x:?}"))?;
        let tiers = active.assembly.sets[usize::from(base.style)]
            .rewards(builder.tables, false)
            .map_err(|_| "tiers")?;
        let tier = tiers
            .iter()
            .find(|r| r.id.side == SIDE && r.key == BOTH_SPIRITS && r.raw == 0 && r.threshold == 5)
            .ok_or("unlock")?;
        let inactive = engine
            .evaluate(target, Some(tier.id))
            .map_err(|_| "omission")?;
        let on = &active.assembly.groups;
        let off = &inactive.assembly.groups;
        if on.lookup(BOTH_SPIRITS).is_none() || off.lookup(BOTH_SPIRITS).is_some() {
            return Err("unlock presence".into());
        }
        let changes = on
            .rows()
            .filter(|&(k, _, _)| k != BOTH_SPIRITS && on.lookup(k) != off.lookup(k))
            .count();
        let report = engine
            .run(Execution {
                threads: 1,
                ..Execution::default()
            })
            .map_err(|x| format!("solve {x:?}"))?;
        let n = compare_small::verify(&engine, &report)?;
        if n != 32 {
            return Err("fixture volume".into());
        }
        output.push(json!({"family":f,"checked":n,"differentGroups":changes,
          "with":active.line.total,"without":inactive.line.total,"best":report.leads[0].best.line.total}));
    }
    if !output
        .iter()
        .any(|r| r["differentGroups"].as_u64().unwrap_or(0) > 0)
    {
        return Err("no secondary effect".into());
    }
    Ok(output)
}
