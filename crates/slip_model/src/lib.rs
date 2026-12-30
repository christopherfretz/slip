//! Slip's data model and on-disk formats (`spec/model.md`).
//!
//! Everything the phases exchange is defined here: file and observer
//! identity, entity keys, ranges, edits, facts, shards, plans and reports,
//! with their versioned binary encoding and JSON rendering. This crate
//! depends on nothing (not on Kiln, not on I/O policy), so that reduce,
//! apply and verify can be tested with hand-written inputs and
//! re-implemented from the specification.

#![forbid(unsafe_code)]

pub mod agreement;
pub mod container;
pub mod declared;
pub mod designator;
pub mod differing;
mod digest;
pub mod digests;
pub mod edits;
pub mod editset;
pub mod formats;
pub mod fresh_name;
pub mod hash;
pub mod image;
pub mod json;
pub mod keys;
pub mod landings;
pub mod migrate;
pub mod migrate_survey;
pub mod names;
pub mod outcome_digest;
pub mod overlay;
pub mod owned_lists;
pub mod ownership;
mod plan;
pub mod refused_unit;
pub mod relaxed;
pub mod result;
mod run;
mod shard;
pub mod spelling_answers;
pub mod spellings;
pub mod text_escape;
pub mod token_homes;
pub mod token_use;
pub mod transform;
pub mod transform_run;
pub mod uncovered;
pub mod unit_ref;
pub mod verdict;
pub mod watched;
pub mod wire;

pub use agreement::{Binding, ExistingUse, RebuiltUse, RuleUse};
pub use digest::Digest;
pub use edits::{Claim, Edits, Piece, Place};
pub use editset::EditSet;
pub use image::ImageObject;
pub use migrate::{BasisRoot, Consulted, Facts};
pub use overlay::Overlay;
pub use owned_lists::{OwnedList, OwnedLists};
pub use ownership::OwnershipList;
pub use plan::{
    Command, Configuration, EnvVar, Excluded, FileRef, Language, Observer, Origin, Plan, Reason,
};
pub use result::TransformResult;
pub use run::{End, Job, Run, RunRecord, VerifyWork};
pub use shard::{
    Counter, DiagnosticPoint, Found, FoundPlace, LineEdits, MadeBy, MigrationDiagnostic, Outcome,
    Phase, Shard, Status,
};
pub use spellings::Spellings;
pub use token_homes::{EntryHomes, TokenHomes};
pub use token_use::TokenUse;
pub use transform::Transform;
pub use transform_run::TransformRun;
pub use watched::WatchedRows;
