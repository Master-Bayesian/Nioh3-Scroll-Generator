//! Read-only skill capacity accounting over an already validated user save.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    user_layout::{PC30001_REVISION, PC30101_REVISION},
    DecryptedSave, SaveReadError,
};

const CAPACITY: u32 = 0x6EEA_1A44;
const BAG: u32 = 0xE255_E585;
const EXPLORATION: u32 = 0x42FF_28A9;
const SHOPS: u32 = 0xFAC3_C42A;
const OBJECTS: u32 = 0x1A71_30B5;
const MISSIONS: u32 = 0x5E2C_51C8;
const MARKERS: u32 = 0xE5C7_0128;
const FLAGS: u32 = 0xB480_1375;
const ENEMY_A: u32 = 0xA064_3F92;
const ENEMY_B: u32 = 0x22B2_E7BC;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Category {
    Common,
    Samurai,
    Ninja,
}

impl Category {
    const ALL: [Self; 3] = [Self::Common, Self::Samurai, Self::Ninja];
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ItemKind {
    Scroll,
    Note,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Expansion {
    Base,
    Dlc2,
}

#[derive(Deserialize, Serialize)]
struct Reward {
    category: Category,
    item_type: ItemKind,
    count: u32,
}

#[derive(Deserialize)]
struct RegionReward {
    tier: u32,
    #[serde(flatten)]
    reward: Reward,
}

#[derive(Deserialize)]
struct Region {
    region_id: u32,
    region_key: u32,
    name: String,
    era: String,
    thresholds: Vec<u32>,
    rewards: Vec<RegionReward>,
}

#[derive(Deserialize)]
struct Shop {
    source_id: String,
    shop_key: u32,
    group: u32,
    category: Category,
    item_type: ItemKind,
    price: u32,
    limit_candidate: Option<u32>,
    #[serde(default)]
    era: Option<String>,
    #[serde(default)]
    region: Option<String>,
    #[serde(default)]
    unpurchasable_bug: bool,
}

#[derive(Deserialize)]
struct MapPoint {
    object_id: u32,
    save_key: u32,
    era: String,
    kind: String,
    category: Category,
    item_type: ItemKind,
    count: u32,
    mask_bit: u32,
    x: f64,
    z: f64,
}

#[derive(Deserialize)]
struct MissionSlot {
    slot: u8,
    playthrough: u8,
    items: Vec<Reward>,
}

#[derive(Deserialize)]
struct Mission {
    mission_key: u32,
    name: String,
    era: String,
    slots: Vec<MissionSlot>,
}

#[derive(Deserialize)]
struct Enemy {
    enemy_id: u32,
    items: Vec<Reward>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, PartialOrd)]
enum CatalogVersion {
    #[serde(rename = "2.0.2.0")]
    Pc202,
    #[serde(rename = "3.0.1.0")]
    Pc301,
}

impl CatalogVersion {
    fn from_revision(revision: u32) -> Option<Self> {
        match revision {
            0x0202_0000 => Some(Self::Pc202),
            PC30001_REVISION | PC30101_REVISION => Some(Self::Pc301),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct CatalogEntry<T> {
    expansion: Expansion,
    min_version: CatalogVersion,
    #[serde(flatten)]
    row: T,
}

#[derive(Deserialize)]
struct Catalog {
    regions: Vec<CatalogEntry<Region>>,
    shops: Vec<CatalogEntry<Shop>>,
    map_points: Vec<CatalogEntry<MapPoint>>,
    missions: Vec<CatalogEntry<Mission>>,
    enemies: Vec<CatalogEntry<Enemy>>,
}

impl Catalog {
    fn load(source: &str) -> Result<Self, SaveReadError> {
        let catalog: Self = serde_json::from_str(source).map_err(invalid)?;
        validate_versions(&catalog.regions)?;
        validate_versions(&catalog.shops)?;
        validate_versions(&catalog.map_points)?;
        validate_versions(&catalog.missions)?;
        validate_versions(&catalog.enemies)?;
        Ok(catalog)
    }
}

fn validate_versions<T>(entries: &[CatalogEntry<T>]) -> Result<(), SaveReadError> {
    for entry in entries {
        let expected = match entry.expansion {
            Expansion::Base => CatalogVersion::Pc202,
            Expansion::Dlc2 => CatalogVersion::Pc301,
        };
        if entry.min_version != expected {
            return Err(invalid("catalog expansion and minimum version disagree"));
        }
    }
    Ok(())
}

fn supported<T>(
    entries: Vec<CatalogEntry<T>>,
    version: Option<CatalogVersion>,
) -> impl Iterator<Item = T> {
    entries
        .into_iter()
        .filter(move |entry| Some(entry.min_version) <= version)
        .map(|entry| entry.row)
}

fn invalid(message: impl std::fmt::Display) -> SaveReadError {
    SaveReadError::InvalidTransform {
        message: format!("SKILL_CAPACITY_INVALID: {message}"),
    }
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, SaveReadError> {
    bytes
        .get(offset..offset + 4)
        .and_then(|window| window.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or(SaveReadError::FieldOutOfRange { offset, width: 4 })
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, SaveReadError> {
    bytes
        .get(offset..offset + 2)
        .and_then(|window| window.try_into().ok())
        .map(u16::from_le_bytes)
        .ok_or(SaveReadError::FieldOutOfRange { offset, width: 2 })
}

fn blocks(mut remaining: &[u8]) -> Result<BTreeMap<u32, &[u8]>, SaveReadError> {
    let mut blocks = BTreeMap::new();
    while remaining.len() >= 8 {
        let tag = u32_at(remaining, 0)?;
        if tag == 0 {
            break;
        }
        let length = u32_at(remaining, 4)? as usize;
        let (payload, rest) = remaining
            .get(8..)
            .and_then(|bytes| bytes.split_at_checked(length))
            .ok_or_else(|| invalid(format!("truncated TLV {tag:#010x}")))?;
        if blocks.insert(tag, payload).is_some() {
            return Err(invalid(format!("duplicate TLV {tag:#010x}")));
        }
        remaining = rest;
    }
    Ok(blocks)
}

type Tables<'a> = BTreeMap<u32, &'a [u8]>;

fn records(
    payload: &[u8],
    stride: usize,
) -> Result<impl ExactSizeIterator<Item = &[u8]>, SaveReadError> {
    let bytes = payload.get(4..).ok_or_else(|| invalid("table header"))?;
    let rows = bytes.chunks_exact(stride);
    if !rows.remainder().is_empty() {
        return Err(invalid(format!("partial {stride}-byte table record")));
    }
    Ok(rows)
}

fn table<'a>(
    payload: Option<&&'a [u8]>,
    stride: usize,
    wide: bool,
) -> Result<Tables<'a>, SaveReadError> {
    let mut entries = BTreeMap::new();
    if let Some(payload) = payload {
        for record in records(payload, stride)? {
            let key = if wide {
                u32_at(record, 8)?
            } else {
                u16_at(record, 8)?.into()
            };
            if key != 0 {
                entries.insert(key, record);
            }
        }
    }
    Ok(entries)
}

#[derive(Serialize)]
struct Marker {
    group_value: u8,
    slot_index: usize,
    icon_id: u32,
    x: u32,
    z: u32,
}

fn markers(payload: &[u8]) -> Result<Vec<Marker>, SaveReadError> {
    let count = u32_at(payload, 0)? as usize;
    if count > 12 {
        return Err(invalid("too many saved marker groups"));
    }
    let groups = records(payload, 1821)?;
    let mut result = Vec::new();
    if groups.len() < count {
        return Err(invalid("truncated saved marker groups"));
    }
    for group in groups.take(count) {
        let group_value = group[8];
        let slots = u32_at(group, 17)? as usize;
        if slots > 50 {
            return Err(invalid("too many saved marker slots"));
        }
        for (slot_index, row) in group[21..]
            .as_chunks::<36>()
            .0
            .iter()
            .take(slots)
            .enumerate()
        {
            let icon_id = u32_at(row, 8)?;
            let x = u32_at(row, 20)?;
            let z = u32_at(row, 32)?;
            if (icon_id, x, z) != (0, 0, 0) {
                result.push(Marker {
                    group_value,
                    slot_index,
                    icon_id,
                    x,
                    z,
                });
            }
        }
    }
    Ok(result)
}

#[derive(Serialize)]
struct Summary {
    category: Category,
    base: u32,
    added: u32,
    total: u64,
    notes_held: u64,
    scrolls_held: u64,
    explained_note_units: i64,
    gap_notes: i64,
}

impl Summary {
    fn credit(&mut self, kind: ItemKind, count: u32) {
        self.explained_note_units += match kind {
            ItemKind::Scroll => i64::from(count) * 4,
            ItemKind::Note => i64::from(count),
        };
    }
}

fn summary(capacity: &[u8], bag: &[u8]) -> Result<Vec<Summary>, SaveReadError> {
    if u32_at(capacity, 0)? != 3 || capacity.len() != 76 {
        return Err(invalid("expected three capacity records"));
    }
    let mut held = BTreeMap::<u16, u64>::new();
    for row in records(bag, 232)? {
        let id = u16_at(row, 0)?;
        if id == u16_at(row, 2)?
            && matches!(id, 0x834d | 0x7bd0 | 0xd8fd | 0x6c68 | 0x133d | 0x6cce)
        {
            let quantity = crate::character::item_quantity(row).unwrap_or(1);
            *held.entry(id).or_default() += u64::from(quantity);
        }
    }
    let mut summary = Vec::with_capacity(3);
    let categories =
        Category::ALL
            .into_iter()
            .zip([(0x834d, 0x6c68), (0x7bd0, 0x133d), (0xd8fd, 0x6cce)]);
    for ((category, (scroll, note)), row) in categories.zip(capacity[4..].as_chunks::<24>().0) {
        if [
            u32_at(row, 0)?,
            u32_at(row, 4)?,
            u32_at(row, 12)?,
            u32_at(row, 16)?,
        ] != [0x4404_FE9A, 4, 0x68BA_C844, 4]
        {
            return Err(invalid("unexpected capacity field tags"));
        }
        let base = u32_at(row, 8)?;
        let added = u32_at(row, 20)?;
        summary.push(Summary {
            category,
            base,
            added,
            total: u64::from(base) + u64::from(added),
            notes_held: held.get(&note).copied().unwrap_or_default(),
            scrolls_held: held.get(&scroll).copied().unwrap_or_default(),
            explained_note_units: 0,
            gap_notes: 0,
        });
    }
    Ok(summary)
}

fn read_skills(
    tlv: &[u8],
    catalog: Catalog,
    version: Option<CatalogVersion>,
) -> Result<Value, SaveReadError> {
    let blocks = blocks(tlv)?;
    let required = |tag| {
        blocks
            .get(&tag)
            .copied()
            .ok_or_else(|| invalid(format!("missing TLV {tag:#010x}")))
    };
    let mut summary = summary(required(CAPACITY)?, required(BAG)?)?;
    let exploration = table(Some(&required(EXPLORATION)?), 46, false)?;
    let shop_table = table(Some(&required(SHOPS)?), 38, false)?;
    let objects = table(Some(&required(OBJECTS)?), 173, true)?;
    let mission_table = table(Some(&required(MISSIONS)?), 385, false)?;
    let flags = table(blocks.get(&FLAGS), 64, false)?;
    let enemy_a = table(blocks.get(&ENEMY_A), 32, true)?;
    let enemy_b = table(blocks.get(&ENEMY_B), 32, true)?;
    let markers = blocks
        .get(&MARKERS)
        .map(|payload| markers(payload))
        .transpose()?
        .unwrap_or_default();

    let mut regions = Vec::new();
    for region in supported(catalog.regions, version) {
        let (score, claimed) = match exploration.get(&region.region_key) {
            Some(row) => (u32_at(row, 20)?, u32::from(u16_at(row, 44)?)),
            None => (0, 0),
        };
        let level = region
            .thresholds
            .iter()
            .filter(|threshold| score >= **threshold)
            .count();
        let effective_tier = claimed.max(level as u32);
        let mut rewards = Vec::new();
        for reward in region.rewards {
            let claimed = effective_tier >= reward.tier;
            if claimed {
                summary[reward.reward.category as usize]
                    .credit(reward.reward.item_type, reward.reward.count);
            }
            rewards.push(json!({"tier":reward.tier,"reward":reward.reward,"claimed":claimed}));
        }
        regions.push(
            json!({"id":region.region_id,"name":region.name,"era":region.era,
            "score":score,"level":level,"tier_claimed":claimed,"rewards":rewards}),
        );
    }

    let mut shops = Vec::new();
    for shop in supported(catalog.shops, version) {
        let bought = shop_table
            .get(&shop.shop_key)
            .map(|r| u32_at(r, 18))
            .transpose()?
            .unwrap_or_default();
        summary[shop.category as usize].credit(shop.item_type, bought);
        shops.push(json!({
            "id": shop.source_id,
            "shop_key": shop.shop_key,
            "group": shop.group,
            "category": shop.category,
            "item_type": shop.item_type,
            "price": shop.price,
            "bought": bought,
            "remaining": shop.limit_candidate.map(|limit| limit.saturating_sub(bought)),
            "era": shop.era,
            "region": shop.region,
            "unpurchasable_bug": shop.unpurchasable_bug,
        }));
    }

    let mut seen = BTreeSet::new();
    let mut map_points = Vec::new();
    for point in supported(catalog.map_points, version) {
        let (opened, ng_states) = match objects.get(&point.object_id) {
            Some(row) => {
                let states = &row[37..41];
                let mask_set = u32_at(row, 20)? & point.mask_bit != 0;
                (
                    states.iter().any(|&value| value != 0) || mask_set,
                    Some(states),
                )
            }
            None => (false, None),
        };
        let flag_present = (point.save_key != 0 && blocks.contains_key(&FLAGS))
            .then(|| flags.contains_key(&point.save_key));
        if opened && seen.insert(point.object_id) {
            summary[point.category as usize].credit(point.item_type, point.count);
        }
        map_points.push(json!({"object_id":point.object_id,"era":point.era,"kind":point.kind,
            "category":point.category,"item_type":point.item_type,"count":point.count,"x":point.x,"z":point.z,
            "opened":opened,"ng_states":ng_states,"flag_present":flag_present,"strict_confirmed":opened && flag_present == Some(true)}));
    }

    let mut missions = Vec::new();
    for mission in supported(catalog.missions, version) {
        let mut slots = Vec::new();
        for slot in mission.slots {
            if slot.slot > 4 {
                return Err(invalid("mission slot exceeds the supported playthroughs"));
            }
            let cleared = mission_table
                .get(&mission.mission_key)
                .is_some_and(|row| row[70 + usize::from(slot.slot)] != 0);
            if cleared {
                for reward in &slot.items {
                    summary[reward.category as usize].credit(reward.item_type, reward.count);
                }
            }
            slots
                .push(json!({"playthrough":slot.playthrough,"cleared":cleared,"items":slot.items}));
        }
        missions.push(
            json!({"id":mission.mission_key,"name":mission.name,"era":mission.era,"slots":slots}),
        );
    }

    let mut enemies = Vec::new();
    for enemy in supported(catalog.enemies, version) {
        let defeated = blocks.contains_key(&ENEMY_A).then(|| {
            enemy_a
                .get(&enemy.enemy_id)
                .is_some_and(|row| row[24..32].iter().any(|&value| value != 0))
        });
        if defeated == Some(true) {
            for reward in &enemy.items {
                summary[reward.category as usize].credit(reward.item_type, reward.count);
            }
        }
        enemies.push(json!({"id":enemy.enemy_id,"defeated":defeated,
            "in_auxiliary_table":enemy_b.contains_key(&enemy.enemy_id),"items":enemy.items}));
    }
    for row in &mut summary {
        row.gap_notes = i64::from(row.added) * 4 + row.notes_held as i64 - row.explained_note_units;
    }

    Ok(
        json!({"dlc2":version == Some(CatalogVersion::Pc301),"summary":summary,"regions":regions,"shops":shops,
        "map_points":map_points,"missions":missions,"enemies":enemies,"markers":markers}),
    )
}

/// Analyze the progress recorded in one validated save. Unlockable catalog
/// entries follow its on-disk revision, independently of the installed game.
pub fn analyze(save: &DecryptedSave, catalog: &str) -> Result<Value, SaveReadError> {
    let catalog = Catalog::load(catalog)?;
    let tlv = save
        .as_bytes()
        .get(0x190..)
        .ok_or_else(|| invalid("save header"))?;
    let version = CatalogVersion::from_revision(u32_at(save.as_bytes(), 8)?);
    read_skills(tlv, catalog, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tlv(bytes: &mut Vec<u8>, tag: u32, payload: &[u8]) {
        bytes.extend(tag.to_le_bytes());
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
    }

    fn set_word(row: &mut [u8], offset: usize, value: u32) {
        row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn table_row(bytes: &mut Vec<u8>, tag: u32, record: &[u8]) {
        let mut payload = vec![0; 4];
        payload.extend(record);
        tlv(bytes, tag, &payload);
    }

    fn sample() -> (Vec<u8>, String) {
        let mut bytes = Vec::new();
        let mut capacity = 3u32.to_le_bytes().to_vec();
        for added in [9, 0, 0] {
            for field in [0x4404_FE9A_u32, 4, 10, 0x68BA_C844, 4, added] {
                capacity.extend(field.to_le_bytes());
            }
        }
        tlv(&mut bytes, CAPACITY, &capacity);

        let mut bag = [0; 232 * 2];
        set_word(&mut bag, 0, 0x6c68_6c68);
        set_word(&mut bag, 4, 3);
        set_word(&mut bag, 232, 0x834d_834d);
        set_word(&mut bag, 236, 2);
        table_row(&mut bytes, BAG, &bag);
        let mut region = [0; 46];
        set_word(&mut region, 8, 42);
        set_word(&mut region, 20, 80);
        table_row(&mut bytes, EXPLORATION, &region);
        let mut shop = [0; 38];
        set_word(&mut shop, 8, 43);
        set_word(&mut shop, 18, 2);
        table_row(&mut bytes, SHOPS, &shop);
        let mut point = [0; 173];
        set_word(&mut point, 8, 44);
        set_word(&mut point, 20, 0x100);
        point[39] = 1;
        table_row(&mut bytes, OBJECTS, &point);
        let mut flag = [0; 64];
        set_word(&mut flag, 8, 45);
        table_row(&mut bytes, FLAGS, &flag);
        let mut mission = [0; 385];
        set_word(&mut mission, 8, 46);
        mission[71] = 1;
        table_row(&mut bytes, MISSIONS, &mission);
        let mut enemy = [0; 32];
        set_word(&mut enemy, 8, 0x12_1234);
        enemy[24] = 1;
        table_row(&mut bytes, ENEMY_A, &enemy);
        table_row(&mut bytes, ENEMY_B, &enemy);
        let mut marker = vec![0; 4 + 1821];
        set_word(&mut marker, 0, 1);
        marker[12] = 0x96;
        set_word(&mut marker, 21, 50);
        set_word(&mut marker, 33, 21655);
        set_word(&mut marker, 45, 300);
        set_word(&mut marker, 57, 400);
        tlv(&mut bytes, MARKERS, &marker);

        let item = json!({"category":"common","item_type":"scroll","count":1});
        let mut exploration_item = item.clone();
        exploration_item["tier"] = json!(2);
        let map_point = json!({"object_id":44,"save_key":45,"era":"Sengoku","kind":"pickup",
            "category":"common","item_type":"scroll","count":1,"mask_bit":256,"x":300,"z":400,
            "expansion":"base","min_version":"2.0.2.0"});
        let catalog = json!({
            "regions":[{"region_id":1,"region_key":42,"name":"Region","era":"Sengoku","thresholds":[20,50,90,100],
                "rewards":[exploration_item],"expansion":"base","min_version":"2.0.2.0"},
                {"region_id":2,"region_key":99,"name":"DLC","era":"Shimabara","thresholds":[20,50,90,100],"rewards":[],"expansion":"dlc2","min_version":"3.0.1.0"}],
            "shops":[{"source_id":"shop","shop_key":43,"group":0,"category":"common","item_type":"note",
                "price":4,"limit_candidate":3,"expansion":"base","min_version":"2.0.2.0"}],
            "map_points":[map_point.clone(),map_point],
            "missions":[{"mission_key":46,"name":"Mission","era":"Sengoku",
                "slots":[{"slot":1,"playthrough":2,"items":[item.clone()]}],"expansion":"base","min_version":"2.0.2.0"}],
            "enemies":[{"enemy_id":0x12_1234,"items":[item],"expansion":"dlc2","min_version":"3.0.1.0"}]
        });
        (bytes, catalog.to_string())
    }

    #[test]
    fn reads_all_ten_tags_and_accounts_for_only_eligible_rewards(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (bytes, catalog) = sample();
        let base = read_skills(
            &bytes,
            Catalog::load(&catalog)?,
            Some(CatalogVersion::Pc202),
        )?;
        let dlc = read_skills(
            &bytes,
            Catalog::load(&catalog)?,
            Some(CatalogVersion::Pc301),
        )?;
        assert_eq!(base["summary"][0]["total"], 19);
        assert_eq!(base["summary"][0]["notes_held"], 3);
        assert_eq!(base["summary"][0]["scrolls_held"], 2);
        assert_eq!(base["summary"][0]["explained_note_units"], 14);
        assert_eq!(base["summary"][0]["gap_notes"], 25);
        assert_eq!(dlc["summary"][0]["gap_notes"], 21);
        assert_eq!(base["regions"].as_array().map(Vec::len), Some(1));
        assert_eq!(dlc["regions"].as_array().map(Vec::len), Some(2));
        assert_eq!(base["shops"][0]["remaining"], 1);
        assert_eq!(base["shops"][0]["shop_key"], 43);
        assert!(base["shops"][0]["era"].is_null());
        assert!(base["shops"][0]["region"].is_null());
        assert_eq!(base["shops"][0]["unpurchasable_bug"], false);
        assert_eq!(base["missions"][0]["slots"][0]["cleared"], true);
        assert_eq!(base["map_points"][0]["strict_confirmed"], true);
        assert_eq!(base["markers"][0]["icon_id"], 21655);
        assert_eq!(dlc["enemies"][0]["defeated"], true);
        assert_eq!(dlc["enemies"][0]["in_auxiliary_table"], true);
        Ok(())
    }

    #[test]
    fn distinguishes_missing_enemy_from_missing_table() -> Result<(), Box<dyn std::error::Error>> {
        let (mut bytes, catalog) = sample();
        let mut data: serde_json::Value = serde_json::from_str(&catalog)?;
        data["enemies"][0]["enemy_id"] = json!(123);
        let read = |bytes: &[u8]| {
            read_skills(
                bytes,
                Catalog::load(&data.to_string())?,
                Some(CatalogVersion::Pc301),
            )
        };
        assert_eq!(read(&bytes)?["enemies"][0]["defeated"], false);
        let offset = bytes
            .windows(4)
            .position(|w| w == ENEMY_A.to_le_bytes())
            .ok_or("missing fixture tag")?;
        bytes[offset] ^= 1;
        assert!(read(&bytes)?["enemies"][0]["defeated"].is_null());
        Ok(())
    }

    #[test]
    fn filters_by_save_revision_even_with_the_same_legacy_layout() -> Result<(), SaveReadError> {
        let (bytes, catalog) = sample();
        for (revision, expected_regions) in [
            (0x0201_0000, 0),
            (0x0202_0000, 1),
            (PC30001_REVISION, 2),
            (PC30101_REVISION, 2),
        ] {
            let report = read_skills(
                &bytes,
                Catalog::load(&catalog)?,
                CatalogVersion::from_revision(revision),
            )?;
            assert_eq!(
                report["regions"].as_array().map(Vec::len),
                Some(expected_regions)
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_inconsistent_catalog_expansion_and_minimum_version(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (_, catalog) = sample();
        let mut catalog: Value = serde_json::from_str(&catalog)?;
        catalog["map_points"][0]["min_version"] = json!("3.0.1.0");
        assert!(Catalog::load(&catalog.to_string()).is_err());
        catalog["map_points"][0]["min_version"] = json!("2.0.2.0");
        catalog["enemies"][0]["min_version"] = json!("2.0.2.0");
        assert!(Catalog::load(&catalog.to_string()).is_err());
        Ok(())
    }

    #[test]
    fn emits_shop_metadata_and_filters_dlc2_shops_by_version(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (bytes, catalog) = sample();
        let mut data: Value = serde_json::from_str(&catalog)?;
        data["shops"] = json!([
            {
                "source_id": "shop:legacy",
                "shop_key": 43,
                "group": 0,
                "category": "common",
                "item_type": "note",
                "price": 1,
                "limit_candidate": 4,
                "expansion": "base",
                "min_version": "2.0.2.0"
            },
            {
                "source_id": "shop:26154:8",
                "shop_key": 26154,
                "group": 1,
                "category": "ninja",
                "item_type": "note",
                "price": 3,
                "limit_candidate": 1,
                "era": "江户",
                "region": "本乡汤岛",
                "unpurchasable_bug": true,
                "expansion": "base",
                "min_version": "2.0.2.0"
            },
            {
                "source_id": "shop:61233:8",
                "shop_key": 61233,
                "group": 2,
                "category": "common",
                "item_type": "note",
                "price": 3,
                "limit_candidate": 1,
                "era": "岛原 (DLC2)",
                "region": "岛原城下",
                "expansion": "dlc2",
                "min_version": "3.0.1.0"
            }
        ]);
        let raw = data.to_string();

        let pc202 = read_skills(
            &bytes,
            Catalog::load(&raw)?,
            CatalogVersion::from_revision(0x0202_0000),
        )?;
        let shops_202 = pc202["shops"].as_array().ok_or("missing shops array")?;
        assert_eq!(shops_202.len(), 2);
        assert_eq!(shops_202[0]["shop_key"], 43);
        assert!(shops_202[0]["era"].is_null());
        assert!(shops_202[0]["region"].is_null());
        assert_eq!(shops_202[0]["unpurchasable_bug"], false);
        assert_eq!(shops_202[1]["shop_key"], 26154);
        assert_eq!(shops_202[1]["era"], "江户");
        assert_eq!(shops_202[1]["region"], "本乡汤岛");
        assert_eq!(shops_202[1]["unpurchasable_bug"], true);

        for revision in [PC30001_REVISION, PC30101_REVISION] {
            let report = read_skills(
                &bytes,
                Catalog::load(&raw)?,
                CatalogVersion::from_revision(revision),
            )?;
            let shops = report["shops"].as_array().ok_or("missing shops array")?;
            assert_eq!(shops.len(), 3);
            assert_eq!(shops[2]["shop_key"], 61233);
            assert_eq!(shops[2]["era"], "岛原 (DLC2)");
            assert_eq!(shops[2]["region"], "岛原城下");
            assert_eq!(shops[2]["unpurchasable_bug"], false);
        }
        Ok(())
    }

    #[test]
    fn rejects_truncated_and_duplicate_progress_blocks() -> Result<(), Box<dyn std::error::Error>> {
        let (mut bytes, catalog) = sample();
        assert!(read_skills(
            &bytes[..bytes.len() - 1],
            Catalog::load(&catalog)?,
            Some(CatalogVersion::Pc301)
        )
        .is_err());
        tlv(&mut bytes, CAPACITY, &[0; 76]);
        assert!(read_skills(
            &bytes,
            Catalog::load(&catalog)?,
            Some(CatalogVersion::Pc301)
        )
        .is_err());
        Ok(())
    }
}
