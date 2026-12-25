//! Read-only PC 3.00.02 smith predictions for a single owned equipment record.
//!
//! Sequence prediction accepts only graces. Search can also replace unprotected effects.
//! This predicts offers independently of costs and unlocks. The caller
//! resolves localized names from effect IDs.

pub mod menu;
pub mod search;

use crate::equipment::{
    EFFECT_ENTRY_BYTES, EFFECT_ENTRY_COUNT, EFFECT_ENTRY_OFFSET, EQUIPMENT_RECORD_BYTES,
    STAR_ENTRY_FLAG,
};
use crate::rng::LcgStream;
use std::collections::HashMap;

pub type Record = [u8; EQUIPMENT_RECORD_BYTES];
const GRACE_FLAG: u8 = 0x02;
const POOL_LEN: usize = 32;

/// Number of Blacksmith-temperable Graces in [`CATALOG`] (`CATALOG[..BLACKSMITH_POOL_LEN]`).
pub const BLACKSMITH_POOL_LEN: usize = POOL_LEN;

/// The 32 Blacksmith-catalog Grace `(effect, group)` pairs in draw order.
pub fn blacksmith_catalog() -> &'static [Grace] {
    &CATALOG[..POOL_LEN]
}

/// Return true if `(effect, group)` exactly matches one of the 32 Blacksmith-catalog Graces.
pub fn is_blacksmith_grace(effect: u16, group: u16) -> bool {
    CATALOG[..POOL_LEN].contains(&Grace { effect, group })
}

/// Lookup a Blacksmith-catalog Grace by effect ID only.
pub fn blacksmith_grace_by_id(effect: u16) -> Option<Grace> {
    CATALOG[..POOL_LEN]
        .iter()
        .copied()
        .find(|g| g.effect == effect)
}

/// Reason a held slot does not satisfy the Blacksmith-temperable Grace contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlacksmithGraceIneligibility {
    NotInCatalog,
    UnsupportedFamily,
    UnsupportedRarity,
    WrongRoleOrGroup,
    Locked,
    SetFlagged,
    StarFlagged,
    InvalidRoll,
}

/// Encoded slot and item header fields needed to check Blacksmith Grace eligibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlacksmithGraceCheckInput {
    pub item_type: u8,
    pub family: u32,
    pub rarity: u8,
    pub effect_id: u16,
    pub group: u16,
    pub roll: u8,
    pub byte_0d: u8,
    pub byte_0e: u8,
}

/// Validate one slot against the PC 3.0.2.0 Blacksmith Grace destination contract
/// (exact ID + group, non-accessory weapon/armor family, R4/R5 grade, Grace role
/// `0x02`, roll `99`, unlocked `+0x0D`, non-Set, non-star).
///
/// Table-level tier/mode/school/Hell gates are verified by the caller against the
/// installed effect tables.
pub fn check_blacksmith_grace_slot(
    input: BlacksmithGraceCheckInput,
) -> Result<Grace, BlacksmithGraceIneligibility> {
    if !supported_family(input.item_type, input.family) {
        return Err(BlacksmithGraceIneligibility::UnsupportedFamily);
    }
    if !matches!(input.rarity, 4 | 5) {
        return Err(BlacksmithGraceIneligibility::UnsupportedRarity);
    }
    let Some(grace) = CATALOG
        .iter()
        .copied()
        .find(|g| g.effect == input.effect_id)
    else {
        return Err(BlacksmithGraceIneligibility::NotInCatalog);
    };
    if grace.group != input.group || input.byte_0e & GRACE_FLAG == 0 {
        return Err(BlacksmithGraceIneligibility::WrongRoleOrGroup);
    }
    if !CATALOG[..POOL_LEN].contains(&grace) {
        return Err(BlacksmithGraceIneligibility::NotInCatalog);
    }
    if input.byte_0d & 0x40 != 0 {
        return Err(BlacksmithGraceIneligibility::Locked);
    }
    if input.byte_0e & 0x01 != 0 {
        return Err(BlacksmithGraceIneligibility::SetFlagged);
    }
    if input.byte_0e & STAR_ENTRY_FLAG != 0 {
        return Err(BlacksmithGraceIneligibility::StarFlagged);
    }
    if input.roll != 99 {
        return Err(BlacksmithGraceIneligibility::InvalidRoll);
    }
    Ok(grace)
}

/// Predecessor witness proving that tempering `predecessor` under the shipped
/// Blacksmith draw/accept model reproduces the exact held record bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PredecessorWitness {
    pub slot: usize,
    pub predecessor: Grace,
    pub target: Grace,
    pub seed: u32,
    pub high: u16,
    pub pool_size: usize,
    pub index: usize,
}

/// Legal predecessor Graces that can temper directly into `target`.
/// Respects self-exclusion and paired-only transitions (`F20A <-> AE01`, `1B54 <-> E121`).
pub fn blacksmith_predecessors(target: Grace) -> Vec<Grace> {
    pool(target)
}

/// Check whether `predecessor` transitions into the exact held record bytes at `slot`.
pub fn blacksmith_transition_roundtrip(
    bytes: &[u8],
    ctx: Context,
    slot: usize,
    predecessor: Grace,
) -> Result<Option<PredecessorWitness>, Error> {
    if !matches!(ctx.version, (3, 0, 2) | (3, 1, 1)) {
        return Err(Error::UnsupportedVersion);
    }
    if ctx.difficulty != 4 {
        return Err(Error::UnsupportedDifficulty);
    }
    if !(1..=3).contains(&ctx.item_type) {
        return Err(Error::UnsupportedItem);
    }
    let r: Record = bytes.try_into().map_err(|_| Error::WrongLength)?;
    if !matches!(r[48], 4 | 5) {
        return Err(Error::UnsupportedRarity);
    }
    if word(&r, 12) != 0 {
        return Err(Error::UnverifiedCounter);
    }
    if slot >= EFFECT_ENTRY_COUNT {
        return Err(Error::InconsistentSlot);
    }
    let k = identify(&r)?;
    if k != slot {
        return Err(Error::InconsistentSlot);
    }
    let a = entry(slot);
    if r[a + 12] != 99 || r[a + 13] & 0x40 != 0 || r[a + 14] & (0x01 | STAR_ENTRY_FLAG) != 0 {
        return Ok(None);
    }
    let target = Grace {
        effect: dword(&r, a + 4) as u16,
        group: word(&r, a),
    };
    if !CATALOG[..POOL_LEN].contains(&target)
        || !blacksmith_predecessors(target).contains(&predecessor)
    {
        return Ok(None);
    }
    let mut candidate = r;
    accept(&mut candidate, slot, predecessor);
    let (step, locked) = draw(&candidate, slot)?;
    if locked || step.candidate != Some(target) {
        return Ok(None);
    }
    let Some(index) = step.index else {
        return Ok(None);
    };
    accept(&mut candidate, slot, target);
    if candidate != r {
        return Ok(None);
    }
    Ok(Some(PredecessorWitness {
        slot,
        predecessor,
        target,
        seed: step.seed,
        high: step.high,
        pool_size: step.pool_size,
        index,
    }))
}

/// Find the first normalized Blacksmith predecessor Grace that round-trips to `bytes`.
pub fn blacksmith_predecessor_witness(
    bytes: &[u8],
    ctx: Context,
    slot: usize,
) -> Result<Option<PredecessorWitness>, Error> {
    let r: Record = bytes.try_into().map_err(|_| Error::WrongLength)?;
    if slot >= EFFECT_ENTRY_COUNT {
        return Err(Error::InconsistentSlot);
    }
    let a = entry(slot);
    let Ok(effect) = u16::try_from(dword(&r, a + 4)) else {
        return Ok(None);
    };
    let target = Grace {
        effect,
        group: word(&r, a),
    };
    for pred in blacksmith_predecessors(target) {
        if let Some(witness) = blacksmith_transition_roundtrip(bytes, ctx, slot, pred)? {
            return Ok(Some(witness));
        }
    }
    Ok(None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Grace {
    pub effect: u16,
    pub group: u16,
}

const fn grace(effect: u16, group: u16) -> Grace {
    Grace { effect, group }
}

/// PC 3.00.02 effect/group pairs in smith draw order. The last four
/// identify restricted graces but never participate in the draw.
pub const CATALOG: [Grace; 36] = [
    grace(0x6553, 0xB991),
    grace(0xCE68, 0xA953),
    grace(0xBABD, 0xA1B1),
    grace(0xEEEA, 0xD1C0),
    grace(0x16E2, 0xA602),
    grace(0x4192, 0xEBD1),
    grace(0x09DD, 0x02C3),
    grace(0x47EC, 0x752B),
    grace(0x78F6, 0xA8F7),
    grace(0x0140, 0xEE61),
    grace(0x66AA, 0x7EFE),
    grace(0xAE01, 0x7444),
    grace(0xE121, 0x4FB9),
    grace(0x1D82, 0xECC4),
    grace(0xF20A, 0x2A1E),
    grace(0x1B54, 0x7056),
    grace(0x5AC2, 0x9396),
    grace(0x4FE4, 0x51ED),
    grace(0x0124, 0xDFD9),
    grace(0xEB61, 0xCFA6),
    grace(0x23E5, 0x03F2),
    grace(0x2AE6, 0x0849),
    grace(0x8CCC, 0x0CA0),
    grace(0xB24F, 0x10F7),
    grace(0x5012, 0x154E),
    grace(0x7BEA, 0x0521),
    grace(0x590C, 0x0978),
    grace(0x4FA3, 0x0DCF),
    grace(0xB1E9, 0x1226),
    grace(0xE8EB, 0x2B02),
    grace(0x7ECE, 0xE3CD),
    grace(0x71F6, 0x186C),
    grace(0x4E98, 0x821E),
    grace(0xEDDE, 0xF9FE),
    grace(0x29AF, 0xAF91),
    grace(0x4EEF, 0x0294),
];

const OMOIKANE: Grace = CATALOG[11];
const OKUNINUSHI: Grace = CATALOG[12];
const TAJIKARAO: Grace = CATALOG[14];
const SUKUNAHIKONA: Grace = CATALOG[15];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// PC 3.00.02 is represented as (3, 0, 2).
    pub version: (u8, u8, u8),
    /// Raw difficulty field. Only value 4 has been verified.
    pub difficulty: u8,
    /// item[0x182] from the item definition, not the save record.
    pub item_type: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    WrongLength,
    UnsupportedVersion,
    UnsupportedDifficulty,
    UnsupportedItem,
    UnsupportedRarity,
    UnverifiedCounter,
    MissingGrace,
    MultipleGraces,
    InconsistentSlot,
    ZeroLimit,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum End {
    /// Zero-based cycle start and number of distinct states in the loop.
    Cycle { start: usize, period: usize },
    /// Recognized grace outside the smith pool.
    Restricted,
    /// The entry flags prohibit tempering.
    Locked,
    /// The requested row limit was reached before a repeat.
    Limit,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub current: Grace,
    pub roll: u8,
    pub seed: u32,
    /// High 16 bits of the first LCG draw from this seed.
    pub high: u16,
    pub pool_size: usize,
    /// Zero-based position in the filtered pool, absent for terminal rows.
    pub index: Option<usize>,
    pub candidate: Option<Grace>,
}

#[derive(Debug)]
pub struct Sequence {
    /// Zero-based equipment effect slot.
    pub slot: usize,
    steps: Vec<Step>,
    end: End,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    First(usize),
    Unreachable,
    Unknown,
}

impl Sequence {
    /// One row per distinct state, including a locked or restricted final row.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    pub fn end(&self) -> End {
        self.end
    }
    /// Zero means the original item. No duplicate row at the closing edge.
    pub fn at(&self, n: usize) -> Option<&Step> {
        if n < self.steps.len() {
            return self.steps.get(n);
        }
        match self.end {
            End::Cycle { start, period } => self.steps.get(start + (n - start) % period),
            _ => None,
        }
    }
    /// Minimum accepts on this sequence only, zero for the original grace.
    pub fn first(&self, g: Grace) -> Reach {
        if let Some(i) = self.steps.iter().position(|s| s.current == g) {
            return Reach::First(i);
        }
        // Even at the step limit the final visible offer is known.
        if self.steps.last().and_then(|s| s.candidate) == Some(g) {
            return Reach::First(self.steps.len());
        }
        if self.end == End::Limit {
            Reach::Unknown
        } else {
            Reach::Unreachable
        }
    }
}

fn entry(slot: usize) -> usize {
    EFFECT_ENTRY_OFFSET + slot * EFFECT_ENTRY_BYTES
}

fn word(r: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([r[i], r[i + 1]])
}

fn dword(r: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(r[i..i + 4].try_into().unwrap())
}

/// The supported smith families exclude accessories, including on preview-only routes.
pub fn supported_family(kind: u8, family: u32) -> bool {
    family != 0x2d32 && menu::cap_column(kind, family).is_ok()
}

fn identify(r: &Record) -> Result<usize, Error> {
    let mut found = None;
    for i in 0..EFFECT_ENTRY_COUNT {
        let a = entry(i);
        let id = dword(r, a + 4);
        let grace = CATALOG.iter().find(|g| u32::from(g.effect) == id);
        if grace.is_none() && r[a + 14] & GRACE_FLAG == 0 {
            continue;
        }
        let g = grace.ok_or(Error::InconsistentSlot)?;
        if word(r, a) != g.group || r[a + 14] & GRACE_FLAG == 0 {
            return Err(Error::InconsistentSlot);
        }
        if found.replace(i).is_some() {
            return Err(Error::MultipleGraces);
        }
    }
    found.ok_or(Error::MissingGrace)
}

fn seed(r: &Record, k: usize) -> u32 {
    // The counter is validated as zero. Only the base seed, slot offset
    // and seven weighted effect IDs contribute to this draw.
    let mut s = dword(r, 32).wrapping_add(700 * k as u32);
    for i in 0..EFFECT_ENTRY_COUNT {
        let a = entry(i);
        s = s.wrapping_add(dword(r, a + 4).wrapping_mul(u32::from(r[a + 12].min(100))));
    }
    s
}

fn pool(g: Grace) -> Vec<Grace> {
    // Two special graces can only be exchanged with their paired grace.
    if g == TAJIKARAO {
        return vec![OMOIKANE];
    }
    if g == SUKUNAHIKONA {
        return vec![OKUNINUSHI];
    }
    if !CATALOG[..POOL_LEN].contains(&g) {
        return vec![];
    }
    CATALOG[..POOL_LEN]
        .iter()
        .copied()
        .filter(|&x| {
            x != g && (x != TAJIKARAO || g == OMOIKANE) && (x != SUKUNAHIKONA || g == OKUNINUSHI)
        })
        .collect()
}

fn accept(r: &mut Record, k: usize, next: Grace) {
    let a = entry(k);
    r[a..a + 2].copy_from_slice(&next.group.to_le_bytes());
    r[a + 4..a + 8].copy_from_slice(&u32::from(next.effect).to_le_bytes());
    r[a + 12] = 99;
}

// Single draw shared by sequence replay and the search frontier.
fn draw(r: &Record, k: usize) -> Result<(Step, bool), Error> {
    let a = entry(k);
    let current = *CATALOG
        .iter()
        .find(|g| u32::from(g.effect) == dword(r, a + 4))
        .ok_or(Error::MissingGrace)?;
    let locked = r[a + 13] & 0x40 != 0 || r[a + 14] & (0x01 | STAR_ENTRY_FLAG) != 0;
    let choices = if locked { Vec::new() } else { pool(current) };
    let seed = seed(r, k);
    let high = LcgStream::new(seed).u16();
    let pool_size = choices.len();
    let index = (pool_size > 0).then_some(usize::from(high) * pool_size / 65536);
    let candidate = index.map(|j| choices[j]);
    Ok((
        Step {
            current,
            roll: r[a + 12],
            seed,
            high,
            pool_size,
            index,
            candidate,
        },
        locked,
    ))
}

/// Fixed context, fixed six other slots. At most 32 normalized graces plus the initial record.
pub fn predict(bytes: &[u8], ctx: Context) -> Result<Sequence, Error> {
    predict_limited(bytes, ctx, POOL_LEN + 1)
}

/// Bound the number of rows while retaining the last visible candidate.
pub fn predict_limited(bytes: &[u8], ctx: Context, limit: usize) -> Result<Sequence, Error> {
    if !matches!(ctx.version, (3, 0, 2) | (3, 1, 1)) {
        return Err(Error::UnsupportedVersion);
    }
    if ctx.difficulty != 4 {
        return Err(Error::UnsupportedDifficulty);
    }
    if !(1..=3).contains(&ctx.item_type) {
        return Err(Error::UnsupportedItem);
    }
    let mut r: Record = bytes.try_into().map_err(|_| Error::WrongLength)?;
    if !matches!(r[48], 4 | 5) {
        return Err(Error::UnsupportedRarity);
    }
    if word(&r, 12) != 0 {
        return Err(Error::UnverifiedCounter);
    }
    if limit == 0 {
        return Err(Error::ZeroLimit);
    }
    let k = identify(&r)?;
    let mut seen = HashMap::new();
    let mut steps = Vec::new();
    // Context stays fixed within a call. Compare complete records, including original roll.
    let end = loop {
        if let Some(&start) = seen.get(&r) {
            break End::Cycle {
                start,
                period: steps.len() - start,
            };
        }
        if steps.len() >= limit {
            break End::Limit;
        }
        seen.insert(r, steps.len());
        let (step, locked) = draw(&r, k)?;
        let candidate = step.candidate;
        steps.push(step);
        let Some(next) = candidate else {
            break if locked { End::Locked } else { End::Restricted };
        };
        accept(&mut r, k, next);
    };
    Ok(Sequence {
        steps,
        slot: k,
        end,
    })
}

#[cfg(test)]
mod tests;
