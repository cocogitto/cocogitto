//! Core types shared by Cocogitto crates.
//!
//! This crate holds the types that multiple Cocogitto crates need to agree on:
//! the [`Tag`] version tag, the [`Increment`] version bump kind, the [`TagError`]
//! error type and the lazily loaded [`SETTINGS`] of the current repository.

mod error;
mod settings;
mod tag;
mod version;

pub use error::TagError;
pub use settings::SETTINGS;
pub use tag::Tag;
pub use version::Increment;
