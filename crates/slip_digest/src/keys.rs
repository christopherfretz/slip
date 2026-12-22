//! Keys (`spec/digest.md` §3, `spec/digest-kinds.md` §3, §5.2): which
//! key each declaration has, its parent, name and discriminator, mapped
//! under the walk's rules.

use slip_kiln::kiln::ast::decl::{DeclKind, FriendKind, LinkageLang, TemplLinkKind};
use slip_kiln::kiln::ast::linkage::LanguageLinkage;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_model::Digest;
use slip_model::keys::{DISC_TAG, Key, KeyKind, Name, Parent};

use crate::Cause;
use crate::stream::{FlagWord, Stream};
use crate::tables::{overloaded_operator, ref_qual};
use crate::walk::{TOO_DEEP, Walk};

/// Mapped declaration and shadow keys of a namespace-scope forwarder
/// `using ::source::name;` with one imported entity. Both the new parent
/// and the qualifier refer to their pre-image namespace after migration.
/// These are the same two discriminator streams as `Walk::disc`.
pub fn forwarder_keys(parent: Digest, source: Digest, name: &Name, target: Digest) -> [Digest; 2] {
    let make = |kind, stream: Stream| {
        Key {
            kind,
            parent: Parent::Unit(parent),
            name: name.clone(),
            disc: Some(stream.finish(DISC_TAG).digest),
        }
        .id()
    };
    let mut decl = Stream::new();
    decl.opt(true).tag(crate::tables::nns::NAMESPACE).uv(crate::refs::REF_UNIT).digest(&source);
    let mut shadow = Stream::new();
    shadow.uv(crate::refs::REF_UNIT).digest(&target);
    [make(KeyKind::UsingDeclaration, decl), make(KeyKind::UsingShadow, shadow)]
}

/// What a declaration kind is in the walk (`spec/digest-kinds.md` §5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Declares nothing the digest writes.
    Nothing,
    /// A scope whose declarations belong to the scope around it.
    Transparent,
    /// The translation unit: `Parent::root`.
    Root,
    /// A unit with a name: the key kind.
    Entity(KeyKind),
    /// A unit keyed by content (`spec/digest.md` §3.3).
    Content(KeyKind),
    /// Numbered inside the unit that holds it (`spec/digest.md` §4.3).
    Local,
    /// Written inside another declaration's stream.
    InParent,
    /// `unsupported`: no construction site in Kiln.
    Unsupported(&'static str),
}

/// The facts of one `DeclKind` the walk dispatches on, in one place so
/// that every predicate over declaration kinds is one exhaustive match.
#[derive(Clone, Copy, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts of a kind, read one at a time")]
pub(crate) struct KindInfo {
    pub role: Role,
    /// A unit only when some stream refers to it (digest-kinds §5.2).
    pub on_demand: bool,
    /// Has the function discriminator (digest-kinds §3.3).
    pub function: bool,
    /// A declaration whose scope makes what it holds local (a function
    /// body, an initialiser, a requires-expression's parameters).
    pub local_scope: bool,
    /// May have `Parent::c_linkage` (digest-kinds §5.2).
    pub c_linkage: bool,
}

/// What an entity is keyed under, by the climb of `Walk::parent_scope`.
enum Scope {
    Builtin,
    /// `local(n)` under an owner (`local::local_parent`).
    Local,
    /// A class, a closure type or a class template: its own key.
    Unit(DeclId),
    CLinkage,
    Root,
    /// A namespace, keyed from the member's point of view.
    Namespace(DeclId),
    Bad(Cause),
}

const fn k(role: Role) -> KindInfo {
    KindInfo { role, on_demand: false, function: false, local_scope: false, c_linkage: false }
}

const fn func(role: Role) -> KindInfo {
    KindInfo { role, on_demand: false, function: true, local_scope: true, c_linkage: false }
}

/// The table of `spec/digest-kinds.md` §5.2 as a match.
#[allow(clippy::too_many_lines, reason = "one arm per DeclKind")]
pub(crate) const fn info(kind: DeclKind) -> KindInfo {
    use KeyKind as K;
    use Role::{Content, Entity, InParent, Local, Nothing, Transparent, Unsupported};
    match kind {
        DeclKind::TranslationUnit => k(Role::Root),
        DeclKind::Namespace => k(Entity(K::Namespace)),
        DeclKind::NamespaceAlias => k(Entity(K::NamespaceAlias)),
        DeclKind::LinkageSpec | DeclKind::Export => k(Transparent),
        DeclKind::Empty | DeclKind::AccessSpec => k(Nothing),
        DeclKind::RequiresExprBody => KindInfo { local_scope: true, ..k(Nothing) },
        DeclKind::FileScopeAsm => k(Content(K::FileScopeAsm)),
        DeclKind::UsingDirective => k(Content(K::UsingDirective)),
        DeclKind::UsingEnum => k(Content(K::UsingEnum)),
        DeclKind::Friend => k(Content(K::Friend)),
        DeclKind::StaticAssert => k(Content(K::StaticAssert)),
        DeclKind::ConstevalBlock => k(Content(K::ConstevalBlock)),
        DeclKind::TemplateParamObject => {
            KindInfo { on_demand: true, ..k(Content(K::TemplateParamObject)) }
        }
        DeclKind::Using | DeclKind::UnresolvedUsingValue | DeclKind::UnresolvedUsingTypename => {
            k(Entity(K::UsingDeclaration))
        }
        DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow => k(Entity(K::UsingShadow)),
        DeclKind::UnresolvedUsingIfExists => k(Entity(K::UnresolvedIfExists)),
        DeclKind::Typedef | DeclKind::TypeAlias => k(Entity(K::Alias)),
        DeclKind::Enum => k(Entity(K::Enumeration)),
        DeclKind::EnumConstant => k(Entity(K::Enumerator)),
        DeclKind::CXXRecord => k(Entity(K::Class)),
        DeclKind::ClassTemplateSpecialization => k(Entity(K::Specialisation)),
        DeclKind::VarTemplateSpecialization => {
            KindInfo { local_scope: true, ..k(Entity(K::Specialisation)) }
        }
        DeclKind::ClassTemplatePartialSpecialization => k(Entity(K::PartialSpecialisation)),
        DeclKind::VarTemplatePartialSpecialization => {
            KindInfo { local_scope: true, ..k(Entity(K::PartialSpecialisation)) }
        }
        DeclKind::Field => KindInfo { local_scope: true, ..k(Entity(K::Field)) },
        DeclKind::IndirectField => k(Entity(K::Field)),
        DeclKind::Function => KindInfo { c_linkage: true, ..func(Entity(K::Function)) },
        DeclKind::CXXMethod
        | DeclKind::CXXConstructor
        | DeclKind::CXXDestructor
        | DeclKind::CXXConversion => func(Entity(K::Function)),
        DeclKind::CXXDeductionGuide => {
            KindInfo { function: false, ..func(Entity(K::DeductionGuide)) }
        }
        DeclKind::Var => KindInfo { local_scope: true, c_linkage: true, ..k(Entity(K::Variable)) },
        DeclKind::Binding => k(Entity(K::Binding)),
        DeclKind::ParmVar => KindInfo { local_scope: true, ..k(Local) },
        DeclKind::Label | DeclKind::ContractResultName => k(Local),
        DeclKind::ClassTemplate => k(Entity(K::ClassTemplate)),
        DeclKind::FunctionTemplate => k(Entity(K::FunctionTemplate)),
        DeclKind::VarTemplate => k(Entity(K::VariableTemplate)),
        DeclKind::TypeAliasTemplate => k(Entity(K::AliasTemplate)),
        DeclKind::Concept => KindInfo { local_scope: true, ..k(Entity(K::Concept)) },
        DeclKind::BuiltinTemplate => KindInfo { on_demand: true, ..k(Entity(K::ClassTemplate)) },
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm
        | DeclKind::LifetimeExtendedTemporary => k(InParent),
        DeclKind::UsingPack => k(Unsupported("DeclKind/UsingPack")),
        DeclKind::FriendTemplate => k(Unsupported("DeclKind/FriendTemplate")),
        DeclKind::ImplicitParam => k(Unsupported("DeclKind/ImplicitParam")),
        DeclKind::ImplicitConceptSpecialization => {
            k(Unsupported("DeclKind/ImplicitConceptSpecialization"))
        }
    }
}

/// An entity's key as the walk computed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyRes {
    /// The mapped `KeyId`, its kind, and the cause its discriminator
    /// carries (a pending area): a stream that refers to the entity
    /// absorbs it.
    Key { id: Digest, kind: KeyKind, cause: Option<Cause> },
    /// No key: a local entity, a kind without one, or one that cannot be
    /// computed (the cause).
    None(Option<Cause>),
}

/// The cause of an entity that refers to itself through its own key.
pub(crate) const KEY_CYCLE: Cause = Cause::Unaccounted("key/cycle");
/// A rule that matches a member of an instantiation, not its pattern's
/// (`spec/digest.md` §3.4).
const RULE_ON_INSTANTIATED_MEMBER: Cause = Cause::Unaccounted("key/rule-on-instantiated-member");
/// A key under a table that holds a refused rule (`spec/verify.md` §2.1).
const REFUSED_TABLE: Cause = Cause::Unaccounted("key/refused-rule");
/// A member instantiated from two patterns whose mapped names differ
/// (`spec/digest.md` §3.4).
const PATTERNS_DISAGREE: Cause = Cause::Unaccounted("key/patterns-disagree");
/// A scope no row of §5.2 says can hold an entity.
const BAD_PARENT: Cause = Cause::Unaccounted("key/parent");
/// A name form no rule of §3.2 or digest §3.3 gives.
const BAD_NAME: Cause = Cause::Unaccounted("key/name");
/// How far a chain of contexts is followed (an AST is far shallower).
const CTX_LIMIT: u32 = 4096;
/// A local entity that is not a local type (a block-scope typedef or
/// using-declaration, a local variable asked for its key): it has none.
pub(crate) const LOCAL_ENTITY: Cause = Cause::Unaccounted("key/local");

impl Walk<'_> {
    /// The redeclaration-chain representative of the digest unit.
    pub(crate) fn entity(&self, d: DeclId) -> DeclId {
        crate::query::entity(self.ast, d)
    }

    /// `d` is inside a function body, an initialiser or another scope
    /// whose declarations are local (`spec/digest.md` §4.3), or is a
    /// closure type.
    pub(crate) fn is_local(&self, d: DeclId) -> bool {
        let ast = self.ast;
        if ast.decls.record(d).is_some_and(|r| r.lambda.is_some()) {
            return true;
        }
        let mut c = ast.decls.get(d).ctx();
        for _ in 0..CTX_LIMIT {
            let Some(x) = c else { return false };
            let i = info(ast.decls.get(x).kind());
            if i.local_scope || ast.decls.record(x).is_some_and(|r| r.lambda.is_some()) {
                return true;
            }
            if i.role == Role::Root {
                return false;
            }
            c = ast.decls.get(x).ctx();
        }
        false
    }

    /// A block-scope declaration of a function or of a variable with
    /// linkage: it belongs to the namespace (digest-kinds §2.4). Kiln's
    /// `Ast::is_block_scope_extern`, which reads
    /// `DeclMisc` `0-local-extern` and, as long as nothing sets that bit,
    /// the declaration's shape (WP-219 T9).
    pub(crate) fn is_local_extern(&self, d: DeclId) -> bool {
        self.ast.is_block_scope_extern(d)
    }

    /// The key of `d`'s entity, mapped (`spec/digest.md` §3.4).
    pub(crate) fn key(&mut self, d: DeclId) -> KeyRes {
        self.key_in(d, None)
    }

    /// The key of `d`'s entity, mapped; for a namespace seen from a member
    /// whose ownership is not the namespace's (`view`, rule 2 of
    /// `spec/verify.md` §2.1, `namespace_parent`), mapped in that view:
    /// rules along the chain if `view` is `Some(true)`, none if
    /// `Some(false)`. `None` is the entity's own key, mapped if it is
    /// owned (rule 1).
    /// Looks up a memoised key for entity `e`. Returns `(Some(hit), _)` on
    /// a height-valid hit or namespace `TOO_DEEP` short-circuit; otherwise
    /// `(None, already_memoised)`. A clean memo answers the same in any
    /// context (`pure.rs`), so it comes before the in-progress check.
    fn lookup_key_memo(
        &mut self,
        e: DeclId,
        view: Option<bool>,
        is_ns: bool,
    ) -> (Option<KeyRes>, bool) {
        let memo = match view {
            None => self.keys.get(&e).copied(),
            Some(b) => self.owned_state.views.get(&(e, b)).copied(),
        };
        if let Some((k, height)) = memo {
            if self.fits_depth(height) {
                return (Some(k), true);
            }
            // A namespace key has no discriminator — only its parent chain.
            // If its intrinsic height exceeds the remaining depth budget, a
            // cold re-walk is guaranteed to hit `TOO_DEEP` with no other
            // observable effect; short-circuit in O(1) time and stack.
            if is_ns {
                self.aborts += 1;
                self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT + 1);
                return (Some(KeyRes::None(Some(TOO_DEEP))), true);
            }
        }
        (None, memo.is_some())
    }

    fn store_key_memo(
        &mut self,
        target: (DeclId, Option<bool>),
        flags: (bool, bool),
        depths: (u32, u32),
        (res, filter): (KeyRes, crate::pure::Filter),
        keyed: Option<(bool, Key)>,
        marks: (u64, u64, u64, u64),
    ) {
        let (e, view) = target;
        let (is_ns, already_memoised) = flags;
        let (entry_depth, height) = depths;
        let (aborts, cycle_aborts, node_aborts, rooted) = marks;
        if self.local.self_rooted != rooted {
            return;
        }
        if !already_memoised && self.aborts == aborts {
            match view {
                None => self.keys.insert(e, (res, height)),
                Some(b) => self.owned_state.views.insert((e, b), (res, height)),
            };
            if let Some(k) = keyed {
                self.owned_state.keyed.insert(e, k);
            }
        } else if self.aborts != aborts
            && self.cycle_aborts == cycle_aborts
            && self.node_aborts == node_aborts
        {
            if is_ns && entry_depth == 0 && res == KeyRes::None(Some(TOO_DEEP)) {
                self.depth_aborted_ns.insert((e, view), filter);
            } else {
                self.key_abort_memo.insert((e, view, entry_depth), (res, filter));
            }
        }
    }

    /// A pure abort of `e`'s key in `view` that may be served here
    /// (`pure.rs`): at this depth, or for a namespace whose key aborted
    /// from depth 0, at any depth (`depth_aborted_ns`). After the
    /// in-progress check, as the cold walk makes it first.
    fn key_abort_hit(&mut self, e: DeclId, view: Option<bool>, is_ns: bool) -> Option<KeyRes> {
        let (k, f, limit) = if let Some(f) = self.depth_aborted_ns.get(&(e, view)).filter(|_| is_ns)
        {
            (KeyRes::None(Some(TOO_DEEP)), f, crate::walk::DEPTH_LIMIT + 1)
        } else {
            let (k, f) = self.key_abort_memo.get(&(e, view, self.depth))?;
            (*k, f, crate::walk::DEPTH_LIMIT)
        };
        // For `depth_aborted_ns` the check never fails as far as is known
        // (a namespace's key checks the namespaces around it, and none of
        // their keys asks for a namespace inside), but it is one rule for
        // every abort hit (`pure.rs`).
        if !self.pure_serves(f) {
            return None;
        }
        let f = f.clone();
        self.pure_hit(&f);
        self.aborts += 1;
        self.max_depth = self.max_depth.max(limit);
        Some(k)
    }

    fn key_in(&mut self, d: DeclId, view: Option<bool>) -> KeyRes {
        // Numbering an owner reads no key (`local.rs`).
        if crate::local::numbering_mode(self) {
            return KeyRes::None(Some(crate::local::IN_NUMBERING));
        }
        let e = self.entity(d);
        let is_ns = self.ast.decls.get(e).kind() == DeclKind::Namespace;
        // WP-144 amendment 2: in probe writing, a namespace is always
        // keyed in its dependency view (never its own view or `ns_table`).
        if self.probe > 0 && view.is_none() && is_ns {
            return self.key_in(e, Some(false));
        }
        let (hit, already_memoised) = self.lookup_key_memo(e, view, is_ns);
        if let Some(k) = hit {
            return k;
        }
        if self.keys_in_progress.check(e) {
            // What is computed above this point depends on the path that
            // reached the cycle: not memoised, as for a depth abort.
            self.aborts += 1;
            self.cycle_aborts += 1;
            return KeyRes::None(Some(KEY_CYCLE));
        }
        if let Some(k) = self.key_abort_hit(e, view, is_ns) {
            return k;
        }
        // WP-144: resolve `entity_view(e)` before marking `e` in
        // `keys_in_progress`, inside the key's height window (WP-208 SF1).
        let (aborts, cycle_aborts, node_aborts) =
            (self.aborts, self.cycle_aborts, self.node_aborts);
        let h_mark = self.start_height();
        let mark = self.pure_start();
        let view_cause = if view.is_none() && !self.rules.is_empty() && self.has_existing() {
            let (_, c) = self.entity_view_res(e);
            c.or_else(|| self.existing_state.probe_causes.get(&e).copied())
        } else {
            None
        };
        // A memoised key walked again (its height does not fit) keeps
        // every side channel on: its traces are of a greater rank than the
        // clean computation's, which they cannot replace (`rule_use.rs`),
        // and what it records for the lists of ownership is what the clean
        // computation recorded (WP-208 fix round 2, MF-B; fix round 1 put
        // them aside, and then an abort memo stored in such a walk did not
        // stand for the traces it skips).
        if !self.enter() {
            let _ = self.finish_height(h_mark);
            let _ = self.pure_end(mark, false);
            crate::rule_use::forget(self, e, view, crate::rule_use::rank(false, h_mark.1));
            return KeyRes::None(Some(TOO_DEEP));
        }
        let rooted = self.local.self_rooted;
        self.keys_in_progress.insert(e);
        let saved = self.take_unit();
        let types = self.take_types();
        self.in_key += 1;
        let computed = self.compute_key_in(self.representative(e), view);
        self.in_key -= 1;
        self.restore_types(types);
        self.unit = saved;
        let mut keyed = None;
        let rank = crate::rule_use::rank(self.aborts == aborts, h_mark.1);
        let res = match computed {
            Ok((key, cause)) => {
                let cause = merge(cause, view_cause);
                let kind = key.kind;
                let (key, rec) = self.apply_key_rules(e, view, key, rank, cause.is_none());
                keyed = rec;
                let id = self.key_id(&key);
                KeyRes::Key { id, kind, cause }
            }
            Err(cause) => {
                crate::rule_use::forget(self, e, view, rank);
                KeyRes::None(cause)
            }
        };
        self.keys_in_progress.remove(e);
        self.leave();
        let height = self.finish_height(h_mark);
        let filter = self.pure_end(mark, self.aborts == aborts);
        self.store_key_memo(
            (e, view),
            (is_ns, already_memoised),
            (h_mark.1, height),
            (res, filter),
            keyed,
            (aborts, cycle_aborts, node_aborts, rooted),
        );
        res
    }

    /// Maps a computed key under the rule table and records rule-use (at
    /// `rank`, `rule_use::rank`) and ownership-list metadata for
    /// [`Walk::key_in`].
    fn apply_key_rules(
        &mut self,
        e: DeclId,
        view: Option<bool>,
        key: Key,
        rank: u32,
        keyed: bool,
    ) -> (Key, Option<(bool, Key)>) {
        // The lists of ownership (WP-146) read the key before the
        // table and the ownership it was formed under.
        let before = (view.is_none() && self.owned_state.record_parents).then(|| key.clone());
        // An entity's own key is counted for rule use (WP-069),
        // a dependency entity's unmapped (WP-110 rule 1); a
        // namespace's key in a member's view is no entity's, but
        // in the owned view it is a level of the chain a namespace
        // rule's counts climb (WP-111).
        // `rule_applies(e, None)` adds no `key/cycle` of its own
        // (the one `follow_patterns` avoids by taking its view):
        // the same question was asked for `view_cause` above,
        // before `e` entered `keys_in_progress`, and has returned
        // (memoised, or not, with its cause in `view_cause`). This
        // `key_in(e, None)` is reached from inside `existing_res(e)`
        // only through `probe_u(e)`, which puts `e` in
        // `keys_in_progress` first, so the call returns `key/cycle`
        // before this point, or through a key that names `e` (an
        // instantiating template's, `existing_res`'s S1 branch):
        // a real cycle of the definitions, already a cause in
        // `view_cause`, which fails closed. The rest of
        // `existing_res` reads no key of `e` (`key_namespace`,
        // `candidate_namespace`, `key_kind_of`, `is_program_wide`
        // are structural; `listed_res` keys namespaces only).
        match view {
            None if self.rule_applies(e, None) => {
                (crate::rule_use::map(self, e, key, rank, keyed), before.map(|k| (true, k)))
            }
            None => {
                (crate::rule_use::unmapped(self, e, key, rank, keyed), before.map(|k| (false, k)))
            }
            Some(true) => (crate::rule_use::in_owned_view(self, e, key, rank), None),
            Some(false) => {
                let mapped = self.map_key(e, view, key);
                crate::rule_use::in_dep_view(self, e, &mapped, rank);
                (mapped, None)
            }
        }
    }

    /// The key of namespace `d` in the view `view` (`true`: owned), as a
    /// member of that ownership keys it (`namespace_parent`): the key of
    /// its unit in that view (`units::view_units`, WP-140).
    pub(crate) fn view_key(&mut self, d: DeclId, view: bool) -> KeyRes {
        self.key_in(d, Some(view))
    }

    /// [`Walk::compute_key`] of namespace `e` in the view `view`, for
    /// `records` to check a view unit's key against its id.
    pub(crate) fn compute_view_key(
        &mut self,
        e: DeclId,
        view: bool,
    ) -> Result<(Key, Option<Cause>), Option<Cause>> {
        self.compute_key_in(e, Some(view))
    }

    /// `key` of `d`'s entity under the rules if one may apply to it
    /// (rule 1: the entity is owned, or `view` says so), else as it is.
    /// Every place that applies the rules to an entity's key calls this.
    pub(crate) fn map_key(&mut self, d: DeclId, view: Option<bool>, key: Key) -> Key {
        if self.rule_applies(d, view) {
            self.map_rule(key)
        } else {
            // No test kills this note's removal (WP-180 fix round 4, SF-D4):
            // every key that reaches it before the decision is, in the
            // suites, also an entity's own key that `rule_use::unmapped`
            // notes. That is not a proof (a namespace's dependency-view key
            // can differ from its own key where an ancestor is mapped), so
            // it stays: a redundant note costs nothing, a missing one drops
            // the pending causes.
            self.note_key(&key);
            key
        }
    }

    /// The bytes of the mapped key of `d`'s entity, which `canonical_decl`
    /// orders by (WP-032 rule 3); `None` when it has no key. Not memoised:
    /// it is asked for once per declaration of an entity declared only by
    /// instantiations.
    pub(crate) fn key_bytes(&mut self, d: DeclId) -> Option<Vec<u8>> {
        let (e, key) = self.own_key(d)?;
        Some(self.map_key(e, None, key).to_bytes())
    }

    /// `d`'s entity and its key before any rule maps it; `None` when it has
    /// no key. Not memoised, as [`Walk::key_bytes`].
    pub(crate) fn own_key(&mut self, d: DeclId) -> Option<(DeclId, Key)> {
        if !matches!(self.key(d), KeyRes::Key { .. }) {
            return None;
        }
        let e = self.entity(d);
        if !self.enter() {
            return None;
        }
        let (saved, bytes) = (self.take_unit(), self.bytes);
        let types = self.take_types();
        self.in_key += 1;
        let computed = self.compute_key(self.representative(e));
        self.in_key -= 1;
        self.restore_types(types);
        self.unit = saved;
        self.bytes = bytes;
        self.leave();
        computed.ok().map(|(key, _)| (e, key))
    }

    /// `key`: the mapped `KeyId` as a `digest` (digest-kinds §1.3).
    #[allow(dead_code, reason = "the interface of an area that lands later (lib.rs)")]
    pub(crate) fn write_key(&mut self, s: &mut Stream, d: DeclId) {
        match self.key(d) {
            KeyRes::Key { id, cause, .. } => {
                s.digest(&id).absorb(cause);
            }
            KeyRes::None(cause) => {
                s.digest(&Digest([0; 32]));
                s.indeterminate(cause.unwrap_or(Cause::Unaccounted("key/none")));
            }
        }
    }

    /// `name`: a declaration's name as the `Name` of digest-kinds §3.2.
    #[allow(dead_code, reason = "the interface of an area that lands later (lib.rs)")]
    pub(crate) fn write_name(&mut self, s: &mut Stream, d: DeclId) {
        match self.plain_name(d) {
            Ok(Some((name, cause))) => {
                s.name(&name).absorb(cause);
            }
            Ok(None) | Err(_) => {
                s.name(&Name::Anonymous).indeterminate(BAD_NAME);
            }
        }
    }

    /// `sym`: a symbol's spelling.
    pub(crate) fn write_sym(
        &mut self,
        s: &mut Stream,
        sym: slip_kiln::kiln::source::symbol::Symbol,
    ) {
        s.bytes(self.ast.symbols().as_str(sym).as_bytes());
    }

    /// The key of entity `e` before mapping, with the cause its
    /// discriminator carries; `Err` when it has none.
    pub(crate) fn compute_key(&mut self, e: DeclId) -> Result<(Key, Option<Cause>), Option<Cause>> {
        self.compute_key_in(e, None)
    }

    /// [`Walk::compute_key`], with the parent of a namespace taken in
    /// `view` (see [`Walk::key_in`]).
    pub(crate) fn compute_key_in(
        &mut self,
        e: DeclId,
        view: Option<bool>,
    ) -> Result<(Key, Option<Cause>), Option<Cause>> {
        self.compute_key_tracked(e, view).map(|(key, cause, _)| (key, cause))
    }

    /// [`Walk::compute_key_in`], also reporting whether a rule changed the
    /// returned key's `name` along `e`'s pattern, template, or binding path
    /// (`spec/digest.md` §3.4).
    fn compute_key_tracked(
        &mut self,
        e: DeclId,
        view: Option<bool>,
    ) -> Result<(Key, Option<Cause>, bool), Option<Cause>> {
        // A key names one entity of the parse: a name-derived value in it
        // (a `std::source_location` template argument) is its bytes, or
        // two specializations would have one key (digest §9).
        self.by_value += 1;
        let r = self.compute_key_by_value(e, view);
        self.by_value -= 1;
        r
    }

    /// [`Walk::compute_key_tracked`], with [`Walk::by_value`] raised.
    fn compute_key_by_value(
        &mut self,
        e: DeclId,
        view: Option<bool>,
    ) -> Result<(Key, Option<Cause>, bool), Option<Cause>> {
        let ast = self.ast;
        let n = ast.decls.get(e);
        let kind_info = info(n.kind());
        // A table with a rule `spec/verify.md` §2.1 refuses keys nothing
        // (`RuleTable::refused`): every unit is indeterminate under it.
        if self.rules.refused().is_some()
            && matches!(kind_info.role, Role::Entity(_) | Role::Content(_))
        {
            return Err(Some(REFUSED_TABLE));
        }
        match ast.templ_link(e).get() {
            Some((TemplLinkKind::Specialization, _)) => {
                if let Some((_, si)) = ast.spec_info(e) {
                    let (template, args) = (si.template, si.args);
                    return self.spec_key(template, None, args);
                }
            }
            Some((TemplLinkKind::PartialSpecialization, _)) => {
                if let Some((_, pi)) = ast.partial_spec_info(e) {
                    let (template, params, args) = (pi.template, pi.params, pi.args);
                    return self.spec_key(template, Some(params), args);
                }
            }
            Some((TemplLinkKind::Pattern | TemplLinkKind::MemberOfSpecialization, _)) | None => {}
        }
        let kind = match kind_info.role {
            Role::Entity(kind) => kind,
            Role::Content(kind) => {
                let (parent, parent_cause) = self.parent_in(e, view)?;
                // The canonical stream alone can merge two assertions
                // whose written operands name different entities. Keep
                // one operand key per owner, including for exact repeats.
                let content = self.content_parts(e);
                let h = if let Some(op) = content.operands {
                    let mut s = Stream::new();
                    s.digest(&content.unit.digest).absorb(content.unit.cause);
                    s.digest(&op.digest).absorb(op.cause);
                    self.hashed(s.finish("slip.content-operands.v1"))
                } else {
                    content.unit
                };
                let key = Key { kind, parent, name: Name::Content, disc: Some(h.digest) };
                return Ok((key, merge(parent_cause, h.cause), false));
            }
            Role::Unsupported(what) => return Err(Some(Cause::Unsupported(what))),
            Role::Nothing | Role::Transparent | Role::Root | Role::Local | Role::InParent => {
                return Err(None);
            }
        };
        let decomposition = kind == KeyKind::Variable && ast.decls.is_decomposition(e);
        let kind = if decomposition { KeyKind::Decomposition } else { kind };
        let (parent, parent_cause) = self.parent_in(e, view)?;
        let mut cause;
        let (name, name_changed) = if decomposition {
            let first =
                ast.decls.decomp_bindings(e).and_then(|l| ast.lists.iter::<DeclId>(l).next());
            match first.map(|b| (b, self.plain_name(b))) {
                // The first binding's name as the rules map it (`spec/digest.md`
                // §3.4, WP-103): a rule that renames the binding renames the
                // decomposition with it.
                Some((b, Ok(Some((name, c))))) => {
                    cause = c;
                    match self.pattern_mapped_name(b) {
                        Some((mapped, true)) => (mapped, true),
                        _ => (name, false),
                    }
                }
                Some((_, Ok(None) | Err(_))) | None => return Err(Some(BAD_NAME)),
            }
        } else {
            let (name, c) = self.entity_name(e)?;
            cause = c;
            (name, false)
        };
        if let Err(what) = name.validate() {
            return Err(Some(Cause::Unaccounted(what)));
        }
        cause = merge(cause, parent_cause);
        let disc = self.disc(e, kind, parent == Parent::CLinkage);
        let disc = match disc {
            Some(h) => {
                cause = merge(cause, h.1);
                Some(h.0)
            }
            None => None,
        };
        let key = Key { kind, parent, name, disc };
        if !decomposition && !self.rules.is_empty() && follows_pattern(&key.name) {
            let patterns = self.instantiated_patterns(e);
            if !patterns.is_empty() {
                return self.follow_patterns(e, &patterns, key, cause, view);
            }
        }
        Ok((key, cause, name_changed))
    }

    /// The members of patterns that `e`'s entity was instantiated from,
    /// through Kiln's member link or its sparse map (`instantiated_from`),
    /// as entities, each once: `e` is a member of a specialisation, or of
    /// an instantiated member template. Every declaration of the entity's
    /// chain is asked, not the representative only: a friend defined in a
    /// class template and declared again at namespace scope has the
    /// namespace-scope declaration as its representative, which no
    /// instantiation made (WP-103 round 3). A friend pattern with no
    /// definition (a friend declaration of a function defined elsewhere)
    /// is not followed: the function it names is defined by its own declaration,
    /// and a rule renames it directly
    /// (`kinds/function-first-declared-as-friend`). A specialisation's own
    /// link is `spec_key`'s.
    fn instantiated_patterns(&self, e: DeclId) -> Vec<DeclId> {
        let ast = self.ast;
        let own = self.entity(e);
        let mut out: Vec<DeclId> = Vec::new();
        for d in self.chain(own) {
            let from = match ast.templ_link(d).get() {
                Some((TemplLinkKind::Specialization | TemplLinkKind::PartialSpecialization, _)) => {
                    None
                }
                Some((TemplLinkKind::Pattern | TemplLinkKind::MemberOfSpecialization, _))
                | None => ast.instantiated_from(d),
            };
            if let Some(p) = from.map(|p| self.entity(p)).filter(|&p| p != own)
                && (ast.decls.get(p).misc().friend() == FriendKind::None
                    || ast.definition(p).is_some())
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
        out
    }

    /// The key of a member instantiated from `patterns` (`spec/digest.md`
    /// §3.4, WP-103): its name is the pattern member's as the rules map it,
    /// through the whole chain of patterns, so that a rule on a member of a
    /// class template reaches the members of its instantiations. Two
    /// patterns (a function befriended, and defined or declared, by two
    /// class templates, each with a definition, are not one program: one
    /// definition is the rule) whose mapped names differ leave no name to take:
    /// the key is indeterminate (`key/patterns-disagree`). A rule that
    /// matches the member's plain key is accepted only when it produces
    /// exactly the followed key (it says what the pattern says: WP-119
    /// item 1); then the plain key is returned, for the caller's one
    /// mapping to give the followed key through that rule. Any other rule
    /// on the plain key, and a rule on the followed key when none matches
    /// the plain key, is not one the source can carry out (an
    /// instantiation's member is renamed only by renaming the pattern's):
    /// the key is indeterminate (`key/rule-on-instantiated-member`).
    ///
    /// Under ownership (WP-110) the name is the pattern's as its own
    /// ownership maps it (`pattern_mapped_name`), and the check of a rule on the
    /// member is made only for an owned member: a rule matches no
    /// dependency entity (rule 1).
    ///
    /// Whether a rule may apply to `e` is asked in `view`, the view
    /// `e`'s key is being formed in (`compute_key_in`): `Some(false)` in
    /// the probe `U(e)` (`Walk::probe_u`), where no rule applies to `e`'s
    /// own key. Asking `e`'s own view there instead would ask whether `e`
    /// is existing while its probe is computing the answer (`existing_res`
    /// → `probe_u` → here → `rule_applies(e, None)` → `existing_res(e)`,
    /// a `key/cycle`): a friend defined in a class template and declared
    /// again at namespace scope was then never existing
    /// (`rules/existing/hidden-friend-redeclared-{after,before}`).
    fn follow_patterns(
        &mut self,
        e: DeclId,
        patterns: &[DeclId],
        key: Key,
        cause: Option<Cause>,
        view: Option<bool>,
    ) -> Result<(Key, Option<Cause>, bool), Option<Cause>> {
        let mut name: Option<Name> = None;
        let mut any_changed = false;
        for &p in patterns {
            let Some((p_name, p_changed)) = self.pattern_mapped_name(p) else { continue };
            // Replace the instance's own name only where a rule actually
            // changed the name along the pattern path (`spec/digest.md` §3.4).
            // When no rule changed the pattern's name, keep the instance's own
            // name so a pattern whose unmapped name legitimately differs from
            // its instantiation's (e.g. a dependent inheriting-constructor
            // `using` declaration) never drifts under an unrelated rule table.
            let eff = if p_changed {
                any_changed = true;
                p_name
            } else {
                key.name.clone()
            };
            match &name {
                Some(prev) if *prev != eff => return Err(Some(PATTERNS_DISAGREE)),
                Some(_) => {}
                None => name = Some(eff),
            }
        }
        let Some(name) = name else {
            return Ok((key, cause, false));
        };
        let followed = Key { name, ..key.clone() };
        if !self.rule_applies(e, view) {
            return Ok((followed, cause, any_changed));
        }
        match self.map_rule_traced(key.clone()) {
            // A rule on the plain key that gives exactly the followed key
            // (parent, kind, name and discriminator: a rule keeps kind and
            // discriminator, so parent and name) says what the pattern says
            // (WP-119 item 1). The plain key is returned: the one mapping
            // the caller applies (`Walk::key_in`, `pattern_mapped_name`,
            // `key_bytes`) gives the followed key through that rule, which
            // counts the member in its `via` (`spec/verify.md` §9.1), and a
            // rule on the followed key is not applied after it (a table maps a
            // key once, `spec/verify.md` §2.1: the swap of item 2).
            (mapped, Some(_)) if mapped == followed => Ok((key, cause, any_changed)),
            // Any other rule on the plain key: another name, or the
            // pattern's name under another parent.
            (_, Some(_)) => Err(Some(RULE_ON_INSTANTIATED_MEMBER)),
            // No rule on the plain key: a rule on the followed key alone is
            // a second step after the pattern's, which no source can carry
            // out apart from the pattern (WP-119 item 2).
            (_, None) if self.map_rule_traced(followed.clone()).1.is_some() => {
                Err(Some(RULE_ON_INSTANTIATED_MEMBER))
            }
            (_, None) => Ok((followed, cause, any_changed)),
        }
    }

    /// The key of a specialisation (`params` absent) or of a partial
    /// specialisation of `template`.
    fn spec_key(
        &mut self,
        template: DeclId,
        params: Option<slip_kiln::kiln::ast::TemplateParamListId>,
        args: slip_kiln::kiln::ast::ArgListId,
    ) -> Result<(Key, Option<Cause>, bool), Option<Cause>> {
        let (parent, template_cause) = match self.key(template) {
            KeyRes::Key { id, cause, .. } => (Parent::Unit(id), cause),
            KeyRes::None(c) => return Err(Some(c.unwrap_or(BAD_PARENT))),
        };
        let (name, mut cause) = self.entity_name(self.entity(template))?;
        // The name is the template's as the rules map it, as the parent
        // is (`spec/digest.md` §3.4, WP-103): a rule that renames a
        // template renames its specialisations with it. Replace only where a
        // rule actually changed the template's name.
        let (name, name_changed) = match self.pattern_mapped_name(template) {
            Some((mapped, true)) => (mapped, true),
            _ => (name, false),
        };
        cause = merge(cause, template_cause);
        let mut s = Stream::new();
        let kind = if let Some(p) = params {
            crate::templ::template_head(self, &mut s, p);
            KeyKind::PartialSpecialisation
        } else {
            KeyKind::Specialisation
        };
        self.write_args(&mut s, args);
        let h = s.finish(DISC_TAG);
        let h = self.hashed(h);
        cause = merge(cause, h.cause);
        Ok((Key { kind, parent, name, disc: Some(h.digest) }, cause, name_changed))
    }

    /// The name of `d`'s entity in its mapped key, paired with whether a rule
    /// actually changed that name directly on `d` or along `d`'s
    /// pattern/template/binding chain (`spec/digest.md` §3.4): `None` under
    /// an empty table or where the key cannot be formed (the caller has the
    /// error already). Mapped as the entity's own key is (`map_key`): a
    /// dependency entity's name is its plain name (`changed == false`).
    fn pattern_mapped_name(&mut self, d: DeclId) -> Option<(Name, bool)> {
        if self.rules.is_empty() {
            return None;
        }
        let e = self.entity(d);
        let (key, _, followed_changed) =
            self.compute_key_tracked(self.representative(e), None).ok()?;
        let before_name = key.name.clone();
        let mapped = self.map_key(e, None, key);
        let direct_changed = mapped.name != before_name;
        Some((mapped.name, followed_changed || direct_changed))
    }

    /// The parent of entity `e` (`spec/digest.md` §3), with the cause its
    /// key carries: `Err` for a local entity, whose key is `local(n)` and
    /// needs the statement walk.
    ///
    /// An enclosing namespace is keyed in `view` (`None`: in `e`'s own;
    /// rule 2, [`Walk::namespace_parent`]).
    pub(crate) fn parent_in(
        &mut self,
        e: DeclId,
        view: Option<bool>,
    ) -> Result<(Parent, Option<Cause>), Option<Cause>> {
        match self.parent_scope(e) {
            Scope::Builtin => Ok((Parent::Builtin, None)),
            Scope::Local => crate::local::local_parent(self, e),
            Scope::Unit(x) => self.unit_parent(x),
            Scope::CLinkage => Ok((Parent::CLinkage, None)),
            Scope::Root => Ok((Parent::Root, None)),
            Scope::Namespace(x) => self.namespace_parent(x, e, view),
            Scope::Bad(c) => Err(Some(c)),
        }
    }

    /// The namespace entity `e` is keyed directly under (its parent in
    /// `parent_in` is that namespace, `namespace_parent`), from the same
    /// climb; `None` for an entity whose parent is anything else (a class,
    /// `root`, `c_linkage`, a template for a specialisation, an owner for
    /// a local entity). Structural: no key is computed (WP-141, the
    /// namespaces that hold something, `ns_refs.rs`).
    pub(crate) fn key_namespace(&self, e: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        let r = self.representative(e);
        match ast.templ_link(r).get() {
            Some((TemplLinkKind::Specialization, _)) if ast.spec_info(r).is_some() => {
                return None;
            }
            Some((TemplLinkKind::PartialSpecialization, _))
                if ast.partial_spec_info(r).is_some() =>
            {
                return None;
            }
            Some(_) | None => {}
        }
        match info(ast.decls.get(r).kind()).role {
            Role::Entity(_) | Role::Content(_) => {}
            Role::Unsupported(_)
            | Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Local
            | Role::InParent => return None,
        }
        match self.parent_scope(r) {
            Scope::Namespace(x) => Some(self.entity(x)),
            Scope::Builtin
            | Scope::Local
            | Scope::Unit(_)
            | Scope::CLinkage
            | Scope::Root
            | Scope::Bad(_) => None,
        }
    }

    /// Whether every declaration in `e`'s chain was made by instantiation
    /// (`templ::made_by_instantiation`): e.g. an instantiated hidden friend of
    /// a class template that has no declaration written outside an
    /// instantiation.
    pub(crate) fn all_instantiated(&self, e: DeclId) -> bool {
        let chain = self.chain(e);
        !chain.is_empty() && chain.iter().all(|&d| crate::templ::made_by_instantiation(self, d))
    }

    /// The namespace entity `e` is keyed directly under as an individual
    /// `existing` / owned-list candidate (WP-144, WP-172):
    /// [`Self::key_namespace`], excluding entities whose declarations are all
    /// made by instantiation (such as instantiated hidden friends of class
    /// templates, which no declaration in source names).
    pub(crate) fn candidate_namespace(&self, e: DeclId) -> Option<DeclId> {
        let ns = self.key_namespace(e)?;
        if self.all_instantiated(e) {
            return None;
        }
        Some(ns)
    }

    /// The class or class template whose instantiation made declaration
    /// `d` (`templ::made_by_instantiation`), for `existing_res`'s
    /// all-instantiated entities (WP-172 S1): from `d`'s lexical context
    /// (a friend Kiln declares in an instantiated class has the namespace
    /// as its semantic context), out of each class specialisation to its
    /// template and out of each class to the class around it, the first
    /// that is keyed directly under a namespace (`key_namespace`): `S` for
    /// a friend of `S<int>`, `Outer` for one of `Outer<int>::Inner` or of
    /// `Outer<int>::Inner<long>`, `C` for one of `C::N<int>`. Its members
    /// are keyed under its key at any depth, so a rule reaches them only
    /// through it, and the friend is a member of the namespace it is in
    /// ([namespace.memdef]/3). `None` (the caller fails closed) when no
    /// class specialisation is passed on the way, or a context that is no
    /// class (a function, a namespace) is reached first. Structural: no
    /// key is computed.
    pub(crate) fn instantiating_class(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        let mut c = ast.decls.lexical_ctx(d)?;
        let mut specialisation = false;
        for _ in 0..CTX_LIMIT {
            let kind = ast.decls.get(c).kind();
            if !matches!(
                kind,
                DeclKind::CXXRecord
                    | DeclKind::ClassTemplateSpecialization
                    | DeclKind::ClassTemplate
            ) {
                return None;
            }
            if kind != DeclKind::ClassTemplate
                && let Some((_, si)) = ast.spec_info(c)
            {
                specialisation = true;
                c = si.template;
                continue;
            }
            let e = self.entity(c);
            if self.key_namespace(e).is_some() {
                return specialisation.then_some(e);
            }
            c = ast.decls.get(c).ctx()?;
        }
        None
    }

    /// The namespace view (`true`: mapped, `false`: unmapped) that entity
    /// `d`'s key-parent chain uses for its enclosing namespaces, with any
    /// probe-abort cause from deciding that view; `None` if the chain
    /// reaches `Root`, `Builtin`, `Local`, `Bad`, or a cycle without
    /// passing through a namespace-parented entity (`spec/digest.md` §3.4,
    /// WP-209).
    ///
    /// Climbs the same key-parent links as [`Walk::compute_key_by_value`]
    /// (specialisation / partial specialisation to its template;
    /// `Scope::Unit` to the enclosing unit entity) until it reaches an
    /// entity whose [`Walk::parent_scope`] is `Scope::Namespace(_)`: that
    /// anchor entity ([`Walk::key_anchor`]) is the one
    /// [`Walk::namespace_parent`] queries [`Walk::entity_view`] on. For an entity with C language linkage
    /// (`Scope::CLinkage`), uses §3.4's C-linkage membership view for
    /// declaration `d`: mapped iff `d` lies in an owned file and its
    /// semantic enclosing namespace is not listed whole.
    pub(crate) fn key_namespace_view(&mut self, d: DeclId) -> Option<(bool, Option<Cause>)> {
        let (cur, scope) = self.key_anchor(d)?;
        if matches!(scope, Scope::CLinkage) {
            let n = self.enclosing_namespace(d)?;
            return Some(self.c_linkage_ns_view(d, n));
        }
        let (view, cause) = self.entity_view_res(cur);
        let cause = cause.or_else(|| self.existing_state.probe_causes.get(&cur).copied());
        Some((view, cause))
    }

    /// The key of the entity directly in a namespace that `d`'s key hangs
    /// from: a specialisation's template, a member's class; `d`'s own for
    /// one that is there itself.
    pub(crate) fn home_key(&mut self, d: DeclId) -> Option<Digest> {
        let (home, _) = self.key_anchor(d)?;
        match self.key(home) {
            KeyRes::Key { id, .. } => Some(id),
            KeyRes::None(_) => None,
        }
    }

    /// The top of `d`'s key-parent chain below its namespace, with its
    /// scope: `Namespace` or `CLinkage`.
    fn key_anchor(&self, d: DeclId) -> Option<(DeclId, Scope)> {
        let ast = self.ast;
        let mut cur = self.entity(d);
        for _ in 0..CTX_LIMIT {
            let r = self.representative(cur);
            match ast.templ_link(r).get() {
                Some((TemplLinkKind::Specialization, _))
                    if let Some((_, si)) = ast.spec_info(r) =>
                {
                    let next = self.entity(si.template);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                    continue;
                }
                Some((TemplLinkKind::PartialSpecialization, _))
                    if let Some((_, pi)) = ast.partial_spec_info(r) =>
                {
                    let next = self.entity(pi.template);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                    continue;
                }
                Some(_) | None => {}
            }
            match self.parent_scope(r) {
                scope @ (Scope::Namespace(_) | Scope::CLinkage) => return Some((cur, scope)),
                Scope::Unit(p) => {
                    let next = self.entity(p);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                }
                Scope::Builtin | Scope::Local | Scope::Root | Scope::Bad(_) => {
                    return None;
                }
            }
        }
        None
    }

    /// What `parent_in` keys entity `e` under, before any key is
    /// computed: the climb of the contexts around it.
    fn parent_scope(&self, e: DeclId) -> Scope {
        let ast = self.ast;
        let n = ast.decls.get(e);
        if ast.decls.builtin_id(e).is_some() || n.kind() == DeclKind::BuiltinTemplate {
            return Scope::Builtin;
        }
        if ast.decls.record(e).is_some_and(|r| r.lambda.is_some()) {
            // A closure type: `local(n)` under its owner (digest §4.3).
            return Scope::Local;
        }
        if let Some(class) = self.friend_class(e) {
            return Scope::Unit(class);
        }
        let local_extern = self.is_local_extern(e);
        if self.keyed_c_linkage(e) {
            return Scope::CLinkage;
        }
        let mut c = n.ctx();
        let mut to_namespace = false;
        for _ in 0..CTX_LIMIT {
            let Some(x) = c else { return Scope::Root };
            let xn = ast.decls.get(x);
            let xi = info(xn.kind());
            if to_namespace {
                match xi.role {
                    Role::Root => return Scope::Root,
                    Role::Entity(KeyKind::Namespace) => return Scope::Namespace(x),
                    Role::Nothing
                    | Role::Transparent
                    | Role::Entity(_)
                    | Role::Content(_)
                    | Role::Local
                    | Role::InParent
                    | Role::Unsupported(_) => {
                        c = xn.ctx();
                        continue;
                    }
                }
            }
            if xi.local_scope || ast.decls.record(x).is_some_and(|r| r.lambda.is_some()) {
                if local_extern {
                    to_namespace = true;
                    c = xn.ctx();
                    continue;
                }
                // A member of a closure type is keyed under it; a local
                // class or enumeration under its owner; any other local
                // entity has no key (digest §4.3).
                if ast.decls.record(x).is_some_and(|r| r.lambda.is_some()) {
                    return Scope::Unit(x);
                }
                if crate::local::is_local_type(self, e) {
                    return Scope::Local;
                }
                return Scope::Bad(LOCAL_ENTITY);
            }
            match xi.role {
                Role::Root => return Scope::Root,
                Role::Transparent => c = xn.ctx(),
                Role::Entity(KeyKind::Namespace) => return Scope::Namespace(x),
                Role::Entity(
                    KeyKind::Class
                    | KeyKind::Enumeration
                    | KeyKind::Specialisation
                    | KeyKind::PartialSpecialisation
                    | KeyKind::ClassTemplate,
                ) => return Scope::Unit(x),
                Role::Entity(_)
                | Role::Nothing
                | Role::Content(_)
                | Role::Local
                | Role::InParent
                | Role::Unsupported(_) => return Scope::Bad(BAD_PARENT),
            }
        }
        Scope::Bad(BAD_PARENT)
    }

    /// The class a friend function or function template `e` is keyed in,
    /// though its semantic context is a namespace (WP-032 rule 3):
    ///
    /// - one declared by an instantiation outside its class that is
    ///   member-like ([temp.friend]/9): the class specialisation
    ///   `TemplateTables` `member_like_friend` names, or, for a
    ///   non-template friend with a requires-clause, the class
    ///   specialisation that declares it (Kiln's mangler,
    ///   `kiln_abi::mangle::constrained_friend_class`);
    /// - one every declaration of which is in a templated class, where
    ///   Kiln makes it an entity of its own that redeclares nothing
    ///   (`kiln_sema/src/decl.rs:5465`): that class
    ///   (`spec/landed/digest/WP-032.md`).
    ///
    /// Likewise a friend class template whose declarations are all in
    /// templated classes. WP-5134 supplies the namespace chain for a
    /// linked pattern friend through [`crate::query::entity`].
    ///
    /// `None` for any other declaration, which keeps its namespace. The
    /// first two rules are Kiln's, read here by hand (ledger row 58).
    pub(crate) fn friend_class(&self, e: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        let n = ast.decls.get(e);
        let kind = n.kind();
        let function = info(kind).function;
        let class_template = kind == DeclKind::ClassTemplate;
        if !(function || kind == DeclKind::FunctionTemplate || class_template) {
            return None;
        }
        if n.misc().friend() == FriendKind::None {
            return None;
        }
        let lex = ast.decls.lexical_ctx(e)?;
        if n.ctx() == Some(lex) || ast.decls.record(lex).is_none() {
            return None;
        }
        if crate::units::instantiated_outside_class(self, e) {
            if class_template {
                return None;
            }
            if let Some(&class) = ast.templates.member_like_friend.get(e) {
                return Some(class);
            }
            let constrained = function
                && ast.templates.trailing_requires.contains(e)
                && crate::units::outside_only(self, e);
            return constrained.then_some(lex);
        }
        let in_pattern = self.redecls(e).iter().all(|&d| {
            ast.decls.get(d).ctx() != ast.decls.lexical_ctx(d)
                && self.in_templated_class(ast.decls.lexical_ctx(d))
        });
        in_pattern.then_some(lex)
    }

    /// `c` or a context lexically around it is a templated class: a class
    /// template's pattern or a partial specialisation (Kiln's
    /// `Sema::in_templated_class`), searched up to the nearest namespace.
    fn in_templated_class(&self, mut c: Option<DeclId>) -> bool {
        let ast = self.ast;
        for _ in 0..CTX_LIMIT {
            let Some(x) = c else { return false };
            let kind = ast.decls.get(x).kind();
            if kind == DeclKind::ClassTemplatePartialSpecialization
                || (kind == DeclKind::CXXRecord
                    && (ast.described_template(x).is_some() || ast.partial_spec_info(x).is_some()))
            {
                return true;
            }
            if kind == DeclKind::TranslationUnit || kind == DeclKind::Namespace {
                return false;
            }
            c = ast.decls.lexical_ctx(x);
        }
        false
    }

    /// The parent of `member` that is the namespace `ns`, keyed from the
    /// member's point of view (rule 2 of `spec/verify.md` §2.1): with the
    /// rules along the chain of namespaces if the member is owned, with
    /// none if it is a dependency entity, whoever else opens them. The
    /// namespace's own key when the views agree (the namespace's own unit
    /// is a member of the namespace around it like any other entity), so
    /// that every member of one ownership has one parent key. `view` is
    /// the view already chosen when `member` is itself a namespace keyed
    /// in one. Under no rule, the namespace's key.
    fn namespace_parent(
        &mut self,
        ns: DeclId,
        member: DeclId,
        view: Option<bool>,
    ) -> Result<(Parent, Option<Cause>), Option<Cause>> {
        if self.rules.is_empty() {
            return self.unit_parent(ns);
        }
        let b = match view {
            Some(b) => b,
            None => self.entity_view(member),
        };
        if self.probe > 0 {
            // Amendment 2: no probe reads `ns_table` or a namespace's own
            // key; a parent namespace is keyed in the member's view
            // directly.
            return match self.key_in(ns, Some(b)) {
                KeyRes::Key { id, cause, .. } => Ok((Parent::Unit(id), cause)),
                KeyRes::None(c) => Err(Some(c.unwrap_or(BAD_PARENT))),
            };
        }
        // The chain a namespace rule's counts climb (WP-111, WP-144):
        // owned-view parents for mapped entities (`b`), and dependency-view
        // parents for unmapped members that still count (existing entities,
        // `only_by_inclusion` entities, and namespaces along their chain).
        if b {
            let (e, n) = (self.entity(member), self.entity(ns));
            crate::rule_use::namespace_parent(self, e, n);
        } else if self.rule_use.is_some() {
            let e = self.entity(member);
            if self.ast.decls.get(e).kind() == DeclKind::Namespace
                || self.owned(e)
                || self.only_by_inclusion(e)
            {
                let n = self.entity(ns);
                crate::rule_use::dep_namespace_parent(self, e, n);
            }
        }
        // The chain `own_lists.rs` climbs (WP-146). What a namespace holds
        // in a view is `Walk::ns_holds`, from the declarations (WP-141).
        if self.owned_state.record_parents {
            let (n, m) = (self.entity(ns), self.entity(member));
            self.owned_state.ns_parents.insert(m, n);
        }
        let res = if b == self.ns_own_view(ns) { self.key(ns) } else { self.key_in(ns, Some(b)) };
        match res {
            KeyRes::Key { id, cause, .. } => Ok((Parent::Unit(id), cause)),
            KeyRes::None(c) => Err(Some(c.unwrap_or(BAD_PARENT))),
        }
    }

    fn unit_parent(&mut self, x: DeclId) -> Result<(Parent, Option<Cause>), Option<Cause>> {
        match self.key(x) {
            KeyRes::Key { id, cause, .. } => Ok((Parent::Unit(id), cause)),
            KeyRes::None(c) => Err(Some(c.unwrap_or(BAD_PARENT))),
        }
    }

    /// Whether entity `e`, a function or variable, has C language linkage
    /// (digest-kinds §5.2, [dcl.link]/1): Kiln's `Ast::language_linkage`
    /// is `C`. Kiln decides it (a class member never; internal linkage,
    /// a `const` array or an unnamed namespace included, takes it away;
    /// a friend declared in a class inside `extern "C"`, a block-scope
    /// declaration in a function inside one, and a declaration first made
    /// in an `extern "C"` context inside an unnamed namespace have it, as
    /// in clang). The walk decides none of it itself (WP-219 T1, WP-230).
    pub(crate) fn in_c_linkage(&self, e: DeclId) -> bool {
        self.ast.language_linkage(e) == LanguageLinkage::C
    }

    /// Whether entity `e` is keyed under `Parent::c_linkage` (digest-kinds
    /// §5.2): its kind may be (`KindInfo::c_linkage`: `Function` or
    /// `Var`), it is not a structured-binding holder (Kiln's
    /// `DeclArena::is_decomposition`), and Kiln gives it C language
    /// linkage ([`Walk::in_c_linkage`]). A holder in an `extern "C"`
    /// context has C language linkage ([dcl.link]/5), but its name is
    /// unique ([dcl.struct.bind]/1), and declarations with C language
    /// linkage are one entity only when they have the same name
    /// ([dcl.link]/7): two holders are never one entity, so a holder is
    /// keyed under its namespace like any other (GCC and Kiln emit
    /// `_ZN1ADC1p1qEE` and `_ZN1BDC1p1qEE`; clang 19's single
    /// `_ZDC1p1qE` is a clang wrong-code bug). The key's parent, the
    /// namespace-membership count, ownership and the C-linkage split all
    /// ask this, so they cannot disagree.
    pub(crate) fn keyed_c_linkage(&self, e: DeclId) -> bool {
        info(self.ast.decls.get(e).kind()).c_linkage
            && !self.ast.decls.is_decomposition(e)
            && self.in_c_linkage(e)
    }

    /// The innermost `LinkageSpec` that lexically encloses `d`, with its
    /// language (`ScopeData` `aux-lang`; `None` for a byte that is no
    /// `LinkageLang`, which the payload makes `Unaccounted`), through every
    /// enclosing class, function and namespace: the language a function's
    /// or variable's stream holds (digest-kinds §5.6). This reads the
    /// written specification; it decides no language linkage (that is
    /// [`Walk::in_c_linkage`]).
    pub(crate) fn linkage_spec(&self, d: DeclId) -> Option<(DeclId, Option<LinkageLang>)> {
        let ast = self.ast;
        let mut c = ast.decls.lexical_ctx(d);
        for _ in 0..CTX_LIMIT {
            let x = c?;
            let n = ast.decls.get(x);
            if info(n.kind()).role == Role::Root {
                return None;
            }
            if n.kind() == DeclKind::LinkageSpec {
                let lang = ast
                    .decls
                    .scope(x)
                    .and_then(slip_kiln::kiln::ast::decl::ScopeData::linkage_lang);
                return Some((x, lang));
            }
            c = ast.decls.lexical_ctx(x);
        }
        None
    }

    /// A named entity's name, or for one without a name the forms of
    /// digest §3.3 (`Err` when none applies).
    fn entity_name(&mut self, e: DeclId) -> Result<(Name, Option<Cause>), Option<Cause>> {
        // A local type is `local(n)`, whatever its name (digest §4.3).
        if crate::local::is_local_type(self, e) {
            return crate::local::type_number(self, e)
                .map(|n| (Name::Local(n), None))
                .map_err(Some);
        }
        if let Some(named) = self.plain_name(e).map_err(Some)? {
            return Ok(named);
        }
        let ast = self.ast;
        let kind = ast.decls.get(e).kind();
        match info(kind).role {
            Role::Entity(KeyKind::Namespace) => Ok((Name::Anonymous, None)),
            Role::Entity(KeyKind::Class | KeyKind::Enumeration) => self.unnamed_tag(e),
            Role::Entity(KeyKind::Field) => self.unnamed_field(e),
            Role::Entity(KeyKind::Variable) => self.unnamed_variable(e),
            Role::Entity(_)
            | Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Content(_)
            | Role::Local
            | Role::InParent
            | Role::Unsupported(_) => Err(Some(BAD_NAME)),
        }
    }

    /// The `Name` a declaration's own name is (digest-kinds §3.2); `None`
    /// for a declaration without one.
    pub(crate) fn plain_name(&mut self, d: DeclId) -> Result<Option<(Name, Option<Cause>)>, Cause> {
        let ast = self.ast;
        let name = ast.decls.get(d).name();
        Ok(Some(match ast.names.view(name) {
            DeclNameView::Empty => return Ok(None),
            DeclNameView::Identifier(sym) => {
                let text = ast.symbols().as_str(sym);
                if text.is_empty() {
                    return Ok(None);
                }
                (Name::Identifier(text.as_bytes().to_vec()), None)
            }
            DeclNameView::Operator(op) => {
                (Name::Operator(u64::from(overloaded_operator::row(&op).tag)), None)
            }
            DeclNameView::Constructor(_) => (Name::Constructor, None),
            DeclNameView::Destructor(_) => (Name::Destructor, None),
            DeclNameView::Conversion(q) => {
                let t = self.type_digest(q, false);
                (Name::Conversion(t.digest), t.cause)
            }
            DeclNameView::LiteralOperator(sym) => {
                (Name::LiteralOperator(ast.symbols().as_str(sym).as_bytes().to_vec()), None)
            }
            DeclNameView::DeductionGuide(_) => (Name::DeductionGuide, None),
        }))
    }

    /// An unnamed class or enumeration (digest §3.3): the typedef name
    /// for linkage, else the first declarator, else the first enumerator
    /// or member, else the ordinal among the scope's unnamed types.
    fn unnamed_tag(&mut self, e: DeclId) -> Result<(Name, Option<Cause>), Option<Cause>> {
        if let Some(by) = self.unnamed_tag_by(e) {
            let (name, cause) = self.plain_name(by).map_err(Some)?.ok_or(Some(BAD_NAME))?;
            return Ok((Name::UnnamedBy(Box::new(name)), cause));
        }
        let ordinal = self.ordinal_in_scope(e).ok_or(Some(BAD_NAME))?;
        Ok((Name::UnnamedOrdinal(ordinal), None))
    }

    /// The typedef or sibling declarator that names unnamed tag `e` (the first
    /// two rules of digest §3.3; excludes member/enumerator rule 3 so anonymous
    /// unions are not designated by their first field).
    pub(crate) fn unnamed_tag_typedef_or_declarator(&self, e: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        if let Some(td) = ast.decls.typedef_for_anon(e) {
            return Some(td);
        }
        let named = |d: DeclId| !ast.decls.get(d).name().is_empty();
        // A name-independent declarator (`struct { int a; } _;`, P2169)
        // or member names nothing: the next rule applies (WP-039).
        if let Some(next) = ast.decls.get(e).next()
            && named(next)
            && !ast.decls.get(next).misc().name_independent()
            && let Some(q) = ast.decls.get(next).ty()
            && self.declarator_of(q) == Some(e)
        {
            return Some(next);
        }
        None
    }

    /// The declaration whose name names unnamed tag `e`, by the first
    /// three rules of digest §3.3; a name-independent declarator or
    /// member is skipped.
    pub(crate) fn unnamed_tag_by(&self, e: DeclId) -> Option<DeclId> {
        if let Some(by) = self.unnamed_tag_typedef_or_declarator(e) {
            return Some(by);
        }
        let ast = self.ast;
        let named = |d: DeclId| !ast.decls.get(d).name().is_empty();
        let holder = ast.definition(e).unwrap_or(e);
        ast.members(holder).find(|&m| {
            let kind = ast.decls.get(m).kind();
            let member = match info(kind).role {
                Role::Entity(_) | Role::Content(_) => true,
                Role::Nothing
                | Role::Transparent
                | Role::Root
                | Role::Local
                | Role::InParent
                | Role::Unsupported(_) => false,
            };
            member && named(m) && !ast.decls.get(m).misc().name_independent()
        })
    }

    /// The tag a declarator's type declares an object of, through
    /// pointers, references, arrays and member pointers.
    fn declarator_of(&self, q: QualType) -> Option<DeclId> {
        let types = &self.ast.types;
        let mut q = types.canonical(q);
        for _ in 0..CTX_LIMIT {
            match types.view(q.ty()) {
                TypeView::Record(d) | TypeView::Enum(d) => return Some(self.ast.first(d)),
                TypeView::Pointer(x)
                | TypeView::LValueRef(x)
                | TypeView::RValueRef(x)
                | TypeView::IncompleteArray(x)
                | TypeView::MemberPointer { pointee: x, class: _ } => q = types.canonical(x),
                TypeView::ConstantArray(a) => q = types.canonical(a.elem),
                TypeView::ExtQual { base, word: _ } => q = types.canonical(base),
                TypeView::Invalid
                | TypeView::Builtin(_)
                | TypeView::BitInt { .. }
                | TypeView::DependentBitInt { .. }
                | TypeView::VariableArray { .. }
                | TypeView::DependentSizedArray { .. }
                | TypeView::Function(_)
                | TypeView::UnresolvedUsing(_)
                | TypeView::Paren(_)
                | TypeView::Complex(_)
                | TypeView::Atomic(_)
                | TypeView::Vector { .. }
                | TypeView::DependentVector { .. }
                | TypeView::DependentAddrSpace { .. }
                | TypeView::Typedef { .. }
                | TypeView::Using { .. }
                | TypeView::Elaborated { .. }
                | TypeView::QualifiedArray { .. }
                | TypeView::TemplateTypeParm(_)
                | TypeView::CanonTemplateTypeParm { .. }
                | TypeView::SubstTemplateTypeParm { .. }
                | TypeView::SubstTemplateTypeParmPack { .. }
                | TypeView::TemplateSpecialization { .. }
                | TypeView::InjectedClassName { .. }
                | TypeView::DependentName { .. }
                | TypeView::DependentTemplateSpecialization { .. }
                | TypeView::PackExpansion { .. }
                | TypeView::PackIndexing { .. }
                | TypeView::Decltype { .. }
                | TypeView::DependentDecltype(_)
                | TypeView::TypeOf { .. }
                | TypeView::UnaryTransform { .. }
                | TypeView::Auto { .. }
                | TypeView::DeducedTemplateSpecialization { .. }
                | TypeView::Attributed { .. }
                | TypeView::Splice { .. }
                | TypeView::Decayed { .. } => return None,
            }
        }
        None
    }

    /// An unnamed field: named by its anonymous class, else by its
    /// ordinal among the class's unnamed fields (digest-kinds §5.2).
    fn unnamed_field(&mut self, e: DeclId) -> Result<(Name, Option<Cause>), Option<Cause>> {
        let ast = self.ast;
        if let Some(q) = ast.decls.get(e).ty()
            && let TypeView::Record(r) = ast.types.view(ast.types.canonical(q).ty())
        {
            let r = ast.first(r);
            if ast.decls.get(r).name().is_empty() {
                let (name, cause) = self.entity_name(r)?;
                return Ok((Name::UnnamedBy(Box::new(name)), cause));
            }
        }
        let ordinal = self.ordinal_in_scope(e).ok_or(Some(BAD_NAME))?;
        Ok((Name::UnnamedOrdinal(ordinal), None))
    }

    /// An unnamed variable: the object of an anonymous union at namespace
    /// scope (`static union { int a; };`), named by its union as an
    /// unnamed field is (digest-kinds §5.2).
    fn unnamed_variable(&mut self, e: DeclId) -> Result<(Name, Option<Cause>), Option<Cause>> {
        let ast = self.ast;
        if let Some(q) = ast.decls.get(e).ty()
            && let TypeView::Record(r) = ast.types.view(ast.types.canonical(q).ty())
        {
            let r = ast.first(r);
            if ast.decls.get(r).name().is_empty() {
                let (name, cause) = self.entity_name(r)?;
                return Ok((Name::UnnamedBy(Box::new(name)), cause));
            }
        }
        Err(Some(BAD_NAME))
    }

    /// The ordinal of `e` among the unnamed types (for a field, the
    /// unnamed fields) of its scope that no other rule names, from 0, in
    /// declaration order over every declaration of the scope.
    fn ordinal_in_scope(&mut self, e: DeclId) -> Option<u64> {
        let ast = self.ast;
        let scope = ast.decls.get(e).ctx()?;
        let scope = self.entity(scope);
        if self.ordinal_scopes.insert(scope) {
            let mut holders = if ast.decls.redecl(scope).is_some() {
                self.redecls(scope)
            } else {
                crate::units::SmallDecls::one(scope)
            };
            holders.reverse();
            let (mut types, mut nfields) = (0u64, 0u64);
            let mut stack: Vec<DeclId> = Vec::new();
            for h in holders {
                stack.extend(ast.members(h));
                stack.reverse();
                while let Some(m) = stack.pop() {
                    let mn = ast.decls.get(m);
                    let role = info(mn.kind()).role;
                    if role == Role::Transparent {
                        let mut inner: Vec<DeclId> = ast.members(m).collect();
                        inner.reverse();
                        stack.extend(inner);
                        continue;
                    }
                    if !mn.name().is_empty() {
                        continue;
                    }
                    match role {
                        Role::Entity(KeyKind::Class | KeyKind::Enumeration)
                            if !self.is_local(m) && self.unnamed_tag_by(m).is_none() =>
                        {
                            self.ordinal_of.insert(m, types);
                            types += 1;
                        }
                        Role::Entity(KeyKind::Field) if mn.kind() == DeclKind::Field => {
                            let anon = mn.ty().is_some_and(|q| {
                                if let TypeView::Record(r) =
                                    ast.types.view(ast.types.canonical(q).ty())
                                {
                                    ast.decls.get(r).name().is_empty()
                                } else {
                                    false
                                }
                            });
                            if !anon {
                                self.ordinal_of.insert(m, nfields);
                                nfields += 1;
                            }
                        }
                        Role::Entity(_)
                        | Role::Nothing
                        | Role::Transparent
                        | Role::Root
                        | Role::Content(_)
                        | Role::Local
                        | Role::InParent
                        | Role::Unsupported(_) => {}
                    }
                }
            }
        }
        self.ordinal_of.get(&e).copied()
    }

    /// The discriminator of function template `e` (digest-kinds §3.3): its
    /// template head, then its pattern's function discriminator and return
    /// type.
    fn function_template_disc(&mut self, s: &mut Stream, e: DeclId) {
        let ast = self.ast;
        let info = ast.template_info(e).copied();
        match info {
            Some(i) => {
                crate::templ::template_head(self, s, i.params);
                match i.pattern {
                    Some(p) => {
                        // WP-191 fix round 5 N-e1: a deduction guide
                        // template is keyed on the template it deduces,
                        // as a `deduction_guide` is (its name has no
                        // payload): a user guide for `G` and the guide
                        // Kiln (as clang) synthesizes from it for an
                        // alias template `GA` have the same head,
                        // parameters and return type.
                        if let DeclNameView::DeductionGuide(t) =
                            ast.names.view(ast.decls.get(p).name())
                        {
                            self.write_ref_opt(s, Some(t));
                        }
                        let befriended = self.friend_class(e).is_some();
                        self.function_disc(s, p, befriended);
                        let ret = ast.decls.get(p).ty().and_then(|q| {
                            ast.types.proto(q).map(slip_kiln::kiln::ast::types::FuncProto::ret)
                        });
                        self.write_type_opt(s, ret);
                    }
                    None => {
                        s.indeterminate(Cause::Unaccounted("key/function-template"));
                    }
                }
            }
            None => {
                s.indeterminate(Cause::Unaccounted("key/function-template"));
            }
        }
    }

    /// The discriminator of entity `e` of key kind `kind` (digest-kinds
    /// §3.3), with the cause it carries; `None` when the kind has none.
    fn disc(
        &mut self,
        e: DeclId,
        kind: KeyKind,
        c_linkage: bool,
    ) -> Option<(Digest, Option<Cause>)> {
        let ast = self.ast;
        let mut s = Stream::new();
        match kind {
            KeyKind::Function => {
                if c_linkage {
                    return None;
                }
                let befriended = self.friend_class(e).is_some();
                self.function_disc(&mut s, e, befriended);
            }
            KeyKind::DeductionGuide => {
                let template = match ast.names.view(ast.decls.get(e).name()) {
                    DeclNameView::DeductionGuide(t) => Some(t),
                    DeclNameView::Empty
                    | DeclNameView::Identifier(_)
                    | DeclNameView::Operator(_)
                    | DeclNameView::Constructor(_)
                    | DeclNameView::Destructor(_)
                    | DeclNameView::Conversion(_)
                    | DeclNameView::LiteralOperator(_) => None,
                };
                self.write_ref_opt(&mut s, template);
                self.function_disc(&mut s, e, false);
            }
            KeyKind::FunctionTemplate => self.function_template_disc(&mut s, e),
            KeyKind::ClassTemplate
            | KeyKind::VariableTemplate
            | KeyKind::AliasTemplate
            | KeyKind::Concept => match ast.template_info(e).copied() {
                Some(i) => crate::templ::template_head(self, &mut s, i.params),
                None if ast.decls.get(e).kind() == DeclKind::BuiltinTemplate => return None,
                None => {
                    s.indeterminate(Cause::Unaccounted("key/template"));
                }
            },
            KeyKind::UsingDeclaration => {
                let q = ast.using_qualifier(e);
                s.opt(q.is_some());
                if let Some(q) = q {
                    // A key reads no spelling; the unit's stream reads
                    // the written qualifier (`own_spelling::using_qualifier`).
                    // R1 (WP-141): the scope names the namespace to find
                    // the declarations the shadows stand for.
                    self.ns_refs.pending = Some(ast.using_shadows(e).collect());
                    self.write_canonical_nns(&mut s, q);
                    self.ns_refs.pending = None;
                }
            }
            KeyKind::UsingShadow => {
                let target = ast.using_target(e);
                self.write_ref_opt(&mut s, target);
            }
            KeyKind::Field if ast.decls.get(e).misc().name_independent() => {
                match self.name_independent_ordinal(e) {
                    Some(n) => {
                        s.uv(n);
                    }
                    None => {
                        s.uv(u64::MAX).indeterminate(Cause::Unaccounted("key/name-independent"));
                    }
                }
            }
            KeyKind::Namespace
            | KeyKind::Class
            | KeyKind::Enumeration
            | KeyKind::Enumerator
            | KeyKind::Variable
            | KeyKind::Field
            | KeyKind::Alias
            | KeyKind::Specialisation
            | KeyKind::PartialSpecialisation
            | KeyKind::UsingEnum
            | KeyKind::NamespaceAlias
            | KeyKind::Binding
            | KeyKind::Decomposition
            | KeyKind::UsingDirective
            | KeyKind::StaticAssert
            | KeyKind::ExplicitInstantiation
            | KeyKind::Friend
            | KeyKind::FileScopeAsm
            | KeyKind::ConstevalBlock
            | KeyKind::Resolved
            | KeyKind::Order
            | KeyKind::DefaultArgument
            | KeyKind::TemplateParamObject
            | KeyKind::UnresolvedIfExists
            | KeyKind::Substitution
            | KeyKind::Operands => return None,
        }
        let h = s.finish(DISC_TAG);
        let h = self.hashed(h);
        Some((h.digest, h.cause))
    }

    /// The ordinal of name-independent member `e` (P2169: a member named
    /// `_` in C++26, [basic.scope.scope]/5) among the name-independent
    /// members of its kind and name in its class, in member order: two
    /// of them in one class are two entities of one name, so the ordinal
    /// is the discriminator that tells them apart (`spec/digest-kinds.md`
    /// §3.3 `field`). The members are those of the definition of the
    /// record `e` is a member of (the pattern's for a member of a class
    /// template, whose entity is the template), else of the definition of
    /// that record's entity. `None` if `e` is in neither.
    pub(crate) fn name_independent_ordinal(&self, e: DeclId) -> Option<u64> {
        let ast = self.ast;
        let n = ast.decls.get(e);
        let ctx = n.ctx()?;
        let entity = self.entity(ctx);
        let holders =
            [ast.definition(ctx).unwrap_or(ctx), ast.definition(entity).unwrap_or(entity)];
        holders.into_iter().find_map(|holder| {
            let mut ordinal = 0u64;
            for m in ast.members(holder) {
                if m == e {
                    return Some(ordinal);
                }
                let mn = ast.decls.get(m);
                if mn.kind() == n.kind() && mn.name() == n.name() && mn.misc().name_independent() {
                    ordinal += 1;
                }
            }
            None
        })
    }

    /// The function discriminator of digest-kinds §3.3, written into `s`:
    /// parameter types, variadic, the cv-qualifiers of `this` as a flag
    /// word, the ref-qualifier, the explicit-object flag and the trailing
    /// requires-clause.
    /// `befriended`: the function is a friend whose parent is the class
    /// that befriends it (`friend_class`), which appends `uv` 1 after the
    /// requires-clause (§3.3 `function`), so that it never has a member's
    /// key.
    pub(crate) fn function_disc(&mut self, s: &mut Stream, f: DeclId, befriended: bool) {
        let ast = self.ast;
        let proto =
            ast.decls.get(f).ty().and_then(|q| match ast.types.view(ast.types.canonical(q).ty()) {
                TypeView::Function(p) => Some(p),
                TypeView::Invalid
                | TypeView::Builtin(_)
                | TypeView::BitInt { .. }
                | TypeView::DependentBitInt { .. }
                | TypeView::Pointer(_)
                | TypeView::LValueRef(_)
                | TypeView::RValueRef(_)
                | TypeView::MemberPointer { .. }
                | TypeView::ConstantArray(_)
                | TypeView::IncompleteArray(_)
                | TypeView::VariableArray { .. }
                | TypeView::DependentSizedArray { .. }
                | TypeView::Record(_)
                | TypeView::Enum(_)
                | TypeView::UnresolvedUsing(_)
                | TypeView::Paren(_)
                | TypeView::Complex(_)
                | TypeView::Atomic(_)
                | TypeView::Vector { .. }
                | TypeView::DependentVector { .. }
                | TypeView::ExtQual { .. }
                | TypeView::DependentAddrSpace { .. }
                | TypeView::Typedef { .. }
                | TypeView::Using { .. }
                | TypeView::Elaborated { .. }
                | TypeView::QualifiedArray { .. }
                | TypeView::TemplateTypeParm(_)
                | TypeView::CanonTemplateTypeParm { .. }
                | TypeView::SubstTemplateTypeParm { .. }
                | TypeView::SubstTemplateTypeParmPack { .. }
                | TypeView::TemplateSpecialization { .. }
                | TypeView::InjectedClassName { .. }
                | TypeView::DependentName { .. }
                | TypeView::DependentTemplateSpecialization { .. }
                | TypeView::PackExpansion { .. }
                | TypeView::PackIndexing { .. }
                | TypeView::Decltype { .. }
                | TypeView::DependentDecltype(_)
                | TypeView::TypeOf { .. }
                | TypeView::UnaryTransform { .. }
                | TypeView::Auto { .. }
                | TypeView::DeducedTemplateSpecialization { .. }
                | TypeView::Attributed { .. }
                | TypeView::Splice { .. }
                | TypeView::Decayed { .. } => None,
            });
        let Some(p) = proto else {
            s.indeterminate(Cause::Unaccounted("key/function-type"));
            return;
        };
        let params = ast.types.params(&p).to_vec();
        self.write_types(s, &params);
        let fi = p.info();
        s.bool(fi.variadic());
        let q = fi.this_quals();
        s.flags(FlagWord::new().bit(q.is_const()).bit(q.is_volatile()).bit(q.is_restrict()));
        s.tag(ref_qual::row(&fi.ref_qual()));
        let explicit = ast.decls.function(f).is_some_and(|d| d.spec.has_explicit_object());
        s.bool(explicit);
        let requires = ast.templates.trailing_requires.get(f).copied();
        s.opt(requires.is_some());
        if let Some(r) = requires {
            crate::expr_dep::profile_expr(self, s, r);
        }
        if befriended {
            s.uv(1);
        }
    }
}

/// Collisions that the rules make among keys no unit has, or between such
/// a key and a unit's (`spec/digest.md` §3.4 "Two different entities",
/// WP-103): after the walk, the entities whose mapped keys the walk
/// computed are grouped by mapped `KeyId`; entities whose keys under no
/// rule are equal are one entity (several declarations Kiln does not
/// join, such as a friend that each class specialisation declares). A
/// group of two or more entities, not all namespaces (which merge), at
/// least one of which has no unit under that key, is a collision:
/// `units::mark_collisions` sees units only, and two references that the
/// rules make into one would otherwise be equal in silence (a
/// specialisation only named, a function a block-scope `extern`
/// declaration in a templated function declares, digest §2.2). Every
/// unit with the key is marked `Collision`; if none has it, the order
/// unit is, so that the collision is a finding (§10). Returns how many
/// keys collide that `mark_collisions` did not already count. With no
/// rule the mapped and the unmapped keys are equal and nothing is marked.
pub(crate) fn mark_mapped_collisions(
    w: &Walk<'_>,
    input: &crate::Input<'_>,
    written: &mut [crate::units::Written],
) -> u64 {
    if w.rules.is_empty() {
        return 0;
    }
    let mut keyed: Vec<(Digest, DeclId, KeyKind)> = w
        .keys
        .iter()
        .filter_map(|(&e, &(r, _))| match r {
            KeyRes::Key { id, kind, .. } => Some((id, e, kind)),
            KeyRes::None(_) => None,
        })
        .collect();
    keyed.sort_by_key(|&(id, e, _)| (id, e.index()));
    let empty = slip_model::keys::RuleTable::empty();
    let mut plain = Walk::new(input, &empty);
    let mut collisions = 0;
    let mut i = 0;
    while i < keyed.len() {
        let id = keyed[i].0;
        let mut j = i + 1;
        while j < keyed.len() && keyed[j].0 == id {
            j += 1;
        }
        let group = &keyed[i..j];
        i = j;
        if group.len() < 2 || group.iter().all(|g| g.2 == KeyKind::Namespace) {
            continue;
        }
        // The entities of the group, one per key under no rule (`None`: a
        // key the walk without rules cannot form, an entity of its own),
        // and whether one of each has a unit under `id`.
        let mut classes: Vec<(Option<Digest>, bool)> = Vec::new();
        for &(_, e, _) in group {
            let unmapped = match plain.key(e) {
                KeyRes::Key { id: u, .. } => Some(u),
                KeyRes::None(_) => None,
            };
            let has_unit = written.iter().any(|u| u.key == id && u.entity == Some(e));
            match classes.iter_mut().find(|c| c.0.is_some() && c.0 == unmapped) {
                Some(c) => c.1 |= has_unit,
                None => classes.push((unmapped, has_unit)),
            }
        }
        if classes.len() < 2 || classes.iter().all(|c| c.1) {
            continue;
        }
        let already = written.iter().any(|u| u.key == id && u.cause() == Some(Cause::Collision));
        let mut marked = false;
        for u in written.iter_mut().filter(|u| u.key == id) {
            crate::units::collide(u);
            marked = true;
        }
        if !marked && let Some(u) = written.iter_mut().find(|u| u.kind == KeyKind::Order) {
            u.add_cause(Cause::Collision);
        }
        if !already {
            collisions += 1;
        }
    }
    collisions
}

/// Whether a member instantiated from a pattern member whose own name is
/// `name` takes the pattern's mapped name (`spec/digest.md` §3.4, WP-131):
/// only where the two names are equal by construction under no rule, so
/// that a rule that matches nothing changes no key. An identifier, an
/// operator, `constructor`, `destructor`, a literal operator's suffix and
/// `deduction_guide` are written in the pattern and not substituted; so is
/// `unnamed_by` of one of them. A conversion name is the type converted
/// to, which is the instantiation's (`operator bool` of `W<bool>`, where
/// the pattern has `operator T`), and so is `unnamed_by` of one (a class
/// named by its first member, a conversion function, P2169); a `local`
/// number counts the instantiation's own local types (a discarded
/// `if constexpr` branch declares none), and an `unnamed_ordinal` the
/// scope's own unnamed types: those keep their own name, and no declared
/// change renames them apart from what they are made of (a rule on the
/// type converted to reaches the conversion's name, which is a type
/// digest in mapped terms). The other forms name no instantiated member.
fn follows_pattern(name: &Name) -> bool {
    match name {
        Name::Identifier(_)
        | Name::Operator(_)
        | Name::Constructor
        | Name::Destructor
        | Name::LiteralOperator(_)
        | Name::DeductionGuide => true,
        Name::UnnamedBy(inner) => follows_pattern(inner),
        Name::Conversion(_)
        | Name::Local(_)
        | Name::UnnamedOrdinal(_)
        | Name::Anonymous
        | Name::Content
        | Name::Property(_)
        | Name::Order
        | Name::Parameter(_)
        | Name::Substitution(_)
        | Name::Operands => false,
    }
}

/// `merge` of two optional causes, as `Stream::indeterminate` keeps them.
fn merge(a: Option<Cause>, b: Option<Cause>) -> Option<Cause> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(x), Some(y)) => Some(crate::units::merge(Some(x), y)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
    use slip_model::keys::{KeyKind, Name, RuleTable};

    use crate::Input;
    use crate::tables::overloaded_operator;
    use crate::walk::Walk;

    /// Every overloadable operator, as a member of `S` (the allocation
    /// functions static), one signature per group.
    const OPERATORS: &str = "using Z = decltype(sizeof 0);\nstruct S {\n\
        static void *operator new(Z); static void *operator new[](Z);\n\
        static void operator delete(void *); static void operator delete[](void *);\n\
        S operator~(); S operator!(); S operator->(); S operator++(); S operator--();\n\
        S operator co_await();\n\
        S operator+(int); S operator-(int); S operator*(int); S operator/(int);\n\
        S operator%(int); S operator^(int); S operator&(int); S operator|(int);\n\
        S operator=(int); S operator<(int); S operator>(int); S operator+=(int);\n\
        S operator-=(int); S operator*=(int); S operator/=(int); S operator%=(int);\n\
        S operator^=(int); S operator&=(int); S operator|=(int); S operator<<(int);\n\
        S operator>>(int); S operator<<=(int); S operator>>=(int); S operator==(int);\n\
        S operator!=(int); S operator<=(int); S operator>=(int); S operator<=>(int);\n\
        S operator&&(int); S operator||(int); S operator,(int); S operator->*(int);\n\
        S operator()(int); S operator[](int);\n};\n";

    /// digest-kinds §3.2, §10.2 (WP-039): the key of `operator<op>` is
    /// a function key named `operator` with the tag of `op`'s
    /// `OverloadedOperator` row, for every row; no two operators share
    /// a key name.
    #[test]
    fn the_key_of_an_operator_holds_its_row() {
        let files = [("main.cpp", OPERATORS)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        let seen = slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut w = Walk::new(&input, &rules);
                let (mut seen, mut names) = (BTreeSet::new(), BTreeSet::new());
                for d in p.ast.decls.ids() {
                    let DeclNameView::Operator(op) = p.ast.names.view(p.ast.decls.get(d).name())
                    else {
                        continue;
                    };
                    let want = Name::Operator(u64::from(overloaded_operator::row(&op).tag));
                    let (key, cause) = w.compute_key(d).expect("an operator has a key");
                    assert_eq!(cause, None, "{op:?}");
                    assert_eq!(key.kind, KeyKind::Function, "{op:?}");
                    assert_eq!(key.name, want, "{op:?}");
                    assert!(seen.insert(op as u8), "{op:?} declared once");
                    assert!(names.insert(key.name), "{op:?}: its key name is another operator's");
                }
                seen
            },
        )
        .expect("the snippet parses");
        let every: BTreeSet<u8> =
            (1..=u8::MAX).filter_map(OverloadedOperator::from_u8).map(|op| op as u8).collect();
        assert_eq!(seen, every, "every row is declared");
    }

    /// `spec/digest.md` §3.4 (WP-131): the name forms that follow their
    /// pattern. `unnamed_by` follows as the name it wraps; with today's
    /// Kiln an instantiated unnamed class has no pattern link, so
    /// `unnamed_by(conversion)` reaches no walk's following branch and is
    /// pinned here.
    #[test]
    fn wp131_names_that_follow_their_pattern() {
        use super::follows_pattern;
        use slip_model::Digest;
        let conversion = || Name::Conversion(Digest([7; 32]));
        let by = |n: Name| Name::UnnamedBy(Box::new(n));
        for n in [
            Name::Identifier(b"f".to_vec()),
            Name::Constructor,
            Name::Destructor,
            Name::DeductionGuide,
            Name::LiteralOperator(b"_w".to_vec()),
            by(Name::Identifier(b"x".to_vec())),
        ] {
            assert!(follows_pattern(&n), "{n:?} follows");
        }
        for n in [
            conversion(),
            by(conversion()),
            by(by(conversion())),
            Name::Local(0),
            Name::UnnamedOrdinal(0),
        ] {
            assert!(!follows_pattern(&n), "{n:?} keeps its own name");
        }
    }
}
