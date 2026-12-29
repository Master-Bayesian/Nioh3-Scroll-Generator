//! Collect only the small, identity-checked parameter tables required by the evaluator.
use super::{Issue, Result};
use crate::{
    archive::{Archive, Source},
    catalog::{long, word},
    resources::Table,
    Resources,
};
use std::{collections::HashMap, path::Path};

fn read<const W: usize>(
    archive: &Archive,
    index: usize,
    count: usize,
    tail: usize,
    sha: &str,
) -> Result<Table<W>> {
    let (data, exact) =
        Table::read_checked(archive, index, count, tail, sha).map_err(|_| Issue::Layout)?;
    if !exact {
        return Err(Issue::Layout);
    }
    Ok(data)
}

pub struct Tables {
    pub(super) set_levels: Table<10>,
    sets: HashMap<u16, [u8; 220]>,
    spirits: HashMap<u32, [u8; 256]>,
    pub(super) spirit_levels: Table<64>,
    pub(super) skills: Table<196>,
    skill_levels: HashMap<u16, [u8; 148]>,
    pub(super) family_keys: HashMap<u32, u16>,
    /// 16 weapon-family Enhanced Attack & Defense groups (ord 329 rows 314..327, 1116, 1117).
    /// Keyed by weapon category token (+0x58 on ord 282), mapped to group ID (+0x0C on ord 329).
    pub(super) enhanced_attack_keys: HashMap<u32, u16>,
}
impl Tables {
    pub fn read(exe: &Path, r: &Resources) -> Result<Self> {
        let a = Archive::read(exe, Source::Parameters).map_err(|_| Issue::Layout)?;
        if a.digest != r.parameter_digest() {
            return Err(Issue::Conflict);
        }
        let set_levels = read(
            &a,
            143,
            501,
            0,
            "71c6591deebb4eb8898b9bbb873765a987c2c833a4606dca732708f08fa1076f",
        )?;
        let sets = read::<220>(
            &a,
            273,
            106,
            0,
            "06c87d3508ec76e72300c2e43e57614420a552d08300d5a7a0cdf3821acd2482",
        )?
        .rows()
        .iter()
        .filter(|x| long(x.as_slice(), 12) == 1)
        .map(|x| (word(x, 4), *x))
        .collect::<HashMap<_, _>>();
        let spirits = read::<256>(
            &a,
            574,
            58,
            7327,
            "c90e9ee26974a47062425d7c24128cc9cbc039783f43ad8524e3eb504507d71e",
        )?
        .rows()
        .iter()
        .map(|x| (long(x, 36), *x))
        .collect::<HashMap<_, _>>();
        let spirit_levels = read(
            &a,
            987,
            101,
            0,
            "f4de2fd664ff7e361324fbe6d1bb8108366fe93491ce43e8745c19e1063d6afe",
        )?;
        let skills = read(
            &a,
            351,
            1191,
            0,
            "945eca33a27290b8ad60f937d5092f32a2779603c43dd55137e1c297b8411a10",
        )?;
        let skill_levels = read::<148>(
            &a,
            1094,
            1191,
            0,
            "04873f8c9e1fa0b50b8af08fae7b8231f5e1e27e92a65e1309739435ff780baa",
        )?
        .rows()
        .iter()
        .map(|x| (word(x, 0), *x))
        .collect::<HashMap<_, _>>();
        let vector = r.effect_group.rows().get(328..342).ok_or(Issue::Layout)?;
        let family_keys = vector
            .iter()
            .map(|x| (long(x, 32), word(x, 12)))
            .collect::<HashMap<_, _>>();
        let mut enhanced_attack_keys = HashMap::with_capacity(16);
        for idx in (314..328).chain([1116, 1117]) {
            let row = r.effect_group.rows().get(idx).ok_or(Issue::Layout)?;
            enhanced_attack_keys.insert(long(row, 32), word(row, 12));
        }
        if sets.len() != 103
            || spirits.len() != 58
            || skill_levels.len() != 1191
            || family_keys.len() != 14
            || enhanced_attack_keys.len() != 16
            || word(&vector[0], 12) != 0x5631
            || word(&vector[13], 12) != 0xf59
        {
            return Err(Issue::Layout);
        }
        Ok(Self {
            set_levels,
            sets,
            spirits,
            spirit_levels,
            skills,
            skill_levels,
            family_keys,
            enhanced_attack_keys,
        })
    }
    pub fn set(&self, key: u16) -> Option<&[u8; 220]> {
        self.sets.get(&key)
    }
    pub(super) fn spirit(&self, key: u32) -> Result<&[u8; 256]> {
        self.spirits.get(&key).ok_or(Issue::Layout)
    }
    pub(super) fn skill_level(&self, key: u16) -> Result<&[u8; 148]> {
        self.skill_levels.get(&key).ok_or(Issue::Layout)
    }
}
