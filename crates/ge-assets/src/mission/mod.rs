//! Checked mission data adapters. Runtime selection belongs to ge-core;
//! residency, world registration and player initialization belong to the app.
pub mod common_shapes;
pub mod common_triggers;
mod levels;
pub mod map_runtime;
pub mod maps;
pub mod objectives;
pub mod startpoints;
pub mod trigger_scripts;
pub mod trigger_sequences;
pub mod trigger_usage;
mod triggers;
pub mod tutorial_hints;
pub mod world;

pub use levels::{Budget, LevelCatalog, RowLocations};
pub use triggers::{Budget as TriggerBudget, Locator as TriggerLocator};

pub const CATALOG_RESOURCE: u32 = 0x0109_0006;
pub const PRIMARY_SHEET: u32 = 0x1400_0011;
pub const SECONDARY_SHEET: u32 = 0x1400_003a;
/// Objectives spreadsheet resource read by the native objective loader.
pub const OBJECTIVE_RESOURCE: u32 = 0x0109_002f;
pub const OBJECTIVE_SHEET: u32 = 0x1400_0030;
/// Tutorial hint spreadsheet resource read by the native catalog loader.
pub const HINT_RESOURCE: u32 = 0x0109_0054;
pub const HINT_SHEET: u32 = 0x1400_004e;
