//! Isolated PC 3.00.01 adapters for installed resources and user-save copies.
//! No reference to the PC 2.02 generator, runtime mutation engine or legality tables.
mod archive;
mod catalog;
pub mod combat;
pub mod equipment_rules;
mod wire;
pub use wire::compatibility_schema;
mod math;
pub mod resources;
pub mod scroll_engine;
pub use math::{Revision, ScrollMath, Selection, Stream};
pub use resources::Resources;

pub use archive::{archive_digest, is_exact_pinned_executable, verify_executable, EXE_SHA256};
pub use catalog::{
    effect_scope_mask, rule_presentation, Catalog, EffectValueParams, Locale, RulePresentation,
    EFFECT_SCOPE_ACCESSORY, EFFECT_SCOPE_ARMOR, EFFECT_SCOPE_MELEE, EFFECT_SCOPE_RANGED,
    EFFECT_SCOPE_SCROLL, EFFECT_SCOPE_SOUL_CORE,
};
pub type Result<T> = std::result::Result<T, String>;
pub const VERSION: &str = "3.0.1.0";

fn check(valid: bool, reason: &str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(format!("PC30001_INVALID_DATA: {reason}"))
    }
}
pub fn source_digest() -> String {
    archive::source_digest()
}

#[cfg(test)]
#[path = "../../../tools/pc30001_test_input.rs"]
mod pc30001_test_input;
