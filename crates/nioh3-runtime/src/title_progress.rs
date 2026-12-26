//! PC 3.0.2.0 and PC 3.1.1.0 title inspection. The legacy viewer never grants write authority.
mod absent;
mod eligibility;
use absent::DefeatTable;
pub use absent::InsertionObservation;
mod policy;
mod projection;
mod sites;
use crate::character::locate_roots;
use crate::inventory::InventoryMemory;
use crate::pc30001;
use crate::player_build::PlayerBuild;
use crate::player_resources::ResourceWriteView;
use crate::RuntimeError;
pub use policy::{
    inspect, inspect_for_build, observe_insertion_for_build, valid_plan, valid_plan_for_build,
    Review, ReviewError, Selection, WriterCapability,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub const TITLE_COUNT: usize = 477;
pub const RANK_COUNT: usize = 26;
pub const CONDITION_COUNT: usize = 196;
pub const ORDINARY_CELL_COUNT: usize = 0x384;
pub const EVENT_FLAG_COUNT: usize = 0x200;
pub const DEFEAT_MAP_MAX: u64 = 16_384;
pub const CLAIM_MAP_MAX: u64 = TITLE_COUNT as u64;
pub const EXPECTED_SITE_COUNT: usize = 13;

pub const MANAGER_PTR_RVA: u64 = 0x48EC640;
pub const EXPECTED_MANAGER_RVA: u64 = 0x4F12150;
pub const EVAL_OWNER_PTR_RVA: u64 = 0x48FAF88;
pub const EXPECTED_EVAL_OWNER_RVA: u64 = 0x4F1C5E0;

pub const V30101_MANAGER_PTR_RVA: u64 = 0x48F1630;
pub const V30101_EXPECTED_MANAGER_RVA: u64 = 0x4F17160;
pub const V30101_EVAL_OWNER_PTR_RVA: u64 = 0x48FFFA8;
pub const V30101_EXPECTED_EVAL_OWNER_RVA: u64 = 0x4F21610;

pub const RANK_TABLE_OFFSET: u64 = 0x7E8;
pub const TITLE_TABLE_OFFSET: u64 = 0x7F8;
pub const CONDITION_TABLE_OFFSET: u64 = 0x9D0;

pub const ORDINARY_BASE_OFFSET: u64 = 0x10;
pub const EVENT_BASE_OFFSET: u64 = 0x1C30;
pub const DEFEAT_MAP_OFFSET: u64 = 0x1E30;
pub const CLAIM_MAP_OFFSET: u64 = 0x5E90;
pub const V30101_CLAIM_MAP_OFFSET: u64 = 0x5E98;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TitleBuildLayout {
    pub manager_ptr_rva: u64,
    pub expected_manager_rva: u64,
    pub eval_owner_ptr_rva: u64,
    pub expected_eval_owner_rva: u64,
    pub claim_map_offset: u64,
    pub player_rva: u64,
    pub playthrough_selector_rva: u64,
    pub scene_ptr_rva: u64,
    pub mode_ptr_rva: u64,
    pub special_ptr_rva: u64,
    pub entitlement_rva: u64,
}

pub(crate) fn build_layout(build: PlayerBuild) -> Result<TitleBuildLayout, RuntimeError> {
    match build {
        PlayerBuild::Pc30002 => Ok(TitleBuildLayout {
            manager_ptr_rva: MANAGER_PTR_RVA,
            expected_manager_rva: EXPECTED_MANAGER_RVA,
            eval_owner_ptr_rva: EVAL_OWNER_PTR_RVA,
            expected_eval_owner_rva: EXPECTED_EVAL_OWNER_RVA,
            claim_map_offset: CLAIM_MAP_OFFSET,
            player_rva: pc30001::V30002_PLAYER,
            playthrough_selector_rva: 0x4EB4D40,
            scene_ptr_rva: 0x4EB5100,
            mode_ptr_rva: 0x4EBD120,
            special_ptr_rva: 0x4EBD948,
            entitlement_rva: 0x4EBD970,
        }),
        PlayerBuild::Pc30101 => Ok(TitleBuildLayout {
            manager_ptr_rva: V30101_MANAGER_PTR_RVA,
            expected_manager_rva: V30101_EXPECTED_MANAGER_RVA,
            eval_owner_ptr_rva: V30101_EVAL_OWNER_PTR_RVA,
            expected_eval_owner_rva: V30101_EXPECTED_EVAL_OWNER_RVA,
            claim_map_offset: V30101_CLAIM_MAP_OFFSET,
            player_rva: pc30001::V30101_PLAYER,
            playthrough_selector_rva: 0x4EB9D50,
            scene_ptr_rva: 0x4EBA110,
            mode_ptr_rva: 0x4EC2130,
            special_ptr_rva: 0x4EC2958,
            entitlement_rva: 0x4EC2980,
        }),
        PlayerBuild::Pc202 => Err(invalid(
            "Title progress requires verified PC 3.0.2.0 or 3.1.1.0",
        )),
    }
}

pub const CATEGORIES: [u32; 9] = [50152, 19338, 41583, 29207, 60307, 1486, 18917, 50326, 41813];

const MAX_MAP_BUCKETS: u64 = 65_536;
const PAGE_SIZE: u64 = 0x1000;
const PAGE_SHIFT: u32 = 12;

fn invalid(detail: impl Into<String>) -> RuntimeError {
    RuntimeError::NativeDispatch {
        detail: detail.into(),
    }
}

fn checked_add(base: u64, offset: u64, context: &str) -> Result<u64, RuntimeError> {
    base.checked_add(offset)
        .ok_or_else(|| invalid(format!("title progress address overflow at {context}")))
}

pub(crate) fn canonical_count(value: &Value) -> Option<u64> {
    let digits = value.as_str()?;
    if digits.is_empty()
        || digits.len() > 20
        || (digits.starts_with('0') && digits != "0")
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

fn checked_pointer(p: u64) -> Result<u64, RuntimeError> {
    if !(0x10000..=0x7fff_ffff_fff8).contains(&p) || !p.is_multiple_of(8) {
        return Err(invalid("title progress invalid pointer"));
    }
    Ok(p)
}

fn read_bytes(m: &dyn InventoryMemory, at: u64, len: usize) -> Result<Vec<u8>, RuntimeError> {
    if len == 0 {
        return Ok(Vec::new());
    }
    if at < 0x10000 || checked_add(at, len as u64, "read range")? > 0x8000_0000_0000 {
        return Err(invalid("Noncanonical title read"));
    }
    let out = m.read(at, len)?;
    if out.len() != len {
        return Err(invalid("title progress short read"));
    }
    Ok(out)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, RuntimeError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| invalid("title progress short u16"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, RuntimeError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| invalid("title progress short u32"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, RuntimeError> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or_else(|| invalid("title progress short u64"))?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_word(m: &dyn InventoryMemory, at: u64) -> Result<u32, RuntimeError> {
    read_u32(&read_bytes(m, at, 4)?, 0)
}

fn read_qword(m: &dyn InventoryMemory, at: u64) -> Result<u64, RuntimeError> {
    read_u64(&read_bytes(m, at, 8)?, 0)
}

fn read_ptr(m: &dyn InventoryMemory, at: u64) -> Result<u64, RuntimeError> {
    checked_pointer(read_qword(m, at)?)
}

/// Per-pass page cache. Never shared across two snapshot reads.
struct ReadPageCache<'a> {
    inner: &'a dyn InventoryMemory,
    pages: std::cell::RefCell<BTreeMap<u64, Vec<u8>>>,
}

impl<'a> ReadPageCache<'a> {
    fn new(inner: &'a dyn InventoryMemory) -> Self {
        Self {
            inner,
            pages: std::cell::RefCell::new(BTreeMap::new()),
        }
    }
}

impl InventoryMemory for ReadPageCache<'_> {
    fn module_base(&self) -> u64 {
        self.inner.module_base()
    }
    fn process(&self) -> crate::inventory::InventoryProcess {
        self.inner.process()
    }
    fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
        self.inner.recheck_creation_filetime()
    }
    fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
        if size == 0 {
            return Ok(Vec::new());
        }
        let end = address
            .checked_add(size as u64)
            .ok_or_else(|| invalid("title progress cached read overflow"))?;
        if size > PAGE_SIZE as usize {
            return self.inner.read(address, size);
        }
        let mut out = Vec::with_capacity(size);
        let mut cursor = address;
        while cursor < end {
            let page_base = (cursor >> PAGE_SHIFT) << PAGE_SHIFT;
            let page_off = (cursor - page_base) as usize;
            let take = ((PAGE_SIZE - (cursor - page_base)) as usize).min((end - cursor) as usize);
            let mut cache = self.pages.borrow_mut();
            let page = match cache.get(&page_base) {
                Some(existing) => existing,
                None => {
                    let fetched = match self.inner.read(page_base, PAGE_SIZE as usize) {
                        Ok(data) if data.len() == PAGE_SIZE as usize => data,
                        // Exact uncached fallback for partial or boundary pages.
                        _ => {
                            drop(cache);
                            return self.inner.read(address, size);
                        }
                    };
                    cache.entry(page_base).or_insert(fetched)
                }
            };
            out.extend_from_slice(&page[page_off..page_off + take]);
            cursor += take as u64;
        }
        Ok(out)
    }
}

/// Typed comparisons captured from one verified read. Keep parent pointers
/// before their dependants so a changed root short-circuits the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    Byte(u64, u8),
    Word(u64, u16),
    Dword(u64, u32),
    Qword(u64, u64),
}

fn guard_digest(checks: &[Guard]) -> String {
    let mut hash = Sha256::new();
    for &check in checks {
        let (addr, width, value) = match check {
            Guard::Byte(at, v) => (at, 1, u64::from(v)),
            Guard::Word(at, v) => (at, 2, u64::from(v)),
            Guard::Dword(at, v) => (at, 4, u64::from(v)),
            Guard::Qword(at, v) => (at, 8, v),
        };
        hash.update(addr.to_le_bytes());
        hash.update([width]);
        hash.update(value.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DefeatWitness {
    Existing {
        key: u32,
        bucket: u64,
        node: u64,
        checks: Vec<Guard>,
    },
    Absent {
        observation: InsertionObservation,
        sentinel: u64,
        checks: Vec<Guard>,
    },
}

impl DefeatWitness {
    pub(crate) fn checks(&self) -> &[Guard] {
        match self {
            Self::Existing { checks, .. } | Self::Absent { checks, .. } => checks,
        }
    }

    fn binding(&self) -> Value {
        match self {
            Self::Existing {
                key,
                bucket,
                node,
                checks,
            } => json!([key, bucket, node, guard_digest(checks)]),
            Self::Absent {
                observation,
                checks,
                ..
            } => json!(["absent_defeat", observation.json(), guard_digest(checks)]),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClaimWitness {
    pub insertions: Vec<u32>,
    pub checks: Vec<Guard>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorldWitness {
    pub binding: String,
    pub checks: Vec<Guard>,
}

// Bound both the review and the native comparison sequence. An excessively
// long lookup is ineligible for editing, even if passive inspection succeeds.
pub(crate) const MAX_DISPATCH_GUARDS: usize = 8192;
const MAX_BUCKET_PATH: usize = 64;
const MAP_HEADER_GUARDS: usize = 4;

fn map_bucket(key: u32, mask: u64) -> u64 {
    key.to_le_bytes()
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
        & mask
}

// Path depth counts the hit, starting at one for the bucket tail. Keep this
// pass-local index out of Snapshot and its stable public digest.
#[derive(Clone, Copy)]
struct IndexedNode {
    address: u64,
    depth: usize,
}

impl IndexedNode {
    fn lookup_cost(self) -> Option<usize> {
        // Both endpoints, one key per visited node and all intervening links.
        (1..=MAX_BUCKET_PATH)
            .contains(&self.depth)
            .then_some(2 * self.depth + 1)
    }

    fn check_defeat(self, m: &dyn ResourceWriteView) -> Result<(), RuntimeError> {
        m.check_private_data(checked_add(self.address, 0x18, "defeat count")?, 4)
    }

    fn check_claim_flag(self, m: &dyn ResourceWriteView) -> Result<(), RuntimeError> {
        m.check_private_data(checked_add(self.address, 0x14, "claim acquired flag")?, 1)
    }
}

struct TitleIndexes {
    defeats: BTreeMap<u32, IndexedNode>,
    claims: BTreeMap<u32, IndexedNode>,
    claim_map: TitleMap,
    claim_at: u64,
}

impl TitleIndexes {
    // Use the same private, committed read/write data-page check as player
    // resources. Rehash can relink every node and reuse reserved vector space.
    // This proof is only required for plans that insert at least one claim.
    fn check_insertion(
        &self,
        m: &dyn ResourceWriteView,
        cached: &dyn InventoryMemory,
    ) -> Result<(), RuntimeError> {
        let map = &self.claim_map;
        // Use the exact vector extent included in the cached insertion guards.
        let storage = read_ptr(cached, self.claim_at + 0x28)?;
        if storage < map.buckets + (map.mask + 1) * 16
            || storage > map.buckets + MAX_MAP_BUCKETS * 16
        {
            return Err(invalid("Invalid writable claim vector extent"));
        }
        m.check_private_data(self.claim_at, 64)?;
        m.check_private_data(map.buckets, (storage - map.buckets) as usize)?;
        m.check_private_data(map.sentinel, 24)?;
        for node in self.claims.values() {
            m.check_private_data(node.address, 24)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum NodeLayout {
    Claim,
    Defeat,
}

impl NodeLayout {
    fn size(self) -> u64 {
        match self {
            Self::Claim => 24,
            Self::Defeat => 48,
        }
    }
}

/// Strict hash-map reader scoped to title progress tables.
/// Never shares or weakens `prestige::Map`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TitleMap {
    sentinel: u64,
    buckets: u64,
    count: u64,
    mask: u64,
}

impl TitleMap {
    fn read(m: &dyn InventoryMemory, address: u64, max_entries: u64) -> Result<Self, RuntimeError> {
        let sentinel = read_ptr(m, checked_add(address, 0x08, "map sentinel")?)?;
        let count = read_qword(m, checked_add(address, 0x10, "map count")?)?;
        let buckets = read_ptr(m, checked_add(address, 0x18, "map buckets")?)?;
        let mask = read_qword(m, checked_add(address, 0x30, "map mask")?)?;
        let bucket_count = mask
            .checked_add(1)
            .ok_or_else(|| invalid("title progress map mask overflow"))?;
        if count > max_entries || bucket_count > MAX_MAP_BUCKETS || !bucket_count.is_power_of_two()
        {
            return Err(invalid("title progress map exceeds bounds"));
        }
        Ok(Self {
            sentinel,
            buckets,
            count,
            mask,
        })
    }

    fn index(&self, m: &dyn InventoryMemory) -> Result<BTreeMap<u32, u64>, RuntimeError> {
        self.index_with(m, |node| node.address)
    }

    fn index_with<T>(
        &self,
        m: &dyn InventoryMemory,
        entry: impl Fn(IndexedNode) -> T,
    ) -> Result<BTreeMap<u32, T>, RuntimeError> {
        let mut seen = BTreeSet::new();
        let mut index = BTreeMap::new();
        for i in 0..=self.mask {
            let offset = i
                .checked_mul(16)
                .ok_or_else(|| invalid("map bucket overflow"))?;
            let bucket = checked_add(self.buckets, offset, "map bucket")?;
            let first = read_ptr(m, bucket)?;
            let mut node = read_ptr(m, checked_add(bucket, 8, "map bucket tail")?)?;
            if first == self.sentinel || node == self.sentinel {
                if first != node {
                    return Err(invalid("title progress inconsistent empty bucket"));
                }
                continue;
            }
            let mut depth = 0;
            loop {
                if seen.len() as u64 >= self.count || node == self.sentinel || !seen.insert(node) {
                    return Err(invalid("title progress invalid bucket chain"));
                }
                let key = read_word(m, checked_add(node, 0x10, "node key")?)?;
                depth += 1;
                let value = entry(IndexedNode {
                    address: node,
                    depth,
                });
                if map_bucket(key, self.mask) != i || index.insert(key, value).is_some() {
                    return Err(invalid("title progress misplaced or duplicate map key"));
                }
                if node == first {
                    break;
                }
                node = read_ptr(m, checked_add(node, 8, "node next")?)?;
            }
        }
        if seen.len() as u64 != self.count {
            return Err(invalid("title progress unreachable map nodes"));
        }
        Ok(index)
    }

    fn header(&self, at: u64) -> Vec<Guard> {
        let header: [Guard; MAP_HEADER_GUARDS] = [
            Guard::Qword(at + 8, self.sentinel),
            Guard::Qword(at + 0x10, self.count),
            Guard::Qword(at + 0x18, self.buckets),
            Guard::Qword(at + 0x30, self.mask),
        ];
        header.into()
    }

    // Replay the native search from the bucket tail, including the first-node
    // stop and each intervening key. Reading a detached payload is not proof.
    fn lookup_path(
        &self,
        m: &dyn InventoryMemory,
        key: u32,
        expected: u64,
        checks: &mut Vec<Guard>,
    ) -> Result<(), RuntimeError> {
        let index = map_bucket(key, self.mask);
        let bucket = self.buckets + index * 16;
        let first = read_ptr(m, bucket)?;
        let mut node = read_ptr(m, bucket + 8)?;
        checks.extend([Guard::Qword(bucket, first), Guard::Qword(bucket + 8, node)]);
        let mut seen = BTreeSet::new();
        while node != self.sentinel
            && first != self.sentinel
            && seen.len() < MAX_BUCKET_PATH
            && (seen.len() as u64) < self.count
            && seen.insert(node)
        {
            let actual = read_word(m, node + 16)?;
            checks.push(Guard::Dword(node + 16, actual));
            if map_bucket(actual, self.mask) != index {
                break;
            }
            if actual == key && node == expected {
                return Ok(());
            }
            if node == first || actual == key {
                break;
            }
            let previous = read_ptr(m, node + 8)?;
            checks.push(Guard::Qword(node + 8, previous));
            node = previous;
        }
        Err(invalid("Unverified title bucket membership"))
    }

    fn defeat_witness(
        &self,
        m: &dyn InventoryMemory,
        at: u64,
        key: u32,
    ) -> Result<DefeatWitness, RuntimeError> {
        let node = *self
            .index(m)?
            .get(&key)
            .ok_or_else(|| invalid("Absent defeat"))?;
        let mut checks = self.header(at);
        self.lookup_path(m, key, node, &mut checks)?;
        Ok(DefeatWitness::Existing {
            key,
            bucket: map_bucket(key, self.mask),
            node,
            checks,
        })
    }

    fn insertion_cost(&self) -> usize {
        // Four header and four vector/load guards, two sentinel links, both
        // endpoints per bucket, and the key and both links of every live node.
        Self::guard_count(self.mask + 1, self.count)
    }

    fn guard_count(buckets: u64, count: u64) -> usize {
        MAP_HEADER_GUARDS + 6 + 2 * buckets as usize + 3 * count as usize
    }

    // Inline counters need no node. A new award can allocate a 24-byte claim
    // node, rebuild the bucket vector and splice the node into the global list.
    // Validate the entire circular list, including both links of an empty head.
    fn insertion_checks(
        &self,
        m: &dyn InventoryMemory,
        at: u64,
        index: &BTreeMap<u32, u64>,
    ) -> Result<MapProof, RuntimeError> {
        if self.insertion_cost() > MAX_DISPATCH_GUARDS {
            return Err(invalid("Claim insertion exceeds dispatch budget"));
        }
        self.structural_checks(m, at, index, NodeLayout::Claim)
    }

    // Both maps use reverse bucket lookup but rehash follows the forward
    // list. Observation of a grown vector is independent of dispatch cost.
    fn structural_checks(
        &self,
        m: &dyn InventoryMemory,
        at: u64,
        index: &BTreeMap<u32, u64>,
        layout: NodeLayout,
    ) -> Result<MapProof, RuntimeError> {
        checked_pointer(at)?;
        let load_bits = read_word(m, at)?;
        let max_load = f32::from_bits(load_bits);
        let end = read_ptr(m, at + 0x20)?;
        let storage = read_ptr(m, at + 0x28)?;
        let capacity = read_qword(m, at + 0x38)?;
        if capacity != self.mask + 1
            || capacity < 8
            || end != self.buckets + capacity * 16
            || storage < end
            || storage > self.buckets + MAX_MAP_BUCKETS * 16
            || !max_load.is_normal()
            || max_load <= 0.0
            || self.count as f32 / capacity as f32 > max_load
            || index.len() as u64 != self.count
        {
            return Err(invalid("Unverified title bucket vector or load policy"));
        }
        let mut checks = self.header(at);
        checks.extend([
            Guard::Dword(at, load_bits),
            Guard::Qword(at + 0x20, end),
            Guard::Qword(at + 0x28, storage),
            Guard::Qword(at + 0x38, capacity),
        ]);
        let mut ranges = vec![
            (at, at + 64),
            (self.buckets, storage),
            (self.sentinel, self.sentinel + layout.size()),
        ];
        for &node in index.values() {
            ranges.push((checked_pointer(node)?, node + layout.size()));
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|r| r[0].1 > r[1].0)
            || ranges.iter().any(|&(_, end)| end > 0x8000_0000_0000)
        {
            return Err(invalid("Overlapping title map storage"));
        }

        let mut seen = BTreeSet::new();
        let mut bounds = BTreeMap::<u64, (u64, u64)>::new();
        let mut previous_bucket = None;
        let mut previous = self.sentinel;
        let mut node = read_ptr(m, self.sentinel)?;
        checks.push(Guard::Qword(self.sentinel, node));
        while node != self.sentinel {
            if seen.len() >= index.len() || !seen.insert(node) || read_ptr(m, node + 8)? != previous
            {
                return Err(invalid("Broken title list predecessor"));
            }
            let key = read_word(m, node + 16)?;
            if index.get(&key) != Some(&node) {
                return Err(invalid("Title list differs from buckets"));
            }
            let bucket = map_bucket(key, self.mask);
            if previous_bucket != Some(bucket) && bounds.contains_key(&bucket) {
                return Err(invalid("Split title bucket chain"));
            }
            bounds.entry(bucket).or_insert((node, node)).1 = node;
            previous_bucket = Some(bucket);
            let next = read_ptr(m, node)?;
            checks.extend([
                Guard::Qword(node + 8, previous),
                Guard::Dword(node + 16, key),
                Guard::Qword(node, next),
            ]);
            previous = node;
            node = next;
        }
        if seen.len() != index.len() || read_ptr(m, self.sentinel + 8)? != previous {
            return Err(invalid("Broken title sentinel or list length"));
        }
        checks.push(Guard::Qword(self.sentinel + 8, previous));
        for i in 0..capacity {
            let slot = self.buckets + 16 * i;
            let (first, last) = bounds
                .get(&i)
                .copied()
                .unwrap_or((self.sentinel, self.sentinel));
            if read_ptr(m, slot)? != first || read_ptr(m, slot + 8)? != last {
                return Err(invalid("Title bucket endpoints differ from list"));
            }
            checks.extend([Guard::Qword(slot, first), Guard::Qword(slot + 8, last)]);
        }
        Ok(MapProof {
            vector_end: end,
            storage_end: storage,
            ranges,
            count: self.count,
            max_load,
            checks,
        })
    }
}

struct MapProof {
    vector_end: u64,
    storage_end: u64,
    ranges: Vec<(u64, u64)>,
    count: u64,
    max_load: f32,
    checks: Vec<Guard>,
}

impl MapProof {
    fn supports(&self, additional: usize) -> bool {
        // Native rehash may grow a full map. Require enough room for the
        // entire projection under the verified, bounded power-of-two policy.
        let total = self.count + additional as u64;
        total <= CLAIM_MAP_MAX && (total as f32 / self.max_load).ceil() <= MAX_MAP_BUCKETS as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Present,
    Absent,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CounterOrigin {
    Existing { current: u64 },
    AbsentDefeat,
}

impl CounterOrigin {
    fn read(row: &Title) -> Option<Self> {
        match (row.kind, row.availability, row.count) {
            (0..=2, Availability::Present, Some(current)) => Some(Self::Existing { current }),
            (2, Availability::Absent, None) if row.key > 0 => Some(Self::AbsentDefeat),
            _ => None,
        }
    }
    fn current(self) -> u64 {
        match self {
            Self::Existing { current } => current,
            Self::AbsentDefeat => 0,
        }
    }
}

impl Availability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Absent => "absent",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquisition {
    Acquired,
    Unacquired,
    Absent,
    Unknown,
}

impl Acquisition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Acquired => "acquired",
            Self::Unacquired => "unacquired",
            Self::Absent => "absent",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rank {
    pub level: u32,
    pub fame: u32,
    pub points: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub id: u32,
    pub category_id: u32,
    pub kind: u8,
    pub key: u32,
    pub count: Option<u64>,
    pub availability: Availability,
    pub threshold: u32,
    pub fame: u32,
    pub acquisition: Acquisition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub pid: u32,
    pub birth: u64,
    pub(crate) build: PlayerBuild,
    owner: u64,
    record: u64,
    body: u64,
    pub ranks: Vec<Rank>,
    pub rows: Vec<Title>,
}

impl Snapshot {
    /// Opaque binding hashed from verified owner/record/body pointers so
    /// same-process character switches are detected without leaking raw
    /// native addresses over IPC.
    pub fn owner_binding(&self) -> String {
        crate::prestige::owner_binding(self.pid, self.birth, self.owner, self.record, self.body)
    }

    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("nioh3-title-progress/v1:{self:?}"))
        )
    }

    pub fn json(&self) -> Value {
        self.render()
    }

    pub fn render(&self) -> Value {
        json!({
            "title_progress": {
                "snapshot_id": self.id(),
                "process_id": self.pid,
                "process_birth": self.birth.to_string(),
                "owner_binding": self.owner_binding(),
                "ranks": self.ranks.iter().map(|r| json!({
                    "level": r.level,
                    "fame": r.fame,
                    "points": r.points,
                })).collect::<Vec<_>>(),
                "titles": self.rows.iter().map(|row| json!({
                    "id": row.id,
                    "category_id": row.category_id,
                    "kind": row.kind,
                    "key": row.key,
                    "count": row.count.map(|v| v.to_string()),
                    "availability": row.availability.as_str(),
                    "threshold": row.threshold,
                    "fame": row.fame,
                    "acquisition": row.acquisition.as_str(),
                    "editable": false,
                })).collect::<Vec<_>>(),
            }
        })
    }
}

#[derive(Clone, Debug)]
struct TitleDef {
    id: u32,
    category_id: u32,
    parameter_index: usize,
    kind: u8,
    key: u32,
    threshold: u32,
    fame: u32,
}

#[derive(Clone, Debug)]
struct SitePin {
    rva: u64,
    length: usize,
    sha256: String,
}

#[derive(Clone, Debug)]
struct Profile30002 {
    sites: Vec<SitePin>,
    rank_table_sha256: String,
    title_table_sha256: String,
    condition_table_sha256: String,
    ranks: Vec<Rank>,
    titles: Vec<TitleDef>,
}

fn parse_profile(legacy_raw: &str, v3_raw: &str) -> Result<Profile30002, RuntimeError> {
    let legacy: Value = serde_json::from_str(legacy_raw)
        .map_err(|e| invalid(format!("invalid legacy title catalog: {e}")))?;
    let v3: Value = serde_json::from_str(v3_raw)
        .map_err(|e| invalid(format!("invalid PC 3.00.02 title catalog: {e}")))?;

    let sites_obj = v3["sites"]
        .as_object()
        .ok_or_else(|| invalid("title signature catalog is missing"))?;
    if sites_obj.len() != EXPECTED_SITE_COUNT {
        return Err(invalid("title signature catalog count mismatch"));
    }
    let mut sites = Vec::with_capacity(sites_obj.len());
    for (rva_hex, expected) in sites_obj {
        let rva =
            u64::from_str_radix(rva_hex, 16).map_err(|_| invalid("invalid title signature RVA"))?;
        let length = expected[0]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 4096)
            .ok_or_else(|| invalid("invalid title signature length"))?
            as usize;
        let sha256 = expected[1]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| invalid("invalid title signature hash"))?
            .to_ascii_lowercase();
        sites.push(SitePin {
            rva,
            length,
            sha256,
        });
    }

    let pin_hash = |key: &str| -> Result<String, RuntimeError> {
        let s = v3[key]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| invalid(format!("missing or invalid {key}")))?;
        Ok(s.to_ascii_lowercase())
    };
    let rank_table_sha256 = pin_hash("rank_table_sha256")?;
    let title_table_sha256 = pin_hash("title_table_sha256")?;
    let condition_table_sha256 = pin_hash("condition_table_sha256")?;

    let legacy_ranks = legacy["ranks"]
        .as_array()
        .ok_or_else(|| invalid("legacy rank catalog missing"))?;
    let added_ranks = v3["ranks"]
        .as_array()
        .ok_or_else(|| invalid("PC 3.00.02 rank catalog missing"))?;
    let mut ranks = Vec::with_capacity(RANK_COUNT);
    for (expected_level, entry) in legacy_ranks.iter().chain(added_ranks.iter()).enumerate() {
        let level = entry["level"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid rank level"))?;
        let fame = entry["fame"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid rank fame"))?;
        let points = entry["points"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid rank points"))?;
        if level as usize != expected_level {
            return Err(invalid("rank catalog order mismatch"));
        }
        ranks.push(Rank {
            level,
            fame,
            points,
        });
    }
    if ranks.len() != RANK_COUNT
        || ranks[0].fame != 0
        || ranks[RANK_COUNT - 1].fame != 1250
        || ranks.windows(2).any(|pair| pair[0].fame >= pair[1].fame)
    {
        return Err(invalid("rank catalog count or endpoint mismatch"));
    }

    let legacy_titles = legacy["titles"]
        .as_array()
        .ok_or_else(|| invalid("legacy title catalog missing"))?;
    let added_titles = v3["titles"]
        .as_array()
        .ok_or_else(|| invalid("PC 3.00.02 title catalog missing"))?;
    let mut titles = Vec::with_capacity(TITLE_COUNT);
    let mut seen_ids = BTreeSet::new();
    let mut seen_categories = BTreeSet::new();
    for (expected_index, entry) in legacy_titles.iter().chain(added_titles.iter()).enumerate() {
        let id = entry["id"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid title id"))?;
        let category_id = entry["category_id"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid title category"))?;
        let index = entry["index"]
            .as_u64()
            .ok_or_else(|| invalid("invalid title index"))? as usize;
        let parameter_index = entry["parameter_index"]
            .as_u64()
            .ok_or_else(|| invalid("invalid parameter index"))?
            as usize;
        let kind = entry["kind"]
            .as_u64()
            .filter(|k| *k <= 2)
            .ok_or_else(|| invalid("invalid title kind"))? as u8;
        let key = entry["key"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid title key"))?;
        let threshold = entry["threshold"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .filter(|t| *t > 0)
            .ok_or_else(|| invalid("invalid title threshold"))?;
        let fame = entry["fame"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| invalid("invalid title fame"))?;
        if index != expected_index
            || !seen_ids.insert(id)
            || !CATEGORIES.contains(&category_id)
            || parameter_index >= CONDITION_COUNT
        {
            return Err(invalid("title catalog invariant failed"));
        }
        seen_categories.insert(category_id);
        titles.push(TitleDef {
            id,
            category_id,
            parameter_index,
            kind,
            key,
            threshold,
            fame,
        });
    }
    if titles.len() != TITLE_COUNT || seen_categories.len() != CATEGORIES.len() {
        return Err(invalid("title catalog count or category mismatch"));
    }

    Ok(Profile30002 {
        sites,
        rank_table_sha256,
        title_table_sha256,
        condition_table_sha256,
        ranks,
        titles,
    })
}

fn catalog_30002() -> Result<&'static Profile30002, RuntimeError> {
    static PROFILE: OnceLock<Result<Profile30002, String>> = OnceLock::new();
    let cached = PROFILE.get_or_init(|| {
        parse_profile(
            include_str!("title_progress_catalog.json"),
            include_str!("title_progress_30002.json"),
        )
        .map_err(|e| e.to_string())
    });
    cached.as_ref().map_err(|e| invalid(e.clone()))
}

fn catalog_30101() -> Result<&'static Profile30002, RuntimeError> {
    static PROFILE: OnceLock<Result<Profile30002, String>> = OnceLock::new();
    let cached = PROFILE.get_or_init(|| {
        parse_profile(
            include_str!("title_progress_catalog.json"),
            include_str!("title_progress_30101.json"),
        )
        .map_err(|e| e.to_string())
    });
    cached.as_ref().map_err(|e| invalid(e.clone()))
}

fn catalog_for_build(build: PlayerBuild) -> Result<&'static Profile30002, RuntimeError> {
    match build {
        PlayerBuild::Pc30002 => catalog_30002(),
        PlayerBuild::Pc30101 => catalog_30101(),
        PlayerBuild::Pc202 => Err(invalid(
            "Title progress requires verified PC 3.0.2.0 or 3.1.1.0",
        )),
    }
}

pub(crate) struct RankInterval {
    pub rank: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub last: &'static Rank,
}

pub(crate) fn rank_interval(build: PlayerBuild, fame: u32) -> Result<RankInterval, RuntimeError> {
    let ranks = &catalog_for_build(build)?.ranks;
    let last = ranks.last().ok_or_else(|| invalid("empty rank catalog"))?;
    let index = ranks
        .partition_point(|r| r.fame <= fame)
        .checked_sub(1)
        .ok_or_else(|| invalid("missing fame origin"))?;
    let row = ranks
        .get(index)
        .ok_or_else(|| invalid("invalid fame index"))?;
    Ok(RankInterval {
        rank: row.level,
        minimum: row.fame,
        maximum: ranks.get(index + 1).map_or(last.fame, |next| next.fame - 1),
        last,
    })
}

fn verify_profile(m: &dyn InventoryMemory, profile: &Profile30002) -> Result<(), RuntimeError> {
    if profile.sites.is_empty() {
        return Err(invalid("title signature profile is empty"));
    }
    let base = m.module_base();
    for site in &profile.sites {
        let addr = checked_add(base, site.rva, "signature site")?;
        let data = read_bytes(m, addr, site.length)?;
        let digest = format!("{:x}", Sha256::digest(data));
        if digest != site.sha256 {
            return Err(invalid(format!(
                "Title runtime signature changed at {:#x}",
                site.rva
            )));
        }
    }
    Ok(())
}

fn read_table(
    m: &dyn InventoryMemory,
    manager: u64,
    offset: u64,
    count: usize,
    stride: usize,
    expected_sha256: &str,
) -> Result<Vec<u8>, RuntimeError> {
    let slot = checked_add(manager, offset, "table manager offset")?;
    let store = read_ptr(m, read_ptr(m, slot)?)?;
    if read_word(m, checked_add(store, 4, "table count")?)? != count as u32 {
        return Err(invalid("Title parameter table size changed"));
    }
    let total = count
        .checked_mul(stride)
        .ok_or_else(|| invalid("title table byte length overflow"))?;
    let rows = read_bytes(m, checked_add(store, 8, "table rows")?, total)?;
    let digest = format!("{:x}", Sha256::digest(&rows));
    if digest != expected_sha256 {
        return Err(invalid("Title parameter table contents changed"));
    }
    Ok(rows)
}

fn read_rows(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    profile: &Profile30002,
) -> Result<Snapshot, RuntimeError> {
    indexed_rows(m, build, profile, &ReadPageCache::new(m)).map(|(snapshot, _)| snapshot)
}

fn indexed_rows(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    profile: &Profile30002,
    cached: &ReadPageCache<'_>,
) -> Result<(Snapshot, TitleIndexes), RuntimeError> {
    let layout = build_layout(build)?;
    let module = m.module_base();
    let process = m.process();
    let owner = locate_roots(m, build.character_layout())?.player;

    let player_root = checked_add(module, layout.player_rva, "player root")?;
    if read_ptr(
        m,
        read_ptr(m, checked_add(player_root, 0x10, "owner slot")?)?,
    )? != owner
    {
        return Err(invalid("Title ownership differs from the loaded character"));
    }
    let record = read_ptr(m, checked_add(player_root, 0x28, "record slot")?)?;
    let body = read_ptr(m, record)?;

    let manager = read_ptr(
        m,
        checked_add(module, layout.manager_ptr_rva, "manager slot")?,
    )?;
    let expected_manager = checked_add(module, layout.expected_manager_rva, "expected manager")?;
    let eval_owner = read_ptr(
        m,
        checked_add(module, layout.eval_owner_ptr_rva, "eval owner slot")?,
    )?;
    let expected_eval_owner = checked_add(
        module,
        layout.expected_eval_owner_rva,
        "expected eval owner",
    )?;
    if manager != expected_manager || eval_owner != expected_eval_owner {
        return Err(invalid("Unexpected title parameter or evaluation owner"));
    }

    let rank_rows = read_table(
        m,
        manager,
        RANK_TABLE_OFFSET,
        RANK_COUNT,
        28,
        &profile.rank_table_sha256,
    )?;
    for (idx, expected) in profile.ranks.iter().enumerate() {
        let base = idx * 28;
        let level = read_u32(&rank_rows, base + 0x08)?;
        let fame = read_u32(&rank_rows, base + 0x10)?;
        let points = read_u32(&rank_rows, base + 0x18)?;
        if level != expected.level || fame != expected.fame || points != expected.points {
            return Err(invalid("Title rank metadata differs from the game table"));
        }
    }
    let title_rows = read_table(
        m,
        manager,
        TITLE_TABLE_OFFSET,
        profile.titles.len(),
        0x58,
        &profile.title_table_sha256,
    )?;
    let parameters = read_table(
        m,
        manager,
        CONDITION_TABLE_OFFSET,
        CONDITION_COUNT,
        0x14,
        &profile.condition_table_sha256,
    )?;

    let counts = read_bytes(
        m,
        checked_add(body, ORDINARY_BASE_OFFSET, "ordinary counters")?,
        ORDINARY_CELL_COUNT * 8,
    )?;
    let flags = read_bytes(
        m,
        checked_add(body, EVENT_BASE_OFFSET, "event flags")?,
        EVENT_FLAG_COUNT,
    )?;

    let defeats = TitleMap::read(
        cached,
        checked_add(body, DEFEAT_MAP_OFFSET, "defeat map")?,
        DEFEAT_MAP_MAX,
    )?
    .index_with(cached, std::convert::identity)?;
    let claim_at = checked_add(owner, layout.claim_map_offset, "claim map")?;
    let claim_map = TitleMap::read(cached, claim_at, CLAIM_MAP_MAX)?;
    let claimed = claim_map.index_with(cached, std::convert::identity)?;

    let mut rows = Vec::with_capacity(profile.titles.len());
    for (def, raw) in profile
        .titles
        .iter()
        .zip(title_rows.as_chunks::<0x58>().0.iter())
    {
        let p_off = def
            .parameter_index
            .checked_mul(0x14)
            .ok_or_else(|| invalid("title condition offset overflow"))?;
        let parameter = parameters
            .get(p_off..p_off + 0x14)
            .ok_or_else(|| invalid("Title condition index is invalid"))?;
        let id = read_u32(raw, 0x08)?;
        if read_u32(raw, 0x18)? != read_u32(parameter, 0x04)? || id != def.id {
            return Err(invalid("Title definition join changed"));
        }
        let kind = parameter[0x10];
        let category_id = read_u32(raw, 0x0C)?;
        let threshold = if kind == 1 { 1 } else { read_u32(raw, 0x1C)? };
        let fame = read_u32(raw, 0x40)?;
        let (key, count, availability) = match kind {
            0 => {
                let key = u32::from(read_u16(parameter, 0x08)?);
                if key as usize >= ORDINARY_CELL_COUNT {
                    return Err(invalid("Invalid play record index"));
                }
                let value = read_u64(&counts, key as usize * 8)?;
                (key, Some(value), Availability::Present)
            }
            1 => {
                let key = u32::from(read_u16(parameter, 0x0C)?);
                let flag = *flags
                    .get(key as usize)
                    .ok_or_else(|| invalid("Invalid event flag index"))?;
                match flag {
                    0 => (key, Some(0), Availability::Present),
                    1 => (key, Some(1), Availability::Present),
                    // Undocumented non-boolean byte patterns remain explicit unknowns.
                    _ => (key, None, Availability::Unknown),
                }
            }
            2 => {
                let key = read_u32(raw, 0x20)?;
                if key == 0 {
                    return Err(invalid("Invalid enemy record index"));
                }
                match defeats.get(&key).copied() {
                    None => (key, None, Availability::Absent),
                    Some(node) => {
                        let raw_count =
                            read_word(cached, checked_add(node.address, 0x18, "defeat count")?)?;
                        // Preserve raw u32 count without presentation clamping.
                        (key, Some(u64::from(raw_count)), Availability::Present)
                    }
                }
            }
            _ => return Err(invalid("Unsupported title condition")),
        };

        if def.category_id != category_id
            || def.kind != kind
            || def.key != key
            || def.threshold != threshold
            || def.fame != fame
        {
            return Err(invalid(
                "Title condition metadata differs from the game tables",
            ));
        }

        let acquisition = match claimed.get(&id).copied() {
            None => Acquisition::Absent,
            Some(node) => {
                let flag =
                    read_bytes(cached, checked_add(node.address, 0x14, "claim flag")?, 1)?[0];
                match flag {
                    0 => Acquisition::Unacquired,
                    1 => Acquisition::Acquired,
                    _ => Acquisition::Unknown,
                }
            }
        };

        rows.push(Title {
            id,
            category_id,
            kind,
            key,
            count,
            availability,
            threshold,
            fame,
            acquisition,
        });
    }

    let snapshot = Snapshot {
        pid: process.pid,
        birth: process.creation_filetime,
        build,
        owner,
        record,
        body,
        ranks: profile.ranks.clone(),
        rows,
    };
    let indexes = TitleIndexes {
        defeats,
        claims: claimed,
        claim_map,
        claim_at,
    };
    Ok((snapshot, indexes))
}

fn snapshot_with_profile(
    m: &dyn InventoryMemory,
    build: PlayerBuild,
    profile: &Profile30002,
) -> Result<Snapshot, RuntimeError> {
    verify_profile(m, profile)?;
    let first = read_rows(m, build, profile)?;
    if m.recheck_creation_filetime()? != first.birth {
        return Err(invalid("Title progress process changed during inspection"));
    }
    let second = read_rows(m, build, profile)?;
    if first != second || m.recheck_creation_filetime()? != first.birth {
        return Err(invalid("Title progress changed during inspection"));
    }
    Ok(first)
}

/// Capture a verified, read-only PC 3.x title progress snapshot.
/// Two independent passes must agree and process birth time must not change.
pub fn snapshot(m: &dyn InventoryMemory, build: PlayerBuild) -> Result<Snapshot, RuntimeError> {
    snapshot_with_profile(m, build, catalog_for_build(build)?)
}

/// Capture a verified, read-only PC 3.00.02 title progress snapshot.
/// Two independent passes must agree and process birth time must not change.
pub fn snapshot_30002(m: &dyn InventoryMemory) -> Result<Snapshot, RuntimeError> {
    snapshot(m, PlayerBuild::Pc30002)
}

#[cfg(test)]
pub(crate) use tests::insertion_fixture;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::inventory::InventoryProcess;
    use std::cell::Cell;

    pub(super) struct SparseMemory {
        pub(super) read_only: Option<u64>,
        base: u64,
        pid: u32,
        birth: Cell<u64>,
        regions: BTreeMap<u64, Vec<u8>>,
        on_read_count: Cell<usize>,
        switch_owner_at_pass: Option<u64>,
    }

    impl SparseMemory {
        fn write(&mut self, addr: u64, data: &[u8]) {
            self.regions.insert(addr, data.to_vec());
        }
        fn write_u32(&mut self, addr: u64, v: u32) {
            self.write(addr, &v.to_le_bytes());
        }
        fn write_u64(&mut self, addr: u64, v: u64) {
            self.write(addr, &v.to_le_bytes());
        }
    }

    impl InventoryMemory for SparseMemory {
        fn module_base(&self) -> u64 {
            self.base
        }
        fn process(&self) -> InventoryProcess {
            InventoryProcess {
                pid: self.pid,
                creation_filetime: self.birth.get(),
            }
        }
        fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
            Ok(self.birth.get())
        }
        fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            let count = self.on_read_count.get() + 1;
            self.on_read_count.set(count);
            if let Some(new_birth) = self.switch_owner_at_pass {
                if count > 40 {
                    self.birth.set(new_birth);
                }
            }
            let end = address
                .checked_add(size as u64)
                .ok_or_else(|| invalid("overflow"))?;
            let mut out = vec![0u8; size];
            let mut covered = vec![false; size];
            for (&start, data) in &self.regions {
                let r_end = start + data.len() as u64;
                if r_end <= address || start >= end {
                    continue;
                }
                let lo = start.max(address);
                let hi = r_end.min(end);
                for a in lo..hi {
                    out[(a - address) as usize] = data[(a - start) as usize];
                    covered[(a - address) as usize] = true;
                }
            }
            if covered.iter().any(|&c| !c) {
                return Err(invalid(format!("unmapped read at {address:#x} len {size}")));
            }
            Ok(out)
        }
    }

    fn fnv1a(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
        })
    }

    fn write_hash_map(
        mem: &mut SparseMemory,
        map_addr: u64,
        buckets_addr: u64,
        sentinel: u64,
        mask: u64,
        entries: &[(u32, u64, &[u8])],
    ) {
        // One contiguous vector keeps large, sparse bucket fixtures linear.
        let mut buckets = vec![sentinel; (mask + 1) as usize * 2];
        let mut by_bucket: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for &(key, node_addr, payload) in entries {
            let key_bytes = key.to_le_bytes();
            mem.write_u64(node_addr, sentinel);
            mem.write_u64(node_addr + 8, sentinel);
            mem.write(node_addr + 0x10, &key_bytes);
            mem.write(node_addr + 0x14, payload);
            by_bucket
                .entry(fnv1a(&key_bytes) & mask)
                .or_default()
                .push(node_addr);
        }
        let mut previous = sentinel;
        for (bucket_idx, nodes) in by_bucket {
            let start = bucket_idx as usize * 2;
            buckets[start] = nodes[0];
            buckets[start + 1] = *nodes.last().unwrap();
            for node in nodes {
                mem.write_u64(previous, node);
                mem.write_u64(node + 8, previous);
                previous = node;
            }
        }
        mem.write(
            buckets_addr,
            &buckets
                .into_iter()
                .flat_map(u64::to_le_bytes)
                .collect::<Vec<_>>(),
        );
        mem.write_u64(previous, sentinel);
        mem.write_u64(sentinel + 8, previous);
        mem.write_u32(map_addr, 1.0f32.to_bits());
        mem.write_u64(map_addr + 8, sentinel);
        mem.write_u64(map_addr + 0x10, entries.len() as u64);
        mem.write_u64(map_addr + 0x18, buckets_addr);
        let end = buckets_addr + (mask + 1) * 16;
        mem.write_u64(map_addr + 0x20, end);
        mem.write_u64(map_addr + 0x28, end);
        mem.write_u64(map_addr + 0x30, mask);
        mem.write_u64(map_addr + 0x38, mask + 1);
    }

    include!("title_progress/review_tests.rs");
    fn build_valid_fixture() -> (SparseMemory, Profile30002) {
        let base = 0x1_4000_0000u64;
        let layout = PlayerBuild::Pc30002.character_layout();
        let owner = 0x2_0000_0000u64;
        let inventory = 0x2_0010_0000u64;
        let record = 0x2_0020_0000u64;
        let body = 0x2_0030_0000u64;
        let manager = base + EXPECTED_MANAGER_RVA;
        let eval_owner = base + EXPECTED_EVAL_OWNER_RVA;

        let mut mem = SparseMemory {
            read_only: None,
            base,
            pid: 42,
            birth: Cell::new(777_001),
            regions: BTreeMap::new(),
            on_read_count: Cell::new(0),
            switch_owner_at_pass: None,
        };

        // Build synthetic profile matching the real catalog structure with pinned test hashes.
        let real = catalog_30002().unwrap().clone();
        let mut rank_rows = vec![0u8; RANK_COUNT * 28];
        for (i, r) in real.ranks.iter().enumerate() {
            let off = i * 28;
            rank_rows[off + 0x08..off + 0x0C].copy_from_slice(&r.level.to_le_bytes());
            let previous = i.checked_sub(1).and_then(|j| real.ranks.get(j));
            rank_rows[off + 12..off + 16]
                .copy_from_slice(&(r.fame - previous.map_or(0, |p| p.fame)).to_le_bytes());
            rank_rows[off + 20..off + 24]
                .copy_from_slice(&(r.points - previous.map_or(0, |p| p.points)).to_le_bytes());
            rank_rows[off + 0x10..off + 0x14].copy_from_slice(&r.fame.to_le_bytes());
            rank_rows[off + 0x18..off + 0x1C].copy_from_slice(&r.points.to_le_bytes());
        }
        let mut cond_rows = vec![0u8; CONDITION_COUNT * 0x14];
        let mut title_rows = vec![0u8; TITLE_COUNT * 0x58];
        for (i, t) in real.titles.iter().enumerate() {
            let c_off = t.parameter_index * 0x14;
            let param_id = (t.parameter_index as u32) + 1000;
            cond_rows[c_off + 4..c_off + 8].copy_from_slice(&param_id.to_le_bytes());
            cond_rows[c_off + 0x10] = t.kind;
            if t.kind == 0 {
                cond_rows[c_off + 8..c_off + 10].copy_from_slice(&(t.key as u16).to_le_bytes());
            } else if t.kind == 1 {
                cond_rows[c_off + 0x0C..c_off + 0x0E]
                    .copy_from_slice(&(t.key as u16).to_le_bytes());
            }
            let t_off = i * 0x58;
            title_rows[t_off + 8..t_off + 0x0C].copy_from_slice(&t.id.to_le_bytes());
            title_rows[t_off + 0x0C..t_off + 0x10].copy_from_slice(&t.category_id.to_le_bytes());
            title_rows[t_off + 0x18..t_off + 0x1C].copy_from_slice(&param_id.to_le_bytes());
            title_rows[t_off + 0x1C..t_off + 0x20].copy_from_slice(&t.threshold.to_le_bytes());
            if t.kind == 2 {
                title_rows[t_off + 0x20..t_off + 0x24].copy_from_slice(&t.key.to_le_bytes());
            }
            title_rows[t_off + 0x40..t_off + 0x44].copy_from_slice(&t.fame.to_le_bytes());
        }

        let mut profile = real;
        profile.rank_table_sha256 = format!("{:x}", Sha256::digest(&rank_rows));
        profile.title_table_sha256 = format!("{:x}", Sha256::digest(&title_rows));
        profile.condition_table_sha256 = format!("{:x}", Sha256::digest(&cond_rows));

        // Signature sites filled with deterministic bytes.
        for (i, site) in profile.sites.iter_mut().enumerate() {
            let bytes = vec![(i as u8).wrapping_mul(17).wrapping_add(3); site.length];
            site.sha256 = format!("{:x}", Sha256::digest(&bytes));
            mem.write(base + site.rva, &bytes);
        }

        // Character ownership roots matching locate_roots(Pc30002).
        let inv_root = 0x2_0010_1000u64;
        mem.write_u64(base + layout.inventory_pointer_rva, inventory);
        mem.write_u64(inventory, inv_root);
        for kind in [
            pc30001::Container::Equipment,
            pc30001::Container::ScrollMain,
        ] {
            let (offset, stride, count) = kind.layout();
            mem.write_u64(inv_root + offset + (stride * count) as u64, count as u64);
        }
        mem.write_u64(base + layout.player_pointer_rva, owner);
        mem.write_u64(owner, base + layout.player_vtable_rva.unwrap());

        let player_root = base + pc30001::V30002_PLAYER;
        let owner_holder = 0x2_0005_0000u64;
        mem.write_u64(player_root + 0x10, owner_holder);
        mem.write_u64(owner_holder, owner);
        mem.write_u64(player_root + 0x28, record);
        mem.write_u64(record, body);

        mem.write_u64(base + MANAGER_PTR_RVA, manager);
        mem.write_u64(base + EVAL_OWNER_PTR_RVA, eval_owner);

        // Table indirections: store = **(manager + offset)
        let write_tbl = |m: &mut SparseMemory,
                         slot_addr: u64,
                         ptr_holder: u64,
                         store: u64,
                         count: u32,
                         data: &[u8]| {
            m.write_u64(slot_addr, ptr_holder);
            m.write_u64(ptr_holder, store);
            m.write_u32(store + 4, count);
            m.write(store + 8, data);
        };
        write_tbl(
            &mut mem,
            manager + RANK_TABLE_OFFSET,
            0x2_0040_0000,
            0x2_0040_1000,
            RANK_COUNT as u32,
            &rank_rows,
        );
        write_tbl(
            &mut mem,
            manager + TITLE_TABLE_OFFSET,
            0x2_0041_0000,
            0x2_0041_1000,
            TITLE_COUNT as u32,
            &title_rows,
        );
        write_tbl(
            &mut mem,
            manager + CONDITION_TABLE_OFFSET,
            0x2_0042_0000,
            0x2_0042_1000,
            CONDITION_COUNT as u32,
            &cond_rows,
        );

        // Ordinary counters and event flags.
        let mut counts = vec![0u8; ORDINARY_CELL_COUNT * 8];
        let first_ord = profile.titles.iter().find(|t| t.kind == 0).unwrap();
        counts[first_ord.key as usize * 8..first_ord.key as usize * 8 + 8]
            .copy_from_slice(&u64::MAX.to_le_bytes());
        mem.write(body + ORDINARY_BASE_OFFSET, &counts);

        let mut flags = vec![0u8; EVENT_FLAG_COUNT];
        let evs: Vec<_> = profile
            .titles
            .iter()
            .filter(|t| t.kind == 1)
            .take(2)
            .collect();
        flags[evs[0].key as usize] = 1; // met
        flags[evs[1].key as usize] = 2; // undocumented -> Unknown
        mem.write(body + EVENT_BASE_OFFSET, &flags);

        // Defeat map: include one high raw value (> 999_999_999) and leave others absent.
        let defs: Vec<_> = profile
            .titles
            .iter()
            .filter(|t| t.kind == 2)
            .take(1)
            .collect();
        let defeat_payload = 1_500_000_000u32.to_le_bytes();
        let defeat_node_payload = [
            0,
            0,
            0,
            0,
            defeat_payload[0],
            defeat_payload[1],
            defeat_payload[2],
            defeat_payload[3],
        ];
        write_hash_map(
            &mut mem,
            body + DEFEAT_MAP_OFFSET,
            0x2_0050_0000,
            0x2_0050_F000,
            15,
            &[(defs[0].key, 0x2_0051_0000, &defeat_node_payload)],
        );

        // Claim map: acquired (1), unacquired (0), unknown (7), rest absent.
        write_hash_map(
            &mut mem,
            owner + CLAIM_MAP_OFFSET,
            0x2_0060_0000,
            0x2_0060_F000,
            15,
            &[
                (profile.titles[0].id, 0x2_0061_0000, &[1]),
                (profile.titles[1].id, 0x2_0061_0040, &[0]),
                (profile.titles[2].id, 0x2_0061_0080, &[7]),
            ],
        );

        (mem, profile)
    }

    fn read_rows_30002(
        m: &dyn InventoryMemory,
        profile: &Profile30002,
    ) -> Result<Snapshot, RuntimeError> {
        read_rows(m, PlayerBuild::Pc30002, profile)
    }

    #[test]
    fn real_catalog_30101_has_477_titles_26_ranks_and_13_relocated_sites() {
        let p = catalog_30101().unwrap();
        let p302 = catalog_30002().unwrap();
        assert_eq!(p.titles.len(), 477);
        assert_eq!(p.ranks.len(), 26);
        assert_eq!(p.sites.len(), 13);
        assert_eq!(p.title_table_sha256, p302.title_table_sha256);
        assert_eq!(p.condition_table_sha256, p302.condition_table_sha256);
        assert_eq!(p.rank_table_sha256, p302.rank_table_sha256);
        assert!(p.sites.iter().any(|s| s.rva == 0x581178 && s.length == 219));
        assert!(p.sites.iter().any(|s| s.rva == 0x26004f && s.length == 15));
        assert!(p.sites.iter().any(|s| s.rva == 0x1394e40 && s.length == 7));
        let layout = build_layout(PlayerBuild::Pc30101).unwrap();
        assert_eq!(layout.manager_ptr_rva, 0x48F1630);
        assert_eq!(layout.expected_manager_rva, 0x4F17160);
        assert_eq!(layout.eval_owner_ptr_rva, 0x48FFFA8);
        assert_eq!(layout.expected_eval_owner_rva, 0x4F21610);
        assert_eq!(layout.claim_map_offset, 0x5E98);
    }

    #[test]
    fn rank_catalog_rejects_bad_origin_order_and_endpoint() {
        let legacy = include_str!("title_progress_catalog.json");
        let v3 = include_str!("title_progress_30002.json");
        for (index, field, value) in [
            (0, "level", 1),
            (0, "fame", 1),
            (2, "fame", 20),
            (2, "fame", 19),
            (5, "level", 6),
        ] {
            let mut raw: Value = serde_json::from_str(legacy).unwrap();
            raw["ranks"][index][field] = json!(value);
            assert!(parse_profile(&raw.to_string(), v3).is_err());
        }
        let mut raw: Value = serde_json::from_str(v3).unwrap();
        raw["ranks"][2]["fame"] = json!(1251);
        assert!(parse_profile(legacy, &raw.to_string()).is_err());
    }

    #[test]
    fn real_catalog_has_477_titles_26_ranks_9_categories_and_13_sites() {
        let p = catalog_30002().unwrap();
        assert_eq!(p.titles.len(), 477);
        assert_eq!(p.ranks.len(), 26);
        assert_eq!(p.ranks[25].fame, 1250);
        assert_eq!(p.sites.len(), 13);
        assert_eq!(p.titles.iter().filter(|t| t.kind == 0).count(), 333);
        assert_eq!(p.titles.iter().filter(|t| t.kind == 1).count(), 30);
        assert_eq!(p.titles.iter().filter(|t| t.kind == 2).count(), 114);
        let expected_counts = [
            (50152, 45),
            (19338, 45),
            (41583, 60),
            (29207, 68),
            (60307, 82),
            (1486, 40),
            (18917, 43),
            (50326, 48),
            (41813, 46),
        ];
        for (cat, count) in expected_counts {
            assert_eq!(
                p.titles.iter().filter(|t| t.category_id == cat).count(),
                count
            );
        }
        // Empty/corrupt catalog must fail closed.
        assert!(parse_profile("{}", "{}").is_err());
    }

    #[test]
    fn prestige_and_titles_share_binding_only_for_the_same_owner() {
        let (mem, profile) = build_valid_fixture();
        mem.birth.set(77);
        let titles = read_rows_30002(&mem, &profile).unwrap();
        let build = PlayerBuild::Pc30002;
        let prestige = crate::prestige::snapshot(
            &crate::prestige::test_fixture::Memory::for_build(build),
            build,
        )
        .unwrap();
        let binding = &prestige.json()["prestige"]["owner_binding"];
        assert_eq!(binding, &titles.owner_binding());
        assert_ne!(
            binding,
            &Snapshot {
                owner: titles.owner + 8,
                ..titles
            }
            .owner_binding()
        );
    }

    #[test]
    fn reads_raw_u64_max_event_unknown_absent_defeat_and_explicit_claim_states() {
        let (mem, profile) = build_valid_fixture();
        verify_profile(&mem, &profile).unwrap();
        let snap = read_rows_30002(&mem, &profile).unwrap();
        assert_eq!(snap.rows.len(), 477);

        let ord = snap.rows.iter().find(|r| r.kind == 0).unwrap();
        assert_eq!(ord.count, Some(u64::MAX));
        assert_eq!(ord.availability, Availability::Present);
        assert_eq!(snap.rows[0].acquisition, Acquisition::Acquired);
        assert_eq!(snap.rows[1].acquisition, Acquisition::Unacquired);
        assert_eq!(snap.rows[2].acquisition, Acquisition::Unknown);
        assert_eq!(snap.rows[3].acquisition, Acquisition::Absent);

        let evs: Vec<_> = snap.rows.iter().filter(|r| r.kind == 1).collect();
        assert_eq!(evs[0].count, Some(1));
        assert_eq!(evs[0].availability, Availability::Present);
        assert_eq!(evs[1].count, None);
        assert_eq!(evs[1].availability, Availability::Unknown);

        let defs: Vec<_> = snap.rows.iter().filter(|r| r.kind == 2).collect();
        assert_eq!(defs[0].count, Some(1_500_000_000)); // NOT clamped to 999_999_999!
        assert_eq!(defs[0].availability, Availability::Present);
        assert_eq!(defs[1].count, None);
        assert_eq!(defs[1].availability, Availability::Absent);

        let rendered = snap.render();
        let tp = &rendered["title_progress"];
        assert_eq!(tp["owner_binding"].as_str().unwrap().len(), 64);
        assert_eq!(tp["snapshot_id"].as_str().unwrap().len(), 64);
        assert!(!rendered.to_string().contains("200000000"));
        assert!(tp["titles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["editable"] == false));
    }

    #[test]
    fn validates_all_buckets_before_reporting_absence() {
        let (mut mem, _) = build_valid_fixture();
        let (map, buckets, sentinel, n1, n2) = (
            0x2_0080_0000,
            0x2_0081_0000,
            0x2_0082_0000,
            0x2_0083_0000,
            0x2_0084_0000,
        );
        let index = |m: &SparseMemory| TitleMap::read(m, map, 10).unwrap().index(m);
        write_hash_map(
            &mut mem,
            map,
            buckets,
            sentinel,
            1,
            &[(1, n1, &[1]), (2, n2, &[0])],
        );
        assert!(!index(&mem).unwrap().contains_key(&3));
        mem.write_u32(n2 + 0x10, 3);
        assert!(index(&mem).is_err());
        mem.write_u32(n2 + 0x10, 1);
        assert!(index(&mem).is_err());
        mem.write_u32(n2 + 0x10, 2);
        mem.write_u64(map + 0x10, 3);
        assert!(index(&mem).is_err());
        write_hash_map(
            &mut mem,
            map,
            buckets,
            sentinel,
            1,
            &[(1, n1, &[1]), (3, n2, &[0])],
        );
        mem.write_u64(n2 + 8, n2);
        assert!(index(&mem).is_err());
    }

    #[test]
    fn rejects_mutated_signature_table_hash_owner_mismatch_and_malformed_maps() {
        let (mut mem, profile) = build_valid_fixture();
        // Mutated signature site.
        let site = &profile.sites[0];
        mem.write(mem.base + site.rva, &vec![0xFF; site.length]);
        assert!(verify_profile(&mem, &profile).is_err());

        // Mutated table hash.
        let (mut mem, profile) = build_valid_fixture();
        mem.write_u32(0x2_0041_1008 + 0x40, 999);
        assert!(read_rows_30002(&mem, &profile).is_err());

        // Duplicate/ambiguous map node must be rejected.
        let (mut mem, profile) = build_valid_fixture();
        let key = profile.titles[0].id;
        write_hash_map(
            &mut mem,
            0x2_0000_0000 + CLAIM_MAP_OFFSET,
            0x2_0060_0000,
            0x2_0060_F000,
            15,
            &[(key, 0x2_0061_0000, &[1]), (key, 0x2_0061_0040, &[0])],
        );
        assert!(read_rows_30002(&mem, &profile).is_err());

        // Non-power-of-two bucket mask must be rejected.
        let (mut mem, profile) = build_valid_fixture();
        mem.write_u64(0x2_0000_0000 + CLAIM_MAP_OFFSET + 0x30, 14);
        assert!(read_rows_30002(&mem, &profile).is_err());

        // Inconsistent empty bucket must be rejected.
        let (mut mem, _profile) = build_valid_fixture();
        mem.write_u64(0x2_0060_0000, 0x2_0061_0000);
        mem.write_u64(0x2_0060_0008, 0x2_0060_F000);
        assert!(TitleMap::read(&mem, 0x2_0000_0000 + CLAIM_MAP_OFFSET, 477)
            .unwrap()
            .index(&mem)
            .unwrap_err()
            .to_string()
            .contains("inconsistent empty bucket"));

        // Different owner body produces a different opaque owner_binding.
        let (mut mem1, profile) = build_valid_fixture();
        let s1 = read_rows_30002(&mem1, &profile).unwrap();
        mem1.write_u64(0x2_0020_0000, 0x2_0030_1000);
        assert_ne!(
            s1.owner_binding(),
            Snapshot {
                body: 0x2_0030_1000,
                ..s1.clone()
            }
            .owner_binding()
        );

        // Process birth switch during inspection fails closed.
        let (mut mem, profile) = build_valid_fixture();
        mem.switch_owner_at_pass = Some(999_999);
        assert!(snapshot_with_profile(&mem, PlayerBuild::Pc30002, &profile)
            .unwrap_err()
            .to_string()
            .contains("changed during inspection"));

        // Rank metadata drift fails closed even when rank table SHA-256 matches mutated bytes.
        let (mut mem, mut profile) = build_valid_fixture();
        profile.ranks[25].fame = 1249;
        assert!(read_rows_30002(&mem, &profile)
            .unwrap_err()
            .to_string()
            .contains("rank metadata"));
        let _ = &mut mem;

        // Kind/key corruption fails closed.
        let (mem, mut profile) = build_valid_fixture();
        profile.titles[0].key += 1;
        assert!(read_rows_30002(&mem, &profile).is_err());

        // Event flag out-of-range fails closed.
        let (mut mem, mut profile) = build_valid_fixture();
        let ev_idx = profile.titles.iter().position(|t| t.kind == 1).unwrap();
        let param_idx = profile.titles[ev_idx].parameter_index;
        let cond_store = 0x2_0042_1000u64 + 8;
        let mut cond_bytes = read_bytes(&mem, cond_store, CONDITION_COUNT * 0x14).unwrap();
        cond_bytes[param_idx * 0x14 + 0x0C..param_idx * 0x14 + 0x0E]
            .copy_from_slice(&(EVENT_FLAG_COUNT as u16).to_le_bytes());
        profile.condition_table_sha256 = format!("{:x}", Sha256::digest(&cond_bytes));
        mem.write(cond_store, &cond_bytes);
        assert!(read_rows_30002(&mem, &profile)
            .unwrap_err()
            .to_string()
            .contains("event flag index"));
    }

    #[test]
    fn rejects_unexpected_manager_and_eval_owner() {
        let (mut mem, profile) = build_valid_fixture();
        mem.write_u64(
            mem.base + MANAGER_PTR_RVA,
            mem.base + EXPECTED_MANAGER_RVA + 8,
        );
        assert!(read_rows_30002(&mem, &profile).is_err());

        let (mut mem, profile) = build_valid_fixture();
        mem.write_u64(
            mem.base + EVAL_OWNER_PTR_RVA,
            mem.base + EXPECTED_EVAL_OWNER_RVA + 8,
        );
        assert!(read_rows_30002(&mem, &profile).is_err());
    }
}
