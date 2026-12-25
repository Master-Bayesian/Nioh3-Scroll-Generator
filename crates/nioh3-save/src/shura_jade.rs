//! Shura Blood Jade fields in a validated PC 3-series user-save body.
use crate::character::{item_quantity, item_region, ItemContainer, ITEM_RECORD_BYTES};
use crate::codec::{
    patch_user_checksum, verify_user_checksum, USER_CHECKSUM_BODY_END, USER_CHECKSUM_BODY_START,
    USER_CHECKSUM_VALUE_OFFSET,
};
use crate::user_layout::PC30101_REVISION;
use crate::{SaveReadError, UserLayout};
use nioh3_domain::shura_jade::{Balances, HELD_CAP as MAX_QUANTITY};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const ITEM: [u8; 2] = 0x6a7fu16.to_le_bytes();
const MAX_CUMULATIVE: u32 = 9999;
const SPEND_LEDGER_TAG: u32 = 0xfb55_cef0;
const SPEND_ENTRY_TAGS: [u32; 3] = [0x388f_86a2, 0x1274_ac5c, 0xc848_2764];
const SPEND_ENTRY_BYTES: usize = 36;
const SPEND_ENTRY_LIMIT: usize = 10;
const BOON_KEYS: [u32; 6] = [0x67f9, 0x5f35, 0x0360, 0xfd37, 0x3b1e, 0x59e5];
const STAT_COUNT: usize = 0x384;
const STAT_INDEX: usize = 0x330;
const MERCHANT_SPENT_TAG: u32 = 0x23f0_34b1;
const TAGS: [u32; 4] = [0xd0b555fa, 0x85c4fdb4, 0x62918096, 0x36f6c11e];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edit {
    Quantity(u32),
    CountA(u32),
    CountB(u32),
    Stat(u64),
    Gain(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub quantity: Option<u32>,
    pub count_a: u32,
    pub notification_pending: Option<bool>,
    pub paid: Option<u64>,
    pub merchant_spent: u32,
    pub count_b: u32,
    pub stat: Option<u64>,
}

struct Fields {
    quantity: Option<usize>,
    count_a: usize,
    flag: Option<usize>,
    paid: Option<u64>,
    ledger_range: Option<(usize, usize)>,
    merchant_spent: Option<usize>,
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

// The DLC2 ledger is a counted TLV ending exactly at the budget TLV.
fn read_spend_ledger(body: &[u8], at: usize, budget_tag: usize) -> Result<u64, SaveReadError> {
    let width = u32::from_le_bytes(word(body, at + 4)?) as usize;
    let count = u32::from_le_bytes(word(body, at + 8)?) as usize;
    if count != SPEND_ENTRY_LIMIT
        || width != 4 + count * SPEND_ENTRY_BYTES
        || at + 8 + width != budget_tag
    {
        return Err(invalid("invalid War Realm Boon spend ledger framing"));
    }
    let mut seen = BTreeSet::new();
    let mut paid = 0u64;
    for row in body[at + 12..budget_tag].as_chunks::<SPEND_ENTRY_BYTES>().0 {
        let mut values = [0; 3];
        for (index, tag) in SPEND_ENTRY_TAGS.into_iter().enumerate() {
            let offset = index * 12;
            if u32::from_le_bytes(word(row, offset)?) != tag
                || u32::from_le_bytes(word(row, offset + 4)?) != 4
            {
                return Err(invalid("invalid War Realm Boon spend ledger entry"));
            }
            values[index] = u32::from_le_bytes(word(row, offset + 8)?);
        }
        let [key, level, amount] = values;
        if key == 0 && level == 0 && amount == 0 {
            continue; // Unused serialized slots.
        }
        if !BOON_KEYS.contains(&key) || !seen.insert(key) {
            return Err(invalid("unknown or duplicate War Realm Boon key"));
        }
        paid = paid
            .checked_add(u64::from(amount))
            .ok_or_else(|| invalid("War Realm Boon spend subtotal exceeds the verified bounds"))?;
    }
    if seen.len() != BOON_KEYS.len() {
        return Err(invalid("War Realm Boon spend ledger is incomplete"));
    }
    Ok(paid)
}

fn locate(plain: &[u8]) -> Result<Fields, SaveReadError> {
    let layout = UserLayout::detect(plain)?;
    if layout != UserLayout::Pc30001 {
        return Err(invalid("a PC 3-series user save is required"));
    }
    let revision = u32::from_le_bytes(word(plain, 8)?);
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
    let flag = scalar(1, 1).ok();
    let count_b = scalar(2, 4)?;
    let merchant_spent = if revision == PC30101_REVISION {
        let tag = count_b + 4;
        if u32::from_le_bytes(word(body, tag)?) != MERCHANT_SPENT_TAG {
            return Err(invalid("missing cumulative boon field"));
        }
        if u32::from_le_bytes(word(body, tag + 4)?) as usize != 4 || tag + 12 > body.len() {
            return Err(invalid("malformed cumulative boon field"));
        }
        Some(tag + 8)
    } else {
        None
    };
    let budget_tag = count_a - 8;
    let ledger_tag = budget_tag
        .checked_sub(12 + SPEND_ENTRY_LIMIT * SPEND_ENTRY_BYTES)
        .filter(|&at| word(body, at).is_ok_and(|raw| u32::from_le_bytes(raw) == SPEND_LEDGER_TAG));
    let paid = ledger_tag.and_then(|at| read_spend_ledger(body, at, budget_tag).ok());
    let mut scalar_ranges = vec![(count_a - 8, count_a + 4), (count_b - 8, count_b + 4)];
    if let Some(flag) = flag {
        scalar_ranges.push((flag - 8, flag + 1));
    }
    if let Some(merchant_spent) = merchant_spent {
        scalar_ranges.push((merchant_spent - 8, merchant_spent + 4));
    }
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
                || ledger_tag.is_some_and(|at| tag < budget_tag && at < tag + 12 + byte_len)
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
        let at = layout.item_start(held) + slot * ITEM_RECORD_BYTES + 4;
        if quantity.replace(at).is_some() {
            return Err(invalid("multiple held Blood Jade stacks"));
        }
    }
    Ok(Fields {
        quantity,
        count_a: USER_CHECKSUM_BODY_START + count_a,
        flag: flag.map(|at| USER_CHECKSUM_BODY_START + at),
        paid,
        ledger_range: ledger_tag.map(|at| {
            (
                USER_CHECKSUM_BODY_START + at,
                USER_CHECKSUM_BODY_START + budget_tag,
            )
        }),
        merchant_spent: merchant_spent.map(|at| USER_CHECKSUM_BODY_START + at),
        count_b: USER_CHECKSUM_BODY_START + count_b,
        stat,
    })
}

impl Fields {
    fn gain_ranges(&self, flag_changes: bool) -> Result<Vec<(usize, usize)>, SaveReadError> {
        let quantity = self
            .quantity
            .ok_or_else(|| invalid("the held stack is absent"))?;
        let stat = self
            .stat
            .ok_or_else(|| invalid("the stat array is absent"))?;
        let flag = self
            .flag
            .ok_or_else(|| invalid("the notification field is absent"))?;
        let mut ranges = vec![
            (quantity, quantity + 4),
            (self.count_a, self.count_a + 4),
            (self.count_b, self.count_b + 4),
            (stat, stat + 8),
            (flag, flag + 1),
            (USER_CHECKSUM_VALUE_OFFSET, USER_CHECKSUM_VALUE_OFFSET + 4),
        ];
        // The ledger, merchant spend counter, and an already-set notification are read-only.
        // Check their separation from targets before allowing any byte changes.
        if self.ledger_range.is_some_and(|(ledger_start, ledger_end)| {
            ranges
                .iter()
                .any(|&(start, end)| start < ledger_end && ledger_start < end)
        }) {
            return Err(invalid("gain target overlaps the read-only spend ledger"));
        }
        if self.merchant_spent.is_some_and(|at| {
            let (ms_start, ms_end) = (at - 8, at + 4);
            ranges
                .iter()
                .any(|&(start, end)| start < ms_end && ms_start < end)
        }) {
            return Err(invalid(
                "gain target overlaps the read-only merchant spend field",
            ));
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(invalid("overlapping gain fields"));
        }
        if !flag_changes {
            ranges.retain(|&(start, _)| start != flag);
        }
        Ok(ranges)
    }

    fn snapshot(&self, plain: &[u8]) -> Result<Snapshot, SaveReadError> {
        let quantity = self
            .quantity
            .map(|at| word(plain, at).map(u32::from_le_bytes))
            .transpose()?;
        let notification_pending = self.flag.and_then(|at| match plain.get(at) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        });
        if quantity.is_some_and(|n| n > MAX_QUANTITY) {
            return Err(invalid("stack quantity outside its verified range"));
        }
        let merchant_spent = self
            .merchant_spent
            .map(|at| word(plain, at).map(u32::from_le_bytes))
            .transpose()?
            .unwrap_or(0);
        Ok(Snapshot {
            quantity,
            count_a: u32::from_le_bytes(word(plain, self.count_a)?),
            notification_pending,
            paid: self.paid,
            merchant_spent,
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
                let paid = self
                    .paid
                    .ok_or_else(|| invalid("War Realm Boon spend ledger unavailable"))?;
                let total_spent = paid
                    .checked_add(u64::from(self.merchant_spent))
                    .ok_or_else(|| invalid("War Realm Boon spend subtotal exceeds bounds"))?;
                if u64::from(n) < total_spent {
                    return Err(invalid("War Realm Boon budget is below the amount spent"));
                }
                next.count_a = n;
            }
            Edit::CountB(n) if n <= MAX_CUMULATIVE => next.count_b = n,
            Edit::CountB(_) => return Err(invalid("cumulative acquisition exceeds 9999")),
            Edit::Stat(n) if self.stat.is_some() => next.stat = Some(n),
            Edit::Stat(_) => return Err(invalid("the stat array is absent")),
            Edit::Gain(delta) => {
                let gain = Balances {
                    quantity: self.quantity,
                    count_a: self.count_a,
                    paid: self.paid,
                    merchant_spent: self.merchant_spent,
                    count_b: self.count_b,
                    stat: self.stat,
                    notification_pending: self.notification_pending,
                }
                .gain(delta)
                .map_err(SaveReadError::ShuraJadeGain)?;
                next.quantity = Some(gain.quantity);
                next.count_a = gain.count_a;
                next.count_b = gain.count_b;
                next.stat = Some(gain.stat);
                next.notification_pending = Some(true);
            }
        }
        if self == next {
            return Err(invalid("nothing to change"));
        }
        Ok(next)
    }
}

pub(crate) fn apply(plain: &[u8], edit: Edit) -> Result<(Vec<u8>, (u32, u32)), SaveReadError> {
    let fields = locate(plain)?;
    let before = fields.snapshot(plain)?;
    let next = before.replacement(edit)?;
    let mut edited = plain.to_vec();
    let mut gain_ranges = None;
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
        Edit::Gain(_) => {
            let mut writes = vec![
                (
                    fields
                        .quantity
                        .ok_or_else(|| invalid("the held stack is absent"))?,
                    next.quantity
                        .ok_or_else(|| invalid("planned quantity is absent"))?
                        .to_le_bytes()
                        .to_vec(),
                ),
                (fields.count_a, next.count_a.to_le_bytes().to_vec()),
                (fields.count_b, next.count_b.to_le_bytes().to_vec()),
                (
                    fields
                        .stat
                        .ok_or_else(|| invalid("the stat array is absent"))?,
                    next.stat
                        .ok_or_else(|| invalid("planned stat is absent"))?
                        .to_le_bytes()
                        .to_vec(),
                ),
            ];
            let flag = fields
                .flag
                .ok_or_else(|| invalid("the notification field is absent"))?;
            let flag_changes = before.notification_pending == Some(false);
            let ranges = fields.gain_ranges(flag_changes)?;
            if flag_changes {
                writes.push((flag, vec![1]));
            }
            for (at, bytes) in writes {
                edited[at..at + bytes.len()].copy_from_slice(&bytes);
            }
            gain_ranges = Some(ranges);
        }
    }
    let checksum = patch_user_checksum(&mut edited)?;
    if let Some(ranges) = gain_ranges {
        let mut end = 0;
        for (next_start, next_end) in ranges.into_iter().chain([(plain.len(), plain.len())]) {
            if plain[end..next_start] != edited[end..next_start] {
                return Err(invalid("non-target save bytes changed"));
            }
            end = next_end;
        }
    }
    if snapshot(&edited)? != next {
        return Err(invalid("edited values failed readback"));
    }
    Ok((edited, checksum))
}

#[test]
fn gain_targets_cannot_intersect_the_read_only_ledger() {
    let base = USER_CHECKSUM_BODY_START;
    let targets = [
        (base + 4, 4),
        (base + 12, 4),
        (base + 20, 4),
        (base + 28, 8),
        (base + 40, 1),
    ];
    let mut fields = Fields {
        quantity: Some(targets[0].0),
        count_a: targets[1].0,
        count_b: targets[2].0,
        stat: Some(targets[3].0),
        flag: Some(targets[4].0),
        paid: Some(0),
        ledger_range: None,
        merchant_spent: None,
    };
    for (start, width) in targets {
        let end = start + width;
        for ledger in [(start - 1, start + 1), (end - 1, end + 1)] {
            fields.ledger_range = Some(ledger);
            for flag_changes in [false, true] {
                assert!(fields.gain_ranges(flag_changes).is_err(), "{ledger:?}");
            }
        }
    }
    fields.ledger_range = Some((base + 8, base + 12));
    assert!(fields.gain_ranges(false).is_ok());
}

#[cfg(test)]
#[test]
#[ignore = "requires a local already-decoded DLC2 save"]
fn staged_shura_jade_gain_in_memory() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var("NIOH3_SHURA_JADE_PLAINTEXT")?;
    let set = std::env::var("NIOH3_SHURA_JADE_FIXTURE_SET")?;
    let original = std::fs::read(&path)?;
    let (edited, _) = apply(&original, Edit::Gain(7))?;
    assert_eq!(std::fs::read(&path)?, original);
    let actual = snapshot(&edited)?;
    let expected = match set.as_str() {
        "1" => (Some(127), 247, 247, Some(247), Some(110)),
        "2" => (Some(61), 231, 231, Some(231), Some(150)),
        _ => return Err("unknown fixture set".into()),
    };
    assert_eq!(
        (
            actual.quantity,
            actual.count_a,
            actual.count_b,
            actual.stat,
            actual.paid
        ),
        expected
    );
    assert_eq!(actual.notification_pending, Some(true));
    let tier = nioh3_domain::shura_jade::THRESHOLDS.partition_point(|&n| n <= actual.count_b);
    assert_eq!(tier, 22);
    if set == "2" {
        assert_eq!(
            actual.paid.map(|paid| u64::from(actual.count_a) - paid),
            Some(81)
        );
        assert_eq!((3 * tier.div_ceil(2), 3 * (tier / 2)), (33, 33));
    }
    Ok(())
}
