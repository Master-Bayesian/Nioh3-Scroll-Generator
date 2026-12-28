//! Protected save/runtime role host for the Nioh 3 backend migration.
//!
//! This crate owns the protected-worker *process*: the shipped stdio framing,
//! the versioned `protected-request`/`protected-response` contract, the
//! role-prefixed dispatch and the single-owner protected job machine behind the
//! shipped `ProtectedJobs`. It is the Rust counterpart of
//! `nioh3_scroll_editor/protected_worker.py` plus the two application facades
//! (`save_application.SaveApplication`, `runtime_application.RuntimeApplication`)
//! built on the ported `nioh3-save` and `nioh3-runtime` crates.
//!
//! Boundaries kept from the shipped host:
//!
//! - EOF never discards in-flight write ownership. The read loop stops, the
//!   protected job is cancelled and joined, and only then is the runtime role
//!   allowed to restore; a broken pipe is not permission to abandon a hook.
//! - The killable read-only search worker stays a separate process. Nothing in
//!   this crate serves `offline_search` methods, and no search route is exposed
//!   through the protected contract.
//! - No renderer bytes and no reconstructed records cross the wire: the save
//!   side consumes the typed candidate transfer, and the request that installs
//!   carries the finalized record pair the search side produced.

pub mod app;
pub mod catalog;
pub mod compatibility;
pub mod composition;
pub mod contract;
#[cfg(any(windows, test))]
mod encounter;
mod equipment_batch;
pub mod equipment_rules;
pub mod equipment_seeds;
pub mod error;
mod forecast_targets;
pub mod grace_capture;
pub mod host;
pub mod item_kinds;
pub mod jobs;
mod loadout;
pub mod maps;
pub mod oracle;
mod pc30001;
mod player_receipts;
mod player_resources;
mod prestige;
pub mod runtime_app;
pub mod runtime_backup;
pub mod save_app;
pub mod scan;
#[cfg(feature = "test-fake")]
pub mod scan_bench_api;
pub mod scroll_completion;
pub mod scroll_route;
mod shura_jade;
mod title_progress;

pub use app::{FinalizePlan, FinalizeStep, JobContext, Role, RoleApplication};
pub use contract::Contract;
pub use error::HostError;
pub use host::{serve, serve_with_plan, serve_with_plan_and_degraded_poll};
pub use jobs::ProtectedJobs;
pub use runtime_app::RuntimeApplication;
pub use save_app::SaveApplication;

#[cfg(test)]
#[path = "../../../tools/pc30001_test_input.rs"]
mod pc30001_test_input;

fn equipment_unlock_preview(
    counts: &nioh3_save::character::equipment_unlock::UnlockCounts,
) -> serde_json::Value {
    let mut preview = serde_json::json!(counts);
    preview["storehouse_status"] = serde_json::json!(if counts.storehouse_verified {
        "verified"
    } else {
        "layout_unverified"
    });
    preview
}
