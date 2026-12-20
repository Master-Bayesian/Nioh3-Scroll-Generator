//! Shared PC 3-series Shura Blood Jade gain rules.
use std::fmt;

include!(concat!(env!("OUT_DIR"), "/shura_jade_rules.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balances {
    pub quantity: Option<u32>,
    pub count_a: u32,
    pub count_b: u32,
    pub stat: Option<u64>,
    pub paid: Option<u64>,
    pub notification_pending: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gain {
    pub quantity: u32,
    pub count_a: u32,
    pub count_b: u32,
    pub stat: u64,
    pub previous_notification: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GainError {
    DeltaInvalid,
    StackAbsent,
    LedgerUnavailable,
    BudgetUnderflow,
    StatUnavailable,
    NotificationUnavailable,
    HeldCapacity {
        holding: u32,
        cap: u32,
        max_gain: u32,
    },
    Overflow,
}

impl GainError {
    pub fn code(self) -> &'static str {
        match self {
            Self::DeltaInvalid => "JADE_GAIN_DELTA_INVALID",
            Self::StackAbsent => "JADE_STACK_ABSENT",
            Self::LedgerUnavailable => "JADE_LEDGER_UNAVAILABLE",
            Self::BudgetUnderflow => "JADE_BUDGET_UNDERFLOW",
            Self::StatUnavailable => "JADE_STAT_UNAVAILABLE",
            Self::NotificationUnavailable => "JADE_NOTIFICATION_UNAVAILABLE",
            Self::HeldCapacity { .. } => "JADE_HELD_CAPACITY",
            Self::Overflow => "JADE_OVERFLOW",
        }
    }
}

impl fmt::Display for GainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeltaInvalid => write!(f, "Gain must be between {MIN_DELTA} and {MAX_DELTA}"),
            Self::StackAbsent => f.write_str("Acquire one Shura Blood Jade in-game first"),
            Self::LedgerUnavailable => f.write_str("War Realm Boon spend ledger unavailable"),
            Self::BudgetUnderflow => f.write_str("War Realm Boon budget is below the amount spent"),
            Self::StatUnavailable => f.write_str("Acquisition statistic unavailable"),
            Self::NotificationUnavailable => f.write_str("Notification status unavailable"),
            Self::HeldCapacity {
                holding,
                cap,
                max_gain,
            } => {
                write!(f, "Holding {holding}, cap {cap}, max_gain {max_gain}")
            }
            Self::Overflow => f.write_str("A Blood Jade balance would exceed its supported range"),
        }
    }
}

impl std::error::Error for GainError {}

impl Balances {
    pub fn gain(self, delta: u32) -> Result<Gain, GainError> {
        if !(MIN_DELTA..=MAX_DELTA).contains(&delta) {
            return Err(GainError::DeltaInvalid);
        }
        let quantity = self.quantity.ok_or(GainError::StackAbsent)?;
        let paid = self.paid.ok_or(GainError::LedgerUnavailable)?;
        if u64::from(self.count_a) < paid {
            return Err(GainError::BudgetUnderflow);
        }
        let stat = self.stat.ok_or(GainError::StatUnavailable)?;
        let previous_notification = self
            .notification_pending
            .ok_or(GainError::NotificationUnavailable)?;
        let quantity_after = quantity
            .checked_add(delta)
            .filter(|&after| after <= HELD_CAP)
            .ok_or(GainError::HeldCapacity {
                holding: quantity,
                cap: HELD_CAP,
                max_gain: HELD_CAP.saturating_sub(quantity),
            })?;
        let count_a = self
            .count_a
            .checked_add(delta)
            .filter(|&after| u64::from(after) - paid <= u64::from(AVAILABLE_CAP))
            .ok_or(GainError::Overflow)?;
        Ok(Gain {
            quantity: quantity_after,
            count_a,
            count_b: self.count_b.checked_add(delta).ok_or(GainError::Overflow)?,
            stat: stat
                .checked_add(u64::from(delta))
                .ok_or(GainError::Overflow)?,
            previous_notification,
        })
    }
}
