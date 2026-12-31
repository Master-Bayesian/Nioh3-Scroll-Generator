//! Growth, reinforcement and attribute projection for equipped 232-byte rows.
//! Each table is read through the version-pinned installed game adapter.
use super::{Issue, Result};
use crate::{
    catalog::{long, word},
    equipment_rules::melee_family_index,
    Resources,
};
use std::collections::HashMap;

pub type Record = [u8; 232];
pub type Stats = [u32; 7];
type Item = [u8; 416];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coordinate {
    pub level: usize,
    pub plus: usize,
    pub tier: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weapon {
    pub family: u8,
    pub crucible: bool,
    pub enhanced: u16,
    pub impact: u8,
    pub familiarity: i32,
    pub raw_familiarity: u32,
    pub suppress_familiarity: bool,
    pub rarity: u8,
    pub mask: u32,
    pub token: u32,
    pub base: u32,
    pub extra: u32,
    pub granted: u32,
    pub intrinsic: u32,
    pub permitted: bool,
}
impl Weapon {
    pub fn remask(self, extra: u32) -> Result<u32> {
        attack_with(self.base, extra).map(|(_, v)| v)
    }
    /// Synthetic bare-handed weapon representation for pure bare-handed (`0x3C2E`, families 16..=17).
    /// Native Unicorn verification confirms blunt impact channel `2` (`0.8x` on `hit.impact == 1`)
    /// and suppressed Familiarity Damage Bonus (`0x8A17 == 0`) when the active weapon slot is empty.
    pub const fn bare_handed(family: u8, base: u32) -> Self {
        Self {
            family,
            crucible: false,
            enhanced: 0,
            impact: 2,
            familiarity: 0,
            raw_familiarity: 0,
            suppress_familiarity: true,
            rarity: 0,
            mask: 0,
            token: 0x3c2e,
            base,
            extra: 0,
            granted: 0,
            intrinsic: base,
            permitted: true,
        }
    }
}

fn attack_with(base: u32, extra: u32) -> Result<(u32, u32)> {
    let grant = attenuate(base, extra)?;
    let value = base.checked_add(grant).ok_or(Issue::Range)?;
    if value > 16_777_216 {
        return Err(Issue::Range);
    }
    Ok((grant, (value as f32) as u32))
}

/// The native helper adds the next shortened remainder only when it fits.
pub fn attenuate(base: u32, bonus: u32) -> Result<u32> {
    let mut grant = (base as f32) * 0.5;
    let step = (base as f32) * 0.1;
    if (bonus as f32) <= grant {
        return Ok(bonus);
    }
    let mut rest = bonus as f32 - grant;
    for _ in 0..256 {
        rest *= 0.8;
        if rest < 1.0 {
            return Ok(grant as u32);
        }
        if rest <= step {
            return Ok((grant + rest) as u32);
        }
        grant += step;
        rest -= step;
    }
    Err(Issue::Range)
}

pub struct Items<'a> {
    r: &'a Resources,
    ceiling: usize,
    offset: usize,
    curves: HashMap<u32, [u32; 4]>,
    points: Stats,
    attributes: Stats,
    subtype: HashMap<u16, &'a [u8; 84]>,
    grades: HashMap<u8, i32>,
}

impl<'a> Items<'a> {
    pub fn read(r: &'a Resources, stage: u8, stats: Stats) -> Result<Self> {
        let ceiling = match stage {
            0 | 1 => 5,
            2 => 15,
            3 => 30,
            4 => 100,
            5 => 120,
            _ => return Err(Issue::Unsupported),
        };
        let offset = r.param(0xaeac).map_err(|_| Issue::Growth)?;
        if !offset.is_finite() || !(0.0..=100.0).contains(&offset) {
            return Err(Issue::Growth);
        }
        let mut curves = HashMap::new();
        for row in r.equipment_category.rows() {
            let key = long(row, 0x18);
            if key != 0 {
                curves.insert(key, std::array::from_fn(|i| long(row, 0x28 + 4 * i)));
            }
        }
        let grades = r
            .rarity_roll
            .rows()
            .iter()
            .map(|row| (row[12], long(row, 20) as i32))
            .collect();
        let mut points = [0; 7];
        for (point, &x) in points.iter_mut().zip(&stats) {
            let row = r
                .challenge_control
                .row(x.clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            *point = u32::from(word(row, 0x1a));
        }
        let subtype = r
            .subtype
            .rows()
            .iter()
            .map(|row| (word(row, 12), row))
            .collect();
        Ok(Self {
            r,
            ceiling,
            offset: offset as usize,
            curves,
            points,
            attributes: stats,
            subtype,
            grades,
        })
    }
    fn price(&self, index: usize) -> Result<&[u8; 148]> {
        self.r.prices.row(index).map_err(|_| Issue::Growth)
    }
    /// Exact PC 3.1.1.0 bare-handed base attack (`0x3137B0 -> 0x3137CC`):
    /// `piece_rates[min(210, unarmed_level)].u16(0x22) + piece_rates[min(stage_ceiling + opt(0xAEAC), unarmed_upgrade)].u16(0x24)`.
    pub fn unarmed_base(&self, level: u32, upgrade: u32) -> Result<u32> {
        let lv = usize::try_from(level).unwrap_or(210).min(210);
        let up = usize::try_from(upgrade)
            .unwrap_or(self.ceiling + self.offset)
            .min(self.ceiling + self.offset);
        Ok(u32::from(word(self.price(lv)?, 0x22)) + u32::from(word(self.price(up)?, 0x24)))
    }
    pub fn get(&self, id: u16) -> Result<&'a Item> {
        self.r.item(id).map_err(|_| Issue::UnknownItem)
    }
    pub fn coordinate(&self, b: &Record, scroll: bool) -> Result<Coordinate> {
        let grade = b[0x30];
        let promotion = *self.grades.get(&grade).ok_or(Issue::Growth)?;
        let flags = long(b, 24);
        let xp = if scroll { 0 } else { long(b, 20) };
        let mut level = if flags & 0x200000 != 0 {
            0
        } else {
            i32::from(word(b, 6).min(200))
        };
        let curve = |key, k| -> Result<i32> {
            let value = self
                .r
                .bonus_value(key, k, u16::from(grade))
                .map_err(|_| Issue::Growth)?;
            if value.is_finite() && (0.0..=1_000_000.0).contains(&value) {
                Ok(value as i32)
            } else {
                Err(Issue::Growth)
            }
        };
        let mut tier = 0;
        for i in 0..5 {
            if xp >= (curve(0x3464, i)? as u32) * 100 {
                tier += 1;
            }
        }
        if tier > 0 {
            level += curve(0x78c4, tier - 1)?;
        }
        let mut plus = usize::from(word(b, 10)).min(self.ceiling);
        if grade == 5 && flags & 0x40000 == 0 {
            plus += self.offset;
        }
        let level = usize::try_from(level.checked_add(promotion).ok_or(Issue::Range)?)
            .map_err(|_| Issue::Range)?;
        Ok(Coordinate { level, plus, tier })
    }
    pub fn requirements(&self, b: &Record) -> Result<Stats> {
        let item = self.get(word(b, 0))?;
        let start = 0x18c + usize::from(b[0x30] >= 5 && long(item, 0x60) != 0x2d32);
        let price = word(
            self.price(usize::from(word(b, 10)).min(self.ceiling))?,
            0x62,
        );
        let count = b[0x31..0x33].iter().filter(|&&v| v == 1).count() as u32;
        let fee = if b[0x30] >= 3 {
            count * u32::from(price) / 2
        } else {
            0
        };
        Ok(std::array::from_fn(|j| {
            let value = u32::from(item[start + 2 * j]);
            if value == 0 {
                0
            } else {
                value + fee
            }
        }))
    }
    pub fn permitted(&self, b: &Record) -> Result<bool> {
        Ok(self
            .attributes
            .iter()
            .zip(self.requirements(b)?)
            .all(|(&actual, required)| actual >= required))
    }
    pub fn points(&self, token: u32, mask: u32) -> Result<u32> {
        let rates = self.curves.get(&token).ok_or(Issue::Growth)?;
        let mut points: [u32; 7] = std::array::from_fn(|i| {
            if mask & (1 << i) != 0 {
                self.points[i]
            } else {
                0
            }
        });
        points.sort_unstable_by(|a, b| b.cmp(a));
        let value: u64 = points[..3]
            .iter()
            .zip(&rates[..3])
            .map(|(&x, &y)| u64::from(x) * u64::from(y))
            .sum();
        u32::try_from(value / 100).map_err(|_| Issue::Range)
    }
    fn flat(&self, b: &Record, group: u16) -> Result<i32> {
        let mut total = 0i32;
        for pos in 0..7 {
            let off = 0x38 + 24 * pos;
            let raw = long(b, off);
            if raw == 0 || raw > 65535 {
                continue;
            }
            if self.r.effect(raw as u16).is_ok_and(|e| word(e, 2) == group) {
                total = total
                    .checked_add(long(b, off + 4) as i32)
                    .ok_or(Issue::Range)?;
            }
        }
        Ok(total)
    }
    fn grow(&self, c: Coordinate, lv: usize, up: usize, base: i64, slope: i64) -> Result<u32> {
        let scale = i64::from(word(self.price(c.level.min(210))?, lv))
            + i64::from(word(
                self.price(c.plus.min(self.ceiling + self.offset))?,
                up,
            ));
        // Native x64 signed division truncates toward zero.
        u32::try_from(base + (scale * slope) / 1000).map_err(|_| Issue::Range)
    }
    fn source(&self, b: &Record) -> Result<(&'a Item, &'a Item)> {
        let item = self.get(word(b, 0))?;
        let alias = word(item, 0x160);
        let base = if b[0x30] >= 4 && alias != 0 {
            self.r.item(alias).unwrap_or(item)
        } else {
            item
        };
        Ok((item, base))
    }

    pub fn weapon(&self, b: &Record, secondary: bool) -> Result<Weapon> {
        let (item, base) = self.source(b)?;
        if long(b, 24) & 0x40000 != 0 {
            return Err(Issue::Unsupported);
        }
        let family = melee_family_index(item).ok_or(Issue::UnknownItem)?;
        let token = long(item, 0x58);
        let rates = self.curves.get(&token).ok_or(Issue::Growth)?;
        let mask = if b[0x33] == 0 {
            rates[3]
        } else {
            u32::from(b[0x33])
        };
        let extra = self.points(token, mask)?;
        let alt = secondary && token != 0;
        let col = if alt { secondary_column(token)? } else { 0x1e };
        let start = (long(base, if alt { 0x14 } else { 0x10 }) as i32).max(0);
        let slope = (long(base, if alt { 0xd8 } else { 0xd4 }) as i32).max(0);
        let permitted = self.permitted(b)?;
        let flat = if permitted { self.flat(b, 0x8459)? } else { 0 };
        let coordinate = self.coordinate(b, false)?;
        let base = self.grow(
            coordinate,
            col,
            0x20,
            i64::from(start) + i64::from(flat),
            i64::from(slope),
        )?;
        let (granted, intrinsic) = attack_with(base, extra)?;
        let flags = long(b, 24);
        Ok(Weapon {
            family,
            crucible: flags & 0x100000 != 0,
            enhanced: word(b, 0x12),
            impact: item[0x19b],
            familiarity: coordinate.tier,
            raw_familiarity: long(b, 20),
            suppress_familiarity: flags & 0x800000 != 0,
            rarity: b[0x30],
            base,
            token,
            mask,
            extra,
            granted,
            intrinsic,
            permitted,
        })
    }
    // 03[216]+1c is the Yin spell key, not the item ID. Native 71FDDC
    // ranks matching sources independently of the attack calculated by A57B78.
    pub(super) fn yin_source(&self, b: &Record) -> Result<(u16, u32)> {
        let key = word(self.get(word(b, 0))?, 0x180);
        let row = *self.subtype.get(&key).ok_or(Issue::UnknownItem)?;
        let rarity = self
            .r
            .rarity_roll
            .rows()
            .iter()
            .find(|r| r[12] == b[0x30])
            .ok_or(Issue::Growth)?;
        let level = if long(b, 24) & 0x200000 != 0 {
            0
        } else {
            word(b, 6).min(200)
        };
        let plus = u32::from(word(b, 10)).min(self.ceiling as u32);
        let rank = u32::from(level)
            + u32::from(word(rarity, 24))
            + 10 * plus.min(99)
            + 3 * plus.saturating_sub(99);
        Ok((word(row, 0x1c), rank))
    }
    pub fn core(&self, b: &Record) -> Result<[u32; 2]> {
        let item = self.get(word(b, 0))?;
        let data = *self
            .subtype
            .get(&word(item, 0x180))
            .ok_or(Issue::UnknownItem)?;
        let c = self.coordinate(b, false)?;
        let amount = |i| {
            self.grow(
                c,
                i + 2,
                i + 4,
                i64::from(word(data, i)),
                i64::from(word(data, i + 2)),
            )
        };
        Ok([amount(0x34)?, amount(0x38)?])
    }
    pub fn scroll(&self, b: &Record) -> Result<[u32; 2]> {
        let item = self.get(word(b, 0))?;
        let c = self.coordinate(b, true)?;
        let attack = self.grow(
            c,
            0x3e,
            0x40,
            i64::from(long(item, 0x10) as i32),
            i64::from((long(item, 0xd4) as i32).max(0)),
        )?;
        let defense = self.grow(
            c,
            0x42,
            0x44,
            i64::from(long(item, 0x50) as i32),
            i64::from(long(item, 0xf8)),
        )?;
        Ok([attack.max(1) & 0xffff, defense.max(1)])
    }
    pub fn weight(&self, b: &Record) -> Result<u32> {
        let (_, base) = self.source(b)?;
        let rate = self.price(usize::from(word(b, 10)).min(self.ceiling))?;
        let count = b[0x31..0x33].iter().filter(|&&x| x == 2).count() as u32;
        let add = if b[0x30] >= 3 {
            u32::from(word(rate, 0x6a)) * count / 2
        } else {
            0
        };
        long(base, 0x98).checked_add(add).ok_or(Issue::Range)
    }
    /// Exact PC 3.1.1.0 armor toughness (`0x714744` -> `u32(source(b).1, 0xFC)` when bit 18 is clear).
    pub fn toughness(&self, b: &Record) -> Result<u32> {
        let (item, base) = self.source(b)?;
        if long(b, 24) & 0x40000 != 0 {
            return Err(Issue::Unsupported);
        }
        if item[0x182] != 3 {
            return Err(Issue::UnknownItem);
        }
        Ok(long(base, 0xfc))
    }
    pub fn core_requirements(&self, b: &Record) -> Result<[u32; 2]> {
        let item = self.get(word(b, 0))?;
        let data = *self
            .subtype
            .get(&word(item, 0x180))
            .ok_or(Issue::UnknownItem)?;
        Ok([u32::from(word(data, 0x4c)), u32::from(word(data, 0x4e))])
    }
    pub fn armor(&self, b: &Record) -> Result<u32> {
        let (item, base) = self.source(b)?;
        if long(b, 24) & 0x40000 != 0 {
            return Err(Issue::Unsupported);
        }
        if item[0x182] != 3 {
            return Err(Issue::UnknownItem);
        }
        // Native 0x316354 passes `permitted` into 0x714568 to gate local 0xDA05 lines.
        let mut extra = if self.permitted(b)? {
            i64::from(self.flat(b, 0xda05)?)
        } else {
            0
        };
        if b[0x30] >= 3 {
            let by = match long(base, 0x60) {
                0x2b2f => 4,
                0x403b => 2,
                _ => 0,
            };
            let row = self.price(usize::from(word(b, 10)).min(self.ceiling))?;
            for (kind, col) in [(1, 0x64), (2, 0x6c)] {
                let n = b[0x31..0x33].iter().filter(|&&x| x == kind).count() as i64;
                extra += n * i64::from(word(row, col + by)) / 2;
            }
        }
        self.grow(
            self.coordinate(b, false)?,
            0x26,
            0x28,
            i64::from(long(base, 0x50) as i32) + extra,
            i64::from(long(base, 0xf8) as i32),
        )
    }
}

fn secondary_column(token: u32) -> Result<usize> {
    Ok(match token {
        0x027c => 130,
        0x04e6 => 136,
        0x0d2f => 132,
        0x1302 => 144,
        0x17d6 => 134,
        0x1909 => 116,
        0x1c17 => 122,
        0x2552 => 142,
        0x2d3f => 124,
        0x33c9 => 146,
        0x5095 => 120,
        0x5455 => 140,
        0x5e1b => 128,
        0x5fff => 138,
        0x6e73 => 118,
        0x72b1 => 126,
        _ => return Err(Issue::Unsupported),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capped_bonus_is_not_a_flat_maximum() -> Result<()> {
        assert_eq!(attenuate(200, 100)?, 100);
        assert_eq!(attenuate(200, 101)?, 100);
        assert_eq!(attenuate(200, 124)?, 119);
        assert_eq!(attenuate(200, 150)?, 136);
        assert_eq!(attenuate(0, 500)?, 0);
        assert_eq!(secondary_column(0x5455)?, 140);
        assert_eq!(secondary_column(0xffff), Err(Issue::Unsupported));
        Ok(())
    }
}
