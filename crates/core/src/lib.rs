//! Everything that can be decided without asking Windows, so all of it can be tested.
pub mod batch;
pub mod config;
pub mod edit;
pub mod entry;
pub mod filter;
pub mod fmt;
pub mod history;
pub mod path;
pub mod select;
pub mod sort;
pub mod text;

pub use entry::Entry;
