//! PC 3.0.2 / 3.1.1 offline Soul Core equip. Projection is over the final
//! eight slots once. No actor state, caller-provided bytes or serial overrides.
use super::*;
use CoreEquipBlocker as Blocker;
type CoreResult<T> = std::result::Result<T, Blocker>;
type Ranges = BTreeMap<u32, Range<usize>>;
pub(super) const STRIDE_PREPARED: usize = 0xe8;
pub(super) const PREPARED_COUNT: usize = 200;
const WIDE: u32 = 0x0020_0000;
const HISTORY: u32 = 0x1000;
const CAPS: [u16; 5] = [5, 15, 30, 100, 120];
pub(super) const ACTIVATION_FIELDS: &[(u32, usize)] = &[
    (0x8d6a93f7, 2),
    (0x11969eeb, 1),
    (0xbf1b89dc, 1),
    (0x59bc4c5d, 1),
    (0xf45d0ede, 1),
    (0x8efdd15f, 1),
    (0xb3b2c7de, 1),
    (0xaa4990c1, 2),
    (0x5629771c, 2),
];
pub(super) const SEEN_FIELDS: &[(u32, usize)] = &[
    (0x08f3c003, 2),
    (0xd2e09428, 1),
    (0xacac991f, 1),
    (0xe765f774, 1),
    (0x30deb57f, 1),
    (0x6294717a, 1),
    (0x386e76a3, 1),
];

fn serial(row: &[u8], at: usize) -> u64 {
    u64::from(u(row, at)) | (u64::from(u(row, at + 4)) << 32)
}

#[derive(PartialEq, Eq)]
struct CoreEquipLayout {
    slots: Range<usize>,
    prepared: Range<usize>,
    next: Range<usize>,
    seen: Range<usize>,
    activation: Range<usize>,
    held: Range<usize>,
    attributes: Range<usize>,
    skills: Range<usize>,
    style: Range<usize>,
    clan: Range<usize>,
    secondary: Range<usize>,
}

impl CoreEquipLayout {
    fn parse(plain: &[u8], ranges: &Ranges) -> CoreResult<Self> {
        let group =
            |tag, n, w| group_range(ranges, plain, tag, n, w).map_err(|_| Blocker::MalformedLayout);
        let scalar = |tag, n| {
            ranges
                .get(&tag)
                .filter(|r| r.len() == n)
                .cloned()
                .ok_or(Blocker::MalformedLayout)
        };
        let layout = Self {
            slots: group(0xab0e9943, 10, 12)?,
            prepared: group(0xbbfb81a6, PREPARED_COUNT * STRIDE_PREPARED, 1)?,
            next: scalar(0x7bf6f8b4, 8)?,
            seen: group(0xb4801375, 4096, 64)?,
            activation: group(0x5368aec5, 256, 84)?,
            held: group(0x938a61dd, 2500 * 240, 1)?,
            attributes: group(0x607e11ff, 7, 4)?,
            skills: group(0x9bb231a2, 2000, 64)?,
            style: scalar(0xf39d4f09, 4)?,
            clan: group(0x32af52f6, 4, 46)?,
            secondary: group(0xe6de8251, 27, 20)?,
        };
        for (i, row) in plain[layout.slots.clone()]
            .as_chunks::<12>()
            .0
            .iter()
            .enumerate()
        {
            fields(row, &[(0x36bfe4b6, 4)]).map_err(|_| Blocker::MalformedLayout)?;
            if i >= CORE_POSITIONS_COUNT && u(row, 8) != EMPTY {
                return Err(Blocker::MalformedLayout);
            }
        }
        Ok(layout)
    }

    fn slot(&self, i: usize) -> usize {
        self.slots.start + i * 12 + 8
    }

    fn passives(&self, plain: &[u8]) -> CoreResult<Passives> {
        let style = u(plain, self.style.start) as usize;
        if style > 1 {
            return Err(Blocker::UnknownPassiveState);
        }
        let mut flags = Passives::default();
        let mut keys = BTreeSet::new();
        for row in plain[self.skills.clone()].as_chunks::<64>().0 {
            fields(row, SKILL).map_err(|_| Blocker::MalformedLayout)?;
            let id = s(row, 8);
            if id != 0 && !keys.insert(id) {
                return Err(Blocker::UnknownPassiveState);
            }
            if id == 0xee7f && row[18] != 0 && s(row, 46) != 0 && s(row, 36) >= 1 {
                flags.double_yang = true;
            }
        }
        for (i, row) in plain[self.clan.clone()]
            .as_chunks::<46>()
            .0
            .iter()
            .enumerate()
        {
            fields(row, CLAN).map_err(|_| Blocker::MalformedLayout)?;
            if i / 2 == style {
                flags.convert_yin |= s(row, 8) == 0x6744;
                flags.double_yang |= s(row, 8) == 0x4259;
            }
        }
        for (i, row) in plain[self.secondary.clone()]
            .as_chunks::<20>()
            .0
            .iter()
            .enumerate()
        {
            fields(row, &[(0x601f2285, 12)]).map_err(|_| Blocker::MalformedLayout)?;
            if u(row, 8) != 4 {
                return Err(Blocker::MalformedLayout);
            }
            if i < 20 && s(row, 14) == 0x9e5b {
                return Err(Blocker::UnknownPassiveState);
            }
        }
        Ok(flags)
    }

    fn maps(&self, plain: &[u8]) -> CoreResult<Maps> {
        let mut maps = Maps::default();
        for row in plain[self.activation.clone()].as_chunks::<84>().0 {
            fields(row, ACTIVATION_FIELDS).map_err(|_| Blocker::MalformedLayout)?;
            let key = s(row, 8);
            if key != 0 && maps.activation.insert(key, row[18] != 0).is_some() {
                return Err(Blocker::MalformedLayout);
            }
        }
        for (i, row) in plain[self.seen.clone()]
            .as_chunks::<64>()
            .0
            .iter()
            .enumerate()
        {
            fields(row, SEEN_FIELDS).map_err(|_| Blocker::MalformedLayout)?;
            let key = s(row, 8);
            let at = self.seen.start + i * 64;
            if key == 0 {
                maps.free.push_back(at);
            } else if maps.seen.insert(key, at).is_some() {
                return Err(Blocker::MalformedLayout);
            }
        }
        Ok(maps)
    }
}

#[derive(Default)]
struct Passives {
    convert_yin: bool,
    double_yang: bool,
}

#[derive(Default)]
struct Maps {
    activation: BTreeMap<u16, bool>,
    seen: BTreeMap<u16, usize>,
    free: std::collections::VecDeque<usize>,
}

impl Maps {
    // Every winner is unique by output ID. The first physical free row is
    // deterministic, even for a sparse serialized map.
    fn discover(&mut self, plain: &[u8], id: u16, delta: &mut Delta) -> CoreResult<bool> {
        let at = if let Some(&at) = self.seen.get(&id) {
            if plain[at + 18] != 0 {
                return Ok(false);
            }
            at
        } else {
            let at = self.free.pop_front().ok_or(Blocker::SeenCapacityFull)?;
            delta.record(plain, at + 8, &id.to_le_bytes());
            for offset in [36, 45, 54] {
                delta.record(plain, at + offset, &[0]);
            }
            at
        };
        for (offset, value) in [(18, 1), (27, 1), (63, 0x40)] {
            delta.record(plain, at + offset, &[value]);
        }
        Ok(true)
    }
}

/// Only an offset whose exact new byte was independently projected may
/// differ. Neither a TLV extent nor a partially written word grants access.
#[derive(Default)]
struct Delta(BTreeMap<usize, u8>);
impl Delta {
    fn record(&mut self, plain: &[u8], at: usize, value: &[u8]) {
        for (offset, &byte) in (at..).zip(value) {
            if byte != plain[offset] {
                self.0.insert(offset, byte);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) enum CoreDirective {
    Preserve,
    Replace(Box<FrozenCoreRebuild>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct FrozenCoreRebuild {
    pub(super) positions: CorePositions,
    digests: [String; 6],
    #[serde(skip)]
    tables: VerifiedCoreTables,
}

impl CoreDirective {
    pub(super) fn replace(positions: CorePositions, tables: &VerifiedCoreTables) -> Self {
        Self::Replace(Box::new(FrozenCoreRebuild {
            positions,
            digests: tables.digests.clone(),
            tables: tables.clone(),
        }))
    }

    pub(super) fn project(
        &self,
        plain: &[u8],
        ranges: &Ranges,
    ) -> WriteResult<Option<CoreProjection>> {
        match self {
            Self::Preserve => Ok(None),
            Self::Replace(core) => {
                if core.digests != core.tables.digests {
                    return Err(WriteError::Stale);
                }
                let projection = project_core_rebuild(plain, ranges, &core.positions, &core.tables)
                    .map_err(Blocker::write_error)?;
                if projection.changed == 0 {
                    return Err(WriteError::NoChanges);
                }
                Ok(Some(projection))
            }
        }
    }
}

struct Candidate {
    slot: usize,
    id: u16,
    eligible: bool,
    amount: u32,
    level: u16,
    plus: u16,
    bonus: u16,
}

fn spell_score(level: u16, plus: u16, bonus: u16) -> u32 {
    let plus = u32::from(plus);
    u32::from(level) + plus.min(99) * 10 + plus.saturating_sub(99) * 3 + u32::from(bonus)
}

impl Candidate {
    fn score(&self, cap: u16) -> u32 {
        spell_score(self.level, self.plus.min(cap), self.bonus)
    }
}

impl VerifiedCoreTables {
    /// Whether a core gives the wanted core's Yin talisman with at least as
    /// many uses. A core without a Yin talisman never covers another one.
    pub fn covers_yin(&self, wanted: u16, held: u16) -> bool {
        let (Ok(wanted), Ok(held)) = (self.pair(wanted), self.pair(held)) else {
            return false;
        };
        wanted.yin.id == held.yin.id
            && held.yin.active >= wanted.yin.active
            && held.yin.inactive >= wanted.yin.inactive
    }

    /// The game's own order between two cores that give the same talisman.
    pub fn spell_rank(&self, record: &[u8; 0xe8]) -> u32 {
        let level = if u(record, 0x18) & WIDE != 0 {
            0
        } else {
            s(record, 6).min(200)
        };
        let bonus = self.rarity_bonus.get(usize::from(record[0x30]));
        spell_score(level, s(record, 10), bonus.copied().unwrap_or(0))
    }
}

fn winners(candidates: &[Candidate]) -> CoreResult<Vec<&Candidate>> {
    let choose = |cap| {
        let mut best = BTreeMap::<u16, &Candidate>::new();
        // All mapped rivals compete, even an inactive rival. Stable physical
        // order plus strict greater-than keeps the first zero-score tie.
        for row in candidates {
            let incumbent = best.entry(row.id).or_insert(row);
            if row.score(cap) > incumbent.score(cap) {
                *incumbent = row;
            }
        }
        best.values().map(|row| row.slot).collect::<BTreeSet<_>>()
    };
    let first = choose(CAPS[0]);
    if CAPS[1..].iter().any(|&cap| choose(cap) != first) {
        return Err(Blocker::ContestedCap);
    }
    Ok(candidates
        .iter()
        .filter(|row| row.eligible && first.contains(&row.slot))
        .collect())
}

fn resolve_slots(
    plain: &[u8],
    layout: &CoreEquipLayout,
    positions: &CorePositions,
    tables: &VerifiedCoreTables,
) -> CoreResult<[u32; CORE_POSITIONS_COUNT]> {
    let magic = u(plain, layout.attributes.start + 6 * 4) as i32;
    let mut held = BTreeSet::new();
    let mut identities = BTreeSet::new();
    let mut indices = [EMPTY; CORE_POSITIONS_COUNT];
    for (slot, entry) in positions.iter().enumerate() {
        let Some(reference) = entry else { continue };
        match reference.bank {
            LocalBank::Held => {}
            LocalBank::Storage => return Err(Blocker::Equipment(EquipBlocker::ItemsInStorage)),
            LocalBank::ScrollMain => return Err(Blocker::InvalidCore),
        }
        if reference.slot_index >= 2500 {
            return Err(Blocker::Equipment(EquipBlocker::MissingItems));
        }
        if !held.insert(reference.slot_index) || !identities.insert(reference.identity64) {
            return Err(Blocker::DuplicateIdentity);
        }
        let at = layout.held.start + reference.slot_index * 240;
        let row = &plain[at..at + 240];
        if s(row, 0) == 0 || u(row, 0x1c) == 0 || matches!(serial(row, 0x28), 0 | u64::MAX) {
            return Err(Blocker::InvalidCore);
        }
        if reference.item_id != s(row, 0)
            || reference.inventory_key != u(row, 0x1c)
            || reference.identity64 != serial(row, 0x28)
            || !crate::sha256_hex(row).eq_ignore_ascii_case(&reference.expected_record_sha256)
        {
            return Err(Blocker::StaleReview);
        }
        if u(row, 0x18) & UNPURIFIED_FLAG != 0 {
            return Err(Blocker::UnpurifiedCore);
        }
        tables.pair(reference.item_id)?;
        if magic < tables.magic[slot] {
            return Err(Blocker::InsufficientMagic);
        }
        indices[slot] = reference.slot_index as u32;
    }
    for (index, row) in plain[layout.held.clone()]
        .as_chunks::<240>()
        .0
        .iter()
        .enumerate()
    {
        if !held.contains(&index) && s(row, 0) != 0 && identities.contains(&serial(row, 0x28)) {
            return Err(Blocker::DuplicateIdentity);
        }
    }
    Ok(indices)
}

fn candidates(
    plain: &[u8],
    layout: &CoreEquipLayout,
    slots: &[u32; CORE_POSITIONS_COUNT],
    maps: &Maps,
    tables: &VerifiedCoreTables,
) -> CoreResult<Vec<Candidate>> {
    let flags = layout.passives(plain)?;
    let mut out = Vec::new();
    for (slot, &index) in slots.iter().enumerate() {
        if index == EMPTY {
            continue;
        }
        let at = layout.held.start + index as usize * 240;
        let row = &plain[at..at + 240];
        let pair = tables.pair(s(row, 0))?;
        let active = maps.activation.get(&pair.subtype).copied().unwrap_or(false);
        let physical_yin = slot >= 2;
        let effective_yin = physical_yin && !flags.convert_yin;
        let output = if effective_yin { pair.yin } else { pair.yang };
        let amount = if active {
            output.active
        } else {
            output.inactive
        };
        let amount = if physical_yin && flags.convert_yin {
            u32::from(amount).div_ceil(2)
        } else if !physical_yin && flags.double_yang {
            u32::from(amount.wrapping_mul(2))
        } else {
            u32::from(amount)
        };
        out.push(Candidate {
            slot,
            id: output.id,
            eligible: active || effective_yin,
            amount,
            level: if u(row, 0x18) & WIDE != 0 {
                0
            } else {
                s(row, 6).min(200)
            },
            plus: s(row, 10),
            bonus: tables
                .rarity_bonus
                .get(usize::from(row[0x30]))
                .copied()
                .unwrap_or(0),
        });
    }
    Ok(out)
}

// The serial namespace is shared by physical inventory banks. Snapshots and
// preset copies are references, not newly allocated item records.
fn checked_successor(plain: &[u8], ranges: &Ranges, start: u64, count: usize) -> CoreResult<u64> {
    if count == 0 {
        return Ok(start);
    }
    let next = start
        .checked_add(count as u64)
        .filter(|&v| v != u64::MAX)
        .ok_or(Blocker::SerialOverflow)?;
    if start == 0 {
        return Err(Blocker::SerialConflict);
    }
    for (tag, rows, stride) in identity::BANKS {
        let range = group_range(ranges, plain, tag, rows * stride, 1)
            .map_err(|_| Blocker::MalformedLayout)?;
        if plain[range]
            .chunks_exact(stride)
            .any(|r| s(r, 0) != 0 && (start..next).contains(&serial(r, 0x28)))
        {
            return Err(Blocker::SerialConflict);
        }
    }
    Ok(next)
}

fn prepared_row(
    old: &[u8],
    constructed: Option<(&Candidate, u64, bool, bool)>,
) -> [u8; STRIDE_PREPARED] {
    let mut row = empty_item_34885c();
    // These bytes always belong to the destination, including after a move.
    row[0x24..0x28].copy_from_slice(&old[0x24..0x28]);
    row[0xe4..].copy_from_slice(&old[0xe4..]);
    if let Some((item, allocated, discovered, history)) = constructed {
        // The constructor uses zeroed cell gaps and verified category 7,
        // group zero, rarity zero outputs. The stored quantity is wide.
        row[..2].copy_from_slice(&item.id.to_le_bytes());
        row[2..4].copy_from_slice(&item.id.to_le_bytes());
        row[4..8].copy_from_slice(&item.amount.to_le_bytes());
        let flags = WIDE | (u32::from(discovered) << 1) | (u32::from(history) << 12);
        row[0x18..0x1c].copy_from_slice(&flags.to_le_bytes());
        row[0x28..0x30].copy_from_slice(&allocated.to_le_bytes());
        row[0x30] = 0;
    } else {
        row[0x0e] = old[0x0e];
        for cell in 0..7 {
            let at = 0x36 + 0x18 * cell;
            row[at..at + 2].copy_from_slice(&old[at..at + 2]);
        }
    }
    row
}

pub(super) struct CoreProjection {
    layout: CoreEquipLayout,
    slots: [u32; CORE_POSITIONS_COUNT],
    prepared: Vec<[u8; STRIDE_PREPARED]>,
    next: u64,
    delta: Delta,
    pub(super) changed: usize,
    pub(super) emitted: usize,
    pub(super) discovered: usize,
}

impl CoreProjection {
    pub(super) fn apply(&self, edited: &mut [u8]) {
        for (&at, &byte) in &self.delta.0 {
            edited[at] = byte;
        }
    }

    pub(super) fn allows(&self, at: usize, byte: u8) -> bool {
        self.delta.0.get(&at) == Some(&byte)
    }

    pub(super) fn verify(
        &self,
        after: &ReadOnlySnapshot,
        edited: &[u8],
        refs: &CorePositions,
    ) -> WriteResult<()> {
        let layout =
            CoreEquipLayout::parse(edited, &tag_ranges(edited)?).map_err(Blocker::write_error)?;
        layout.maps(edited).map_err(Blocker::write_error)?;
        if layout != self.layout
            || after.cores[..CORE_POSITIONS_COUNT] != self.slots
            || after.cores[CORE_POSITIONS_COUNT..] != [EMPTY; 2]
            || serial(edited, layout.next.start) != self.next
            || self.delta.0.iter().any(|(&i, &v)| edited[i] != v)
        {
            return Err(WriteError::Layout);
        }
        for (i, expected) in refs.iter().enumerate() {
            let actual = &after.active.positions[EQUIP_POSITIONS_COUNT + i];
            if actual.as_ref().map(|p| (p.id(), p.key(), p.identity().0))
                != expected
                    .as_ref()
                    .map(|r| (r.item_id, r.inventory_key, r.identity64))
            {
                return Err(WriteError::Reference);
            }
        }
        let mut ids = BTreeSet::new();
        for (i, row) in edited[layout.prepared]
            .as_chunks::<STRIDE_PREPARED>()
            .0
            .iter()
            .enumerate()
        {
            let id = s(row, 0);
            if row != &self.prepared[i]
                || s(row, 2) != id
                || (i < self.emitted
                    && (id == 0
                        || !ids.insert(id)
                        || u(row, 4) == 0
                        || u(row, 0x18) & WIDE == 0
                        || serial(row, 0x28) != self.next - (self.emitted - i) as u64))
                || (i >= self.emitted && (id != 0 || serial(row, 0x28) != u64::MAX))
            {
                return Err(WriteError::Layout);
            }
        }
        Ok(())
    }
}

pub(super) fn project_core_rebuild(
    plain: &[u8],
    ranges: &Ranges,
    positions: &CorePositions,
    tables: &VerifiedCoreTables,
) -> CoreResult<CoreProjection> {
    let layout = CoreEquipLayout::parse(plain, ranges)?;
    let slots = resolve_slots(plain, &layout, positions, tables)?;
    let mut maps = layout.maps(plain)?;
    let mapped = candidates(plain, &layout, &slots, &maps, tables)?;
    let selected = winners(&mapped)?;
    // Unique physical references + one stable winner per effective ID
    // guarantee one construction per emitted row. No duplicate can merge.
    let start = serial(plain, layout.next.start);
    let next = checked_successor(plain, ranges, start, selected.len())?;
    let mut delta = Delta::default();
    let mut changed = 0;
    for (i, &index) in slots.iter().enumerate() {
        let at = layout.slot(i);
        if index != u(plain, at) {
            changed += 1;
            delta.record(plain, at, &index.to_le_bytes());
        }
    }
    delta.record(plain, layout.next.start, &next.to_le_bytes());

    let mut history = BTreeMap::new();
    let rows = plain[layout.prepared.clone()]
        .as_chunks::<STRIDE_PREPARED>()
        .0
        .iter();
    for row in rows.clone() {
        let id = s(row, 0);
        if id != 0 {
            history.entry(id).or_insert(u(row, 0x18) & HISTORY != 0);
        }
    }
    let mut prepared = Vec::with_capacity(PREPARED_COUNT);
    let mut discovered = 0;
    for (i, old) in rows.enumerate() {
        let item = if let Some(&candidate) = selected.get(i) {
            let new = maps.discover(plain, candidate.id, &mut delta)?;
            discovered += usize::from(new);
            let prior = history.get(&candidate.id).copied().unwrap_or(true);
            Some((candidate, start + i as u64, new, prior))
        } else {
            None
        };
        let row = prepared_row(old, item);
        delta.record(plain, layout.prepared.start + i * STRIDE_PREPARED, &row);
        prepared.push(row);
    }
    Ok(CoreProjection {
        layout,
        slots,
        prepared,
        next,
        delta,
        changed,
        emitted: selected.len(),
        discovered,
    })
}

/// Structural support only. An unrelated ambiguous passive must not disable
/// legacy equipment writes or a true Preserve request.
pub fn validate_core_layout(plain: &[u8]) -> CoreResult<()> {
    let ranges = tag_ranges(plain).map_err(|_| Blocker::MalformedLayout)?;
    CoreEquipLayout::parse(plain, &ranges)?.maps(plain)?;
    Ok(())
}

pub(super) fn needs_rebuild(
    plain: &[u8],
    ranges: &Ranges,
    positions: &CorePositions,
    tables: &VerifiedCoreTables,
) -> CoreResult<bool> {
    let layout = CoreEquipLayout::parse(plain, ranges)?;
    let slots = resolve_slots(plain, &layout, positions, tables)?;
    Ok(slots
        .iter()
        .enumerate()
        .any(|(i, &index)| index != u(plain, layout.slot(i))))
}

/// Shared read-only preflight. A target that matches by physical Held index
/// and authenticated record identity never rebuilds the Prepared list.
pub fn validate_core_equip(
    plain: &[u8],
    positions: &CorePositions,
    tables: &VerifiedCoreTables,
) -> CoreResult<bool> {
    if UserLayout::detect(plain).ok() != Some(UserLayout::Pc30001) {
        return Err(Blocker::UnsupportedRevision);
    }
    verify_user_checksum(plain).map_err(|_| Blocker::MalformedLayout)?;
    let ranges = tag_ranges(plain).map_err(|_| Blocker::MalformedLayout)?;
    if !needs_rebuild(plain, &ranges, positions, tables)? {
        return Ok(false);
    }
    project_core_rebuild(plain, &ranges, positions, tables)?;
    Ok(true)
}
