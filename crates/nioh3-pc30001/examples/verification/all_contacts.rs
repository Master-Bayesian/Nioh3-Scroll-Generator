//! All contact signatures with small, independently compared bag slices.
//! This code belongs to an offline example, never to the portable application.
use super::{
    compare_small, Actor, Bag, Book, Builder, Correction, Engine, Execution, Model, Policy, Result,
    Trial,
};
use serde_json::{json, Value};
pub(super) fn run<'a>(
    builder: &'a Builder<'a>,
    bag: &'a Bag,
    books: &'a [Book],
    actor: &'a Actor,
    correction: &'a Correction,
) -> Result<Vec<Value>> {
    let mut output = Vec::new();
    for b in books {
        let mut count = 0;
        let mut checked = 0;
        let mut spaces = 0;
        let mut features = [0u64; 6];
        let f = b.family;
        if !nioh3_pc30001::combat::action::is_bare_handed(f)
            && bag.weapons(f, None).map_err(|_| "family")?.is_empty()
        {
            return Err("missing weapon".into());
        }
        for a in &b.actions {
            for hit in &a.contacts {
                let sample =
                    u32::from(f) * 1000003 + u32::from(a.index) * 259 + u32::from(hit.ordinal) + 1;
                let prior = (sample % 10) as u8;
                let trial = Trial::Contact {
                    model: Model {
                        r: builder.r,
                        actor,
                        correction,
                    },
                    action: a,
                    hit,
                    prior,
                    scenario: nioh3_pc30001::combat::contact::Scenario::default(),
                };
                let mut e = Engine::bind(
                    builder,
                    bag,
                    f,
                    Policy {
                        different_cores: sample % 2 == 1,
                        ..Policy::default()
                    },
                    trial,
                )
                .map_err(|x| format!("bind {f} {} {} {x:?}", a.index, hit.ordinal))?;
                compare_small::restrict(&mut e, sample);
                // Vary a rotating six-slot slice of the physical rows.
                // At most 64 assignments, each with one or two attacking hands.
                for (slot, ids) in e.domain.slots.iter_mut().enumerate() {
                    if (slot * 5 + sample as usize) % 13 >= 6 {
                        ids.retain(|&id| id == e.domain.base[slot]);
                    }
                }
                let r = e
                    .run(Execution {
                        threads: 1,
                        ..Execution::default()
                    })
                    .map_err(|x| format!("solve {f} {} {} {x:?}", a.index, hit.ordinal))?;
                let n = compare_small::verify(&e, &r)
                    .map_err(|x| format!("verify {f} {} {} {x}", a.index, hit.ordinal))?;
                checked += n;
                spaces += u64::from(n > 1);
                for (total, flag) in features.iter_mut().zip([
                    hit.uses_unarmed,
                    a.airborne,
                    hit.pierce,
                    hit.second,
                    a.assassination,
                    hit.element.is_some(),
                ]) {
                    *total += u64::from(flag);
                }
                count += 1;
            }
        }
        eprintln!(
            "sweep level={} family={f} contacts={count} oracle={checked}",
            actor.level
        );
        output.push(json!({"family":f,"contacts":count,"checked":checked,"nontrivial":spaces,"special":features}));
    }
    Ok(output)
}
