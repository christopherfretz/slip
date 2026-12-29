//! Substitution units (`spec/digest.md` §2.5, WP-267 and WP-313).
//!
//! Kiln keeps, for every completed substitution of a template pattern with
//! concrete arguments, a key in its substitution table (Kiln
//! `spec/ast.md` §18.14) and a **root**: a handle on what the
//! substitution built (§18.14.10). A partial specialisation's argument
//! list is substituted when it is matched; what the names in it bound
//! then is distinct from the selected partial, which the specialisation's
//! unit records. This module writes one derived unit per committed key.
//! The root supplies selections and the keyed rows supply name lookups
//! (design 267r §2).
//!
//! ```text
//! key    := kind 34 substitution, parent Unit(key of D), name 16 substitution(k), disc
//! stream := k: uv, form: uv 5, outcome: uv, [deduced: list<ArgView> for k=1],
//!           slots: list<Slot>, rows: list<Row>, edges: list<Edge>,
//!           attempt for Failed or Rejected
//! Slot   := 0 not reached | 1 failed | 2 list<Root>
//! Root   := 1 expression: child, operands
//!         | 2 type: the type's digest, operands
//!         | 3 template: ArgView
//!         | 4 value: ArgView
//!         | 5 pack: indeterminate (substitution/pack-root)
//! operands := count, then each entry as an operand unit writes it (§3.7)
//! Row    := entry ordinal, role, flags, entity and found or a tagged cause
//!           (5: a namespace, indeterminate `substitution/row-namespace`)
//! ```
//!
//! The key's account (Kiln §18.14.11) decides whether the rows and the
//! root are all the match bound: a unit whose key has a positive one is
//! indeterminate (`substitution/unaccounted`; design 267r2 §2 I-whole), and
//! one whose key has none at all is too (`substitution/no-account`,
//! WP-341). Traces mark `head`, `slots`, `rows`, `edges` and,
//! for a failed or rejected attempt, `attempt` (`Trace::sections`).
//!
//! `D` is Kiln's `SubstKey::template`. The discriminator is the key's
//! canonical arguments as `spec_key` writes them, prefixed by the parameter
//! index for `DefaultArg` and `NttpType` or the typed step, count and
//! index for `Deduction`. A reached slot is written as a list of roots.
//!
//! What the walk cannot read fails closed (§6): the table or its keys off
//! (`substitution/off`), the gaps Kiln reports (`substitution/prefix-keys`,
//! `/module-keys`, `/module-keys-left-out`, `/incomplete`), a positive
//! unkeyed mark for an alias, default, satisfaction or NTTP type row
//! (`substitution/unkeyed`), a completed Deduction key, which Kiln does
//! not commit (`substitution/kind`), and a local owner (`substitution/local`).

use std::collections::HashSet;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::types::{ArgView, TemplateArg};
use slip_kiln::kiln::ast::written_refs::{
    DelegationRole, REF_REVERSED, REF_REWRITTEN, RefRole, RootSlot, RootTag, SPEC_BUILTIN,
    SUBST_DEPENDENT, SUBST_EXPANDED, SpecUnkeyedKind, SubstKey, SubstKeyId, SubstKind,
    SubstOutcome, Unrecorded,
};
use slip_kiln::kiln::ast::{ArgListId, Ast, DeclId, QualType};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{DISC_TAG, Key, KeyKind, Name, Parent};
use slip_model::relaxed::KeptPart;

use crate::Cause;
use crate::keys::KeyRes;
use crate::stream::{Causes, Hashed, Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart, empty_file};
use crate::walk::{FastMap, Walk};

mod attempt;

/// `k` of a sentinel (WP-153 §3.3, §6): 0, which names no Kiln kind
/// (`SubstKind` counts from 1), so a sentinel never shares a name with a
/// key's unit.
pub(crate) const SENTINEL: u64 = 0;
/// `form` 5: roots, rows and mapped delegation identities (267r2 §4.1).
const FORM_B: u64 = 5;
/// Counter slots for the known kinds and slot 0 for an unknown kind.
const KIND_SLOTS: usize = SubstKind::ALL.len() + 1;

/// An image without the table or its keys (WP-153 §6.2).
pub(crate) const OFF: Cause = Cause::Unaccounted("substitution/off");
/// A precompiled prefix made without keys (§6.1).
pub(crate) const PREFIX_KEYS: Cause = Cause::Unaccounted("substitution/prefix-keys");
/// A module unit whose image was made without keys (§6.1).
pub(crate) const MODULE_KEYS: Cause = Cause::Unaccounted("substitution/module-keys");
/// A module unit whose image left keys out (§6.1).
pub(crate) const MODULE_KEYS_LEFT_OUT: Cause =
    Cause::Unaccounted("substitution/module-keys-left-out");
/// The keys are not whole and Kiln names no keyed gap (§6.1).
pub(crate) const INCOMPLETE: Cause = Cause::Unaccounted("substitution/incomplete");
/// A row Kiln recorded at least once without the owning key scope (§18.14).
const UNKEYED: Cause = Cause::Unaccounted("substitution/unkeyed");
/// A key of a kind this stage does not read (§6.3, stage z).
pub(crate) const KIND: Cause = Cause::Unaccounted("substitution/kind");
/// An attempt's outcome that Kiln's `SubstOutcome::allows` does not
/// permit for the key's kind (WP-341). Not a statement about Kiln's
/// account: that is [`UNACCOUNTED`] and [`NO_ACCOUNT`].
const OUTCOME: Cause = Cause::Unaccounted("substitution/outcome");
/// A root slot of a tag the walk does not know (Kiln's `RootTag` is
/// non-exhaustive), or not the tag the kind's slots have.
pub(crate) const ROOT_TAG: Cause = Cause::Unaccounted("substitution/root-tag");
/// An argument a root should not hold (a null argument, a missing
/// handle, a `PartialMatch` key without its deduced arguments).
pub(crate) const ROOT_ARG: Cause = Cause::Unaccounted("substitution/root-argument");
const DEFAULT_PARAMETER: Cause = Cause::Unaccounted("substitution/parameter");
const DEDUCTION_KEY: Cause = Cause::Unaccounted("substitution/deduction-key");
/// `D` has no key and is not local (WP-153 §3.3: it always has one).
pub(crate) const NO_PARENT: Cause = Cause::Unaccounted("substitution/parent");
/// A root element that is a pack (`ArgView::Pack`): Kiln writes a pack
/// expansion's elements flat in the slot's list, so none is expected at
/// the pin (WP-267 review N-5); one that appears is not read.
pub(crate) const PACK_ROOT: Cause = Cause::Unaccounted("substitution/pack-root");
/// A key of a local `D` (WP-153 §6.4): no partial specialisation is
/// local, so none is expected (WP-267 review N-5); one that appears has
/// no parent key and is not read.
pub(crate) const LOCAL: Cause = Cause::Unaccounted("substitution/local");
const ROW_MISS: Cause = Cause::Unaccounted("substitution/row-miss");
const ROW_UNRESOLVED: Cause = Cause::Unaccounted("substitution/row-unresolved");
const FOLDED: Cause = Cause::Unaccounted("substitution/folded");
const HEAD_OPERAND: Cause = Cause::Unaccounted("substitution/head-operand");
/// Kiln declares bindings of the match it did not record (§18.14.11): the
/// key's own account is positive, or a key it delegates to (transitively)
/// has a positive account or diverged, or one of those delegations is
/// neither linked to a key nor trivial. Whatever the outcome (WP-341:
/// before, an attempt's was named [`OUTCOME`]).
const UNACCOUNTED: Cause = Cause::Unaccounted("substitution/unaccounted");
/// The key, or a key it delegates to (transitively), has no account at
/// all (`unaccounted=?`, Kiln's `SUBST_NO_ACCOUNT`): not a count of what
/// Kiln did not record, so not [`UNACCOUNTED`] (WP-341).
const NO_ACCOUNT: Cause = Cause::Unaccounted("substitution/no-account");
const DELEGATION_UNLINKED: Cause = Cause::Unaccounted("substitution/delegation-unlinked");
/// A keyed row whose entity is a namespace or a namespace alias (design
/// 267r2 §3 step 10): no dependent lookup names one, so the record is not
/// one this unit knows how to read.
const ROW_NAMESPACE: Cause = Cause::Unaccounted("substitution/row-namespace");

/// What a substitution unit is (`WrittenPart::substitution`), so that its
/// key can be formed again (`demand::part_key`), its stream written again
/// (`trace.rs`) and its name given (`names.rs`).
#[derive(Clone, Debug)]
pub(crate) struct SubstPart {
    /// `k` of the key's name: a [`SubstKind`] discriminant or [`SENTINEL`].
    pub k: u64,
    /// The key's discriminator.
    pub disc: Digest,
    /// Kiln's key (`None` for a sentinel).
    pub key: Option<SubstKeyId>,
    /// Whether this unit describes a failed substitution attempt.
    pub attempt: bool,
    /// The digest of what the substitution keeps ([`Kept`]); `None` for a
    /// failed attempt and a sentinel.
    pub kept: Option<Digest>,
    /// The kind of `D`'s key, which names the unit (`None` for a
    /// sentinel, or when `D` has no key).
    pub parent_kind: Option<KeyKind>,
    /// Whether the key's parent is the root (a sentinel; a `D` without a
    /// key).
    pub root: bool,
    /// A sentinel's cause word and subject, for its name.
    pub what: Option<String>,
}

/// The counters of WP-153 §6.5 (`digest.substitution.*`).
#[derive(Debug, Default)]
pub(crate) struct Counts {
    /// Keys read, by Kiln's kind (index: the kind's number; 0 an unknown
    /// kind).
    keys: [u64; KIND_SLOTS],
    /// Units written, by kind.
    units: [u64; KIND_SLOTS],
    /// Units of a substitution that bound nothing (no root holds a
    /// reference).
    empty: u64,
    /// Rows seen outside the key scope, by kind.
    unkeyed: [u64; KIND_SLOTS],
    /// Keys of a kind this stage does not read, by kind.
    unread: [u64; KIND_SLOTS],
    /// Keys of a local `D` (§6.4).
    local: u64,
    /// Units of §6.1 to §6.3.
    sentinels: u64,
    rows: Rows,
    row_miss: u64,
    head_operand: u64,
    folded: u64,
    row_namespace: u64,
    unaccounted: u64,
    /// Of `unaccounted`, the units whose key has no account at all.
    unaccounted_none: u64,
    edges: Edges,
    account_disagree: u64,
}

type Edges = [[u64; KIND_SLOTS]; 3];

#[derive(Debug, Default)]
struct Rows {
    roles: [u64; RefRole::ALL.len()],
    expanded: u64,
    dependent: u64,
    builtin: u64,
    namespace: bool,
}

impl Rows {
    fn add(&mut self, other: &Self) {
        for (total, count) in self.roles.iter_mut().zip(other.roles) {
            *total += count;
        }
        self.expanded += other.expanded;
        self.dependent += other.dependent;
        self.builtin += other.builtin;
    }
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one unit, each counted")]
struct Evidence {
    rows: Rows,
    bound: bool,
    folded: bool,
    head_operand: bool,
    unaccounted: bool,
    unaccounted_none: bool,
    edges: Edges,
    account_disagree: bool,
    kept: Option<Kept>,
}

/// The tag of the digest of what a successful substitution keeps ([`Kept`]).
const KEPT_TAG: &str = "slip.unit.kept.v1";

/// A successful substitution's stream without the candidates that it tried and
/// dropped, by the role that Kiln gives each delegation (`DelegationRole::Attempt`;
/// `spec/landed/verify/WP-937.md` §1). Its digest is no part of the unit.
struct Kept {
    /// Where the unit's stream has its delegations.
    edges: std::ops::Range<usize>,
    /// The delegations that stay, in their place.
    produced: Stream,
    /// The causes of all but the delegations, then of those that stay.
    causes: Causes,
    /// The key's own account.
    account: Option<u16>,
}

impl Kept {
    /// The digest, of the unit's finished `stream`.
    fn finish(self, stream: &Stream) -> Digest {
        let bytes = stream.as_bytes();
        let mut s = Stream::scratch();
        s.raw(&bytes[..self.edges.start]);
        s.raw(self.produced.as_bytes());
        s.raw(&bytes[self.edges.end..]);
        // A cause writes no bytes, and nothing else tells an account.
        let mut causes: Vec<String> =
            self.causes.as_slice().iter().map(ToString::to_string).collect();
        causes.sort_unstable();
        s.count(causes.len());
        for cause in causes {
            s.bytes(cause.as_bytes());
        }
        write_account(&mut s, self.account);
        s.finish(KEPT_TAG).digest
    }
}

fn write_account(s: &mut Stream, account: Option<u16>) {
    s.opt(account.is_some()).uv(u64::from(account.unwrap_or(0)));
}

/// One row per unit of `written` that is a successful substitution, sorted
/// (`Output::kept_parts`).
pub(crate) fn kept_parts(written: &[Written]) -> Vec<KeptPart> {
    let mut out: Vec<KeptPart> = written
        .iter()
        .filter_map(|u| {
            let kept = u.part.as_ref()?.substitution.as_ref()?.kept?;
            Some(KeptPart { key: u.key, digest: u.digest, kept })
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The index of `kind` in [`Counts`]' arrays.
fn slot_of(kind: SubstKind) -> usize {
    match kind {
        SubstKind::PartialMatch => 1,
        SubstKind::Satisfaction => 2,
        SubstKind::DefaultArg => 3,
        SubstKind::Alias => 4,
        SubstKind::Deduction => 5,
        SubstKind::NttpType => 6,
        SubstKind::BaseClause => 7,
        SubstKind::VarInit => 8,
        SubstKind::ConstexprBody => 9,
    }
}

/// What the verified-by-outcome tier reports of a substitution unit
/// (`spec/verify.md` §4 step 5, WP-342): Kiln's key kind, by the word of
/// the counters `digest.substitution.keys.<kind>`, or `sentinel`; and the
/// template it substitutes into, as [`crate::names::display_name`] names
/// it, or for a sentinel its cause word and subject.
pub(crate) fn outcome_facts(w: &Walk<'_>, part: &SubstPart) -> (&'static str, String) {
    match part.key {
        Some(id) => {
            let key = w.ast.written_refs.subst_key(id);
            (kind_word(slot_of(key.kind)), crate::names::display_name(w.ast, key.template))
        }
        None => ("sentinel", format!("<substitution {}>", part.what.as_deref().unwrap_or(""))),
    }
}

/// Adds to `OutcomeKey::choices` the account of the unit's own key, if it has
/// one. Each key it delegates to has its own unit.
pub(crate) fn add_choices(w: &Walk<'_>, part: &SubstPart, choices: &mut Vec<Option<u16>>) {
    if let Some(id) = part.key {
        let own = w.ast.written_refs.subst_key(id).unaccounted();
        choices.insert(choices.partition_point(|c| *c < own), own);
    }
}

/// Subjects of unkeyed sentinels. Keep the existing subjects for marked
/// kinds which also have a committed-key kind.
fn unkeyed_slot(mark: SpecUnkeyedKind) -> usize {
    match mark {
        SpecUnkeyedKind::Alias => slot_of(SubstKind::Alias),
        SpecUnkeyedKind::DefaultArg => slot_of(SubstKind::DefaultArg),
        SpecUnkeyedKind::Satisfaction => slot_of(SubstKind::Satisfaction),
        SpecUnkeyedKind::NttpType => slot_of(SubstKind::NttpType),
    }
}

/// The counter word of kind index `i`.
fn kind_word(i: usize) -> &'static str {
    match i {
        1 => "partial_match",
        2 => "satisfaction",
        3 => "default_arg",
        4 => "alias",
        5 => "deduction",
        6 => "nttp_type",
        7 => "base_clause",
        8 => "var_init",
        9 => "constexpr_body",
        _ => "unknown",
    }
}

/// Writes the substitution units of the translation unit (WP-153 §3.2,
/// §6) onto `written`: one per committed key whose `D` is
/// not local, and the sentinels. Each unit is written with a fresh unit
/// state; what its walk demands is queued as any reference queues it.
pub(crate) fn write_all(w: &mut Walk<'_>, written: &mut Vec<Written>) {
    let refs = &w.ast.written_refs;
    // §6.2: an image without the table or its keys.
    if !refs.subst_keys_on() {
        written.push(sentinel(w, OFF, "off", &Subject::None, empty_file()));
        return;
    }
    // §6.1: the gaps Kiln reports.
    let gaps: Vec<Unrecorded> = refs.unrecorded().to_vec();
    let mut keyed_gap = false;
    for g in &gaps {
        match g {
            Unrecorded::PrefixKeys { files } => {
                keyed_gap = true;
                let ids: Vec<_> = w.sm.file_ids().filter(|f| f.index() < *files as usize).collect();
                for f in ids {
                    let path = w.cached_file_path(f);
                    let subject = Subject::Bytes(path.to_vec());
                    written.push(sentinel(w, PREFIX_KEYS, "prefix-keys", &subject, path));
                }
            }
            Unrecorded::ModuleKeys { module: _, files } => {
                keyed_gap = true;
                for &f in files {
                    let path = w.cached_file_path(f);
                    let subject = Subject::Bytes(path.to_vec());
                    written.push(sentinel(w, MODULE_KEYS, "module-keys", &subject, path));
                }
            }
            Unrecorded::ModuleKeysLeftOut { module, .. } => {
                keyed_gap = true;
                let subject = Subject::Bytes(module.as_bytes().to_vec());
                written.push(sentinel(
                    w,
                    MODULE_KEYS_LEFT_OUT,
                    "module-keys-left-out",
                    &subject,
                    empty_file(),
                ));
            }
            Unrecorded::Prefix { .. } | Unrecorded::Module { .. } => {}
        }
    }
    if !gaps.is_empty() && !keyed_gap {
        written.push(sentinel(w, INCOMPLETE, "incomplete", &Subject::None, empty_file()));
    }
    let misses: HashSet<_> = refs.spec_misses().iter().map(|miss| miss.spec).collect();
    let mut unread = [false; KIND_SLOTS];
    let mut unkeyed = [0; KIND_SLOTS];
    for (_, row) in refs.specs() {
        if row.unkeyed != 0 {
            for mark in SpecUnkeyedKind::ALL {
                unkeyed[unkeyed_slot(mark)] += u64::from(row.was_unkeyed(mark));
            }
        }
    }
    w.subst_counts.unkeyed = unkeyed;
    let mut local = false;
    for (id, key) in refs.subst_keys() {
        let i = slot_of(key.kind);
        w.subst_counts.keys[i] += 1;
        // Failed and rejected Deduction attempts are read (Kiln §18.14.12);
        // a successful deduction commits no key (§18.14.3).
        let read = match key.kind {
            SubstKind::Deduction => {
                matches!(key.outcome, SubstOutcome::Failed | SubstOutcome::Rejected)
            }
            SubstKind::PartialMatch
            | SubstKind::Satisfaction
            | SubstKind::DefaultArg
            | SubstKind::Alias
            | SubstKind::NttpType
            | SubstKind::BaseClause
            | SubstKind::VarInit
            | SubstKind::ConstexprBody => true,
        };
        if !read {
            w.subst_counts.unread[i] += 1;
            unread[i] = true;
            continue;
        }
        // §6.4: a local `D` has no key to be the parent; counted, and the
        // translation unit fails closed (one sentinel), since what its
        // match bound is not read. Not expected: no partial is local.
        if w.is_local(key.template) {
            w.subst_counts.local += 1;
            local = true;
            continue;
        }
        written.push(write_key(w, id, misses.contains(&key.template)));
    }
    if local {
        written.push(sentinel(w, LOCAL, "local", &Subject::None, empty_file()));
    }
    for (i, unread) in unread.into_iter().enumerate() {
        if unread {
            written.push(sentinel(w, KIND, "kind", &Subject::Uv(i as u64), empty_file()));
        }
    }
    for (i, count) in unkeyed.into_iter().enumerate() {
        if count != 0 {
            let subject = Subject::Uv(i as u64);
            written.push(sentinel(w, UNKEYED, "unkeyed", &subject, empty_file()));
        }
    }
}

/// What follows a sentinel's cause word in its discriminator.
enum Subject {
    None,
    Bytes(Vec<u8>),
    Uv(u64),
}

/// A sentinel (WP-153 §6): key `substitution` / root / `substitution(0)`
/// / the digest of the cause's word and its subject; derived, in the
/// derived group of `file`; indeterminate for `cause`.
fn sentinel(
    w: &mut Walk<'_>,
    cause: Cause,
    word: &str,
    subject: &Subject,
    file: std::sync::Arc<[u8]>,
) -> Written {
    let mut ds = Stream::new();
    ds.bytes(word.as_bytes());
    let what = match subject {
        Subject::None => word.to_owned(),
        Subject::Bytes(b) => {
            ds.bytes(b);
            format!("{word} {}", String::from_utf8_lossy(b))
        }
        Subject::Uv(n) => {
            ds.uv(*n);
            format!("{word} {}", kind_word(usize::try_from(*n).unwrap_or(0)))
        }
    };
    let disc = w.hashed(ds.finish(DISC_TAG)).digest;
    let key = Key {
        kind: KeyKind::Substitution,
        parent: Parent::Root,
        name: Name::Substitution(SENTINEL),
        disc: Some(disc),
    };
    let key = w.map_rule(key);
    let key_id = w.key_id(&key);
    let mut s = Stream::new();
    s.uv(SENTINEL).indeterminate(cause);
    let h = w.hashed(s.finish(UNIT_TAG));
    w.subst_counts.sentinels += 1;
    Written {
        entity: None,
        read: None,
        key: key_id,
        kind: KeyKind::Substitution,
        digest: h.digest,
        class: GroupClass::Derived,
        file,
        collided: false,
        view: None,
        stays: false,
        emitted: false,
        templated_stream: false,
        operands: None,
        part: Some(Box::new(WrittenPart {
            owner: None,
            resolved: None,
            default_argument: None,
            substitution: Some(SubstPart {
                k: SENTINEL,
                disc,
                key: None,
                attempt: false,
                kept: None,
                parent_kind: None,
                root: true,
                what: Some(what),
            }),
            nominee: None,
        })),
        cold: Written::make_cold(Causes::of(cause), None),
    }
}

/// The digest of the canonical arguments `args` of a key, written as
/// `keys.rs` `spec_key` writes a specialisation's (in a key's context:
/// the unit and type state put aside, each reference by its mapped key).
fn disc(w: &mut Walk<'_>, key: SubstKey) -> Hashed {
    let ast = w.ast;
    argument_disc(w, key.args, |s| match key.kind {
        SubstKind::DefaultArg | SubstKind::NttpType => {
            write_default_index(ast, s, key.parameter());
        }
        SubstKind::Deduction => {
            if let Some(extra) = key.deduction() {
                s.uv(u64::from(extra.encode()));
            } else {
                s.uv(0).indeterminate(DEDUCTION_KEY);
            }
        }
        SubstKind::PartialMatch
        | SubstKind::Satisfaction
        | SubstKind::Alias
        | SubstKind::BaseClause
        | SubstKind::VarInit
        | SubstKind::ConstexprBody => {}
    })
}

fn argument_disc(w: &mut Walk<'_>, args: ArgListId, prefix: impl FnOnce(&mut Stream)) -> Hashed {
    let saved = w.take_unit();
    let types = w.take_types();
    w.in_key += 1;
    let mut s = Stream::new();
    prefix(&mut s);
    w.write_args(&mut s, args);
    let h = s.finish(DISC_TAG);
    w.in_key -= 1;
    w.restore_types(types);
    w.restore_unit(saved);
    w.hashed(h)
}

/// The parameter's position in the owner's head, including for inherited defaults.
pub(crate) fn default_index(ast: &Ast, parameter: Option<DeclId>) -> Option<u16> {
    Some(ast.template_parm(parameter?)?.index)
}

fn write_default_index(ast: &Ast, s: &mut Stream, parameter: Option<DeclId>) {
    if let Some(index) = default_index(ast, parameter) {
        s.uv(u64::from(index));
    } else {
        s.uv(0).indeterminate(DEFAULT_PARAMETER);
    }
}

/// The unit of substitution key `id` (WP-153 §3.3, §3.4).
fn write_key(w: &mut Walk<'_>, id: SubstKeyId, row_miss: bool) -> Written {
    let key = *w.ast.written_refs.subst_key(id);
    let owner_decl = w.entity(key.template);
    let disc = disc(w, key);
    let kind_tag = key.kind as u64;
    let (parent, parent_kind, key_cause) = match w.key(owner_decl) {
        KeyRes::Key { id, kind, cause } => (Parent::Unit(id), Some(kind), cause),
        KeyRes::None(c) => (Parent::Root, None, Some(c.unwrap_or(NO_PARENT))),
    };
    let saved = w.take_unit();
    let mut s = Stream::new();
    let mut evidence = stream(w, &mut s, id, row_miss);
    let before_list = s.causes().clone();
    crate::own_spelling::write_unit_list(w, &mut s);
    let kept = evidence.kept.take().map(|mut kept| {
        let of_list = s.causes().as_slice().iter().filter(|c| !before_list.as_slice().contains(c));
        for &cause in of_list.chain([key_cause, disc.cause].iter().flatten()) {
            kept.causes.add(cause);
        }
        kept.finish(&s)
    });
    let templated = w.unit.has_templated_stream;
    let (finished, mut causes) = s.finish_unit(UNIT_TAG);
    w.respell_unit(finished.digest);
    w.restore_unit(saved);
    let hashed = w.hashed(finished);
    let unit_key = Key {
        kind: KeyKind::Substitution,
        parent,
        name: Name::Substitution(kind_tag),
        disc: Some(disc.digest),
    };
    let unit_key = w.map_rule(unit_key);
    let key_id = w.key_id(&unit_key);
    // The unit inherits what is wrong with its key (§3.3): `D`'s key, or
    // a key the arguments name.
    for more in [key_cause, disc.cause].into_iter().flatten() {
        causes.add(more);
    }
    w.subst_counts.units[slot_of(key.kind)] += 1;
    w.subst_counts.rows.add(&evidence.rows);
    w.subst_counts.row_miss += u64::from(row_miss);
    w.subst_counts.head_operand += u64::from(evidence.head_operand);
    w.subst_counts.folded += u64::from(evidence.folded);
    w.subst_counts.row_namespace += u64::from(evidence.rows.namespace);
    w.subst_counts.unaccounted += u64::from(evidence.unaccounted);
    w.subst_counts.unaccounted_none += u64::from(evidence.unaccounted_none);
    for (totals, counts) in w.subst_counts.edges.iter_mut().zip(evidence.edges) {
        for (total, count) in totals.iter_mut().zip(counts) {
            *total += count;
        }
    }
    w.subst_counts.account_disagree += u64::from(evidence.account_disagree);
    if !evidence.bound {
        w.subst_counts.empty += 1;
    }
    let owner = match parent {
        Parent::Unit(p) => Some(p),
        _ => None,
    };
    Written {
        entity: Some(owner_decl),
        read: Some(owner_decl),
        key: key_id,
        kind: KeyKind::Substitution,
        digest: hashed.digest,
        class: GroupClass::Derived,
        file: crate::units::origin_file(w, owner_decl),
        collided: false,
        view: None,
        stays: false,
        emitted: false,
        templated_stream: templated,
        operands: None,
        part: Some(Box::new(WrittenPart {
            owner,
            resolved: None,
            default_argument: None,
            substitution: Some(SubstPart {
                k: kind_tag,
                disc: disc.digest,
                key: Some(id),
                attempt: matches!(key.outcome, SubstOutcome::Failed | SubstOutcome::Rejected),
                kept,
                parent_kind,
                root: owner.is_none(),
                what: None,
            }),
            nominee: None,
        })),
        cold: Written::make_cold(causes, None),
    }
}

/// Writes the stream in the fresh unit state prepared by the caller.
fn stream(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId, row_miss: bool) -> Evidence {
    let key = *w.ast.written_refs.subst_key(id);
    let account = Account::of(w.ast, id);
    let mut evidence = Evidence {
        unaccounted: account.incomplete(),
        unaccounted_none: account.own.is_none(),
        ..Evidence::default()
    };
    let attempt = matches!(key.outcome, SubstOutcome::Failed | SubstOutcome::Rejected);
    let diverged = w.ast.written_refs.subst_diverged(id);
    let allowed = key.outcome.allows(key.kind);
    // An attempt that cannot be compared as an outcome. Name that condition
    // first, before a row miss, while retaining explicit divergence: the
    // unit's first cause. The others follow at the end (WP-341).
    if attempt {
        if diverged {
            s.indeterminate(attempt::DIVERGED);
        } else if !allowed {
            s.indeterminate(OUTCOME);
        } else {
            account.write(s);
        }
    }
    if row_miss {
        s.indeterminate(ROW_MISS);
    }
    evidence.head_operand =
        key.kind == SubstKind::PartialMatch && head_has_operand(w, key.template);
    if evidence.head_operand {
        s.indeterminate(HEAD_OPERAND);
    }
    crate::operands::begin_inline(w);
    let refs = w.op_refs;
    // Sections (design 267r2 §3 step 6): marks of a traced stream only,
    // so that a test can say which part of the unit carries a difference.
    s.section("head");
    s.uv(key.kind as u64).uv(FORM_B);
    match key.outcome {
        SubstOutcome::Substituted => s.uv(1),
        SubstOutcome::Unsatisfied => s.uv(2),
        SubstOutcome::Failed => s.uv(3),
        SubstOutcome::Rejected => s.uv(4),
    };
    if key.kind == SubstKind::PartialMatch {
        match key.deduced() {
            Some(l) => w.write_args(s, l),
            None => {
                s.count(0).indeterminate(ROOT_ARG);
            }
        }
    }
    let slots = w.ast.written_refs.subst_root(id).to_vec();
    s.section("slots");
    s.count(slots.len());
    match key.kind {
        SubstKind::Alias | SubstKind::DefaultArg | SubstKind::NttpType
            if slots.len() != usize::from(!attempt) =>
        {
            s.indeterminate(ROOT_TAG);
        }
        // An empty root: a Deduction attempt's, and a VarInit or
        // ConstexprBody key's, whose initializer or body bound is in the
        // key's rows and delegations alone (Kiln WP-4996).
        SubstKind::Deduction | SubstKind::VarInit | SubstKind::ConstexprBody
            if !slots.is_empty() =>
        {
            s.indeterminate(ROOT_TAG);
        }
        // One `Type` slot per substituted base class (Kiln WP-4986).
        SubstKind::BaseClause if slots.iter().any(|slot| slot.tag != RootTag::Type) => {
            s.indeterminate(ROOT_TAG);
        }
        _ => {}
    }
    let built = built_root(w, id, &slots);
    let was_root = std::mem::replace(&mut w.in_root, true);
    for slot in slots {
        write_slot(w, s, key.kind, slot, built);
    }
    w.in_root = was_root;
    evidence.folded = w.unit.operands.folded;
    if evidence.folded {
        s.indeterminate(FOLDED);
    }
    evidence.bound = w.op_refs != refs;
    s.section("rows");
    write_rows(w, s, id, &mut evidence.rows);
    if !attempt && diverged {
        s.indeterminate(attempt::DIVERGED);
    }
    s.section("edges");
    let (start, mut causes) = (s.as_bytes().len(), s.causes().clone());
    let produced = write_edges(w, s, id, &mut evidence.edges);
    if !attempt {
        causes.extend(produced.causes().as_slice());
        let edges = start..s.as_bytes().len();
        evidence.kept = Some(Kept { edges, produced, causes, account: account.own });
    }
    // The key's account (Kiln §18.14.11) is local to its own rows and slots.
    // A linked delegation may still have unaccounted bindings.
    evidence.account_disagree = account.own == Some(0) && evidence.edges[2].iter().any(|&n| n != 0);
    if attempt {
        attempt::write(w, s, id);
    }
    // Every fact its own cause (WP-341): the outcome and the account even
    // where a cause named first above stood for them.
    if attempt && !allowed {
        s.indeterminate(OUTCOME);
    }
    account.write(s);
    evidence
}

/// The account of a key's match (Kiln §18.14.11), its own and its
/// delegations' (WP-341).
struct Account {
    /// The key's own `SubstKey::unaccounted`.
    own: Option<u16>,
    /// A key it delegates to, transitively, has no account.
    delegated_none: bool,
    /// A key it delegates to, transitively, has a positive account or
    /// diverged, or a delegation is neither linked nor trivial.
    delegated_positive: bool,
}

impl Account {
    fn of(ast: &Ast, id: SubstKeyId) -> Account {
        let (delegated_none, delegated_positive) = delegated_accounts(ast, id);
        Account {
            own: ast.written_refs.subst_key(id).unaccounted(),
            delegated_none,
            delegated_positive,
        }
    }

    /// Whether the rows and the root may not be all the match bound
    /// (design 267r2 §2 I-whole).
    fn incomplete(&self) -> bool {
        self.own != Some(0) || self.delegated_none || self.delegated_positive
    }

    /// The causes of an incomplete account: [`NO_ACCOUNT`] for an absent
    /// one, [`UNACCOUNTED`] for a positive one.
    fn write(&self, s: &mut Stream) {
        if self.own.is_none() || self.delegated_none {
            s.indeterminate(NO_ACCOUNT);
        }
        if self.own.is_some_and(|n| n > 0) || self.delegated_positive {
            s.indeterminate(UNACCOUNTED);
        }
    }
}

/// The root as the key's run built it, before Kiln canonicalized a
/// definition-time root (Kiln §18.14.13, `KeySpelling::root`): for a root
/// of one type whose record does not depend on the instantiation order.
/// The slot's digest stays the canonical root's; its left-out facts are
/// read from this type, where the alias specialisations the run formed keep
/// their written arguments (digest-kinds §4.4 "Spellings", rule 3 (d)).
fn built_root(w: &Walk<'_>, id: SubstKeyId, slots: &[RootSlot]) -> Option<QualType> {
    let [slot] = slots else { return None };
    if slot.tag != RootTag::Type {
        return None;
    }
    let record = w.ast.written_refs.subst_spelling(id)?;
    if record.order_dependent {
        return None;
    }
    record.root
}

/// Read each root by its tag, including the partial's template-head type
/// slots; a `Type` root with `built` ([`built_root`]) reads its left-out
/// facts from that type.
fn write_slot(
    w: &mut Walk<'_>,
    s: &mut Stream,
    kind: SubstKind,
    slot: RootSlot,
    built: Option<QualType>,
) {
    match slot.tag {
        RootTag::NotReached => {
            s.uv(0);
        }
        RootTag::Failed => {
            s.uv(1);
        }
        RootTag::Args => {
            s.uv(2);
            if let Some(args) = slot.as_args() {
                if kind == SubstKind::DefaultArg && w.ast.types.args(args).len() != 1 {
                    s.indeterminate(ROOT_ARG);
                }
                roots(w, s, args);
            } else {
                s.count(0).indeterminate(ROOT_ARG);
            }
        }
        RootTag::Type => {
            if let Some(ty) = slot.as_type() {
                s.uv(2).count(1);
                match built {
                    Some(written) => type_root(w, s, ty, written),
                    None => root(w, s, ArgView::Type(ty)),
                }
            } else {
                s.uv(2).count(0).indeterminate(ROOT_ARG);
            }
        }
        RootTag::Expr => {
            if let Some(expr) = slot.as_expr() {
                s.uv(2).count(1);
                root(w, s, ArgView::Expr { expr, profile: None });
            } else {
                s.uv(2).count(0).indeterminate(ROOT_ARG);
            }
        }
        _ => {
            s.uv(2).count(0).indeterminate(ROOT_TAG);
        }
    }
}

/// Write the sorted set of mapped target identities. The target's own unit
/// writes its roots and rows, even when several keys delegate to it.
///
/// Returns the same of the delegations that the substitution produced ([`Kept`]),
/// each with the account of its target and whether that diverged.
fn write_edges(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId, counts: &mut Edges) -> Stream {
    let refs = &w.ast.written_refs;
    let roles = refs.subst_delegation_roles(id);
    let mut encoded = Vec::with_capacity(refs.subst_delegations(id).len());
    let mut kept = Stream::scratch();
    let mut produced = Vec::new();
    for (i, &edge) in refs.subst_delegations(id).iter().enumerate() {
        let target = refs.subst_delegation_key(edge);
        let tag = if target.is_some() {
            1
        } else if refs.is_delegation_trivial(w.ast, edge) {
            2
        } else {
            3
        };
        let mut one = Stream::new();
        one.uv(tag as u64).uv(edge.kind as u64);
        w.write_ref(&mut one, w.entity(edge.template));
        if let Some(target) = target {
            let identity = disc(w, *refs.subst_key(target));
            one.digest(&identity.digest).absorb(identity.cause);
        } else if tag == 2 && matches!(edge.kind, SubstKind::DefaultArg | SubstKind::NttpType) {
            write_default_index(w.ast, &mut one, edge.parameter());
        } else if tag == 3 {
            one.indeterminate(DELEGATION_UNLINKED);
        }
        s.absorb_stream(&one);
        encoded.push((one.as_bytes().to_vec(), tag, edge.kind));
        if roles.get(i) != Some(&DelegationRole::Attempt) {
            write_account(&mut one, target.and_then(|t| refs.subst_key(t).unaccounted()));
            one.uv(u64::from(target.is_some_and(|t| refs.subst_diverged(t))));
            kept.absorb_stream(&one);
            produced.push(one.as_bytes().to_vec());
        }
    }
    encoded.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    encoded.dedup_by(|a, b| a.0 == b.0);
    s.count(encoded.len());
    for (bytes, tag, kind) in encoded {
        s.raw(&bytes);
        counts[tag - 1][slot_of(kind)] += 1;
    }
    produced.sort_unstable();
    produced.dedup();
    kept.count(produced.len());
    for bytes in produced {
        kept.raw(&bytes);
    }
    kept
}

/// Follow the recorded delegation keys, including links from those keys:
/// whether one has no account, and whether one has a positive account,
/// diverged or is neither linked nor trivial ([`Account`]).
fn delegated_accounts(ast: &Ast, root: SubstKeyId) -> (bool, bool) {
    let refs = &ast.written_refs;
    let (mut none, mut positive) = (false, false);
    if refs.subst_delegations(root).is_empty() {
        return (none, positive);
    }
    let mut visited = HashSet::from([root]);
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        for &edge in refs.subst_delegations(id) {
            if let Some(target) = refs.subst_delegation_key(edge) {
                if visited.insert(target) {
                    match refs.subst_key(target).unaccounted() {
                        None => none = true,
                        Some(0) => {}
                        Some(_) => positive = true,
                    }
                    positive |= refs.subst_diverged(target);
                    pending.push(target);
                }
            } else if !refs.is_delegation_trivial(ast, edge) {
                positive = true;
            }
        }
    }
    (none, positive)
}

/// The match substitutes these types without returning their expression
/// roots (Kiln WP-4210, design 267r §2). Their rows still cover names.
fn head_has_operand(w: &mut Walk<'_>, template: DeclId) -> bool {
    let ast = w.ast;
    let Some((_, info)) = ast.partial_spec_info(template) else {
        return false;
    };
    let list = ast.templates.param_list(info.params);
    ast.lists.iter::<DeclId>(list.params).any(|p| {
        let decl = ast.decls.get(p);
        decl.kind() == DeclKind::NonTypeTemplateParm
            && decl.ty().is_some_and(|ty| {
                ast.types.flags(ty.ty()).is_instantiation_dependent()
                    && crate::operands::head_operand_unkept(w, ty)
            })
    })
}

/// The keyed names in Kiln's reach order, with ordinals local to this
/// stream. A row naming a namespace refuses (`what` 5): no dependent lookup
/// names one (design 267r2 §3 step 10).
fn write_rows(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId, counts: &mut Rows) {
    let ast = w.ast;
    let rows = ast.written_refs.subst_rows(id);
    let failed_entry = ast.written_refs.subst_fail(id).and_then(|failure| failure.entry);
    let namespace = |d: DeclId| {
        matches!(ast.decls.get(d).kind(), DeclKind::Namespace | DeclKind::NamespaceAlias)
    };
    s.count(rows.len());
    let mut ordinals = FastMap::default();
    for row in rows {
        let next = ordinals.len() as u64;
        let ordinal = *ordinals.entry(row.entry).or_insert(next);
        let role = ast.written_refs.get(row.entry).role;
        counts.roles[role as usize] += 1;
        let expanded = row.flags & SUBST_EXPANDED != 0;
        let flags = u64::from(expanded)
            | (u64::from(row.flags & REF_REWRITTEN != 0) << 1)
            | (u64::from(row.flags & REF_REVERSED != 0) << 2);
        counts.expanded += u64::from(expanded);
        s.uv(ordinal).uv(role as u64).uv(flags);
        if row.entity.is_some_and(namespace) {
            s.uv(5).indeterminate(ROW_NAMESPACE);
            counts.namespace = true;
        } else if let Some(entity) = row.entity {
            s.uv(1);
            w.write_ref(s, w.entity(entity));
            s.opt(row.found.is_some());
            if let Some(found) = row.found {
                w.write_found_ref(s, w.entity(found));
            }
        } else if row.flags & SPEC_BUILTIN != 0 {
            s.uv(2);
            counts.builtin += 1;
        } else if row.flags & SUBST_DEPENDENT != 0 {
            s.uv(3);
            counts.dependent += 1;
        } else if failed_entry == Some(row.entry) {
            // Kiln records the unresolved row at this failure point.
            // The failed-attempt payload records the lookup that failed.
            s.uv(4);
        } else {
            s.uv(4).indeterminate(ROW_UNRESOLVED);
        }
    }
}

/// `list<Root>` of the elements of argument list `l` as built.
fn roots(w: &mut Walk<'_>, s: &mut Stream, l: ArgListId) {
    let views: Vec<ArgView> = w.ast.types.args(l).iter().map(TemplateArg::view).collect();
    s.count(views.len());
    for v in views {
        root(w, s, v);
    }
}

/// A type root `q` that the run built as `written` ([`built_root`]): as
/// [`root`] writes a type, with the left-out facts of `written`.
fn type_root(w: &mut Walk<'_>, s: &mut Stream, q: QualType, written: QualType) {
    s.uv(2);
    let t = w.type_digest(q, false);
    w.absorb_type(s, t, written, None);
    let mut ops = crate::operands::take_met(w);
    ops.extend(crate::operands::of_type(w, q));
    crate::operands::write_inline(w, ops, s);
}

/// One root: an element of a slot's list.
fn root(w: &mut Walk<'_>, s: &mut Stream, v: ArgView) {
    match v {
        ArgView::Expr { expr, profile: None } => {
            s.uv(1);
            crate::expr::child(w, s, expr);
            let met = crate::operands::take_met(w);
            crate::operands::write_inline(w, met, s);
        }
        ArgView::Type(q) => {
            s.uv(2);
            w.write_type(s, q);
            let mut ops = crate::operands::take_met(w);
            ops.extend(crate::operands::of_type(w, q));
            crate::operands::write_inline(w, ops, s);
        }
        ArgView::Template(_) | ArgView::TemplateExpansion { .. } => {
            s.uv(3);
            w.write_arg(s, v);
        }
        // A bare non-type parameter's deduced value; an expression Kiln
        // profiled (a dependent one, which a root from concrete arguments
        // does not hold) is written by its canonical form.
        ArgView::Value { .. } | ArgView::Expr { profile: Some(_), .. } | ArgView::Profile(_) => {
            s.uv(4);
            w.write_arg(s, v);
        }
        // Kiln writes a pack expansion's elements flat in the slot's list
        // (WP-267 review N-5): a pack here is not read.
        ArgView::Pack(_) => {
            s.uv(5).indeterminate(PACK_ROOT);
        }
        ArgView::Null => {
            s.uv(4).indeterminate(ROOT_ARG);
        }
    }
}

/// The second writing of substitution unit `u` (`trace.rs`): as
/// [`write_key`] wrote it, into a traced stream. `None` for a
/// sentinel, whose stream is its cause.
pub(crate) fn again(w: &mut Walk<'_>, u: &Written) -> Option<crate::stream::Recording> {
    let id = u.substitution()?.key?;
    let saved = w.take_unit();
    let mut s = Stream::traced();
    let refs = &w.ast.written_refs;
    let template = refs.subst_key(id).template;
    let row_miss = refs.spec_misses().iter().any(|miss| miss.spec == template);
    stream(w, &mut s, id, row_miss);
    crate::own_spelling::write_unit_list(w, &mut s);
    w.restore_unit(saved);
    Some(s.into_recording())
}

/// The mapped key of substitution unit `u` whose parent's mapped key is
/// `parent` (`None`: a parent of `Root`), formed again (`records.rs`).
pub(crate) fn key_of(w: &Walk<'_>, parent: Option<Key>, part: &SubstPart) -> Key {
    let parent = match (parent, part.root) {
        (Some(p), false) => Parent::Unit(p.id()),
        _ => Parent::Root,
    };
    w.map_rule(Key {
        kind: KeyKind::Substitution,
        parent,
        name: Name::Substitution(part.k),
        disc: Some(part.disc),
    })
}

/// The counters (`spec/digest.md` §12): `digest.substitution.*`, each
/// only when not 0.
pub(crate) fn counters(w: &Walk<'_>, out: &mut Vec<slip_model::Counter>) {
    let c = &w.subst_counts;
    let mut push = |name: String, value: u64| {
        if value != 0 {
            out.push(slip_model::Counter { name: format!("digest.substitution.{name}"), value });
        }
    };
    push("keys".to_owned(), c.keys.iter().sum());
    push("units".to_owned(), c.units.iter().sum());
    for i in 0..c.keys.len() {
        push(format!("keys.{}", kind_word(i)), c.keys[i]);
        push(format!("units.{}", kind_word(i)), c.units[i]);
        push(format!("unkeyed.{}", kind_word(i)), c.unkeyed[i]);
        push(format!("unread.{}", kind_word(i)), c.unread[i]);
    }
    push("empty".to_owned(), c.empty);
    push("local".to_owned(), c.local);
    push("sentinels".to_owned(), c.sentinels);
    push("rows".to_owned(), c.rows.roles.iter().sum());
    push("rows.expanded".to_owned(), c.rows.expanded);
    push("rows.builtin".to_owned(), c.rows.builtin);
    push("rows.dependent".to_owned(), c.rows.dependent);
    for role in RefRole::ALL {
        push(format!("rows.role.{}", role.spelling()), c.rows.roles[role as usize]);
    }
    push("row_miss".to_owned(), c.row_miss);
    push("head_operand".to_owned(), c.head_operand);
    push("folded".to_owned(), c.folded);
    push("row_namespace".to_owned(), c.row_namespace);
    push("unaccounted".to_owned(), c.unaccounted);
    push("unaccounted.none".to_owned(), c.unaccounted_none);
    push("account_disagree".to_owned(), c.account_disagree);
    push("edges".to_owned(), c.edges.iter().flatten().sum());
    for (word, counts) in ["key", "trivial", "unlinked"].into_iter().zip(&c.edges) {
        for (i, &count) in counts.iter().enumerate() {
            push(format!("edges.{word}.{}", kind_word(i)), count);
        }
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::written_refs::SubstKind;

    use super::{SENTINEL, kind_word, slot_of};

    /// A key's unit is named by Kiln's kind number and a sentinel by
    /// [`SENTINEL`]: no kind Kiln has shares the sentinel's name, and each
    /// kind has its own counter slot and word (Kiln WP-4986 added kind 7,
    /// WP-4996 kinds 8 and 9).
    #[test]
    fn kinds_and_the_sentinel_have_distinct_names() {
        for kind in SubstKind::ALL {
            assert_ne!(kind as u64, SENTINEL, "{kind:?}");
            assert_eq!(slot_of(kind), kind as usize, "{kind:?}");
            assert_ne!(kind_word(slot_of(kind)), "unknown", "{kind:?}");
        }
        assert_eq!(kind_word(slot_of(SubstKind::BaseClause)), "base_clause");
        assert_eq!(kind_word(slot_of(SubstKind::VarInit)), "var_init");
        assert_eq!(kind_word(slot_of(SubstKind::ConstexprBody)), "constexpr_body");
    }
}
