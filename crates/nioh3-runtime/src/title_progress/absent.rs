//! Optional proof for an inserting defeat lookup. A passive miss alone is
//! insufficient. Rebuild the proof from the current vector on every pass.
use super::*;
use crate::prestige;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Growth {
    Stable(u64),
    Relocated(u64),
}

impl Growth {
    pub(super) fn buckets(self) -> u64 {
        match self {
            Self::Stable(n) | Self::Relocated(n) => n,
        }
    }
}

// Match the native single-precision divide, strict comparison and ceilf.
// The bounds below keep every integer operand exactly representable as f32.
pub(super) fn growth(n: u64, b: u64, load: f32) -> Option<Growth> {
    if n >= DEFEAT_MAP_MAX
        || !(8..=MAX_MAP_BUCKETS).contains(&b)
        || !b.is_power_of_two()
        || !load.is_normal()
        || load <= 0.0
        || n as f32 / b as f32 > load
    {
        return None;
    }
    let next = (n + 1) as f32;
    if next / b as f32 <= load {
        return Some(Growth::Stable(b));
    }
    let required = (next / load).ceil();
    if !required.is_finite() || required > MAX_MAP_BUCKETS as f32 {
        return None;
    }
    let required = (required as u64).max(8);
    let candidate = if b < 512 && b * 8 >= required {
        b * 8
    } else {
        required
    };
    let after = candidate.checked_next_power_of_two()?;
    (after > b && after <= MAX_MAP_BUCKETS).then_some(Growth::Relocated(after))
}

fn head_digest(sentinel: u64) -> String {
    format!("{:x}", Sha256::digest(sentinel.to_le_bytes()))
}

/// Internal runtime-to-worker receipt evidence. Neither the wire snapshot
/// nor the public receipt contains this object or a native address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertionObservation {
    pub(crate) build: PlayerBuild,
    pub(crate) key: u32,
    pub(crate) n_before: u64,
    pub(crate) b_before: u64,
    pub(crate) b_after: u64,
    load_bits: u32,
    head_digest: String,
    initial_geometry_digest: String,
}

impl InsertionObservation {
    pub fn json(&self) -> Value {
        let version = match self.build {
            PlayerBuild::Pc30002 => "3.0.2.0",
            PlayerBuild::Pc30101 => "3.1.1.0",
            PlayerBuild::Pc202 => "2.0.2.0",
        };
        json!({"build":version, "key":self.key, "n_before":self.n_before,
            "b_before":self.b_before, "b_after":self.b_after, "load_bits":self.load_bits,
            "head_digest":self.head_digest, "initial_geometry_digest":self.initial_geometry_digest})
    }

    pub fn decode(v: &Value, plan: &Value) -> Option<Self> {
        let digest = |key: &str| {
            let h = v[key].as_str()?;
            (h.len() == 64
                && h.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
            .then(|| h.to_owned())
        };
        let proof = Self {
            build: match v["build"].as_str()? {
                "3.0.2.0" => PlayerBuild::Pc30002,
                "3.1.1.0" => PlayerBuild::Pc30101,
                _ => return None,
            },
            key: u32::try_from(v["key"].as_u64()?).ok()?,
            n_before: v["n_before"].as_u64()?,
            b_before: v["b_before"].as_u64()?,
            b_after: v["b_after"].as_u64()?,
            load_bits: u32::try_from(v["load_bits"].as_u64()?).ok()?,
            head_digest: digest("head_digest")?,
            initial_geometry_digest: digest("initial_geometry_digest")?,
        };
        if proof.json() != *v
            || proof.key == 0
            || plan["kind"] != 2
            || plan["key"] != proof.key
            || plan["current"] != "0"
            || !valid_plan_for_build(proof.build, plan)
            || proof.b_after
                != growth(
                    proof.n_before,
                    proof.b_before,
                    f32::from_bits(proof.load_bits),
                )?
                .buckets()
            || TitleMap::guard_count(proof.b_before, proof.n_before) > MAX_DISPATCH_GUARDS
        {
            return None;
        }
        Some(proof)
    }

    // No guard replayed after insertion may depend on the old vector.
    // Read the boundaries from the checked header, never from old storage.
    pub(crate) fn separates_vector(body: u64, miss: &[Guard], common: &[Guard]) -> bool {
        let Some(at) = body
            .checked_add(DEFEAT_MAP_OFFSET)
            .and_then(|v| checked_pointer(v).ok())
        else {
            return false;
        };
        let field = |offset| {
            miss.iter().find_map(|guard| match guard {
                Guard::Qword(addr, v) => (*addr == at + offset).then_some(*v),
                Guard::Byte(..) | Guard::Word(..) | Guard::Dword(..) => None,
            })
        };
        let (Some(start), Some(end)) = (field(0x18), field(0x28)) else {
            return false;
        };
        start < end
            && common.iter().all(|&guard| {
                let (addr, size) = match guard {
                    Guard::Byte(addr, _) => (addr, 1),
                    Guard::Word(addr, _) => (addr, 2),
                    Guard::Dword(addr, _) => (addr, 4),
                    Guard::Qword(addr, _) => (addr, 8),
                };
                addr >= end || addr.checked_add(size).is_some_and(|stop| stop <= start)
            })
    }

    pub(crate) fn binds(
        &self,
        build: PlayerBuild,
        body: u64,
        sentinel: u64,
        checks: &[Guard],
    ) -> bool {
        let Some(at) = body.checked_add(DEFEAT_MAP_OFFSET) else {
            return false;
        };
        let Some(after) = growth(self.n_before, self.b_before, f32::from_bits(self.load_bits))
        else {
            return false;
        };
        self.build == build
            && build.is_pc3()
            && checked_pointer(body).is_ok()
            && self.b_after == after.buckets()
            && self.head_digest == head_digest(sentinel)
            && checks.len() == TitleMap::guard_count(self.b_before, self.n_before)
            && checks.starts_with(&[
                Guard::Qword(at + 8, sentinel),
                Guard::Qword(at + 16, self.n_before),
            ])
            && self.initial_geometry_digest == guard_digest(checks)
    }
}

pub(super) struct DefeatTable {
    map: TitleMap,
    proof: MapProof,
}

impl DefeatTable {
    pub(super) fn read(
        memory: &dyn ResourceWriteView,
        cached: &dyn InventoryMemory,
        at: u64,
        indexes: &TitleIndexes,
    ) -> Result<Self, RuntimeError> {
        let map = TitleMap::read(cached, at, DEFEAT_MAP_MAX)?;
        let index = indexes
            .defeats
            .iter()
            .map(|(&k, v)| (k, v.address))
            .collect();
        let proof = map.structural_checks(cached, at, &index, NodeLayout::Defeat)?;
        let table = Self { map, proof };
        // Protect active claim storage and any known reserved extent.
        // Claim load policy, rehash and flag permissions are separate.
        table.disjoint_map(cached, indexes.claim_at, &indexes.claim_map, 24)?;
        for node in indexes.claims.values() {
            table.disjoint(node.address, 24)?;
        }
        for &(start, end) in &table.proof.ranges {
            memory.check_private_data(start, (end - start) as usize)?;
        }
        Ok(table)
    }

    fn disjoint(&self, start: u64, len: u64) -> Result<(), RuntimeError> {
        let end = checked_add(checked_pointer(start)?, len, "other title storage")?;
        let ranges = &self.proof.ranges;
        let i = ranges.partition_point(|&(_, stop)| stop <= start);
        if end > 0x8000_0000_0000 || ranges.get(i).is_some_and(|&(at, _)| at < end) {
            return Err(invalid("Defeat map aliases other title storage"));
        }
        Ok(())
    }

    fn disjoint_map(
        &self,
        m: &dyn InventoryMemory,
        at: u64,
        map: &TitleMap,
        size: u64,
    ) -> Result<(), RuntimeError> {
        self.disjoint(at, 64)?;
        self.disjoint(map.sentinel, size)?;
        let active = (map.mask + 1) * 16;
        let extent = read_ptr(m, at + 0x28)
            .ok()
            .and_then(|end| end.checked_sub(map.buckets))
            .filter(|n| (active..=MAX_MAP_BUCKETS * 16).contains(n))
            .unwrap_or(active);
        self.disjoint(map.buckets, extent)
    }

    pub(super) fn check_prestige(
        &self,
        m: &dyn InventoryMemory,
        s: &Snapshot,
        p: &prestige::Snapshot,
    ) -> Result<(), RuntimeError> {
        self.disjoint(s.owner, 8)?;
        self.disjoint(s.record, 8)?;
        self.disjoint(s.body, DEFEAT_MAP_OFFSET)?;
        let (categories, bonuses) = s.build.prestige_maps();
        for (offset, max) in [(categories, 9), (bonuses, 36)] {
            let at = s.owner + offset;
            self.disjoint_map(m, at, &TitleMap::read(m, at, max)?, 32)?;
        }
        for node in p
            .categories
            .iter()
            .filter_map(|c| c.node)
            .chain(p.bonuses.iter().filter_map(|b| b.1))
        {
            self.disjoint(node, 32)?;
        }
        Ok(())
    }

    // The validated reverse index covers every node, including the first
    // comparison of a collision run. Growth may split that run. A subsequent
    // lookup must also reach the new first node within the same path bound.
    pub(super) fn miss(&self, indexes: &TitleIndexes, key: u32) -> Option<Growth> {
        if key == 0
            || indexes.defeats.contains_key(&key)
            || self.proof.checks.len() > MAX_DISPATCH_GUARDS
        {
            return None;
        }
        let growth = growth(self.map.count, self.map.mask + 1, self.proof.max_load)?;
        let depth = |mask| {
            let target = map_bucket(key, mask);
            indexes
                .defeats
                .keys()
                .filter(|&&k| map_bucket(k, mask) == target)
                .count()
        };
        (depth(self.map.mask) <= MAX_BUCKET_PATH && depth(growth.buckets() - 1) < MAX_BUCKET_PATH)
            .then_some(growth)
    }

    pub(super) fn cost(&self) -> usize {
        self.proof.checks.len()
    }

    pub(super) fn witness(
        &self,
        build: PlayerBuild,
        indexes: &TitleIndexes,
        key: u32,
    ) -> Option<DefeatWitness> {
        let after = self.miss(indexes, key)?;
        Some(DefeatWitness::Absent {
            observation: InsertionObservation {
                build,
                key,
                n_before: self.map.count,
                b_before: self.map.mask + 1,
                b_after: after.buckets(),
                load_bits: self.proof.max_load.to_bits(),
                head_digest: head_digest(self.map.sentinel),
                initial_geometry_digest: guard_digest(&self.proof.checks),
            },
            sentinel: self.map.sentinel,
            checks: self.proof.checks.clone(),
        })
    }

    pub(super) fn matches(
        &self,
        proof: &InsertionObservation,
        build: PlayerBuild,
        indexes: &TitleIndexes,
        after: bool,
    ) -> bool {
        if build != proof.build
            || proof.load_bits != self.proof.max_load.to_bits()
            || proof.head_digest != head_digest(self.map.sentinel)
        {
            return false;
        }
        if after {
            let bucket = map_bucket(proof.key, self.map.mask);
            let length = indexes
                .defeats
                .keys()
                .filter(|&&k| map_bucket(k, self.map.mask) == bucket)
                .count();
            self.map.count == proof.n_before + 1
                && self.map.mask + 1 == proof.b_after
                && (proof.b_after == proof.b_before
                    || self.proof.vector_end == self.proof.storage_end)
                && indexes.defeats.get(&proof.key).is_some_and(|node| {
                    // The insertion position is first, even on a collision.
                    node.depth == length && node.lookup_cost().is_some()
                })
        } else {
            self.map.count == proof.n_before
                && self.map.mask + 1 == proof.b_before
                && !indexes.defeats.contains_key(&proof.key)
                && proof.initial_geometry_digest == guard_digest(&self.proof.checks)
        }
    }
}
