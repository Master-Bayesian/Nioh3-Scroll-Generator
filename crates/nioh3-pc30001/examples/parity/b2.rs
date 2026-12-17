//! B2 stores counts, not values. replay_b2.py fingerprints all native eq()
//! projections in verifier order after checking the complete original report.
use super::*;
use nioh3_pc30001::{
    equipment_rules::*,
    scroll_engine::{effective_level, WeightContext},
};
use std::collections::BTreeMap;

pub fn run(r: &Resources, proof: &Value) -> Result<()> {
    let mut checks = BTreeMap::<String, usize>::new();
    let mut results = Vec::new();
    macro_rules! record {
        ($label:expr,$v:expr) => {{
            let name = $label.to_string();
            *checks.entry(name.clone()).or_default() += 1;
            results.push(json!([name, $v]));
        }};
    }
    record!("R5 option", r.param(0x98fe)? as u32);
    for level in [1, 160, 180, 181, 190, 199, 200, 201, 210, 65535] {
        let stored = write_level(0, level, 0);
        record!("effective_level", effective_level(level, 0));
        record!("stored_level", stored);
        record!(
            "protected level",
            (
                effective_level(stored, 0x200000),
                write_level(stored, 12, 0x200000)
            )
        );
    }
    let classes = [
        ("weapon", 0x67ab),
        ("armor", 0xe990),
        ("accessory", 0xa05e),
        ("soul", 0x8443),
    ];
    for (name, id) in classes {
        let item = r.item(id)?;
        for g in 0..7 {
            record!(
                format!("secondary selector {name}"),
                u8::from(secondary(item))
            );
            record!(format!("familiarity cap {name}"), familiarity_cap(item, g));
        }
    }
    for level in 1..=200 {
        let roll = [0, 65, 79, 80, 96, 100, 107][usize::from(level % 7)];
        for fam in 0..=1 {
            for acc in 0..=1 {
                let v = r.normalize_slot(0x629d, roll, level, fam != 0, acc != 0)?;
                record!(
                    format!("normalize fam={fam} secondary={acc}"),
                    (v.value, v.familiarity, v.roll, v.group)
                );
                if fam == 0 && acc == 0 {
                    record!(
                        "R5 seven-slot writer",
                        r.normalize_slot(
                            0x629d,
                            roll,
                            Grade::new(5)?.value_level(level),
                            false,
                            false
                        )?
                        .value
                    );
                }
            }
        }
    }
    for level in [0, 1, 179, 180, 181, 190, 199, 200, 201, 210] {
        record!(
            "soul commit level component",
            15000 + r.soul_price(Grade::new(5)?, level, 0, 1)?.level
        );
    }
    for g in [0, 1, 2, 3, 4, 5, 6, 7, 255] {
        let h = BuilderHeader::new(0x8443, 210, g, 8);
        record!("builder grade and plus", (h.grade.get(), h.plus));
    }
    for j in 1..=5 {
        record!("penance successful promotion target", promotion_target(j)?);
    }
    for flags in 0..4 {
        let addr = match Grant::from_flags(flags) {
            Grant::Open => 0x318940,
            Grant::Eight | Grant::Both => 0x318980,
            Grant::Nine => 0x318973,
        };
        record!("skill entitlement dispatch", addr);
    }
    for level in [0, 1, 199, 200, 210, 500, 501] {
        for col in 0..6 {
            record!("five-column scale", r.scale(col, level));
        }
    }
    for mode in 0..=1 {
        for depth in [0, 20, 21, 255] {
            record!(
                "context Grace bits",
                hex(&context_bytes(stage_mask(mode << 26, depth)))
            );
        }
    }
    for x in r
        .effect
        .rows()
        .iter()
        .filter(|x| u32at(*x, 60) != 0 && u32at(*x, 76) != 0 && u32at(*x, 60) != u32at(*x, 56))
        .take(20)
    {
        record!(
            "ng5 R4 weight",
            r.weight_factor(
                x,
                WeightContext {
                    ng: 4,
                    rarity: 5,
                    progress: [9999; 4],
                    selector: 0
                }
            )?
            .to_bits()
        );
    }
    for j in 1..=5 {
        let (a, b) = active_caps(j)?;
        record!("active plus ceiling after selector load", a);
        record!("shrine increase ceiling", b);
        for proposed in [1, 45, 100, 105, 121] {
            record!("shrine plus write", shrine_plus(j, proposed)?);
        }
    }
    for n in [6999, 7000, 7999, 8000, 8999, 9000] {
        record!("progress bins", progress_bin(n));
    }
    for ng in 0..=5 {
        record!("direct base", direct_level(ng, false)?);
        let v = direct_level(ng, true)?;
        record!("direct increment before clamp", (v, v));
    }
    for flags in [0, 4, 8, 0x800, 0x80c] {
        for kind in 0..2 {
            for hell in [false, true] {
                for mask in 0..8 {
                    for enabled in [1, 2, 4] {
                        record!(
                            "mode gate",
                            u8::from(mode_gate(flags, mask, kind, hell, enabled))
                        );
                    }
                }
            }
        }
    }
    for g in 0..6 {
        for ng in 0..6 {
            for n in [0, 1, 2, 3, 7, 12] {
                record!(
                    "penance rarity",
                    r.penance_rarity(Grade::new(g)?, ng, n)?.unwrap_or(u32::MAX)
                );
            }
        }
    }
    for ng in 0..6 {
        for n in [0, 1, 7, 10] {
            for plus in [0, 14, 15, 29, 30, 99, 100] {
                record!(
                    "penance upgrade",
                    r.penance_upgrade(ng, n, plus)?.unwrap_or(u32::MAX)
                );
            }
        }
    }
    for ng in 0..6 {
        for inc in [false, true] {
            record!("penance floor dispatch", penance_level(ng, 0, inc)?);
        }
    }
    for (name, id) in classes {
        record!(format!("innate pair {name}"), innate(r.item(id)?));
    }
    for state in [0, 3] {
        record!(
            "hell slot route",
            if hell_route(state) {
                0x202663
            } else {
                0x202a22
            }
        );
    }
    for (_, id) in classes {
        for g in 0..6 {
            let [a, b] = item_range(r.item(id)?, Grade::new(g)?);
            record!(
                "item range",
                hex(&[a.to_le_bytes(), b.to_le_bytes()].concat())
            );
        }
    }
    for ng in 2..=5 {
        for inc in [false, true] {
            record!("penance add", penance_level(ng, 0, inc)?);
            record!("penance max", penance_level(ng, 181, inc)?);
        }
    }
    for (a, b) in [(170, 190), (200, 180), (200, 200), (0, 150)] {
        record!("forge rank max", forge_rank(a, b));
        record!("temper arguments", temper_arguments(a, b, true, 200));
    }
    for (name, id) in classes {
        let mut slots = [u32::MAX, 0x629d, 0x53bc, u32::MAX, 0x1dd4, 0x6efd, u32::MAX].map(|k| {
            let mut s = [0; 24];
            s[4..8].copy_from_slice(&k.to_le_bytes());
            s[12] = 79;
            s
        });
        r.exchange(id, &mut slots)?;
        record!(format!("exchange {name}"), hex(slots.as_flattened()));
        for grade in 4..7 {
            let h = BuilderHeader::new(id, 210, grade, 5);
            record!(
                format!("pre-fault header {name}"),
                (h.item, h.stored_level, h.grade.get())
            );
            record!(format!("builder level input {name}"), h.raw_level);
        }
        record!(
            format!("generation mode input {name}"),
            (r.item(id)?[386], context_bytes(stage_mask(0, 0))[0])
        );
    }
    record!("hell context", hell_context(0, 1, 0));
    record!("hell flag", converted_flags(0));
    for kind in 1..=3 {
        record!(
            "skill kind gate",
            if restricted_kind(kind) {
                0x8296c5
            } else {
                0x8296eb
            }
        );
    }
    ensure(
        json!(checks) == proof["checks"] && results.len() == 2205,
        "B2 case matrix",
    )?;
    let digest = sha256_hex(&serde_json::to_vec(&results).map_err(|e| e.to_string())?);
    ensure(
        digest == "92832445b9cee10eb98fec9e9dd802841368049f37b740525e19270d75c5f0d1",
        &format!("B2 native digest mismatch {digest}"),
    )?;
    println!(
        "B2 {}/2205 native projections across {} groups (ordered SHA-256 {digest})",
        results.len(),
        checks.len()
    );
    Ok(())
}
