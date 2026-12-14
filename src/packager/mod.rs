//! Amazon KFX Binary Packager
//!
//! Assembles `BookIR` into KFX entity records (Metadata, DocumentData, Storylines, Content, Resources)
//! and serializes them into a valid `.kfx` container file.

pub(crate) mod accumulator;
pub mod core;
pub mod error;
pub(crate) mod locators;
pub(crate) mod metadata;
pub(crate) mod navigation;
pub(crate) mod resources;
pub(crate) mod storylines;
pub mod styles;
pub mod symbols;
pub(crate) mod types;

#[cfg(test)]
mod tests;

pub use accumulator::*;
pub use core::*;
pub use error::*;
pub use styles::*;
pub use symbols::*;
pub use types::*;
