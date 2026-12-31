//! `Walk`, the context of one walk, and `run`, which drives it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::RawId;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::source::SourceManager;
use slip_model::Digest;
use slip_model::hash::tagged_digest;
use slip_model::keys::{Key, RuleTable};
use slip_model::wire::Encoder;

use crate::keys::KeyRes;
use crate::stream::{Hashed, Stream};
use crate::types::TypeRef;
use crate::units::{UnitClass, Written};
use crate::{Cause, Input, NamesUnit, Options, Output};

/// How deep types, keys and declarations walked in place may nest before
/// the unit is indeterminate (`Cause::Unaccounted("walk/depth")`). The
/// closure `slip_kiln::snippet` runs, and the worker's walk, run outside
/// Kiln's stack guard: this bound is what keeps the walk's own stack
/// finite (WP-024 "what bounds the stack"). The stack 200 levels take is
/// measured with [`NODE_LIMIT`]'s (`lib.rs` "What bounds the stack").
pub(crate) const DEPTH_LIMIT: u32 = 200;

/// The cause of a walk deeper than [`DEPTH_LIMIT`] or [`NODE_LIMIT`].
pub(crate) const TOO_DEEP: Cause = Cause::Unaccounted("walk/depth");

/// How deep statements and expressions may nest through Rust recursion
/// before the unit is indeterminate ([`TOO_DEEP`]): each
/// [`Walk::enter_node`] is one level. The expression walk does not
/// recurse for the children of the kinds it writes itself (`expr.rs`
/// "The walk"), so an operator chain or a call chain of any length takes
/// one level; what recurses is a kind function that calls
/// `expr::child` itself, and the statements. The stack this needs is
/// [`STACK_SIZE`] (`lib.rs` "What bounds the stack").
pub(crate) const NODE_LIMIT: u32 = 10_000;

/// The stack `crate::digest` needs, in bytes (`lib.rs` "What bounds the
/// stack"): [`NODE_LIMIT`] levels of statement or expression recursion
/// and [`DEPTH_LIMIT`] levels of types, keys and declarations at the
/// frame sizes `expr::tests::frames_fit_the_stack` measures (about 5.6 MB
/// in the test profile), with a margin of more than four, which that test
/// checks.
pub const STACK_SIZE: usize = 64 << 20;

/// Fast hash map / set keyed by AST ids and integer words (`NodeHasher`,
/// WP-210): replaces `RandomState` `SipHash` on internal lookup-only memos.
pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<NodeHasher>>;
pub(crate) type FastSet<K> = HashSet<K, BuildHasherDefault<NodeHasher>>;

/// The state of the unit being written (`spec/digest.md` §4.3).
#[derive(Debug, Default)]
pub(crate) struct UnitState {
    /// Ordinals of the parameters, variables, bindings, labels and aliases met.
    pub locals: FastMap<DeclId, u64>,
    pub next_local: u64,
    /// Bumped whenever a stream writes a reference to a local entity of
    /// this unit: a type digest that did is memoised for this unit only
    /// (§4.2).
    pub local_uses: u64,
    /// Type digests that hold a reference to a local entity of this unit,
    /// paired with their intrinsic `DEPTH_LIMIT` height (WP-208).
    pub types: FastMap<u64, (TypeRef, u32)>,
    /// Depth-aborted type digests that referenced a local entity of this unit,
    /// keyed by `(raw, no_exc, entry_depth)` (WP-208 FR1).
    pub abort_types: FastMap<(u32, bool, u32), (TypeRef, crate::pure::Filter)>,
    /// The expression walk's state.
    pub expr: ExprState,
    /// The left-out facts of the unit's own spellings, in walk order
    /// (`own_spelling.rs`), and whether one of them makes the list due.
    pub facts: Vec<crate::own_spelling::Fact>,
    pub facts_due: bool,
    /// How many expressions the unit's reading of its spellings has met
    /// (`own_spelling::Fact::Round`).
    pub roots: u64,
    /// The unit is a resolved unit `definition` (`demand.rs`), whose
    /// stream reads every declaration of its entity, those an
    /// instantiation made out of line included (`Walk::redecls`).
    pub definition: bool,
    /// The functions with `constructor`, `destructor` or `used` whose
    /// definitions the stream wrote in place, in the full walk (rule 1 of
    /// the mark "emitted unreferenced", `emitted::in_place`, WP-155): the
    /// unit is marked when there is one.
    pub emits: Vec<DeclId>,
    /// The stream's holder and the local types it declared
    /// (`local::UnitLocals`).
    pub local: crate::local::UnitLocals,
    /// Whether this unit's stream entered a templated local context (a generic
    /// lambda body, `local::lambda_expr`), matching WP-041's stream predicate
    /// for the reach net (`reach.rs`, WP-122).
    pub has_templated_stream: bool,
    /// The unit's operand unit being collected (`operands.rs`, WP-156).
    pub operands: crate::operands::State,
    /// Per-unit relaxed splice recorder (`relax.rs`, WP-187); `None` unless
    /// `Walk::relax` is active and a unit's own stream is being written.
    pub relax: Option<crate::relax::UnitRelax>,
    /// S6 exclusion counters (`m4-trusted-base-gaps.md` §3.1, WP-189):
    /// non-zero inside a lambda's `requires`-clause.
    pub s6_lambda_requires: u32,
    /// Non-zero inside a generic lambda's body.
    pub s6_generic_lambda_body: u32,
    /// Non-zero inside an unevaluated operand (`sizeof`, `alignof`, `noexcept`,
    /// `typeid(expr)`, `requires`-expression, `decltype`, `typeof(expr)`).
    pub s6_unevaluated: u32,
    /// The dependent name nodes this unit's stream wrote respelled
    /// (`tokens.rs`), moved to the walk's record when the unit's stream is
    /// hashed ([`Walk::respell_unit`]).
    pub respelled: Vec<slip_kiln::kiln::ast::ExprId>,
    /// The declarations that only make names visible its own stream holds
    /// (`nominee.rs`).
    pub nominees: Vec<DeclId>,
}

/// The state of the expression walk in a unit (`expr.rs`): put aside with
/// the rest of [`UnitState`] for a key, a content digest or a unit
/// ([`Walk::take_unit`]), and alone for a type digest
/// ([`Walk::take_expr_state`]), whose bytes must not depend on the unit
/// that asks first.
#[derive(Debug, Default)]
pub(crate) struct ExprState {
    /// The number of each opaque value's source, in the order the walk
    /// numbers it (digest-kinds §7, "Opaque values"), and the next number.
    pub opaques: FastMap<slip_kiln::kiln::ast::ExprId, u64>,
    pub next_opaque: u64,
    /// How many instantiation-dependent expressions enclose the node the
    /// expression walk is writing, itself included
    /// (`expr_core::this`).
    pub dependent: u32,
    /// Where the walk records the `default_imm` values it meets, when a
    /// `default_immediates` unit asks (`demand::immediates`).
    pub imms: Option<Vec<slip_kiln::kiln::ast::ConstValueId>>,
    /// The numbering of the profile being walked (`expr_dep::profile_expr`,
    /// digest-kinds §4.4); `None` outside one.
    pub profile: Option<crate::expr_dep::Frame>,
    /// The nodes written first, with the state they were written in and
    /// their stream, and each one's count (`spec/digest.md` §4.3
    /// "Back-references", [`Walk::back_ref`]).
    pub nodes: NodeMemo,
}

/// A statement or expression node, as the memo of back-references knows
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeRef {
    Expr(slip_kiln::kiln::ast::ExprId),
    Stmt(slip_kiln::kiln::ast::StmtId),
}

/// The memo of back-references ([`Walk::back_ref`]): for each stream
/// that has written a node under this expression state, the nodes it
/// wrote first and their counts. The stream being written is kept apart
/// from the rest, so the common case (one stream at a time) is one map
/// lookup; a stream left for another (an element of a `*sorted` list
/// written alone, a reference's own stream) keeps its maps until it is
/// written again or the state is dropped.
#[derive(Clone, Debug, Default)]
pub(crate) struct NodeMemo {
    /// The identity of the stream `maps` belongs to; `None` before any.
    current: Option<u64>,
    maps: StateMaps,
    others: HashMap<u64, StateMaps, BuildHasherDefault<NodeHasher>>,
}

/// One stream's first writings: a map from a node's id to its count for
/// each state a row can read, indexed by `KEY_STMT | KEY_DEPENDENT |
/// KEY_IN_KEY`. Four bytes of key and four of count per node: the memo
/// is on the path of every node of every unit (WP-049 decision 7).
type StateMaps = [HashMap<u32, u32, BuildHasherDefault<NodeHasher>>; 8];

impl NodeMemo {
    pub(crate) fn is_empty(&self) -> bool {
        self.current.is_none() && self.others.is_empty()
    }

    fn clear_for_pool(&mut self) {
        let NodeMemo { current, maps, others } = self;
        *current = None;
        if others.capacity() > 16 {
            *others = HashMap::default();
        } else {
            others.clear();
        }
        for m in maps {
            if m.capacity() > 256 {
                *m = HashMap::default();
            } else {
                m.clear();
            }
        }
    }

    /// The maps of stream `id`, made the current ones.
    fn maps(&mut self, id: u64) -> &mut StateMaps {
        if self.current != Some(id) {
            let maps = self.others.remove(&id).unwrap_or_default();
            let left = std::mem::replace(&mut self.maps, maps);
            if let Some(c) = self.current
                && left.iter().any(|m| !m.is_empty())
            {
                self.others.insert(c, left);
            }
            self.current = Some(id);
        }
        &mut self.maps
    }
}

/// A multiplicative hasher for the memo's keys, which are words the walk
/// makes (not input an adversary picks: a node id and a counter).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NodeHasher(u64);

impl Hasher for NodeHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_u64(u64::from(v));
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl UnitState {
    /// Resets every field for reuse in [`Walk::unit_pool`] (WP-210), so a
    /// pooled state is a fresh [`UnitState::default`] but for capacity. The
    /// destructuring names every field: a field added to the struct fails
    /// to compile here until its reset is written (WP-210 fix round 2: main
    /// added `has_templated_stream` and the pool did not reset it).
    /// [`Walk::restore_unit`] checks the result against a fresh state in
    /// debug builds.
    fn clear_for_pool(&mut self) {
        let UnitState {
            locals,
            next_local,
            local_uses,
            types,
            abort_types,
            expr,
            facts,
            facts_due,
            roots,
            definition,
            emits,
            local,
            has_templated_stream,
            operands,
            relax,
            s6_lambda_requires,
            s6_generic_lambda_body,
            s6_unevaluated,
            respelled,
            nominees,
        } = self;
        respelled.clear();
        if locals.capacity() > 256 {
            *locals = FastMap::default();
        } else {
            locals.clear();
        }
        *next_local = 0;
        *local_uses = 0;
        if types.capacity() > 256 {
            *types = FastMap::default();
        } else {
            types.clear();
        }
        if abort_types.capacity() > 256 {
            *abort_types = FastMap::default();
        } else {
            abort_types.clear();
        }
        let ExprState { opaques, next_opaque, dependent, imms, profile, nodes } = expr;
        if opaques.capacity() > 64 {
            *opaques = FastMap::default();
        } else {
            opaques.clear();
        }
        *next_opaque = 0;
        *dependent = 0;
        *imms = None;
        *profile = None;
        nodes.clear_for_pool();
        if facts.capacity() > 64 {
            *facts = Vec::new();
        } else {
            facts.clear();
        }
        *facts_due = false;
        *roots = 0;
        *definition = false;
        if emits.capacity() > 64 {
            *emits = Vec::new();
        } else {
            emits.clear();
        }
        local.clear_for_pool();
        *has_templated_stream = false;
        operands.clear_for_pool();
        nominees.clear();
        *relax = None;
        // WP-189's G-pat state (S6 exclusions).
        *s6_lambda_requires = 0;
        *s6_generic_lambda_body = 0;
        *s6_unevaluated = 0;
    }
}

/// Bitmask flags on [`Walk::expr_flags`] (1 byte per `ExprId`, WP-210):
/// lets the expression walk and operand scanner skip empty `ColdMap`
/// lookups in O(1).
pub(crate) const EXPR_COLD: u8 = 1;
pub(crate) const EXPR_TEMPL: u8 = 2;
pub(crate) const EXPR_OP_SIDE: u8 = 4;

/// Bitmask flags on [`Walk::decl_flags`] (1 byte per `DeclId`, WP-210):
/// lets `decl_scope::cold` and `templ::decl_maps` skip empty `ColdMap`
/// lookups in O(1).
pub(crate) const DECL_TEMPL_MAPS: u8 = 1;
pub(crate) const DECL_COLD: u8 = 2;

/// The bits of a memo's state index (`Walk::back_ref`).
const KEY_STMT: usize = 1;
const KEY_DEPENDENT: usize = 2;
const KEY_IN_KEY: usize = 4;

impl ExprState {
    /// Nothing numbered and nothing around: the state a type digest
    /// starts from.
    pub(crate) fn is_fresh(&self) -> bool {
        self.opaques.is_empty()
            && self.next_opaque == 0
            && self.dependent == 0
            && self.profile.is_none()
            && self.nodes.is_empty()
    }
}

/// Debug builds: the state of the fast-path checks (WP-210 fix round 2).
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DebugChecks {
    /// Set while `operands::check_clean_hit` scans a type afresh, so
    /// `op_clean_types` is neither read nor filled (SF-B).
    pub cache_off: bool,
    /// Set once `<order>`'s operand unit is finished and the ledger, the
    /// clean-type cache and the presence masks are released (`run_decided`
    /// without `keep_ledger`): nothing may build them again (SF-E).
    pub released: bool,
}

/// The context of one walk: the memo, the key table, the worklist and the
/// unit being written.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent states of the walk, each saved alone"
)]
pub(crate) struct Walk<'a> {
    pub ast: &'a Ast,
    pub sm: &'a SourceManager,
    pub subject_path: &'a dyn Fn(slip_kiln::kiln::source::FileId) -> Vec<u8>,
    /// Inclusion rows of the translation unit (`spec/verify.md` §2.1, WP-180).
    pub inclusions: Option<&'a slip_kiln::inclusions::Inclusions>,
    pub rules: &'a RuleTable,
    /// Which files are read-only, read under a non-empty table only
    /// (`owned.rs`, WP-110).
    pub read_only: crate::ReadOnly<'a>,
    /// Program-wide entities and whole namespaces already in the target
    /// namespace (`spec/verify.md` §2.1, WP-144).
    pub existing: &'a [Digest],
    /// Local entities already in the target namespace (`spec/verify.md`
    /// §2.1, WP-144).
    pub existing_local: &'a [slip_model::declared::ExistingLocal],
    /// Pre-existing owned namespace openings (`spec/verify.md` §2.1, WP-223):
    /// presence-only (`stays`/`holds[0]`, never `listed`).
    pub existing_openings: &'a [slip_model::declared::ExistingOpening],
    /// Ownership of entities and namespace views (`owned.rs`).
    pub owned_state: crate::owned::OwnedState,
    /// State for `existing` / `existing_local` (`owned.rs`, WP-144).
    pub existing_state: crate::owned::ExistingState,
    /// Nesting depth of probe writing (WP-144 amendment 2): above 0,
    /// namespaces are written by their dependency-view key without R1, R2,
    /// or `ns_table`, using the separate probe memos.
    pub probe: u32,
    /// Memoised computations open (`pure::Walk::pure_start`).
    pub(crate) pure_open: u32,
    /// Separate memos swapped into `Walk` while `probe > 0`.
    pub probe_memos: ProbeMemos,
    /// References to namespaces under rules (`ns_refs.rs`, WP-141).
    pub ns_refs: crate::ns_refs::NsRefState,
    /// Type digests by the raw canonical `QualType`, paired with intrinsic
    /// `DEPTH_LIMIT` height (WP-208).
    pub type_memo: FastMap<u32, (TypeRef, u32)>,
    /// Digests of function types written without their exception
    /// specification (`DeclNode` `ty-type`), by raw canonical `QualType`,
    /// paired with intrinsic `DEPTH_LIMIT` height (WP-208).
    pub type_memo_no_exc: FastMap<u32, (TypeRef, u32)>,
    /// The typedefs carrying an alignment that layout reads through a
    /// sugared type (digest-kinds §4.2 rule 9), by raw `QualType`;
    /// `None` past the bound of the walk.
    pub aligned_sugar: FastMap<u32, Option<Box<[DeclId]>>>,
    /// Keys by entity (its first declaration), paired with intrinsic
    /// `DEPTH_LIMIT` height (WP-208).
    pub keys: FastMap<DeclId, (KeyRes, u32)>,
    /// Per-walk depth-aborted keys and namespace views, keyed by
    /// `(entity, view, entry_depth)` (WP-208 FR1). Filled only on pure
    /// `DEPTH_LIMIT` aborts (`cycle_aborts`, `node_aborts`, and `self_rooted`
    /// unchanged); swapped with [`ProbeMemos`] in probe mode.
    pub key_abort_memo: FastMap<(DeclId, Option<bool>, u32), (KeyRes, crate::pure::Filter)>,
    /// Namespaces whose key computation in `view` already hit `TOO_DEEP` from
    /// `self.depth == 0` (intrinsic parent-chain height > `DEPTH_LIMIT`):
    /// every subsequent lookup at any depth returns `KeyRes::None(Some(TOO_DEEP))`
    /// in O(1) time and O(1) stack without altering `Walk::keys` (WP-208).
    /// Keyed by `(entity, view)` and swapped with [`ProbeMemos`] (WP-208 FR1).
    pub depth_aborted_ns: FastMap<(DeclId, Option<bool>), crate::pure::Filter>,
    /// Entities whose key is being computed: a cycle is `Unaccounted`.
    pub keys_in_progress: crate::pure::InProgress,
    /// The unit digests of content-keyed entities, needed by their keys,
    /// paired with intrinsic `DEPTH_LIMIT` height (WP-208).
    pub content: FastMap<DeclId, (crate::decl::Content, u32)>,
    /// Per-walk depth-aborted content digests, keyed by `(entity, entry_depth)`
    /// (WP-208 FR1). Swapped with [`ProbeMemos`].
    pub content_abort_memo: FastMap<(DeclId, u32), (crate::decl::Content, crate::pure::Filter)>,
    pub content_in_progress: crate::pure::InProgress,
    /// Content digests of the constants a pointer names (`PtrBase::Const`),
    /// by `ConstValueId` index (`value::const_digest`), paired with intrinsic
    /// `DEPTH_LIMIT` height (WP-208).
    pub const_memo: FastMap<u32, (Hashed, u32)>,
    /// Per-walk depth-aborted constant digests (`by_value == 0`), keyed by
    /// `(const_id, entry_depth)` and paired with their names digest (WP-208 FR1).
    pub const_abort_memo: FastMap<(u32, u32), (Hashed, Option<Digest>, crate::pure::Filter)>,
    /// Per-walk depth-aborted constant digests (`by_value > 0`), keyed by
    /// `(const_id, entry_depth)` (WP-208 FR1).
    pub const_abort_memo_by_value: FastMap<(u32, u32), (Hashed, crate::pure::Filter)>,
    /// The scopes whose unnamed types and fields have been numbered
    /// (`spec/digest.md` §3.3), and each one's ordinal.
    pub ordinal_scopes: FastSet<DeclId>,
    pub ordinal_of: FastMap<DeclId, u64>,
    /// Declarations of a kind with no key kind, with the entity around
    /// them (`None`: the top level) and their cause (`units::apply_taints`).
    pub taints: Vec<(Option<DeclId>, Cause)>,
    /// Some rule matched a key of this translation unit (`spec/digest.md`
    /// §3.4): set by [`Walk::map_rule`], [`Walk::map_rule_traced`] and
    /// [`Walk::note_key`], the only routes by which the walk asks the
    /// table. The pending ownership taints (`OwnedState::pending`) apply
    /// only when it is set.
    pub rule_matched: std::cell::Cell<bool>,
    /// Set once the walk has decided the pending taints (`run_decided`):
    /// a first match after it would be a cause decided before every match
    /// was known, and stops the walk in every build (`walk/late-first-match`,
    /// [`Walk::note_match`]; WP-180 fix round 4, SF-D2).
    pub rule_decided: std::cell::Cell<bool>,
    /// The test-only state of `late_tests`, per walk (WP-180 fix round 4,
    /// N-D4: a thread-local leaked into nested walks).
    #[cfg(test)]
    pub(crate) late_test: late_tests::State,
    /// Entities queued as units.
    pub queued: FastSet<DeclId>,
    /// The worklist, in the order units are written.
    pub queue: Vec<(DeclId, UnitClass)>,
    pub unit: UnitState,
    /// How many key computations are under way: a key is computed with
    /// the unit's state put aside, and nothing in it may take a local
    /// ordinal (`write_ref`).
    pub in_key: u32,
    /// Above 0, nested template-template-parameter heads are written in key
    /// form (`templ::template_head`, omitting defaults) even at unit level
    /// (`own_spelling::write_friend_heads_key`, WP-126 FR2).
    pub head_key_mode: u32,
    /// When `Some(base)`, template parameter depths in `templ::head`,
    /// `templ::template_parm_info`, canonical template-parameter types, and
    /// profile/ref references are written relative to `base` (WP-126 FR2).
    pub head_depth_base: Option<u32>,
    /// While a friend class template's own head is written in key form in
    /// a stream that keeps its names (`own_spelling::write_friend_heads_key`,
    /// WP-126 fix round 3): the names its profiles write meet the friend's
    /// rows of the ledger (`operands::mark_node`), as the unit form's
    /// expression walk does (`operands::mark`).
    pub head_claims: bool,
    pub depth: u32,
    /// Deepest `depth` reached (including through warm memo hits) since the
    /// enclosing memoised computation called [`Walk::start_height`] (WP-208).
    pub max_depth: u32,
    /// The levels of statement and expression recursion entered
    /// ([`Walk::enter_node`]).
    pub node_depth: u32,
    /// How many times the depth limit was hit or a cycle was met (a key or
    /// a content digest that needs itself): a memo entry is not kept for a
    /// result computed below such a hit (its cause depends on the path
    /// that reached it).
    pub aborts: u64,
    /// Subset of [`Walk::aborts`] caused by cycles (`KEY_CYCLE`,
    /// `CONTENT_CYCLE`, or `listed`/`existing` in-progress cycles): used so
    /// per-walk depth abort memos only cache pure `DEPTH_LIMIT` aborts
    /// (WP-208 FR1).
    pub cycle_aborts: u64,
    /// Subset of [`Walk::aborts`] caused by [`NODE_LIMIT`] in
    /// [`Walk::enter_node`]: excluded from depth-only abort memos (WP-208 FR1).
    pub node_aborts: u64,
    /// How many facts a profile walk left out that its spelling holds
    /// (`expr_profile.rs`): a type digest whose stream raised it is
    /// marked (`TypeRef::spelling`).
    pub left_out: u64,
    /// How many `type_digest` calls are under way.
    pub type_nesting: u32,
    /// Per-walk depth-aborted non-local type digests, keyed by `(raw, no_exc,
    /// entry_depth)` (WP-036 F4; per-walk and swapped with [`ProbeMemos`] in
    /// WP-208 FR1). Not discarded at key boundaries or when `type_nesting == 0`,
    /// preventing exponential re-walks on shared DAGs past `DEPTH_LIMIT`.
    pub abort_memo: FastMap<(u32, bool, u32), (TypeRef, crate::pure::Filter)>,
    /// `digest.bytes` (`spec/digest.md` §12).
    pub bytes: u64,
    /// Whether the own spelling of a typedef-name holds a left-out fact
    /// (`own_spelling.rs`), by its first declaration.
    pub alias_due: FastMap<DeclId, bool>,
    /// How many profiles the unit writes straight into its stream are
    /// being walked (`expr_dep::profile_expr`): their facts are read by
    /// that site, not by `absorb_type` for the types inside them.
    pub spelling_off: u32,
    /// The argument list a unit writes straight into its stream is being
    /// written (`Walk::write_args`), which raised `spelling_off` to 1: an
    /// expression in it is walked in full, and is the unit's own.
    pub own_args: bool,
    /// Numberings of owners and the numbering mode (`local.rs`).
    pub local: crate::local::LocalState,
    /// The temporaries each variable extends, by its first declaration,
    /// built when a `value` unit first needs it (`demand.rs`).
    pub lets: Option<HashMap<DeclId, Vec<(u32, DeclId)>>>,
    /// The declarations around a local function with the attribute
    /// `constructor`, `destructor` or `used`, built when the mark first
    /// needs it (`emitted::hosts`, WP-155).
    pub emitted_hosts: Option<HashSet<DeclId>>,
    /// What [`UnitState::emits`] held for each content-keyed entity's
    /// stream (`Walk::content_hash`, memoised), read when its unit is
    /// written.
    pub content_emits: FastMap<DeclId, Vec<DeclId>>,
    /// Every cause of each content-keyed entity's stream with more than
    /// one, with the digest they go with (`Walk::content_hash`, memoised;
    /// its `Hashed` keeps the first only), read when its unit is written
    /// (WP-341).
    pub content_causes: FastMap<DeclId, (Digest, crate::stream::Causes)>,
    /// Content-keyed entities whose stream entered a templated local context
    /// (`UnitState::has_templated_stream`, memoised for `units::write`).
    pub content_templated: HashSet<DeclId>,
    /// The local functions with `constructor`, `destructor` or `used` the
    /// mark placed: met by rule 1 in a unit's own stream, or reached by
    /// [`crate::emitted`]'s second way (`emitted::unplaced`).
    pub emits_placed: HashSet<DeclId>,
    /// The declarations the second way marked an entity for, as `hosts`
    /// holds them.
    pub hosts_hit: HashSet<DeclId>,
    /// The function bodies a unit's stream wrote, and the default
    /// arguments and default member initialisers (`Walk::hold_body`,
    /// `Walk::hold_expr`): what `demand::unheld` checks Kiln's
    /// instantiations against (WP-158).
    pub held_bodies: FastSet<slip_kiln::kiln::ast::StmtId>,
    pub held_exprs: FastSet<slip_kiln::kiln::ast::ExprId>,
    /// How often each of them was written after the first time
    /// (`bodies::count`).
    pub held_again: FastMap<Hold, u32>,
    /// The local types a unit's stream met and could not number, so wrote
    /// as indeterminate without their members (`local::local_type`): what
    /// they enclose is in that unit, which is unequal to everything
    /// (`Walk::hold_type`, `demand::unheld`).
    pub held_types: FastSet<DeclId>,
    /// What the unit being written would hold (`Walk::hold_begin`): put
    /// into the held sets only if the unit is kept (`Walk::hold_end`), so
    /// a stream written and dropped (a second walk, a mark, a trace)
    /// holds nothing.
    pub(crate) hold_pending: Option<Vec<Hold>>,
    /// Streams being written that are dropped, nested (`demand::immediates`'
    /// second walk, `units::canonical_decl`'s candidate streams): what they
    /// meet is no kept unit's ([`Walk::in_own_stream`]).
    pub(crate) dropped: u32,
    /// The objects of the store that hold values of digest §9 (the
    /// source-location strings and objects), built when a constant first
    /// needs it (`value.rs`, WP-104).
    pub name_values: Option<crate::value::NameValues>,
    /// Above 0, a name-derived value is written by value, not
    /// symbolically (digest §9: where what is written is read as a
    /// constant whose result the walk does not see): in a key, in a type
    /// digest, in a block-scope variable's evaluated value and in a
    /// `static_assert` condition (`value.rs` "Values that come from
    /// names").
    pub by_value: u32,
    /// The `ConstantExpr`s the walk is inside (digest §9 "Defaults at a
    /// use"): a use of a default under one is an operand of an immediate
    /// invocation evaluated where it is written, whose value is written
    /// as every constant is, and contributes nothing more. Set to 0 around
    /// a local or closure type's stream (`local::local_type`): its
    /// members' bodies are evaluation contexts of their own.
    pub in_constant: u32,
    /// What each default expression reaches (digest §9 "Defaults at a
    /// use"), by the default's `ExprId`: it does not depend on the use,
    /// so each default is walked once (`expr_misc::reach_default`).
    pub default_reach: FastMap<slip_kiln::kiln::ast::ExprId, crate::expr_misc::Reached>,
    /// [`Walk::const_memo`] for the content digests computed with
    /// [`Walk::by_value`] above 0, paired with intrinsic `DEPTH_LIMIT` height.
    pub const_memo_by_value: FastMap<u32, (Hashed, u32)>,
    /// How each rule was used (`rule_use.rs`): `None` unless asked for
    /// under a table that is not empty.
    pub rule_use: Option<crate::rule_use::Counting>,
    /// The names digest being fed (digest §9 "The names digest", WP-112):
    /// the entries of the unit (or constant) being written, `None` where
    /// nothing is collected ([`Walk::feed`]).
    pub names: Option<Encoder>,
    /// The names digests of the constants a pointer names, by
    /// `ConstValueId` index, for the content digests of
    /// [`Walk::const_memo`] (computed with [`Walk::by_value`] at 0); a
    /// constant with no entry has none (`value::const_names`).
    pub const_names: FastMap<u32, Digest>,
    /// The reach record (`reach.rs`, WP-122): one bit per `Ast::exprs` node
    /// written or read by the walk. `None` unless asked for, so the ordinary
    /// walk allocates nothing and does not touch it.
    pub reach: Option<crate::reach::ReachBits>,
    /// The dependent name nodes written with their old spelling under
    /// `Options::tokens` (`tokens.rs`, `spec/digest.md` §8.2); empty
    /// without tokens.
    pub(crate) respell: crate::tokens::Respell,
    /// How many references to an entity the walk has written
    /// (`Walk::write_ref`, and a type digest that holds one,
    /// `TypeRef::refs`): an operand is written only if its walk moved it
    /// (`operands.rs`, S5).
    pub op_refs: u64,
    /// The counters of operand units (`operands::counters`).
    pub op_counts: crate::operands::Counts,
    /// The counters of substitution units (`subst::counters`).
    pub subst_counts: crate::subst::Counts,
    /// The operand scan is walking a substitution root (§2.5).
    pub in_root: bool,
    /// The operand unit of the entity's unit `units::write` wrote last,
    /// taken by `run_kept`.
    pub pending_operands: Option<(Hashed, crate::stream::Causes)>,
    /// The declarations whose nominee units (`nominee.rs`) belong beside
    /// that unit, taken by `run_kept`.
    pub pending_nominees: Vec<DeclId>,
    /// `nominee::Named`, made on first need.
    pub block_names: Option<Arc<crate::nominee::Named>>,
    /// The operand units of the parts written since they were last taken
    /// (`demand::write_part`), taken by the arms' callers.
    pub part_operands: Vec<Written>,
    /// The operand unit of each content-keyed entity's stream
    /// (`Walk::content_hash`), read when its unit is written.
    pub content_operands: FastMap<DeclId, Option<(Hashed, crate::stream::Causes)>>,
    /// `UnitState::nominees` of those that have any, kept with them.
    pub content_nominees: FastMap<DeclId, Vec<DeclId>>,
    /// The ledger of written names (`operands::ledger`, WP-156 fix round
    /// 3), built once.
    pub ledger: Option<crate::operands::ledger::Ledger>,
    /// `<order>`'s site-9 entries (`operands::order_names`): their count
    /// and stream, written by `operands::order`.
    pub order_names: Option<crate::operands::Names>,
    /// Per-`TypeId` scan cache for `operands::scan` and `operands::function_type`
    /// (WP-210): bit flags `SCAN_CLEAN | SCAN_DIRTY | FN_CLEAN | FN_DIRTY`.
    pub op_clean_types: Vec<u8>,
    /// Set by `operands::scan` / `args` / `scan_nns` when `MAX_DEPTH` is hit
    /// so a truncated scan is never cached as clean.
    pub op_scan_limited: bool,
    /// Debug builds: the state of the fast-path checks (WP-210 fix
    /// round 2).
    #[cfg(debug_assertions)]
    pub checks: DebugChecks,
    /// Interned subject paths per `FileId` (`Walk::cached_file_path`;
    /// WP-210): avoids calling `subject_path` and cloning `Vec<u8>` on
    /// every written unit.
    file_cache: RefCell<FastMap<slip_kiln::kiln::source::FileId, Arc<[u8]>>>,
    /// Scratch encoder reused across [`Walk::key_id`] calls (WP-210).
    key_enc: Encoder,
    /// Per-`ExprId` presence flags for `ColdExprData` and `TemplateTables`
    /// expression maps (`EXPR_COLD | EXPR_TEMPL | EXPR_OP_SIDE`; WP-210).
    pub expr_flags: Vec<u8>,
    /// Per-`DeclId` presence flags for `TemplateTables` and `ColdDeclData`
    /// maps (`DECL_TEMPL_MAPS | DECL_COLD`; WP-210).
    pub decl_flags: Vec<u8>,
    /// Per-`DeclId` memoised [`crate::units::unit_class`] (`0 = unknown`,
    /// `1 = None`, `2 = Declared`, `3 = Derived`, `4 = OnDemand`; WP-210).
    pub unit_class_cache: Vec<u8>,
    /// Small pool of cleared [`UnitState`]s reused across units to avoid
    /// allocating/freeing `NodeMemo` + `locals` + `marks` per unit (WP-210).
    unit_pool: Vec<UnitState>,
    /// Relaxed-pair configuration and walk counters (`relax.rs`, WP-187).
    pub relax: Option<crate::relax::RelaxState<'a>>,
    /// Memoised relaxed drafts of content-keyed entities (`Walk::content_hash`).
    pub content_relaxed: FastMap<DeclId, crate::relax::UnitRelaxOut>,
    /// Deterministic work-step counter (key queries and redeclaration-chain
    /// steps, WP-229): load-independent scaling metric for callers of [`Keys`].
    pub work_steps: std::cell::Cell<u64>,
    /// Per-subsystem deterministic work counters for `digest_counted` (WP-235).
    /// Each field is its own `Cell<u64>` so bumps mutate one counter in place
    /// without copying the whole struct (WP-235 N-7).
    pub(crate) digest_work: DigestWorkCells,
}

/// Per-field `Cell<u64>` storage backing [`Walk::digest_work`] (WP-235 N-7).
#[derive(Default)]
pub(crate) struct DigestWorkCells {
    expr: std::cell::Cell<u64>,
    stmt: std::cell::Cell<u64>,
    local: std::cell::Cell<u64>,
    type_: std::cell::Cell<u64>,
    value: std::cell::Cell<u64>,
    chain: std::cell::Cell<u64>,
    order: std::cell::Cell<u64>,
    unit: std::cell::Cell<u64>,
    macro_: std::cell::Cell<u64>,
}

impl DigestWorkCells {
    #[inline]
    pub(crate) fn snapshot(&self) -> DigestWork {
        DigestWork {
            expr_steps: self.expr.get(),
            stmt_steps: self.stmt.get(),
            local_steps: self.local.get(),
            type_steps: self.type_.get(),
            value_steps: self.value.get(),
            chain_steps: self.chain.get(),
            order_steps: self.order.get(),
            unit_steps: self.unit.get(),
            macro_steps: self.macro_.get(),
        }
    }

    #[cfg(test)]
    pub(crate) fn reset(&self) {
        self.expr.set(0);
        self.stmt.set(0);
        self.local.set(0);
        self.type_.set(0);
        self.value.set(0);
        self.chain.set(0);
        self.order.set(0);
        self.unit.set(0);
        self.macro_.set(0);
    }
}

/// The metered views of the walk (WP-235 MF-1, FR2 FU-3): a private module, so
/// their fields are out of reach of the rest of the crate, which can only read
/// through the metered methods.
mod metered {
    /// Metered work stack / vector (WP-235 MF-1): counts every `pop` and every
    /// element visited by `.iter()` (including `.iter().any(...)`, `.find(...)`,
    /// `for x in &stack`) so any per-item rescan over the stack is observed by
    /// the walk's deterministic work counters.
    ///
    /// **Never give it `as_slice`, `Deref`, `Index`, `AsRef` or `Borrow`**, nor any
    /// other way to borrow the elements but [`WorkStack::iter`] (WP-235 FR2
    /// FU-3): each one is a loop the counters cannot see, so a quadratic rescan
    /// through it passes every cost guard. Its fields are private to this
    /// module, and `cargo xtask lint` (`metered`) refuses such an impl or method.
    /// [`WorkStack::into_vec`] ends the metering: it is for a list whose walk is
    /// over (the numbering's final tables).
    #[derive(Debug)]
    pub(crate) struct WorkStack<T> {
        buf: Vec<T>,
        visits: std::cell::Cell<u64>,
    }

    impl<T> Default for WorkStack<T> {
        fn default() -> Self {
            Self::empty()
        }
    }

    impl<T> WorkStack<T> {
        #[inline]
        pub(crate) fn empty() -> Self {
            Self { buf: Vec::new(), visits: std::cell::Cell::new(0) }
        }

        #[inline]
        pub(crate) fn with_capacity(cap: usize) -> Self {
            Self { buf: Vec::with_capacity(cap), visits: std::cell::Cell::new(0) }
        }

        #[inline]
        pub(crate) fn new(first: T) -> Self {
            Self { buf: vec![first], visits: std::cell::Cell::new(0) }
        }

        #[inline]
        pub(crate) fn push(&mut self, item: T) {
            self.buf.push(item);
        }

        #[inline]
        pub(crate) fn pop(&mut self) -> Option<T> {
            let item = self.buf.pop()?;
            self.visits.set(self.visits.get().saturating_add(1));
            Some(item)
        }

        #[inline]
        pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
            self.buf.extend(iter);
        }

        #[inline]
        pub(crate) fn clear(&mut self) {
            self.buf.clear();
            self.visits.set(0);
        }

        #[inline]
        pub(crate) fn len(&self) -> usize {
            self.buf.len()
        }

        #[cfg(test)]
        #[inline]
        pub(crate) fn is_empty(&self) -> bool {
            self.buf.is_empty()
        }

        #[inline]
        pub(crate) fn capacity(&self) -> usize {
            self.buf.capacity()
        }

        #[inline]
        pub(crate) fn iter(&self) -> WorkIter<'_, T> {
            WorkIter { inner: self.buf.iter(), visits: &self.visits }
        }

        #[inline]
        pub(crate) fn take_visits(&self) -> u64 {
            self.visits.replace(0)
        }

        #[inline]
        pub(crate) fn into_vec(self) -> Vec<T> {
            self.buf
        }
    }

    /// Metered iterator returned by [`WorkStack::iter`]: implements only `next` so
    /// every iterator combinator (`.any`, `.find`, `.count`, `for` loops) counts
    /// every visited element.
    pub(crate) struct WorkIter<'a, T> {
        inner: std::slice::Iter<'a, T>,
        visits: &'a std::cell::Cell<u64>,
    }

    impl<'a, T> Iterator for WorkIter<'a, T> {
        type Item = &'a T;

        #[inline]
        fn next(&mut self) -> Option<Self::Item> {
            let item = self.inner.next()?;
            self.visits.set(self.visits.get().saturating_add(1));
            Some(item)
        }
    }

    impl<'a, T> IntoIterator for &'a WorkStack<T> {
        type Item = &'a T;
        type IntoIter = WorkIter<'a, T>;

        #[inline]
        fn into_iter(self) -> Self::IntoIter {
            self.iter()
        }
    }

    /// A metered iterator over `slice` that adds each element it visits to
    /// `visits`, for a metered list kept elsewhere (`units.rs`'s chain list).
    #[inline]
    pub(crate) fn metered_iter<'a, T>(
        slice: &'a [T],
        visits: &'a std::cell::Cell<u64>,
    ) -> WorkIter<'a, T> {
        WorkIter { inner: slice.iter(), visits }
    }
}

pub(crate) use metered::{WorkIter, WorkStack, metered_iter};

/// Exact per-subsystem work counters recorded during a digest walk
/// (test and diagnostic use only, WP-235).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DigestWork {
    /// Expression item pops and stack visits (`expr.rs::walk_items`).
    pub expr_steps: u64,
    /// Statement node and child-list visits (`stmt.rs`).
    pub stmt_steps: u64,
    /// Local-entity numbering and scope/type visits (`local.rs`).
    pub local_steps: u64,
    /// Type digest calls (`types.rs::type_digest`).
    pub type_steps: u64,
    /// Constant value visits (`value.rs::write_value` / `const_digest`).
    pub value_steps: u64,
    /// Redeclaration-chain visits (`units.rs::chain`).
    pub chain_steps: u64,
    /// Order-unit member visits (`order.rs::members`).
    pub order_steps: u64,
    /// Unit / canonical-candidate visits (`units.rs`).
    pub unit_steps: u64,
    /// Preprocessor macro-walk visits (`macro_walk.rs`).
    pub macro_steps: u64,
}

impl DigestWork {
    /// Total work steps across all subsystems.
    pub fn total(self) -> u64 {
        self.expr_steps
            .saturating_add(self.stmt_steps)
            .saturating_add(self.local_steps)
            .saturating_add(self.type_steps)
            .saturating_add(self.value_steps)
            .saturating_add(self.chain_steps)
            .saturating_add(self.order_steps)
            .saturating_add(self.unit_steps)
            .saturating_add(self.macro_steps)
    }
}

/// `H("slip.names.v1", entries)`: the names digest of a unit or a constant
/// (digest §9 "The names digest").
pub(crate) const NAMES_TAG: &str = "slip.names.v1";

/// `H("slip.names.key.v1", count, digests)`: the names digest of a key
/// with several units that have one (`spec/model.md` §8.7).
pub(crate) const NAMES_KEY_TAG: &str = "slip.names.key.v1";

/// What [`Walk::take_types`] puts aside.
#[derive(Clone, Copy)]
pub(crate) struct TypeState {
    left_out: u64,
    type_nesting: u32,
    spelling_off: u32,
    own_args: bool,
    head_key_mode: u32,
    head_depth_base: Option<u32>,
    head_claims: bool,
}

/// Separate memos swapped into [`Walk`] during probe writing (WP-144
/// amendment 2), so probe keys never pollute normal memos or read
/// `ns_table`-dependent entries from them.
#[derive(Default)]
pub(crate) struct ProbeMemos {
    type_memo: FastMap<u32, (TypeRef, u32)>,
    type_memo_no_exc: FastMap<u32, (TypeRef, u32)>,
    abort_memo: FastMap<(u32, bool, u32), (TypeRef, crate::pure::Filter)>,
    keys: FastMap<DeclId, (KeyRes, u32)>,
    key_abort_memo: FastMap<(DeclId, Option<bool>, u32), (KeyRes, crate::pure::Filter)>,
    depth_aborted_ns: FastMap<(DeclId, Option<bool>), crate::pure::Filter>,
    keys_in_progress: crate::pure::InProgress,
    views: HashMap<(DeclId, bool), (KeyRes, u32)>,
    content: FastMap<DeclId, (crate::decl::Content, u32)>,
    content_abort_memo: FastMap<(DeclId, u32), (crate::decl::Content, crate::pure::Filter)>,
    content_in_progress: crate::pure::InProgress,
    content_emits: FastMap<DeclId, Vec<DeclId>>,
    content_causes: FastMap<DeclId, (Digest, crate::stream::Causes)>,
    content_relaxed: FastMap<DeclId, crate::relax::UnitRelaxOut>,
    /// `Walk::content_nominees`, with `content`.
    content_nominees: FastMap<DeclId, Vec<DeclId>>,
    /// `Walk::content_operands`, with `content` (WP-156 fix round 7).
    content_operands: FastMap<DeclId, Option<(Hashed, crate::stream::Causes)>>,
    const_memo: FastMap<u32, (Hashed, u32)>,
    const_memo_by_value: FastMap<u32, (Hashed, u32)>,
    const_abort_memo: FastMap<(u32, u32), (Hashed, Option<Digest>, crate::pure::Filter)>,
    const_abort_memo_by_value: FastMap<(u32, u32), (Hashed, crate::pure::Filter)>,
}

/// Saved walk state while an outermost probe call is active.
pub(crate) struct ProbeSaved {
    rule_use: Option<crate::rule_use::Counting>,
    bytes: u64,
    record_parents: bool,
    pending: Option<Vec<DeclId>>,
}

impl std::fmt::Debug for Walk<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Walk").field("queue", &self.queue.len()).finish_non_exhaustive()
    }
}

impl<'a> Walk<'a> {
    #[allow(clippy::too_many_lines, reason = "one initialiser for each field of the walk")]
    pub(crate) fn new(input: &Input<'a>, rules: &'a RuleTable) -> Walk<'a> {
        Walk {
            ast: input.ast,
            sm: input.sm,
            subject_path: input.subject_path,
            inclusions: input.inclusions,
            rules,
            read_only: crate::ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            owned_state: crate::owned::OwnedState::default(),
            existing_state: crate::owned::ExistingState::default(),
            probe: 0,
            pure_open: 0,
            probe_memos: ProbeMemos::default(),
            ns_refs: crate::ns_refs::NsRefState::default(),
            type_memo: FastMap::default(),
            type_memo_no_exc: FastMap::default(),
            aligned_sugar: FastMap::default(),
            keys: FastMap::default(),
            key_abort_memo: FastMap::default(),
            depth_aborted_ns: FastMap::default(),
            keys_in_progress: crate::pure::InProgress::default(),
            content: FastMap::default(),
            content_abort_memo: FastMap::default(),
            content_in_progress: crate::pure::InProgress::default(),
            const_memo: FastMap::default(),
            const_abort_memo: FastMap::default(),
            const_abort_memo_by_value: FastMap::default(),
            ordinal_scopes: FastSet::default(),
            ordinal_of: FastMap::default(),
            taints: Vec::new(),
            rule_matched: std::cell::Cell::new(false),
            rule_decided: std::cell::Cell::new(false),
            #[cfg(test)]
            late_test: late_tests::State::default(),
            queued: FastSet::default(),
            queue: Vec::new(),
            unit: UnitState::default(),
            in_key: 0,
            head_key_mode: 0,
            head_depth_base: None,
            head_claims: false,
            depth: 0,
            max_depth: 0,
            node_depth: 0,
            aborts: 0,
            cycle_aborts: 0,
            node_aborts: 0,
            left_out: 0,
            type_nesting: 0,
            abort_memo: FastMap::default(),
            bytes: 0,
            alias_due: FastMap::default(),
            spelling_off: 0,
            own_args: false,
            local: crate::local::LocalState::default(),
            lets: None,
            emitted_hosts: None,
            content_emits: FastMap::default(),
            content_causes: FastMap::default(),
            content_templated: HashSet::new(),
            emits_placed: HashSet::new(),
            hosts_hit: HashSet::new(),
            held_bodies: FastSet::default(),
            held_exprs: FastSet::default(),
            held_again: FastMap::default(),
            held_types: FastSet::default(),
            hold_pending: None,
            dropped: 0,
            name_values: None,
            by_value: 0,
            in_constant: 0,
            default_reach: FastMap::default(),
            const_memo_by_value: FastMap::default(),
            rule_use: None,
            names: None,
            const_names: FastMap::default(),
            reach: None,
            respell: crate::tokens::Respell::default(),
            op_refs: 0,
            op_counts: crate::operands::Counts::default(),
            subst_counts: crate::subst::Counts::default(),
            in_root: false,
            pending_operands: None,
            pending_nominees: Vec::new(),
            block_names: None,
            part_operands: Vec::new(),
            content_operands: FastMap::default(),
            content_nominees: FastMap::default(),
            ledger: None,
            order_names: None,
            op_clean_types: Vec::new(),
            op_scan_limited: false,
            #[cfg(debug_assertions)]
            checks: DebugChecks::default(),
            file_cache: RefCell::new(FastMap::default()),
            key_enc: Encoder::with_capacity(256),
            expr_flags: Vec::new(),
            decl_flags: Vec::new(),
            unit_class_cache: Vec::new(),
            unit_pool: Vec::new(),
            relax: None,
            content_relaxed: FastMap::default(),
            work_steps: std::cell::Cell::new(0),
            digest_work: DigestWorkCells::default(),
        }
    }

    /// Adds `n` to the deterministic work-step counter.
    #[inline]
    pub(crate) fn count_work(&self, n: u64) {
        self.work_steps.set(self.work_steps.get().saturating_add(n));
    }

    #[inline]
    fn bump_cell(c: &std::cell::Cell<u64>, n: u64) {
        c.set(c.get().saturating_add(n));
    }

    #[inline]
    pub(crate) fn bump_expr_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.expr, n);
    }

    #[inline]
    pub(crate) fn bump_stmt_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.stmt, n);
    }

    #[inline]
    pub(crate) fn bump_local_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.local, n);
    }

    #[inline]
    pub(crate) fn bump_type_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.type_, n);
    }

    #[inline]
    pub(crate) fn bump_value_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.value, n);
    }

    #[inline]
    pub(crate) fn bump_chain_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.chain, n);
    }

    #[inline]
    pub(crate) fn bump_order_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.order, n);
    }

    #[inline]
    pub(crate) fn bump_unit_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.unit, n);
    }

    #[inline]
    pub(crate) fn bump_macro_steps(&self, n: u64) {
        Self::bump_cell(&self.digest_work.macro_, n);
    }

    /// Encodes `key` once into a reused scratch buffer, adds its byte length
    /// to `self.bytes`, and returns its `KeyId` (`tagged_digest(KEY_TAG, &bytes)`).
    /// Avoids encoding and allocating a `Vec<u8>` twice per unit (WP-210).
    pub(crate) fn key_id(&mut self, key: &Key) -> Digest {
        self.key_enc.clear();
        key.encode(&mut self.key_enc);
        let bytes = self.key_enc.as_bytes();
        self.bytes += bytes.len() as u64;
        tagged_digest(slip_model::keys::KEY_TAG, bytes)
    }

    /// Interned subject path for `file` (`Walk::file_cache`; WP-210).
    pub(crate) fn cached_file_path(&self, file: slip_kiln::kiln::source::FileId) -> Arc<[u8]> {
        let mut cache = self.file_cache.borrow_mut();
        if let Some(p) = cache.get(&file) {
            return Arc::clone(p);
        }
        let p: Arc<[u8]> = Arc::from((self.subject_path)(file));
        cache.insert(file, Arc::clone(&p));
        p
    }

    /// Records expression `e` in the reach bitset when recording is on and
    /// the walk is not in numbering mode or a dropped scratch stream (WP-122).
    #[inline]
    pub(crate) fn record_reach(&mut self, e: slip_kiln::kiln::ast::ExprId) {
        if self.reach.is_some()
            && !crate::local::numbering_mode(self)
            && self.dropped == 0
            && let Some(r) = self.reach.as_mut()
        {
            r.mark(e);
        }
    }

    /// Records a site-9 entry written into the operands of `unit`'s unit
    /// ([`crate::reach::ReachBits`], WP-122 FR3 MF2), under the same guards
    /// as [`Walk::record_reach`].
    pub(crate) fn record_site9(&mut self, lo: slip_kiln::kiln::source::Loc, unit: Option<DeclId>) {
        if self.reach.is_some()
            && !crate::local::numbering_mode(self)
            && self.dropped == 0
            && let Some(r) = self.reach.as_mut()
        {
            r.mark_site9(lo, unit);
        }
    }

    /// Where an entry of the names digest is written (digest §9 "The names
    /// digest"): the encoder of the unit or constant being written, when
    /// one is collecting, name-derived values are written symbolically
    /// ([`Walk::by_value`] at 0) and no owner is being numbered; else
    /// `None`, and nothing is fed. A key and a type digest raise
    /// `by_value`, so nothing they write is fed: they are memoised
    /// across units.
    pub(crate) fn feed(&mut self) -> Option<&mut Encoder> {
        if self.by_value > 0 || crate::local::numbering_mode(self) {
            return None;
        }
        self.names.as_mut()
    }

    /// Enters probe writing (WP-144 amendment 2). On the outermost entry
    /// (`probe == 0`), swaps the normal memos with [`Walk::probe_memos`]
    /// and puts aside `rule_use`, `bytes`, `record_parents`, and `pending`.
    pub(crate) fn enter_probe(&mut self) -> Option<ProbeSaved> {
        let saved = if self.probe == 0 {
            self.swap_probe_memos();
            // Probe keys and contents are in progress only inside probe
            // writing: the sets start empty, so what a probe checks in them
            // does not depend on the context (`pure.rs`).
            debug_assert!(self.keys_in_progress.is_empty() && self.content_in_progress.is_empty());
            self.dropped += 1;
            let rule_use = self.rule_use.take();
            let bytes = self.bytes;
            let record_parents = std::mem::replace(&mut self.owned_state.record_parents, false);
            let pending = self.ns_refs.pending.take();
            Some(ProbeSaved { rule_use, bytes, record_parents, pending })
        } else {
            None
        };
        self.probe += 1;
        saved
    }

    /// Leaves probe writing, restoring the normal memos and state when the
    /// outermost probe finishes.
    pub(crate) fn leave_probe(&mut self, saved: Option<ProbeSaved>) {
        self.probe -= 1;
        if let Some(s) = saved {
            debug_assert_eq!(self.probe, 0);
            self.ns_refs.pending = s.pending;
            self.owned_state.record_parents = s.record_parents;
            self.bytes = s.bytes;
            self.rule_use = s.rule_use;
            self.dropped -= 1;
            self.keys_in_progress.clear_log();
            self.content_in_progress.clear_log();
            self.swap_probe_memos();
        }
    }

    fn swap_probe_memos(&mut self) {
        std::mem::swap(&mut self.type_memo, &mut self.probe_memos.type_memo);
        std::mem::swap(&mut self.type_memo_no_exc, &mut self.probe_memos.type_memo_no_exc);
        std::mem::swap(&mut self.abort_memo, &mut self.probe_memos.abort_memo);
        std::mem::swap(&mut self.keys, &mut self.probe_memos.keys);
        std::mem::swap(&mut self.key_abort_memo, &mut self.probe_memos.key_abort_memo);
        std::mem::swap(&mut self.depth_aborted_ns, &mut self.probe_memos.depth_aborted_ns);
        std::mem::swap(&mut self.keys_in_progress, &mut self.probe_memos.keys_in_progress);
        std::mem::swap(&mut self.owned_state.views, &mut self.probe_memos.views);
        std::mem::swap(&mut self.content, &mut self.probe_memos.content);
        std::mem::swap(&mut self.content_abort_memo, &mut self.probe_memos.content_abort_memo);
        std::mem::swap(&mut self.content_in_progress, &mut self.probe_memos.content_in_progress);
        std::mem::swap(&mut self.content_emits, &mut self.probe_memos.content_emits);
        std::mem::swap(&mut self.content_causes, &mut self.probe_memos.content_causes);
        std::mem::swap(&mut self.content_relaxed, &mut self.probe_memos.content_relaxed);
        std::mem::swap(&mut self.content_operands, &mut self.probe_memos.content_operands);
        std::mem::swap(&mut self.content_nominees, &mut self.probe_memos.content_nominees);
        std::mem::swap(&mut self.const_memo, &mut self.probe_memos.const_memo);
        std::mem::swap(&mut self.const_memo_by_value, &mut self.probe_memos.const_memo_by_value);
        std::mem::swap(&mut self.const_abort_memo, &mut self.probe_memos.const_abort_memo);
        std::mem::swap(
            &mut self.const_abort_memo_by_value,
            &mut self.probe_memos.const_abort_memo_by_value,
        );
    }

    /// Starts collecting a names digest, and returns what was being
    /// collected, which [`Walk::names_end`] puts back.
    pub(crate) fn names_start(&mut self) -> Option<Encoder> {
        self.names.replace(Encoder::default())
    }

    /// Stops collecting (for a stream whose strings are not the unit's:
    /// a candidate stream); [`Walk::names_end`] puts back what was being
    /// collected.
    pub(crate) fn names_off(&mut self) -> Option<Encoder> {
        self.names.take()
    }

    /// Ends what [`Walk::names_start`] or [`Walk::names_off`] began,
    /// putting `saved` back: the names digest collected meanwhile, `None`
    /// when nothing was fed.
    pub(crate) fn names_end(&mut self, saved: Option<Encoder>) -> Option<Digest> {
        let mine = std::mem::replace(&mut self.names, saved)?;
        (!mine.as_bytes().is_empty()).then(|| tagged_digest(NAMES_TAG, mine.as_bytes()))
    }

    /// Enters one level of nesting; `false` (and the level is not
    /// entered) past [`DEPTH_LIMIT`].
    pub(crate) fn enter(&mut self) -> bool {
        stack_probe();
        debug_assert!(
            self.max_depth >= self.depth,
            "max_depth {} < depth {} on enter",
            self.max_depth,
            self.depth
        );
        if self.depth >= DEPTH_LIMIT {
            self.aborts += 1;
            return false;
        }
        self.depth += 1;
        if self.depth > self.max_depth {
            self.max_depth = self.depth;
        }
        true
    }

    pub(crate) fn leave(&mut self) {
        debug_assert!(self.depth > 0, "leave without enter");
        self.depth -= 1;
    }

    /// Checks whether a memoised entry of intrinsic `DEPTH_LIMIT` height
    /// `height` fits under [`DEPTH_LIMIT`] from the current `self.depth`
    /// (WP-208). When it fits, records the virtual peak `self.depth + height`
    /// in `self.max_depth` and returns `true`; otherwise returns `false` so
    /// the caller falls through to a cold walk that reproduces the exact
    /// `walk/depth` outcome regardless of memo warmth.
    #[inline]
    pub(crate) fn fits_depth(&mut self, height: u32) -> bool {
        if self.depth.saturating_add(height) <= DEPTH_LIMIT {
            let peak = self.depth + height;
            if peak > self.max_depth {
                self.max_depth = peak;
            }
            true
        } else {
            false
        }
    }

    /// Begins tracking the intrinsic `DEPTH_LIMIT` height of a memoised
    /// computation starting at `self.depth`. Pair with [`Walk::finish_height`].
    #[inline]
    pub(crate) fn start_height(&mut self) -> (u32, u32) {
        let saved = self.max_depth;
        let start = self.depth;
        self.max_depth = start;
        (saved, start)
    }

    /// Finishes tracking the intrinsic height started by
    /// [`Walk::start_height`], propagating the inner peak into the enclosing
    /// `self.max_depth` and returning `peak - start`.
    #[inline]
    pub(crate) fn finish_height(&mut self, (saved_max, start): (u32, u32)) -> u32 {
        debug_assert!(
            self.max_depth >= self.depth,
            "max_depth {} < depth {} on finish_height",
            self.max_depth,
            self.depth
        );
        let peak = self.max_depth;
        self.max_depth = saved_max.max(peak);
        peak.saturating_sub(start)
    }

    /// Enters one level of statement or expression recursion; `false`
    /// (and the level is not entered) past [`NODE_LIMIT`]. The caller then
    /// writes a placeholder and makes the stream indeterminate with
    /// [`TOO_DEEP`].
    pub(crate) fn enter_node(&mut self) -> bool {
        stack_probe();
        if self.node_depth >= NODE_LIMIT {
            self.aborts += 1;
            self.node_aborts += 1;
            return false;
        }
        self.node_depth += 1;
        true
    }

    pub(crate) fn leave_node(&mut self) {
        debug_assert!(self.node_depth > 0, "leave_node without enter_node");
        self.node_depth -= 1;
    }

    /// Builds the per-`ExprId` and per-`DeclId` sparse-map presence masks
    /// once per TU (WP-210), so hot expression and declaration walks skip
    /// empty `ColdMap` hash lookups in O(1).
    pub(crate) fn init_presence(&mut self) {
        #[cfg(debug_assertions)]
        assert!(!self.checks.released, "walk/released: presence masks built after <order>");
        self.expr_flags = build_expr_presence(self.ast);
        self.decl_flags = build_decl_presence(self.ast);
    }

    #[inline]
    pub(crate) fn expr_flags_of(&self, e: slip_kiln::kiln::ast::ExprId) -> u8 {
        if self.expr_flags.is_empty() {
            return EXPR_COLD | EXPR_TEMPL | EXPR_OP_SIDE;
        }
        self.expr_flags.get((e.raw() as usize).saturating_sub(1)).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn decl_flags_of(&self, d: DeclId) -> u8 {
        if self.decl_flags.is_empty() {
            return DECL_TEMPL_MAPS | DECL_COLD;
        }
        self.decl_flags.get((d.raw() as usize).saturating_sub(1)).copied().unwrap_or(0)
    }

    /// The unit's state, put aside for a computation that must not depend
    /// on the unit that asks for it (a key, a content digest, a unit),
    /// leaving a fresh one (reused from [`Walk::unit_pool`] when available);
    /// the caller puts it back with [`Walk::restore_unit`].
    pub(crate) fn take_unit(&mut self) -> UnitState {
        let fresh = self.unit_pool.pop().unwrap_or_default();
        std::mem::replace(&mut self.unit, fresh)
    }

    /// Restores `saved` as `self.unit` and recycles the finished `UnitState`
    /// into [`Walk::unit_pool`] (bounded to 4 states, WP-210).
    pub(crate) fn restore_unit(&mut self, saved: UnitState) {
        let mut finished = std::mem::replace(&mut self.unit, saved);
        if self.unit_pool.len() < 4 {
            finished.clear_for_pool();
            // The pool's fast path against its slow one (WP-210 fix round
            // 2): a cleared state is a fresh one, field for field.
            #[cfg(debug_assertions)]
            debug_assert_eq!(
                format!("{finished:?}"),
                format!("{:?}", UnitState::default()),
                "walk/pool: a pooled UnitState is not a fresh one"
            );
            self.unit_pool.push(finished);
        }
    }

    /// The type digests' state, put aside for a key or a content digest
    /// (memoised): what they compute neither depends on the enclosing
    /// type digest nor raises its `left_out`, so whether a unit is
    /// marked does not depend on which was computed
    /// first (WP-036, F-G). The caller puts it back with
    /// [`Walk::restore_types`].
    pub(crate) fn take_types(&mut self) -> TypeState {
        TypeState {
            left_out: self.left_out,
            type_nesting: std::mem::take(&mut self.type_nesting),
            spelling_off: std::mem::take(&mut self.spelling_off),
            own_args: std::mem::take(&mut self.own_args),
            head_key_mode: std::mem::take(&mut self.head_key_mode),
            head_depth_base: self.head_depth_base.take(),
            head_claims: std::mem::take(&mut self.head_claims),
        }
    }

    /// Puts back what [`Walk::take_types`] put aside.
    pub(crate) fn restore_types(&mut self, t: TypeState) {
        self.left_out = t.left_out;
        self.type_nesting = t.type_nesting;
        self.spelling_off = t.spelling_off;
        self.own_args = t.own_args;
        self.head_key_mode = t.head_key_mode;
        self.head_depth_base = t.head_depth_base;
        self.head_claims = t.head_claims;
    }

    /// The expression walk's state alone, put aside for a type digest
    /// (memoised across units); the unit's locals stay, since a type may
    /// name one (§4.2). The caller puts it back.
    pub(crate) fn take_expr_state(&mut self) -> ExprState {
        std::mem::take(&mut self.unit.expr)
    }

    /// Starts recording what the units written next hold
    /// ([`Walk::hold_body`]).
    pub(crate) fn hold_begin(&mut self) {
        self.hold_pending = Some(Vec::new());
    }

    /// Stops recording; what was recorded is held if `kept` (the units
    /// written are in the output), else dropped.
    pub(crate) fn hold_end(&mut self, kept: bool) {
        let Some(p) = self.hold_pending.take() else { return };
        if !kept {
            return;
        }
        for h in p {
            self.hold(h);
        }
    }

    /// Records that a kept stream wrote `h`.
    pub(crate) fn hold(&mut self, h: Hold) {
        let new = match h {
            Hold::Body(b) => self.held_bodies.insert(b),
            Hold::Expr(x) => self.held_exprs.insert(x),
            Hold::Type(t) => {
                // Not a body: any number of units may meet the type.
                self.held_types.insert(t);
                true
            }
        };
        if !new {
            *self.held_again.entry(h).or_insert(0) += 1;
        }
    }

    /// Whether a kept unit's stream wrote `h`.
    pub(crate) fn holds(&self, h: Hold) -> bool {
        match h {
            Hold::Body(b) => self.held_bodies.contains(&b),
            Hold::Expr(x) => self.held_exprs.contains(&x),
            Hold::Type(t) => self.held_types.contains(&t),
        }
    }

    /// Records that a unit's stream holds function body `b`
    /// (`demand::unheld`, WP-158): only between [`Walk::hold_begin`] and
    /// [`Walk::hold_end`] (the run's loop, around a unit that is kept and
    /// its resolved units), and only in its own stream
    /// ([`Walk::in_own_stream`]).
    pub(crate) fn hold_body(&mut self, b: slip_kiln::kiln::ast::StmtId) {
        if self.in_held_stream()
            && let Some(p) = self.hold_pending.as_mut()
        {
            p.push(Hold::Body(b));
        }
    }

    /// Records that a unit's stream holds default argument or default
    /// member initialiser `x` ([`Walk::hold_body`]'s conditions).
    pub(crate) fn hold_expr(&mut self, x: slip_kiln::kiln::ast::ExprId) {
        if self.in_held_stream()
            && let Some(p) = self.hold_pending.as_mut()
        {
            p.push(Hold::Expr(x));
        }
    }

    /// Records that a unit's stream met local type `t` and wrote it as
    /// indeterminate, its members unwritten ([`Walk::hold_body`]'s
    /// conditions).
    pub(crate) fn hold_type(&mut self, t: DeclId) {
        if self.in_own_stream()
            && let Some(p) = self.hold_pending.as_mut()
        {
            p.push(Hold::Type(t));
        }
    }

    /// Whether the current position is excluded from G-pat set sites by S6
    /// (`m4-trusted-base-gaps.md` §3.1; WP-189): inside a lambda's
    /// `requires`-clause, or inside an unevaluated operand in a generic
    /// lambda's body.
    pub(crate) const fn is_s6_excluded(&self) -> bool {
        self.unit.s6_lambda_requires > 0
            || (self.unit.s6_generic_lambda_body > 0 && self.unit.s6_unevaluated > 0)
    }

    /// Whether what is written now goes into the own stream of the unit
    /// being written, the stream that is kept: at unit level
    /// ([`Walk::unit_level`]), not while an owner is numbered, not in a
    /// profile walk, not in a stream whose local state is put aside
    /// (`local::detached`), not in a stream that is dropped
    /// ([`Walk::dropped`]). Read by `emitted::in_place` (rule 1 of the
    /// mark) and by [`Walk::hold_body`] and its siblings (WP-158).
    pub(crate) fn in_own_stream(&self) -> bool {
        self.unit_level() && self.unit.expr.profile.is_none() && self.in_kept_stream()
    }

    /// [`Walk::in_own_stream`] without the unit level and the profile.
    fn in_kept_stream(&self) -> bool {
        !crate::local::numbering_mode(self) && !self.unit.local.detached && self.dropped == 0
    }

    /// [`Walk::in_own_stream`], and not an entry of the unit's operand
    /// unit: that unit is what a lookup found, evidence for a report and
    /// not a comparison of a body (digest §2.2 "Every body is in one
    /// unit"). An expression in an argument list of the stream is walked
    /// in full too, also a dependent one, which is a profile there
    /// ([`Walk::own_args`]); one in a type of the list is in no kept stream
    /// (`local::detached`), and a key puts the list aside.
    fn in_held_stream(&self) -> bool {
        let own = self.unit_level() && self.unit.expr.profile.is_none();
        (own || self.own_args) && self.in_kept_stream() && self.unit.operands.writing == 0
    }

    /// Whether what is written now goes straight into a unit stream: not
    /// inside a key, a type digest or a profile written into the unit
    /// (the places a unit reads its own spellings, `own_spelling.rs`).
    pub(crate) fn unit_level(&self) -> bool {
        self.in_key == 0 && self.type_nesting == 0 && self.spelling_off == 0
    }

    /// `spec/digest.md` §4.3 "Back-references": the count of `node` when
    /// stream `s` has written it already in the state the walk is in now,
    /// which the caller then writes as `tag BACKREF`, `uv` the count, in
    /// place of the node. Otherwise `None`, and `node` is counted as a
    /// first writing of `s` in this state, unless a profile is being
    /// walked (outside the memo: neither counted nor referred to).
    ///
    /// The state is what any row reads of the walk besides the node
    /// (`spec/landed/digest-kinds/WP-049.md` "The state"): whether an
    /// instantiation-dependent expression encloses the node and whether a
    /// key is being computed. The memo lives in [`ExprState`], so it is
    /// put aside and fresh with it for a type digest, a profile, a key, a
    /// content digest and a unit; the stream's identity keeps a
    /// back-reference inside the stream that wrote the node, so a stream
    /// written alone (an element of a `*sorted` list, a discriminator)
    /// neither names nor is named by another.
    pub(crate) fn back_ref(&mut self, s: &mut Stream, node: NodeRef) -> Option<u64> {
        #[cfg(test)]
        if NO_BACKREFS.with(std::cell::Cell::get) {
            return None;
        }
        let expr = &mut self.unit.expr;
        if expr.profile.is_some() {
            return None;
        }
        let (id, mut state) = match node {
            NodeRef::Expr(e) => (e.raw(), 0),
            NodeRef::Stmt(st) => (st.raw(), KEY_STMT),
        };
        if expr.dependent > 0 {
            state |= KEY_DEPENDENT;
        }
        if self.in_key > 0 {
            state |= KEY_IN_KEY;
        }
        match expr.nodes.maps(s.id())[state].entry(id) {
            std::collections::hash_map::Entry::Occupied(n) => {
                #[cfg(test)]
                BACKREFS.with(|c| c.set(c.get() + 1));
                Some(u64::from(*n.get()))
            }
            std::collections::hash_map::Entry::Vacant(v) => {
                // A count past `u32` (never met: a stream would hold four
                // billion nodes) is counted and not remembered: the node
                // is written in full if reached again, which is the same
                // for every writing of the stream.
                if let Ok(n) = u32::try_from(s.count_node()) {
                    v.insert(n);
                }
                None
            }
        }
    }

    /// Counts the bytes of a hashed stream.
    pub(crate) fn hashed(&mut self, h: Hashed) -> Hashed {
        self.bytes += h.bytes;
        h
    }

    /// Queues `e` as a unit of class `class` unless it is queued already.
    pub(crate) fn enqueue(&mut self, e: DeclId, class: UnitClass) {
        if self.queued.insert(e) {
            self.queue.push((e, class));
        }
    }
}

#[cfg(test)]
#[path = "late_tests.rs"]
mod late_tests;

#[cfg(test)]
#[path = "backref_tests.rs"]
mod backref_tests;

#[cfg(test)]
#[path = "outcome_keys_tests.rs"]
mod outcome_keys_tests;

#[cfg(test)]
thread_local! {
    /// How many back-references [`Walk::back_ref`] gave on this thread
    /// (`backref_tests`).
    pub(crate) static BACKREFS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Set: [`Walk::back_ref`] gives none and counts nothing, for a test
    /// that measures an encoding as it would be without back-references.
    static NO_BACKREFS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with back-references off on this thread (`NO_BACKREFS`).
#[cfg(test)]
pub(crate) fn without_back_refs<T>(f: impl FnOnce() -> T) -> T {
    NO_BACKREFS.with(|c| c.set(true));
    let t = f();
    NO_BACKREFS.with(|c| c.set(false));
    t
}

#[cfg(test)]
thread_local! {
    /// The lowest stack address [`stack_probe`] saw on this thread, and
    /// the address of each depth of [`Walk::enter`] first seen: what the
    /// frame-size test reads (`expr::tests`).
    pub(crate) static STACK_LOW: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// Debug builds: what a fast path wrote (`quick`) is what its slow path
/// writes (`slow`), bytes and cause (WP-210 fix round 2, SF-D: a fast path
/// is right only when it is pinned against its slow path). Each fast path
/// of the walk that writes calls it, so every fixture runs under it.
#[cfg(debug_assertions)]
pub(crate) fn same_as_slow(what: &str, quick: &Stream, slow: &Stream) {
    assert!(
        quick.as_bytes() == slow.as_bytes() && quick.cause() == slow.cause(),
        "walk/fast-path: {what}: the fast path writes {:?} ({:?}), the slow path {:?} ({:?})",
        quick.as_bytes(),
        quick.cause(),
        slow.as_bytes(),
        slow.cause()
    );
}

/// Records how deep the stack is here (tests only; nothing otherwise).
#[inline]
pub(crate) fn stack_probe() {
    #[cfg(test)]
    {
        let here = 0u8;
        let at = std::ptr::addr_of!(here) as usize;
        STACK_LOW.with(|low| {
            if at < low.get() {
                low.set(at);
            }
        });
    }
}

/// The walk: units, then collisions, groups, counters, causes and names.
pub(crate) fn run(input: &Input<'_>, options: &Options<'_>) -> Output {
    run_decided(input, options, &[], None, None, false, false, false, |_, _, o| o)
}

/// The walk, with its context and its written units still at hand.
pub(crate) fn run_with<R>(
    input: &Input<'_>,
    options: &Options<'_>,
    f: impl FnOnce(&mut Walk<'_>, &[Written], Output) -> R,
) -> R {
    run_decided(input, options, &[], None, None, false, false, true, f)
}

/// The walk with the reach record enabled (`reach.rs`, WP-122), its
/// context kept at hand as [`run_with`]'s.
pub(crate) fn run_with_reach<R>(
    input: &Input<'_>,
    options: &Options<'_>,
    f: impl FnOnce(&mut Walk<'_>, &[Written], Output) -> R,
) -> R {
    run_decided(input, options, &[], None, None, true, false, true, f)
}

/// The cause of `<order>` when Kiln instantiated something no unit holds
/// (`demand::unheld`; `spec/digest.md` §2.2).
pub(crate) const UNHELD: Cause = Cause::Unaccounted("digest/instantiation-unheld");

/// The cause of `<order>` when the front end holds a body no unit holds
/// (`bodies::count`; `spec/digest.md` §2.2 "Every body is in at least one unit").
pub(crate) const BODY_UNHELD: Cause = Cause::Unaccounted("digest/body-unheld");

/// The cause of `<order>` when the translation unit names a library for
/// the linker (`kiln_ast::ast::Ast` `dependent_libraries`, decided
/// `unsupported` by `spec/digest-kinds.md` §10.9; WP-270 round 2).
pub(crate) const DEPENDENT_LIBRARIES: Cause = Cause::Unsupported("Ast/dependent_libraries");

/// Compile-time `&str` equality for generated-table lookups.
const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Looks up `name` in a generated `ROWS` slice at compile time. Panics if
/// `name` appears more than once; returns `None` when absent.
const fn lookup_table_row(
    rows: &[(&str, crate::tables::Decision)],
    name: &str,
) -> Option<crate::tables::Decision> {
    let mut i = 0;
    let mut found = None;
    while i < rows.len() {
        let (row, d) = rows[i];
        if str_eq(row, name) {
            assert!(found.is_none(), "duplicate row in generated table");
            found = Some(d);
        }
        i += 1;
    }
    found
}

/// The spec decision for `kiln_ast::ast::Ast::dependent_libraries`, resolved
/// from [`crate::tables::ast::ROWS`] at compile time (WP-279 N-5). If the row
/// is renamed or removed in `spec/digest-kinds.md` and `src/tables.rs` is
/// re-blessed, compilation fails loudly instead of silently treating the field
/// as `out`.
const DEPENDENT_LIBRARIES_DECISION: crate::tables::Decision =
    match lookup_table_row(crate::tables::ast::ROWS, "dependent_libraries") {
        Some(d) => d,
        None => panic!("missing `dependent_libraries` row in `tables::ast::ROWS`"),
    };

/// Whether `<order>` is indeterminate under [`DEPENDENT_LIBRARIES`]: Kiln
/// recorded a `#pragma comment(lib, "...")` (WP-4111) and the row is
/// `unsupported`. The libraries are a request to the linker (on ELF,
/// clang writes them into `.deplibs` and lld honours them), so a pair
/// whose images drop or change one links differently; no declaration
/// holds the request, so no unit's stream can carry it, and the order
/// unit, the unit of the top level (`spec/digest.md` §10, "No unit
/// vanishes"), fails closed instead. An empty list changes nothing. The
/// row's decision is read from the table at compile time
/// ([`DEPENDENT_LIBRARIES_DECISION`]), so the spec decides and a renamed row
/// fails the build rather than falling back to `out`.
fn dependent_libraries_refused(ast: &Ast) -> bool {
    !ast.dependent_libraries.is_empty()
        && matches!(DEPENDENT_LIBRARIES_DECISION, crate::tables::Decision::Unsupported)
}

/// The cause of every unit of a translation unit where Kiln typed an
/// expression with an undeduced class template argument deduction
/// placeholder (ledger row 80; WP-218 fix round 1, SF-1).
pub(crate) const VAR_CTAD_UNDEDUCED: Cause = Cause::Unsupported("kiln/var-template-ctad-undeduced");

/// The cause of every unit of a translation unit where Kiln recorded a
/// new-expression's allocated type as a class template argument deduction
/// placeholder with nothing deduced (ledger row 81; WP-218 fix round 3,
/// re-check c WA-1).
pub(crate) const NEW_CTAD_UNDEDUCED: Cause = Cause::Unsupported("kiln/new-ctad-undeduced");

/// Fails the whole translation unit closed for ledger rows 80 and 81
/// (WP-218 fix rounds 1 and 3; Kiln requests of 2026-11-30 and
/// 2026-12-01): every unit written is indeterminate under
/// [`VAR_CTAD_UNDEDUCED`] when Kiln typed a name expression with a class
/// template argument deduction placeholder with nothing deduced
/// ([`var_ctad_undeduced`]), and under [`NEW_CTAD_UNDEDUCED`] when Kiln
/// recorded a new-expression's allocated type so ([`new_ctad_undeduced`]).
///
/// Row 80's known shape is a use of a variable template specialization
/// whose declared type is a placeholder (`template <class T> inline H2 vt2
/// = T{}; auto *use = &vt2<int>;`, a namespace-scope or a static data
/// member template): Kiln deduces the specialization's own type
/// (`H2<int>`) but types the reference to it with the bare placeholder,
/// where clang has `H2<int>`. So `use` has the same type on both sides of a
/// pair where clang's differs
/// (`indeterminate/_/k6-tu-var-template-ctad-undeduced`), and a use that
/// needs the type complete errors.
///
/// Row 81's is a dependent class template argument deduction in a
/// new-expression of a template pattern (`new H2(t)`, `new H2{t}`): Kiln
/// records the placeholder with `deduced` `None` where it should be
/// dependent, so the new-expression is not type-dependent and the call
/// around it (`pick(new H2(t))`) is bound at the definition, not at the
/// instantiation: clang 19 picks a `pick(H2<int> *)` declared on one side
/// only, Kiln does not (`indeterminate/_/wp218-fr3-new-ctad-refused`).
///
/// Which units read the type is not in Kiln's records (a type, a
/// constant, an overload choice made from it), so the refusal is by
/// translation unit. This classifies Kiln's records only (an expression's
/// kind and type, a new-expression's allocated type, their sugar,
/// `deduced`); nothing is re-typed or re-deduced. C++ never leaves a
/// name expression's type or a new-expression's allocated type an
/// undeduced placeholder (a dependent one is `QualType::DEPENDENT`), so a
/// correct Kiln trips nothing. Until Kiln types them (then the rows go).
fn refuse_var_ctad_tu(w: &Walk<'_>, written: &mut [Written]) {
    for cause in var_ctad_tu_causes(w) {
        for u in written.iter_mut() {
            u.add_cause(cause);
        }
    }
}

/// The causes [`refuse_var_ctad_tu`] gives every unit of the translation
/// unit `w` walks, in the order it merges them. The entity and definition
/// trees take the first, before any other cause (WP-185 fix round 4,
/// WA-d1; the closing commit's merge of WP-218, which replaced the K9 and
/// K6 refusals with these).
pub(crate) fn var_ctad_tu_causes(w: &Walk<'_>) -> impl Iterator<Item = Cause> {
    [
        var_ctad_undeduced(w.ast).then_some(VAR_CTAD_UNDEDUCED),
        new_ctad_undeduced(w.ast).then_some(NEW_CTAD_UNDEDUCED),
    ]
    .into_iter()
    .flatten()
}

/// Whether `t` is, through its sugar, a class template argument deduction
/// placeholder with nothing deduced (`deduced` `None`; a dependent one is
/// `QualType::DEPENDENT`, a deduced one the type). Reads Kiln's type record
/// only.
fn undeduced_ctad(ast: &Ast, mut t: slip_kiln::kiln::ast::QualType) -> bool {
    use slip_kiln::kiln::ast::types::TypeView;
    for _ in 0..16 {
        match ast.types.view(t.ty()) {
            TypeView::Elaborated { named, .. } => t = named,
            TypeView::Paren(inner) => t = inner,
            TypeView::Attributed { modified, .. } => t = modified,
            TypeView::DeducedTemplateSpecialization { deduced, .. } => return deduced.is_none(),
            _ => return false,
        }
    }
    false
}

/// Every expression of the translation unit, in Kiln's order.
pub(crate) fn all_exprs(ast: &Ast) -> impl Iterator<Item = slip_kiln::kiln::ast::ExprId> + '_ {
    use slip_kiln::kiln::ast::ExprId;
    (1..=ast.exprs.len()).filter_map(|i| ExprId::try_new(u32::try_from(i).ok()?))
}

/// Whether Kiln typed a name expression (a `DeclRefExpr` or a
/// `MemberExpr`) with an undeduced class template argument deduction
/// placeholder (ledger row 80; [`refuse_var_ctad_tu`]).
///
/// Only those two kinds trip it (WP-218 fix round 2, MF-1). Kiln also
/// leaves `deduced` `None` on class template argument deduction through a
/// template template parameter in a pattern (`TT(i)`, `TT{i}`: a
/// `CXXUnresolvedConstructExpr` or `InitListExpr`), where it should be
/// dependent. That shape is valid code (libc++'s `ranges::to` in C++23) and
/// is a different Kiln record from row 80's, so refusing it would refuse
/// every C++23 translation unit that includes `<ranges>`. A new-expression
/// is row 81's ([`new_ctad_undeduced`]). The kind is Kiln's record; nothing
/// is re-derived.
pub(crate) fn var_ctad_undeduced(ast: &Ast) -> bool {
    use slip_kiln::kiln::ast::expr::ExprKind;
    all_exprs(ast).any(|e| {
        let node = ast.exprs.get(e);
        matches!(node.kind(), ExprKind::DeclRefExpr | ExprKind::MemberExpr)
            && undeduced_ctad(ast, node.ty())
    })
}

/// Whether Kiln recorded a new-expression's allocated type (its
/// `NewExtra::allocated_ty`, the type the pointer it yields points to) as
/// an undeduced class template argument deduction placeholder (ledger row
/// 81; [`refuse_var_ctad_tu`]; WP-218 fix round 3, re-check c WA-1).
///
/// At Slip's pin Kiln does so for a dependent `new H2(t)` or `new H2{t}`
/// in a template pattern (a wrong answer: the call around it binds at the
/// definition), and for `new TT(i)` through a template template parameter
/// (Kiln batch item 30), which this refuses too. A non-dependent
/// `new H2(1)` is deduced, and an instantiation's `new` has the
/// specialization, so neither trips.
pub(crate) fn new_ctad_undeduced(ast: &Ast) -> bool {
    use slip_kiln::kiln::ast::expr::ExprKind;
    all_exprs(ast).any(|e| {
        ast.exprs.get(e).kind() == ExprKind::CXXNewExpr
            && undeduced_ctad(ast, ast.exprs.new_extra(e).allocated_ty)
    })
}

/// One thing a unit's stream holds (`Walk::hold_pending`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Hold {
    Body(slip_kiln::kiln::ast::StmtId),
    Expr(slip_kiln::kiln::ast::ExprId),
    Type(DeclId),
}

impl Walk<'_> {
    /// [`RuleTable::map`], noting a match (`Walk::rule_matched`).
    pub(crate) fn map_rule(&self, key: Key) -> Key {
        self.map_rule_traced(key).0
    }

    /// [`RuleTable::map_traced`], noting a match (`Walk::rule_matched`).
    pub(crate) fn map_rule_traced(&self, key: Key) -> (Key, Option<usize>) {
        let r = self.rules.map_traced(key);
        if r.1.is_some() {
            self.note_match();
        }
        r
    }

    /// Notes a match of `key`, which the walk does not map (a dependency
    /// entity's key, a namespace's in a dependency view): a rule matching
    /// it matches a key of the translation unit all the same (§3.4).
    pub(crate) fn note_key(&self, key: &Key) {
        if self.rules.matching(key).is_some() {
            self.note_match();
        }
    }

    /// A first match after the decision (`Walk::rule_decided`) stops the
    /// walk in release builds as in debug ones (WP-180 fix round 4, SF-D2):
    /// the pending causes were decided without it, and the only code left
    /// to run is the caller's closure of [`run_decided`], whose result is
    /// of any type (no cause can be put into it) and which runs once (the
    /// walk cannot run again with the causes forced). No source of the
    /// suites reaches it (`spec/landed/verify/WP-180.md` §9, "Deferral").
    fn note_match(&self) {
        #[cfg(test)]
        if late_tests::hide(self) {
            return;
        }
        assert!(
            self.rule_matched.get() || !self.rule_decided.get(),
            "walk/late-first-match: a rule matched a key of the translation unit after the walk \
             decided its pending ownership causes"
        );
        self.rule_matched.set(true);
    }
}

/// [`run_with`], counting rule use with `Declared.kept` (`kept`,
/// ascending; `spec/verify.md` §9.2).
pub(crate) fn run_kept<R>(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    f: impl FnOnce(&mut Walk<'_>, &[Written], Output) -> R,
) -> R {
    run_decided(input, options, kept, None, None, false, false, false, f)
}

/// [`run_kept`], optionally with [`crate::Relax`] (`spec/digest.md` §8;
/// work package WP-187) and with the preprocessing record
/// ([`crate::digest_post`]).
pub(crate) fn run_relaxed<R>(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<crate::relax::Relax<'_>>,
    pp: Option<&PpRecord>,
    f: impl FnOnce(&mut Walk<'_>, &[Written], Output) -> R,
) -> R {
    run_decided(input, options, kept, relax, pp, false, false, false, f)
}

/// The walk, deciding the pending skipped-group causes of `<order>`
/// (`OwnedState::pending`; `spec/digest.md` §3.4, `spec/verify.md` §2.1
/// rule (2), WP-180 fix round 3). They depend on whether a rule matched a
/// key of the translation unit, which is known only once the last key is
/// formed. At `units::apply_taints` they are applied if a rule has matched
/// already (or `force`); at the end, after the last route that maps a key,
/// the walk decides: no match, and they are dropped (the walk under a
/// table that matches nothing is the walk under none); a match only after
/// `apply_taints` (a view unit, an alternate, the own lists), and the
/// whole walk runs again with `force`, so they have the effect they have
/// when a rule matched early. Never a determinate unit from a cause
/// decided before every match was known.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "top-level walk driver sequencing all phases; its callers' switches"
)]
fn run_decided<R>(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<crate::relax::Relax<'_>>,
    pp: Option<&PpRecord>,
    record_reach: bool,
    force: bool,
    keep_ledger: bool,
    f: impl FnOnce(&mut Walk<'_>, &[Written], Output) -> R,
) -> R {
    let mut w = Walk::new(input, options.rules);
    if record_reach || options.reach_net {
        w.reach = Some(crate::reach::ReachBits::new(input.ast.exprs.len()));
    }
    w.read_only = options.read_only;
    w.existing = options.existing;
    w.existing_local = options.existing_local;
    w.existing_openings = options.existing_openings;
    if let Some(cfg) = relax {
        w.relax = Some(crate::relax::RelaxState::new(cfg));
    }
    if options.rule_use && !options.rules.is_empty() {
        w.rule_use = Some(crate::rule_use::Counting::new(kept));
        w.owned_state.record_parents = true;
    }
    w.init_presence();
    if !options.rules.is_empty() {
        w.init_inclusions();
    }
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w.init_respell(options.tokens);
    let mut written: Vec<Written> = Vec::new();
    // The names digests (digest §9 "The names digest"): by the index in
    // `written` of the entity's unit, which its resolved units' strings
    // are fed to as well.
    let mut fed: Vec<(usize, Digest)> = Vec::new();
    write_queue(&mut w, &mut written, &mut fed);
    let mut order = crate::units::order_unit(&mut w);
    // Its operand unit: the ledger's (L0, `operands::order`).
    let order_operands = crate::operands::order(&mut w, &order);
    let injected = crate::injected::units(&mut w, &written);
    // Free the ledger, operand type-scan cache, and presence masks once
    // `<order>`'s operand unit is finished, unless a caller (`trace.rs`)
    // keeps `w` for replay (WP-210).
    if !keep_ledger {
        w.ledger = None;
        w.op_clean_types = Vec::new();
        w.expr_flags = Vec::new();
        w.decl_flags = Vec::new();
        w.unit_class_cache = Vec::new();
        w.unit_pool = Vec::new();
        #[cfg(debug_assertions)]
        {
            w.checks.released = true;
        }
    }
    // What Kiln instantiated that no unit holds (`demand::unheld`,
    // WP-158): counted always, and `<order>` fails closed for it (WP-156
    // fix round 5, the coordinator's note), so a route by which an
    // instantiation has no unit is never a silent `equal` in production.
    let unheld = crate::demand::unheld(&w);
    if unheld > 0 {
        order.add_cause(UNHELD);
    }
    // The same for every body the front end holds, however it was made.
    let bodies = crate::bodies::count(&mut w);
    if bodies.unheld > 0 {
        order.add_cause(BODY_UNHELD);
    }
    if dependent_libraries_refused(w.ast) {
        order.add_cause(DEPENDENT_LIBRARIES);
    }
    written.push(order);
    written.extend(order_operands);
    written.extend(injected);
    if !w.rules.is_empty() {
        w.init_inclusions();
    }
    if force || w.rule_matched.get() {
        w.apply_pending_taints();
    }
    crate::units::apply_taints(&w, &mut written);
    #[cfg(test)]
    late_tests::late(&w);
    crate::units::view_units(&mut w, &mut written);
    refuse_var_ctad_tu(&w, &mut written);
    if let Some(r) = w.reach.as_mut() {
        r.seal();
    }
    let net_counts =
        if options.reach_net { Some(crate::reach::apply_net(&w, &mut written)) } else { None };
    let runs = crate::units::multi_runs(&written);
    let collisions = crate::units::mark_collisions(&mut written, &runs)
        + crate::keys::mark_mapped_collisions(&w, input, &mut written);
    let collisions = collisions + crate::units::mark_part_collisions(&mut written, &runs);
    // Before the alternates, so an indeterminate unit never gets one.
    crate::operands::inherit_causes(&mut written);
    crate::ns_refs::alternates(&mut w, &mut written);
    let namespace_parts = crate::ns_refs::notes(&mut w, &written);
    let namespace_openings = crate::ns_refs::openings(&mut w, &written);
    let names = if options.names { crate::names::names(&w, &written) } else { Vec::new() };
    let (digests, totals) = crate::groups::build(&written, &options.detail);
    let (causes, all_causes) = causes(&written);
    let outcome_keys = outcome_keys(&w, &written, &all_causes);
    let nomination_keys = nomination_keys(&written);
    let nomination_witnesses = nomination_witnesses(&w, &written, &namespace_parts);
    let directive_nominees = crate::ns_refs::directive_nominees(&w, &written);
    let mut counters = crate::groups::counters(&totals, collisions, w.bytes, &causes);
    extra_counters(&mut w, bodies, &mut counters);
    if let Some(nc) = net_counts {
        counters.push(slip_model::Counter {
            name: "digest.reach.unowned_unaccounted".to_owned(),
            value: nc.unowned_unaccounted,
        });
        counters.push(slip_model::Counter {
            name: "digest.reach.tu_wide_triggers".to_owned(),
            value: nc.tu_wide_triggers,
        });
        counters.push(slip_model::Counter {
            name: "digest.reach.locator_broken".to_owned(),
            value: nc.locator_broken,
        });
    }
    crate::operands::counters(&w, &mut counters);
    crate::subst::counters(&w, &mut counters);
    // Sorted by name (`spec/model.md` §8.1) whether or not `Relax` is on:
    // the operand counters come after the others.
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    let namespace_surplus = crate::ns_refs::surplus(&mut w, &written);
    let (symbols, owners) = if let Some(asked) = &options.symbols {
        let (symbols, missed, owners) = crate::symbols::rows(&mut w, asked);
        counters.extend(missed);
        counters.sort_by(|a, b| a.name.cmp(&b.name));
        (symbols, owners)
    } else {
        Default::default()
    };
    let counting = w.rule_use.take();
    let directives = crate::ns_refs::directives(&mut w, &written);
    let aliases = crate::ns_refs::aliases(&mut w, &written);
    let name_strings = name_strings(&w, &written, &fed);
    // Last: the lists form keys of their own (`own_lists.rs`, inert).
    let (made, fixed) = crate::own_lists::lists(&mut w, counting.as_ref());
    let read_only_cuts = if counting.is_some() {
        crate::rule_use::read_only_cuts(&w.owned_state.cut_details, w.subject_path)
    } else {
        Vec::new()
    };
    let existing_use = existing_use(&w, options);
    let token_homes = w.token_homes(&written);
    let imports = crate::rule_use::imports(counting.as_ref(), &w, pp);
    let finished =
        crate::rule_use::finish(counting, &|e| crate::names::display_name(w.ast, e), &|e| {
            crate::query::no_ownership_row(w.ast.decls.get(e).kind())
        });
    // The decision: no route below maps a key (`Walk::note_match` asserts it).
    w.rule_decided.set(true);
    if w.rule_matched.get() && !w.owned_state.pending_applied && !w.owned_state.pending.is_empty() {
        debug_assert!(!force, "a forced walk applies its pending causes at apply_taints");
        #[cfg(test)]
        late_tests::rerun();
        drop(w);
        return run_decided(input, options, kept, relax, pp, record_reach, true, keep_ledger, f);
    }
    let crate::rule_use::Finished { uses: rule_use, kept, named, named_more, rowless } = finished;
    counters.extend(rowless);
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    // There is one decision for the whole walk, including a forced
    // rerun after a late match. Only a dropped cause yields section 44.
    let evidence = w.pending_evidence();
    let (ownership_pending, applied_pending) =
        if w.owned_state.pending_applied { (None, evidence) } else { (evidence, None) };
    // WP-180 limit (iii) option (c): command-line-hidden read-only skipped
    // groups under a non-empty rule table (outside the digests; count + notes,
    // no refusal).
    let cmdline_skipped_groups =
        if options.rules.is_empty() { Vec::new() } else { w.cmdline_skipped_groups() };
    // WP-247 fix round 1: command-line-decided guard and once skips, counted.
    let cmdline_once_guard_skips = if options.rules.is_empty() { 0 } else { w.cmdline_skips() };
    let mut output = Output {
        digests,
        symbols,
        owners,
        counters,
        causes,
        all_causes,
        outcome_keys,
        nomination_keys,
        nomination_witnesses,
        directive_nominees,
        directives,
        aliases,
        names,
        rule_use,
        kept,
        named,
        named_more,
        imports,
        name_strings,
        namespace_parts,
        namespace_openings,
        namespace_surplus,
        made,
        fixed,
        read_only_cuts,
        existing_use,
        token_homes,
        skipped_group_opener: w.owned_state.skipped_group_opener.clone(),
        relaxed: Vec::new(),
        attempts: Vec::new(),
        contents: Vec::new(),
        kept_parts: Vec::new(),
        relax_missing: Vec::new(),
        relax_scope: None,
        owned_lists: Vec::new(),
        owned_unkeyed: 0,
        owned_causes: Vec::new(),
        ownership_pending,
        applied_pending,
        cmdline_skipped_groups,
        skipped_includes: std::mem::take(&mut w.owned_state.skipped_includes),
        cmdline_once_guard_skips,
    };
    // Structural inertness: `output` is already built before forming the owned
    // lists and finalizing relaxed units, so nothing here can feed into any
    // strict field of `Output`, while any cause raised during list formation
    // is returned in `owned_causes` rather than dropped on `Walk::taints`.
    if options.owned_lists {
        (output.owned_lists, output.owned_unkeyed, output.owned_causes) =
            crate::owned_lists::lists(&mut w);
    }
    let (relaxed, relax_missing, relax_scope) = crate::relax::collect_relaxed(
        &mut w,
        &written,
        &output.digests,
        &output.rule_use,
        options.rule_use,
        &mut output.counters,
    );
    output.relaxed = relaxed;
    output.attempts = crate::attempts::feeds(&mut w, &written);
    output.contents = crate::contents::of_instances(&w, &written);
    output.kept_parts = crate::subst::kept_parts(&written);
    output.relax_missing = relax_missing;
    output.relax_scope = relax_scope;
    f(&mut w, &written, output)
}

fn existing_use(w: &Walk<'_>, options: &Options<'_>) -> slip_model::ExistingUse {
    if options.rule_use && !options.rules.is_empty() {
        slip_model::ExistingUse {
            existing: w.existing_state.used_existing.iter().map(|&i| i as u64).collect(),
            local: w.existing_state.used_local.iter().map(|&i| i as u64).collect(),
        }
    } else {
        slip_model::ExistingUse::default()
    }
}

/// [`run_kept`]'s queue: each unit written with its operand and resolved
/// units, then the local default arguments and `<order>`'s names, each
/// followed by a drain of what it demands. `fed` holds the names digests
/// by the index in `written` of the entity's unit.
fn write_queue(w: &mut Walk<'_>, written: &mut Vec<Written>, fed: &mut Vec<(usize, Digest)>) {
    let mut i = 0;
    // The `default_argument` units of local functions an instantiation
    // made (`demand::local_default_arguments`, WP-158): written once the
    // queue is empty, and the queue drained again for what they demand.
    // The second drain is a defence, not a need found: every entity such
    // a default refers to is queued already (an implicit instantiation is
    // a derived unit from `units::collect`, and `local_default_arguments`
    // scans every declaration, not the queue), so today one pass is the
    // fixpoint and dropping the drain changes no test (review of WP-158,
    // mutation MC). It is kept so that a unit only such a default demands
    // (a `Ref` to an on-demand unit) is written all the same.
    let mut local_defaults = false;
    // The ledger of written names (`operands::ledger`), indexed before the
    // first unit; `<order>`'s names are written once the queue is drained,
    // and the queue drained again for the units their references demand.
    crate::operands::ensure_ledger(w);
    let mut order_names = false;
    // The substitution units (`subst.rs`, WP-267): written once `<order>`'s
    // names are, and the queue drained again for what their roots refer to.
    let mut substitutions = false;
    loop {
        if i == w.queue.len() {
            if !local_defaults {
                local_defaults = true;
                w.hold_begin();
                crate::demand::local_default_arguments(w, written);
                w.hold_end(true);
                continue;
            }
            if !order_names {
                order_names = true;
                crate::operands::order_names(w);
                continue;
            }
            if !substitutions {
                substitutions = true;
                w.hold_begin();
                crate::subst::write_all(w, written);
                w.hold_end(true);
                continue;
            }
            break;
        }
        let (e, class) = w.queue[i];
        i += 1;
        let saved = w.names_start();
        w.hold_begin();
        if let Some(mut u) = crate::units::write(w, e, class) {
            // Its operand unit (`operands.rs`, WP-156), written with its
            // stream.
            let operands = w.pending_operands.take();
            // The units of what its block-scope declarations name
            // (`nominee.rs`).
            let nominees = std::mem::take(&mut w.pending_nominees);
            let mut nominees = crate::nominee::units(w, &u, &nominees);
            // Its resolved units (`demand.rs`), after it.
            let mut resolved = Vec::new();
            crate::demand::resolved_units(w, e, &u, &mut resolved);
            w.hold_end(true);
            // The mark "emitted unreferenced" (`emitted.rs`, WP-155).
            crate::emitted::mark(w, e, &mut u, &mut resolved);
            if let Some(d) = w.names_end(saved) {
                fed.push((written.len(), d));
            }
            let operands = operands.map(|h| crate::operands::unit(w, e, &u, h));
            written.push(u);
            written.extend(operands);
            written.append(&mut nominees);
            written.append(&mut resolved);
        } else {
            w.hold_end(false);
            w.names_end(saved);
        }
    }
}

fn extra_counters(
    w: &mut Walk<'_>,
    bodies: crate::bodies::Held,
    counters: &mut Vec<slip_model::Counter>,
) {
    // Rule 3 of the second fix round of WP-155: what neither way of the
    // mark placed, always counted (`emitted::unplaced`).
    let unplaced = crate::emitted::unplaced(w);
    counters
        .push(slip_model::Counter { name: "digest.emitted.unplaced".to_owned(), value: unplaced });
    // What Kiln instantiated that no unit holds (`demand::unheld`,
    // WP-158), always counted: computed again here, after the walks that
    // follow `<order>` (views, alternates), which may hold more (WP-210
    // fix round 2: FR1 reused the count `<order>` took).
    counters.push(slip_model::Counter {
        name: "digest.instantiated.unheld".to_owned(),
        value: crate::demand::unheld(w),
    });
    // Every body the front end holds, against what the units hold.
    for (name, value) in [
        ("digest.bodies.unheld", bodies.unheld),
        ("digest.bodies.unnumbered", bodies.unnumbered),
        ("digest.bodies.twice", bodies.twice),
    ] {
        counters.push(slip_model::Counter { name: name.to_owned(), value });
    }
    // Invariant of Kiln WP-3281 (`spec/digest.md` §10, §12; WP-136):
    // invalid declarations without Kiln's `subst_failed` mark. Must be 0
    // in an observer with no error diagnostic.
    counters.push(slip_model::Counter {
        name: "digest.invalid.unmarked".to_owned(),
        value: crate::units::unmarked_invalid(w.ast),
    });
    crate::ns_refs::counters(w, counters);
    // Dependent names compared mapped (`tokens.rs`): counted only when the
    // walk was given tokens, so no other walk's output moves.
    if w.respell.declared {
        for (name, value) in [
            ("digest.tokens.at_token", w.respell.at_token),
            ("digest.tokens.respelled", w.respell.respelled),
            ("digest.tokens.rows_failed", w.respell.rows_failed),
            ("digest.tokens.without_rows", w.respell.without_rows),
        ] {
            counters.push(slip_model::Counter { name: name.to_owned(), value });
        }
    }
}

/// `Output::name_strings` from the names digests `fed` (by index in
/// `written`): one entry per key, sorted by key. A key whose units have
/// one names digest has it; a key with several has
/// `H("slip.names.key.v1", count, digests)` of them in the order of its
/// units, by `(digest, names digest)` (`spec/model.md` §8.7). Its file and
/// name are those of the first of these units.
fn name_strings(w: &Walk<'_>, written: &[Written], fed: &[(usize, Digest)]) -> Vec<NamesUnit> {
    if fed.is_empty() {
        return Vec::new();
    }
    let mut by_key: Vec<(Digest, Digest, Digest, usize)> =
        fed.iter().map(|&(i, d)| (written[i].key, written[i].digest, d, i)).collect();
    by_key.sort_unstable();
    let firsts: Vec<Written> = by_key
        .iter()
        .enumerate()
        .filter(|&(j, x)| j == 0 || by_key[j - 1].0 != x.0)
        .map(|(_, x)| written[x.3].clone())
        .collect();
    let shown = crate::names::names(w, &firsts);
    let mut out: Vec<NamesUnit> = Vec::with_capacity(firsts.len());
    let mut j = 0;
    while j < by_key.len() {
        let key = by_key[j].0;
        let run = by_key[j..].iter().take_while(|x| x.0 == key).count();
        let names = if run == 1 {
            by_key[j].2
        } else {
            let mut e = Encoder::default();
            e.count(run);
            for x in &by_key[j..j + run] {
                e.digest(&x.2);
            }
            tagged_digest(NAMES_KEY_TAG, e.as_bytes())
        };
        let first = &written[by_key[j].3];
        let name = shown
            .binary_search_by(|(k, _)| k.cmp(&key))
            .map_or_else(|_| String::new(), |at| shown[at].1.clone());
        out.push(NamesUnit { key, names, file: first.file.to_vec(), name });
        j += run;
    }
    out
}

/// One cause per indeterminate key, of the unit first in `(key, digest)`
/// order (`Output::causes`); and every cause of the key, of each of its
/// indeterminate units in that order (`Output::all_causes`, WP-341).
#[allow(clippy::type_complexity, reason = "the two fields of `Output`")]
fn causes(written: &[Written]) -> (Vec<(Digest, Cause)>, Vec<(Digest, Vec<Cause>)>) {
    let mut units: Vec<(Digest, Digest, &[Cause])> = written
        .iter()
        .filter(|u| !u.causes().is_empty())
        .map(|u| (u.key, u.digest, u.causes()))
        .collect();
    units.sort();
    let mut first: Vec<(Digest, Cause)> = Vec::new();
    let mut all: Vec<(Digest, Vec<Cause>)> = Vec::new();
    for (key, _, causes) in units {
        match all.last_mut() {
            Some((k, every)) if *k == key => {
                for c in causes {
                    if !every.contains(c) {
                        every.push(*c);
                    }
                }
            }
            _ => {
                first.push((key, causes[0]));
                all.push((key, causes.to_vec()));
            }
        }
    }
    (first, all)
}

/// Hold every field of a real pending specialisation fixed except its
/// group. Only the declared unit may carry default-argument evidence.
#[test]
fn wp486_derived_group_does_not_inherit_a_declared_waiver() {
    use crate::decl_func::tests::{named, with_walk};
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_model::digests::GroupClass;
    let src = "template<class T> int f(T, bool b = false) { return b; }
        template<> int f<int>(int, bool b) { return b; }";
    with_walk(src, |w| {
        let f = named(w, "f", DeclKind::Function)
            .into_iter()
            .find(|&d| w.ast.spec_info(d).is_some())
            .unwrap();
        let mut unit = crate::units::write(w, f, UnitClass::Declared).unwrap();
        assert_eq!(unit.causes(), [crate::decl_func::DEFAULT_ARG_MISSING]);
        assert_eq!(unit.class, GroupClass::Declared);
        let all = [(unit.key, unit.causes().to_vec())];
        let get = |u: &Written| outcome_keys(w, std::slice::from_ref(u), &all).remove(0);
        assert_eq!(get(&unit).pending_defaults, [1]);
        unit.class = GroupClass::Derived;
        let derived = get(&unit);
        assert!(derived.pending_defaults.is_empty());
        assert!(derived.subst_kind.is_empty());
    });
}

/// `Output::outcome_keys` (WP-342): for each key of `all_causes`, the
/// kinds of all its units and, for a substitution unit, Kiln's key kind
/// and the template; else, for an operand unit (WP-350), `operands` and
/// its entity. For a declared function pending only on default arguments,
/// keep the parameter positions and the function's name (WP-486).
fn outcome_keys(
    w: &Walk<'_>,
    written: &[Written],
    all_causes: &[(Digest, Vec<Cause>)],
) -> Vec<crate::OutcomeKey> {
    let mut out: Vec<crate::OutcomeKey> = all_causes
        .iter()
        .map(|(key, _)| crate::OutcomeKey {
            key: *key,
            pending_defaults: Vec::new(),
            kinds: Vec::new(),
            subst_kind: "",
            template: String::new(),
            choices: Vec::new(),
        })
        .collect();
    for u in written {
        let Ok(at) = out.binary_search_by(|o| o.key.cmp(&u.key)) else { continue };
        let o = &mut out[at];
        if let Err(i) = o.kinds.binary_search(&u.kind) {
            o.kinds.insert(i, u.kind);
        }
        if u.class == slip_model::digests::GroupClass::Declared
            && !u.collided
            && u.causes() == [crate::decl_func::DEFAULT_ARG_MISSING]
            && let Some(d) = u.read
        {
            o.pending_defaults = crate::decl_func::pending_defaults(w, d);
            if !o.pending_defaults.is_empty() {
                o.subst_kind = "default_argument";
                o.template = crate::names::display_name(w.ast, d);
            }
        }
        if let Some(part) = u.substitution() {
            crate::subst::add_choices(w, part, &mut o.choices);
            if o.subst_kind.is_empty() || o.subst_kind == OPERANDS_WORD {
                (o.subst_kind, o.template) = crate::subst::outcome_facts(w, part);
            }
        } else if o.subst_kind.is_empty()
            && u.kind == slip_model::keys::KeyKind::Operands
            && let Some(e) = u.read.or(u.entity)
        {
            // WP-350 names an entity here only for a discarded spec-row
            // miss. WP-508 uses the matched parent's name directly. Avoid
            // rendering other signatures, which nested alias templates can
            // make exponential in the source (`depth_dag` `mf1_alias_cold_first`).
            o.subst_kind = OPERANDS_WORD;
            let causes = &all_causes[at].1;
            if causes.iter().all(|c| *c == crate::operands::SPEC_MISS_DISCARDED) {
                o.template = crate::names::display_name(w.ast, e);
            }
        }
    }
    out
}

/// `Output::nomination_keys` (WP-250): the keys whose every unit is a
/// using-directive or a namespace alias, each with that kind. A key with
/// two kinds (a collision) is not one.
fn nomination_keys(written: &[Written]) -> Vec<(Digest, slip_model::keys::KeyKind)> {
    use slip_model::keys::KeyKind;
    let mut kinds: std::collections::BTreeMap<Digest, Option<KeyKind>> =
        std::collections::BTreeMap::new();
    for u in written {
        let nominates = matches!(u.kind, KeyKind::UsingDirective | KeyKind::NamespaceAlias);
        kinds
            .entry(u.key)
            .and_modify(|k| {
                if *k != Some(u.kind) {
                    *k = None;
                }
            })
            .or_insert(nominates.then_some(u.kind));
    }
    kinds.into_iter().filter_map(|(key, kind)| kind.map(|kind| (key, kind))).collect()
}

/// `Output::nomination_witnesses` (WP-255): for each using-directive key
/// whose reading is not whole (`namespace_parts`), Kiln's witnesses of
/// every unit of the key, with the owned entities whose key a rule made as
/// the moved declarations. Kiln answers; nothing here reads a lookup.
fn nomination_witnesses(
    w: &Walk<'_>,
    written: &[Written],
    parts: &[crate::NamespacePart],
) -> Vec<(Digest, crate::NominationWitnesses)> {
    use slip_kiln::kiln::directive_witnesses::{
        MovedDeclarations, UsingDirectiveWitnessIndex, UsingDirectiveWitnesses,
    };
    use slip_model::keys::KeyKind;
    let Some(counting) = w.rule_use.as_ref() else { return Vec::new() };
    let keys: std::collections::BTreeSet<Digest> = parts.iter().map(|p| p.unit).collect();
    if keys.is_empty() {
        return Vec::new();
    }
    let moved = crate::rule_use::moved(counting);
    let mut index = UsingDirectiveWitnessIndex::new(w.ast, w.sm, MovedDeclarations::Decls(&moved));
    let mut out = Vec::new();
    for key in keys {
        let mut witnesses = 0u64;
        let mut reasons = std::collections::BTreeSet::new();
        // A key with no written directive has no answer: it fails closed.
        let mut directive = written.iter().any(|u| u.key == key);
        for u in written.iter().filter(|u| u.key == key) {
            let Some(d) = u.entity.filter(|_| u.kind == KeyKind::UsingDirective) else {
                directive = false;
                continue;
            };
            let answer = index.query(d);
            match &answer {
                UsingDirectiveWitnesses::Exact(list) => {
                    witnesses = witnesses.saturating_add(list.len() as u64);
                }
                UsingDirectiveWitnesses::Unknown(_) => {
                    directive = false;
                    reasons.extend(slip_kiln::directive_witnesses::gap_reasons(&answer));
                }
            }
        }
        let answer = if !directive || !reasons.is_empty() {
            crate::NominationWitnesses::Unknown(reasons.into_iter().collect())
        } else if witnesses > 0 {
            crate::NominationWitnesses::Witnessed(witnesses)
        } else {
            crate::NominationWitnesses::Clear
        };
        out.push((key, answer));
    }
    out
}

/// [`crate::OutcomeKey::subst_kind`] of a key with an operand unit and no
/// substitution unit (WP-350).
const OPERANDS_WORD: &str = "operands";

fn mark_ids<K: RawId + Eq + std::hash::Hash, V>(
    flags: &mut [u8],
    map: &slip_kiln::kiln::ast::slot::ColdMap<K, V>,
    bit: u8,
) {
    for (id, _) in map.iter() {
        let i = (id.raw() as usize).saturating_sub(1);
        if let Some(slot) = flags.get_mut(i) {
            *slot |= bit;
        }
    }
}

fn build_expr_presence(ast: &Ast) -> Vec<u8> {
    let mut ef = vec![0u8; ast.exprs.len()];
    let ec = &ast.exprs.cold;
    mark_ids(&mut ef, &ec.member_extra, EXPR_COLD);
    mark_ids(&mut ef, &ec.member_overload, EXPR_COLD);
    mark_ids(&mut ef, &ec.designators, EXPR_COLD);
    mark_ids(&mut ef, &ec.syntactic_list, EXPR_COLD);
    mark_ids(&mut ef, &ec.array_trait, EXPR_COLD);
    mark_ids(&mut ef, &ec.default_imm, EXPR_COLD);
    mark_ids(&mut ef, &ec.union_field, EXPR_COLD);
    mark_ids(&mut ef, &ec.cast_written, EXPR_COLD);
    mark_ids(&mut ef, &ec.offsetof_pattern, EXPR_COLD);
    mark_ids(&mut ef, &ec.offsetof_layout, EXPR_COLD);
    mark_ids(&mut ef, &ec.offsetof_designator, EXPR_COLD);
    mark_ids(&mut ef, &ec.splice_args, EXPR_COLD);
    mark_ids(&mut ef, &ec.default_arg_rewritten, EXPR_COLD);
    mark_ids(&mut ef, &ec.fp_round, EXPR_COLD);
    let tt = &ast.templates;
    mark_ids(&mut ef, &tt.expr_targs, EXPR_TEMPL | EXPR_OP_SIDE);
    mark_ids(&mut ef, &tt.expr_nns, EXPR_TEMPL | EXPR_OP_SIDE);
    mark_ids(&mut ef, &tt.size_of_pack_origin, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.size_of_pack_partial, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.pack_index_origin, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.pseudo_dtor_name, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.pseudo_dtor_first, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.dependent_using_owner, EXPR_TEMPL);
    mark_ids(&mut ef, &tt.dependent_member_found, EXPR_TEMPL);
    ef
}

fn build_decl_presence(ast: &Ast) -> Vec<u8> {
    let mut df = vec![0u8; ast.decls.len()];
    let tt = &ast.templates;
    mark_ids(&mut df, &tt.defaults, DECL_TEMPL_MAPS);
    mark_ids(&mut df, &tt.inherited_defaults, DECL_TEMPL_MAPS);
    mark_ids(&mut df, &tt.trailing_requires, DECL_TEMPL_MAPS);
    mark_ids(&mut df, &tt.ttp_owner, DECL_TEMPL_MAPS);
    mark_ids(&mut df, &tt.member_like_friend, DECL_TEMPL_MAPS);
    let dc = &ast.decls.cold;
    mark_ids(&mut df, &dc.lexical_ctx, DECL_COLD);
    mark_ids(&mut df, &dc.delete_message, DECL_COLD);
    mark_ids(&mut df, &dc.explicit_expr, DECL_COLD);
    mark_ids(&mut df, &dc.ctor_inits, DECL_COLD);
    mark_ids(&mut df, &dc.overrides, DECL_COLD);
    mark_ids(&mut df, &dc.friends, DECL_COLD);
    mark_ids(&mut df, &dc.record_pack, DECL_COLD);
    mark_ids(&mut df, &dc.contracts, DECL_COLD);
    mark_ids(&mut df, &dc.asm_label, DECL_COLD);
    mark_ids(&mut df, &dc.alignment, DECL_COLD);
    mark_ids(&mut df, &dc.deprecation, DECL_COLD);
    mark_ids(&mut df, &dc.gnu_lib_twin, DECL_COLD);
    mark_ids(&mut df, &dc.decomp_bindings, DECL_COLD);
    mark_ids(&mut df, &dc.binding_expr, DECL_COLD);
    mark_ids(&mut df, &dc.binding_var, DECL_COLD);
    mark_ids(&mut df, &dc.ctor_shadow_nominated, DECL_COLD);
    mark_ids(&mut df, &dc.hidden_shadow, DECL_COLD);
    mark_ids(&mut df, &dc.compound_literal, DECL_COLD);
    mark_ids(&mut df, &dc.init_fp, DECL_COLD);
    df
}

#[cfg(test)]
mod dependent_libraries_row_tests {
    use super::{DEPENDENT_LIBRARIES_DECISION, lookup_table_row};
    use crate::tables::{Decision, ast};

    #[test]
    fn wp279_n5_dependent_libraries_row_lookup() {
        assert_eq!(DEPENDENT_LIBRARIES_DECISION, Decision::Unsupported);
        assert_eq!(lookup_table_row(ast::ROWS, "dependent_libraries"), Some(Decision::Unsupported));
        let renamed = &[("dependent_libs", Decision::Unsupported)];
        assert_eq!(lookup_table_row(renamed, "dependent_libraries"), None);
    }
}
