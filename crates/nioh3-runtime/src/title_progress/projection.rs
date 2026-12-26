//! Address-independent comparison of the entire affected domain.
use super::*;
use crate::prestige;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Budget {
    pub fame: u32,
    pub rank: u32,
    pub earned: u32,
    pub spent: u32,
}
impl Budget {
    pub fn valid(self, build: PlayerBuild) -> bool {
        self.spent <= self.earned
            && self.earned <= prestige::MAX_BUDGET
            && self.fame <= 1250
            && rank_interval(build, self.fame).is_ok_and(|r| r.rank == self.rank)
    }
    pub fn json(self) -> Value {
        json!({"fame":self.fame,"rank":self.rank,"earned":self.earned,"spent":self.spent,"available":self.earned-self.spent})
    }
}
pub(super) fn project(
    build: PlayerBuild,
    rows: &[&Title],
    current: u64,
    target: u64,
    before: Budget,
) -> Option<Value> {
    if !before.valid(build) {
        return None;
    }
    let ranks = &catalog_for_build(build).ok()?.ranks;
    let row = rows.first()?;
    let mut after = before;
    let mut siblings = Vec::new();
    for s in rows {
        let mut claim = s.acquisition;
        let mut credit = 0;
        if claim != Acquisition::Acquired && u64::from(s.threshold) <= target {
            claim = Acquisition::Acquired;
            credit = s.fame.min(1250 - after.fame);
            after.fame += credit;
            let rank = rank_interval(build, after.fame).ok()?.rank;
            let points = ranks
                .get(rank as usize)?
                .points
                .checked_sub(ranks.get(after.rank as usize)?.points)?;
            after.earned = after.earned.checked_add(points)?;
            after.rank = rank;
            if !after.valid(build) {
                return None;
            }
        }
        siblings.push(json!({"id":s.id,"threshold":s.threshold,"before":s.acquisition.as_str(),"after":claim.as_str(),"nominal_fame":s.fame,"credited_fame":credit}));
    }
    Some(
        json!({"kind":row.kind,"key":row.key,"category_id":row.category_id,"current":current.to_string(),"target":target.to_string(),"siblings":siblings,"before":before.json(),"expected":after.json(),"fame_delta":after.fame-before.fame,"earned_delta":after.earned-before.earned}),
    )
}

/// Address-level proof stays separate from the logical post-image. A rehash
/// is allowed to relocate buckets without changing the projected title values.
pub(super) struct ClaimReview {
    at: u64,
    map: TitleMap,
    index: BTreeMap<u32, u64>,
    insertion: std::cell::OnceCell<Option<MapProof>>,
}
impl ClaimReview {
    pub(super) fn read(m: &dyn InventoryMemory, at: u64) -> Result<Self, RuntimeError> {
        let map = TitleMap::read(m, at, CLAIM_MAP_MAX)?;
        let index = map.index(m)?;
        // An unavailable insertion proof does not invalidate the passive view
        // or an award updating only a pre-existing, reachable claim.
        Ok(Self {
            at,
            map,
            index,
            insertion: std::cell::OnceCell::new(),
        })
    }

    fn insertion(&self, m: &dyn InventoryMemory) -> Option<&MapProof> {
        self.insertion
            .get_or_init(|| self.map.insertion_checks(m, self.at, &self.index).ok())
            .as_ref()
    }

    pub(super) fn can_insert(&self, m: &dyn InventoryMemory, count: usize) -> bool {
        count == 0 || self.insertion(m).is_some_and(|proof| proof.supports(count))
    }

    pub(super) fn witness(&self, m: &dyn InventoryMemory, plan: &Value) -> Option<ClaimWitness> {
        let mut insertions = Vec::new();
        let mut existing = Vec::new();
        for sibling in plan["siblings"].as_array()? {
            if sibling["after"] != "acquired" {
                continue;
            }
            let key = u32::try_from(sibling["id"].as_u64()?).ok()?;
            match (sibling["before"].as_str()?, self.index.get(&key)) {
                ("absent", None) => insertions.push(key),
                ("unacquired", Some(&node)) => existing.push((key, node, 0)),
                ("acquired", Some(&node)) => existing.push((key, node, 1)),
                _ => return None,
            }
        }
        if !self.can_insert(m, insertions.len()) {
            return None;
        }
        let mut checks = if insertions.is_empty() {
            self.map.header(self.at)
        } else {
            self.insertion(m)?.checks.clone()
        };
        for (key, node, state) in existing {
            self.map.lookup_path(m, key, node, &mut checks).ok()?;
            if read_bytes(m, node + 0x14, 1).ok()? != [state] {
                return None;
            }
            checks.push(Guard::Byte(node + 0x14, state));
        }
        Some(ClaimWitness { insertions, checks })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Image {
    cells: Vec<u8>,
    events: Vec<u8>,
    kills: BTreeMap<u32, Vec<u8>>,
    claims: BTreeMap<u32, u8>,
    categories: BTreeMap<u32, Option<Value>>,
    bonuses: BTreeMap<u16, (bool, u32, u32)>,
}
impl Image {
    pub fn read(
        m: &dyn InventoryMemory,
        s: &Snapshot,
        p: &prestige::Snapshot,
        insertion: Option<(policy::Observation<'_>, &DefeatTable, &TitleIndexes)>,
    ) -> Result<(Self, ClaimReview), RuntimeError> {
        let mut kills = BTreeMap::new();
        let mut claims = BTreeMap::new();
        for (k, n) in TitleMap::read(m, s.body + DEFEAT_MAP_OFFSET, DEFEAT_MAP_MAX)?.index(m)? {
            kills.insert(k, read_bytes(m, n + 0x18, 24)?);
        }
        let claim_map_offset = s
            .build
            .claim_map_offset()
            .ok_or_else(|| invalid("Unsupported title claim map build"))?;
        let review = ClaimReview::read(m, s.owner + claim_map_offset)?;
        for (&k, &n) in &review.index {
            if !s.rows.iter().any(|r| r.id == k) {
                return Err(invalid("Unknown claim key"));
            }
            claims.insert(k, read_bytes(m, n + 0x14, 1)?[0]);
        }
        let cells = read_bytes(m, s.body + ORDINARY_BASE_OFFSET, ORDINARY_CELL_COUNT * 8)?;
        let events = read_bytes(m, s.body + EVENT_BASE_OFFSET, EVENT_FLAG_COUNT)?;
        for row in &s.rows {
            let count = match row.kind {
                0 => Some(read_u64(&cells, row.key as usize * 8)?),
                1 => Some(events[row.key as usize])
                    .filter(|&n| n <= 1)
                    .map(u64::from),
                2 => kills
                    .get(&row.key)
                    .map(|v| read_u32(v, 0))
                    .transpose()?
                    .map(u64::from),
                _ => return Err(invalid("Unknown counter")),
            };
            let state = match claims.get(&row.id) {
                None => Acquisition::Absent,
                Some(0) => Acquisition::Unacquired,
                Some(1) => Acquisition::Acquired,
                Some(_) => Acquisition::Unknown,
            };
            if count != row.count || state != row.acquisition {
                return Err(invalid("Unstable title image"));
            }
        }
        let image = Self {
            cells,
            events,
            kills,
            claims,
            categories: p
                .categories
                .iter()
                .map(|c| (c.id, c.node.map(|_| Budget::from(c).json())))
                .collect(),
            bonuses: p
                .bonuses
                .iter()
                .map(|&(k, node, level, allocated)| (k, (node.is_some(), level, allocated)))
                .collect(),
        };
        if let Some((obs, table, indexes)) = insertion {
            // The full image digest covers all 24 bytes, every pre-existing
            // entry, and the exact projected claims, prestige and bonuses.
            // The independently rebuilt table additionally proves geometry.
            let digest = image.digest();
            let after = digest == obs.expected;
            if (!after && digest != obs.before)
                || !image.observes_insertion(obs.proof, after)
                || !table.matches(obs.proof, s.build, indexes, after)
            {
                return Err(invalid("Defeat insertion readback mismatch"));
            }
        }
        Ok((image, review))
    }
    pub(super) fn observes_insertion(&self, proof: &InsertionObservation, after: bool) -> bool {
        if self.kills.len() as u64 != proof.n_before + u64::from(after) {
            return false;
        }
        match (after, self.kills.get(&proof.key)) {
            (false, None) => true,
            (true, Some(bytes)) => {
                bytes.len() == 24
                    && bytes[4..].iter().all(|&b| b == 0)
                    && read_u32(bytes, 0).is_ok_and(|n| (1..=3).contains(&n))
            }
            _ => false,
        }
    }

    pub fn digest(&self) -> String {
        let mut h = Sha256::new();
        h.update(b"nioh3/title-image/v1");
        h.update(&self.cells);
        h.update(&self.events);
        for (k, v) in &self.kills {
            h.update(k.to_le_bytes());
            h.update(v);
        }
        h.update(json!([self.claims, self.categories, self.bonuses]).to_string());
        format!("{:x}", h.finalize())
    }
    pub fn expected(
        &self,
        row: &Title,
        origin: CounterOrigin,
        target: u64,
        plan: &Value,
    ) -> Option<String> {
        if CounterOrigin::read(row)? != origin
            || target <= origin.current()
            || plan["kind"] != row.kind
            || plan["key"] != row.key
            || canonical_count(&plan["current"]) != Some(origin.current())
            || canonical_count(&plan["target"]) != Some(target)
        {
            return None;
        }
        let mut next = self.clone();
        match row.kind {
            0 => {
                let i = row.key as usize * 8;
                next.cells
                    .get_mut(i..i + 8)?
                    .copy_from_slice(&target.to_le_bytes())
            }
            1 => {
                if target != 1 {
                    return None;
                }
                *next.events.get_mut(row.key as usize)? = 1;
            }
            2 => {
                use std::collections::btree_map::Entry;
                let value = u32::try_from(target).ok()?;
                match (origin, next.kills.entry(row.key)) {
                    (CounterOrigin::Existing { current }, Entry::Occupied(mut slot)) => {
                        let payload = slot.get_mut();
                        if u64::from(read_u32(payload, 0).ok()?) != current {
                            return None;
                        }
                        payload[..4].copy_from_slice(&value.to_le_bytes());
                    }
                    (CounterOrigin::AbsentDefeat, Entry::Vacant(slot))
                        if (1..=3).contains(&value) =>
                    {
                        let mut payload = vec![0; 24];
                        payload[..4].copy_from_slice(&value.to_le_bytes());
                        slot.insert(payload);
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        for s in plan["siblings"].as_array()? {
            if s["after"] == "acquired" {
                next.claims
                    .insert(u32::try_from(s["id"].as_u64()?).ok()?, 1);
            }
        }
        *next.categories.get_mut(&row.category_id)?.as_mut()? = plan["expected"].clone();
        Some(next.digest())
    }
}
impl From<&prestige::Category> for Budget {
    fn from(c: &prestige::Category) -> Self {
        Self {
            fame: c.fame,
            rank: c.rank,
            earned: c.earned,
            spent: c.spent,
        }
    }
}
