//! Native smith menu guard, normalized slot debit and ordered workshop spending.
use nioh3_domain::equipment_generation::GENERATED_RECORD_BYTES;
use std::collections::BTreeMap;
use std::sync::OnceLock;

type Amounts = BTreeMap<u16, u32>;
type Item = (u16, u32, u16, u16, u16);
type Group = (u16, u16, u32, u32);
type Category = (u16, u16, u32);
type Catalog = (
    Vec<Item>,
    Vec<(u16, u16)>,
    Vec<Group>,
    Vec<Category>,
    Vec<[u16; 7]>,
    Vec<(f32, u32, u32)>,
    Vec<(u16, u16)>,
    f32,
);

fn catalog() -> Option<&'static Catalog> {
    static TABLE: OnceLock<Option<Catalog>> = OnceLock::new();
    TABLE
        .get_or_init(|| serde_json::from_slice(include_bytes!("pc202_temper.json")).ok())
        .as_ref()
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    effect: u16,
    signed_marker: bool,
    star: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SlotChange {
    item: u16,
    rarity: u8,
    level: u16,
    before: Slot,
    after: Slot,
}

impl SlotChange {
    pub fn from_records(
        before: &[u8; GENERATED_RECORD_BYTES],
        after: &[u8; GENERATED_RECORD_BYTES],
        slot: usize,
    ) -> Option<Self> {
        if slot >= 7 || before[..12] != after[..12] || before[0x30] != after[0x30] {
            return None;
        }
        let read = |r: &[u8; GENERATED_RECORD_BYTES]| {
            let at = 0x34 + 24 * slot;
            Some(Slot {
                effect: u16::try_from(u32::from_le_bytes(r[at + 4..at + 8].try_into().ok()?))
                    .ok()?,
                signed_marker: r[at + 13] & 0x80 != 0,
                star: r[at + 14] & 4 != 0,
            })
        };
        let flags = u32::from_le_bytes(before[0x18..0x1c].try_into().ok()?);
        Some(Self {
            item: u16::from_le_bytes(before[..2].try_into().ok()?),
            rarity: before[0x30],
            level: if flags & 0x20_0000 != 0 {
                0
            } else {
                u16::from_le_bytes(before[6..8].try_into().ok()?).min(180)
            },
            before: read(before)?,
            after: read(after)?,
        })
    }
}

fn add(amounts: &mut Amounts, item: u16, count: u32) -> Option<()> {
    if item != 0 && count != 0 {
        let balance = amounts.entry(item).or_default();
        *balance = balance.checked_add(count)?;
    }
    Some(())
}

struct Price {
    gold: u64,
    guard: Amounts,
    debit: Amounts,
}

fn price(change: &SlotChange) -> Option<Price> {
    let (items, effects, groups, categories, classes, grades, levels, b339) = catalog()?;
    let &(_, base, class, star_material, star_count) =
        items.get(items.binary_search_by_key(&change.item, |r| r.0).ok()?)?;
    let group_of = |effect| {
        let group = effects
            .get(effects.binary_search_by_key(&effect, |r| r.0).ok()?)?
            .1;
        groups.get(groups.binary_search_by_key(&group, |r| r.0).ok()?)
    };
    let old = group_of(change.before.effect)?;
    let new = group_of(change.after.effect)?;
    let category = categories.get(categories.binary_search_by_key(&new.1, |r| r.0).ok()?)?;
    let class = classes.get(classes.binary_search_by_key(&class, |r| r[0]).ok()?)?;
    let grade = usize::from(change.rarity);
    let &(rarity_price, base_count, effect_multiplier) = grades.get(grade)?;
    let class_material = *class.get(grade + 1)?;
    let level_price = levels
        .get(levels.binary_search_by_key(&change.level, |r| r.0).ok()?)?
        .1;
    let sale = (base as f32 * rarity_price * f32::from(level_price) / 1000.0) as u32;
    let gold = (sale as f32 * b339 * category.2 as f32 * new.2 as f32) as u32;
    let materials = |slot: Slot, group: &Group| {
        let mut amounts = Amounts::new();
        add(
            &mut amounts,
            category.1,
            group.2.checked_mul(effect_multiplier)?,
        )?;
        add(&mut amounts, class_material, base_count)?;
        if slot.star {
            add(&mut amounts, star_material, u32::from(star_count))?;
        }
        if slot.signed_marker {
            add(&mut amounts, 0xfe41, group.3)?;
        }
        Some(amounts)
    };
    Some(Price {
        gold: u64::from(gold),
        guard: materials(change.before, old)?,
        debit: materials(change.after, new)?,
    })
}

/// Minimum starting resources for this specific sequence. Each guard sees the
/// unmodified slot; the native debit sees the normalized replacement slot.
#[derive(Default, Debug)]
pub struct WorkshopReserve {
    pub gold: u64,
    required: Amounts,
}

impl WorkshopReserve {
    pub fn for_path(changes: &[SlotChange]) -> Option<Self> {
        let mut reserve = Self::default();
        let mut used = Amounts::new();
        for change in changes {
            let price = price(change)?;
            reserve.gold = reserve.gold.checked_add(price.gold)?;
            for (item, count) in price.guard {
                let needed = used.get(&item).copied().unwrap_or(0).checked_add(count)?;
                let peak = reserve.required.entry(item).or_default();
                *peak = (*peak).max(needed);
            }
            for (item, count) in price.debit {
                add(&mut used, item, count)?;
                let peak = reserve.required.entry(item).or_default();
                *peak = (*peak).max(used[&item]);
            }
        }
        Some(reserve)
    }
    pub fn material(&self, item: u16) -> u32 {
        self.required.get(&item).copied().unwrap_or(0)
    }
    pub fn funded(&self, gold: u64, quantity: impl Fn(u16) -> u32) -> bool {
        gold >= self.gold
            && self
                .required
                .iter()
                .all(|(&id, &count)| quantity(id) >= count)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn record(s: &str) -> [u8; GENERATED_RECORD_BYTES] {
        let mut bytes = [0; GENERATED_RECORD_BYTES];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap();
        }
        bytes
    }

    #[test]
    fn both_native_menus_require_the_full_ordered_payment() {
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_paid_temper_v202.json"
        ))
        .unwrap();
        let mut controls = 0;
        for row in rows {
            let before = record(row["before"].as_str().unwrap());
            let after = record(row["after"].as_str().unwrap());
            let change =
                SlotChange::from_records(&before, &after, row["slot"].as_u64().unwrap() as usize)
                    .unwrap();
            let single = WorkshopReserve::for_path(&[change]).unwrap();
            assert_eq!(Some(single.gold), row["fee"].as_u64());
            for case in row["cases"].as_array().unwrap() {
                let stocks = case["stocks"].as_object().unwrap();
                let quantity = |id| {
                    stocks.get(&format!("{id:04X}")).map_or(0, |q| {
                        q.as_array()
                            .unwrap()
                            .iter()
                            .map(|x| x.as_u64().unwrap() as u32)
                            .sum()
                    })
                };
                let funds = case["funds"][0].as_u64().unwrap();
                assert_eq!(
                    single.funded(funds, quantity),
                    case["code"] == 1,
                    "{}",
                    case["control"]
                );
                controls += 1;
            }
            let twice = WorkshopReserve::for_path(&[change, change]).unwrap();
            assert_eq!(twice.gold, 2 * single.gold);
            for (&id, &n) in &single.required {
                assert_eq!(twice.material(id), 2 * n);
            }
        }
        assert_eq!(controls, 11);
    }
}
