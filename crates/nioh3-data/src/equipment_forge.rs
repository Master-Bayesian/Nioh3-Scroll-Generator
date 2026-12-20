//! PC v2.02 blacksmith issue conditions, from original menu 0x20C8870.
use crate::equipment_reward::DropHeader;
use std::sync::OnceLock;

struct ForgeCatalog {
    rank_levels: Vec<(u16, u16)>,
    campaign_bonuses: Vec<(u16, u16, u32)>,
    level_prices: Vec<(u16, u16)>,
    rarity_prices: [f32; 5],
    price_divisor: f32,
    material_scale: [u32; 5],
    recipes: Vec<Recipe>,
}

type Recipe = (u16, u32, bool, u32, Vec<(u16, u32)>);

fn catalog() -> Option<ForgeCatalog> {
    let mut fields: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(include_bytes!("pc202_forge.json")).ok()?;
    Some(ForgeCatalog {
        rank_levels: serde_json::from_value(fields.remove("rank_levels")?).ok()?,
        campaign_bonuses: serde_json::from_value(fields.remove("campaign_bonuses")?).ok()?,
        level_prices: serde_json::from_value(fields.remove("level_prices")?).ok()?,
        rarity_prices: serde_json::from_value(fields.remove("rarity_prices")?).ok()?,
        price_divisor: serde_json::from_value(fields.remove("price_divisor")?).ok()?,
        material_scale: serde_json::from_value(fields.remove("material_scale")?).ok()?,
        recipes: serde_json::from_value(fields.remove("recipes")?).ok()?,
    })
}

/// 0x1C15BD8 takes the maximum of one, the saved effective rank and every
/// earned first-journey bonus. The highest installed threshold grants rank 185.
fn effective_rank(
    saved: u16,
    bonuses: &[(u16, u16, u32)],
    count: impl Fn(u16) -> Option<u32>,
) -> Option<u16> {
    let mut rank = saved.max(1);
    if rank < 185 {
        for &(key, bonus, threshold) in bonuses {
            if count(key)? >= threshold {
                rank = rank.max(bonus);
            }
        }
    }
    Some(rank)
}

/// Match an actually available recipe, its level, menu fee and both material banks.
/// The standard forge emits an initial +0 and one independent seed draw per item.
pub fn admits(
    item: u16,
    header: DropHeader,
    saved_rank: u16,
    gold: u64,
    campaign_count: impl Fn(u16) -> Option<u32>,
    learned: impl Fn(u32) -> bool,
    quantity: impl Fn(u16) -> u32,
) -> bool {
    static CATALOG: OnceLock<Option<ForgeCatalog>> = OnceLock::new();
    let Some(table) = CATALOG.get_or_init(catalog).as_ref() else {
        return false;
    };
    let grade = usize::from(header.rarity);
    let Some(&rarity_price) = table.rarity_prices.get(grade) else {
        return false;
    };
    if header.plus != 0 {
        return false;
    }
    let Some(effective_rank) = effective_rank(saved_rank, &table.campaign_bonuses, campaign_count)
    else {
        return false;
    };
    let Some(index) = table
        .rank_levels
        .partition_point(|&(rank, _)| rank <= effective_rank)
        .checked_sub(1)
    else {
        return false;
    };
    if table.rank_levels[index].1 != header.level {
        return false;
    }
    let Ok(i) = table
        .level_prices
        .binary_search_by_key(&header.level, |&(level, _)| level)
    else {
        return false;
    };
    let level_price = f32::from(table.level_prices[i].1);
    let first = table.recipes.partition_point(|r| r.0 < item);
    table.recipes[first..]
        .iter()
        .take_while(|r| r.0 == item)
        .any(|r| {
            let (_, key, requires_opening, base, materials) = r;
            if *requires_opening && !learned(*key) {
                return false;
            }
            let sale = (*base as f32 * rarity_price * level_price / table.price_divisor) as u32;
            let fee = (sale as f32 * 2.0) as u32;
            gold >= u64::from(fee)
                && materials.iter().all(|&(material, count)| {
                    quantity(material) >= count.saturating_mul(table.material_scale[grade])
                })
        })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn original_early_mission_and_storage_boundaries() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/equipment_early_forge_v202.json"
        ))
        .unwrap();
        let rows: Vec<(u16, u32, u16)> =
            serde_json::from_value(fixture["counters"].clone()).unwrap();
        let table = catalog().unwrap();
        assert_eq!(rows.len(), 136);
        for (key, value, original_bonus) in rows {
            let found = effective_rank(0, &table.campaign_bonuses, |k| {
                Some(if k == key { value } else { 0 })
            });
            assert_eq!(found, Some(original_bonus.max(1)));
        }
        for record in fixture["records"].as_array().unwrap() {
            let header = DropHeader {
                seed: record["seed"].as_u64().unwrap() as u16,
                level: record["level"].as_u64().unwrap() as u16,
                plus: 0,
                rarity: record["grade"].as_u64().unwrap() as u8,
            };
            let rank = record["rank"].as_u64().unwrap() as u16;
            let stocked = |header, count: Option<u32>| {
                admits(
                    0xc009,
                    header,
                    rank,
                    10_000_000,
                    |_| count,
                    |_| true,
                    |_| 100_000,
                )
            };
            assert!(stocked(header, Some(0)));
            assert!(!stocked(header, None));
            assert!(!stocked(DropHeader { plus: 1, ..header }, Some(0)));
        }
    }
}
