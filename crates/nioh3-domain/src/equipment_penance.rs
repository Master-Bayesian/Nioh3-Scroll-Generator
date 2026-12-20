use super::{
    draw, u16_at, u32_at, EquipmentGenerator, PlayerState, GENERATED_RECORD_BYTES, STORED_LEVEL_CAP,
};
use crate::rng::LcgStream;

/// Inputs to the public accessory deposit. The selected stone cycle can differ
/// from the current world in which the scoped affix generator reads its progress.
#[derive(Clone, Copy)]
pub struct PenanceDeposit {
    pub cycle: u8,
    pub stage: u8,
    pub ambient_seed: u32,
}

impl PenanceDeposit {
    pub fn max_stage(cycle: u8) -> Option<u8> {
        match cycle {
            2 => Some(5),
            3 => Some(7),
            4 => Some(9),
            5 => Some(99),
            _ => None,
        }
    }

    /// 0x218E388. An unsigned minimum follows the signed parameter arithmetic.
    fn rarity_chance(self, rarity: u8) -> Option<u32> {
        if rarity == 5 || (rarity == 4 && self.cycle <= 3) {
            return None;
        }
        let penalty = 20 * (3 - i32::from(rarity));
        let stage = i32::from(self.stage);
        let raw = match self.cycle {
            2 if stage >= 3 => 100 - penalty,
            2 | 4 => 80 + 10 * stage - penalty,
            3 => 100 + 10 * stage - penalty,
            5 => 100,
            _ => return None,
        };
        Some((raw as u32).min(100))
    }

    /// 0x218E2B4. The selected cycle and the current character's reinforcement
    /// limit are separate inputs. Rolls above 100 can award a second level.
    fn plus_chance(self, plus: u16) -> Option<u32> {
        let (cap, base) = match self.cycle {
            2 | 5 => (15, 100),
            3 => (30, 200),
            4 => (45, 300),
            _ => return None,
        };
        if plus >= cap {
            return None;
        }
        let stage = i32::from(self.stage);
        let chance = base + 20 * stage - 10 * i32::from(plus);
        Some(chance.clamp((10 * (stage + 1)).min(200), 200) as u32)
    }

    /// Resolve the ambient draws once in native order. The item lottery starts
    /// over from the old stored item seed independently of these draws.
    pub fn return_header(
        self,
        before: &[u8; GENERATED_RECORD_BYTES],
        access: u8,
    ) -> Option<(u8, u16, u16)> {
        if self.stage > Self::max_stage(self.cycle)? || self.cycle > access {
            return None;
        }
        let max_plus = *[0, 5, 15, 30, 45, 120].get(usize::from(access))?;
        let mut rng = LcgStream::new(self.ambient_seed);
        let extra_level = if draw(&mut rng, 100) < u32::from(self.stage) {
            10
        } else {
            0
        };
        let floor = [0, 0, 160, 170, 180, 200][usize::from(self.cycle)] + extra_level;
        let old_level = if u32_at(before, 0x18) & 0x20_0000 == 0 {
            u16_at(before, 6).min(STORED_LEVEL_CAP)
        } else {
            0
        };
        let level = old_level.max(floor);
        let original = before[0x30];
        let mut plus = u16_at(before, 10).min(max_plus);
        if original >= 3 {
            plus = plus.max(match self.cycle {
                3 => 5,
                4 => 15,
                _ => 0,
            });
            if let Some(chance) = self.plus_chance(plus) {
                let first = draw(&mut rng, 100) < chance;
                let second = chance > 100 && draw(&mut rng, 100) < chance - 100;
                plus += u16::from(first) + u16::from(second);
            }
        }
        let rarity = match self.rarity_chance(original) {
            Some(chance) if draw(&mut rng, 100) < chance => {
                if self.cycle <= 3 {
                    4
                } else {
                    5
                }
            }
            _ => original,
        };
        Some((rarity, level, plus))
    }

    pub fn append_return(
        self,
        generator: &EquipmentGenerator<'_>,
        player: PlayerState,
        access: u8,
        before: &[u8; GENERATED_RECORD_BYTES],
    ) -> Option<[u8; GENERATED_RECORD_BYTES]> {
        let (rarity, level, plus) = self.return_header(before, access)?;
        generator
            .prepare(u16_at(before, 0), rarity, player)
            .ok()?
            .stone_append(before, level, plus)
    }
}
