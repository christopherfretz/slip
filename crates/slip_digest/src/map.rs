//! The walk over a finished unit of the parse task (`spec/model.md` §8.5):
//! the map task's use of [`digest`](crate::digest), and the checks every
//! use of the walk on a [`slip_kiln::Unit`] shares. Work package WP-050.
//!
//! - **The stack.** The walk needs [`STACK_SIZE`] bytes of stack
//!   (`lib.rs` "What bounds the stack"). [`with_input`] compares
//!   `unit.stack_remaining()` with it before anything else: less, or no
//!   stack guard at all, is `Err`, so that a command whose
//!   `-fkiln-stack-size=` is too small fails its job instead of
//!   overflowing.
//! - **Subject paths.** A buffer that is one of the shard's `inputs` has
//!   `subject(real path)`; a buffer that is not an input and whose name
//!   starts with `<` (the predefines `<built-in>`, the command line's
//!   macros) has that name; a file Kiln only identified (a skipped
//!   `#include` or an `#embed` names it) has `subject(real path)`; any
//!   other buffer the walk asks for is `Err`
//!   (`a declaration lies in <name>, which is not an input`). The walk
//!   cannot fail, so the first such buffer is kept in a cell and returned
//!   once the walk is done; its result is then dropped.
//! - **Counters.** [`counters`] gives the walk's counters as a shard
//!   carries them: `digest.md` §12, `digest.indeterminate.<cause>` (from
//!   the walk), and `digest.cause.<cause>.<word>` for the causes with a
//!   text, `<word>` from [`cause_word`]; and `digest.causes.<cause>`,
//!   `digest.causes.<cause>.<word>` for every cause of a key (WP-341).

use std::cell::RefCell;
use std::collections::BTreeMap;

use slip_kiln::Unit;
use slip_kiln::kiln::source::FileId;
use slip_model::Counter;
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

use crate::{Cause, Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles, STACK_SIZE, digest};

/// The walk over a finished unit with no error diagnostics. Use
/// [`map_unit`] when that precondition has not yet been checked.
/// `subject` maps the real path of an
/// input to its subject path (`spec/verify.md` §5.1); the identity for the
/// map phase.
///
/// `with_input(unit, subject, |input| digest(input, options))`.
///
/// # Errors
///
/// As [`with_input`].
pub fn digest_unit(
    unit: &Unit<'_>,
    options: &Options<'_>,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Result<Output, String> {
    with_input(unit, subject, |input| digest(input, options))
}

/// [`digest_unit`] together with exact [`crate::DigestWork`] counters
/// (test and diagnostic use only, WP-235).
#[doc(hidden)]
pub fn digest_unit_counted(
    unit: &Unit<'_>,
    options: &Options<'_>,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Result<(Output, crate::DigestWork), String> {
    with_input(unit, subject, |input| crate::digest_counted(input, options))
}

/// The map task's walk over a finished unit (`spec/model.md` §8.5 "The
/// shard"): `None` when the unit has errors (the walk's precondition,
/// `digest.md` §1; the shard is then the parse task's), else
/// [`digest_unit`]. The one place the decision is made, so that the
/// worker calls no method of [`Unit`] (`spec/model.md` §8.4).
pub fn map_unit(
    unit: &Unit<'_>,
    options: &Options<'_>,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Option<Result<Output, String>> {
    (unit.errors() == 0).then(|| digest_unit(unit, options, subject))
}

/// [`map_unit`] with `Options::owned_lists` enabled under `ownership`
/// (`spec/model.md` §8.10, WP-172): walks under the empty rule table, detail
/// `None`, `names: false`, `rule_use: false`, `read_only` from `ownership`,
/// and `owned_lists: true`.
///
/// # Errors
///
/// As [`with_input`]; and `the owned lists need the unit's preprocessing
/// record, which it does not have` when `unit` was parsed without one
/// (`ParseOptions::pp_record`): the lists would be empty with no cause
/// (WP-180 fix round 4, SF-D3), as the walk's `owned/no-inclusions` taint
/// comes after the units' taints are applied.
pub fn map_unit_owned(
    unit: &Unit<'_>,
    ownership: &Ownership,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Option<Result<Output, String>> {
    (unit.errors() == 0).then(|| {
        if unit.inclusions().is_none() {
            return Err(NO_RECORD.to_owned());
        }
        with_input(unit, subject, |input| {
            let rules = RuleTable::empty();
            // Classify every buffer without touching `input.subject_path`: a
            // buffer that is not an input and holds no declaration must not
            // record `with_input`'s "a declaration lies in ..., which is not an
            // input" error.
            let classify_path =
                |file: FileId| -> Vec<u8> { unit.real_path(file).map(subject).unwrap_or_default() };
            let ro = ReadOnlyFiles::new(Some(ownership), input.sm, &classify_path);
            let options = Options {
                rules: &rules,
                read_only: ReadOnly::files(&ro),
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::None,
                names: false,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: true,
                symbols: false,
            };
            digest(input, &options)
        })
    })
}

/// [`map_unit_owned`]'s error for a unit without a preprocessing record.
pub const NO_RECORD: &str =
    "the owned lists need the unit's preprocessing record, which it does not have";

/// Calls `f` on the [`Input`] of a finished unit, after the checks of
/// `spec/model.md` §8.5 "The stack", for any use of the walk on it
/// (`spec/verify.md` §2.3 records, §6.1 traces); `subject` as for
/// [`digest_unit`].
///
/// # Errors
///
/// - `the front end's thread has <n> bytes of stack left; the digest
///   needs <STACK_SIZE>`, or `no stack guard on the front end's thread`:
///   `f` is not called.
/// - `a declaration lies in <name>, which is not an input`: the first
///   buffer `f` asked the subject path of that is neither an input, nor a
///   file Kiln identified, nor named `<…>`. `f` ran; its result is dropped.
pub fn with_input<R>(
    unit: &Unit<'_>,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
    f: impl FnOnce(&Input<'_>) -> R,
) -> Result<R, String> {
    match unit.stack_remaining() {
        None => return Err("no stack guard on the front end's thread".to_owned()),
        Some(left) if left < STACK_SIZE => {
            return Err(format!(
                "the front end's thread has {left} bytes of stack left; the digest needs \
                 {STACK_SIZE}"
            ));
        }
        Some(_) => {}
    }
    let sm = unit.sm();
    let not_an_input: RefCell<Option<String>> = RefCell::new(None);
    let subject_path = |file: FileId| -> Vec<u8> {
        if let Some(real) = unit.real_path(file) {
            return subject(real);
        }
        if let Some(path) = unit.identified_path(file) {
            // A skipped `#include` or an `#embed` names it (WP-242): its
            // class is asked, and no declaration lies in it.
            match path {
                Ok(real) => return subject(&real),
                Err(e) => {
                    not_an_input.borrow_mut().get_or_insert(e);
                    return Vec::new();
                }
            }
        }
        let name = sm.file_name(file);
        if name.starts_with('<') {
            return name.as_bytes().to_vec();
        }
        let mut first = not_an_input.borrow_mut();
        if first.is_none() {
            *first = Some(format!("a declaration lies in {name}, which is not an input"));
        }
        Vec::new()
    };
    let input =
        Input { ast: unit.ast(), sm, subject_path: &subject_path, inclusions: unit.inclusions() };
    let value = f(&input);
    match not_an_input.into_inner() {
        Some(e) => Err(e),
        None => Ok(value),
    }
}

/// The counters of a walk as a shard carries them (`spec/model.md` §8.5
/// "Counters"): `output.counters`; for each indeterminate key whose first
/// cause carries a text (`unsupported`, `unaccounted`) one count of
/// `digest.cause.<cause>.<word>`, `<word>` being [`cause_word`] of the
/// text; and for each cause of each indeterminate key
/// (`Output::all_causes`, WP-341) one count of [`every_cause_name`]. Two
/// texts with one word add up. Sorted by name.
pub fn counters(output: &Output) -> Vec<Counter> {
    let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
    for c in &output.counters {
        *by_name.entry(c.name.clone()).or_default() += c.value;
    }
    for (_, cause) in &output.causes {
        if let Cause::Unsupported(text) | Cause::Unaccounted(text) = cause {
            let name = format!("digest.cause.{}.{}", cause.name(), cause_word(text));
            *by_name.entry(name).or_default() += 1;
        }
    }
    for (_, causes) in &output.all_causes {
        // Two texts with one word are one counter, counted once per key.
        let names: std::collections::BTreeSet<String> =
            causes.iter().map(every_cause_name).collect();
        for name in names {
            *by_name.entry(name).or_default() += 1;
        }
    }
    by_name.into_iter().map(|(name, value)| Counter { name, value }).collect()
}

/// The counter of the indeterminate keys that have `cause` among their
/// causes (`spec/model.md` §8.5, WP-341): `digest.causes.<cause>`, then
/// `.<word>` for a cause with a text ([`cause_word`]) and `.<area>` for
/// `pending`.
pub fn every_cause_name(cause: &Cause) -> String {
    match cause {
        Cause::Unsupported(text) | Cause::Unaccounted(text) => {
            format!("digest.causes.{}.{}", cause.name(), cause_word(text))
        }
        Cause::Pending(area) => format!("digest.causes.pending.{}", area.name()),
        _ => format!("digest.causes.{}", cause.name()),
    }
}

/// The counter word of a cause's text (`spec/model.md` §8.5): ASCII
/// upper-case letters made lower-case, `/` made `.`, every other byte
/// outside `[a-z0-9_]` made `_`, and an empty word (between two `.`, or
/// at either end) made `_`. `ExprKind/CXXReflectExpr` is
/// `exprkind.cxxreflectexpr`; the empty text is `_`.
pub fn cause_word(text: &str) -> String {
    let mapped: String = text
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' => char::from(b.to_ascii_lowercase()),
            b'a'..=b'z' | b'0'..=b'9' | b'_' => char::from(b),
            b'/' => '.',
            _ => '_',
        })
        .collect();
    mapped.split('.').map(|w| if w.is_empty() { "_" } else { w }).collect::<Vec<_>>().join(".")
}
