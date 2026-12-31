//! Pure, read-only numerical kernels for the PC 3.1.1.0 optimizer.
//! The caller owns the version and save gates. This module never writes a save.
pub mod action;
pub mod contact;
pub mod direct;
pub mod equipment;
pub mod groups;
pub mod hit;
pub mod item;
pub mod profile;
pub mod tables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    UnknownItem,
    Unsupported,
    Growth,
    Range,
    Layout,
    Eligibility,
    Conflict,
    Budget,
    Cancelled,
    Infeasible,
}
pub type Result<T> = std::result::Result<T, Issue>;
pub mod series;
pub mod vitals;
pub mod water;

mod cert;
mod curves;
mod dominance;
mod packets;
mod partition;
mod parts;
pub mod rank;
pub mod search;
pub mod solver;
