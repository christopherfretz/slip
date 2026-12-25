//! Host side of the transform universe: implements host calls over the
//! subject model and runs transforms (`spec/api.md`).

#![forbid(unsafe_code)]

pub mod driver;
mod effects;
pub mod fake;
pub mod host;
pub mod kiln_subject;
pub mod output;
pub mod resource;
#[cfg(feature = "testing")]
pub mod script_test;
pub mod shard;
pub mod subject;
pub mod syntax;
pub mod wire;
