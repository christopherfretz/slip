//! The transforms Slip implements in Rust: Level A of
//! `docs/design/01-transform-api.md` §6. The first is the native rename of
//! functions and variables (`spec/edits.md` §9; work package WP-071,
//! `spec/landed/edits/WP-071.md`).
//!
//! The rename reads the subject through four interfaces and nothing else
//! of the front end's tables (§9.7): `slip_digest::query::Keys` (key ids,
//! keys, rules), `slip_kiln::written` (the names of declarations and the
//! written references), `slip_kiln::ranges` (through `sites`) and
//! `slip_kiln::sites` (where a name token is written and why it cannot be
//! edited). The AST itself is read only where `docs/wp/WP-071.md` says:
//! the enclosing scopes of a candidate (§9.1), the declarations a scope
//! holds (`name_taken`), and what the conservative hooks look at
//! (`rename::families`, `followers`, `spec_members`), and, by
//! `docs/wp/WP-127.md`, a class's lookup table for what a
//! using-declaration names (`followers`) and the expression arena for
//! what an instantiation binds a dependent name to (`dependent`). Every
//! range in a
//! claim is an answer of `sites` for a span Kiln gave; nothing here
//! computes an offset, lexes, or compares identifiers by the bytes of a
//! file.

#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

pub mod declared_twice;
pub mod relocate;
mod rename;

use slip_kiln::Unit;
use slip_kiln::kiln::source::FileId;
use slip_model::edits::Edits;
use slip_model::{Counter, Digest, FileRef, Transform};

/// `spec/edits.md` §9.7: the native rename over one parsed observer.
///
/// `id` is the request's id, the content id of the `TRFM` bytes the caller
/// read (`spec/model.md` §5.4: of the stored bytes, which may hold
/// ignorable sections a re-encoding of `transform` drops); the section's
/// `transform` is `id`.
///
/// `files` gives the `FileRef` of a buffer that is one of the shard's
/// inputs (the worker passes `Sites::file_ref`'s answer). `keys` is a
/// `Keys` over the same unit with no rules (the pre-image's key space).
///
/// `Err` is a failure of Slip, never a fact about the subject: a request
/// that is not a rename, a request that does not satisfy `spec/edits.md`
/// §3, a unit parsed without `ParseOptions::written` or without
/// `ParseOptions::pp_record`, a claim in a buffer
/// `files` does not know, a unit without a main file. Everything about
/// the subject is in the `Edits`, which has passed `Edits::normalise`,
/// satisfies §4.7, and has `failure`, `groups` and `renamed` empty (§9.6;
/// `reports` holds only `Severity::Note` entries, for `captured_at_instance`
/// refusals, §9.4, and for a new name taken where `free_in` asks, §9.5).
///
/// `run` is a function of the unit: two parses of the same inputs give
/// equal `Edits`.
///
/// # Errors
///
/// As said.
pub fn run(
    transform: &Transform,
    id: Digest,
    unit: &Unit<'_>,
    keys: &mut slip_digest::query::Keys<'_>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Result<Edits, String> {
    run_counted(transform, id, unit, keys, files).map(|(edits, _)| edits)
}

/// [`run`], with the counters a map shard of a transform carries
/// (`spec/edits.md` §6.3), sorted by name: `edits.claims` and one per
/// stance, `edits.subjects`, `edits.links`, `edits.groups`,
/// `edits.reports`, `edits.changed`, `edits.files`, and `edits.refs`, the
/// written references the pass looked at (`docs/wp/WP-071.md`, "Cost").
///
/// # Errors
///
/// As [`run`].
pub fn run_counted(
    transform: &Transform,
    id: Digest,
    unit: &Unit<'_>,
    keys: &mut slip_digest::query::Keys<'_>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Result<(Edits, Vec<Counter>), String> {
    let (edits, refs) = rename::run(transform, id, unit, keys, files)?;
    let counters = counters(&edits, refs);
    Ok((edits, counters))
}

/// The `edits.*` counters of §6.3 for `edits`
/// ([`Edits::section_counters`]), with `edits.refs` given; sorted by name.
fn counters(edits: &Edits, refs: u64) -> Vec<Counter> {
    let mut out = edits.section_counters();
    out.push(Counter { name: "edits.refs".to_owned(), value: refs });
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
