//! Operand units (`spec/digest.md` §2.4, `spec/digest-kinds.md` §11.11,
//! WP-156; the design is `spec/landed/digest/WP-153.md` §3.7 as ruled in
//! its §13.2).
//!
//! The digest writes a type by its canonical form and a constant by its
//! value, so a name inside an expression that only such a type or value
//! holds (`decltype(make(x))`, `arr<char, sizeof(make(x))>`) is written
//! nowhere. The operand unit of a unit writes those expressions: key kind
//! `operands` (35), parent the unit's key, name `operands` (17), no
//! discriminator; derived, in the derived group of the parent's file.
//!
//! # What is collected
//!
//! The **holders** of a written type or argument list (B4): a
//! declaration's written type (return, each parameter before adjustment,
//! variable, field, typedef and alias, base specifier, friend), a default
//! type template argument, the argument list as written of an explicit or
//! partial specialisation and of an explicit instantiation; in an
//! expression, the template arguments and qualifier of a reference to a
//! declaration, of a member expression and of a concept-id, and the
//! written type of a cast, `sizeof`, `alignof`, `typeid`, a type trait,
//! `new`, a compound literal; a nested-name-specifier that names a type.
//! Inside a holder's written type ([`scan`]) the **operands** are: site 1
//! `decltype(e)`, site 2 `typeof(e)`, site 4 an expression template
//! argument, site 6 `noexcept(e)` of a function type, site 8 the argument
//! list as written of an alias specialisation. The walk of a written type
//! stops at what a name denotes (a typedef's or alias's underlying type, a
//! substituted parameter's replacement, a deduced type, a class): only
//! what is written is read, never the type of an expression (S3).
//!
//! # Groups
//!
//! The operand unit of an entity's unit reads every declaration of the
//! entity in declaration order (B2): each declaration's signature
//! ([`signature`]) is a group; the declaration the unit's stream is read
//! from also holds, after its signature, what the stream's walk met in
//! expressions and in the declarations it writes in place (locals, the
//! members of a local class, a lambda's parameters), in walk order
//! ([`expr_node`], [`decl`]). A part (a resolved or `default_argument`
//! unit) has one group: what its stream met. A group with no written
//! operand is not written; a unit with none has no operand unit.
//!
//! # An entry
//!
//! An operand is written in the parent's state (S6), after the parent's
//! stream: `uv` its site, then the expression walk (`expr::child`), or for
//! site 8 the canonical form of each argument (`Walk::write_args`). An
//! operand of sites 1, 2, 4 and 6 is written only if its walk writes a
//! reference to an entity (S5: `Walk::op_refs` moved) or is
//! indeterminate; site 8 always (B5). An instantiation-dependent operand
//! is not written as one (its instantiation's is the specialisation's),
//! but the holders inside it whose own operands are not
//! instantiation-dependent are (`W<sizeof(make(x))>` in
//! `decltype(t, W<sizeof(make(x))>())`): [`dependent`] walks it for them
//! (WP-156 fix round 2, X4–X6). A holder met while an entry is walked
//! gives its operands as entries of their own, right after that entry
//! (S7).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget, VarPlaceholder};
use slip_kiln::kiln::ast::expr::{
    ExprDeps, ExprFlags, ExprKind as K, GenericControl, TypeidOperand,
};
use slip_kiln::kiln::ast::friend_form::{FriendFormAnswer, FriendFormKind};
use slip_kiln::kiln::ast::templates::Requirement;
use slip_kiln::kiln::ast::types::{ArgView, ExcSpec, ExprOperand};
use slip_kiln::kiln::ast::written_refs::{
    QualLink, RefRole, SpecMissFrame, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::ast::{
    ArgListId, Ast, DeclId, ExprId, NnsId, QualType, RawId, TemplateParamListId,
};
use slip_kiln::kiln::source::Loc;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent};

use crate::Cause;
use crate::stream::{Causes, Hashed, Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart, empty_file};
use crate::walk::Walk;
use ledger::{Claim, FastMap, Range, Trigger};

pub(crate) mod census;
pub(crate) mod ledger;
mod slots;

pub(crate) use slots::{Part, Slot, arg_slots, nns_slots, slots};

/// The sites (digest-kinds §11.11). Site 3 is used only by substitution
/// roots. Sites 5 and 7 are reserved.
pub(crate) const DECLTYPE: u8 = 1;
pub(crate) const TYPEOF: u8 = 2;
pub(crate) const BOUND: u8 = 3;
pub(crate) const EXPR_ARG: u8 = 4;
pub(crate) const NOEXCEPT: u8 = 6;
pub(crate) const ALIAS_ARGS: u8 = 8;
/// Site 9: a written name no stream of its unit walked (WP-156 fix round
/// 3, L5): the entity it names.
pub(crate) const NAME: u8 = 9;
/// The entry of a holder Kiln does not keep ([`Op::Unkept`]): no site,
/// indeterminate.
pub(crate) const UNKEPT: u8 = 0;

/// How deep a written type is followed (a written type is never this
/// deep; the bound keeps a malformed one finite).
pub(crate) const MAX_DEPTH: u32 = 512;

/// How many entries one operand unit writes at most: past it the unit is
/// indeterminate (never met: an entry's nested entries are its own
/// subexpressions' holders).
const MAX_ENTRIES: usize = 1 << 20;

/// The cause of an operand unit past [`MAX_ENTRIES`] or a written type past
/// [`MAX_DEPTH`].
const TOO_MANY: Cause = Cause::Unaccounted("operands/limit");

/// A splice (`[: e :]`, P2996) in a written type or nested-name-specifier:
/// its operand is not read (the expression walk makes a splice
/// unsupported too).
pub(crate) const SPLICE: Cause = Cause::Unsupported("operands/splice");

/// A friend read from a module image (WP-156 fix round 2): Kiln carries
/// no friend-form row there (Kiln `spec/ast.md` §23.4), so whether its
/// qualifier or template arguments hold an operand is not known.
pub(crate) const FRIEND_FORM: Cause = Cause::Unsupported("kiln/friend-form-not-carried");

/// A pattern's `_BitInt(e)` (`DependentBitInt`, WP-156 fix round 2, X8):
/// Kiln keeps its width as a profile, never the expression as written
/// (`docs/requests/KT1-written-placeholder-and-qualifier.md`). A
/// `_BitInt(N)` outside a pattern keeps a number: its names are the
/// ledger's (L3) and its type names L4's trigger T3's.
pub(crate) const BIT_INT: Cause = Cause::Unsupported("kiln/bit-int-width");

/// A lambda or a statement expression inside an instantiation-dependent
/// operand (`decltype(t, [] { ... }())` in a pattern's signature): its
/// body's declarations and statements are not walked for holders
/// ([`dependent`]).
pub(crate) const DEPENDENT_BODY: Cause = Cause::Unsupported("operands/dependent-body");

/// Kiln noted a substitution it could not record (Kiln `spec/ast.md`
/// §18.9.1/§18.9.4, WP-3919/WP-3920: `WrittenRefs::spec_misses()`): for
/// instance, a dependent type written through a macro whose occurrences
/// share one expansion location and cannot be disambiguated. Every miss
/// is owed (design 231r §4): the unit it maps to pays it when it is
/// decided ([`ledger::Ledger::pay_gap`]), else `<order>` does
/// ([`ledger::Ledger::order_gaps`]). No filter decides whether a miss
/// counts. This class is the gate: a debtor owes it when one of its
/// misses is not in a discarded substitution ([`discarded`]); else it
/// owes [`SPEC_MISS_DISCARDED`].
pub(crate) const SPEC_MISS: Cause = Cause::Unsupported("kiln/spec-row-miss");

/// The same miss when Kiln declares every miss the debtor owes inside a
/// substitution that was discarded or failed with no key made
/// ([`discarded`]; `spec/digest.md` §2.4, WP-350): Kiln's declared
/// incompleteness, which the `verified-by-outcome` tier may waive on an
/// operand unit (`spec/verify.md` §4 step 5). It is owed exactly where
/// [`SPEC_MISS`] would be, so no miss is dropped.
pub(crate) const SPEC_MISS_DISCARDED: Cause = Cause::Unaccounted("kiln/spec-row-miss");

/// Whether Kiln's frame of a miss (Kiln `spec/ast.md` §18.9.4, WP-4788)
/// says it happened inside a substitution that was discarded or failed
/// before any key was made, so nothing it formed is kept. Every other
/// frame stays a gate: a real instantiation, the fail-closed `Unknown`, a
/// key-less frame and a repeat of a committed key. The match names every
/// frame and has no wildcard, so a frame Kiln adds later does not compile
/// until it is classified here.
pub(crate) fn discarded(frame: SpecMissFrame) -> bool {
    match frame {
        SpecMissFrame::DiscardedNoKey => true,
        SpecMissFrame::Instantiation
        | SpecMissFrame::Unknown
        | SpecMissFrame::KeylessFrame
        | SpecMissFrame::CommittedRepeat => false,
    }
}

/// The cause a debtor of misses owes: [`SPEC_MISS_DISCARDED`] when every
/// miss it owes is [`discarded`], else [`SPEC_MISS`].
pub(crate) fn miss_cause(all_discarded: bool) -> Cause {
    if all_discarded { SPEC_MISS_DISCARDED } else { SPEC_MISS }
}

/// One operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    /// Sites 1, 2, 4, 6: the expression.
    Expr(u8, ExprId),
    /// Site 8: the argument list as written of an alias specialisation.
    Alias(ArgListId),
    /// A holder whose operands Kiln does not keep (fails closed): the
    /// entry is indeterminate for the cause.
    Unkept(Cause),
    /// Site 9 (L5): a written name of the unit that no stream of it
    /// walked, by the entity it names, its entry (the trace's mark), and
    /// the declaration that holds it here (the row's holder; a
    /// specialisation's own row is held by its specialisation), which
    /// [`self_contained`] reads.
    Name(DeclId, WrittenRefId, Option<DeclId>),
    /// Site 9 (L5): a specialisation's own row that names nothing
    /// ([`ledger::Bare`]) and that no stream of its unit walked, by its
    /// pattern entry (WP-156 fix round 5, the coordinator's ruling 1).
    Bare(WrittenRefId, ledger::Bare),
}

impl Op {
    /// The written-reference entry of a site-9 entry.
    fn named_entry(self) -> Option<WrittenRefId> {
        match self {
            Op::Name(_, r, _) | Op::Bare(r, _) => Some(r),
            Op::Expr(..) | Op::Alias(_) | Op::Unkept(_) => None,
        }
    }

    /// The site-9 entry of ledger row `row`, held by `held`.
    fn of_row(ast: &Ast, row: &ledger::Row, held: Option<DeclId>) -> Op {
        match (row.entity, row.spec) {
            (Some(d), _) => Op::Name(d, row.entry, held),
            (None, Some(x)) => Op::Bare(row.entry, ledger::bare(ast.written_refs.spec(x))),
            (None, None) => unreachable!("a row of the main table has an entity (L1)"),
        }
    }
}

/// A group of site-9 entries written ahead of its unit's stream
/// (`<order>`'s, [`order_names`]): how many, the stream, and where each
/// entry begins in it with its written name's location (the trace's
/// marks, `spec/verify.md` §6.1).
#[derive(Debug)]
pub(crate) struct Names {
    count: usize,
    stream: Stream,
    marks: Vec<(usize, Loc)>,
}

/// Inline small set of covered first declarations for one unit (WP-210):
/// 99%+ of units have 1-2 covered declarations, avoiding a `HashSet` heap
/// allocation on every unit and part.
#[derive(Debug, Default)]
struct SmallCovered {
    inline: [Option<DeclId>; 4],
    len: u8,
    overflow: Vec<DeclId>,
}

impl SmallCovered {
    fn insert(&mut self, d: DeclId) {
        if self.contains(d) {
            return;
        }
        let n = usize::from(self.len);
        if n < self.inline.len() {
            self.inline[n] = Some(d);
            self.len += 1;
        } else {
            self.overflow.push(d);
        }
    }

    #[inline]
    fn contains(&self, d: DeclId) -> bool {
        let n = usize::from(self.len);
        for slot in &self.inline[..n] {
            if *slot == Some(d) {
                return true;
            }
        }
        self.overflow.contains(&d)
    }

    #[inline]
    fn clear(&mut self) {
        self.inline = [None; 4];
        self.len = 0;
        if self.overflow.capacity() > 16 {
            self.overflow = Vec::new();
        } else {
            self.overflow.clear();
        }
    }
}

/// The operand state of the unit being written (`UnitState::operands`).
#[derive(Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of one unit's walk, each read by its own rule"
)]
pub(crate) struct State {
    /// The unit has an operand unit to collect ([`begin`]).
    on: bool,
    /// The first declarations whose declarations the groups read (the
    /// entity's, and its templates' patterns'): [`decl`] leaves them out.
    covered: SmallCovered,
    /// Non-empty signature groups other than `own`, packed into one flat
    /// buffer with `(start, end)` slices (zero heap allocation when empty;
    /// WP-210).
    ops: Vec<Op>,
    group_slices: Vec<(u32, u32)>,
    /// Index in `group_slices` where `own_ops` sits in declaration order.
    own_pos: u32,
    /// Operands of the stream's own group (`from`'s signature plus stream
    /// operands).
    own_ops: Vec<Op>,
    /// While an entry is walked: the operands it holds (S7).
    nested: Option<Vec<Op>>,
    /// Above 0 while an entry is walked (`Walk::write_ref`).
    pub(crate) writing: u32,
    /// The unit read a [`Slot::Folded`] (Layer S): a value Kiln computed
    /// from an expression it does not keep (L4's trigger T3).
    pub(crate) folded: bool,
    /// The unit's walk met a `new` expression (L4's trigger T4: a `new`
    /// of a constrained placeholder keeps the deduced type alone).
    news: bool,
    /// Collected for the numbering of an owner (`local::compute`), whose
    /// streams are no unit's: the entries are walked so that the local
    /// types and objects in them are numbered ([`number`]).
    numbering: bool,
    /// Whether this unit has any joined ledger row that `mark` can meet
    /// (WP-210): skips `mark` entirely on units with no joined rows.
    need_marks: bool,
    /// Whether this unit has any `Bare` (`entity == None`) ledger row
    /// (WP-210): avoids pushing `(loc, None)` on every expression when none.
    need_bare_marks: bool,
    /// The entity of the unit (the owner's, for a part): whose entries of
    /// the ledger [`finish`] decides (L2).
    entity: Option<DeclId>,
    /// The declaration the unit's stream is read from; `None` for a part.
    from: Option<DeclId>,
    /// Which part this is, for a part ([`set_part`]).
    part: Option<ledger::PartOf>,
    /// The name expressions the unit's kept streams wrote (L3): the
    /// location and declaration of each `DeclRefExpr` and `MemberExpr`,
    /// and of an operator call's callee ([`mark`]); and, with `None`, the
    /// location of every expression they wrote, which a row that names
    /// nothing ([`ledger::Bare`]) meets.
    marks: Vec<(Loc, Option<DeclId>)>,
}

impl State {
    /// Resets all fields while keeping modest `Vec` capacities for reuse in
    /// `Walk::unit_pool` (WP-210).
    /// The destructuring names every field, so one added to the struct
    /// fails to compile here until its reset is written.
    pub(crate) fn clear_for_pool(&mut self) {
        let State {
            on,
            covered,
            ops,
            group_slices,
            own_pos,
            own_ops,
            nested,
            writing,
            folded,
            news,
            numbering,
            need_marks,
            need_bare_marks,
            entity,
            from,
            part,
            marks,
        } = self;
        *on = false;
        covered.clear();
        if ops.capacity() > 64 {
            *ops = Vec::new();
        } else {
            ops.clear();
        }
        if group_slices.capacity() > 16 {
            *group_slices = Vec::new();
        } else {
            group_slices.clear();
        }
        *own_pos = 0;
        if own_ops.capacity() > 64 {
            *own_ops = Vec::new();
        } else {
            own_ops.clear();
        }
        *nested = None;
        *writing = 0;
        *folded = false;
        *news = false;
        *numbering = false;
        *need_marks = false;
        *need_bare_marks = false;
        *entity = None;
        *from = None;
        *part = None;
        if marks.capacity() > 256 {
            *marks = Vec::new();
        } else {
            marks.clear();
        }
    }
}

/// Why a site-9 entry was written (compact key for [`Counts`]; WP-210).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum NameWhy {
    Unmet,
    Unjoined,
    T1,
    T1b,
    T2,
    T3,
    T4,
    T5,
    T6,
}

impl NameWhy {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Unmet => "unmet",
            Self::Unjoined => "unjoined",
            Self::T1 => "t1",
            Self::T1b => "t1b",
            Self::T2 => "t2",
            Self::T3 => "t3",
            Self::T4 => "t4",
            Self::T5 => "t5",
            Self::T6 => "t6",
        }
    }

    const fn of_trigger(t: Trigger) -> Self {
        match t {
            Trigger::T1b => Self::T1b,
            Trigger::T2 => Self::T2,
            Trigger::T4 => Self::T4,
            Trigger::T5 => Self::T5,
        }
    }
}

/// The counters of `spec/digest.md` §12 for operand units (WP-156 item 9).
#[derive(Debug, Default)]
pub(crate) struct Counts {
    pub units: u64,
    /// Written operands by site (index: the site).
    pub sites: [u64; 10],
    /// L6: the entries no unit decided (`<order>` is then indeterminate).
    pub unclaimed: u64,
    /// L6: the entries deferred to a part that was never written.
    pub undemanded: u64,
    /// Operands of sites 1, 2, 4, 6 whose walk wrote no reference (S5).
    pub unreferenced: u64,
    /// Instantiation-dependent operands, not written.
    pub dependent: u64,
    /// Declarations whose type a placeholder deduced: not read (S3).
    pub deduced: u64,
    /// Entries of a holder Kiln does not keep ([`Op::Unkept`]).
    pub unkept: u64,
    /// Rows of a holder no stream reads ([`ledger::unread_holder`]) that
    /// no trigger wrote: each makes its unit's operand unit indeterminate
    /// ([`UNREAD`]), never claimed silently (`names.unread`).
    pub unread: u64,
    /// Site-9 entries grouped by compact enum key (WP-210), materialized to
    /// counter strings once in [`counters`].
    name_entries: FastMap<(NameWhy, RefRole, Option<DeclKind>), u64>,
    /// Written site-9 entries that are specialisation rows (`names.spec`).
    spec_rows: u64,
    /// Skipped self-contained site-9 entries (`names.self_contained`).
    self_contained: u64,
}

impl Counts {
    /// One site-9 entry of role `role` held by a declaration of kind
    /// `holder` (`None`: no holder), written as `why` (`unmet`, or the
    /// trigger: `t1` ... `t5`).
    fn name(&mut self, why: NameWhy, role: RefRole, holder: Option<DeclKind>) {
        *self.name_entries.entry((why, role, holder)).or_insert(0) += 1;
    }

    /// One more written site-9 entry that is a specialisation's own row
    /// (Kiln §18.9; `names.spec`), when `row` is one.
    fn spec_row(&mut self, row: &ledger::Row) {
        if row.spec.is_some() {
            self.spec_rows += 1;
        }
    }

    /// Materialises the `names.<key>` counters (identical to WP-156's
    /// `BTreeMap<String, u64>`).
    fn name_counters(&self) -> BTreeMap<String, u64> {
        let mut out: BTreeMap<String, u64> = BTreeMap::new();
        for (&(why, role, holder), &n) in &self.name_entries {
            let holder = holder.map_or_else(|| "none".to_owned(), |k| snake(&format!("{k:?}")));
            let role = snake(&format!("{role:?}"));
            let why_s = why.as_str();
            let mut bump = |k: String| *out.entry(k).or_insert(0) += n;
            if matches!(why, NameWhy::Unmet | NameWhy::Unjoined) {
                bump(why_s.to_owned());
                bump(format!("{why_s}.{role}.{holder}"));
            } else {
                bump(format!("trigger.{why_s}"));
            }
            bump(format!("role.{role}"));
            bump(format!("holder.{holder}"));
        }
        if self.spec_rows != 0 {
            out.insert("spec".to_owned(), self.spec_rows);
        }
        if self.self_contained != 0 {
            out.insert("self_contained".to_owned(), self.self_contained);
        }
        out
    }
}

/// A kind's name as a counter's word (`spec/digest.md` §12: `[a-z0-9_]`):
/// `CXXRecord` is `cxx_record`, `UdSuffix` is `ud_suffix`.
fn snake(name: &str) -> String {
    let b = name.as_bytes();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, &c) in b.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let after_lower = i > 0 && !b[i - 1].is_ascii_uppercase();
            let before_lower = i > 0 && b.get(i + 1).is_some_and(u8::is_ascii_lowercase);
            if after_lower || (before_lower && b[i - 1].is_ascii_uppercase()) {
                out.push('_');
            }
            out.push(char::from(c.to_ascii_lowercase()));
        } else if c.is_ascii_alphanumeric() {
            out.push(char::from(c));
        } else {
            out.push('_');
        }
    }
    out
}

/// Whether the walk collects operands now: the unit has an operand unit
/// and what is written goes into its own stream (while an owner is
/// numbered, into the owner's stream).
pub(crate) fn collecting(w: &Walk<'_>) -> bool {
    let st = &w.unit.operands;
    st.on
        && if st.numbering {
            w.unit_level()
                && w.unit.expr.profile.is_none()
                && !w.unit.local.detached
                // A guard: a stream walked and dropped
                // (`demand::immediates`, a tied candidate in
                // `units::read_decl`) starts from a fresh unit state
                // (`Walk::take_unit`), whose operand state is off, so no
                // fixture reaches this test with `dropped` above 0 and
                // the state on. Removing it (mutation R11, WP-156 fix
                // round 1) changes no unit of the digest suites
                // (`differ/_/operands-dropped-walk` is the shape).
                && w.dropped == 0
        } else {
            w.in_own_stream()
        }
}

/// Whether the counters count now: not while an owner is numbered.
fn counting(w: &Walk<'_>) -> bool {
    !crate::local::numbering_mode(w)
}

/// The group of declaration `x` of a unit's entity ([`begin`]): its
/// [`signature`], but none for a friend class template's own
/// redeclaration, whose head operands belong to the friend's unit
/// (`friend_form`), not the target's (WP-211, MF-A).
fn group_signature(w: &mut Walk<'_>, x: DeclId, out: &mut Vec<Op>) {
    if ledger::redeclaring_friend(w.ast, x).is_none() {
        signature(w, x, true, out);
    }
}

/// Starts the operand unit of the unit of entity `e` being written (its
/// state fresh): `from`, the declaration an entity's or content-keyed
/// unit's stream is read from, gives the groups of every declaration of
/// `e` ([`signature`]); `None` for a part, whose one group is what its
/// stream meets.
pub(crate) fn begin(w: &mut Walk<'_>, e: DeclId, from: Option<DeclId>) {
    let ast = w.ast;
    // Reuse the pooled `State` buffers instead of dropping and reallocating
    // `marks`/`ops`/`own_ops` on every unit (WP-210).
    let mut covered = std::mem::take(&mut w.unit.operands.covered);
    covered.clear();
    covered.insert(ast.entity_key(e));
    let mut ops = std::mem::take(&mut w.unit.operands.ops);
    ops.clear();
    let mut group_slices = std::mem::take(&mut w.unit.operands.group_slices);
    group_slices.clear();
    let mut own_ops = std::mem::take(&mut w.unit.operands.own_ops);
    own_ops.clear();
    let mut marks = std::mem::take(&mut w.unit.operands.marks);
    marks.clear();
    let mut own_pos: Option<u32> = None;
    // L4's T3 and T4 marks read while the signatures are built belong to
    // this unit (the state they are set on is the one replaced below).
    w.unit.operands.folded = false;
    w.unit.operands.news = false;
    let single_decl = ast.decls.redecl(e).is_none()
        && ast.template_info(e).and_then(|i| i.pattern).is_none()
        && (w.unit.definition || !crate::units::instantiated_out_of_line(w, e));
    if let Some(from) = from {
        if single_decl {
            if e == from {
                own_pos = Some(0);
                group_signature(w, e, &mut own_ops);
            } else {
                group_signature(w, e, &mut ops);
                if !ops.is_empty() {
                    group_slices.push((0, u32::try_from(ops.len()).expect("ops fit in u32")));
                }
            }
        } else {
            let mut decls = w.redecls(e);
            decls.reverse();
            for &x in &decls {
                covered.insert(ast.entity_key(x));
                if let Some(p) = ast.template_info(x).and_then(|i| i.pattern) {
                    covered.insert(ast.entity_key(p));
                }
            }
            for &x in &decls {
                if x == from {
                    own_pos = Some(u32::try_from(group_slices.len()).expect("groups fit in u32"));
                    group_signature(w, x, &mut own_ops);
                } else {
                    let start = u32::try_from(ops.len()).expect("ops fit in u32");
                    group_signature(w, x, &mut ops);
                    let end = u32::try_from(ops.len()).expect("ops fit in u32");
                    if end > start {
                        group_slices.push((start, end));
                    }
                }
            }
        }
    } else if !single_decl {
        // Part units (`from == None`) still cover `e`'s redeclarations and
        // template patterns so `decl()` skips them if visited.
        for x in w.redecls(e) {
            covered.insert(ast.entity_key(x));
            if let Some(p) = ast.template_info(x).and_then(|i| i.pattern) {
                covered.insert(ast.entity_key(p));
            }
        }
    }
    let own_pos =
        own_pos.unwrap_or_else(|| u32::try_from(group_slices.len()).expect("groups fit in u32"));
    let numbering = crate::local::numbering_mode(w);
    let entity = w.entity(e);
    let (need_marks, need_bare_marks) = if numbering {
        (false, false)
    } else if from.is_some() {
        match w.ledger.as_ref() {
            Some(book) => {
                book.slice(entity).map_or((false, false), |s| (s.has_joined(), s.has_bare()))
            }
            None => (true, true),
        }
    } else {
        // Updated by `set_part` if this part has deferred rows.
        (false, false)
    };
    let (folded, news) = (w.unit.operands.folded, w.unit.operands.news);
    w.unit.operands = State {
        on: true,
        covered,
        ops,
        group_slices,
        own_pos,
        own_ops,
        nested: None,
        writing: 0,
        folded,
        news,
        numbering,
        need_marks,
        need_bare_marks,
        entity: Some(entity),
        from,
        part: None,
        marks,
    };
}

/// Says which part the unit begun with `from` `None` is
/// (`demand::write_part`): what [`finish`] decides of the entries its
/// owner deferred (L3).
pub(crate) fn set_part(w: &mut Walk<'_>, part: ledger::PartOf) {
    w.unit.operands.part = Some(part);
    if w.unit.operands.numbering || part == ledger::PartOf::Other {
        w.unit.operands.need_marks = false;
        w.unit.operands.need_bare_marks = false;
        return;
    }
    let (need_marks, need_bare_marks) = match (w.unit.operands.entity, w.ledger.as_ref()) {
        (Some(e), Some(book)) => {
            if let Some(slice) = book.slice(e) {
                let mut joined = false;
                let mut bare = false;
                for r in &book.rows[slice.range()] {
                    if matches!(r.claim(), Claim::Deferred(q) | Claim::ByPart(q) if q == part) {
                        joined = true;
                        if r.entity.is_none() {
                            bare = true;
                        }
                    }
                }
                (joined, bare)
            } else {
                (false, false)
            }
        }
        (Some(_), None) => (true, true),
        (None, _) => (false, false),
    };
    w.unit.operands.need_marks = need_marks;
    w.unit.operands.need_bare_marks = need_bare_marks;
}

/// The hook of `expr::write_node` (L3): records the name expression `e`
/// written in a kept stream of the unit (its own, or an operand entry's;
/// those of an entry that is not written are dropped, [`entry`]). A
/// stream walked and dropped, or for the numbering of an owner, has a
/// state of its own, which no [`finish`] reads.
pub(crate) fn mark(w: &mut Walk<'_>, e: ExprId) {
    if !w.unit.operands.need_marks || !collecting(w) {
        return;
    }
    mark_node(w, e);
}

/// [`mark`] of a node a profile writes in a friend class template's own
/// head (`Walk::head_claims`, WP-126 fix round 3): only straight in that
/// stream, not in a key or a type digest the head's write computes.
pub(crate) fn mark_in_head(w: &mut Walk<'_>, e: ExprId) {
    if w.head_claims && w.unit.operands.need_marks && w.in_key == 0 && w.type_nesting == 0 {
        mark_node(w, e);
    }
}

/// What [`mark`] records of name expression `e`.
fn mark_node(w: &mut Walk<'_>, e: ExprId) {
    let ast = w.ast;
    let n = ast.exprs.get(e);
    // Any expression that is not instantiation-dependent: what a row
    // that names nothing meets (a built-in operator at its token, WP-156
    // fix round 5). A pattern's own expression at that location (a
    // template's stream, whose rows of a template-keyed specialisation
    // its unit holds) is not the specialisation's.
    if w.unit.operands.need_bare_marks && !n.deps().contains(ExprDeps::INSTANTIATION) {
        w.unit.operands.marks.push((n.loc(), None));
    }
    match n.kind() {
        K::DeclRefExpr | K::MemberExpr => {
            let d = ast.exprs.decl(e);
            w.unit.operands.marks.push((n.loc(), Some(d)));
        }
        // The operator join (Kiln §18.13.7): the entry is at the call's
        // location and names the callee's function. Its callee
        // `DeclRefExpr` is at the same token and is marked as it is
        // written; this marks the call when the callee is reached
        // otherwise.
        K::CXXOperatorCallExpr => {
            if let Some(d) = callee(ast, e) {
                w.unit.operands.marks.push((n.loc(), Some(d)));
            }
        }
        // Stage 6c of the operator join (Kiln §18.13.7): a new- or
        // delete-expression's entry names the function it selected, and
        // its qualified name begins at the expression's location (its
        // `::`, else its keyword; `decide` reads `qualified_lo` for an
        // `Operator` entry).
        K::CXXNewExpr => {
            if let Some(d) = ast.exprs.new_extra(e).operator_new {
                w.unit.operands.marks.push((n.loc(), Some(d)));
            }
        }
        K::CXXDeleteExpr => {
            if let Some(d) = ast.exprs.operator_delete(e) {
                w.unit.operands.marks.push((n.loc(), Some(d)));
            }
        }
        // A concept-id's entry (role `Concept`) is at the concept's name,
        // where its `ConceptSpecializationExpr` is; `a` the concept (WP-156
        // fix round 4, the coordinator's ruling 2).
        K::ConceptSpecializationExpr => {
            if let Some(d) = DeclId::try_new(n.a()) {
                w.unit.operands.marks.push((n.loc(), Some(d)));
            }
        }
        // A class template named for argument deduction (role
        // `Template`): the expression is at the name's qualified start
        // (`ledger::ctad_template`).
        K::CXXFunctionalCastExpr | K::CXXTemporaryObjectExpr | K::CXXUnresolvedConstructExpr => {
            if let Some(d) = ledger::ctad_template(ast, e) {
                w.unit.operands.marks.push((n.loc(), Some(d)));
            }
        }
        _ => {}
    }
}

/// The function the callee of operator call `e` (its first child) names,
/// through implicit casts.
fn callee(ast: &Ast, e: ExprId) -> Option<DeclId> {
    let mut x = ast.exprs.children(e, &ast.lists).first().copied()?;
    for _ in 0..8 {
        match ast.exprs.get(x).kind() {
            K::DeclRefExpr => return Some(ast.exprs.decl(x)),
            K::ImplicitCastExpr => x = ast.exprs.children(x, &ast.lists).first().copied()?,
            _ => return None,
        }
    }
    None
}

/// Walks the entries [`begin`] and the owner's stream collected while an
/// owner is numbered (`local::compute`, digest §4.3): the local types and
/// objects they declare are the owner's, numbered after those of its own
/// stream. Nothing is hashed or counted.
pub(crate) fn number(w: &mut Walk<'_>) {
    if !w.unit.operands.on {
        return;
    }
    let ops = std::mem::take(&mut w.unit.operands.ops);
    let slices = std::mem::take(&mut w.unit.operands.group_slices);
    let own_ops = std::mem::take(&mut w.unit.operands.own_ops);
    let own_pos = w.unit.operands.own_pos as usize;
    let mut entries = 0usize;
    let mut walk_group = |w: &mut Walk<'_>, group: &[Op]| {
        if group.is_empty() {
            return;
        }
        let mut queue: VecDeque<Op> = group.iter().copied().collect();
        while let Some(op) = queue.pop_front() {
            entries += 1;
            if entries > MAX_ENTRIES {
                break;
            }
            let (_, _, nested) = entry(w, op);
            for n in nested.into_iter().rev() {
                queue.push_front(n);
            }
        }
    };
    for &(lo, hi) in slices.get(..own_pos).unwrap_or(&[]) {
        walk_group(w, &ops[lo as usize..hi as usize]);
    }
    walk_group(w, &own_ops);
    for &(lo, hi) in slices.get(own_pos..).unwrap_or(&[]) {
        walk_group(w, &ops[lo as usize..hi as usize]);
    }
    w.unit.operands.on = false;
}

/// The operands of declaration `d`'s signature, in order, into `out`: its
/// written type (for a function the return type and `noexcept(e)`, the
/// latter unless the resolved unit `exception_spec` holds it, S4), with
/// `params` each parameter's type before adjustment and, for a template,
/// its pattern's; an enumeration's fixed underlying type; a
/// using-declaration's qualifier; a template head ([`head`]); a class
/// definition's base specifiers; a friend's type and its friend-form
/// row ([`friend_form`]); the argument list as written of a
/// specialisation. A variable whose type a placeholder deduced has no
/// written type (S3). What Kiln does not keep as written (a constrained
/// placeholder, an explicit instantiation's template-id and declarator,
/// a declarator's qualifier, a friend specialisation's declarator) is
/// the ledger's: its names are met or written at site 9 (L3, L4).
#[allow(
    clippy::too_many_lines,
    reason = "one arm per declaration kind, exhaustive (WP-156 fix round 1)"
)]
#[allow(
    clippy::match_same_arms,
    reason = "the kinds that hold no written type are listed apart, by reason"
)]
fn signature(w: &mut Walk<'_>, d: DeclId, params: bool, out: &mut Vec<Op>) {
    let ast = w.ast;
    let n = ast.decls.get(d);
    match n.kind() {
        DeclKind::Function
        | DeclKind::CXXMethod
        | DeclKind::CXXConstructor
        | DeclKind::CXXDestructor
        | DeclKind::CXXConversion
        | DeclKind::CXXDeductionGuide => {
            if let Some(q) = n.ty() {
                function_type(w, d, q, out, 0);
            }
            if params && let Some(f) = ast.decls.function(d) {
                for p in ast.lists.iter::<DeclId>(f.params) {
                    param(w, p, out);
                }
            }
        }
        DeclKind::ParmVar => param(w, d, out),
        DeclKind::Var
        | DeclKind::VarTemplateSpecialization
        | DeclKind::VarTemplatePartialSpecialization => {
            if ast.decls.var(d).is_some_and(|v| v.spec.placeholder() != VarPlaceholder::None) {
                if counting(w) {
                    w.op_counts.deduced += 1;
                }
            } else if let Some(q) = n.ty() {
                scan(w, q, out, 0);
            }
        }
        DeclKind::Field => {
            if let Some(q) = n.ty() {
                scan(w, q, out, 0);
            }
        }
        DeclKind::Typedef | DeclKind::TypeAlias => {
            if let Some(t) = ast.decls.typedef(d) {
                scan(w, t.underlying, out, 0);
            }
        }
        DeclKind::Friend => {
            let target = slip_kiln::written::friend_target(ast, d);
            if let FriendTarget::Type { ty, owned_tag: _ } = target {
                scan(w, ty, out, 0);
            }
            friend_form(w, d, out);
        }
        // The fixed underlying type of an enumeration whose definition is
        // its resolved unit `definition` is that unit's ([`underlying`]).
        DeclKind::Enum => {
            if !crate::demand::definition_class(w, d) {
                underlying_of(w, d, out);
            }
        }
        // The bases of a class whose definition is its resolved unit
        // `definition` (digest-kinds §11.9) are that unit's ([`bases`]).
        DeclKind::CXXRecord
        | DeclKind::ClassTemplateSpecialization
        | DeclKind::ClassTemplatePartialSpecialization => {
            if !crate::demand::definition_class(w, d) {
                bases_of(w, d, out);
            }
        }
        DeclKind::Using | DeclKind::UnresolvedUsingValue | DeclKind::UnresolvedUsingTypename => {
            if let Some(q) = ast.using_qualifier(d) {
                scan_nns(w, q, out, 0);
            }
        }
        // `using enum Q<sizeof(make(x))>::E;`: the qualifier
        // (`Ast::decl_qualifier`) is read into the own-spelling list
        // (`own_spelling::using_enum`), not here; its names are the
        // ledger's (L3, L4).
        DeclKind::UsingEnum => {}
        // A template's head and pattern are read below; a parameter's by
        // its template's head ([`head`]).
        DeclKind::ClassTemplate
        | DeclKind::FunctionTemplate
        | DeclKind::VarTemplate
        | DeclKind::TypeAliasTemplate
        | DeclKind::Concept
        | DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => {}
        // No written type: a namespace's or a scope's, a name of a
        // namespace (whose qualifier names namespaces only), what a
        // declaration introduces implicitly, a structured binding's
        // (its variable's placeholder), an enumerator, an indirect field,
        // a label, a static assertion's or a consteval block's (their
        // expressions are the stream's).
        DeclKind::TranslationUnit
        | DeclKind::Namespace
        | DeclKind::NamespaceAlias
        | DeclKind::LinkageSpec
        | DeclKind::Export
        | DeclKind::Empty
        | DeclKind::FileScopeAsm
        | DeclKind::UsingDirective
        | DeclKind::UsingShadow
        | DeclKind::ConstructorUsingShadow
        | DeclKind::UsingPack
        | DeclKind::UnresolvedUsingIfExists
        | DeclKind::EnumConstant
        | DeclKind::IndirectField
        | DeclKind::AccessSpec
        | DeclKind::FriendTemplate
        | DeclKind::ImplicitParam
        | DeclKind::Binding
        | DeclKind::BuiltinTemplate
        | DeclKind::ImplicitConceptSpecialization
        | DeclKind::RequiresExprBody
        | DeclKind::LifetimeExtendedTemporary
        | DeclKind::TemplateParamObject
        | DeclKind::StaticAssert
        | DeclKind::Label
        | DeclKind::ContractResultName
        | DeclKind::ConstevalBlock => {}
    }
    if let Some(i) = ast.template_info(d).copied() {
        head(w, i.params, out, 0);
        if params && let Some(p) = i.pattern {
            signature(w, p, true, out);
        }
    }
    // A partial specialisation's own head (Layer S's census: Kiln keeps it
    // on `PartialSpecInfo`, not on a template's info).
    if let Some((_, pi)) = ast.partial_spec_info(d) {
        let params = pi.params;
        head(w, params, out, 0);
    }
    if let Some(l) = ast.templates.args_as_written(d) {
        args(w, l, out, 0);
    }
}

/// The operands of template parameter list `l` (a template's head, or a
/// template template parameter's): each non-type parameter's type, each
/// default type argument, and a template template parameter's own list.
/// A default non-type argument is walked by the unit's own stream
/// (`templ::head`).
fn head(w: &mut Walk<'_>, l: TemplateParamListId, out: &mut Vec<Op>, depth: u32) {
    head_with_defaults(w, l, out, depth, true);
}

fn head_with_defaults(
    w: &mut Walk<'_>,
    l: TemplateParamListId,
    out: &mut Vec<Op>,
    depth: u32,
    scan_defaults: bool,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let ast = w.ast;
    let list = ast.templates.param_list(l);
    for p in ast.lists.iter::<DeclId>(list.params) {
        match ast.decls.get(p).kind() {
            DeclKind::NonTypeTemplateParm => {
                if let Some(q) = ast.decls.get(p).ty() {
                    scan(w, q, out, 0);
                }
            }
            DeclKind::TemplateTemplateParm => {
                if let Some(inner) = ast.template_parm(p).and_then(|i| i.params) {
                    head_with_defaults(w, inner, out, depth + 1, scan_defaults);
                }
            }
            _ => {}
        }
        if scan_defaults
            && let Some(a) = ast.templates.defaults.get(p).copied()
            && let ArgView::Type(t) = a.view()
        {
            scan(w, t, out, 0);
        }
    }
}

/// The written parts of friend `d` beyond its target (WP-156 fix round 2,
/// X1, X7), from Kiln's friend-form row (Kiln `spec/ast.md` §23): its
/// own template heads, its declarator's qualifier (`friend int
/// Q<sizeof(make(x))>::f();`; a `Nns::Type` component keeps its sugar)
/// and its template-id's arguments as written (`friend void
/// ft<sizeof(make(x))>();`). A class friend's qualifier is its target
/// type's, read above. A friend read from a module image carries no row
/// ([`FRIEND_FORM`]).
fn friend_form(w: &mut Walk<'_>, d: DeclId, out: &mut Vec<Op>) {
    let ast = w.ast;
    match ast.friend_form(d) {
        FriendFormAnswer::Row(v) => {
            for h in v.heads() {
                head(w, h, out, 0);
            }
            if v.kind() != FriendFormKind::Class
                && let Some(q) = v.qualifier()
                && (v.kind() != FriendFormKind::Specialization
                    || crate::own_spelling::nns_has_type_component(ast, q))
            {
                scan_nns(w, q, out, 0);
            }
            if let Some(l) = v.args() {
                args(w, l, out, 0);
            }
            // A specialisation's declarator is linked to nothing (its
            // function is the specialisation, with substituted types): its
            // names are written by L4's trigger T5 ([`decide`]).
        }
        FriendFormAnswer::NotCarried => out.push(Op::Unkept(FRIEND_FORM)),
        FriendFormAnswer::None => {
            // An unqualified friend class template carries no friend-form row:
            // its head is on its redeclaration (namespace template) or on the
            // target (member template). Scan it here so written types in the
            // head (`decltype(K)`, `Arr<K> *`) land in the friend's operand
            // unit on both spellings, and skipping instantiated friends whose
            // target is the pattern's redeclaration (WP-211, MF-A). Defaults
            // are never scanned: when `t` is a member class template, its
            // defaults are its own declaration's, not the friend's; when `t`
            // is the friend's own redeclaration, its outer parameter list
            // cannot carry defaults ([temp.param]/12: "default template
            // argument not permitted on a friend template", though nested
            // template-template parameter lists may carry defaults, which
            // are omitted from key-form heads too) and Kiln records no
            // inherited ones (WP-211 fix round 1; the review's R1).
            if !crate::templ::made_by_instantiation(w, d)
                && let FriendTarget::Decl(t) = slip_kiln::written::friend_target(ast, d)
                && ast.decls.get(t).kind() == DeclKind::ClassTemplate
                && let Some(info) = ast.template_info(t)
            {
                head_with_defaults(w, info.params, out, 0, false);
            }
        }
    }
}

/// Whether `d` is a function, variable or member that a written explicit
/// instantiation of its own names (not one its enclosing class's covers;
/// Kiln `Ast::explicit_inst_qualifiers`, WP-3721).
fn own_explicit_instantiation(w: &Walk<'_>, d: DeclId) -> bool {
    w.ast.explicit_inst_qualifiers(d).next().is_some()
}

/// The base specifiers of class definition `d`.
fn bases_of(w: &mut Walk<'_>, d: DeclId, out: &mut Vec<Op>) {
    let ast = w.ast;
    for b in ast.decls.bases(d, &ast.lists) {
        scan(w, b.ty, out, 0);
    }
}

/// The operands of the base specifiers of `def`, the definition of a
/// class whose resolved unit `definition` holds them
/// (`decl_class::record_definition`).
pub(crate) fn bases(w: &mut Walk<'_>, def: DeclId) {
    if !collecting(w) {
        return;
    }
    let mut out = Vec::new();
    bases_of(w, def, &mut out);
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// The operands of a written type the unit's stream meets outside an
/// expression and outside a declaration's signature: the
/// mem-initializer-id of a pattern constructor (`PatternMemInitId`
/// `Type.ty`, `decl_class::pattern_mem_init`), a holder as a base
/// specifier's written type is.
pub(crate) fn written_type(w: &mut Walk<'_>, q: QualType) {
    if !collecting(w) {
        return;
    }
    let mut out = Vec::new();
    scan(w, q, &mut out, 0);
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// An enumeration declaration's fixed underlying type ([dcl.enum]/5).
fn underlying_of(w: &mut Walk<'_>, d: DeclId, out: &mut Vec<Op>) {
    if let Some(e) = w.ast.decls.enumeration(d)
        && e.is_fixed()
        && let Some(q) = e.int_type
    {
        scan(w, q, out, 0);
    }
}

/// The operands of the fixed underlying type of `def`, the definition of
/// an enumeration whose resolved unit `definition` holds it
/// (`decl_class::enum_definition`).
pub(crate) fn underlying(w: &mut Walk<'_>, def: DeclId) {
    if !collecting(w) {
        return;
    }
    let mut out = Vec::new();
    underlying_of(w, def, &mut out);
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// A parameter's written type: before adjustment ([dcl.fct]/5).
fn param(w: &mut Walk<'_>, p: DeclId, out: &mut Vec<Op>) {
    let ast = w.ast;
    let q = ast.decls.param(p).and_then(|x| x.original_ty).or_else(|| ast.decls.get(p).ty());
    if let Some(q) = q {
        scan(w, q, out, 0);
    }
}

/// Bit flags stored in `Walk::op_clean_types` (1 byte per `TypeId`, WP-210).
const SCAN_CLEAN: u8 = 1;
const SCAN_DIRTY: u8 = 2;
const FN_CLEAN: u8 = 4;
const FN_DIRTY: u8 = 8;

/// The `Walk::op_clean_types` bits of type `q`. While a debug-build
/// check scans afresh ([`check_clean_hit`]) every type reads as dirty:
/// no hit and no fill.
fn cached_bits(w: &Walk<'_>, q: QualType) -> (usize, u8) {
    let idx = (q.ty().raw() as usize).saturating_sub(1);
    #[cfg(debug_assertions)]
    if w.checks.cache_off {
        return (idx, SCAN_DIRTY | FN_DIRTY);
    }
    (idx, w.op_clean_types.get(idx).copied().unwrap_or(0))
}

/// Debug builds: a clean hit of `Walk::op_clean_types` (`what`, `scan`
/// or `function_type`) is what a fresh scan with the cache off gives
/// (WP-210 fix round 2, SF-B): no operand, no instantiation-dependent
/// count, no folded value and, unless the fresh scan met the depth limit
/// (which only drops what it would give), no slot that depends on the
/// declaration. Every fixture runs under it. The walk's state is as it
/// was afterwards.
#[cfg(debug_assertions)]
fn check_clean_hit(
    w: &mut Walk<'_>,
    what: &str,
    rescan: impl FnOnce(&mut Walk<'_>, &mut Vec<Op>) -> bool,
) {
    let off0 = w.checks.cache_off;
    let dep0 = w.op_counts.dependent;
    let fold0 = w.unit.operands.folded;
    let lim0 = w.op_scan_limited;
    w.checks.cache_off = true;
    w.unit.operands.folded = false;
    w.op_scan_limited = false;
    let mut fresh = Vec::new();
    let decl_dep = rescan(w, &mut fresh);
    let (dep1, folded, limited) =
        (w.op_counts.dependent, w.unit.operands.folded, w.op_scan_limited);
    w.checks.cache_off = off0;
    w.op_counts.dependent = dep0;
    w.unit.operands.folded = fold0;
    w.op_scan_limited = lim0;
    assert!(
        fresh.is_empty() && dep1 == dep0 && !folded && (limited || !decl_dep),
        "operands/{what}-clean: a clean cache hit differs from a fresh scan \
         (operands {fresh:?}, dependent {dep0} -> {dep1}, folded {folded}, \
         declaration-dependent {decl_dep}, limited {limited})"
    );
}

/// The type `q` of function declaration `d` as written: its return type,
/// `noexcept(e)` and the types of a dynamic exception specification (not
/// its parameters, read from their declarations, S7); nothing when the type
/// is a typedef's (`F f;`). Read through [`slots`].
///
/// Whether what it gives depends on `d` (it met a `throw` list or a
/// `noexcept(e)`, read or not as `d` is local or deferrable, at any depth
/// of sugar; or the depth limit): only a type for which it does not, and
/// which gives nothing, is cached as clean (`FN_CLEAN`), since the cache is
/// keyed on the type alone (WP-210 fix round 2, SF-B).
fn function_type(w: &mut Walk<'_>, d: DeclId, q: QualType, out: &mut Vec<Op>, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        w.op_scan_limited = true;
        return true;
    }
    let (idx, cached) = cached_bits(w, q);
    if (cached & FN_CLEAN) != 0 && !w.in_root {
        #[cfg(debug_assertions)]
        check_clean_hit(w, "function_type", |w, fresh| function_slots(w, d, q, fresh, depth));
        return false;
    }
    if (cached & FN_DIRTY) == 0 && depth == 0 && counting(w) && !w.in_root {
        if w.op_clean_types.is_empty() {
            #[cfg(debug_assertions)]
            assert!(
                !w.checks.released,
                "walk/released: the clean-type cache is filled after <order>"
            );
            w.op_clean_types.resize(w.ast.types.len(), 0);
        }
        let len0 = out.len();
        let dep0 = w.op_counts.dependent;
        let fold0 = w.unit.operands.folded;
        let lim0 = w.op_scan_limited;
        w.unit.operands.folded = false;
        w.op_scan_limited = false;
        let decl_dep = function_slots(w, d, q, out, depth);
        let hit_fold = w.unit.operands.folded;
        let hit_lim = w.op_scan_limited;
        w.unit.operands.folded = fold0 || hit_fold;
        w.op_scan_limited = lim0 || hit_lim;
        if !hit_lim && let Some(slot) = w.op_clean_types.get_mut(idx) {
            *slot |= if !decl_dep && out.len() == len0 && w.op_counts.dependent == dep0 && !hit_fold
            {
                FN_CLEAN
            } else {
                FN_DIRTY
            };
        }
        return decl_dep;
    }
    function_slots(w, d, q, out, depth)
}

/// The slots of [`function_type`]'s `q`; whether one depends on `d`
/// (its result).
#[allow(clippy::match_same_arms, reason = "the parameters apart from what is not written here")]
fn function_slots(w: &mut Walk<'_>, d: DeclId, q: QualType, out: &mut Vec<Op>, depth: u32) -> bool {
    let ast = w.ast;
    let mut decl_dep = false;
    slots(&ast.types, q, &mut |s| match s {
        // Sugar around the function type (`Paren`, `Attributed`): what
        // depends on `d` inside it does here too.
        Slot::Type(x, Part::Inner) => decl_dep |= function_type(w, d, x, out, depth + 1),
        Slot::Type(r, Part::Result) => scan(w, r, out, depth + 1),
        Slot::Type(_, Part::Param) => {}
        // A5: `throw(decltype(make(x)))`; S4 as `noexcept(e)` below.
        Slot::Type(t, Part::Thrown) => {
            decl_dep = true;
            if w.is_local(d) || !crate::demand::deferrable(w, d) {
                scan(w, t, out, depth + 1);
            }
        }
        Slot::Operand(NOEXCEPT, expr) => {
            // S4: the resolved unit `exception_spec` holds it
            // (`Walk::own_exception_spec`).
            // A dependent one is walked in full by the declaration's
            // stream (`Walk::own_exception_spec`), but a local
            // declaration's, which is written as Kiln holds it (a
            // profile): its holders are read here.
            decl_dep = true;
            if w.is_local(d) {
                push(w, Op::Expr(NOEXCEPT, expr), out, depth);
            } else if !crate::demand::deferrable(w, d) {
                push_own(w, Op::Expr(NOEXCEPT, expr), out);
            }
        }
        // The function type is not written here: a `decltype(f)` or a
        // typedef's type names it (`F f;`), and what a name denotes is
        // not read.
        Slot::Operand(..)
        | Slot::Bound(_)
        | Slot::Args(_)
        | Slot::AliasArgs(_)
        | Slot::Nns(_)
        | Slot::Folded(_)
        | Slot::Splice
        | Slot::Unkept(_)
        | Slot::Denotes(_)
        | Slot::Plain(_) => {}
    });
    decl_dep
}

/// The operands of a resolved unit `exception_spec` (S4): its
/// `noexcept(e)`, and the types of a dynamic specification.
pub(crate) fn exception_spec(w: &mut Walk<'_>, spec: ExcSpec) {
    if !w.unit.operands.on {
        return;
    }
    let ast = w.ast;
    let mut out = Vec::new();
    slots::exc_spec_slots(&ast.types, spec, &mut |s| match s {
        Slot::Operand(NOEXCEPT, expr) => push_own(w, Op::Expr(NOEXCEPT, expr), &mut out),
        Slot::Type(t, _) => scan(w, t, &mut out, 0),
        _ => {}
    });
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// Whether `op` is instantiation-dependent: a pattern's operand, which
/// is not written (its canonical form is a profile).
fn is_dependent(w: &Walk<'_>, op: Op) -> bool {
    match op {
        Op::Expr(_, e) => w.ast.exprs.get(e).deps().contains(ExprDeps::INSTANTIATION),
        Op::Alias(_) | Op::Unkept(_) | Op::Name(..) | Op::Bare(..) => false,
    }
}

/// Appends `op` to `out`; an instantiation-dependent operand is not
/// written (counted), but the holders inside it that are not are
/// ([`dependent`]).
fn push(w: &mut Walk<'_>, op: Op, out: &mut Vec<Op>, depth: u32) {
    match op {
        Op::Expr(_, e) if !w.in_root && is_dependent(w, op) => dependent(w, e, out, depth + 1),
        _ => out.push(op),
    }
}

/// Appends `op` to `out` unless it is instantiation-dependent (counted):
/// an operand the unit's own stream walks in full when it is dependent
/// (a declaration's own `noexcept(e)`, `Walk::write_exc_spec`), whose
/// holders the stream's walk meets ([`expr_node`]).
fn push_own(w: &mut Walk<'_>, op: Op, out: &mut Vec<Op>) {
    if is_dependent(w, op) {
        if counting(w) {
            w.op_counts.dependent += 1;
        }
    } else {
        out.push(op);
    }
}

/// The holders inside instantiation-dependent expression `e`, a pattern's
/// operand that is not written ([`push`]; counted): a pattern's
/// canonical form keeps the expression's profile, in which a type is its
/// canonical form and a constant its value, so a holder inside it whose
/// operand is not instantiation-dependent (`decltype(t,
/// W2<sizeof(make(x))>())`, `W2<sizeof(T) + sizeof(Wr<decltype(make(x))>)>`)
/// is written nowhere else (WP-156 fix round 2, X4–X6). Each node's
/// holders are read as [`expr_node`] reads them, in pre-order; a
/// requirement's expressions are walked, a lambda's or a statement
/// expression's body is not ([`DEPENDENT_BODY`]).
fn dependent(w: &mut Walk<'_>, e: ExprId, out: &mut Vec<Op>, depth: u32) {
    if counting(w) {
        w.op_counts.dependent += 1;
    }
    if depth > MAX_DEPTH {
        out.push(Op::Unkept(TOO_MANY));
        return;
    }
    let ast = w.ast;
    let mut stack = vec![e];
    let mut nodes = 0usize;
    while let Some(x) = stack.pop() {
        nodes += 1;
        if nodes > MAX_ENTRIES {
            out.push(Op::Unkept(TOO_MANY));
            return;
        }
        match ast.exprs.get(x).kind() {
            K::LambdaExpr | K::StmtExpr => {
                out.push(Op::Unkept(DEPENDENT_BODY));
                continue;
            }
            // Its expressions (Kiln gives a requires-expression no
            // children); its parameters and type requirements are
            // [`holders`]'.
            K::RequiresExpr => {
                if let Some(&data) = ast.requires_of(x) {
                    for r in ast.templates.requirements(&data).iter().rev() {
                        match *r {
                            Requirement::Simple(y) | Requirement::Nested(y) => stack.push(y),
                            Requirement::Compound { expr, constraint, .. } => {
                                stack.extend(constraint);
                                stack.push(expr);
                            }
                            Requirement::Type(..) => {}
                        }
                    }
                }
            }
            _ => {}
        }
        holders(w, x, out, depth);
        let kids = ast.exprs.children(x, &ast.lists);
        stack.extend(kids.into_iter().rev());
    }
}

/// The operands written in type `q` as written, in pre-order, into `out`
/// (the module documentation): the consumer of [`slots`] (Layer S, WP-156
/// fix round 3), the one recursion over a written type.
///
/// Types whose scan produces no operand, no `Slot::Folded` and no
/// instantiation-dependent count are cached as clean in
/// `Walk::op_clean_types` (1 byte per `TypeId`, WP-210), so repeated scans
/// of common types return in O(1).
pub(crate) fn scan(w: &mut Walk<'_>, q: QualType, out: &mut Vec<Op>, depth: u32) {
    if depth > MAX_DEPTH {
        w.op_scan_limited = true;
        return;
    }
    let (idx, cached) = cached_bits(w, q);
    // An ordinary clean scan carries no evidence about a root bound.
    if (cached & SCAN_CLEAN) != 0 && !w.in_root {
        #[cfg(debug_assertions)]
        check_clean_hit(w, "scan", |w, fresh| {
            let types = &w.ast.types;
            slots(types, q, &mut |s| consume(w, Some(q), s, fresh, depth + 1));
            false
        });
        return;
    }
    let ast = w.ast;
    if (cached & SCAN_DIRTY) == 0 && depth <= 64 && counting(w) && !w.in_root {
        if w.op_clean_types.is_empty() {
            #[cfg(debug_assertions)]
            assert!(
                !w.checks.released,
                "walk/released: the clean-type cache is filled after <order>"
            );
            w.op_clean_types.resize(ast.types.len(), 0);
        }
        let len0 = out.len();
        let dep0 = w.op_counts.dependent;
        let fold0 = w.unit.operands.folded;
        let lim0 = w.op_scan_limited;
        w.unit.operands.folded = false;
        w.op_scan_limited = false;
        slots(&ast.types, q, &mut |s| consume(w, Some(q), s, out, depth + 1));
        let hit_fold = w.unit.operands.folded;
        let hit_lim = w.op_scan_limited;
        w.unit.operands.folded = fold0 || hit_fold;
        w.op_scan_limited = lim0 || hit_lim;
        if !hit_lim && let Some(slot) = w.op_clean_types.get_mut(idx) {
            *slot |= if out.len() == len0 && w.op_counts.dependent == dep0 && !hit_fold {
                SCAN_CLEAN
            } else {
                SCAN_DIRTY
            };
        }
        return;
    }
    slots(&ast.types, q, &mut |s| consume(w, Some(q), s, out, depth + 1));
}

/// What [`scan`], [`args`] and [`scan_nns`] do with one slot of a written
/// type `q` (the type the slot is of; `None` for a list's or a
/// qualifier's): descend into what is written, push an operand, walk an
/// instantiation-dependent bound for its holders, mark a folded value.
#[allow(clippy::many_single_char_names, reason = "w walk, q type, s slot, d depth, as scan")]
fn consume(w: &mut Walk<'_>, q: Option<QualType>, s: Slot, out: &mut Vec<Op>, d: u32) {
    match s {
        Slot::Type(x, _) => scan(w, x, out, d),
        Slot::Operand(site, e) => push(w, Op::Expr(site, e), out, d),
        // A substitution root holds the built expression and its
        // selections. Ordinary bounds keep their previous walk.
        Slot::Bound(ExprOperand::Expr(e)) if w.in_root => push(w, Op::Expr(BOUND, e), out, d),
        Slot::Bound(ExprOperand::Profile(_)) if w.in_root => w.unit.operands.folded = true,
        Slot::Bound(ExprOperand::Expr(e)) => {
            if w.ast.exprs.get(e).deps().contains(ExprDeps::INSTANTIATION) {
                dependent(w, e, out, d);
            }
        }
        Slot::Bound(ExprOperand::Profile(_)) | Slot::Denotes(_) | Slot::Plain(_) => {}
        Slot::Args(l) => args(w, l, out, d),
        // B5: an alias specialisation's written arguments, then the
        // operands inside them. Instantiation-dependent: the list is the
        // pattern's own spelling, but an operand in it that is not is read
        // ([`push`] drops the others).
        Slot::AliasArgs(l) => {
            if q.is_some_and(|q| w.ast.types.flags(q.ty()).is_instantiation_dependent()) {
                if counting(w) {
                    w.op_counts.dependent += 1;
                }
            } else {
                out.push(Op::Alias(l));
            }
            args(w, l, out, d);
        }
        Slot::Nns(n) => scan_nns(w, n, out, d),
        // L4's trigger T3 ([`decide`]): a bit-precise integer's width, a
        // vector's count, an address space, as written, are not kept.
        Slot::Folded(_) => w.unit.operands.folded = true,
        Slot::Splice => out.push(Op::Unkept(SPLICE)),
        Slot::Unkept(c) => out.push(Op::Unkept(c)),
    }
}

/// The operands written in template argument list `l` as written: an
/// expression argument is site 4, a type argument is scanned.
fn args(w: &mut Walk<'_>, l: ArgListId, out: &mut Vec<Op>, depth: u32) {
    if depth > MAX_DEPTH {
        w.op_scan_limited = true;
        return;
    }
    let ast = w.ast;
    arg_slots(&ast.types, l, &mut |s| consume(w, None, s, out, depth + 1));
}

/// The operands written in nested-name-specifier `n`: the types it names.
fn scan_nns(w: &mut Walk<'_>, n: NnsId, out: &mut Vec<Op>, depth: u32) {
    if depth > MAX_DEPTH {
        w.op_scan_limited = true;
        return;
    }
    let ast = w.ast;
    nns_slots(&ast.types, n, &mut |s| consume(w, None, s, out, depth + 1));
}

/// Where an operand met now goes: the entry being walked's nested list,
/// else the stream's own group.
fn target<'w>(w: &'w mut Walk<'_>) -> &'w mut Vec<Op> {
    let st = &mut w.unit.operands;
    match st.nested.as_mut() {
        Some(n) => n,
        None => &mut st.own_ops,
    }
}

/// Refuse a missing written type in the operand unit, where a recording
/// difference is allowed. With recording off, `<order>` already refuses.
pub(crate) fn unkept_destructor_type(w: &mut Walk<'_>) {
    if collecting(w) && w.ast.written_refs.is_on() {
        target(w).push(Op::Unkept(crate::own_spelling::DESTRUCTOR_NAME));
    }
}

/// Refuse a `using enum` without a name's row, a splice, in the operand
/// unit, as [`unkept_destructor_type`] does. An instantiation's copy has no
/// row of its own: it stands at the name of the one it was made from, so
/// the rows are asked by that place.
pub(crate) fn unnamed_using_enum(w: &mut Walk<'_>, d: DeclId) {
    let ast = w.ast;
    if !collecting(w) || !ast.written_refs.is_on() {
        return;
    }
    let named = w.local.named_using_enums.get_or_insert_with(|| {
        ast.written_refs
            .iter()
            .filter(|(_, r)| r.role == RefRole::UsingDecl)
            .filter_map(|(_, r)| Some(ast.decls.get(r.enclosing?).loc()))
            .collect()
    });
    if !named.contains(&ast.decls.get(d).loc()) {
        target(w).push(Op::Unkept(crate::own_spelling::USING_ENUM));
    }
}

/// The hook of `expr::write_node`: the holders of expression `e`, met in
/// a unit's own stream.
pub(crate) fn expr_node(w: &mut Walk<'_>, e: ExprId) {
    if !collecting(w) {
        return;
    }
    let mut out = Vec::new();
    holders(w, e, &mut out, 0);
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// The operands of the holders of expression `e` (its own node only) into
/// `sink`: [`expr_node`], and [`dependent`] for each node of a dependent
/// operand.
fn holders(w: &mut Walk<'_>, e: ExprId, sink: &mut Vec<Op>, depth: u32) {
    if depth > MAX_DEPTH {
        sink.push(Op::Unkept(TOO_MANY));
        return;
    }
    let ast = w.ast;
    let x = &ast.exprs;
    let n = *x.get(e);
    let ef = w.expr_flags_of(e);
    let has_side = (ef & crate::walk::EXPR_OP_SIDE) != 0;
    // Fast exit for common expression kinds that hold no written type and
    // have no `expr_nns`/`expr_targs` side-table entry (70%+ of expressions;
    // WP-210).
    if !has_side
        && matches!(
            n.kind(),
            K::ImplicitCastExpr
                | K::IntegerLiteral
                | K::BinaryOperator
                | K::UnaryOperator
                | K::CallExpr
                | K::CXXMemberCallExpr
                | K::CXXOperatorCallExpr
                | K::CXXConstructExpr
                | K::MaterializeTemporaryExpr
                | K::ExprWithCleanups
                | K::CXXBindTemporaryExpr
                | K::InitListExpr
                | K::CXXThisExpr
                | K::StringLiteral
                | K::CXXBoolLiteralExpr
                | K::CXXNullPtrLiteralExpr
                | K::ParenExpr
                | K::CharacterLiteral
                | K::FloatingLiteral
                | K::ArraySubscriptExpr
                | K::ConditionalOperator
                | K::CompoundAssignOperator
                | K::CXXDefaultArgExpr
                | K::CXXDefaultInitExpr
                | K::ImplicitValueInitExpr
                | K::SubstNonTypeTemplateParmExpr
                | K::ConstantExpr
                | K::CXXNoexceptExpr
                | K::CXXDeleteExpr
                | K::LambdaExpr
                | K::OpaqueValueExpr
        )
    {
        // Debug builds: the slow path gives nothing for it either, and
        // so changes nothing (WP-210 fix round 2). Every fixture runs
        // under it.
        #[cfg(debug_assertions)]
        {
            let mut fresh = Vec::new();
            holder_rows(w, e, ef, &mut fresh, depth);
            assert!(
                fresh.is_empty(),
                "walk/fast-path: operands::holders of {e:?} ({:?}): the slow path gives {fresh:?}",
                n.kind()
            );
        }
        return;
    }
    holder_rows(w, e, ef, sink, depth);
}

/// [`holders`]' slow path: the kind's written types, qualifiers and
/// argument lists, `ef` its presence flags.
#[allow(
    clippy::too_many_lines,
    reason = "one arm per expression kind, exhaustive (WP-156 fix round 1)"
)]
#[allow(
    clippy::many_single_char_names,
    reason = "e expression, n node, k kind, x arena, as own_spelling"
)]
fn holder_rows(w: &mut Walk<'_>, e: ExprId, ef: u8, sink: &mut Vec<Op>, depth: u32) {
    let ast = w.ast;
    let x = &ast.exprs;
    let n = *x.get(e);
    let has_side = (ef & crate::walk::EXPR_OP_SIDE) != 0;
    // The written qualifier and arguments Kiln keeps beside any
    // expression (`TemplateTables` `expr_nns`, `expr_targs`: an unresolved
    // or dependent name's, a concept-id's), each once (stack arrays, at
    // most 3 quals / 3 lists; WP-210).
    let mut quals: [Option<NnsId>; 3] = [None; 3];
    let mut n_quals = 0usize;
    let mut lists: [Option<ArgListId>; 3] = [None; 3];
    let mut n_lists = 0usize;
    let mut push_qual = |q: NnsId| {
        if !quals[..n_quals].contains(&Some(q)) {
            quals[n_quals] = Some(q);
            n_quals += 1;
        }
    };
    let mut push_list = |l: ArgListId| {
        if !lists[..n_lists].contains(&Some(l)) {
            lists[n_lists] = Some(l);
            n_lists += 1;
        }
    };
    if has_side {
        if let Some(q) = ast.templates.expr_nns.get(e).copied() {
            push_qual(q);
        }
        if let Some(l) = ast.templates.expr_targs.get(e).copied() {
            push_list(l);
        }
    } else {
        // Debug builds: the presence mask skips only absent rows (WP-210
        // fix round 2).
        debug_assert!(
            ast.templates.expr_nns.get(e).is_none() && ast.templates.expr_targs.get(e).is_none(),
            "walk/fast-path: operands::holders of {e:?}: its presence mask hides a side-table row"
        );
    }
    if let Some(q) = x.conv_written_type(e) {
        scan(w, q, sink, depth);
    }
    match n.kind() {
        K::DeclRefExpr | K::MemberExpr => {
            if let Some(r) = x.decl_ref_extra(e) {
                if let Some(q) = r.qualifier {
                    push_qual(q);
                }
                if let Some(l) = r.template_args {
                    push_list(l);
                }
            }
            debug_assert!(
                (ef & crate::walk::EXPR_COLD) != 0 || x.cold.member_overload.get(e).is_none(),
                "walk/fast-path: operands::holders of {e:?}: its presence mask hides member_overload"
            );
            if (ef & crate::walk::EXPR_COLD) != 0
                && let Some(m) = x.cold.member_overload.get(e)
            {
                if let Some(q) = m.qualifier {
                    push_qual(q);
                }
                if let Some(l) = m.template_args {
                    push_list(l);
                }
            }
            for q in quals[..n_quals].iter().flatten() {
                scan_nns(w, *q, sink, depth);
            }
            for l in lists[..n_lists].iter().flatten() {
                args(w, *l, sink, depth);
            }
            // A destructor name's type as written (`p->~X<C(0).v>()`): its
            // expression arguments are operands of this site like any
            // written type's (`spec/digest-kinds.md` `dtor_written_type`).
            // This arm returns, so the scan must happen here.
            if n.kind() == K::MemberExpr
                && let Some(t) = x.dtor_written_type(e)
            {
                scan(w, t, sink, depth);
            }
            return;
        }
        K::ConceptSpecializationExpr => {
            if let Some(l) = ArgListId::try_new(n.b()) {
                push_list(l);
            }
            for q in quals[..n_quals].iter().flatten() {
                scan_nns(w, *q, sink, depth);
            }
            for l in lists[..n_lists].iter().flatten() {
                args(w, *l, sink, depth);
            }
            return;
        }
        // A dependent qualified name keeps its qualifier on the node, not
        // in `expr_nns` (`roles.rs`: the one expression whose field is
        // an `Nns`): `Q<sizeof(f(x))>::template In<T>::v` in a pattern.
        K::DependentScopeDeclRefExpr => {
            if let Some(q) = NnsId::try_new(n.a()) {
                push_qual(q);
            }
            for q in quals[..n_quals].iter().flatten() {
                scan_nns(w, *q, sink, depth);
            }
            for l in lists[..n_lists].iter().flatten() {
                args(w, *l, sink, depth);
            }
            return;
        }
        _ => {}
    }
    // Order: `quals`, then `lists`, then the expression kind's own written
    // types. Scanning `quals` and `lists` first lets the kind arms write
    // straight into `sink` with no temporary `Vec` (WP-210).
    for q in quals[..n_quals].iter().flatten() {
        scan_nns(w, *q, sink, depth);
    }
    for l in lists[..n_lists].iter().flatten() {
        args(w, *l, sink, depth);
    }
    #[allow(
        clippy::match_same_arms,
        reason = "qualifier/arg-only kinds kept separate from inert expression kinds"
    )]
    match n.kind() {
        // These kinds returned in the first `match`.
        K::DeclRefExpr
        | K::MemberExpr
        | K::ConceptSpecializationExpr
        | K::DependentScopeDeclRefExpr => {}
        K::CStyleCastExpr
        | K::CXXFunctionalCastExpr
        | K::CXXStaticCastExpr
        | K::CXXConstCastExpr
        | K::CXXReinterpretCastExpr
        | K::CXXDynamicCastExpr
        | K::BuiltinBitCastExpr => {
            // The node's type is the type as written but where Kiln keeps
            // that apart (`cast_written`).
            let written = x.cast_written_type(e).unwrap_or(n.ty());
            scan(w, written, sink, depth);
        }
        // `T(...)`, `T{...}` and `T()`: an explicit type conversion in
        // functional notation, whose node type is the type as written;
        // `__builtin_convertvector(v, T)`, whose node type is `T`.
        K::CXXTemporaryObjectExpr | K::CXXScalarValueInitExpr | K::ConvertVectorExpr => {
            scan(w, n.ty(), sink, depth);
        }
        K::CXXUnresolvedConstructExpr => scan(w, x.unresolved_construct_type(e), sink, depth),
        K::UnaryExprOrTypeTraitExpr => {
            if n.has(ExprFlags::ARG_IS_TYPE)
                && let Some(t) = x.trait_type_arg(e)
            {
                scan(w, t, sink, depth);
            }
        }
        K::CXXTypeidExpr => {
            if let TypeidOperand::Type(t) = x.typeid_operand(e) {
                scan(w, t, sink, depth);
            }
        }
        K::TypeTraitExpr => {
            for t in ast.lists.iter::<QualType>(x.type_trait_args(e)) {
                scan(w, t, sink, depth);
            }
        }
        K::ArrayTypeTraitExpr => scan(w, x.array_trait_type(e), sink, depth),
        K::CXXNewExpr => {
            // A `new` of a constrained placeholder (`new C<…> auto(1)`)
            // has the deduced type; the type as written Kiln keeps only
            // when it holds expressions (`cast_written`, Kiln WP-3784),
            // which is not read, as a variable's `written_decl_type`: its
            // names are L4's trigger T4's ([`decide`]; WP-218).
            w.unit.operands.news = true;
            scan(w, x.new_extra(e).allocated_ty, sink, depth);
        }
        K::CompoundLiteralExpr => scan(w, x.compound_literal_written_type(e), sink, depth),
        K::CXXPseudoDestructorExpr => {
            // The first type-name of `p->S::F::~Q()` with a dependent `S`
            // (`TemplateTables` `pseudo_dtor_first`), then the destroyed.
            if let Some(&(first, _)) = ast.templates.pseudo_dtor_first.get(e) {
                scan(w, first, sink, depth);
            }
            let (_, _, destroyed) = x.pseudo_destructor(e);
            scan(w, destroyed, sink, depth);
        }
        K::OffsetOfExpr => {
            let written = x
                .offsetof_designator(e)
                .map(|(t, _)| t)
                .or_else(|| x.offsetof_pattern(e).map(|(t, _)| t));
            if let Some(t) = written {
                scan(w, t, sink, depth);
            }
        }
        K::VAArgExpr => {
            let (_, t, _) = x.va_arg(e);
            scan(w, t, sink, depth);
        }
        K::GenericSelectionExpr => {
            if let GenericControl::Type(t, _) = x.generic_control(e, &ast.lists) {
                scan(w, t, sink, depth);
            }
            for a in x.generic_assocs(e, &ast.lists) {
                if let Some(t) = a.ty {
                    scan(w, t, sink, depth);
                }
            }
        }
        // A requires-expression's parameters (before adjustment) and type
        // requirements; its other requirements are expressions of the
        // stream.
        K::RequiresExpr => {
            if let Some(&data) = ast.requires_of(e) {
                for p in ast.lists.iter::<DeclId>(data.params) {
                    param(w, p, sink);
                }
                for r in ast.templates.requirements(&data) {
                    if let Requirement::Type(t, _) = *r {
                        scan(w, t, sink, depth);
                    }
                }
            }
        }
        // No written type: a literal, a name that holds no qualifier or
        // arguments but in the side tables above, an operator, a call, an
        // implicit or initialising node, a statement expression (its
        // declarations are `decl`'s), a lambda (its parameters and return
        // type are its call operator's, `decl`), a pack, a fold, a
        // substituted parameter, a coroutine operator, a vector or atomic
        // builtin, a reflection or splice (unsupported: the walk is
        // indeterminate), an error.
        K::IntegerLiteral
        | K::FloatingLiteral
        | K::CharacterLiteral
        | K::StringLiteral
        | K::CXXBoolLiteralExpr
        | K::CXXNullPtrLiteralExpr
        | K::UserDefinedLiteral
        | K::ImaginaryLiteral
        | K::EmbedExpr
        | K::GNUNullExpr
        | K::CXXThisExpr
        | K::PredefinedExpr
        | K::SourceLocExpr
        | K::UnresolvedLookupExpr
        | K::UnresolvedMemberExpr
        | K::CXXDependentScopeMemberExpr
        | K::SubstNonTypeTemplateParmExpr
        | K::SubstNonTypeTemplateParmPackExpr
        | K::FunctionParmPackExpr
        | K::UnaryOperator
        | K::BinaryOperator
        | K::CompoundAssignOperator
        | K::ConditionalOperator
        | K::BinaryConditionalOperator
        | K::ArraySubscriptExpr
        | K::ParenExpr
        | K::CallExpr
        | K::CXXMemberCallExpr
        | K::CXXOperatorCallExpr
        | K::CXXRewrittenBinaryOperator
        | K::ParenListExpr
        | K::ImplicitCastExpr
        | K::InitListExpr
        | K::ImplicitValueInitExpr
        | K::DesignatedInitExpr
        | K::CXXConstructExpr
        | K::CXXInheritedCtorInitExpr
        | K::CXXDefaultArgExpr
        | K::CXXDefaultInitExpr
        | K::CXXParenListInitExpr
        | K::ArrayInitLoopExpr
        | K::ArrayInitIndexExpr
        | K::CXXStdInitializerListExpr
        | K::NoInitExpr
        | K::DesignatedInitUpdateExpr
        | K::MaterializeTemporaryExpr
        | K::CXXBindTemporaryExpr
        | K::ExprWithCleanups
        | K::OpaqueValueExpr
        | K::CXXDeleteExpr
        | K::CXXThrowExpr
        | K::CXXNoexceptExpr
        | K::ExpressionTraitExpr
        | K::SizeOfPackExpr
        | K::LambdaExpr
        | K::PackExpansionExpr
        | K::CXXFoldExpr
        | K::PackIndexingExpr
        | K::CoawaitExpr
        | K::DependentCoawaitExpr
        | K::CoyieldExpr
        | K::ConstantExpr
        | K::StmtExpr
        | K::AddrLabelExpr
        | K::ChooseExpr
        | K::AtomicExpr
        | K::ShuffleVectorExpr
        | K::ExtVectorElementExpr
        | K::CXXReflectExpr
        | K::CXXSpliceExpr
        | K::RecoveryExpr
        | K::CXXExpansionSelectExpr
        | K::PseudoObjectExpr
        | K::IntegerPackExpr => {}
    }
}

/// The hook of `Walk::decl_stream`: the signature of declaration `d`,
/// written in place in a unit's own stream (a local variable, typedef or
/// alias, a parameter of a function that is not the unit's entity, a
/// member of a local class), unless the groups read it ([`begin`]). A
/// template parameter's default is read by the groups of its template's
/// declarations only (a local template's is not: a limit by name).
pub(crate) fn decl(w: &mut Walk<'_>, d: DeclId) {
    if !collecting(w) {
        return;
    }
    let ast = w.ast;
    let kind = ast.decls.get(d).kind();
    if matches!(
        kind,
        DeclKind::TemplateTypeParm | DeclKind::NonTypeTemplateParm | DeclKind::TemplateTemplateParm
    ) {
        return;
    }
    let covered = &w.unit.operands.covered;
    if covered.contains(ast.entity_key(d)) {
        return;
    }
    if kind == DeclKind::ParmVar
        && ast.decls.get(d).ctx().is_some_and(|c| covered.contains(ast.entity_key(c)))
    {
        return;
    }
    let mut out = Vec::new();
    signature(w, d, false, &mut out);
    if !out.is_empty() {
        target(w).extend(out);
    }
}

/// While an owner is numbered (`local::member`, which enters no member
/// of a local type): the operands the writing walk meets at member `e`'s
/// declarations, as [`decl`] meets them in its stream (its own, its
/// pattern's, and their parameters'), so that the local types and objects
/// in them are numbered as the operand unit walks them.
pub(crate) fn member(w: &mut Walk<'_>, e: DeclId) {
    if !collecting(w) {
        return;
    }
    let ast = w.ast;
    let from = crate::units::read_decl(w, e);
    let pat = ast.template_info(from).and_then(|i| i.pattern);
    for x in [Some(from), pat].into_iter().flatten() {
        decl(w, x);
        if let Some(f) = ast.decls.function(x) {
            for p in ast.lists.iter::<DeclId>(f.params) {
                decl(w, p);
            }
        }
    }
}

/// Whether parameter `d` is a parameter of a function declaration (else of
/// a function type no function declaration holds, `void (*p)(int a)`,
/// whose context is the scope around it): `Walk::write_ref` writes the
/// latter as `Ref::param`, by depth and index (S6).
pub(crate) fn of_function(w: &Walk<'_>, d: DeclId) -> bool {
    w.ast.decls.get(d).ctx().is_some_and(|c| w.ast.decls.function(c).is_some())
}

/// Writes a site-9 (`Op::Name` / `Op::Bare`) or `Op::Unkept` entry
/// directly into `gs` using a reused scratch `Stream` (WP-210): avoids
/// allocating two `Stream`s, a `Vec<Op>`, and an `Encoder` on every entry.
/// What it writes and keeps is what [`entry`] does (pinned by
/// `a_name_entry_is_what_entry_writes`): what the write of a name meets
/// (operands, marks, the names digest) is kept only when the entry is
/// written (WP-210 fix round 2).
fn write_name_entry(w: &mut Walk<'_>, gs: &mut Stream, scratch: &mut Stream, op: Op) -> bool {
    match op {
        Op::Name(d, r, held) => {
            let saved = w.unit.operands.nested.replace(Vec::new());
            let marks = w.unit.operands.marks.len();
            let outer_names = w.names.take();
            if outer_names.is_some() {
                w.names = Some(slip_model::wire::Encoder::default());
            }
            w.unit.operands.writing += 1;
            scratch.clear_reuse();
            w.write_ref(scratch, d);
            w.unit.operands.writing -= 1;
            w.unit.operands.nested = saved;
            let mine = std::mem::replace(&mut w.names, outer_names);
            if scratch.cause() == Some(Cause::UndeclaredLocal) && self_contained(w.ast, d, r, held)
            {
                w.unit.operands.marks.truncate(marks);
                if counting(w) {
                    w.op_counts.self_contained += 1;
                }
                return false;
            }
            if let (Some(outer), Some(mine)) = (w.names.as_mut(), mine) {
                outer.raw(mine.as_bytes());
            }
            if scratch.cause() == Some(Cause::UndeclaredLocal) {
                gs.uv(u64::from(NAME)).indeterminate(UNWALKED_LOCAL);
            } else {
                gs.uv(u64::from(NAME)).append(scratch).absorb_stream(scratch);
            }
            if counting(w) {
                w.op_counts.sites[usize::from(NAME)] += 1;
            }
            true
        }
        Op::Bare(_, bare) => {
            gs.uv(u64::from(NAME)).uv(crate::refs::REF_NONE).uv(bare as u64);
            if counting(w) {
                w.op_counts.sites[usize::from(NAME)] += 1;
            }
            true
        }
        Op::Unkept(cause) => {
            gs.uv(u64::from(UNKEPT)).indeterminate(cause);
            if counting(w) {
                w.op_counts.unkept += 1;
            }
            true
        }
        Op::Expr(..) | Op::Alias(_) => {
            let (es, written, _) = entry(w, op);
            if written {
                gs.append(&es).absorb_stream(&es);
            }
            written
        }
    }
}

/// Ends the operand unit of the unit being written, whose stream is
/// finished and whose state is still live: writes its groups (the module
/// documentation) and returns its hashed stream, or `None` when no
/// operand is written.
pub(crate) fn finish(w: &mut Walk<'_>) -> Option<(Hashed, Causes)> {
    if !w.unit.operands.on {
        return None;
    }
    let ops = std::mem::take(&mut w.unit.operands.ops);
    let slices = std::mem::take(&mut w.unit.operands.group_slices);
    let own_ops = std::mem::take(&mut w.unit.operands.own_ops);
    let own_pos = w.unit.operands.own_pos as usize;
    // One path for every unit (WP-210 fix round 2): the names-only fast
    // path FR1 added here wrote the same bytes, but missed the reach
    // net's site-9 record main added since (`site9_reached`), and took
    // `facts` and `emits` after `decide`. A unit with no groups costs two
    // pooled streams more.
    // The parent's own-spelling list and mark are written: what the
    // entries meet is the operand unit's.
    let facts = std::mem::take(&mut w.unit.facts);
    let facts_due = std::mem::take(&mut w.unit.facts_due);
    let emits = std::mem::take(&mut w.unit.emits);
    let mut s = Stream::new();
    let mut total = 0usize;
    let mut entries = 0usize;
    {
        let mut write_group = |w: &mut Walk<'_>, group: &[Op]| {
            if group.is_empty() {
                return;
            }
            let mut gs = Stream::new();
            let mut count = 0usize;
            let mut queue: VecDeque<Op> = group.iter().copied().collect();
            while let Some(op) = queue.pop_front() {
                entries += 1;
                if entries > MAX_ENTRIES {
                    s.indeterminate(TOO_MANY);
                    break;
                }
                let (es, written, nested) = entry(w, op);
                for n in nested.into_iter().rev() {
                    queue.push_front(n);
                }
                if written {
                    count += 1;
                    gs.append(&es).absorb_stream(&es);
                }
            }
            if count > 0 {
                s.count(count);
                s.append(&gs).absorb_stream(&gs);
                total += count;
            }
        };
        for &(lo, hi) in slices.get(..own_pos).unwrap_or(&[]) {
            write_group(w, &ops[lo as usize..hi as usize]);
        }
        write_group(w, &own_ops);
        for &(lo, hi) in slices.get(own_pos..).unwrap_or(&[]) {
            write_group(w, &ops[lo as usize..hi as usize]);
        }
    }
    // L3 and L5: the written names of the unit (or deferred to this part)
    // that no stream of it walked, as one more group, in table order.
    let mut names = decide(w);
    settle(w, &mut names);
    if !names.is_empty() {
        let mut gs = Stream::new();
        let mut scratch = Stream::new();
        let mut count = 0usize;
        let mut at = Vec::new();
        for op in names {
            entries += 1;
            if entries > MAX_ENTRIES {
                s.indeterminate(TOO_MANY);
                break;
            }
            let ahead = gs.as_bytes().len();
            // A name of an entity declared in the same unwalked
            // expression is not written ([`self_contained`]).
            if !write_name_entry(w, &mut gs, &mut scratch, op) {
                continue;
            }
            count += 1;
            if let Some(r) = op.named_entry() {
                at.push((ahead, w.ast.written_refs.name_lo(r)));
                site9_reached(w, r, w.unit.operands.entity);
            }
        }
        if count > 0 {
            s.count(count);
            for (ahead, loc) in at {
                s.mark_name(ahead, loc);
            }
            s.append(&gs).absorb_stream(&gs);
            total += count;
        }
    }
    w.unit.operands.on = false;
    let h = if total > 0 {
        crate::own_spelling::write_unit_list(w, &mut s);
        let (h, causes) = s.finish_unit(UNIT_TAG);
        w.respell_unit(h.digest);
        Some((w.hashed(h), causes))
    } else {
        None
    };
    w.unit.facts = facts;
    w.unit.facts_due = facts_due;
    w.unit.emits = emits;
    h
}

/// The reach audit's record of a site-9 entry written into the operand
/// unit of `unit`'s unit (`None`: `<order>`'s), by its written name's
/// location (WP-122 FR3, MF2): a lookup Kiln keeps in no declaration's
/// syntax is accounted by it (`reach::SemaLookupCtx::site9_written`).
/// Only the name's own location: the proof is read for an
/// `UnresolvedLookupExpr` alone, whose location is its name's, never its
/// qualifier's (WP-122 FR4 N3; the `qualified_lo` record it had was dead).
fn site9_reached(w: &mut Walk<'_>, r: WrittenRefId, unit: Option<DeclId>) {
    let lo = w.ast.written_refs.name_lo(r);
    w.record_site9(lo, unit);
}

/// The ledger of the translation unit ([`ledger::build`]), built on first
/// use (`walk::run_kept` builds it before the first unit).
pub(crate) fn ensure_ledger(w: &mut Walk<'_>) {
    if w.ledger.is_none() {
        #[cfg(debug_assertions)]
        assert!(!w.checks.released, "walk/released: the ledger is built again after <order>");
        let l = ledger::build(w);
        w.ledger = Some(l);
    }
}

/// L3 at [`finish`] of the unit being written, whose kept streams are
/// written: decides each entry of the ledger the unit holds (for a part,
/// each its owner deferred to it) and returns, in table order, the site-9
/// operands (L5) of those no stream of it walked.
///
/// - **met**: a mark of the unit has the entry's `name_lo` and entity;
///   nothing is written;
/// - **deferred** (the unit's own `finish`): its `name_lo` is that of a
///   name expression under a root a part of the unit walks (the
///   `noexcept` operand of `exception_spec`, a `default_argument`
///   unit's expression); the part decides it;
/// - **unmet**: written here.
///
/// An entry of a role L3 does not join (a type or template name, a
/// concept's in a declaration) is claimed by the unit's own `finish`, and
/// written where one of L4's triggers covers it ([`Triggers`]). In a
/// trigger's range a joined entry is decided as anywhere else: met (its
/// stream walked it, so its entity is written there), deferred, or
/// written.
///
/// A specialisation's own row (Kiln §18.9, the coordinator's ruling 1 of
/// fix round 4) is decided as an entry is, by its pattern entry's role
/// and location against the specialisation's marks; one its unit's
/// stream did not meet and no other part walks is deferred to the
/// resolved unit `definition` when the unit has one (digest-kinds §11.9:
/// the instantiated body or initialiser, written right after the unit),
/// which writes it if its stream did not meet it either.
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the slice's rows; the debug check of the need flags"
)]
fn decide(w: &mut Walk<'_>) -> Vec<Op> {
    let st = &w.unit.operands;
    let (Some(e), part, from) = (st.entity, st.part, st.from) else {
        return Vec::new();
    };
    // A part `demand::write_part` did not name (none is begun so), or a
    // part nothing is deferred to.
    if matches!((part, from), (None, None) | (Some(ledger::PartOf::Other), _)) {
        return Vec::new();
    }
    ensure_ledger(w);
    let Some(mut book) = w.ledger.take() else { return Vec::new() };
    let slice = book.slice(e);
    // Design 231r §4 point 2: reading the gap pays it; a unit decided
    // only by parts leaves it to `<order>`.
    let gap_cause = if part.is_none() { book.pay_gap(e) } else { None };
    let Some(slice) = slice else {
        w.ledger = Some(book);
        return gap_cause.map_or_else(Vec::new, |c| vec![Op::Unkept(c)]);
    };
    let range = slice.range();
    let ast = w.ast;
    let refs = &ast.written_refs;
    // Debug builds: a row is decided on marks only where its unit
    // collected them (`need_marks`, `need_bare_marks`: `begin` and
    // `set_part` skip collecting where no row of the slice reads them,
    // WP-210; pinned in fix round 2). Every fixture runs under it.
    #[cfg(debug_assertions)]
    let need = {
        let st = &w.unit.operands;
        (st.numbering, st.need_marks, st.need_bare_marks)
    };
    let mut marks = std::mem::take(&mut w.unit.operands.marks);
    if !marks.is_empty() {
        marks.sort_unstable();
        marks.dedup();
    }
    let count = counting(w);
    let mut out = Vec::new();
    let mut roots: Option<HashMap<(Loc, DeclId), ledger::PartOf>> = None;
    let mut defined: Option<bool> = None;
    let mut unread = false;
    let triggers = if part.is_none() && slice.has_unjoined() {
        Triggers::of(w, &book.rows[range.clone()], e)
    } else {
        Triggers::default()
    };
    if let Some(cause) = gap_cause {
        out.push(Op::Unkept(cause));
    }
    let ledger::Ledger { rows, ranges, .. } = &mut book;
    for i in range {
        let row = &mut rows[i];
        let met = || {
            #[cfg(debug_assertions)]
            assert!(
                need.0 || (need.1 && (row.entity.is_some() || need.2)),
                "operands/marks: a row of {e:?} is decided on marks its unit did not collect \
                 (need_marks {}, need_bare_marks {}, {row:?})",
                need.1,
                need.2
            );
            // A row that names nothing meets any expression at its
            // location ([`ledger::Bare`]).
            let at = |l: Loc| marks.binary_search(&(l, row.entity)).is_ok();
            at(refs.name_lo(row.entry))
                || (matches!(refs.get(row.entry).role, RefRole::Operator | RefRole::Template)
                    && at(refs.qualified_lo(row.entry)))
        };
        match part {
            None => {
                if matches!(row.claim(), Claim::ByPart(_)) {
                    continue;
                }
                if !row.is_joined() {
                    row.set_claim(Claim::Claimed);
                    // A specialisation's own row no join takes is written
                    // whatever its slot (WP-156 fix round 6, ruling 1):
                    // which stream would meet it is not known.
                    let why = triggers
                        .covers(ranges, refs, row)
                        .or_else(|| row.spec.map(|_| NameWhy::Unjoined))
                        .or_else(|| prototype_name_trigger(w, row))
                        .or_else(|| explicit_instantiation_trigger(ast, row));
                    if let Some(why) = why {
                        write_row(w, count.then_some(why), row, &mut out);
                    } else if row.holder.and_then(|h| ledger::unread_holder(ast, h)).is_some() {
                        // No stream reads the holder's text and no
                        // trigger wrote the row: it reaches no unit, so
                        // the unit is indeterminate, never equal by
                        // omission (`spec/landed/digest/WP-383.md`).
                        w.op_counts.unread += 1;
                        if !unread {
                            unread = true;
                            out.push(Op::Unkept(UNREAD));
                        }
                    }
                    continue;
                }
                if met() {
                    row.set_claim(Claim::Claimed);
                    continue;
                }
                let at = roots.get_or_insert_with(|| deferral_roots(w, e, from));
                let p = row.entity.and_then(|d| {
                    at.get(&(refs.name_lo(row.entry), d))
                        .or_else(|| at.get(&(refs.qualified_lo(row.entry), d)))
                });
                if let Some(&p) = p {
                    row.set_claim(Claim::Deferred(p));
                    continue;
                }
                if row.spec.is_some()
                    && *defined
                        .get_or_insert_with(|| crate::demand::defining_declaration(w, e).is_some())
                {
                    row.set_claim(Claim::Deferred(ledger::PartOf::Definition));
                    continue;
                }
                row.set_claim(Claim::Claimed);
                write_row(w, count.then_some(NameWhy::Unmet), row, &mut out);
            }
            Some(p) => {
                match row.claim() {
                    Claim::Deferred(q) | Claim::ByPart(q) if q == p => {}
                    Claim::Open | Claim::Claimed | Claim::Deferred(_) | Claim::ByPart(_) => {
                        continue;
                    }
                }
                let met = met();
                row.set_claim(Claim::ByPart(p));
                if !met {
                    write_row(w, count.then_some(NameWhy::Unmet), row, &mut out);
                }
            }
        }
    }
    w.ledger = Some(book);
    w.unit.operands.marks = marks;
    out
}

/// [`decide`]'s write of `row`, counted under `why` when it is given.
fn write_row(w: &mut Walk<'_>, why: Option<NameWhy>, row: &ledger::Row, out: &mut Vec<Op>) {
    let ast = w.ast;
    let refs = &ast.written_refs;
    if let Some(why) = why {
        let holder = row.holder.map(|h| ast.decls.get(h).kind());
        w.op_counts.name(why, refs.get(row.entry).role, holder);
        w.op_counts.spec_row(row);
    }
    let held = row.holder.or_else(|| row.spec.map(|x| refs.spec(x).spec));
    #[cfg(test)]
    WRITTEN.with(|v| v.borrow_mut().push((row.entry, row.holder)));
    out.push(Op::of_row(ast, row, held));
}

/// The order of a group of site-9 entries, which [`decide`] and
/// [`order_names`] give in table order: a specialisation's own rows
/// (Kiln §18.9) are in recording order, which depends on the order of
/// instantiation, so the entries of one pattern entry are ordered by
/// their entity's mapped key (`Walk::key_bytes`, `None` last; a row that
/// names nothing, [`ledger::Bare`], after them, built-in first), and one
/// entity, or one [`ledger::Bare`], is written once per pattern entry (two
/// specialisations whose rows this unit holds resolved the name alike).
fn settle(w: &mut Walk<'_>, ops: &mut Vec<Op>) {
    let mut start = 0;
    while start < ops.len() {
        let Some(entry) = ops[start].named_entry() else {
            start += 1;
            continue;
        };
        let end = ops[start..]
            .iter()
            .position(|op| op.named_entry() != Some(entry))
            .map_or(ops.len(), |n| start + n);
        if end - start == 1 {
            start = end;
            continue;
        }
        let mut run: Vec<Keyed> = ops[start..end]
            .iter()
            .filter_map(|&op| match op {
                Op::Name(entity, _, held) => Some(Keyed::Name(w.key_bytes(entity), entity, held)),
                Op::Bare(_, bare) => Some(Keyed::Bare(bare)),
                Op::Expr(..) | Op::Alias(_) | Op::Unkept(_) => None,
            })
            .collect();
        // `None` (no mapped key) after every key, a row that names nothing
        // (`ledger::Bare`) last.
        run.sort_by(|a, b| match (a, b) {
            (Keyed::Name(x, ..), Keyed::Name(y, ..)) => match (x, y) {
                (Some(x), Some(y)) => x.cmp(y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
            (Keyed::Name(..), Keyed::Bare(_)) => std::cmp::Ordering::Less,
            (Keyed::Bare(_), Keyed::Name(..)) => std::cmp::Ordering::Greater,
            (Keyed::Bare(x), Keyed::Bare(y)) => x.cmp(y),
        });
        let mut seen = HashSet::new();
        let mut bare = HashSet::new();
        run.retain(|k| match *k {
            Keyed::Name(_, entity, _) => seen.insert(w.entity(entity)),
            Keyed::Bare(b) => bare.insert(b),
        });
        let kept = run.len();
        ops.splice(
            start..end,
            run.into_iter().map(|k| match k {
                Keyed::Name(_, entity, held) => Op::Name(entity, entry, held),
                Keyed::Bare(b) => Op::Bare(entry, b),
            }),
        );
        start += kept;
    }
}

/// One site-9 entry of a [`settle`] run: an entity's mapped key, the
/// entity and its holder; or a row that names nothing.
enum Keyed {
    Name(Option<Vec<u8>>, DeclId, Option<DeclId>),
    Bare(ledger::Bare),
}

/// L4: where the entries of a role L3 does not join (a type, template or
/// concept name: types are interned and keep no location) are written,
/// for the unit of entity `e` (its own `finish`). Each trigger is read
/// from the AST and the table, with no location; each replaces a refusal
/// of fix rounds 1 and 2.
///
/// - **T1**: the unit is a namespace's (or `<order>`'s,
///   [`order_names`]): every entry. Prototype parameters with those
///   lexical contexts keep T1 when their entries follow a recorded text
///   owner. What a namespace or the translation unit holds directly
///   declares nothing (since Kiln WP-5011, only an ill-formed explicit
///   instantiation that matches nothing; a matched one is T6's).
/// - **T1b**: a class one of whose members is named by an explicit
///   instantiation of its own: every entry the class itself holds.
/// - **T2**: a declaration whose `Redecl` entry has a qualifier chain
///   with a component that is not a namespace, a class that is no
///   specialisation or an enumeration (a template-id, an alias, a
///   typedef, a `decltype` specifier): from the declaration's first entry
///   through the last entry of the chain (the coordinator's amendment:
///   Kiln records a function definition's `Redecl` after its body's).
/// - **T3**: the unit read a [`Slot::Folded`]: every entry.
/// - **T4**: a declaration whose type a placeholder deduced that holds a
///   `Concept` entry: its entries up to its last `Concept` entry; a unit
///   whose walk met a `new` and that holds a `Concept` entry: every
///   entry. Until the pin moves to Kiln WP-3640.
/// - **T5**: a friend whose form is `Specialization`: every entry it
///   holds (its own unit) or a prototype parameter it owns holds
///   ([`friend_specialisation_param`], Kiln WP-4018), and every entry of
///   its holder, the befriending class ([`befriends_specialisation`]).
/// - **T6**: a row held by an explicit instantiation's written declaration
///   or by a parameter adopted onto it ([`ledger::unread_holder`], Kiln
///   WP-5011): every such row of the unit
///   ([`explicit_instantiation_trigger`], `spec/landed/digest/WP-383.md`).
///
/// T2, T4 and T5's ranges are a holder's, built once over the whole table
/// (`ledger::Ledger::ranges`). A specialisation's own row (Kiln §18.9) is
/// counted under the trigger of its pattern entry's holders' range (WP-156
/// fix round 5, the coordinator's ruling 2) and, in none, written all the
/// same (`unjoined`, fix round 6, ruling 1): no specialisation's row that
/// no join takes is claimed silently. T1b is the unit's own class and
/// decides the main table's entries only. A main-table row of a holder
/// whose text no stream reads ([`ledger::unread_holder`]) that no trigger
/// wrote is not claimed silently either: it makes the operand unit
/// indeterminate ([`UNREAD`], `names.unread`).
#[derive(Debug, Default)]
struct Triggers {
    /// T1, T3, T4 for `new`, T5 for the befriending class: every entry
    /// of the unit (the trigger's kind, for the counters).
    all: Option<NameWhy>,
    /// T1b: the entries of a holder from the first index through the
    /// second (table indexes), and the trigger's kind.
    ranges: FastMap<DeclId, Range>,
}

impl Triggers {
    /// The triggers of the unit of entity `e`, whose rows are `rows`.
    fn of(w: &Walk<'_>, rows: &[ledger::Row], e: DeclId) -> Triggers {
        let ast = w.ast;
        let refs = &ast.written_refs;
        let st = &w.unit.operands;
        let all = if ast.decls.get(e).kind() == DeclKind::Namespace {
            Some(NameWhy::T1)
        } else if st.folded {
            Some(NameWhy::T3)
        } else if st.news && rows.iter().any(|r| refs.get(r.entry).role == RefRole::Concept) {
            Some(NameWhy::T4)
        } else if befriends_specialisation(w, e) {
            Some(NameWhy::T5)
        } else {
            None
        };
        let mut ranges = FastMap::default();
        if all.is_some() {
            return Triggers { all, ranges };
        }
        // T1b: the class's own entries of the main table.
        let mut class_holds = None;
        for r in rows {
            let Some(h) = r.holder.filter(|_| r.spec.is_none()) else { continue };
            if ranges.contains_key(&h)
                || ast.decls.record(h).is_none()
                || ast.entity_key(h) != ast.entity_key(e)
            {
                continue;
            }
            let explicit = *class_holds.get_or_insert_with(|| {
                w.redecls(e)
                    .into_iter()
                    .any(|x| ast.members(x).any(|m| own_explicit_instantiation(w, m)))
            });
            if !explicit {
                break;
            }
            let lo = u32::try_from(r.entry.index()).expect("written_refs index fits in u32");
            ranges.insert(h, Range { lo, hi: u32::MAX, which: Trigger::T1b });
        }
        Triggers { all, ranges }
    }

    /// The trigger whose range row `r` is in, if any: of `ledger`'s
    /// ranges (T2, T4, T5) for the row's holder, or for a
    /// specialisation's own row its pattern entry's holders.
    fn covers(
        &self,
        ledger: &FastMap<DeclId, Range>,
        refs: &WrittenRefs,
        r: &ledger::Row,
    ) -> Option<NameWhy> {
        if self.all.is_some() {
            return self.all;
        }
        let i = u32::try_from(r.entry.index()).expect("written_refs index fits in u32");
        let within = |range: Option<&Range>| {
            range.and_then(|r| (r.lo <= i && i <= r.hi).then(|| NameWhy::of_trigger(r.which)))
        };
        if r.spec.is_some() {
            return refs.holders(r.entry).iter().find_map(|h| within(ledger.get(h)));
        }
        let h = r.holder?;
        within(self.ranges.get(&h)).or_else(|| within(ledger.get(&h)))
    }
}

/// T6 ([`Triggers`]): a row held by the written declaration of an explicit
/// instantiation directive or by a parameter adopted onto it
/// ([`ledger::unread_holder`]). Kiln holds every written part of a matched
/// explicit instantiation there (Kiln `spec/ast.md` §18.3, WP-5011); the
/// specialisation's unit writes the specialisation, not the directive's
/// text, so each of its rows is written at site 9 of that unit.
fn explicit_instantiation_trigger(ast: &Ast, row: &ledger::Row) -> Option<NameWhy> {
    #[cfg(test)]
    if NO_T6.with(std::cell::Cell::get) {
        return None;
    }
    let h = row.holder.filter(|_| row.spec.is_none())?;
    (ledger::unread_holder(ast, h) == Some(ledger::Unread::ExplicitInstantiation))
        .then_some(NameWhy::T6)
}

/// T5 ([`Triggers`]): whether `d` is a friend whose form is
/// `Specialization`.
fn friend_specialisation(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).kind() == DeclKind::Friend
        && matches!(ast.friend_form(d), FriendFormAnswer::Row(v) if v.kind() == FriendFormKind::Specialization)
}

/// Preserve T1 for a namespace or translation-unit parameter context and
/// T5 for a befriending class context or a specialized friend text owner.
/// Kiln WP-4702 can place these rows on a different unit.
fn prototype_name_trigger(w: &Walk<'_>, row: &ledger::Row) -> Option<NameWhy> {
    let ast = w.ast;
    let param = row.holder.filter(|&d| ast.decls.get(d).kind() == DeclKind::ParmVar)?;
    let owner = ast.written_refs.prototype_param_owner(param)?;
    let ctx = ast.redecl_context(ast.decls.get(param).ctx()?);
    if matches!(ast.decls.get(ctx).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
        Some(NameWhy::T1)
    } else if friend_specialisation(ast, owner) || befriends_specialisation(w, ctx) {
        Some(NameWhy::T5)
    } else {
        None
    }
}

/// T5 ([`Triggers`]), the friend's parameters: whether `d` is a prototype
/// `ParmVar` written in the declarator of a friend whose form is
/// `Specialization`. Since Kiln WP-4018 (#1079) the `Friend` declaration
/// owns such a parameter (its context), linked to no function (the
/// friend's function has substituted parameters of its own): its entries
/// are the friend's unit's, and T5 takes each of them as the friend's own.
fn friend_specialisation_param(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).kind() == DeclKind::ParmVar
        && ast.decls.get(d).ctx().is_some_and(|f| friend_specialisation(ast, f))
}

/// T5 ([`Triggers`]), the friend's holder: whether class `e` has a
/// friend whose form is `Specialization`. Before Kiln WP-4018 (#1079)
/// Kiln gave the parameters written in such a friend's declarator a
/// `ParmVar` whose context is the class, so their entries were the class
/// unit's; since it, only *qualified* friends adopt nested prototype
/// parameters (Kiln `spec/ast.md` §18.3), so in an unqualified friend
/// specialisation a nested prototype parameter stays with the class (as
/// on error recovery; `operands-friend-spec-param-nested` proves it),
/// while [`friend_specialisation_param`] takes the friend-owned ones.
fn befriends_specialisation(w: &Walk<'_>, e: DeclId) -> bool {
    let ast = w.ast;
    ast.decls.record(e).is_some()
        && w.redecls(e).into_iter().any(|x| ast.members(x).any(|m| friend_specialisation(ast, m)))
}

/// T2 ([`Triggers`]): the index of the last entry of `Redecl` entry
/// `r`'s qualifier chain when a component of it is not a namespace, a
/// class that is no specialisation or an enumeration named directly
/// (a template-id, an alias or typedef, a template parameter, a name
/// with no entity, a `decltype` or splice specifier); `None` otherwise.
fn qualifier_range(ast: &Ast, r: WrittenRefId) -> Option<usize> {
    let refs = &ast.written_refs;
    let mut link = refs.get(r).qualifier.link();
    let mut last: Option<usize> = None;
    let mut fires = false;
    for _ in 0..MAX_DEPTH {
        match link {
            QualLink::None | QualLink::Global => break,
            QualLink::Specifier => {
                fires = true;
                break;
            }
            QualLink::Entry(c) => {
                last = Some(last.map_or(c.index(), |x| x.max(c.index())));
                let x = refs.get(c);
                let plain = x.entity.is_some_and(|d| {
                    matches!(
                        ast.decls.get(d).kind(),
                        DeclKind::Namespace
                            | DeclKind::NamespaceAlias
                            | DeclKind::CXXRecord
                            | DeclKind::Enum
                    )
                });
                fires |= !plain;
                link = x.qualifier.link();
            }
        }
    }
    // A chain of a specifier alone: its operand's entries come before the
    // `Redecl` entry; the range is the declaration's entries up to it.
    fires.then(|| last.unwrap_or(r.index()))
}

/// The locations and declarations of the name expressions under the roots
/// the parts of the unit of entity `e`, read from `from`, walk (L3
/// "deferred"): the `noexcept` operand the resolved unit `exception_spec`
/// writes (`demand::exception_spec_operand`) and the expressions of its
/// `default_argument` units (`demand::default_argument_exprs`), found
/// with `ExprArena::children` from each root. An entry is deferred only
/// to a part where a name expression has its location and its entity
/// (the fourth review's note: the location alone was the key).
fn deferral_roots(
    w: &Walk<'_>,
    e: DeclId,
    from: Option<DeclId>,
) -> HashMap<(Loc, DeclId), ledger::PartOf> {
    let mut at = HashMap::new();
    let Some(from) = from else { return at };
    let ast = w.ast;
    let mut roots = Vec::new();
    if let Some(x) = crate::demand::exception_spec_operand(w, from) {
        roots.push((x, ledger::PartOf::ExceptionSpec));
    }
    for (i, x) in crate::demand::default_argument_exprs(w, e, from) {
        roots.push((x, ledger::PartOf::DefaultArgument(i)));
    }
    for (root, p) in roots {
        let mut stack = vec![root];
        let mut nodes = 0usize;
        while let Some(x) = stack.pop() {
            nodes += 1;
            if nodes > MAX_ENTRIES {
                // Not deferred: written by the unit (a duplicate at most).
                break;
            }
            let n = ast.exprs.get(x);
            let named = match n.kind() {
                K::DeclRefExpr | K::MemberExpr => Some(ast.exprs.decl(x)),
                K::CXXOperatorCallExpr | K::UserDefinedLiteral => callee(ast, x),
                K::ConceptSpecializationExpr => DeclId::try_new(n.a()),
                K::CXXFunctionalCastExpr
                | K::CXXTemporaryObjectExpr
                | K::CXXUnresolvedConstructExpr => ledger::ctad_template(ast, x),
                _ => None,
            };
            if let Some(d) = named {
                at.entry((n.loc(), d)).or_insert(p);
            }
            stack.extend(ast.exprs.children(x, &ast.lists));
        }
    }
    at
}

/// L5 for `<order>`: the entries the translation unit holds, and those of
/// a declaration no unit holds (L2). `<order>`'s stream walks no
/// expression, so each is written: one of a role L3 joins as unmet, any
/// other by L4's trigger T1. Called once the
/// queue is drained (`walk::run_kept`), in a unit state of its own, so
/// that the units the references demand are then written; [`order`]
/// writes the group.
pub(crate) fn order_names(w: &mut Walk<'_>) {
    ensure_ledger(w);
    let Some(mut book) = w.ledger.take() else { return };
    let mut ops = Vec::new();
    // T1 (L4): every entry, of every role.
    let count = counting(w);
    for i in book.of(None) {
        let row = &mut book.rows[i];
        row.set_claim(Claim::Claimed);
        if count {
            let holder = row.holder.map(|h| w.ast.decls.get(h).kind());
            w.op_counts.name(NameWhy::T1, w.ast.written_refs.get(row.entry).role, holder);
            w.op_counts.spec_row(row);
        }
        let held = row.holder.or_else(|| row.spec.map(|x| w.ast.written_refs.spec(x).spec));
        ops.push(Op::of_row(w.ast, row, held));
    }
    w.ledger = Some(book);
    settle(w, &mut ops);
    let saved = w.take_unit();
    let mut stream = Stream::new();
    let mut marks = Vec::new();
    for op in ops {
        let ahead = stream.as_bytes().len();
        let (es, written, _) = entry(w, op);
        if !written {
            continue;
        }
        if let Some(r) = op.named_entry() {
            marks.push((ahead, w.ast.written_refs.name_lo(r)));
            site9_reached(w, r, None);
        }
        stream.append(&es).absorb_stream(&es);
    }
    w.unit = saved;
    w.order_names = Some(Names { count: marks.len(), stream, marks });
}

/// L6: an entry of the ledger no unit decided (its unit was never
/// written). `<order>`'s operand unit is indeterminate with it.
pub(crate) const UNCLAIMED: Cause = Cause::Unaccounted("operands/unclaimed-name");

#[cfg(test)]
thread_local! {
    /// Turns T6 off on this thread, so the tests of WP-383 see the net
    /// refuse what T6 would have written.
    pub(crate) static NO_T6: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Every row written at site 9 on this thread, as `(entry, holder)`.
    pub(crate) static WRITTEN: std::cell::RefCell<Vec<(WrittenRefId, Option<DeclId>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A row whose holder's text no stream reads ([`ledger::unread_holder`])
/// and that no trigger of L4 wrote: its unit's operand unit is
/// indeterminate with it, counted `names.unread`
/// (`spec/landed/digest/WP-383.md`).
pub(crate) const UNREAD: Cause = Cause::Unaccounted("operands/unread-holder");

/// L5's named over-refusal (WP-156 fix round 3, the coordinator's ruling
/// on commit 4's STOP): a site-9 entry names a local entity that the
/// unit's numbering never met, because it is declared inside an
/// expression no stream walks (a local class declared in a lambda inside
/// an array bound). Its entry fails closed; a walked bound, or the
/// lambda's locals numbered in the enclosing function, would make it
/// determinate (KT1 2.9).
pub(crate) const UNWALKED_LOCAL: Cause = Cause::Unsupported("operands/unwalked-local");

/// Whether the written name of entry `r`, held by `held`, of local entity
/// `d` that no numbering met is named from inside the expression that
/// declares `d` (the coordinator's ruling 3 of fix round 4): `d` is
/// declared in a lambda-expression and named from inside it: `d` is
/// a closure type, or a context of `d` is (its call operator, a local of
/// its body: the innermost such closure is the region), and the
/// declaration holding the name is the region or under it, or under the
/// region's owner (`Ast::closure_owner`: the declaration whose source
/// holds the lambda-expression; not a namespace or the translation unit,
/// which own a lambda of a namespace-scope expression), or is a context
/// of the region that is no namespace (a specialisation's own row, Kiln
/// §18.9, is held by its specialisation or the member instantiated from
/// the pattern's holder: the instantiated closure of a default argument
/// or of a member's bound is in the specialisation, and its owner is the
/// parameter or the member). A name of a closure's entity is in the
/// closure's scope, so inside the
/// lambda-expression, or is its call (`[]{ ... }()`, held by the owner),
/// or reaches it through an object of the closure's type, which no
/// declaration outside an expression no stream walks has (a write of that
/// type is indeterminate where it is). The names of such an expression
/// that bind outside it are written as any other.
fn self_contained(ast: &Ast, d: DeclId, r: WrittenRefId, held: Option<DeclId>) -> bool {
    let mut region = None;
    let mut x = Some(d);
    for _ in 0..MAX_DEPTH {
        let Some(c) = x else { break };
        if ast.closure_lambda(c).is_some() {
            region = Some(c);
            break;
        }
        x = ast.decls.get(c).ctx();
    }
    let Some(region) = region else { return false };
    let owner = ast.closure_owner(region).filter(|&o| {
        !matches!(ast.decls.get(o).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
    });
    let under = |h: DeclId| {
        let mut x = Some(h);
        for _ in 0..MAX_DEPTH {
            let Some(c) = x else { return false };
            if c == region || Some(c) == owner {
                return true;
            }
            x = ast.decls.get(c).ctx();
        }
        false
    };
    let holds = |h: DeclId| {
        if matches!(ast.decls.get(h).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
            return false;
        }
        let mut x = ast.decls.get(region).ctx();
        for _ in 0..MAX_DEPTH {
            let Some(c) = x else { return false };
            if c == h {
                return true;
            }
            x = ast.decls.get(c).ctx();
        }
        false
    };
    let holders = ast.written_refs.holders(r);
    match held {
        Some(h) => under(h) || holds(h),
        None => !holders.is_empty() && holders.iter().all(|&h| under(h)),
    }
}

/// Writes one entry: its stream, whether it is written (S5), and the
/// operands its walk met (S7).
fn entry(w: &mut Walk<'_>, op: Op) -> (Stream, bool, Vec<Op>) {
    let saved = w.unit.operands.nested.replace(Vec::new());
    w.unit.operands.writing += 1;
    let refs = w.op_refs;
    let marks = w.unit.operands.marks.len();
    // The names digest (digest §9) is fed by a written entry only.
    let outer_names = w.names.take();
    if outer_names.is_some() {
        w.names = Some(slip_model::wire::Encoder::default());
    }
    let mut es = Stream::new();
    let mut skip = false;
    let site = match op {
        Op::Expr(site, e) => {
            es.uv(u64::from(site));
            crate::expr::child(w, &mut es, e);
            site
        }
        Op::Alias(l) => {
            es.uv(u64::from(ALIAS_ARGS));
            w.write_args(&mut es, l);
            ALIAS_ARGS
        }
        Op::Unkept(cause) => {
            es.uv(u64::from(UNKEPT));
            es.indeterminate(cause);
            UNKEPT
        }
        // L5: the entity, in the unit's state (a parameter or a local has
        // the unit's number); one `write_ref` cannot write is
        // indeterminate.
        //
        // A local that no numbering of the unit met is declared inside an
        // expression no stream walks. Named from inside that expression
        // ([`self_contained`]: a lambda's closure, its call operator or a
        // local of its body), it is not written (the coordinator's ruling
        // 3 of fix round 4); otherwise it is the named limit
        // `UNWALKED_LOCAL`. A parameter, a requires-expression's among
        // them, is written by its depth and index (`write_ref`, S6) and
        // never comes here.
        // A row that names nothing (WP-156 fix round 5): `none`, then
        // which ([`ledger::Bare`]). No determinate site-9 entry writes
        // `none` otherwise (`write_ref` writes it only while numbering,
        // or indeterminate).
        Op::Bare(_, bare) => {
            es.uv(u64::from(NAME)).uv(crate::refs::REF_NONE).uv(bare as u64);
            NAME
        }
        Op::Name(d, r, held) => {
            es.uv(u64::from(NAME));
            let mut ns = Stream::new();
            w.write_ref(&mut ns, d);
            if ns.cause() == Some(Cause::UndeclaredLocal) {
                if self_contained(w.ast, d, r, held) {
                    skip = true;
                } else {
                    es.indeterminate(UNWALKED_LOCAL);
                }
            } else {
                es.append(&ns).absorb_stream(&ns);
            }
            NAME
        }
    };
    w.unit.operands.writing -= 1;
    let nested = std::mem::replace(&mut w.unit.operands.nested, saved).unwrap_or_default();
    let written = !skip
        && (site == ALIAS_ARGS
            || site == UNKEPT
            || site == NAME
            || w.op_refs != refs
            || es.cause().is_some());
    // S5: what the walk of an entry that is not written met was not kept
    // (L3).
    if !written {
        w.unit.operands.marks.truncate(marks);
    }
    let mine = std::mem::replace(&mut w.names, outer_names);
    if written && let (Some(outer), Some(mine)) = (w.names.as_mut(), mine) {
        outer.raw(mine.as_bytes());
    }
    if counting(w) {
        if skip {
            w.op_counts.self_contained += 1;
        } else if site == UNKEPT {
            w.op_counts.unkept += 1;
        } else if written {
            w.op_counts.sites[usize::from(site)] += 1;
        } else {
            w.op_counts.unreferenced += 1;
        }
    }
    (es, written, nested)
}

/// Turns operand collection on for the root walk of a substitution unit
/// (`subst.rs`, WP-267): its state fresh, with no entity, no signature
/// groups and no ledger names (a substitution unit decides no written
/// name of the ledger; its roots are what Kiln built, not what was
/// written). What the walk meets is written in the unit's own stream by
/// [`write_inline`], after the root that met it
/// (`spec/landed/digest/WP-153.md` §3.4: a type root is the type's
/// digest, then its operands by §3.7's walk; an expression root's types
/// are read the same way).
pub(crate) fn begin_inline(w: &mut Walk<'_>) {
    w.unit.operands = State { on: true, ..State::default() };
}

/// The operands the unit's own walk met since the last call (the
/// expression roots' holders, [`expr_node`]), taken.
pub(crate) fn take_met(w: &mut Walk<'_>) -> Vec<Op> {
    std::mem::take(&mut w.unit.operands.own_ops)
}

/// The operands of root type `q` as built (§3.7's walk, [`scan`]): its
/// alias template-ids' written arguments (site 8) and the expressions
/// its sugar holds, stopping at a substituted parameter's replacement,
/// at a typedef's or alias's underlying type and at a deduced type
/// (`slots`).
pub(crate) fn of_type(w: &mut Walk<'_>, q: QualType) -> Vec<Op> {
    let mut out = Vec::new();
    scan(w, q, &mut out, 0);
    out
}

/// Does a partial's dependent non-type parameter type hold an operand
/// whose substituted expression has no slot in the key's root?
pub(crate) fn head_operand_unkept(w: &mut Walk<'_>, q: QualType) -> bool {
    let was_root = std::mem::replace(&mut w.in_root, true);
    let was_folded = std::mem::take(&mut w.unit.operands.folded);
    let ops = of_type(w, q);
    let folded = std::mem::replace(&mut w.unit.operands.folded, was_folded);
    w.in_root = was_root;
    folded || ops.into_iter().any(|op| !matches!(op, Op::Alias(_)))
}

/// Writes `ops` into `s` inline (the root walk of a substitution unit):
/// the number of entries written, then each entry ([`entry`]) with the
/// operands it holds right after it (S7). An entry whose walk wrote no
/// reference is not written (S5). Always writes the count, 0 included,
/// so the stream stays self-delimiting.
pub(crate) fn write_inline(w: &mut Walk<'_>, ops: Vec<Op>, s: &mut Stream) {
    let mut gs = Stream::new();
    let mut count = 0usize;
    let mut entries = 0usize;
    let mut queue: VecDeque<Op> = ops.into();
    while let Some(op) = queue.pop_front() {
        entries += 1;
        if entries > MAX_ENTRIES {
            gs.indeterminate(TOO_MANY);
            break;
        }
        let (es, written, nested) = entry(w, op);
        for n in nested.into_iter().rev() {
            queue.push_front(n);
        }
        if written {
            count += 1;
            gs.append(&es).absorb_stream(&es);
        }
    }
    s.count(count);
    s.append(&gs).absorb_stream(&gs);
}

/// The operand unit of `parent` (a unit of entity `e`, written), whose
/// stream is `h`: key `operands` / `Parent::Unit(parent.key)` /
/// `operands`, no discriminator; derived, in the derived group of the
/// parent's file (none for a namespace's); the parent's cause.
pub(crate) fn unit(w: &mut Walk<'_>, e: DeclId, parent: &Written, h: (Hashed, Causes)) -> Written {
    unit_of(w, Some(e), parent, h)
}

/// Kiln's written-reference table (Kiln `spec/ast.md` §18) is not
/// recorded, or not whole (a snapshot or module image made without it):
/// the ledger of written names cannot be checked (WP-156 fix round 3,
/// L0), so the translation unit's `<order>` unit has an operand unit with
/// this cause. Every digested parse records the table.
pub(crate) const NOT_RECORDED: Cause = Cause::Unsupported("kiln/written-refs-not-recorded");

/// The operand unit of the translation unit's `<order>` unit (`parent`,
/// written), after the sweep of the ledger (L6): its groups are one
/// [`Op::Unkept`] entry of [`NOT_RECORDED`] when the written-reference
/// table is not on or not whole (L0), one [`Op::Unkept`] entry per
/// cause of [`ledger::Ledger::order_gaps`] (the [`miss_cause`] of the
/// misses no unit paid: [`SPEC_MISS_DISCARDED`] when every one is in a
/// discarded substitution, else [`SPEC_MISS`]), the site-9 entries of
/// [`order_names`] (L5), and one [`Op::Unkept`] entry of [`UNCLAIMED`]
/// when an entry of the ledger was decided by no unit (L6); `None` when
/// there is none of these. It has no entity and no read, so its key gets
/// no `operands` word (`walk::outcome_keys`) and the `verified-by-outcome`
/// tier never waives its miss (`spec/verify.md` §4 step 5 R2).
pub(crate) fn order(w: &mut Walk<'_>, parent: &Written) -> Option<Written> {
    let refs = &w.ast.written_refs;
    let not_recorded = !(refs.is_on() && refs.unrecorded().is_empty());
    let (unclaimed, undemanded) = w.ledger.as_ref().map_or((0, 0), ledger::Ledger::sweep);
    let order_gaps = w.ledger.as_mut().map_or_else(Vec::new, ledger::Ledger::order_gaps);
    w.op_counts.unclaimed = unclaimed;
    w.op_counts.undemanded = undemanded;
    let names = w.order_names.take();
    let mut s = Stream::new();
    if order_stream(w, &mut s, not_recorded, &order_gaps, names, unclaimed) == 0 {
        return None;
    }
    let (h, causes) = s.finish_unit(UNIT_TAG);
    w.respell_unit(h.digest);
    let h = w.hashed(h);
    Some(unit_of(w, None, parent, (h, causes)))
}

/// The second writing of `<order>`'s operand unit (the trace, §6.1): its
/// site-9 entries again ([`order_names`] claims what it claimed), into a
/// traced stream.
pub(crate) fn order_again(w: &mut Walk<'_>) -> crate::stream::Recording {
    let refs = &w.ast.written_refs;
    let not_recorded = !(refs.is_on() && refs.unrecorded().is_empty());
    order_names(w);
    let (unclaimed, _) = w.ledger.as_ref().map_or((0, 0), ledger::Ledger::sweep);
    let order_gaps = w.ledger.as_mut().map_or_else(Vec::new, ledger::Ledger::order_gaps);
    let names = w.order_names.take();
    let mut s = Stream::traced();
    order_stream(w, &mut s, not_recorded, &order_gaps, names, unclaimed);
    s.into_recording()
}

/// The groups of `<order>`'s operand unit ([`order`]); how many entries.
fn order_stream(
    w: &mut Walk<'_>,
    s: &mut Stream,
    not_recorded: bool,
    order_gaps: &[Cause],
    names: Option<Names>,
    unclaimed: u64,
) -> usize {
    let mut total = 0usize;
    if not_recorded {
        let (es, _, _) = entry(w, Op::Unkept(NOT_RECORDED));
        s.count(1);
        s.append(&es).absorb_stream(&es);
        total += 1;
    }
    for &cause in order_gaps {
        let (es, _, _) = entry(w, Op::Unkept(cause));
        s.count(1);
        s.append(&es).absorb_stream(&es);
        total += 1;
    }
    if let Some(n) = names
        && n.count > 0
    {
        s.count(n.count);
        for (ahead, loc) in n.marks {
            s.mark_name(ahead, loc);
        }
        s.append(&n.stream).absorb(n.stream.cause());
        total += n.count;
    }
    if unclaimed > 0 {
        let (es, _, _) = entry(w, Op::Unkept(UNCLAIMED));
        s.count(1);
        s.append(&es).absorb_stream(&es);
        total += 1;
    }
    total
}

fn unit_of(
    w: &mut Walk<'_>,
    e: Option<DeclId>,
    parent: &Written,
    (h, own): (Hashed, Causes),
) -> Written {
    let key = Key {
        kind: KeyKind::Operands,
        parent: Parent::Unit(parent.key),
        name: Name::Operands,
        disc: None,
    };
    let key = w.map_rule(key);
    let key_id = w.key_id(&key);
    w.op_counts.units += 1;
    let file = match parent.class {
        GroupClass::Tu => empty_file(),
        GroupClass::Declared | GroupClass::Derived => {
            if parent.file.is_empty() {
                parent.read.or(e).map_or_else(empty_file, |d| crate::units::origin_file(w, d))
            } else {
                std::sync::Arc::clone(&parent.file)
            }
        }
    };
    // The parent's causes first: an operand unit inherits them.
    let mut causes = Causes::default();
    causes.extend(parent.causes());
    causes.extend(own.as_slice());
    Written {
        entity: e,
        read: parent.read,
        key: key_id,
        kind: KeyKind::Operands,
        digest: h.digest,
        class: GroupClass::Derived,
        file,
        collided: false,
        view: None,
        stays: false,
        emitted: false,
        templated_stream: parent.templated_stream,
        operands: Some(parent.kind),
        part: Some(Box::new(WrittenPart {
            owner: Some(parent.key),
            resolved: parent.resolved(),
            default_argument: parent.default_argument(),
            substitution: None,
            nominee: None,
        })),
        cold: Written::make_cold(causes, None),
    }
}

/// Merges into each operand unit of `written` the cause of its parent as
/// it stands after `units::apply_taints` and the marks of collisions (an
/// operand unit inherits its parent's cause, `spec/landed/digest/WP-153.md`
/// §13.2's notes).
///
/// Only non-operand units with a cause are indexed (WP-210): on clean TUs
/// (where no unit is indeterminate) this allocates nothing and returns in
/// one scan, avoiding a TU-wide `HashMap<Digest, Option<Cause>>` spike at
/// peak RSS.
pub(crate) fn inherit_causes(written: &mut [Written]) {
    // By key: every non-operand unit that actually has a cause gives it
    // (a key two entities share is a collision of both).
    // Every cause of each (WP-341), first causes first.
    let mut causes: FastMap<Digest, Causes> = FastMap::default();
    for p in written.iter().filter(|p| p.operands.is_none()) {
        if !p.causes().is_empty() {
            causes.entry(p.key).or_default().extend(p.causes());
        }
    }
    if causes.is_empty() {
        return;
    }
    for u in written.iter_mut().filter(|u| u.operands.is_some()) {
        if let Some(c) = u.owner().and_then(|k| causes.get(&k)) {
            u.put_causes_first(c.as_slice());
        }
    }
}

/// The counters (`spec/digest.md` §12): `digest.operands.*`.
pub(crate) fn counters(w: &Walk<'_>, out: &mut Vec<slip_model::Counter>) {
    let c = &w.op_counts;
    // Each only when not 0, as `digest.indeterminate.<cause>`: a
    // translation unit with no operand writes none.
    let mut push = |name: &str, value: u64| {
        if value != 0 {
            out.push(slip_model::Counter { name: format!("digest.operands.{name}"), value });
        }
    };
    push("units", c.units);
    for site in [DECLTYPE, TYPEOF, BOUND, EXPR_ARG, NOEXCEPT, ALIAS_ARGS, NAME] {
        push(&format!("site.{site}"), c.sites[usize::from(site)]);
    }
    push("unreferenced", c.unreferenced);
    push("dependent", c.dependent);
    push("deduced", c.deduced);
    push("unkept", c.unkept);
    push("names.unread", c.unread);
    push("names.undemanded", c.undemanded);
    for (k, v) in c.name_counters() {
        push(&format!("names.{k}"), v);
    }
    // Always (L6): 0 on both sides of every fixture (`tests/common`).
    out.push(slip_model::Counter {
        name: "digest.operands.names.unclaimed".to_owned(),
        value: c.unclaimed,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(key: u8, kind: KeyKind, cause: Option<Cause>, owner: Option<u8>) -> Written {
        let d = |b: u8| Digest([b; 32]);
        Written {
            entity: None,
            read: None,
            key: d(key),
            kind,
            digest: d(key.wrapping_add(100)),
            class: GroupClass::Derived,
            file: empty_file(),
            collided: false,
            view: None,
            stays: false,
            emitted: false,
            templated_stream: false,
            operands: (kind == KeyKind::Operands).then_some(KeyKind::Class),
            part: owner.map(|o| {
                Box::new(WrittenPart {
                    owner: Some(d(o)),
                    resolved: None,
                    default_argument: None,
                    substitution: None,
                    nominee: None,
                })
            }),
            cold: Written::make_cold(cause.map(Causes::of).unwrap_or_default(), None),
        }
    }

    // WP-156 fix round 1 (S4, mutation R08). At Kiln's pin no digest test
    // reaches `inherit_causes` with a cause `unit` did not already copy:
    // a parent's walk cause is copied when the operand unit is made, a
    // collision reaches it as a part of its owner
    // (`units::mark_part_collisions`), and a taint
    // (`units::apply_taints`) needs a declaration of a kind whose role is
    // `Unsupported` (`UsingPack`, `FriendTemplate`, `ImplicitParam`,
    // `ImplicitConceptSpecialization`), which Kiln never makes. So the
    // rule is pinned here, on the units directly.
    #[test]
    fn an_operand_unit_inherits_its_parents_cause_after_the_walk() {
        let taint = Cause::Unsupported("DeclKind/UsingPack");
        let mut units = vec![
            written(1, KeyKind::Class, Some(taint), None),
            written(2, KeyKind::Operands, None, Some(1)),
            written(3, KeyKind::Class, None, None),
            written(4, KeyKind::Operands, Some(Cause::Unaccounted("x")), Some(3)),
            written(5, KeyKind::Operands, Some(Cause::Unaccounted("own")), Some(1)),
        ];
        inherit_causes(&mut units);
        assert_eq!(units[1].cause(), Some(taint), "the parent's cause is inherited");
        assert_eq!(units[3].cause(), Some(Cause::Unaccounted("x")), "no parent cause: its own");
        assert_eq!(
            units[4].cause(),
            Some(crate::units::merge(Some(taint), Cause::Unaccounted("own")))
        );
        // Its own cause is kept after the parent's (WP-341).
        assert_eq!(units[4].causes(), [taint, Cause::Unaccounted("own")]);
        assert_eq!(units[0].cause(), Some(taint), "a parent is left as it is");
    }

    /// Digests `src` (C++20, `main.cpp`) with no rules; the counters.
    fn counters_of(src: &str) -> Vec<(String, u64)> {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(crate::STACK_SIZE)
                        .spawn_scoped(s, || {
                            let path = |_: slip_kiln::kiln::source::FileId| Vec::new();
                            let input = crate::Input {
                                ast,
                                sm,
                                subject_path: &path,
                                inclusions: Some(inclusions),
                            };
                            let options = crate::Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: crate::Detail::All,
                                names: true,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            let out = crate::digest(&input, &options);
                            out.counters.iter().map(|c| (c.name.clone(), c.value)).collect()
                        })
                        .expect("spawn")
                        .join()
                        .expect("join")
                })
            },
        )
        .expect("parse")
    }

    fn counter(cs: &[(String, u64)], name: &str) -> u64 {
        cs.iter().find(|(n, _)| n == name).map_or(0, |&(_, v)| v)
    }

    // WP-156 fix round 5 (WA-B, the coordinator's ruling 2): a
    // specialisation's own row of a type name is decided on its pattern
    // entry's holder. `typename T::X` in the friend specialisation's
    // declarator (T5) has a row per specialisation of `G`, held by no
    // member of it; both are written because the pattern entry is in the
    // friend's T5 range. Every friend of a class template is
    // indeterminate at the pin (`spelling/friend-name`), so no `differ`
    // pair reaches the decision with a determinate unit: it is pinned on
    // the counters. The friend's `G *` (role `type`; `typename T::X` is
    // `elaborated`) has a row per specialisation too. Until Kiln WP-4018
    // its pattern entry's holder was a `ParmVar` of the class, in no
    // trigger's range, so it was written as `unjoined` (fix round 6,
    // ruling 1, option (b)); since WP-4018 (#1079, pin `647e2d61f`,
    // WP-241) the friend owns that parameter, whose entries are in T5's
    // range ([`friend_specialisation_param`]): all 4 rows are T5's, none
    // is unjoined (`unjoined` keeps its `differ` pairs, e.g.
    // `operands-unjoined-requires-clause`).
    #[test]
    fn a_specialisation_row_is_decided_on_its_pattern_entrys_holder() {
        let cs = counters_of(
            "struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; struct R : Base {}; }
template <class U> int fg(U *, char (*)[4]);
template <class T> struct G { friend int fg<>(G *, char (*)[sizeof(typename T::X)]); };
G<n::S> gs;
G<n::R> gr;
",
        );
        assert_eq!(counter(&cs, "digest.operands.names.spec"), 4, "{cs:?}");
        assert_eq!(counter(&cs, "digest.operands.names.trigger.t5"), 6, "{cs:?}");
        assert_eq!(counter(&cs, "digest.operands.names.unjoined.type.none"), 0, "{cs:?}");
    }

    /// WP-210 deliverable 4: regression bound on operand-unit structure sizes
    /// and retained bytes per TU on a fixed multi-shape C++20 input (templates,
    /// alias operands, `decltype`/`noexcept`, macros, and a large function).
    #[test]
    #[allow(clippy::too_many_lines, reason = "byte-bound assertions across operand structures")]
    fn wp210_operand_structures_stay_within_byte_bound() {
        use std::fmt::Write as _;

        // Exact struct size pins (regressed: Row=48B, Range=32B, Written=336B).
        assert_eq!(size_of::<ledger::Row>(), 24, "ledger::Row must stay <= 24 B");
        assert_eq!(size_of::<Range>(), 12, "ledger::Range must stay <= 12 B");
        assert_eq!(size_of::<Written>(), 112, "units::Written must stay <= 112 B");

        let mut src = String::from(
            "int make(int);\n\
             template <class T, int N> struct Box { T data[N]; int size() const noexcept { return N; } };\n\
             template <class T> using PairBox = Box<T, sizeof(T) + 1>;\n\
             #define MK(ID) \\\n\
               struct S_##ID { int v = ID; decltype(make(ID)) f() const noexcept(sizeof(int) == 4) { return make(v); } }; \\\n\
               inline int use_##ID(const PairBox<S_##ID>& b) { return b.data[0].f() + b.size(); }\n",
        );
        for i in 0..80 {
            let _ = writeln!(src, "MK({i})");
        }
        src.push_str("int run_all(int k) {\n  int acc = 0;\n  switch (k) {\n");
        for i in 0..80 {
            let _ = writeln!(
                src,
                "    case {i}: {{ PairBox<S_{i}> b{{}}; acc += use_{i}(b); break; }}"
            );
        }
        src.push_str("    default: break;\n  }\n  return acc;\n}\n");

        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let (ast, sm) = (p.ast, p.sm);
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(crate::STACK_SIZE)
                        .spawn_scoped(s, || {
                            let path = |_: slip_kiln::kiln::source::FileId| b"main.cpp".to_vec();
                            let input =
                                crate::Input { ast, sm, subject_path: &path, inclusions: None };
                            let options = crate::Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: crate::Detail::None,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            crate::walk::run_with(&input, &options, |w, written, _| {
                                let ledger = w.ledger.as_ref().expect("ledger built");
                                let rows = ledger.rows.len();
                                assert!(rows >= 500, "fixed input exercises ledger: {rows} rows");
                                let ledger_bytes = ledger.retained_bytes();
                                // Compact 24 B rows + O(1) unit slice index: stays well
                                // under 36 B/row (was ~64-90 B/row before WP-210).
                                let bytes_per_row = ledger_bytes / rows;
                                assert!(
                                    bytes_per_row <= 36,
                                    "ledger retained {bytes_per_row} B/row ({ledger_bytes} B for {rows} rows) exceeds 36 B/row bound"
                                );
                                let op_units =
                                    written.iter().filter(|u| u.operands.is_some()).count();
                                assert!(
                                    op_units >= 80,
                                    "fixed input produces operand units: {op_units}"
                                );
                                let clean_cache_bytes = w.op_clean_types.capacity();
                                assert!(
                                    clean_cache_bytes <= ast.types.len(),
                                    "clean type cache {clean_cache_bytes} exceeds 1 B/type ({})",
                                    ast.types.len()
                                );
                                let op_written_bytes =
                                    op_units * (size_of::<Written>() + size_of::<WrittenPart>());
                                assert!(
                                    size_of::<Written>() <= 128,
                                    "Written grew to {} B (WP-210 target <= 128 B)",
                                    size_of::<Written>()
                                );
                                let total_operand_bytes =
                                    ledger_bytes + clean_cache_bytes + op_written_bytes;
                                // Stated bound for this fixed 80-type multi-shape TU:
                                // <= 80 KiB, about 1.25 times the 65,058 B measured
                                // (WP-210 fix round 2, SF-E; was 160 KiB).
                                assert!(
                                    total_operand_bytes <= 80 * 1024,
                                    "operand-unit retained bytes {total_operand_bytes} exceeds 80 KiB bound \
                                     (ledger={ledger_bytes}, clean_cache={clean_cache_bytes}, op_units={op_written_bytes})"
                                );
                            });
                        })
                        .expect("spawn")
                        .join()
                        .expect("join");
                });
            },
        )
        .expect("parse");
    }

    /// Runs `f` on the walk of `src` (C++20, `main.cpp`, no rules) after
    /// it is done, its ledger and caches kept (`walk::run_with`).
    fn after_walk(src: &str, f: impl FnOnce(&mut Walk<'_>) + Send) {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let (ast, sm) = (p.ast, p.sm);
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(crate::STACK_SIZE)
                        .spawn_scoped(s, || {
                            let path = |_: slip_kiln::kiln::source::FileId| b"main.cpp".to_vec();
                            let input =
                                crate::Input { ast, sm, subject_path: &path, inclusions: None };
                            let options = crate::Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: crate::Detail::None,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            crate::walk::run_with(&input, &options, |w, _, _| f(w));
                        })
                        .expect("spawn")
                        .join()
                        .expect("join");
                });
            },
        )
        .expect("parse");
    }

    // WP-210 fix round 2 (SF-B, mutants M7 and "decl_dep not passed
    // up"). `function_type`'s clean cache is keyed on the type alone, so a
    // type whose operands depend on the declaration (a `noexcept(e)` that
    // a deferrable declaration does not read, at any depth of sugar) is
    // never cached as clean. No input reaches the guard through the
    // digest (the review's 12 probes: a deferrable and a non-deferrable
    // declaration never share a function `TypeId` at Kiln's pin), so it is
    // pinned here, on the cache function: the destructor's scan first,
    // then a non-deferrable function's with the same type, which must
    // still give its `noexcept(e)`. `h`'s type is the function type under
    // the sugar of a written default calling convention (`Attributed`),
    // so its `noexcept(e)` is met through `Part::Inner`.
    #[test]
    fn a_declaration_dependent_function_type_is_never_cached_clean() {
        use slip_kiln::kiln::ast::types::TypeView;
        after_walk(
            "constexpr bool make(int) { return true; }
struct S { ~S() noexcept(make(0)); };
void g() noexcept(make(1));
__attribute__((sysv_abi)) void h() noexcept(make(2));
",
            |w| {
                let ast = w.ast;
                let of_kind = |k: DeclKind| -> Vec<DeclId> {
                    ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == k).collect()
                };
                let dtor = of_kind(DeclKind::CXXDestructor)[0];
                let noexcept_of = |q: QualType| {
                    let mut got = None;
                    let find = |q: QualType, got: &mut Option<ExprId>| {
                        slots(&ast.types, q, &mut |s| {
                            if let Slot::Operand(NOEXCEPT, e) = s {
                                *got = Some(e);
                            }
                        });
                    };
                    find(q, &mut got);
                    if let TypeView::Attributed { modified, .. } = ast.types.view(q.ty()) {
                        find(modified, &mut got);
                    }
                    got
                };
                let fns = of_kind(DeclKind::Function);
                let ty = |d: DeclId| ast.decls.get(d).ty().expect("a type");
                let attributed =
                    |d: DeclId| matches!(ast.types.view(ty(d).ty()), TypeView::Attributed { .. });
                let g = *fns
                    .iter()
                    .find(|&&d| !attributed(d) && noexcept_of(ty(d)).is_some())
                    .expect("g");
                let h = *fns.iter().find(|&&d| attributed(d)).expect("h: sugared");
                assert!(crate::demand::deferrable(w, dtor), "a destructor is deferrable");
                assert!(!w.is_local(dtor) && !w.is_local(g) && !w.is_local(h));
                assert!(counting(w), "the cache is filled");
                for (f, sugared) in [(g, false), (h, true)] {
                    assert!(!crate::demand::deferrable(w, f));
                    let q = ty(f);
                    let e = noexcept_of(q).expect("its noexcept(e)");
                    assert!(!is_dependent(w, Op::Expr(NOEXCEPT, e)));
                    w.op_clean_types.clear();
                    let mut first = Vec::new();
                    assert!(function_type(w, dtor, q, &mut first, 0), "sugared {sugared}");
                    assert!(first.is_empty(), "the destructor's is not read: {first:?}");
                    let (_, bits) = cached_bits(w, q);
                    assert_eq!(bits & FN_CLEAN, 0, "sugared {sugared}: not cached clean");
                    let mut second = Vec::new();
                    assert!(function_type(w, f, q, &mut second, 0));
                    assert_eq!(second, vec![Op::Expr(NOEXCEPT, e)], "sugared {sugared}");
                }
            },
        );
    }

    /// A source whose operand units hold site-9 names, operands under
    /// macros, templates and aliases: `n` copies of the shapes of
    /// [`wp210_operand_structures_stay_within_byte_bound`].
    fn names_source(n: usize) -> String {
        use std::fmt::Write as _;
        let mut src = String::from(
            "int make(int);\n\
             namespace q { struct A {}; template <class T> struct W {}; }\n\
             template <class T, int N> struct Box { T data[N]; int size() const noexcept { return N; } };\n\
             template <class T> using PairBox = Box<T, sizeof(T) + 1>;\n\
             #define MK(ID) \\\n\
               struct S_##ID { int v = ID; decltype(make(ID)) f() const noexcept(sizeof(q::W<S_##ID>) == 1) { return make(v); } }; \\\n\
               inline int use_##ID(const PairBox<S_##ID>& b, q::W<q::A> *) { return b.data[0].f() + b.size(); }\n",
        );
        for i in 0..n {
            let _ = writeln!(src, "MK({i})");
        }
        src
    }

    // WP-210 fix round 2 (SF-C, mutant M4): `write_name_entry` with one
    // scratch stream reused across entries (`Stream::clear_reuse`) writes
    // what it writes with a fresh stream per entry, the slow path it
    // replaced. The pair tests cannot tell: corruption alike on both sides
    // of a pair is invisible to them. The scratch starts dirty (bytes and
    // a cause), as after an entry.
    #[test]
    fn a_reused_scratch_writes_what_fresh_streams_write() {
        after_walk(&names_source(6), |w| {
            let ast = w.ast;
            let ledger = w.ledger.take().expect("ledger kept");
            let mut ops: Vec<Op> = ledger
                .rows
                .iter()
                .filter(|r| r.entity.is_some() || r.spec.is_some())
                .map(|r| Op::of_row(ast, r, r.holder))
                .collect();
            ops.push(Op::Unkept(TOO_MANY));
            let names = ops.iter().filter(|o| matches!(o, Op::Name(..))).count();
            assert!(names >= 40, "the source has site-9 names: {names}");
            let mut reused = Stream::new();
            let mut scratch = Stream::new();
            scratch.uv(7).indeterminate(Cause::Unaccounted("dirty"));
            let mut fresh = Stream::new();
            // Each entry twice running: were a node the first wrote a
            // back-reference in the second, the two would differ (the
            // cleared scratch takes a new identity, as a fresh stream has;
            // today `write_ref` writes no node, so no back-reference).
            for op in ops.iter().flat_map(|&o| [o, o]) {
                let a = write_name_entry(w, &mut reused, &mut scratch, op);
                let b = write_name_entry(w, &mut fresh, &mut Stream::new(), op);
                assert_eq!(a, b, "{op:?}");
                assert_eq!(reused.as_bytes(), fresh.as_bytes(), "after {op:?}");
                assert_eq!(reused.cause(), fresh.cause(), "after {op:?}");
            }
            w.ledger = Some(ledger);
        });
    }

    // WP-210 fix round 2 (variants): `write_name_entry`, the fast path of
    // a site-9 or unkept entry, writes and keeps what [`entry`], its slow
    // path, does: whether it is written, its bytes and cause, what it
    // feeds the names digest, the marks it leaves.
    #[test]
    fn a_name_entry_is_what_entry_writes() {
        after_walk(&names_source(6), |w| {
            let ast = w.ast;
            let ledger = w.ledger.take().expect("ledger kept");
            let mut ops: Vec<Op> = ledger
                .rows
                .iter()
                .filter(|r| r.entity.is_some() || r.spec.is_some())
                .map(|r| Op::of_row(ast, r, r.holder))
                .collect();
            ops.push(Op::Unkept(TOO_MANY));
            assert!(ops.len() >= 40, "{}", ops.len());
            let mut scratch = Stream::new();
            for &op in &ops {
                w.names = Some(slip_model::wire::Encoder::default());
                let marks = w.unit.operands.marks.len();
                let mut gs = Stream::new();
                let fast = write_name_entry(w, &mut gs, &mut scratch, op);
                let fast_names = w.names.take().map(|e| e.as_bytes().to_vec());
                let fast_marks = w.unit.operands.marks.len();
                w.unit.operands.marks.truncate(marks);
                w.names = Some(slip_model::wire::Encoder::default());
                let (es, slow, _) = entry(w, op);
                let slow_names = w.names.take().map(|e| e.as_bytes().to_vec());
                assert_eq!(fast, slow, "{op:?}");
                if slow {
                    assert_eq!(gs.as_bytes(), es.as_bytes(), "{op:?}");
                    assert_eq!(gs.cause(), es.cause(), "{op:?}");
                }
                assert_eq!(fast_names, slow_names, "{op:?}");
                assert_eq!(fast_marks, w.unit.operands.marks.len(), "{op:?}");
            }
            w.ledger = Some(ledger);
        });
    }

    /// The translation unit's digest of `src` (C++20, `main.cpp`, no
    /// rules), then one digest over every unit's key and digest, in
    /// group order.
    fn pinned_digests(src: &str) -> (String, String) {
        use slip_model::digests::Unit;
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let (ast, sm) = (p.ast, p.sm);
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(crate::STACK_SIZE)
                        .spawn_scoped(s, || {
                            let path = |_: slip_kiln::kiln::source::FileId| b"main.cpp".to_vec();
                            let input =
                                crate::Input { ast, sm, subject_path: &path, inclusions: None };
                            let options = crate::Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: crate::Detail::All,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            let out = crate::digest(&input, &options);
                            let mut all = slip_model::hash::Hasher::new();
                            let mut operand_units = 0usize;
                            for g in &out.digests.groups {
                                for u in g.units.iter().flatten() {
                                    operand_units += usize::from(u.flags & Unit::OPERAND != 0);
                                    all.update(&u.key.0)
                                        .update(&u.digest.0)
                                        .update(&u.flags.to_le_bytes());
                                }
                            }
                            assert!(operand_units > 0, "the source has operand units");
                            (out.digests.tu.to_string(), all.finalize().to_string())
                        })
                        .expect("spawn")
                        .join()
                        .expect("join")
                })
            },
        )
        .expect("parse")
    }

    // WP-210 fix round 2 (SF-C): absolute digests of sources whose operand
    // units hold site-9 names and operand groups, so a change that alters
    // both sides of every pair alike (M4: a scratch stream not cleared)
    // fails here. A change of the digest format updates them on purpose.
    // WP-261: a namespace's `attrs` by class (`spec/digest-kinds.md` §10.1
    // "A namespace"); both sources hold namespaces. WP-353: every
    // expression's `templ::expr_maps` gains the `dependent_using_owner` row,
    // and WP-362 the `dependent_member_found` row. WP-802: a `sizeof` and an
    // `alignof` write the alignment they keep.
    #[test]
    fn operand_unit_digests_are_pinned() {
        use std::fmt::Write as _;

        let cases: [(&str, String, &str, &str); 2] = [
            (
                "macro shapes",
                names_source(3),
                // Kiln WP-4479 records the PairBox Alias accounts. WP-4544
                // accounts for the macro-written ordinary calls. Form 5
                // replaces its Alias sentinel with the three PairBox units.
                // Kiln WP-5055 charges each `PairBox<S_n>` alias key: its
                // `sizeof(S_n)` reads `S_n`, whose extent the replay of the
                // exception specification (`noexcept(sizeof(q::W<S_n>) ==
                // 1)`) re-opens and records a miss in.
                "4332d39af38ec707f26142d188956f757caf83491d72095f535464983dc63f44",
                "22c3ef3f2639bdab7b293c7452e8c72c4fc242fbf130cee30a430227c2fc5a72",
            ),
            (
                "friend specialisation rows",
                "struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; struct R : Base {}; }
template <class U> int fg(U *, char (*)[4]);
template <class T> struct G { friend int fg<>(G *, char (*)[sizeof(typename T::X)]); };
G<n::S> gs;
G<n::R> gr;
int use(n::S *p, decltype(sizeof(n::R)) k) noexcept(sizeof(G<n::S>) > 0);
"
                .to_owned(),
                // WP-241 (Kiln WP-4018): the friend's `G *` rows are T5's, no
                // longer `unjoined` (see the test above).
                // Kiln WP-4516 defines the odr-used G<n::R> and G<n::S>
                // default constructors, adding their two definition units.
                // WP-475 pairs each content-keyed friend with its written
                // operand digest when computing the friend key.
                "3a04b0f9b4a1817f0eff46fc2a405784e242343074286090a1658112e26c08d2",
                "b642aa644c390b723d4a5371e777af5691dfe4dce4ffcbcf4be9c05c6fd1a823",
            ),
        ];
        let mut got = String::new();
        let mut ok = true;
        for (what, src, tu, all) in &cases {
            let (t, a) = pinned_digests(src);
            ok &= t == *tu && a == *all;
            let _ = writeln!(got, "{what}: tu {t} all {a}");
        }
        assert!(ok, "pinned digests changed:\n{got}");
    }

    // WP-210 fix round 2 (SF-E): on the production path (`run_kept`, no
    // `keep_ledger`) the ledger, the clean-type cache, the presence masks,
    // the unit-class memo are released once `<order>`'s operand unit is
    // finished, and nothing after it builds them again (in debug builds,
    // `DebugChecks::released` stops a rebuild on every fixture): at the
    // end of the walk they hold nothing.
    #[test]
    fn wp210_operand_structures_are_released_after_order() {
        let src = names_source(6);
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let (ast, sm) = (p.ast, p.sm);
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(crate::STACK_SIZE)
                        .spawn_scoped(s, || {
                            let path = |_: slip_kiln::kiln::source::FileId| b"main.cpp".to_vec();
                            let input =
                                crate::Input { ast, sm, subject_path: &path, inclusions: None };
                            let options = crate::Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: crate::Detail::All,
                                names: true,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            crate::walk::run_kept(&input, &options, &[], |w, written, _| {
                                assert!(
                                    written.iter().filter(|u| u.operands.is_some()).count() >= 6,
                                    "the source has operand units"
                                );
                                #[cfg(debug_assertions)]
                                assert!(w.checks.released, "released after <order>");
                                assert!(w.ledger.is_none(), "the ledger is released");
                                assert_eq!(w.op_clean_types.capacity(), 0, "the clean-type cache");
                                assert_eq!(w.expr_flags.capacity(), 0, "the expression masks");
                                assert_eq!(w.decl_flags.capacity(), 0, "the declaration masks");
                                assert_eq!(w.unit_class_cache.capacity(), 0, "the unit classes");
                            });
                        })
                        .expect("spawn")
                        .join()
                        .expect("join");
                });
            },
        )
        .expect("parse");
    }
}
