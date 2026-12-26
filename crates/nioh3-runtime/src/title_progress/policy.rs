use super::{
    eligibility,
    projection::{project, Budget, Image},
    *,
};
use crate::prestige;
const SIDE_KEYS: [u32; 8] = [189, 190, 193, 38, 68, 122, 196, 132];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewError {
    Unavailable,
    Stale,
    ReadOnly,
    NotIncreasing,
    TargetLimit,
    GateUnverified,
    RewardInvalid,
}
impl From<RuntimeError> for ReviewError {
    fn from(_: RuntimeError) -> Self {
        Self::Unavailable
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterCapability {
    Unavailable,
    Ordinary,
    OrdinaryAndExistingDefeat,
    OrdinaryExistingDefeatAndEvent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    #[allow(dead_code)]
    Event,
    SidePath,
    Absent,
    #[allow(dead_code)]
    Zero,
    Counter,
    Cap,
    Acquired,
    Eligibility,
    Reward,
    Writer,
    Save,
}
impl Reason {
    fn wire(self) -> &'static str {
        match self {
            Self::Event => "event_kind_unsupported",
            Self::SidePath => "side_path_key_unsupported",
            Self::Absent => "absent_defeat_entry_unverified",
            Self::Zero => "zero_defeat_entry_unverified",
            Self::Counter => "counter_unverified",
            Self::Cap => "already_at_cap",
            Self::Acquired => "already_acquired",
            Self::Eligibility => "eligibility_unverified",
            Self::Reward => "reward_unverified",
            Self::Writer => "writer_unavailable",
            Self::Save => "save_mode_readonly",
        }
    }
}
// Shared by all groups in one observation. The full-map writable proof is
// evaluated once and only contributes to plans that insert a new claim.
struct DispatchBudget<'a> {
    memory: &'a dyn ResourceWriteView,
    indexes: &'a TitleIndexes,
    claims: &'a projection::ClaimReview,
    world_checks: usize,
    insertion_cost: Option<usize>,
}

impl<'a> DispatchBudget<'a> {
    fn new(
        memory: &'a dyn ResourceWriteView,
        cached: &dyn InventoryMemory,
        indexes: &'a TitleIndexes,
        claims: &'a projection::ClaimReview,
        world_checks: usize,
    ) -> Self {
        let insertion_cost = (claims.can_insert(1)
            && indexes.check_insertion(memory, cached).is_ok())
        .then(|| indexes.claim_map.insertion_cost());
        Self {
            memory,
            indexes,
            claims,
            world_checks,
            insertion_cost,
        }
    }
}

#[derive(Debug)]
struct TitleEditPolicy<'a> {
    build: PlayerBuild,
    rows: Vec<&'a Title>,
    current: u64,
    limit: u64,
    before: Budget,
}
impl<'a> TitleEditPolicy<'a> {
    fn for_group(
        build: PlayerBuild,
        mut rows: Vec<&'a Title>,
        order: Option<&[u32]>,
        eligible: &BTreeSet<u32>,
        budget: Option<Budget>,
        writer: WriterCapability,
        save: bool,
    ) -> Result<Self, Reason> {
        if save {
            return Err(Reason::Save);
        }
        let first = *rows.first().ok_or(Reason::Counter)?;
        match first.kind {
            1 if first.key < EVENT_FLAG_COUNT as u32 => (),
            0 if SIDE_KEYS.contains(&first.key) => return Err(Reason::SidePath),
            2 if first.availability == Availability::Absent => return Err(Reason::Absent),
            0 if first.key < 900 => (),
            2 if first.key > 0 => (),
            _ => return Err(Reason::Counter),
        }
        let current = first.count.ok_or(Reason::Counter)?;
        let mut ids = BTreeSet::new();
        if rows.len() > 4
            || rows.iter().any(|s| {
                s.count != Some(current)
                    || s.availability != Availability::Present
                    || s.acquisition == Acquisition::Unknown
                    || (s.kind, s.key, s.category_id) != (first.kind, first.key, first.category_id)
                    || !ids.insert(s.id)
            })
        {
            return Err(Reason::Counter);
        }
        let mut limit = rows
            .iter()
            .map(|s| u64::from(s.threshold))
            .max()
            .ok_or(Reason::Counter)?;
        if current >= limit {
            return Err(Reason::Cap);
        }
        if rows.iter().all(|s| s.acquisition == Acquisition::Acquired) {
            return Err(Reason::Acquired);
        }
        if first.kind == 1 {
            limit = limit.min(1);
        }
        if first.kind == 2 {
            limit = limit.min(999_999_999).min(current + 3)
        }
        let order = order.ok_or(Reason::Eligibility)?;
        if order.len() != rows.len() || order.iter().copied().collect::<BTreeSet<_>>() != ids {
            return Err(Reason::Eligibility);
        }
        rows.sort_by_key(|s| order.iter().position(|&id| id == s.id));
        // Every unclaimed sibling at or below the requested target can be
        // awarded, including overdue ones. A future veto only cuts the interval.
        if let Some(first_veto) = rows
            .iter()
            .filter(|s| s.acquisition != Acquisition::Acquired && !eligible.contains(&s.id))
            .map(|s| u64::from(s.threshold))
            .min()
        {
            limit = limit.min(first_veto.saturating_sub(1));
            if limit <= current {
                return Err(Reason::Eligibility);
            }
        }
        let awards = rows
            .iter()
            .filter(|s| s.acquisition != Acquisition::Acquired && u64::from(s.threshold) <= limit);
        let before = budget.filter(|b| b.valid(build)).ok_or(Reason::Reward)?;
        for threshold in awards
            .map(|s| u64::from(s.threshold))
            .collect::<BTreeSet<_>>()
        {
            if project(build, &rows, current, threshold, before).is_none() {
                limit = threshold.saturating_sub(1);
                if limit <= current {
                    return Err(Reason::Reward);
                }
                break;
            }
        }
        let writer_allowed = match first.kind {
            0 => matches!(
                writer,
                WriterCapability::Ordinary
                    | WriterCapability::OrdinaryAndExistingDefeat
                    | WriterCapability::OrdinaryExistingDefeatAndEvent
            ),
            1 => matches!(writer, WriterCapability::OrdinaryExistingDefeatAndEvent),
            2 => matches!(
                writer,
                WriterCapability::OrdinaryAndExistingDefeat
                    | WriterCapability::OrdinaryExistingDefeatAndEvent
            ),
            _ => false,
        };
        if !writer_allowed {
            return Err(Reason::Writer);
        }
        Ok(Self {
            build,
            rows,
            current,
            limit,
            before,
        })
    }
    fn with_dispatch_limits(mut self, budget: &DispatchBudget<'_>) -> Result<Self, Reason> {
        let row = self.rows[0];
        let mut fixed = budget.world_checks;
        if row.kind == 2 {
            let node = budget
                .indexes
                .defeats
                .get(&row.key)
                .ok_or(Reason::Counter)?;
            node.check_defeat(budget.memory)
                .map_err(|_| Reason::Counter)?;
            fixed += MAP_HEADER_GUARDS + node.lookup_cost().ok_or(Reason::Counter)?;
        }
        // A plan always proves the world, the selected defeat (if any) and
        // every already-acquired sibling. Include overdue awards in the first
        // legal step. Between thresholds the witness costs do not change.
        let first = self.current + 1;
        let targets = self
            .rows
            .iter()
            .filter(|r| r.acquisition != Acquisition::Acquired)
            .map(|r| u64::from(r.threshold))
            .filter(|&t| t > first && t <= self.limit)
            .chain(std::iter::once(first))
            .collect::<BTreeSet<_>>();
        for target in targets {
            let cost = self.claim_cost(target, budget);
            if cost.is_none_or(|n| fixed + n > MAX_DISPATCH_GUARDS) {
                if target == first {
                    return Err(Reason::Eligibility);
                }
                self.limit = target - 1;
                break;
            }
        }
        Ok(self)
    }

    fn claim_cost(&self, target: u64, budget: &DispatchBudget<'_>) -> Option<usize> {
        let mut existing = 0;
        let mut insertions = 0;
        for row in &self.rows {
            if row.acquisition != Acquisition::Acquired && u64::from(row.threshold) > target {
                continue;
            }
            match row.acquisition {
                Acquisition::Absent => insertions += 1,
                Acquisition::Unacquired => {
                    let node = budget.indexes.claims.get(&row.id)?;
                    node.check_claim_flag(budget.memory).ok()?;
                    // The selected witness adds the acquisition byte after each path.
                    existing += node.lookup_cost()? + 1;
                }
                Acquisition::Acquired => {
                    // The selected witness adds the acquisition byte after each path.
                    existing += budget.indexes.claims.get(&row.id)?.lookup_cost()? + 1;
                }
                Acquisition::Unknown => return None,
            }
        }
        let map = if insertions == 0 {
            MAP_HEADER_GUARDS
        } else if budget.claims.can_insert(insertions) {
            budget.insertion_cost?
        } else {
            return None;
        };
        Some(map + existing)
    }

    fn plan(&self, target: u64) -> Result<Value, ReviewError> {
        if target <= self.current {
            return Err(ReviewError::NotIncreasing);
        }
        if target > self.limit {
            return Err(ReviewError::TargetLimit);
        }
        project(self.build, &self.rows, self.current, target, self.before)
            .ok_or(ReviewError::RewardInvalid)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Selection {
    pub kind: u8,
    pub key: u32,
    pub target: u64,
    pub snapshot_id: String,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Review {
    pub response: Value,
    pub before: String,
    pub expected: Option<String>,
    pub sites_verified: bool,
    pub(crate) build: PlayerBuild,
    pub(crate) base: u64,
    pub(crate) roots: [u64; 4],
    pub(crate) defeat: Option<DefeatWitness>,
    pub(crate) claims: Option<ClaimWitness>,
    pub(crate) world: Option<WorldWitness>,
}
impl Review {
    /// Opaque identity of the reviewed roots, scene, selector resolution and
    /// feature inputs. It remains comparable after an award changes the image.
    pub fn world_binding(&self) -> Option<&str> {
        self.world.as_ref().map(|w| w.binding.as_str())
    }

    pub fn plan(&self) -> &Value {
        &self.response["title_progress_review"]["preview"]
    }
}
pub fn inspect(
    m: &dyn ResourceWriteView,
    prestige_id: Option<&str>,
    selection: Option<&Selection>,
    writer: WriterCapability,
) -> Result<Review, ReviewError> {
    inspect_for_build(m, PlayerBuild::Pc30002, prestige_id, selection, writer)
}
pub fn inspect_for_build(
    m: &dyn ResourceWriteView,
    build: PlayerBuild,
    prestige_id: Option<&str>,
    selection: Option<&Selection>,
    writer: WriterCapability,
) -> Result<Review, ReviewError> {
    let profile = catalog_for_build(build)?;
    let a = once(m, build, prestige_id, selection, writer, profile)?;
    let b = once(m, build, prestige_id, selection, writer, profile)?;
    if a != b {
        return Err(ReviewError::Stale);
    }
    Ok(a)
}
pub(super) fn once(
    m: &dyn ResourceWriteView,
    build: PlayerBuild,
    prestige_id: Option<&str>,
    selection: Option<&Selection>,
    writer: WriterCapability,
    profile: &Profile30002,
) -> Result<Review, ReviewError> {
    let layout = build_layout(build)?;
    let base = checked_pointer(m.module_base())?;
    verify_profile(m, profile)?;
    let cache = ReadPageCache::new(m);
    let (s, indexes) = indexed_rows(m, build, profile, &cache)?;
    let ranks = read_table(
        m,
        base + layout.expected_manager_rva,
        RANK_TABLE_OFFSET,
        RANK_COUNT,
        28,
        &profile.rank_table_sha256,
    )?;
    let (mut fame, mut points) = (0u32, 0u32);
    for (raw, row) in ranks.as_chunks::<28>().0.iter().zip(&profile.ranks) {
        fame = fame
            .checked_add(read_u32(raw, 12)?)
            .ok_or(ReviewError::RewardInvalid)?;
        points = points
            .checked_add(read_u32(raw, 20)?)
            .ok_or(ReviewError::RewardInvalid)?;
        if (fame, points) != (row.fame, row.points) {
            return Err(ReviewError::RewardInvalid);
        }
    }
    let p = prestige::snapshot(m, build)?;
    if s.pid == 0
        || s.birth == 0
        || s.pid != p.pid
        || s.birth != p.birth
        || p.json()["prestige"]["owner_binding"] != s.owner_binding()
        || prestige_id.is_some_and(|id| id != p.id())
        || selection.is_some_and(|v| v.snapshot_id != s.id())
    {
        return Err(ReviewError::Stale);
    }
    let (image, claim_review) = Image::read(&cache, &s, &p)?;
    let before = image.digest();
    let wrapper = read_ptr(m, base + build.wrapper_rva())?;
    if read_ptr(m, wrapper)? != s.owner {
        return Err(ReviewError::Stale);
    }
    let roots = [s.owner, wrapper, s.record, s.body];
    let mut defeat = None;
    let mut claims = None;
    let sites_verified = sites::verify(m, build).is_ok();
    let writer = if sites_verified {
        writer
    } else {
        WriterCapability::Unavailable
    };
    let gates = eligibility::decode(&cache, build).ok();
    let world = gates.as_ref().map(|g| {
        let identity = json!([
            "nioh3/title-world/v1",
            base,
            roots,
            g.evidence,
            guard_digest(&g.checks)
        ]);
        WorldWitness {
            binding: format!("{:x}", Sha256::digest(identity.to_string())),
            checks: g.checks.clone(),
        }
    });
    let dispatch = world
        .as_ref()
        .filter(|_| writer != WriterCapability::Unavailable)
        .map(|w| DispatchBudget::new(m, &cache, &indexes, &claim_review, w.checks.len()));
    let empty = BTreeSet::new();
    let mut groups = BTreeMap::new();
    for (i, row) in s.rows.iter().enumerate() {
        groups
            .entry((row.kind, row.key))
            .or_insert_with(Vec::new)
            .push((i, row));
    }
    let mut response = s.render()["title_progress"].take();
    response["edit_version"] = json!(1);
    response["prestige_snapshot_id"] = json!(p.id());
    response["preview"] = Value::Null;
    let mut expected = None;
    for ((kind, key), members) in groups {
        let row = members[0].1;
        if members
            .iter()
            .any(|(_, s)| s.category_id != row.category_id)
        {
            return Err(ReviewError::Unavailable);
        }
        let rows = members.iter().map(|&(_, s)| s).collect::<Vec<_>>();
        let order = gates
            .is_some()
            .then(|| eligibility::order(&cache, &rows, build).ok())
            .flatten();
        let budget = p
            .categories
            .iter()
            .find(|c| c.id == row.category_id && c.node.is_some())
            .map(Budget::from);
        let policy = TitleEditPolicy::for_group(
            build,
            rows,
            order.as_deref(),
            gates.as_ref().map_or(&empty, |g| &g.allowed),
            budget,
            writer,
            false,
        )
        .and_then(|policy| {
            policy.with_dispatch_limits(dispatch.as_ref().ok_or(Reason::Eligibility)?)
        });
        for (i, _) in members {
            let r = &mut response["titles"][i];
            r["editable"] = json!(policy.is_ok());
            r["read_only_reason"] = json!(policy.as_ref().err().map(|e| e.wire()));
            r["max_target"] = json!(policy.as_ref().ok().map(|p| p.limit.to_string()));
            r["max_delta"] = json!(policy
                .as_ref()
                .ok()
                .map(|p| (p.limit - p.current).to_string()));
        }
        if let Some(v) = selection.filter(|v| (v.kind, v.key) == (kind, key)) {
            let policy = policy.map_err(|e| match e {
                Reason::Eligibility => ReviewError::GateUnverified,
                Reason::Reward => ReviewError::RewardInvalid,
                Reason::Event
                | Reason::SidePath
                | Reason::Absent
                | Reason::Zero
                | Reason::Counter
                | Reason::Cap
                | Reason::Acquired
                | Reason::Writer
                | Reason::Save => ReviewError::ReadOnly,
            })?;
            let mut plan = policy.plan(v.target)?;
            let after = image
                .expected(row, v.target, &plan)
                .ok_or(ReviewError::RewardInvalid)?;
            let claim_proof = claim_review
                .witness(&cache, &plan)
                .ok_or(ReviewError::GateUnverified)?;
            for sibling in plan["siblings"].as_array().into_iter().flatten() {
                if sibling["before"] == "unacquired" && sibling["after"] == "acquired" {
                    let id = u32::try_from(sibling["id"].as_u64().ok_or(ReviewError::Stale)?)
                        .map_err(|_| ReviewError::Stale)?;
                    let node = indexes.claims.get(&id).ok_or(ReviewError::Stale)?;
                    node.check_claim_flag(m)
                        .map_err(|_| ReviewError::GateUnverified)?;
                }
            }
            let world_proof = world.as_ref().ok_or(ReviewError::GateUnverified)?;
            if kind == 2 {
                let at = s.body + DEFEAT_MAP_OFFSET;
                let map = TitleMap::read(&cache, at, DEFEAT_MAP_MAX)?;
                let proof = map.defeat_witness(&cache, at, key)?;
                if indexes.defeats.get(&key).map(|node| node.address) != Some(proof.node) {
                    return Err(ReviewError::Stale);
                }
                defeat = Some(proof);
            }
            if world_proof.checks.len()
                + claim_proof.checks.len()
                + defeat.as_ref().map_or(0, |d| d.checks.len())
                > MAX_DISPATCH_GUARDS
            {
                return Err(ReviewError::GateUnverified);
            }
            let inputs = json!([
                "nioh3/title-review/v2",
                base,
                roots,
                world_proof.binding,
                claim_proof.insertions,
                guard_digest(&claim_proof.checks),
                defeat
                    .as_ref()
                    .map(|d| (d.key, d.bucket, d.node, guard_digest(&d.checks))),
                s.pid,
                s.birth,
                s.owner_binding(),
                s.id(),
                p.id(),
                policy.limit,
                plan,
                gates.as_ref().ok_or(ReviewError::GateUnverified)?.evidence,
                before,
                after
            ]);
            claims = Some(claim_proof);
            plan["review_id"] = json!(format!("{:x}", Sha256::digest(inputs.to_string())));
            response["preview"] = plan;
            expected = Some(after);
        }
    }
    if selection.is_some() && expected.is_none() {
        return Err(ReviewError::ReadOnly);
    }
    if m.recheck_creation_filetime()? != s.birth || m.module_base() != base {
        return Err(ReviewError::Stale);
    }
    Ok(Review {
        sites_verified,
        response: json!({"title_progress_review":response}),
        before,
        expected,
        build,
        base,
        roots,
        defeat,
        claims,
        world,
    })
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;

/// Check every compact receipt field against one build's catalog, without a process.
pub fn valid_plan_for_build(build: PlayerBuild, plan: &Value) -> bool {
    fn rebuild(build: PlayerBuild, p: &Value) -> Option<Value> {
        let parse = |k: &str| u32::try_from(p[k].as_u64()?).ok();
        let key = parse("key")?;
        let kind = u8::try_from(parse("kind")?).ok()?;
        let current = p["current"].as_str()?.parse::<u64>().ok()?;
        let target = p["target"].as_str()?.parse::<u64>().ok()?;
        let read = |k: &str| u32::try_from(p["before"][k].as_u64()?).ok();
        let b = Budget {
            fame: read("fame")?,
            rank: read("rank")?,
            earned: read("earned")?,
            spent: read("spent")?,
        };
        let mut rows = Vec::new();
        let mut ids = Vec::new();
        for def in catalog_for_build(build)
            .ok()?
            .titles
            .iter()
            .filter(|d| d.key == key && d.kind == kind)
        {
            let sibling = p["siblings"]
                .as_array()?
                .iter()
                .find(|s| s["id"] == def.id)?;
            let acquisition = match sibling["before"].as_str()? {
                "absent" => Acquisition::Absent,
                "acquired" => Acquisition::Acquired,
                "unacquired" => Acquisition::Unacquired,
                _ => return None,
            };
            rows.push(Title {
                id: def.id,
                kind,
                key,
                threshold: def.threshold,
                category_id: def.category_id,
                fame: def.fame,
                availability: Availability::Present,
                acquisition,
                count: Some(current),
            });
        }
        for s in p["siblings"].as_array()? {
            ids.push(u32::try_from(s["id"].as_u64()?).ok()?)
        }
        let policy = TitleEditPolicy::for_group(
            build,
            rows.iter().collect(),
            Some(&ids),
            &ids.iter().copied().collect(),
            Some(b),
            WriterCapability::OrdinaryExistingDefeatAndEvent,
            false,
        )
        .ok()?;
        let mut plan = policy.plan(target).ok()?;
        plan["review_id"] = p["review_id"].clone();
        Some(plan)
    }
    rebuild(build, plan).as_ref() == Some(plan)
}

/// Check every compact receipt field against any supported PC 3.x catalog, without a process.
pub fn valid_plan(plan: &Value) -> bool {
    [PlayerBuild::Pc30002, PlayerBuild::Pc30101]
        .into_iter()
        .any(|build| valid_plan_for_build(build, plan))
}
