//! PC 2.02 and 3.00.02 title definition join and absolute counter edits.
//! Counter kinds 0 and 2 run the game's normal title evaluation.

use crate::inventory::InventoryMemory;
use crate::prestige::{bytes, ptr, word, Map};
use crate::RuntimeError;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const MANAGER: u64 = 0x45B9E30;
const RECORD: u64 = 0x4751878;
#[cfg(any(windows, test))]
const INDEX: u64 = 0x45C8488;
#[cfg(any(windows, test))]
pub(crate) const ACK: u64 = 0x304;
#[cfg(windows)]
pub(crate) const PICKUP_QUEUE: u64 = 0x4759950;

fn invalid(detail: impl Into<String>) -> RuntimeError {
    RuntimeError::NativeDispatch {
        detail: detail.into(),
    }
}

fn catalog() -> &'static Value {
    static CATALOG: OnceLock<Value> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("title_progress_catalog.json")).unwrap_or_default()
    })
}

fn catalog_30002() -> &'static Value {
    static V3: OnceLock<Value> = OnceLock::new();
    V3.get_or_init(|| {
        // The first 421 titles and first 23 ranks match the legacy catalog.
        // The full joined rows are checked against the live tables before use.
        let Ok(mut result) =
            serde_json::from_str::<Value>(include_str!("title_progress_30002.json"))
        else {
            return Value::Null;
        };
        for key in ["titles", "ranks"] {
            let (Some(previous), Some(added)) = (catalog()[key].as_array(), result[key].as_array())
            else {
                return Value::Null;
            };
            result[key] = Value::Array(previous.iter().chain(added).cloned().collect());
        }
        result
    })
}

pub(crate) fn verify(m: &dyn InventoryMemory) -> Result<(), RuntimeError> {
    verify_profile(m, catalog())
}

fn verify_profile(m: &dyn InventoryMemory, profile: &Value) -> Result<(), RuntimeError> {
    let sites = profile["sites"]
        .as_object()
        .ok_or_else(|| invalid("Title signature catalog is missing"))?;
    for (rva, expected) in sites {
        let rva =
            u64::from_str_radix(rva, 16).map_err(|_| invalid("Invalid title signature RVA"))?;
        let length = expected[0]
            .as_u64()
            .ok_or_else(|| invalid("Invalid title signature length"))?
            as usize;
        let digest = format!(
            "{:x}",
            Sha256::digest(bytes(m, m.module_base() + rva, length)?)
        );
        if expected[1] != digest {
            return Err(invalid(format!(
                "Title runtime signature changed at {rva:#x}"
            )));
        }
    }
    Ok(())
}

fn at_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn table(
    m: &dyn InventoryMemory,
    manager: u64,
    offset: u64,
    count: usize,
    stride: usize,
    hash: &Value,
) -> Result<Vec<u8>, RuntimeError> {
    let store = ptr(m, ptr(m, manager + offset)?)?;
    if word(m, store + 4)? != count as u32 {
        return Err(invalid("Title parameter table size changed"));
    }
    let rows = bytes(m, store + 8, count * stride)?;
    if hash != &json!(format!("{:x}", Sha256::digest(&rows))) {
        return Err(invalid("Title parameter table contents changed"));
    }
    Ok(rows)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub id: u32,
    pub category: u32,
    pub kind: u8,
    pub key: u32,
    pub count: u64,
    pub threshold: u32,
    pub fame: u32,
    pub acquired: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub pid: u32,
    pub birth: u64,
    pub owner: u64,
    pub record: u64,
    body: u64,
    pc3: bool,
    pub rows: Vec<Title>,
}

impl Snapshot {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-title-progress/v1:{self:?}"))
        )
    }

    pub fn get(&self, id: u32) -> Result<&Title, RuntimeError> {
        self.rows
            .iter()
            .find(|row| row.id == id)
            .ok_or_else(|| invalid("Unknown title"))
    }

    pub fn prepare(&self, id: u32, target: u32) -> Result<&Title, RuntimeError> {
        let row = self.get(id)?;
        if row.kind == 1 || target > row.threshold || u64::from(target) == row.count {
            return Err(invalid(
                "Title progress has no supported change in that range",
            ));
        }
        Ok(row)
    }

    pub fn json(&self) -> Value {
        self.render(if self.pc3 { catalog_30002() } else { catalog() })
    }

    fn render(&self, catalog: &Value) -> Value {
        let definitions = catalog["titles"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        json!({"title_progress": {
            "snapshot_id": self.id(), "process_id": self.pid, "process_birth": self.birth.to_string(),
            "ranks": catalog["ranks"],
            "titles": self.rows.iter().zip(definitions).map(|(row, definition)| json!({
                "id": row.id, "category_id": row.category, "name": definition["name"],
                "condition": definition["description"], "group": format!("{}:{}", row.kind,row.key),
                "count": row.count.to_string(), "threshold": row.threshold, "fame": row.fame,
                "editable": row.kind != 1, "acquired": row.acquired,
            })).collect::<Vec<_>>(),
        }})
    }
}

pub(crate) fn once(m: &dyn InventoryMemory) -> Result<Snapshot, RuntimeError> {
    read_rows(m, false)
}

pub fn snapshot_30002(m: &dyn InventoryMemory) -> Result<Snapshot, RuntimeError> {
    verify_profile(m, catalog_30002())?;
    let first = read_rows(m, true)?;
    if first != read_rows(m, true)? || first.birth != m.recheck_creation_filetime()? {
        return Err(invalid("Title progress changed during inspection"));
    }
    Ok(first)
}

fn read_rows(m: &dyn InventoryMemory, pc3: bool) -> Result<Snapshot, RuntimeError> {
    let module = m.module_base();
    let process = m.process();
    let owner = if pc3 {
        crate::character::locate_player_30002(m)?
    } else {
        crate::character::locate_player(m)?
    };
    if ptr(
        m,
        ptr(
            m,
            module
                + if pc3 {
                    crate::pc30001::V30002_PLAYER + 0x10
                } else {
                    crate::prestige::POINTER_RVA
                },
        )?,
    )? != owner
    {
        return Err(invalid("Title ownership differs from the loaded character"));
    }
    let record = ptr(
        m,
        module
            + if pc3 {
                crate::pc30001::V30002_PLAYER + 0x28
            } else {
                RECORD
            },
    )?;
    let body = ptr(m, record)?;
    let manager = ptr(m, module + if pc3 { 0x48EC640 } else { MANAGER })?;
    if pc3 && (manager != module + 0x4F12150 || ptr(m, module + 0x48FAF88)? != module + 0x4F1C5E0) {
        return Err(invalid("Unexpected title parameter or evaluation owner"));
    }
    let profile = if pc3 { catalog_30002() } else { catalog() };
    if pc3 {
        table(m, manager, 0x7E8, 26, 28, &profile["rank_table_sha256"])?;
    }
    let definitions = profile["titles"]
        .as_array()
        .ok_or_else(|| invalid("Title names are missing"))?;
    let title_rows = table(
        m,
        manager,
        0x7F8,
        definitions.len(),
        0x58,
        &profile["title_table_sha256"],
    )?;
    let parameters = table(
        m,
        manager,
        0x9D0,
        if pc3 { 196 } else { 171 },
        0x14,
        &profile["condition_table_sha256"],
    )?;
    let counts = bytes(m, body + 0x10, 0x384 * 8)?;
    let flags = bytes(m, body + 0x1C30, 0x200)?;
    let pages = crate::prestige::MapPages::new(m);
    let m: &dyn InventoryMemory = &pages;
    let defeats = Map::read(m, body + 0x1E30, 16384)?;
    let claimed = Map::read(
        m,
        owner + if pc3 { 0x5E90 } else { 0x5E28 },
        definitions.len() as u64,
    )?;
    let mut rows = Vec::with_capacity(definitions.len());
    for (definition, raw) in definitions
        .iter()
        .zip(title_rows.as_chunks::<0x58>().0.iter())
    {
        let index = definition["parameter_index"]
            .as_u64()
            .ok_or_else(|| invalid("Title condition index is missing"))?
            as usize;
        let parameter = parameters
            .get(index * 0x14..index * 0x14 + 0x14)
            .ok_or_else(|| invalid("Title condition index is invalid"))?;
        if at_u32(raw, 0x18) != at_u32(parameter, 4) || definition["id"] != at_u32(raw, 8) {
            return Err(invalid("Title definition join changed"));
        }
        let kind = parameter[0x10];
        let id = at_u32(raw, 8);
        let category = at_u32(raw, 0x0C);
        let threshold = if kind == 1 { 1 } else { at_u32(raw, 0x1C) };
        let (key, count) = match kind {
            0 => {
                let key = u32::from(u16::from_le_bytes([parameter[8], parameter[9]]));
                let offset = key as usize * 8;
                let value = counts
                    .get(offset..offset + 8)
                    .ok_or_else(|| invalid("Invalid play record index"))?;
                (
                    key,
                    u64::from_le_bytes(value.try_into().map_err(|_| invalid("Short play record"))?),
                )
            }
            1 => {
                let key = u32::from(u16::from_le_bytes([parameter[0xC], parameter[0xD]]));
                (
                    key,
                    u64::from(flags.get(key as usize).is_some_and(|flag| *flag != 0)),
                )
            }
            2 => {
                let key = at_u32(raw, 0x20);
                if key == 0 {
                    return Err(invalid("Invalid enemy record index"));
                }
                let count = defeats
                    .find(m, &key.to_le_bytes())?
                    .map(|node| word(m, node + 0x18))
                    .transpose()?
                    .unwrap_or(0);
                (key, u64::from(count.min(999_999_999)))
            }
            _ => return Err(invalid("Unsupported title condition")),
        };
        let fame = at_u32(raw, 0x40);
        if definition["category_id"] != category
            || definition["kind"] != kind
            || definition["key"] != key
            || definition["threshold"] != threshold
            || definition["fame"] != fame
        {
            return Err(invalid(
                "Title condition metadata differs from the game tables",
            ));
        }
        let acquired = claimed
            .find(m, &id.to_le_bytes())?
            .map(|node| bytes(m, node + 0x14, 1))
            .transpose()?
            .is_some_and(|flag| flag == [1]);
        rows.push(Title {
            id,
            category,
            kind,
            key,
            count,
            threshold,
            fame,
            acquired,
        });
    }
    Ok(Snapshot {
        pid: process.pid,
        birth: process.creation_filetime,
        owner,
        record,
        body,
        pc3,
        rows,
    })
}

pub fn snapshot(m: &dyn InventoryMemory) -> Result<Snapshot, RuntimeError> {
    verify(m)?;
    let first = once(m)?;
    if first != once(m)? || first.birth != m.recheck_creation_filetime()? {
        return Err(invalid("Title progress changed during inspection"));
    }
    Ok(first)
}

#[cfg(any(windows, test))]
pub(crate) fn action(
    base: u64,
    scratch: u64,
    record: u64,
    title: &Title,
    target: u32,
    pc3: bool,
) -> Vec<u8> {
    let mut code = Vec::new();
    let mut refused = Vec::new();
    fn immediate(code: &mut Vec<u8>, op: &[u8], value: u64) {
        code.extend_from_slice(op);
        code.extend_from_slice(&value.to_le_bytes());
    }
    fn send(code: &mut Vec<u8>, base: u64, rva: u64, receiver: Option<u64>, key: Option<u32>) {
        if let Some(receiver) = receiver {
            immediate(code, &[0x48, 0xB9], receiver);
        }
        if let Some(key) = key {
            code.push(0xBA);
            code.extend_from_slice(&key.to_le_bytes());
        }
        immediate(code, &[0x48, 0xB8], base + rva);
        code.extend_from_slice(&[0xFF, 0xD0]);
    }
    let mut branch = |code: &mut Vec<u8>, condition| {
        code.extend_from_slice(&[0x0F, condition]);
        refused.push(code.len());
        code.extend_from_slice(&[0; 4]);
    };
    if title.kind == 0 {
        immediate(&mut code, &[0x49, 0xB8], u64::from(target));
        send(
            &mut code,
            base,
            if pc3 { 0x5810E8 } else { 0x605034 },
            Some(record),
            Some(title.key),
        );
    } else {
        send(
            &mut code,
            base,
            if pc3 { 0x581910 } else { 0x604F80 },
            Some(record),
            None,
        );
        code.extend_from_slice(&[0x84, 0xC0]);
        branch(&mut code, 0x84);
        send(
            &mut code,
            base,
            if pc3 { 0x5821BC } else { 0x622FF0 },
            Some(record),
            Some(title.key),
        );
        code.extend_from_slice(&[0x48, 0x85, 0xC0]);
        branch(&mut code, 0x84);
        code.extend_from_slice(&[0x81, 0x78, 0xF8]);
        code.extend_from_slice(&title.key.to_le_bytes());
        branch(&mut code, 0x85);
        code.extend_from_slice(&[0x81, 0x38]);
        code.extend_from_slice(&(title.count as u32).to_le_bytes());
        branch(&mut code, 0x85);
        code.extend_from_slice(&[0xC7, 0]);
        code.extend_from_slice(&target.to_le_bytes());
        immediate(
            &mut code,
            &[0x48, 0xB8],
            base + if pc3 { 0x48FAF88 } else { INDEX },
        );
        code.extend_from_slice(&[0x48, 0x8B, 0x08]);
        send(
            &mut code,
            base,
            if pc3 { 0xA7F834 } else { 0x622DAC },
            None,
            Some(title.key),
        );
    }
    immediate(&mut code, &[0x48, 0xB8], scratch + ACK);
    code.extend_from_slice(&[0xC7, 0, 1, 0, 0, 0]);
    for offset in refused {
        let distance = (code.len() - offset - 4) as i32;
        code[offset..offset + 4].copy_from_slice(&distance.to_le_bytes());
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Snapshot {
        Snapshot {
            pid: 42,
            birth: 77,
            owner: 0x10000,
            record: 0x20000,
            body: 0x30000,
            pc3: false,
            rows: vec![
                Title {
                    id: 30556,
                    category: 50152,
                    kind: 0,
                    key: 207,
                    count: 49500,
                    threshold: 50000,
                    fame: 22,
                    acquired: false,
                },
                Title {
                    id: 2829,
                    category: 29207,
                    kind: 2,
                    key: 6953,
                    count: 37,
                    threshold: 50,
                    fame: 17,
                    acquired: false,
                },
                Title {
                    id: 123,
                    category: 1486,
                    kind: 1,
                    key: 100,
                    count: 0,
                    threshold: 1,
                    fame: 20,
                    acquired: false,
                },
            ],
        }
    }

    #[test]
    fn pc30002_catalog_and_dispatch_are_version_specific() {
        let profile = catalog_30002();
        let rows = profile["titles"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        assert_eq!(rows.len(), 477);
        for row in rows {
            for key in ["name", "description"] {
                assert!(row[key]
                    .as_str()
                    .is_some_and(|text| text.chars().any(|c| ('一'..='鿿').contains(&c))));
            }
        }
        assert_eq!(rows[424]["name"], "见过战界的忍者");
        assert_eq!(
            rows[424]["description"],
            "使用忍者风格，打倒了一定数量以上的修罗战场敌人。"
        );
        assert_eq!(rows.iter().filter(|r| r["kind"] == 1).count(), 30);
        assert_eq!(profile["ranks"][25]["fame"], 1250);
        let s = fixture();
        for (row, expected) in [(0, 0x5810E8u64), (1, 0xA7F834)] {
            let code = action(0, 0x1000, s.record, &s.rows[row], 1, true);
            assert!(code.windows(8).any(|w| w == expected.to_le_bytes()));
            assert!(profile["sites"][format!("{expected:x}")].is_array());
        }
    }

    #[test]
    fn limits_are_per_title_and_event_conditions_are_read_only() {
        let snapshot = fixture();
        assert!(snapshot.prepare(30556, 50000).is_ok());
        assert!(snapshot.prepare(2829, 0).is_ok());
        assert!(snapshot.prepare(2829, 51).is_err());
        assert!(snapshot.prepare(2829, 37).is_err());
        assert!(snapshot.prepare(123, 1).is_err());
        assert!(snapshot.prepare(0, 1).is_err());
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn counters_use_the_correct_native_entry_points_inside_the_trampoline() {
        let snapshot = fixture();
        let base = 0x140000000;
        let scratch = 0x160000000;
        let ordinary = snapshot.prepare(30556, 50000).expect("editable count");
        let indexed = snapshot.prepare(2829, 50).expect("editable enemy count");
        let ordinary = action(base, scratch, snapshot.record, ordinary, 50000, false);
        let indexed = action(base, scratch, snapshot.record, indexed, 50, false);
        let has = |code: &[u8], rva: u64| {
            code.windows(8)
                .any(|window| window == (base + rva).to_le_bytes())
        };
        assert!(has(&ordinary, 0x605034));
        assert!(!has(&ordinary, 0x622DAC));
        assert!(has(&indexed, 0x622FF0));
        assert!(has(&indexed, 0x622DAC));
        assert!(!has(&indexed, 0x605034));
        let original = [0x40, 0x53, 0x57, 0x48, 0x83, 0xEC, 0x38];
        let shim = crate::mutation::native_abi::build_dispatch_code_with_prefix(
            scratch,
            base + 0x12E9E57,
            &original,
            None,
            0,
            None,
            None,
            false,
            &indexed,
            None,
        )
        .expect("bounded title trampoline");
        assert!(shim.starts_with(&[0x9C, 0x50, 0x51, 0x52]));
        assert!(shim.windows(indexed.len()).any(|window| window == indexed));
        assert!(shim
            .windows(original.len())
            .any(|window| window == original));
    }
}
