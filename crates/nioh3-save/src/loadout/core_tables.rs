//! Archive 03 data is checked here so the save writer cannot be given a
//! caller-authored projection. The PC adapter caches only this compact join.
use super::*;

const ITEM_DIGESTS: [&str; 2] = [
    "b2ec71979b9df3bc4914a58d323b29d8b4a4ac0cecf04e5cf54111c3e940d6db",
    "fe0769e66fe9d669a926b3d74d786dacfd4db8fe63610eeec4b46069bdc14be2",
];
const SKILL_DIGEST: &str = "945eca33a27290b8ad60f937d5092f32a2779603c43dd55137e1c297b8411a10";

pub(super) fn digest<const N: usize>(rows: &[[u8; N]]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update([0, 34, 4, 32]);
    hash.update((rows.len() as u32).to_le_bytes());
    hash.update(rows.as_flattened());
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Output {
    pub id: u16,
    pub active: u16,
    pub inactive: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CorePair {
    pub subtype: u16,
    pub yang: Output,
    pub yin: Output,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedCoreTables {
    pub(super) digests: [String; 6],
    pub(super) pairs: BTreeMap<u16, CorePair>,
    pub(super) zero_outputs: BTreeSet<u16>,
    pub(super) magic: [i32; CORE_POSITIONS_COUNT],
    pub(super) rarity_bonus: [u16; 6],
}

impl VerifiedCoreTables {
    /// The six headerless members are in ordinal order 282, 216, 228, 66,
    /// 351, 1094. Neither a package nor a presentation catalog can mint this.
    pub fn from_installed_rows(
        items: &[[u8; 416]],
        subtypes: &[[u8; 84]],
        params: &[[u8; 12]],
        rarity: &[[u8; 248]],
        skills: &[[u8; 196]],
        ranks: &[[u8; 148]],
    ) -> WriteResult<Self> {
        let invalid = WriteError::EquipIncompatible;
        if [
            items.len(),
            subtypes.len(),
            params.len(),
            rarity.len(),
            skills.len(),
            ranks.len(),
        ] != [3785, 96, 570, 6, 1191, 1191]
        {
            return Err(invalid);
        }
        let digests = [
            digest(items),
            digest(subtypes),
            digest(params),
            digest(rarity),
            digest(skills),
            digest(ranks),
        ];
        if !ITEM_DIGESTS.contains(&digests[0].as_str())
            || digests[1] != "dea0c687e5e3947ce4b636f48bdb2e4bf3a91d372309197ce38e7049f199a4d3"
            || digests[2] != "110b33f9a13298b4d7f8c64efc18b4fc1894633bef3d086232904bb41cadf6b4"
            || digests[3] != "30ba98fea0346f11dbc4e10b7cb6f2099b8d940bb5ff2f20665d5365720219b4"
            || digests[4] != SKILL_DIGEST
            || digests[5] != "04873f8c9e1fa0b50b8af08fae7b8231f5e1e27e92a65e1309739435ff780baa"
        {
            return Err(invalid);
        }
        let skill = &skills[974];
        let rank = &ranks[974];
        if s(skill, 4) != 0x9e5b
            || s(skill, 0x18) != 0xee7f
            || skill[0xb9] != 1
            || skill[0xac] != 0x17
            || u(skill, 0x1c) & 1 != 0
            || s(rank, 0) != 0xee7f
            || u(rank, 4) != 1
            || [0x40, 0x4c, 0x58].map(|at| s(rank, at)) != [0x4259, 0, 0]
        {
            return Err(invalid);
        }
        let mut magic = [0; CORE_POSITIONS_COUNT];
        for (slot, threshold) in magic.iter_mut().enumerate().skip(2) {
            let mut rows = params
                .iter()
                .filter(|r| u(*r, 8) == 0xa865 && u(*r, 0) == slot as u32);
            let value = f32::from_bits(u(rows.next().ok_or(invalid)?, 4));
            if rows.next().is_some() || value != [0., 0., 5., 7., 10., 15., 25., 40.][slot] {
                return Err(invalid);
            }
            *threshold = value as i32;
        }
        let mut rarity_bonus = [0; 6];
        for (grade, row) in rarity.iter().enumerate() {
            if usize::from(row[12]) != grade {
                return Err(invalid);
            }
            rarity_bonus[grade] = s(row, 0x18);
        }
        if rarity_bonus != [0, 1, 2, 3, 4, 9] {
            return Err(invalid);
        }
        let by_id: BTreeMap<_, _> = items.iter().map(|r| (s(r, 0x152), r)).collect();
        let by_subtype: BTreeMap<_, _> = subtypes.iter().map(|r| (s(r, 12), r)).collect();
        if by_id.len() != items.len()
            || by_id.contains_key(&0)
            || by_subtype.len() != subtypes.len()
            || by_subtype.contains_key(&0)
        {
            return Err(invalid);
        }
        let mut pairs = BTreeMap::new();
        let mut zero_outputs = BTreeSet::new();
        let mut joined = BTreeSet::new();
        for (&id, &item) in &by_id {
            if item[0x182] != 9 {
                continue;
            }
            let subtype = s(item, 0x180);
            // Match Resources::core_items. Only the canonical 0x46da instance
            // is a selectable core among the category-9 aliases.
            if subtype == 0 || subtype == 0xb35b {
                zero_outputs.insert(id);
                continue;
            }
            if subtype == 0x46da && id != 0x8443 {
                continue;
            }
            let row = *by_subtype.get(&subtype).ok_or(invalid)?;
            let output = |key, base| -> WriteResult<Output> {
                let id = u(row, key) as u16;
                let item = *by_id.get(&id).ok_or(invalid)?;
                let active = s(row, base);
                let inactive = s(row, base + 2);
                if item[0x182] != 7
                    || s(item, 0x156) != 0
                    || item[0x184] != 0
                    || active == 0
                    || inactive == 0
                {
                    return Err(invalid);
                }
                Ok(Output {
                    id,
                    active,
                    inactive,
                })
            };
            if !joined.insert(subtype) {
                return Err(invalid);
            }
            pairs.insert(
                id,
                CorePair {
                    subtype,
                    yang: output(0x18, 0x40)?,
                    yin: output(0x1c, 0x48)?,
                },
            );
        }
        if pairs.len() != 95 || !zero_outputs.contains(&25807) || !zero_outputs.contains(&28085) {
            return Err(invalid);
        }
        Ok(Self {
            digests,
            pairs,
            zero_outputs,
            magic,
            rarity_bonus,
        })
    }

    pub(super) fn pair(&self, id: u16) -> std::result::Result<CorePair, CoreEquipBlocker> {
        if self.zero_outputs.contains(&id) {
            return Err(CoreEquipBlocker::ZeroOutput);
        }
        self.pairs
            .get(&id)
            .copied()
            .ok_or(CoreEquipBlocker::InvalidCore)
    }
}
