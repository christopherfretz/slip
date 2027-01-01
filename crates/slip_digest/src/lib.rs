//! Entity keys and the semantic digest (`spec/digest.md`).
//!
//! The trusted base of Slip's correctness argument
//! (`docs/design/03-equivalence.md`): kept small, specified field by field
//! against Kiln's AST, and reviewed twice.
//!
//! [`digest`] walks one finished translation unit and returns its
//! `digests` section (`spec/digest.md` §11), the counters of §12, why each
//! indeterminate unit is one, and optionally a readable name per unit.
//!
//! # The shape of the walk (WP-024)
//!
//! One context, `walk::Walk`, owns everything a walk keeps: the memo of
//! type digests, the table of keys, the worklist of units and the state of
//! the unit being written (its local ordinals). One type,
//! `stream::Stream`, is the only way bytes reach a hash: it has the
//! primitives of `spec/model.md` §2 (`uv`, `sv`, `bool`, `bytes`,
//! `digest`, `count`), `opt` (the presence byte of `?`), `tag` (a variant
//! row's number), `flags` (a record's `bit` rows gathered by
//! `stream::FlagWord`, `spec/digest-kinds.md` §2.1), and `indeterminate`,
//! `absorb` and `pending` for causes. A cause other than `Pending`
//! replaces `Pending`; otherwise the first cause met is kept.
//!
//! The walk is driven by `walk::run`: every declaration of the arena is
//! classified (`units::unit_class`), the declared units and the
//! instantiations are queued, and writing a `Ref` to an implicit entity
//! queues it as a derived unit (`spec/digest.md` §2.2); each entity is
//! queued once. Units are then keyed, checked for collisions (§3.4) and
//! grouped (`groups`).
//!
//! # The functions other areas call
//!
//! Every function takes the walk and the stream it writes to, and writes
//! one encoding of `spec/digest-kinds.md` §1.3:
//!
//! | Function | Writes |
//! |---|---|
//! | `Walk::write_ref(s, d)` (`refs.rs`) | `ref`: a `DeclId` resolved to its entity (through a using-shadow), `Ref::template_param` for a template parameter, `Ref::local` for a local entity, else the mapped `KeyId`; queues a derived unit |
//! | `Walk::write_ref_opt(s, d)` | `ref` of an `Option<DeclId>`: `Ref::none` when absent |
//! | `Walk::write_refs_sorted(s, ds)` | `ref*sorted` |
//! | `Walk::key(d)` (`keys.rs`) | nothing: the entity's key, mapped, with the cause it carries |
//! | `Walk::write_key(s, d)` | `key`: the mapped `KeyId` as a `digest` |
//! | `Walk::write_name(s, n)` | `name`: a `DeclName` as the `Name` of §3.2 |
//! | `Walk::write_sym(s, sym)` | `sym`: a symbol's spelling |
//! | `Walk::write_type(s, q)` (`types.rs`) | `type`: the type digest of a `QualType` |
//! | `Walk::write_type_opt(s, q)` | `type?` |
//! | `Walk::write_types(s, qs)` | `type*` |
//! | `Walk::write_exc_spec(s, e)` | `enum ExcSpec` in normal form (§4.5) |
//! | `Walk::write_canonical_nns(s, n)` | `enum Nns`, canonical (§4.6); only where the canonical form loses nothing (WP-041 "Fix round 4") |
//! | `Walk::write_written_nns(s, n)` | a qualifier an expression the full walk writes holds: canonical, the written form read (rule 11) |
//! | `Walk::write_template_name(s, n)` | `enum TemplateName`, canonical |
//! | `Walk::write_args(s, l)` | `enum ArgView*` of a canonical list |
//! | `Walk::write_func_proto(s, p, exc)` | `record FuncProto` |
//! | `Walk::decl_node(s, d, e)` (`decl.rs`) | the rows of `DeclNode` (§5.3) of declaration `d` of entity `e`, with `DeclFlags` and `DeclMisc` merged over the entity's declarations |
//! | `Walk::decl_stream(s, d, e)` | a declaration's stream (§5.1): `decl_node`, then `decl_data::cold`, `attrs::decl_attrs`, `templ::decl_maps`, `other::module_rows` |
//! | `Walk::content_hash(e)` | the unit digest of a content-keyed entity, paired with its operands for its discriminator |
//! | `templ::template_head(w, s, l)` | the template head of a key (§9, §3.3): `record TemplateParamList`, each parameter as its `DeclNode` rows |
//! | `templ::template_head_unit(w, s, l)` | `record TemplateParamList` as a unit writes it: each parameter's whole stream, defaults included |
//! | `templ::template_parm_info(w, s, d)`, `templ::template_info(w, s, d)` | `record TemplateParmInfo`, `record TemplateInfo` (the pattern written whole) |
//! | `local::ordinal(w, d)` | the ordinal of a local entity of the unit (digest §4.3), first met first |
//! | `demand::deferrable(w, f)` | whether a function is of the deferrable class (§11.2) |
//! | `expr::child(w, s, e)`, `expr::child_opt`, `expr::requires_clause` (`expr.rs`) | `child`: one expression, its common rows, its kind's, `ColdExprData`'s and `templ::expr_maps` (§7); a kind not yet filled is pending (`Area::Expr`) |
//! | `expr::child_keep_paren(w, s, e)` | `child`, an outermost `ParenExpr` written with its rows: for a `DependentDecltype` profile (§7 "Parentheses") |
//! | `expr_dep::profile(w, s, p)`, `expr_dep::profile_expr(w, s, e)` | `profile`: a canonical expression operand (§4.4), walked with the stream's expression state put aside and a fresh numbering frame (`walk::ExprState::profile`), both restored after; the outermost parenthesis kept |
//! | `expr_dep::profile_local(w, s, d)` | `ref` of a local object while a profile is walked (`Walk::write_ref`): declared inside it, the frame's `Ref::local`; a function parameter, `Ref::param` (scope depth, position); else the unit's ordinal |
//! | `expr_dep::decl_name(w, raw)` | nothing: the `Name` (§3.2) of a raw `DeclName` word, as `Walk::plain_name` names a declaration, with its cause |
//! | `stmt::child(w, s, st)`, `stmt::child_opt` (`stmt.rs`) | `child`: one statement, its rows in table order (§6), one level of `walk::NODE_LIMIT` for a chain of tails (`stmt.rs` "The walk") |
//! | `value::value(w, s, v)`, `value::string(w, s, l)` (`value.rs`) | `value`: a constant in place by structure, a constant it points to by content digest (§8); `string`: a string literal by content (§10.3) |
//! | `local::write_decl(w, s, d)` | `decl` (§2.4): a local entity's ordinal and stream, a block-scope variable with linkage a `ref`, a block-scope function a `ref` and its own default arguments; a local type its number, then its stream and its members' the first time (§4.3) |
//! | `local::owner(w, d)` | nothing: the owner of a local entity (§4.3), `None` when no stream numbers it |
//! | `local::numbering(w, o)` | nothing: owner `o`'s local types and objects by declaration (§4.3 "Numbering an owner"), memoised; `local::number_all(w)` numbers every owner before the first unit and seals the memo |
//! | `local::type_number(w, t)`, `local::known_number(w, t)` | nothing: a local type's `n` (the second reads the memo only, for `names.rs`) |
//! | `local::unit_of(w, d)`, `local::outer(w, d)` | nothing: the unit whose stream holds a local declaration; the owner's key and index a `Ref::outer` writes (§4.1) |
//! | `local::stream_source(w, e)` | nothing: the declaration whose stream the unit of `e` writes, which the numbering walks |
//! | `local::lambda_expr(w, s, e)` | `LambdaExpr.a` (§7): the closure's `decl`, rule 6's causes inside a key or a type |
//! | `decl_func::{function_data, var_data, param_data, let_data}(w, s, d)` | one `record T` of §5.4 each; a function's and a variable's language linkage (§5.6 `ScopeData`) |
//! | `demand::effective_kind(w, e)` | nothing: the one specialisation kind the digest reads for an entity (§11.10): whether it has one from Kiln's `SpecInfo`/`MemberSpecInfo` records, which instantiation kind from Kiln's `Ast::governing_explicit_inst_kind` |
//! | `demand::definition_class(w, e)` | nothing: whether the entity is of the §11.9 definition class, whose definition is the resolved unit `definition` |
//! | `demand::pattern_holds_placeholder(w, e)` | nothing: whether the declared type of the pattern an instantiation comes from holds a placeholder (§11.9: the type is then `definition`'s) |
//! | `demand::write_resolved(w, e, owner, p, disc, body)` | a resolved unit of `owner` (§11.1): its key, class, file and cause; `body` writes its stream |
//! | `decl_func::{function_definition, var_definition}(w, s, e, def)`, `decl_class::{record_definition, enum_definition}(w, s, def)`, `templ::spec_definition(w, s, e)` | the rows of the resolved unit `definition` (§11.9) |
//! | `decl_func::var_type(w, d, e)` | nothing: the type a variable's unit holds, an array of unknown bound completed by another declaration |
//! | `units::defining_decl(w, e)` | nothing: the defining declaration of a variable ([basic.def]) or Kiln's `definition` of another entity |
//! | `Walk::linkage_spec(d)` (`keys.rs`) | nothing: the innermost `LinkageSpec` around `d` and its language (`None` for an unknown byte), through every enclosing scope; `Walk::in_c_linkage(e)` asks Kiln's `Ast::language_linkage` |
//! | `decl_class::{typedef_data, enum_data, enumerator_data, record_data, field_data}(w, s, d)` | one `record T` of §5.5 each |
//! | `decl_class::ctor_init(w, s, i)` | `record CtorInit` (§5.5), for `ColdDeclData` `ctor_inits` |
//! | `decl_scope::{friend_target, namespace_data, static_assert_data, file_scope_asm, cold}(w, s, d)` | one `record T` of §5.6 each, and the rows of `ColdDeclData` (§5.7), each map read from the declaration Kiln keys it by |
//! | `templ::templ_link(w, s, l)` | `record TemplLink` (§9.1), which brings in `SpecInfo`, `MemberSpecInfo` or `PartialSpecInfo` (§9.4) |
//! | `templ::expr_maps(w, s, e)` | the `in` rows of `TemplateTables` keyed by `ExprId` (§9.5), each in its empty form when absent |
//! | `local::lambda_data(w, s, l)` | `record LambdaData` (§10.4) with its captures (`LambdaCapture`, `CaptureKind`, `LambdaMangling`) |
//! | `fp::fp_override(s, o)` | `record FpOverride` (§6.1) |
//! | `attrs::decl_attrs(w, s, d)` | `attrs` of a declaration over its chain, a list per declaration, the definition's apart (a parameter's: parameter i of its function's declarations), then `AnnotArena` `of_decl` and `of_base` (§10.1, §10.5) |
//! | `attrs::stmt_attrs(w, s, l)` | `attrs` of a statement (`AttributedStmt.a`): the nodes of list `l` in stored order (§10.1) |
//! | `enclosing::write(w, s, e)` | the walk's row `enclosing` (§1.7) at the end of the unit of `e` when it is at namespace scope: its linkage, whether an unnamed namespace encloses it, and the visibility each declaration takes from its namespaces (WP-113) |
//! | `other::module_rows(w, s, d)` | the rows `points` and `explicit_defs` of `ModuleTable` (§10.7), from the first declaration; empty forms when ownership is not tracked |
//! | `order::write(w, s)` | the order unit's stream (digest §2.1): the keys of the variable definitions at namespace and class scope in order, then the translation unit's imports (§10.7) |
//! | `templ::decl_maps(w, s, d)` | the `in` rows of `TemplateTables` keyed by `DeclId` (§9.5), each in its empty form when absent |
//! | `templ::param_object(w, s, d)` | the value of a `TemplateParamObject` (`param_object_values`), at its `data` position |
//!
//! A key is computed with the unit's state put aside (`Walk::in_key`):
//! an area must not write a local ordinal from inside one (`write_ref`
//! writes the key's own `Ref::outer` there, `local::key_outer`, WP-354).
//!
//! A `Ref` to a local entity bumps `UnitState::local_uses`, so that a type
//! digest that holds one is memoised for the unit only (digest §4.2); an
//! area that writes such a reference without `write_ref` must do the
//! same. A key's `Ref::outer` bumps it too: the same type is written
//! another way in a unit's stream, so the parse-wide memo must hold
//! neither.
//!
//! # What bounds the stack
//!
//! Every recursive step (a type, a key, an `Nns`, a template name, an
//! argument list, a template head, a declaration stream) enters one level
//! of `walk::DEPTH_LIMIT` (200); past it the stream is indeterminate with
//! `Unaccounted("walk/depth")`. Each memoised entry (keys, views, probes,
//! types, content digests, constants) records its intrinsic nesting height
//! and is hit only when `depth + height <= DEPTH_LIMIT` (WP-208), so the
//! stack stays bounded by `DEPTH_LIMIT` while the `walk/depth` outcome
//! never depends on walk order or memo warmth.
//!
//! Statements and expressions nest far deeper than 200 (LLVM has call and
//! operator chains thousands of levels deep), so they have their own
//! count: `Walk::enter_node`/`leave_node`, limit `walk::NODE_LIMIT`
//! (10 000), past which the stream is indeterminate with the same cause.
//! The expression walk does not recurse for the kinds `expr.rs` and
//! `expr_core.rs` write (`expr.rs` "The walk"): their children are items
//! of one heap stack, so an operator, call, member or cast chain of any
//! length takes one level (`tests/expr_chains.rs`: 20 000 operators and
//! 4 000 member calls, linear). A level is entered by each `expr::child`
//! (a kind function of `expr_init.rs`, `expr_dep.rs`, `expr_misc.rs`
//! calling it, a declaration or type reaching an expression) and is to be
//! entered by each statement the statements package walks.
//!
//! `digest` therefore needs a stack of [`STACK_SIZE`] (64 MiB): it must
//! run on a thread of at least that size (the tests' runner does,
//! `tests/common/mod.rs` `on_walk_stack`). The figure comes from measured
//! frames (`expr::tests::frames_fit_the_stack`): one node level is about
//! 510 bytes (the path a kind of another file takes: `child`, `walk`,
//! `walk_items`, the kind's function, `child` again), the walk at
//! `DEPTH_LIMIT` levels of types and keys about 0.47 MB, so both limits
//! need about 5.6 MB; `STACK_SIZE` is more than four times that, which
//! the test asserts. A package whose recursion through `enter_node` has
//! larger frames (a statement's walk) adds its path to that test.
//!
//! A lambda-expression is a `DEPTH_LIMIT` level (the closure's `decl`),
//! not a node level: `stmt::tests::frames_fit_the_stack` measures a
//! nesting of lambdas (about 4.3 KB each, 5.9 KB through a statement
//! expression) and asserts `NODE_LIMIT` statement levels plus
//! `DEPTH_LIMIT` lambda nestings fit in a quarter of `STACK_SIZE`
//! (`tests/local_chains.rs`: 150 nestings are `walk/depth`). Numbering an
//! owner (`local.rs`) walks the owner's stream in a mode of the same walk;
//! `local::number_all` numbers every owner before the first unit, so a
//! numbering never runs on top of a unit's walk and the stack holds one
//! walk at a time (a numbering asked for later is `local/late-numbering`,
//! which the pair tests check never happens).
//!
//! These are frames of the test profile only, which builds this crate at
//! opt-level 1 (WP-1029; `x86_64`). At opt-level 0 the two tests measured
//! 8.6 MB and 14.5 MB where they now measure 5.6 MB and 6.6 MB. The worker
//! package must measure the release profile, on the corpus, before
//! `STACK_SIZE` (and the scheme that runs `digest`) is fixed.
//!
//! # How to fill an area
//!
//! A pending function has its final signature and the body
//! `s.pending(Area::X)`: the unit becomes indeterminate with
//! `Cause::Pending(Area::X)` and the fixed placeholder `uv 0` keeps the
//! stream well formed. A pending function of `decl_func.rs`,
//! `decl_class.rs` and `decl_scope.rs` also writes, after the placeholder,
//! the statements and expressions its record owns (a *reach stub*), so
//! that statements and expressions can be reached and tested before the
//! payload records land. The package that fills an area replaces the bodies
//! in its module, writes the rows of its tables in table order with the
//! functions above, adds its pair tests (`tests/differ/<short>/<row>/` and
//! the other roots), removes the names from `tests/tables/untested.txt`
//! with `SLIP_BLESS=1 cargo test -p slip_digest --test tables`, and
//! removes nothing else. The last area removes `Area` and
//! `Cause::Pending`.
//!
//! # How to fill an expression kind
//!
//! `expr::dispatch` lists all 97 `ExprKind` variants. A kind of
//! `expr_init.rs`, `expr_dep.rs` or `expr_misc.rs` is a function
//! `pub(crate) fn <snake_kind>(w, s, e)` of that file, whose body is
//! `s.pending(Area::Expr)` until its package fills it; `expr.rs` need not
//! change. `child` has already written the common rows (`kind`, the value
//! category, the object kind, `deps`, `ty`) and writes the `ColdExprData`
//! rows and `templ::expr_maps` after the function returns, so the function
//! writes the rows of its kind only, in table order. To read the node:
//! `expr::node(w, e)` (kind, the per-kind bits 4-7 in place, `aux`, `a`,
//! `b`, `ty`) and the `ExprArena` accessors (`w.ast.exprs`); to turn a
//! word into an id, `expr::expr_id`, `expr::decl_id`, `expr::expr_list`
//! (a word of 0 is the given `Unaccounted` cause, never a panic); to write
//! children, `expr::child`, `expr::child_opt`, `expr::children`
//! (`child*`); for bits and `aux` values no row accounts for,
//! `expr::check_bits` and `expr::check_aux`. The rows of `ColdExprData`
//! that a kind owns are functions of its file too
//! (`expr_init::designators`, `expr_misc::array_trait_extra`,
//! `expr_misc::offsetof_components`, `expr_misc::offsetof_layout`), called
//! by `expr::cold` where their row stands.
//!
//! What a dispatch over a Kiln enumeration must look like: every variant
//! listed, no `_` arm, no `..` over variants, a view destructured without
//! a rest pattern (`spec/digest.md` §13 obligation 2).

#![forbid(unsafe_code)]

use slip_kiln::kiln;
use slip_model::Digest;
use slip_model::digests::{GroupClass, GroupSum};

/// The tables of `spec/digest-kinds.md` as Rust, generated by
/// `tests/tables.rs` (WP-023).
#[rustfmt::skip]
pub(crate) mod tables;

mod attempts;
mod attrs;
mod bodies;
#[cfg(test)]
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod contents;
mod decl;
mod decl_class;
mod decl_func;
mod decl_scope;
mod demand;
mod emitted;
mod enclosing;
mod expr;
mod expr_core;
mod expr_dep;
mod expr_init;
mod expr_misc;
mod expr_profile;
mod fp;
mod gpat;
mod groups;
mod injected;
mod keys;
pub use keys::forwarder_keys;
mod linker_text;
pub use linker_text::{asm_makes_names, has_linker_text};
mod local;
mod macro_walk;
pub mod map;
mod names;
mod nominee;
mod ns_refs;
mod operands;
mod order;
mod other;
mod own_lists;
mod own_spelling;
mod owned;
mod owned_lists;
mod placed;
mod pure;
pub mod query;
pub mod reach;
pub mod records;
mod refs;
pub mod relax;
pub mod relax_str;
mod rule_use;
mod sites;
pub mod spelling;
pub mod start_up;
mod stmt;
mod stream;
mod subst;
pub mod symbols;
mod templ;
mod tokens;
pub mod trace;
pub mod tree;
mod types;
mod units;
mod value;
mod walk;
#[cfg(test)]
mod wp208_tests;
#[cfg(test)]
mod wp383_tests;

#[cfg(test)]
mod tests;

pub use attempts::PLACE_REASONS;
pub use gpat::RelaxScope;
pub use kiln::ast::DeclId;
pub use names::display_name;
pub use ns_refs::{NamespaceOpening, NamespacePart};
pub use own_lists::{Fixed, FixedAs, Made};
pub use owned::{Class, ReadOnly, ReadOnlyFiles, SkippedIncludePolicy};
pub use relax::{
    Candidate, CandidateKind, MarkedPart, Relax, RelaxMissing, RelaxTables, RelaxedSite,
    RelaxedUnit, SetElem, SetElemMeta, SetSiteData, SiteDecision, SiteKind, SitePredicate,
    StringSiteData, encode_marked_content, encode_sel,
};
pub use relax_str::{MarkableEdit, RelaxSide, markable_edits_from_overlay};
pub use rule_use::CutDetail;
pub use walk::STACK_SIZE;

/// A finished translation unit (`spec/digest.md` §1 rule 4).
///
/// Callers computing a digest must first exclude units with error
/// diagnostics. The AST alone cannot establish that a recovered
/// constructor's initializer list is complete (Kiln AST §8.6).
pub struct Input<'a> {
    pub ast: &'a kiln::ast::Ast,
    pub sm: &'a kiln::source::SourceManager,
    /// The subject path of a buffer (digest §11): the caller knows the
    /// roots. Empty for a buffer that is no file.
    pub subject_path: &'a dyn Fn(kiln::source::FileId) -> Vec<u8>,
    /// The translation unit's inclusion directives (`spec/verify.md` §2.1,
    /// WP-180), read under a non-empty rule table (or ownership query) to
    /// account for guard-skipped inclusions. `None` when not recorded (empty
    /// rule table walks do not read it; a walk under rules with per-file
    /// ownership fails closed if absent).
    pub inclusions: Option<&'a slip_kiln::inclusions::Inclusions>,
}

impl std::fmt::Debug for Input<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Input").finish_non_exhaustive()
    }
}

/// Which groups carry their unit lists (`spec/digest.md` §11).
#[derive(Clone, Copy, Debug)]
pub enum Detail<'a> {
    None,
    All,
    Groups(&'a [(GroupClass, Vec<u8>)]),
    /// digest §11: every group whose sum is not in the list, and every
    /// group with an indeterminate unit.
    Differing(&'a [GroupSum]),
    /// The groups of the first list, and every group whose sum is not in the
    /// second (WP-1119).
    GroupsAndOthers(&'a [(GroupClass, Vec<u8>)], &'a [GroupSum]),
}

/// How to walk.
#[derive(Clone, Copy, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches (names, rule use, the reach net, owned lists), set one at a time"
)]
pub struct Options<'a> {
    pub rules: &'a slip_model::keys::RuleTable,
    /// Which files of the image are read-only (`spec/verify.md` §2.1):
    /// under a non-empty `rules`, a rule matches an entity none of whose
    /// declarations lies in one, and the namespaces around a member are
    /// mapped from the member's point of view (`owned.rs`). Not read when
    /// `rules` is empty. [`ReadOnly::EVERY_FILE`] where the run's files
    /// are not known; [`ReadOnly::files`] of [`ReadOnlyFiles`] for the verify
    /// job.
    pub read_only: ReadOnly<'a>,
    /// Program-wide entities and whole namespaces that were already in the
    /// target namespace before the edit (`spec/verify.md` §2.1, WP-144).
    /// Strictly ascending. Not read when `rules` is empty.
    pub existing: &'a [Digest],
    /// Local entities that were already in the target namespace before the
    /// edit, each paired with the subject path of a file a declaration of
    /// it lies in (`spec/verify.md` §2.1, WP-144). Strictly ascending by
    /// `(key, file)`. Not read when `rules` is empty.
    pub existing_local: &'a [slip_model::declared::ExistingLocal],
    /// Pre-existing owned namespace openings (`spec/verify.md` §2.1, WP-223),
    /// each `(ns_key, file)` enumerated from map shards. Presence-only: sets
    /// `stays`/`holds[0]` for the namespace when an owned opening lies in
    /// `file`, never sets `listed` and never makes any entity existing.
    /// Strictly ascending by `(key, file)`. Not read when `rules` is empty.
    pub existing_openings: &'a [slip_model::declared::ExistingOpening],
    pub detail: Detail<'a>,
    /// Fill `Output::names`.
    pub names: bool,
    /// Fill `Output::rule_use` (`spec/verify.md` §9.1, §9.5).
    pub rule_use: bool,
    /// Enable the reach net (`reach.rs`, WP-122): record every expression node
    /// the walk writes or reads, and make any templated unit whose extent holds
    /// an unreached audited node in no accounted class indeterminate with
    /// `Cause::Unaccounted("spelling/unreached")`. Off by default.
    ///
    /// Requires the parse's `decl_extents` and written-reference tables
    /// (Kiln's `decl_extents` and `written_refs`, both turned on by
    /// `slip_kiln`'s `ParseOptions::written`): without `decl_extents` no node
    /// can be placed in a unit, and every unit is refused with
    /// `Cause::Unaccounted("reach/no-extents")` (`reach::REACH_NO_EXTENTS`,
    /// WP-122 FR3 SF4).
    pub reach_net: bool,
    /// Fill `Output::owned_lists` and `Output::owned_unkeyed`
    /// (`spec/model.md` §8.10, WP-172): run only when `rules` is empty and
    /// `read_only` is the run's files; inert (`false` reads nothing and
    /// changes no byte).
    pub owned_lists: bool,
    /// Fill `Output::symbols` and count what has none (`symbols.rs`, WP-713),
    /// for the compiler that it names, and mark those that its rules can
    /// change (`symbols::Asked::touch`). They are the walk's own
    /// `rules` in an image, and in a walk of the source, which maps nothing,
    /// those that lead to the image.
    /// Reads the keys the walk formed and forms none, so no digest moves.
    pub symbols: Option<symbols::Asked<'a>>,
    /// The dependent name tokens a rename respelled (`Declared.tokens`,
    /// `spec/verify.md` §2): the walk of the post-image writes such a name
    /// as its old spelling where the rows of its entry say each instantiated
    /// use denotes a subject a rule renames (`spec/digest.md` §8.2). Empty
    /// everywhere but a verify job's post-image walk: then nothing is read
    /// and no byte moves.
    pub tokens: &'a [slip_model::declared::Token],
}

/// Kiln's witness answer for the directives of one using-directive key
/// (WP-255, Kiln `spec/ast.md` §18.16.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NominationWitnesses {
    /// Every directive of the key answers exactly, and no lookup found a
    /// moved declaration through any of them.
    Clear,
    /// Every directive answers exactly, and lookups found moved declarations
    /// through them: this many witnesses.
    Witnessed(u64),
    /// Some directive's answer is not exact: the reasons, ascending and
    /// unique. Empty for a key with a unit that is not a using-directive.
    Unknown(Vec<slip_model::migrate::DirectiveWitnessGap>),
}

/// One occurrence of a namespace-scope directive. The whole key is for
/// matching only. It is never an alternate offered to the comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectiveOccurrence {
    pub whole: Digest,
    /// The rule mapped the enclosing namespace of this partial reading.
    pub moved_parent: bool,
    pub site: slip_model::verdict::DirectiveSite,
}

/// One occurrence of a namespace-scope alias. The whole digest is for
/// matching only, like [`DirectiveOccurrence::whole`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliasOccurrence {
    pub whole: Digest,
    pub site: slip_model::verdict::DirectiveSite,
}

/// What a walk produces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub digests: slip_model::digests::Digests,
    /// The symbols of the functions and variables by the keys of this walk,
    /// ascending (`Options::symbols`).
    pub symbols: Vec<symbols::Symbol>,
    /// Whose the symbols are, by the unit ids of this walk (`Options::symbols`).
    pub owners: slip_model::migrate::symbols::Owners,
    /// digest §12, sorted by name; plus `digest.indeterminate.<cause>`.
    pub counters: Vec<slip_model::Counter>,
    /// Why each indeterminate unit is one (the first cause met), sorted
    /// by key.
    pub causes: Vec<(Digest, Cause)>,
    /// Every cause of each indeterminate key (WP-341, `spec/digest.md`
    /// §10): of each of its indeterminate units in `(key, digest)` order,
    /// each once, so the first is the key's cause in `causes`. Sorted by
    /// key, one entry per key of `causes`.
    pub all_causes: Vec<(Digest, Vec<Cause>)>,
    /// What the verified-by-outcome tier reads of each indeterminate key
    /// beside its causes (`spec/verify.md` §4 step 5, WP-342): one per
    /// key of `all_causes`, in its order.
    pub outcome_keys: Vec<OutcomeKey>,
    /// The keys whose every unit nominates a namespace for lookup and
    /// declares nothing (a using-directive, key kind 22, or a namespace
    /// alias, 19), with that kind; sorted by key, one entry per key. The
    /// verified-by-outcome tier reads a difference on them as a nomination
    /// (`spec/verify.md` §4 step 5 R1, WP-250).
    pub nomination_keys: Vec<(Digest, slip_model::keys::KeyKind)>,
    /// WP-255: for each using-directive key whose reading is not whole (a
    /// unit of `namespace_parts`, the dropped nomination of `spec/verify.md`
    /// §2.1), Kiln's witnesses of its directives with this image's moved
    /// declarations (the owned entities whose key a rule made); sorted by
    /// key. Only under a rule table.
    pub nomination_witnesses: Vec<(Digest, NominationWitnesses)>,
    /// For each using-directive unit at namespace scope, its scope and the
    /// namespace it nominates, by display name (WP-255): how verify pairs a
    /// dropped nomination's removed and added directive. Ascending.
    pub directive_nominees: Vec<(Digest, String)>,
    /// WP-492: every written directive by key, including repeats. A missing
    /// identity or site on any occurrence excludes the entire key.
    pub directives: std::collections::BTreeMap<Digest, Option<Vec<DirectiveOccurrence>>>,
    /// Every written namespace-scope alias by key, like `directives`.
    pub aliases: std::collections::BTreeMap<Digest, Option<Vec<AliasOccurrence>>>,
    /// For every unit, the entity as a person would write it
    /// (`verify.md` §6 `name`); sorted by key; empty unless asked.
    pub names: Vec<(Digest, String)>,
    /// How each rule was used (`spec/verify.md` §9.1, §9.2): sorted by
    /// rule, only rules with a count not 0; empty unless asked for under a
    /// table that is not empty (`rule_use.rs`).
    pub rule_use: Vec<slip_model::agreement::Use>,
    /// The keys of `Declared.kept` given to [`digest_kept`] that some
    /// entity of the walk has, one `KeptUse` each, ascending by index:
    /// its entities that stayed (`held`), that a rule reached (`via`) and
    /// that are of a kind a `kept` line cannot name (`unfit`)
    /// (`spec/verify.md` §9.2); empty when `rule_use` is.
    pub kept: Vec<slip_model::agreement::KeptUse>,
    /// The entities the `direct`, `kept_via` and `unfit` counts of
    /// `rule_use` and `kept` stand for (`spec/verify.md` §9.1, WP-220 fix
    /// round 2): per how, the first `RuleUse::NAMED_MAX` by `(how, rule,
    /// key, name)`; empty when `rule_use` is.
    pub named: Vec<slip_model::agreement::Named>,
    /// Per how (`How::index`), how many more than `named` lists.
    pub named_more: [u64; 3],
    /// Imports contributing direct names, before sampling. The job
    /// retains only those whose keys are in the actual created set.
    pub imports: Vec<slip_model::agreement::CreatedImport>,
    /// The names digests (`spec/digest.md` §9 "The names digest", WP-112):
    /// one per key whose units hold a name-derived string written
    /// symbolically, sorted by key; empty when the translation unit holds
    /// none.
    pub name_strings: Vec<NamesUnit>,
    /// The readings of owned whole-namespace references that are not
    /// whole (`spec/digest.md` §3.4, WP-141): informational, for the notes
    /// of `spec/verify.md`; sorted; empty under a table that gives no
    /// namespace a second view.
    pub namespace_parts: Vec<NamespacePart>,
    /// Owned whole-namespace references to a dependency namespace with no
    /// owned opening in this observer, where a namespace rule maps its owned
    /// view to another key (WP-143 F3): informational, sorted; empty under
    /// the empty table or an inert table.
    pub namespace_openings: Vec<NamespaceOpening>,
    /// Per-rule surplus reference counts (`spec/verify.md` §8, §9.4; WP-143
    /// Item 5): owned whole-namespace references naming a namespace with
    /// both a rule-mapped owned part and a dependency part; empty when
    /// `rule_use` is off or no namespace has both parts.
    pub namespace_surplus: Vec<slip_model::agreement::Surplus>,
    /// The owned entities whose key a rule made (WP-146 stage 1,
    /// `spec/landed/verify/WP-146.md` "Stages 0 and 1 as built"), sorted;
    /// empty when `rule_use` is not asked for or the table is empty.
    pub made: Vec<Made>,
    /// The dependency entities whose key a rule could have made (T) or
    /// would have moved were they owned (M), sorted; empty when `made` is.
    pub fixed: Vec<Fixed>,
    /// The read-only files that made a file read-only that is not so by its
    /// own path (`spec/verify.md` §9.1 section 64), strictly ascending by
    /// `file`; empty when `rule_use` is not asked for or the table is empty.
    pub read_only_cuts: Vec<CutDetail>,
    /// Which entries of `Options::existing` and `Options::existing_local`
    /// some entity of the walk matched (WP-144, `spec/verify.md` §9.1
    /// section 34); empty when `rule_use` is not asked for or the table is
    /// empty.
    pub existing_use: slip_model::ExistingUse,
    /// Where the walk wrote each declared dependent token it compared
    /// mapped (`spec/digest.md` §8.2, shard section 39, WP-294); empty
    /// without tokens or when nothing was respelled.
    pub token_homes: Vec<slip_model::TokenHomes>,
    /// When `<order>` is indeterminate with
    /// `ownership/skipped-group-in-tainted-file` (WP-180 fix round 1, W1) or
    /// `ownership/skipped-group-reads-owned-macro` (WP-180 fix round 2,
    /// WA1–WA3), the `(subject_path, line, column)` of the skipped group's
    /// opener; `None` otherwise.
    pub skipped_group_opener: Option<(Vec<u8>, u64, u64)>,
    /// Relaxed digest records of determinate units with at least one site
    /// in the groups this walk gives detail for (`spec/digest.md` §8;
    /// work package WP-187), sorted by `(class, key, digest)`. Empty when
    /// `Relax` is not given or no site fires.
    pub relaxed: Vec<RelaxedUnit>,
    /// What each failed substitution attempt unit's selection places
    /// prove (`attempts.rs`, WP-345), sorted by `(key, digest)`; part of
    /// no digest and of no shard. The comparison reads it only through
    /// step 2r's context (`spec/verify.md` §4 step 3).
    pub attempts: Vec<slip_model::relaxed::AttemptFeed>,
    /// The members of class instances whose key is their content, sorted
    /// (`contents.rs`, WP-908); part of no digest and of no shard.
    pub contents: Vec<slip_model::relaxed::MemberContent>,
    /// What each successful substitution keeps, sorted (`subst.rs`, WP-937); part
    /// of no digest and of no shard.
    pub kept_parts: Vec<slip_model::relaxed::KeptPart>,
    /// Named fail-closed causes for recording inputs absent from `Relax`
    /// (`spec/digest.md` §8; work package WP-187), sorted and deduplicated.
    /// Empty when `Relax` is not given or all recording inputs are present.
    pub relax_missing: Vec<RelaxMissing>,
    /// Used-namespace-rule scope computed by a post-image `Relax::production`
    /// walk to pass into the step-4 pre-image walk via [`Relax::for_pre`]
    /// (`spec/digest.md` §8.1; work package WP-189). `None` unless `Relax`
    /// ran in post-image production mode with `options.rule_use`.
    pub relax_scope: Option<RelaxScope>,
    /// Per-file owned lists under the empty rule table (`spec/model.md` §8.12,
    /// WP-172), sorted by `file`; empty when `Options::owned_lists` is false
    /// or `rules` is not empty.
    pub owned_lists: Vec<slip_model::owned_lists::OwnedList>,
    /// Owned namespace-parented non-namespace entities whose key could not be
    /// formed during `Options::owned_lists` collection (`map.owned.unkeyed`);
    /// 0 when `Options::owned_lists` is false or `rules` is not empty.
    pub owned_unkeyed: u64,
    /// Fail-closed causes recorded while forming `owned_lists` (post-`Output`
    /// ownership/inclusion taints, aborts, or unkeyed candidates; sorted and
    /// deduplicated). Non-empty (or `owned_unkeyed > 0`) means this observer's
    /// owned lists are incomplete and must not be trusted by enumeration.
    /// Empty when `Options::owned_lists` is false or `rules` is not empty.
    pub owned_causes: Vec<Cause>,
    /// The skipped-group causes of `<order>` the walk dropped because no
    /// rule matched a key of the translation unit (`spec/verify.md` §2.1
    /// rule (2), "The deferral and the run"; `spec/digest.md` §3.4; WP-180
    /// fix round 4, MF-D1), with their opener: never in the digests, so
    /// they stay the empty table's, and read by the run (`slip verify`'s
    /// report and every consumer of it), which is not verified while any
    /// observer carries one. `None` under the empty table, when no such
    /// cause was found, and when the causes were applied to `<order>`.
    pub ownership_pending: Option<OwnershipPending>,
    /// The same site evidence when the walk applied all pending causes
    /// to the order unit. Mutually exclusive with `ownership_pending`.
    /// Only the latter supplies the section 44 finding.
    pub applied_pending: Option<OwnershipPending>,
    /// Read-only skipped conditional groups whose condition (or an earlier
    /// branch) read a command-line `-D` definition or `-U` undefine, and
    /// which were not already refused by rule (2) (`spec/verify.md` §2.1
    /// limit (iii); WP-180 limit (iii) option (c)). Strictly ascending by
    /// `(file, line, column)`. Outside the digests (empty under the empty
    /// table); recorded as counter `verify.ownership.cmdline_skipped_groups`
    /// and per-site notes without refusing the run.
    pub cmdline_skipped_groups: Vec<CmdlineSkippedGroup>,
    /// The skipped `#include`s of read-only files, by the file each names
    /// (`spec/verify.md` §2.1 limit (iii); WP-242). Outside the digests;
    /// empty under the empty table and without
    /// [`ReadOnly::with_skipped_includes`].
    pub skipped_includes: slip_model::ownership::SkippedIncludes,
    /// Guard and once skips (`SkippedGuard`, `SkippedOnce`) of read-only
    /// files whose Kiln `Inclusion::provenance` has `CMDLINE` (a `-D`, `-U`
    /// or forced include decided the skip), other than the row rule (2)
    /// refused with (`spec/verify.md` §2.1 limit (iii); WP-247 fix round
    /// 1). Counted, not refused: another build's flags may enter the file.
    /// 0 under the empty table; recorded as counter
    /// `verify.ownership.cmdline_once_guard_skips`.
    pub cmdline_once_guard_skips: u64,
}

/// What the verified-by-outcome tier (`spec/verify.md` §4 step 5,
/// WP-342) reads of one indeterminate key ([`Output::outcome_keys`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeKey {
    pub key: Digest,
    /// For a declared function indeterminate only on its deferred
    /// defaults, the parameter positions with no expression and a pending bit.
    pub pending_defaults: Vec<u16>,
    /// The key kind of every unit of the key, determinate or not,
    /// ascending, each once: more than one only for a collision.
    pub kinds: Vec<slip_model::keys::KeyKind>,
    /// For matched pending defaults, `default_argument`.
    /// For a key with a substitution unit (key kind 34), Kiln's key kind
    /// of its first (`partial_match`, `satisfaction`, `default_arg`,
    /// `alias`, `deduction`, `nttp_type`), or `sentinel`; else, for a key
    /// with an operand unit of an entity (key kind 35, WP-350), `operands`;
    /// empty otherwise, `<order>`'s operand unit included (it has no
    /// entity, so the tier never admits it, `spec/verify.md` §4 step 5 R2).
    pub subst_kind: &'static str,
    /// For matched pending defaults, the function.
    /// For a key with a substitution unit, the template substituted into,
    /// as a person would write it (a sentinel's cause and subject); for
    /// an operand unit's key whose every cause is the discarded spec-row
    /// miss, the entity whose operands it holds. Empty otherwise, including
    /// inherited pending defaults, where the tier takes the parent's name.
    pub template: String,
    /// For each substitution unit of the key that has a Kiln key, that key's
    /// own account ([`slip_kiln`]'s `SubstKey::unaccounted`), ascending: how
    /// many choices it did not record, `None` without an account. It is in no
    /// digest, which says only that there are some (WP-794).
    pub choices: Vec<Option<u16>>,
}

/// One read-only skipped conditional group hidden by a command-line `-D` or
/// `-U` ([`Output::cmdline_skipped_groups`], `spec/verify.md` §2.1 limit (iii)).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CmdlineSkippedGroup {
    /// Subject path of the skipped directive's opener (empty if unknown).
    pub file: Vec<u8>,
    /// 1-based line of the opener; 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of the opener; 0 iff `line` is 0.
    pub column: u64,
    /// Number of occurrences at this site in this translation unit (>= 1).
    pub count: u64,
    /// Distinct command-line macro names read, strictly ascending.
    pub macros: Vec<String>,
}

/// Skipped groups found by a walk under `spec/digest.md` §3.4.
/// See [`Output::ownership_pending`] and [`Output::applied_pending`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnershipPending {
    /// The causes, in the order the walk found them, without
    /// duplicates: `ownership/skipped-group-in-tainted-file`,
    /// `ownership/skipped-group-reads-owned-macro`,
    /// `ownership/skipped-include-of-owned-file` (WP-242).
    pub causes: Vec<Cause>,
    /// The `(subject_path, line, column)` of the first skipped group's
    /// opener; `None` when the record gave it no line.
    pub opener: Option<(Vec<u8>, u64, u64)>,
    /// Each pending opener, with the causes and macro definitions at that site.
    pub groups: Vec<PendingGroup>,
}

/// One skipped conditional or inclusion that contributed a pending cause.
/// Repeated instances at the same place contribute their union of evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingGroup {
    /// Subject path, line, column and file byte offset of the directive's
    /// `#`, or no place when Kiln gave no physical source location.
    pub opener: Option<(Vec<u8>, u64, u64, u64)>,
    /// Exclusive byte end of the directive in the opener's file.
    pub directive_end: Option<u64>,
    /// Distinct causes for this opener alone.
    pub causes: Vec<Cause>,
    /// Subject path and half-open byte range of each owned macro definition
    /// read directly or through a derived definition, in source order.
    pub definitions: Vec<(Vec<u8>, u64, u64)>,
    /// A file-backed owned definition could not be placed in a subject file.
    pub unknown_definition: bool,
    /// The skipped `#include` at this opener that names an owned
    /// file (WP-242); `None` for a conditional or an entered inclusion.
    pub include: Option<slip_model::ownership::SkippedInclude>,
}

impl Output {
    /// Whether `owned_lists` collection failed closed (any unkeyed owned
    /// candidate/opening or any ownership/inclusion/abort cause).
    pub fn owned_lists_incomplete(&self) -> bool {
        self.owned_unkeyed > 0 || !self.owned_causes.is_empty()
    }
}

/// The names digest of one key (`Output::name_strings`), with what a note
/// about it shows (`spec/verify.md` §6, §7.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamesUnit {
    pub key: Digest,
    /// The digest of the bytes of the name-derived strings its units hold
    /// symbolically, in the order the walk writes them, each after what
    /// its symbolic form holds (digest §9).
    pub names: Digest,
    /// The file of the key's first unit that has one (its group's file).
    pub file: Vec<u8>,
    /// That unit's name, as `Output::names` gives it.
    pub name: String,
}

/// Why a unit is indeterminate (`spec/digest.md` §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Cause {
    /// An invalid declaration, an error-recovery node, an error type.
    Error,
    /// A row decided `unsupported`: `<short name>/<row>`.
    Unsupported(&'static str),
    /// A set bit or a value no row accounts for (digest-kinds §2.1).
    Unaccounted(&'static str),
    /// digest §3.4.
    Collision,
    /// A local type no unit's walk declares (digest §4.3).
    UndeclaredLocal,
    /// An entity at namespace scope whose declarations take different
    /// visibilities from their namespace openings: which one a use's
    /// symbol takes depends on where the use is (digest §10, WP-113).
    VisibilityByUse,
    /// An area of the walk that is not written yet. Removed from this
    /// enumeration, with `Area`, when the last area lands.
    Pending(Area),
}

impl Cause {
    /// The last word of the counter `digest.indeterminate.<cause>`.
    pub fn name(&self) -> &'static str {
        match self {
            Cause::Error => "error",
            Cause::Unsupported(_) => "unsupported",
            Cause::Unaccounted(_) => "unaccounted",
            Cause::Collision => "collision",
            Cause::UndeclaredLocal => "undeclared_local",
            Cause::VisibilityByUse => "visibility_by_use",
            Cause::Pending(_) => "pending",
        }
    }
}

impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cause::Unsupported(what) | Cause::Unaccounted(what) => {
                write!(f, "{} {what}", self.name())
            }
            Cause::Pending(area) => write!(f, "pending {}", area.name()),
            Cause::Error | Cause::Collision | Cause::UndeclaredLocal | Cause::VisibilityByUse => {
                f.write_str(self.name())
            }
        }
    }
}

/// An area of the walk that a later work package writes (WP-024's table
/// "Internal"). Removed when the last one lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Area {
    /// The payload records and cold maps of declarations (digest-kinds
    /// §5.4 to §5.8): `decl_func.rs`, `decl_class.rs`, `decl_scope.rs`.
    DeclData,
    /// Declarations walked in place (§2.4): `local.rs`.
    Local,
    /// Statements (§6): `stmt.rs`.
    Stmt,
    /// Expressions and canonical expression operands (§7, §4.4):
    /// `expr.rs`.
    Expr,
    /// Constant values and strings (§8, §10.3): `value.rs`.
    Value,
    /// Templates beyond what keys need (§9): `templ.rs`.
    Templ,
    /// Attributes and annotations (§10.1, §10.5): `attrs.rs`.
    Attrs,
    /// The other tables of `Ast` (§10): `other.rs`.
    Other,
    /// The order unit (digest §2.1).
    Order,
}

impl Area {
    /// Its name in counters and messages.
    pub fn name(self) -> &'static str {
        match self {
            Area::DeclData => "decl_data",
            Area::Local => "local",
            Area::Stmt => "stmt",
            Area::Expr => "expr",
            Area::Value => "value",
            Area::Templ => "templ",
            Area::Attrs => "attrs",
            Area::Other => "other",
            Area::Order => "order",
        }
    }
}

/// Digests one translation unit.
///
/// Never fails: what cannot be digested is an indeterminate unit.
pub fn digest(input: &Input<'_>, options: &Options<'_>) -> Output {
    walk::run(input, options)
}

/// [`digest`] together with exact per-subsystem walk work counters
/// (test and diagnostic use only, WP-235).
#[doc(hidden)]
pub use walk::DigestWork;

/// [`digest`] together with its exact [`DigestWork`] counters
/// (test and diagnostic use only, WP-235).
#[doc(hidden)]
pub fn digest_counted(input: &Input<'_>, options: &Options<'_>) -> (Output, DigestWork) {
    walk::run_kept(input, options, &[], |w, _, o| (o, w.digest_work.snapshot()))
}

/// [`digest`], counting rule use (when `options.rule_use`) with
/// `Declared.kept`: `kept` ascending, as `Declared::kept` gives it
/// (`spec/verify.md` §9.2, §9.5). An entity whose key is in `kept` counts
/// in `kept_via` of the rules that reached it, not in a namespace rule's
/// `direct`; `Output::kept` says, per key some entity has, how many
/// stayed, were reached by a rule, or are of an unfit kind. With `kept`
/// empty, [`digest`].
pub fn digest_kept(input: &Input<'_>, options: &Options<'_>, kept: &[Digest]) -> Output {
    walk::run_kept(input, options, kept, |_, _, o| o)
}

/// [`digest_kept`] with `Relax` enabled (`spec/digest.md` §8; work package
/// WP-187). Strict digests, keys, names digests, memos, counters (aside from
/// non-zero `digest.relax.*`) and causes are byte-identical to [`digest_kept`].
pub fn digest_relaxed(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Relax<'_>,
) -> Output {
    walk::run_relaxed(input, options, kept, Some(relax), None, |_, _, o| o)
}

/// The post-image walk of a verify job: [`digest_relaxed`] when `relax` is
/// given, else [`digest_kept`], with the unit's preprocessing record. Only
/// [`Output::imports`] reads the record: with it, Kiln says which names are
/// looked up in the class of a dependent object, so that their routes are no
/// evidence that an import is used (`spec/verify.md` §9.2). Without it no
/// unqualified qualifier or type name is such evidence.
pub fn digest_post(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<Relax<'_>>,
    pp: Option<&kiln::pp::PpRecord>,
) -> Output {
    walk::run_relaxed(input, options, kept, relax, pp, |_, _, o| o)
}
