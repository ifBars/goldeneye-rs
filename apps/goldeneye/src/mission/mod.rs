//! Retained mission resources and host loading adapters. Catalog selection is
//! pure core state; this module never equates resource reads with a ready world.
pub(crate) mod arena;
pub mod cli;
mod context;
pub mod floors;
mod metadata;
mod player;
pub(crate) mod props;
mod registration;
mod residency;
pub(crate) mod resource;
pub(crate) mod solids;
mod spawn;
pub(crate) mod world;

pub use context::MissionContext;

#[cfg(test)]
#[path = "tests/fixtures.rs"]
pub(crate) mod fixtures;
