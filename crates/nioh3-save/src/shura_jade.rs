//! Shura Blood Jade fields in a validated PC 3-series user-save body.
use crate::character::{item_quantity, item_region, ItemContainer, ITEM_RECORD_BYTES};
use crate::codec::{
    patch_user_checksum, verify_user_checksum, USER_CHECKSUM_BODY_END, USER_CHECKSUM_BODY_START,
};
use crate::{SaveReadError, UserLayout};
use serde::{Deserialize, Serialize};

const ITEM: [u8; 2] = 0x6a7fu16.to_le_bytes();
const MAX_QUANTITY: u32 = 9999;
const STAT_COUNT: usize = 0x384;
const STAT_INDEX: usize = 0x330;
const TAGS: [u32; 4] = [0xd0b555fa, 0x85c4fdb4, 0x62918096, 0x36f6c11e];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub quantity: Option<u32>,
    pub count_a: u32,
    pub unlocked: bool,
    pub count_b: u32,
    pub stat: Option<u64>,
}

struct Fields {
    quantity: Option<usize>,
    count_a: usize,
    flag: usize,
    count_b: usize,
    stat: Option<usize>,
}

fn invalid(message: &str) -> SaveReadError {
    SaveReadError::InvalidTransform {
        message: format!("Shura Blood Jade: {message}"),
    }
}

fn word<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N], SaveReadError> {
    bytes
        .get(at..at + N)
        .and_then(|data| data.try_into().ok())
        .ok_or_else(|| invalid("truncated field"))
}

fn locate(plain: &[u8]) -> Result<Fields, SaveReadError> {
    if UserLayout::detect(plain)? != UserLayout::Pc30001 {
        return Err(invalid("a PC 3-series user save is required"));
    }
    verify_user_checksum(plain)?;
    let body = &plain[USER_CHECKSUM_BODY_START..USER_CHECKSUM_BODY_END];
    let mut tags = [None; TAGS.len()];
    for (position, raw) in body.windows(4).enumerate() {
        let tag = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
        let index = match tag {
            0xd0b555fa => 0,
            0x85c4fdb4 => 1,
            0x62918096 => 2,
            0x36f6c11e => 3,
            _ => continue,
        };
        if tags[index].replace(position).is_some() {
            return Err(invalid("duplicate field tag"));
        }
    }
    let scalar = |index: usize, width: usize| -> Result<usize, SaveReadError> {
        let tag = tags[index].ok_or_else(|| invalid("missing cumulative boon field"))?;
        if u32::from_le_bytes(word(body, tag + 4)?) as usize != width
            || tag + 8 + width > body.len()
        {
            return Err(invalid("malformed cumulative boon field"));
        }
        Ok(tag + 8)
    };
    let count_a = scalar(0, 4)?;
    let flag = scalar(1, 1)?;
    let count_b = scalar(2, 4)?;
    let scalar_ranges = [
        (count_a - 8, count_a + 4),
        (flag - 8, flag + 1),
        (count_b - 8, count_b + 4),
    ];
    for (index, &(start, end)) in scalar_ranges.iter().enumerate() {
        if scalar_ranges[..index]
            .iter()
            .any(|&(other_start, other_end)| start < other_end && other_start < end)
        {
            return Err(invalid("overlapping cumulative boon fields"));
        }
    }
    let stat = tags[3]
        .map(|tag| {
            let byte_len = STAT_COUNT * 8;
            if u32::from_le_bytes(word(body, tag + 4)?) as usize != byte_len + 4
                || u32::from_le_bytes(word(body, tag + 8)?) as usize != STAT_COUNT
                || tag + 12 + byte_len > body.len()
                || scalar_ranges
                    .iter()
                    .any(|&(start, end)| tag < end && start < tag + 12 + byte_len)
            {
                return Err(invalid("malformed or overlapping stat array"));
            }
            Ok(USER_CHECKSUM_BODY_START + tag + 12 + STAT_INDEX * 8)
        })
        .transpose()?;

    let held = ItemContainer::Held;
    let mut quantity = None;
    for (slot, record) in item_region(plain, held)?
        .as_chunks::<ITEM_RECORD_BYTES>()
        .0
        .iter()
        .enumerate()
    {
        if record[..2] != ITEM {
            continue;
        }
        let flags = u32::from_le_bytes(word(record, 0x18)?);
        if flags & 0x20_0000 == 0 || item_quantity(record).is_none() {
            return Err(invalid("unrecognized Blood Jade stack record"));
        }
        let at = UserLayout::Pc30001.item_start(held) + slot * ITEM_RECORD_BYTES + 4;
        if quantity.replace(at).is_some() {
            return Err(invalid("multiple held Blood Jade stacks"));
        }
    }
    Ok(Fields {
        quantity,
        count_a: USER_CHECKSUM_BODY_START + count_a,
        flag: USER_CHECKSUM_BODY_START + flag,
        count_b: USER_CHECKSUM_BODY_START + count_b,
        stat,
    })
}

impl Fields {
    fn snapshot(&self, plain: &[u8]) -> Result<Snapshot, SaveReadError> {
        let quantity = self
            .quantity
            .map(|at| word(plain, at).map(u32::from_le_bytes))
            .transpose()?;
        let [flag] = word(plain, self.flag)?;
        if quantity.is_some_and(|n| n > MAX_QUANTITY) || flag > 1 {
            return Err(invalid(
                "stack quantity or unlock flag outside its verified range",
            ));
        }
        Ok(Snapshot {
            quantity,
            count_a: u32::from_le_bytes(word(plain, self.count_a)?),
            unlocked: flag == 1,
            count_b: u32::from_le_bytes(word(plain, self.count_b)?),
            stat: self
                .stat
                .map(|at| word(plain, at).map(u64::from_le_bytes))
                .transpose()?,
        })
    }
}

pub fn snapshot(plain: &[u8]) -> Result<Snapshot, SaveReadError> {
    locate(plain)?.snapshot(plain)
}

impl Snapshot {
    pub fn replacement(self, edit: Edit) -> Result<Self, SaveReadError> {
        let mut next = self;
        match edit {
            Edit::Quantity(n) if n <= MAX_QUANTITY && self.quantity.is_some() => {
                next.quantity = Some(n)
            }
            Edit::Quantity(_) => {
                return Err(invalid(
                    "an existing Blood Jade stack and a quantity of 0–9999 are required",
                ))
            }
            Edit::CountA(n) => {
                next.count_a = n;
            }
            Edit::CountB(n) => next.count_b = n,
            Edit::Stat(n) if self.stat.is_some() => next.stat = Some(n),
            Edit::Stat(_) => return Err(invalid("the stat array is absent")),
        }
        next.unlocked |= next.count_a > 0;
        if self == next {
            return Err(invalid("nothing to change"));
        }
        Ok(next)
    }
}

pub(crate) fn apply(plain: &[u8], edit: Edit) -> Result<(Vec<u8>, (u32, u32)), SaveReadError> {
    let fields = locate(plain)?;
    let next = fields.snapshot(plain)?.replacement(edit)?;
    let mut edited = plain.to_vec();
    match edit {
        Edit::Quantity(value) => {
            let at = fields
                .quantity
                .ok_or_else(|| invalid("the held stack is absent"))?;
            edited[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        Edit::CountA(value) => {
            edited[fields.count_a..fields.count_a + 4].copy_from_slice(&value.to_le_bytes());
        }
        Edit::CountB(value) => {
            edited[fields.count_b..fields.count_b + 4].copy_from_slice(&value.to_le_bytes())
        }
        Edit::Stat(value) => {
            let at = fields
                .stat
                .ok_or_else(|| invalid("the stat array is absent"))?;
            edited[at..at + 8].copy_from_slice(&value.to_le_bytes());
        }
    }
    edited[fields.flag] = u8::from(next.unlocked);
    let checksum = patch_user_checksum(&mut edited)?;
    if snapshot(&edited)? != next {
        return Err(invalid("edited values failed readback"));
    }
    Ok((edited, checksum))
}
