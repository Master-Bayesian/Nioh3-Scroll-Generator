//! Standard-library-only Nioh 3 domain semantics.
//!
//! Offline enemy generation with exact numerical replay. Resource loading and
//! transport remain outside this crate; the production backend is not switched.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]
pub mod auxiliary;
pub mod context;
pub mod effect;
pub mod enemy;
pub mod equipment;
mod equipment_constraints;
pub mod equipment_generation;
#[path = "grace-seeker/mod.rs"]
pub mod grace_seeker;
pub mod install_materialize;
pub mod loadout;
pub mod preview;
pub mod r4_finalizer;
pub mod record;
pub mod rng;
pub mod roster;
pub mod scroll_completion;
pub mod sequence;
pub mod shura_jade;
pub mod wraith;
