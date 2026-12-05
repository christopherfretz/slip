//! Substitution units (`spec/digest.md` §2.5; the `PartialMatch` table
//! stage of `spec/landed/digest/WP-153.md`, WP-267).
//!
//! Kiln keeps, for every completed substitution of a template pattern with
//! concrete arguments, a key in its substitution table (Kiln
//! `spec/ast.md` §18.14) and a **root**: a handle on what the
//! substitution built (§18.14.10). A partial specialisation's argument
//! list is substituted when it is matched; what the names in it bound
//! then is distinct from the selected partial, which the specialisation's
//! unit records. This module writes one derived unit per committed
//! `PartialMatch` key. The root supplies selections and the keyed rows
//! supply name lookups (design 267r §2). Form A also retains the earlier
//! names walk temporarily to audit row coverage.
//!
//! ```text
//! key    := kind 34 substitution, parent Unit(key of D), name 16 substitution(k), disc
//! stream := k: uv, form: uv (1 root), outcome: uv, deduced: list<ArgView>,
//!           slots: list<Slot>, rows: list<Row>
//! Slot   := 0 not reached | 1 failed | 2 list<Root>
//! Root   := 1 expression: child, operands, names
//!         | 2 type: the type's digest, operands, names
//!         | 3 template: ArgView
//!         | 4 value: ArgView
//!         | 5 pack: indeterminate (substitution/pack-root)
//! operands := count, then each entry as an operand unit writes it (§3.7)
//! names  := list<ref>: the declarations the names written in the root's
//!           types bind (Layer S `Slot::Names`), in walk order
//! Row    := entry ordinal, role, flags, entity and found or a tagged cause
//! ```
//!
//! In Form A, a root's sugar also supplies its existing names, including
//! those written in the qualifier of `typename E<typename T::X>::type`
//! (WP-267 review WA-1). Form B replaces that frozen walk with Kiln's
//! per-key completeness account.
//!
//! `D` is the partial specialisation (its first declaration, Kiln's
//! `SubstKey::template`); `disc` is the digest of the key's canonical
//! arguments, written as `keys.rs` `spec_key` writes a specialisation's.
//! A Kiln `Args` slot holds a list (a pack expansion's elements, possibly
//! none), so a reached slot is a list of roots.
//!
//! What the walk cannot read fails closed (§6): the table or its keys off
//! (`substitution/off`), the gaps Kiln reports (`substitution/prefix-keys`,
//! `/module-keys`, `/module-keys-left-out`, `/incomplete`), and a key of a
//! kind this stage does not read (`substitution/kind`, one unit per kind:
//! stages b to e are refusals, not silence). A key of a local `D` (§6.4;
//! none is expected) is counted and fails closed (`substitution/local`).

use std::collections::HashSet;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::types::{ArgView, TemplateArg};
use slip_kiln::kiln::ast::written_refs::{
    REF_DEPENDENT, REF_REVERSED, REF_REWRITTEN, RefRole, RootTag, SPEC_BUILTIN, SUBST_DEPENDENT,
    SUBST_EXPANDED, SubstKeyId, SubstKind, SubstOutcome, Unrecorded,
};
use slip_kiln::kiln::ast::{ArgListId, DeclId};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{DISC_TAG, Key, KeyKind, Name, Parent};

use crate::Cause;
use crate::keys::KeyRes;
use crate::stream::{Hashed, Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart, empty_file, merge};
use crate::walk::{FastMap, Walk};

/// `k` of a partial specialisation's match (WP-153 §3.3).
pub(crate) const PARTIAL_MATCH: u64 = 1;
/// `k` of a sentinel (WP-153 §3.3, §6).
pub(crate) const SENTINEL: u64 = 7;
/// `form` 3: roots, frozen names, and keyed rows (design 267r §3).
const FORM_A: u64 = 3;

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
/// A key of a kind this stage does not read (§6.3, stage z).
pub(crate) const KIND: Cause = Cause::Unaccounted("substitution/kind");
/// A root slot of a tag the walk does not know (Kiln's `RootTag` is
/// non-exhaustive), or not the tag the kind's slots have.
pub(crate) const ROOT_TAG: Cause = Cause::Unaccounted("substitution/root-tag");
/// An argument a root should not hold (a null argument, a missing
/// handle, a `PartialMatch` key without its deduced arguments).
pub(crate) const ROOT_ARG: Cause = Cause::Unaccounted("substitution/root-argument");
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
/// The sugar of a root's type nests deeper than the operand walk reads
/// (`operands::MAX_DEPTH`): the names it binds are not all collected.
pub(crate) const SUGAR_DEPTH: Cause = Cause::Unaccounted("substitution/sugar-depth");
const ROW_MISS: Cause = Cause::Unaccounted("substitution/row-miss");
const ROW_UNRESOLVED: Cause = Cause::Unaccounted("substitution/row-unresolved");
const FOLDED: Cause = Cause::Unaccounted("substitution/folded");
const HEAD_OPERAND: Cause = Cause::Unaccounted("substitution/head-operand");

/// What a substitution unit is (`WrittenPart::substitution`), so that its
/// key can be formed again (`demand::part_key`), its stream written again
/// (`trace.rs`) and its name given (`names.rs`).
#[derive(Clone, Debug)]
pub(crate) struct SubstPart {
    /// `k` of the key's name: [`PARTIAL_MATCH`] or [`SENTINEL`].
    pub k: u64,
    /// The key's discriminator.
    pub disc: Digest,
    /// Kiln's key (`None` for a sentinel).
    pub key: Option<SubstKeyId>,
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
    keys: [u64; 5],
    /// Units written, by kind.
    units: [u64; 5],
    /// Units of a substitution that bound nothing (no root holds a
    /// reference).
    empty: u64,
    /// Keys of a kind this stage does not read, by kind.
    unread: [u64; 5],
    /// Keys of a local `D` (§6.4).
    local: u64,
    /// Units of §6.1 to §6.3.
    sentinels: u64,
    rows: Rows,
    row_miss: u64,
    head_operand: u64,
    folded: u64,
    names_unexplained: u64,
}

#[derive(Debug, Default)]
struct Rows {
    roles: [u64; RefRole::ALL.len()],
    expanded: u64,
    dependent: u64,
    builtin: u64,
    namespace: u64,
}

impl Rows {
    fn add(&mut self, other: &Self) {
        for (total, count) in self.roles.iter_mut().zip(other.roles) {
            *total += count;
        }
        self.expanded += other.expanded;
        self.dependent += other.dependent;
        self.builtin += other.builtin;
        self.namespace += other.namespace;
    }
}

#[derive(Default)]
struct Evidence {
    names: Vec<DeclId>,
    rows: Rows,
    bound: bool,
    folded: bool,
    head_operand: bool,
}

/// The index of `kind` in [`Counts`]' arrays.
fn slot_of(kind: SubstKind) -> usize {
    match kind {
        SubstKind::PartialMatch => 1,
        SubstKind::Satisfaction => 2,
        SubstKind::DefaultArg => 3,
        SubstKind::Alias => 4,
    }
}

/// The counter word of kind index `i`.
fn kind_word(i: usize) -> &'static str {
    match i {
        1 => "partial_match",
        2 => "satisfaction",
        3 => "default_arg",
        4 => "alias",
        _ => "unknown",
    }
}

/// Writes the substitution units of the translation unit (WP-153 §3.2,
/// §6) onto `written`: one per committed `PartialMatch` key whose `D` is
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
    let keys: Vec<(SubstKeyId, SubstKind, DeclId)> =
        w.ast.written_refs.subst_keys().map(|(id, k)| (id, k.kind, k.template)).collect();
    let partials: HashSet<_> = keys
        .iter()
        .filter(|(_, kind, _)| *kind == SubstKind::PartialMatch)
        .map(|&(_, _, template)| template)
        .collect();
    let misses: HashSet<_> = refs.spec_misses().iter().map(|miss| miss.spec).collect();
    let mut pattern_names = FastMap::<DeclId, HashSet<DeclId>>::default();
    if !partials.is_empty() {
        for (_, entry) in refs.iter() {
            if let Some(owner) = entry.enclosing
                && partials.contains(&owner)
                && entry.flags & REF_DEPENDENT == 0
            {
                pattern_names
                    .entry(owner)
                    .or_default()
                    .extend([entry.entity, entry.found].into_iter().flatten());
            }
        }
    }
    let mut unread = [false; 5];
    let mut local = false;
    for (id, kind, template) in keys {
        let i = slot_of(kind);
        w.subst_counts.keys[i] += 1;
        if kind != SubstKind::PartialMatch {
            // §6.3, stage z: counted, and one unit per kind fails closed.
            w.subst_counts.unread[i] += 1;
            unread[i] = true;
            continue;
        }
        // §6.4: a local `D` has no key to be the parent; counted, and the
        // translation unit fails closed (one sentinel), since what its
        // match bound is not read. Not expected: no partial is local.
        if w.is_local(template) {
            w.subst_counts.local += 1;
            local = true;
            continue;
        }
        let u = partial_match(w, id, misses.contains(&template), pattern_names.get(&template));
        written.push(u);
    }
    if local {
        written.push(sentinel(w, LOCAL, "local", &Subject::None, empty_file()));
    }
    for (i, &any) in unread.iter().enumerate() {
        if any {
            let subject = Subject::Uv(i as u64);
            written.push(sentinel(w, KIND, "kind", &subject, empty_file()));
        }
    }
}

/// What follows a sentinel's cause word in its discriminator.
enum Subject {
    None,
    Bytes(Vec<u8>),
    Uv(u64),
}

/// A sentinel (WP-153 §6): key `substitution` / root / `substitution(7)`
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
                parent_kind: None,
                root: true,
                what: Some(what),
            }),
        })),
        cold: Written::make_cold(Some(cause), None),
    }
}

/// The digest of the canonical arguments `args` of a key, written as
/// `keys.rs` `spec_key` writes a specialisation's (in a key's context:
/// the unit and type state put aside, each reference by its mapped key).
fn disc(w: &mut Walk<'_>, args: ArgListId) -> Hashed {
    let saved = w.take_unit();
    let types = w.take_types();
    w.in_key += 1;
    let mut s = Stream::new();
    w.write_args(&mut s, args);
    let h = s.finish(DISC_TAG);
    w.in_key -= 1;
    w.restore_types(types);
    w.restore_unit(saved);
    w.hashed(h)
}

/// The unit of `PartialMatch` key `id` (WP-153 §3.3, §3.4).
fn partial_match(
    w: &mut Walk<'_>,
    id: SubstKeyId,
    row_miss: bool,
    pattern_names: Option<&HashSet<DeclId>>,
) -> Written {
    let key = *w.ast.written_refs.subst_key(id);
    let d = w.entity(key.template);
    let disc = disc(w, key.args);
    let (parent, parent_kind, key_cause) = match w.key(d) {
        KeyRes::Key { id, kind, cause } => (Parent::Unit(id), Some(kind), cause),
        KeyRes::None(c) => (Parent::Root, None, Some(c.unwrap_or(NO_PARENT))),
    };
    let saved = w.take_unit();
    let mut s = Stream::new();
    let evidence = stream(w, &mut s, id, row_miss);
    crate::own_spelling::write_unit_list(w, &mut s);
    let templated = w.unit.has_templated_stream;
    let finished = s.finish(UNIT_TAG);
    w.restore_unit(saved);
    let hashed = w.hashed(finished);
    let unit_key = Key {
        kind: KeyKind::Substitution,
        parent,
        name: Name::Substitution(PARTIAL_MATCH),
        disc: Some(disc.digest),
    };
    let unit_key = w.map_rule(unit_key);
    let key_id = w.key_id(&unit_key);
    // The unit inherits what is wrong with its key (§3.3): `D`'s key, or
    // a key the arguments name.
    let mut cause = hashed.cause;
    for more in [key_cause, disc.cause].into_iter().flatten() {
        cause = Some(merge(cause, more));
    }
    w.subst_counts.units[slot_of(key.kind)] += 1;
    w.subst_counts.rows.add(&evidence.rows);
    w.subst_counts.row_miss += u64::from(row_miss);
    w.subst_counts.head_operand += u64::from(evidence.head_operand);
    w.subst_counts.folded += u64::from(evidence.folded);
    let rows = w.ast.written_refs.subst_rows(id);
    for name in evidence.names {
        if !pattern_names.is_some_and(|names| names.contains(&name))
            && !rows.iter().any(|row| row.entity == Some(name) || row.found == Some(name))
        {
            w.subst_counts.names_unexplained += 1;
        }
    }
    if !evidence.bound {
        w.subst_counts.empty += 1;
    }
    let owner = match parent {
        Parent::Unit(p) => Some(p),
        _ => None,
    };
    Written {
        entity: Some(d),
        read: Some(d),
        key: key_id,
        kind: KeyKind::Substitution,
        digest: hashed.digest,
        class: GroupClass::Derived,
        file: crate::units::origin_file(w, d),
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
                k: PARTIAL_MATCH,
                disc: disc.digest,
                key: Some(id),
                parent_kind,
                root: owner.is_none(),
                what: None,
            }),
        })),
        cold: Written::make_cold(cause, None),
    }
}

/// Writes the stream in the fresh unit state prepared by the caller.
fn stream(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId, row_miss: bool) -> Evidence {
    let key = *w.ast.written_refs.subst_key(id);
    let mut evidence = Evidence::default();
    if row_miss {
        s.indeterminate(ROW_MISS);
    }
    evidence.head_operand = head_has_operand(w, key.template);
    if evidence.head_operand {
        s.indeterminate(HEAD_OPERAND);
    }
    crate::operands::begin_inline(w);
    let refs = w.op_refs;
    s.uv(PARTIAL_MATCH).uv(FORM_A);
    s.uv(match key.outcome {
        SubstOutcome::Substituted => 1,
        SubstOutcome::Unsatisfied => 2,
    });
    match key.deduced() {
        Some(l) => w.write_args(s, l),
        None => {
            s.count(0).indeterminate(ROOT_ARG);
        }
    }
    let slots = w.ast.written_refs.subst_root(id).to_vec();
    s.count(slots.len());
    let was_root = std::mem::replace(&mut w.in_root, true);
    for slot in slots {
        match slot.tag {
            RootTag::NotReached => {
                s.uv(0);
            }
            RootTag::Failed => {
                s.uv(1);
            }
            // A `PartialMatch` slot is an argument list (Kiln §18.14.10).
            RootTag::Args => {
                s.uv(2);
                match slot.as_args() {
                    Some(l) => roots(w, s, l, &mut evidence.names),
                    None => {
                        s.count(0).indeterminate(ROOT_ARG);
                    }
                }
            }
            _ => {
                s.uv(2).count(0).indeterminate(ROOT_TAG);
            }
        }
    }
    w.in_root = was_root;
    evidence.folded = w.unit.operands.folded;
    if evidence.folded {
        s.indeterminate(FOLDED);
    }
    evidence.bound = w.op_refs != refs;
    write_rows(w, s, id, &mut evidence.rows);
    evidence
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
/// stream. A namespace is only a qualifier (digest §2.4 L1).
fn write_rows(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId, counts: &mut Rows) {
    let ast = w.ast;
    let rows = ast.written_refs.subst_rows(id);
    let namespace = |d: DeclId| {
        matches!(ast.decls.get(d).kind(), DeclKind::Namespace | DeclKind::NamespaceAlias)
    };
    let kept: Vec<_> = rows.iter().filter(|row| !row.entity.is_some_and(namespace)).collect();
    counts.namespace = (rows.len() - kept.len()) as u64;
    s.count(kept.len());
    let mut ordinals = FastMap::default();
    for row in kept {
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
        if let Some(entity) = row.entity {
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
        } else {
            s.uv(4).indeterminate(ROW_UNRESOLVED);
        }
    }
}

/// `list<Root>` of the elements of argument list `l` as built.
fn roots(w: &mut Walk<'_>, s: &mut Stream, l: ArgListId, names: &mut Vec<DeclId>) {
    let views: Vec<ArgView> = w.ast.types.args(l).iter().map(TemplateArg::view).collect();
    s.count(views.len());
    for v in views {
        root(w, s, v, names);
    }
}

/// One root: an element of a slot's list.
fn root(w: &mut Walk<'_>, s: &mut Stream, v: ArgView, names: &mut Vec<DeclId>) {
    match v {
        ArgView::Expr { expr, profile: None } => {
            s.uv(1);
            let limited = begin_names(w);
            crate::expr::child(w, s, expr);
            let met = crate::operands::take_met(w);
            crate::operands::write_inline(w, met, s);
            write_names(w, s, limited, names);
        }
        ArgView::Type(q) => {
            s.uv(2);
            let limited = begin_names(w);
            w.write_type(s, q);
            let mut ops = crate::operands::take_met(w);
            ops.extend(crate::operands::of_type(w, q));
            crate::operands::write_inline(w, ops, s);
            write_names(w, s, limited, names);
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

/// Starts collecting the declarations the names in a root's types bind
/// (`Walk::subst_names`, filled by `operands::consume` from Layer S's
/// `Slot::Names`): the root's own type, the types its expressions hold
/// and, through them, every qualifier and argument list written in that
/// sugar, stopping where `operands::scan` stops (a substituted
/// parameter's replacement, a typedef's or alias's underlying type, a
/// deduced type). The scan-depth flag before, which [`write_names`] puts
/// back.
fn begin_names(w: &mut Walk<'_>) -> bool {
    w.subst_names = Some(Vec::new());
    std::mem::replace(&mut w.op_scan_limited, false)
}

/// Writes what [`begin_names`] collected: `list<ref>`, in walk order (the
/// names a root's sugar binds, `spec/digest.md` §2.5; a canonical type
/// that stays the same while a name in its sugar binds another
/// declaration, WP-267 review WA-1). A walk cut by the scan depth is
/// indeterminate ([`SUGAR_DEPTH`]).
fn write_names(w: &mut Walk<'_>, s: &mut Stream, limited: bool, collected: &mut Vec<DeclId>) {
    let names = w.subst_names.take().unwrap_or_default();
    let cut = std::mem::replace(&mut w.op_scan_limited, limited);
    w.op_scan_limited |= cut;
    s.count(names.len());
    collected.extend_from_slice(&names);
    for d in names {
        w.write_ref(s, d);
    }
    if cut {
        s.indeterminate(SUGAR_DEPTH);
    }
}

/// The second writing of substitution unit `u` (`trace.rs`): as
/// [`partial_match`] wrote it, into a traced stream. `None` for a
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
    for i in 0..5 {
        push(format!("keys.{}", kind_word(i)), c.keys[i]);
        push(format!("units.{}", kind_word(i)), c.units[i]);
        push(format!("unread.{}", kind_word(i)), c.unread[i]);
    }
    push("empty".to_owned(), c.empty);
    push("local".to_owned(), c.local);
    push("sentinels".to_owned(), c.sentinels);
    push("rows".to_owned(), c.rows.roles.iter().sum());
    push("rows.expanded".to_owned(), c.rows.expanded);
    push("rows.builtin".to_owned(), c.rows.builtin);
    push("rows.dependent".to_owned(), c.rows.dependent);
    push("rows.namespace".to_owned(), c.rows.namespace);
    for role in RefRole::ALL {
        push(format!("rows.role.{}", role.spelling()), c.rows.roles[role as usize]);
    }
    push("row_miss".to_owned(), c.row_miss);
    push("head_operand".to_owned(), c.head_operand);
    push("folded".to_owned(), c.folded);
    push("names_unexplained".to_owned(), c.names_unexplained);
}
