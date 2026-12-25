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
    ) -> Result<Self, RuntimeError> {
        let mut kills = BTreeMap::new();
        let mut claims = BTreeMap::new();
        for (k, n) in TitleMap::read(m, s.body + DEFEAT_MAP_OFFSET, DEFEAT_MAP_MAX)?.index(m)? {
            kills.insert(k, read_bytes(m, n + 0x18, 24)?);
        }
        let claim_map_offset = s
            .build
            .claim_map_offset()
            .ok_or_else(|| invalid("Unsupported title claim map build"))?;
        for (k, n) in TitleMap::read(m, s.owner + claim_map_offset, CLAIM_MAP_MAX)?.index(m)? {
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
        Ok(Self {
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
        })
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
    pub fn expected(&self, row: &Title, target: u64, plan: &Value) -> Option<String> {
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
            2 => next
                .kills
                .get_mut(&row.key)?
                .get_mut(..4)?
                .copy_from_slice(&u32::try_from(target).ok()?.to_le_bytes()),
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
