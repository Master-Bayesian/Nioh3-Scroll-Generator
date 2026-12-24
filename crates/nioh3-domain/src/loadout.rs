//! Shared, read-only PC 3.0.2.0 projections. Native identity never enters a recipe.
use std::collections::BTreeSet;
pub const BUILD: &str = "3.0.2.0";
pub const STRIDE: usize = 0x80d0;
pub const EMPTY: u32 = u32::MAX;
pub const MAX_BYTES: usize = 1 << 20;
pub const MAX_DEPTH: usize = 16;
pub const MAX_RECORDS: usize = 30;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SlotCode {
    Melee1 = 0,
    Melee2 = 1,
    Ranged = 13,
    Head = 4,
    Torso,
    Arms,
    Legs,
    Feet,
    Accessory1,
    Accessory2,
    Scroll = 15,
}
use SlotCode::*;
pub const CODES: [SlotCode; 11] = [
    Melee1, Melee2, Ranged, Head, Torso, Arms, Legs, Feet, Accessory1, Accessory2, Scroll,
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PresetIndex(u8);
impl PresetIndex {
    pub fn new(i: u8) -> Option<Self> {
        (i < 20).then_some(Self(i))
    }
    pub fn get(self) -> usize {
        self.0.into()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SourceSelection {
    Active,
    Preset(PresetIndex),
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity64(pub u64);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Equipment,
    SoulCore,
    Scroll,
}
impl Role {
    pub fn at(i: usize) -> Self {
        match i {
            10 | 21 => Self::Scroll,
            22.. => Self::SoulCore,
            _ => Self::Equipment,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bank {
    Held,
    Storage,
    ScrollMain,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Binding {
    SameSourceIdentity,
    EquivalentLocalRecipe,
    Ambiguous,
    StorageOnly,
    Missing,
    UnverifiedCoverage,
    Unsupported,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coverage {
    Complete,
    Partial,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Payload(pub [u8; 0xe8]);
impl Payload {
    pub fn id(&self) -> u16 {
        short(&self.0, 0)
    }
    pub fn identity(&self) -> Identity64 {
        Identity64(wide(&self.0, 40))
    }
    pub fn key(&self) -> u32 {
        word(&self.0, 28)
    }
    pub fn eligible(&self, role: Role) -> bool {
        let flags = word(&self.0, 24);
        match role {
            Role::Equipment => flags & 0x400 == 0,
            Role::SoulCore => true,
            Role::Scroll => flags & 0x01000000 != 0,
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Local {
    pub bank: Bank,
    pub index: usize,
    pub payload: Payload,
    pub worn: Option<[u32; 2]>,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Configuration {
    pub bindings: Vec<u16>,
    pub controls: Vec<[u16; 2]>,
    pub skills: Vec<[u16; 3]>,
    pub allocations: Vec<u32>,
    pub benefits: Vec<(u32, u16)>,
    pub prestige: Vec<[u16; 2]>,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Detail {
    pub level: u32,
    pub attributes: [u32; 7],
    pub guardians: [u32; 2],
    pub shortcuts: [u16; 32],
    pub quantities: Option<[u16; 32]>,
    pub config: Configuration,
    pub positions: [Option<Payload>; 30],
    pub incomplete: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Header {
    pub occupied: bool,
    pub level: u32,
    pub name: Option<String>,
    pub utc_seconds: u64,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ReadOnlySnapshot {
    pub headers: Vec<Header>,
    pub active: Detail,
    pub selected: Option<Detail>,
    pub inventory: Vec<Local>,
    pub coverage: Coverage,
    pub equipment: [[u32; 17]; 2],
    pub cores: [u32; 10],
    pub current_style: u32,
}
/// References are zero-based ordinals in traversal order, never native keys.
pub struct LoadoutV1<R> {
    pub positions: [Option<usize>; MAX_RECORDS],
    pub records: Vec<R>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Layout,
    Reference,
    Field,
    Ambiguous,
}
type Result<T> = std::result::Result<T, Error>;
fn short(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from(short(b, i)) | (u32::from(short(b, i + 2)) << 16)
}
fn wide(b: &[u8], i: usize) -> u64 {
    u64::from(word(b, i)) | (u64::from(word(b, i + 4)) << 32)
}
pub fn header(b: &[u8]) -> Result<Header> {
    if b.len() != STRIDE || b[0] > 1 {
        return Err(Error::Layout);
    }
    let units: Vec<_> = (0..33)
        .map(|i| short(b, 0x2ef0 + i * 2))
        .take_while(|&v| v != 0)
        .collect();
    Ok(Header {
        occupied: b[0] == 1,
        level: word(b, 0x4dc0),
        utc_seconds: wide(b, 0x2ee8),
        name: if units.len() < 33 {
            String::from_utf16(&units).ok()
        } else {
            None
        },
    })
}
pub fn preset(b: &[u8]) -> Result<Detail> {
    let meta = header(b)?;
    let n = word(b, 0x7cc0) as usize;
    let p = word(b, 0x804c) as usize;
    if !meta.occupied || n > 2000 || p > 200 {
        return Err(Error::Layout);
    }
    let skills: Vec<_> = (0..n)
        .map(|i| std::array::from_fn(|j| short(b, 0x4de0 + i * 6 + j * 2)))
        .collect();
    let prestige: Vec<_> = (0..p)
        .map(|i| std::array::from_fn(|j| short(b, 0x7d2c + i * 4 + j * 2)))
        .collect();
    let mut keys = BTreeSet::new();
    if skills
        .iter()
        .any(|r: &[u16; 3]| r[0] == 0 || !keys.insert(r[0]))
    {
        return Err(Error::Field);
    }
    keys.clear();
    if prestige
        .iter()
        .any(|r: &[u16; 2]| r.contains(&0) || !keys.insert(r[0]))
        || (p < 200 && short(b, 0x7d2c + p * 4) != 0)
    {
        return Err(Error::Field);
    }
    let mut positions: [Option<Payload>; 30] = Default::default();
    for (i, position) in positions.iter_mut().enumerate() {
        let at = if i < 22 {
            0x2fb8 + 0xe8 * (i + i / 11)
        } else {
            0x4600 + 0xe8 * (i - 22)
        };
        if short(b, at) != 0 {
            *position = Some(Payload(
                b[at..at + 0xe8].try_into().map_err(|_| Error::Layout)?,
            ));
        }
    }
    // Spare records, unknown header bytes, unused lanes and both tails are never projected.
    let incomplete = meta.name.is_none()
        || [
            1..4,
            0x2f32..0x2f34,
            0x2f38..0x2fb8,
            0x39b0..0x3a98,
            0x4490..0x4578,
            0x8050..STRIDE,
            0x4de0 + n * 6..0x7cc0,
            0x7d2c + p * 4..0x804c,
        ]
        .iter()
        .any(|r| b[r.clone()].iter().any(|v| *v != 0))
        || [0x7cfc, 0x7d1c]
            .iter()
            .any(|&i| b[i..i + 16].iter().any(|v| *v != 0));
    Ok(Detail {
        level: meta.level,
        positions,
        incomplete,
        attributes: std::array::from_fn(|i| word(b, 0x4dc4 + i * 4)),
        guardians: [word(b, 0x45f8), word(b, 0x45fc)],
        shortcuts: std::array::from_fn(|i| short(b, 0x4578 + 2 * i)),
        quantities: Some(std::array::from_fn(|i| short(b, 0x45b8 + 2 * i))),
        config: Configuration {
            bindings: (0..0x1706).map(|i| short(b, 4 + i * 2)).collect(),
            controls: (0..27)
                .map(|i| [short(b, 0x2e10 + 8 * i), short(b, 0x2e12 + 8 * i)])
                .collect(),
            skills,
            prestige,
            allocations: (0..10).map(|i| word(b, 0x7cc4 + 4 * i)).collect(),
            benefits: [0, 1, 4, 5]
                .map(|i| (word(b, 0x7cec + i * 8), short(b, 0x7cf0 + i * 8)))
                .to_vec(),
        },
    })
}
pub fn bank(rows: &[u8], kind: Bank) -> Result<Vec<Local>> {
    let (stride, count) = match kind {
        Bank::Held => (240, 2500),
        Bank::Storage => (232, 4000),
        Bank::ScrollMain => (232, 400),
    };
    if rows.len() != stride * count {
        return Err(Error::Layout);
    }
    rows.chunks_exact(stride)
        .enumerate()
        .filter(|(_, r)| short(r, 0) != 0)
        .map(|(index, r)| {
            Ok(Local {
                bank: kind,
                index,
                payload: Payload(r[..232].try_into().map_err(|_| Error::Layout)?),
                worn: (kind == Bank::Held).then(|| [word(r, 232), word(r, 236)]),
            })
        })
        .collect()
}
impl ReadOnlySnapshot {
    pub fn resolve_active(&mut self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for row in &self.inventory {
            let id = row.payload.identity();
            if id.0 == 0 || !ids.insert(id) {
                self.coverage = Coverage::Partial;
            }
            if let Some(w) = row.worn {
                for (s, c) in w.into_iter().enumerate() {
                    if c != 17 && self.equipment[s].get(c as usize) != Some(&(row.index as u32)) {
                        self.coverage = Coverage::Partial
                    }
                }
            }
        }
        if self.current_style > 1
            || self.cores[8..] != [EMPTY; 2]
            || self.equipment.iter().any(|set| {
                set.iter()
                    .enumerate()
                    .any(|(i, v)| *v != EMPTY && !CODES.iter().any(|c| *c as usize == i))
            })
        {
            self.coverage = Coverage::Partial;
        }
        for i in 0..30 {
            let role = Role::at(i);
            let code = CODES[i % 11] as usize;
            let index = if i >= 22 {
                self.cores[i - 22]
            } else {
                self.equipment[i / 11][code]
            };
            if index == EMPTY {
                continue;
            }
            let bank = if role == Role::Scroll {
                Bank::ScrollMain
            } else {
                Bank::Held
            };
            let row = self
                .inventory
                .iter()
                .find(|r| r.bank == bank && r.index == index as usize)
                .ok_or(Error::Reference)?;
            if !row.payload.eligible(role)
                || role == Role::Equipment && row.worn.map(|w| w[i / 11]) != Some(code as u32)
            {
                self.coverage = Coverage::Partial;
            }
            self.active.positions[i] = Some(row.payload.clone());
        }
        Ok(())
    }
    pub fn bind(&self, item: &Payload, role: Role) -> Binding {
        let mut matches = self.inventory.iter().filter(|r| {
            r.payload.identity() == item.identity()
                && (r.bank == Bank::ScrollMain) == (role == Role::Scroll)
        });
        if item.identity().0 == 0 {
            return Binding::Unsupported;
        }
        let Some(r) = matches.next() else {
            return self.absence();
        };
        if matches.next().is_some() {
            return Binding::Ambiguous;
        }
        if r.payload.id() != item.id() || !r.payload.eligible(role) || item.key() != r.payload.key()
        {
            return Binding::Unsupported;
        }
        if r.bank == Bank::Storage {
            Binding::StorageOnly
        } else {
            Binding::SameSourceIdentity
        }
    }
    pub fn absence(&self) -> Binding {
        if self.coverage == Coverage::Complete {
            Binding::Missing
        } else {
            Binding::UnverifiedCoverage
        }
    }
}
/// Each equality class is a complete bipartite graph. Only a forced edge or a
/// validated explicit choice can consume a target. A deficit is not absence.
pub fn assign(edges: &[Vec<usize>], choices: &[(usize, usize)]) -> Result<Vec<Option<usize>>> {
    let mut used = BTreeSet::new();
    let mut result = vec![None; edges.len()];
    for &(i, j) in choices {
        if !edges.get(i).is_some_and(|e| e.contains(&j)) || result[i].is_some() || !used.insert(j) {
            return Err(Error::Ambiguous);
        }
        result[i] = Some(j);
    }
    for (i, e) in edges.iter().enumerate() {
        if result[i].is_some() {
            continue;
        }
        let mut left = e.iter().filter(|j| !used.contains(*j));
        if let Some(&j) = left.next() {
            if left.next().is_none()
                && !edges
                    .iter()
                    .enumerate()
                    .any(|(k, other)| k != i && result[k].is_none() && other.contains(&j))
            {
                result[i] = Some(j);
                used.insert(j);
            }
        }
    }
    Ok(result)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Demand {
    Assigned(usize),
    Available(Vec<usize>),
    Exhausted,
    Absent,
}

pub fn resolve(edges: &[Vec<usize>], choices: &[(usize, usize)]) -> Result<Vec<Demand>> {
    let assigned = assign(edges, choices)?;
    let reserved: BTreeSet<_> = assigned.iter().flatten().copied().collect();
    Ok(edges
        .iter()
        .zip(assigned)
        .map(|(row, selected)| {
            if let Some(target) = selected {
                return Demand::Assigned(target);
            }
            if row.is_empty() {
                return Demand::Absent;
            }
            let available: Vec<_> = row
                .iter()
                .copied()
                .filter(|j| !reserved.contains(j))
                .take(30)
                .collect();
            if available.is_empty() {
                Demand::Exhausted
            } else {
                Demand::Available(available)
            }
        })
        .collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loadout_distinct_refs_do_not_reuse_targets() {
        let edges = [vec![1, 2], vec![1, 2]];
        assert_eq!(assign(&edges, &[]), Ok(vec![None, None]));
        assert_eq!(assign(&edges, &[(1, 1)]), Ok(vec![Some(2), Some(1)]));
        assert!(assign(&edges, &[(0, 1), (1, 1)]).is_err());
        assert!(PresetIndex::new(20).is_none());
    }
    #[test]
    fn loadout_remaining_demand_never_reuses_or_infers_absence() {
        use Demand::*;
        let one = [vec![1], vec![1], vec![]];
        assert_eq!(
            resolve(&one, &[]),
            Ok(vec![Available(vec![1]), Available(vec![1]), Absent])
        );
        assert_eq!(
            resolve(&one, &[(0, 1)]),
            Ok(vec![Assigned(1), Exhausted, Absent])
        );
        assert_eq!(
            resolve(&[vec![1, 2], vec![1, 2]], &[(1, 1)]),
            Ok(vec![Assigned(2), Assigned(1)])
        );
        let wide = vec![(0..31).collect(); 2];
        assert_eq!(
            resolve(&wide, &[(0, 0)]),
            Ok(vec![Assigned(0), Available((1..31).collect())])
        );
    }
    #[test]
    fn loadout_preset_bounds() {
        let mut b = vec![0; STRIDE];
        b[0] = 1;
        assert!(preset(&b).is_ok());
        b[0x804c] = 1;
        assert!(preset(&b).is_err());
        b[0x804c] = 0;
        b[0x7cc1] = 8;
        assert!(preset(&b).is_err());
        assert!(preset(&b[..STRIDE - 1]).is_err());
    }
}
