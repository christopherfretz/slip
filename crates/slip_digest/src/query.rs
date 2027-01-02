//! The keys a transform's declarations need (`docs/wp/WP-087.md`,
//! `spec/api.md` §7.5, `spec/verify.md` §2.1, §9.5, `spec/edits.md` §9.7).
//!
//! [`Keys`] answers, for one translation unit, what the host of a
//! transform (and the native rename) must name by key: the entity of a
//! declaration, the unit that holds it, its key and key id, the units
//! derived from it and the rule that undoes a rename. Every answer comes
//! from the functions the walk itself calls (`Walk::entity`,
//! `Walk::key`, `Walk::key_bytes`, `units::unit_class`,
//! `local::unit_of`), on a `Walk` of its own, or from the walk itself:
//! `derived` lists units the walk writes, and runs it once to know them.
//! Nothing here derives a key's field a second way, and nothing here is
//! called by the walk, so no digest depends on this module.
//!
//! # What it does not see
//!
//! - **Collisions** (digest §3.4) are found by the walk over all units;
//!   a key that collides in the translation unit is given all the same.
//!   Its unit is indeterminate, so a declaration about it exempts or
//!   renames nothing that could compare equal.
//! - **Taints** (`units::apply_taints`): a unit made indeterminate by a
//!   declaration of a kind without a key kind keeps its key here.
//!
//! # The stack
//!
//! A method may run a key computation, a unit's stream (`derived`) or a
//! numbering of an owner (`local.rs`), whose recursion `lib.rs` "What
//! bounds the stack" measures: a caller runs `Keys` on a thread of
//! [`crate::STACK_SIZE`], as it runs `digest`. A numbering is computed
//! when first needed (the memo is never sealed here), so it may run on
//! top of a unit's stream in `derived`: the stack then holds two walks'
//! budgets, which `STACK_SIZE` has room for (it is more than four).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, NamespaceData};
use slip_kiln::kiln::ast::dump::AstNames;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::declared::{ExistingLocal, ExistingOpening};
use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

use crate::keys::{KeyRes, Role, info};
use crate::walk::Walk;
use crate::{Cause, Input};

/// Why [`Keys`] gives no key, or no rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoKey {
    /// Not an entity the digest keys: a parameter, a local object, a
    /// declaration of a kind without a key kind (a linkage
    /// specification, an access specifier).
    NotAUnit,
    /// A unit keyed by content (digest §3.3): its key is its digest, so
    /// no declaration can name it across a change (`spec/api.md` §7.5
    /// rule 2, `spec/verify.md` §2.2).
    ContentKeyed,
    /// The key cannot be computed, or carries a cause (a discriminator
    /// with a pending area): the unit is indeterminate (digest §10), and
    /// a key it has may not tell it from another entity.
    Indeterminate(Cause),
    /// `rename_rule` only (`spec/api.md` §7.5 rule 3, `unsupported`): the
    /// entity has a key, but it is no unit keyed by name: its name is no
    /// identifier (an operator, a constructor, an unnamed class, the
    /// unnamed namespace), or its key only follows another entity's (a
    /// specialisation, a partial specialisation, a decomposition:
    /// `spec/landed/digest/WP-087.md`).
    NotRenamable,
    /// `rename_rule` only (`spec/api.md` §7.5 rule 3, `invalid_argument`):
    /// the new name is no identifier as this module reads one
    /// (`[A-Za-z_][A-Za-z0-9_]*`; a keyword passes, a universal character
    /// name or a code point outside ASCII does not: limits of
    /// `spec/landed/digest/WP-087.md`), or it is the entity's own name.
    BadName,
}

/// The cause `Walk::key` gives a local entity that is not a local type
/// (`keys.rs` `LOCAL_ENTITY`): it has no key, which is [`NoKey::NotAUnit`]
/// here. Matched by value; `tests/api_keys.rs` (a local variable) fails
/// if `keys.rs` renames it.
const LOCAL_ENTITY: Cause = Cause::Unaccounted("key/local");

/// The cause of a key whose bytes, computed again, are not the key the
/// walk memoised: an internal defect, never met (test 8).
const KEY_AGAIN: Cause = Cause::Unaccounted("query/key-again");

/// The rule table of [`Keys::new`]: none.
static NO_RULES: LazyLock<RuleTable> = LazyLock::new(RuleTable::empty);

/// The keys of one translation unit, computed by the walk's functions on
/// demand and memoised (the walk's own memo of keys, and the units
/// [`Keys::unit_of`] found).
pub struct Keys<'a> {
    input: &'a Input<'a>,
    rules: &'a RuleTable,
    read_only: crate::ReadOnly<'a>,
    existing: &'a [Digest],
    existing_local: &'a [ExistingLocal],
    existing_openings: &'a [ExistingOpening],
    w: Walk<'a>,
    units: HashMap<DeclId, Option<DeclId>>,
    /// The edges [`Keys::derived`] follows, built on first use.
    origins: Option<HashMap<DeclId, Vec<DeclId>>>,
    /// The units the walk writes, by entity, run on first use of
    /// [`Keys::derived`].
    written: Option<HashMap<DeclId, Vec<WalkUnit>>>,
    /// Memoised [`ScopeSeg`] per canonical namespace entity `DeclId` for
    /// [`Keys::designator`] (avoids O(openings^2) redecl walks).
    ns_seg: NsSegs,
}

/// The memo of [`Keys::designator`]: the [`ScopeSeg`] of each canonical
/// namespace entity (`None`: a namespace with no designator segment).
pub(crate) type NsSegs = HashMap<DeclId, Option<ScopeSeg>>;

impl std::fmt::Debug for Keys<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys").finish_non_exhaustive()
    }
}

impl<'a> Keys<'a> {
    /// The keys of `input`, with no rules: the pre-image's key space.
    /// Runs nothing.
    pub fn new(input: &'a Input<'a>) -> Keys<'a> {
        Keys::with_rules(input, &NO_RULES, crate::ReadOnly::EVERY_FILE, &[], &[], &[])
    }

    /// The keys of `input` in the pre-image's key space (no rules), with
    /// `read_only` files supplied so [`Keys::owned`] can answer `spec/verify.md`
    /// §2.1 ownership queries directly. Runs nothing.
    pub fn with_read_only(input: &'a Input<'a>, read_only: crate::ReadOnly<'a>) -> Keys<'a> {
        let mut keys = Keys::with_rules(input, &NO_RULES, read_only, &[], &[], &[]);
        keys.w.owned_state.query = true;
        keys
    }

    /// The same over a post-image, with the Slip run's rules: the keys
    /// are then mapped, in the pre-image's key space (`spec/verify.md`
    /// §2.1). Runs nothing.
    ///
    /// `read_only` is the run's read-only files, as `Options::read_only`
    /// (`spec/verify.md` §2.1, "Rules rename owned entities only"): a
    /// rule renames owned entities only, so these keys are the verify
    /// job's only when given the job's files. `ReadOnly::NO_FILE` maps as
    /// "every file owned"; `ReadOnly::EVERY_FILE` maps nothing.
    /// `existing`, `existing_local`, and `existing_openings` are `Declared`'s
    /// (WP-144, WP-223).
    ///
    /// A table that holds a rule §2.1 refuses (`RuleTable::refused`) is
    /// taken as the walk takes it: nothing is keyed under it. Every
    /// `key_id`, `key` and `rename_rule` of an entity with a key kind is
    /// `Indeterminate` with the walk's cause, and `derived` is empty.
    pub fn with_rules(
        input: &'a Input<'a>,
        rules: &'a RuleTable,
        read_only: crate::ReadOnly<'a>,
        existing: &'a [Digest],
        existing_local: &'a [ExistingLocal],
        existing_openings: &'a [ExistingOpening],
    ) -> Keys<'a> {
        let mut w = Walk::new(input, rules);
        w.read_only = read_only;
        w.existing = existing;
        w.existing_local = existing_local;
        w.existing_openings = existing_openings;
        Keys {
            input,
            rules,
            read_only,
            existing,
            existing_local,
            existing_openings,
            w,
            units: HashMap::new(),
            origins: None,
            written: None,
            ns_seg: HashMap::new(),
        }
    }

    /// The representative of `d`'s entity for the digest walk.
    /// See [`entity`] for template patterns and pattern friends.
    pub fn entity(&self, d: DeclId) -> DeclId {
        self.w.entity(d)
    }

    /// Whether `d`'s entity is owned under `read_only` (`spec/verify.md` §2.1,
    /// `Walk::owned`). Only valid on a `Keys` built with [`Keys::with_read_only`]
    /// or non-empty rules.
    pub fn owned(&mut self, d: DeclId) -> bool {
        self.w.owned(d)
    }

    /// Whether the body of a read-only macro spells the name of `d`, in an owned opening,
    /// and only this translation unit knows its unit (`spec/verify.md` §2.1, WP-1075).
    /// Valid as [`Self::owned`] is.
    pub fn local_of_read_only_macro(&mut self, d: DeclId) -> bool {
        self.w.local_in_owned_openings(d)
    }

    /// Whether non-namespace entity `e` of key kind `kind` is program-wide
    /// (`spec/verify.md` §2.1, WP-144), evaluated on `Walk::representative(e)`
    /// exactly as the digest walk does.
    pub fn is_program_wide(&self, e: DeclId, kind: KeyKind) -> bool {
        let e = self.w.entity(e);
        self.w.is_program_wide(e, kind)
    }

    /// The entity that is the digest unit holding the declaration `d`
    /// (digest §2.1): `d`'s entity when it is a unit, else the innermost
    /// enclosing entity that is. A local entity's is `local::unit_of`'s
    /// (its owner, or the owner's own unit when the owner is written in
    /// place); a template parameter's is its template's. `None` for the
    /// translation unit, a lifetime-extended temporary, and a declaration
    /// no unit holds.
    ///
    /// The unit is the one whose stream holds the declaration, not the
    /// one whose bytes may hold what it says: a closure in the default
    /// member initialiser of a field of an implicit instantiation is
    /// held by the field, and its bytes are in the field's
    /// `<default_argument 0>` unit (digest-kinds §11.4), which
    /// [`Keys::derived`] of the field lists. An implicit member nothing
    /// uses is its own unit, though the walk never writes it
    /// (`spec/landed/digest/WP-087.md`).
    pub fn unit_of(&mut self, d: DeclId) -> Option<DeclId> {
        if let Some(&u) = self.units.get(&d) {
            return u;
        }
        let u = self.find_unit(d);
        self.units.insert(d, u);
        u
    }

    fn find_unit(&mut self, d: DeclId) -> Option<DeclId> {
        crate::units::holding_unit(&mut self.w, d)
    }

    /// The unit id of `e`'s unit (`spec/model.md` §3.1, [`unit_id_of`]): its
    /// [`Keys::key_id`], made `local_unit_key(KeyId, file)` for a TU-local
    /// unit by the file of its first declaration in this translation unit.
    pub fn unit_id(&mut self, e: DeclId) -> Result<Digest, NoUnitId> {
        self.unit_id_and_file(e).map(|(id, _)| id)
    }

    /// [`Keys::unit_id`] with the file [`unit_id_of`] scoped it by: `Some` exactly
    /// for a TU-local unit (the file of its first declaration in this translation
    /// unit), `None` for a program-wide one. The ownership extract files a TU-local
    /// entity under this file, so the fold's `local_unit_key(KeyId, file)` is this
    /// id (`spec/model.md` §3.1, one function).
    pub fn unit_id_and_file(&mut self, e: DeclId) -> Result<(Digest, Option<Vec<u8>>), NoUnitId> {
        let raw = self.key_id(e).map_err(NoUnitId::Key)?;
        unit_id_of(&self.w, e, raw).ok_or(NoUnitId::NoFile)
    }

    /// The key id of the unit `e` (of `e`'s entity), mapped under this
    /// `Keys`' rules: in the pre-image's key space. Also given for an
    /// entity that has a key and is no unit (a local type, a member of a
    /// local class, a specialisation only named), whose key a stream
    /// writes.
    pub fn key_id(&mut self, e: DeclId) -> Result<Digest, NoKey> {
        let e = self.w.entity(e);
        // Under a table that holds a refused rule (`RuleTable::refused`)
        // the walk keys nothing, a content-keyed unit included: its
        // refusal is `Walk::key`'s, with the walk's cause.
        if let Role::Content(_) = info(self.w.ast.decls.get(e).kind()).role
            && self.rules.refused().is_none()
        {
            return Err(NoKey::ContentKeyed);
        }
        self.key_id_raw(e)
    }

    /// The key id that a rule gives namespace `ns` for those of its members that it
    /// maps (`spec/landed/migrate/WP-997.md`). It differs from [`Keys::key_id`] if some
    /// of `ns` stays. None for what is no namespace, or has no such key.
    pub fn mapped_namespace(&mut self, ns: DeclId) -> Option<Digest> {
        let ns = self.w.entity(ns);
        if self.w.ast.decls.get(ns).kind() != DeclKind::Namespace {
            return None;
        }
        match self.w.key_of_mapped(ns) {
            KeyRes::Key { id, cause: None, .. } => Some(id),
            _ => None,
        }
    }

    /// The key id of a content-keyed unit `e` (`Role::Content`, digest §3.3:
    /// a using-directive, `static_assert`, file-scope `asm`, etc.) whose
    /// bytes stay unchanged in place (WP-232, `spec/verify.md` §9.2).
    ///
    /// Unlike [`Keys::key_id`] (which refuses content-keyed units with
    /// [`NoKey::ContentKeyed`] per `spec/api.md` §7.5 rule 2 because no
    /// declaration can name one across a change), this returns the unit's
    /// exact pre-image `KeyId` from `Walk::key` when its content hash carries
    /// no indeterminate cause, so the planner can export it in `kept` when
    /// its block stays in place. Returns [`NoKey::NotAUnit`] for non-content
    /// kinds and [`NoKey::Indeterminate`] when the key carries a cause.
    pub fn content_key_id(&mut self, e: DeclId) -> Result<Digest, NoKey> {
        let e = self.w.entity(e);
        if !matches!(info(self.w.ast.decls.get(e).kind()).role, Role::Content(_)) {
            return Err(NoKey::NotAUnit);
        }
        self.key_id_raw(e)
    }

    /// The key of the using-directive `d`, whatever its scope (WP-1076). At namespace scope
    /// it is its unit's, [`Keys::content_key_id`]. A directive in a block is no unit and no
    /// stream writes a key for it: here it gets the key its content would have, with the id
    /// of the unit that holds it ([`Keys::unit_of`], [`Keys::unit_id`]) as its parent. The
    /// content names the namespace that is found, so readers of one header that find two
    /// have two keys. Two equal directives in one function have one key.
    ///
    /// [`NoKey::NotAUnit`] for any other declaration, and for a directive that no unit
    /// holds; [`NoKey::Indeterminate`] where the content or the holder's key has a cause.
    pub fn directive_key(&mut self, d: DeclId) -> Result<Digest, NoKey> {
        let e = self.w.entity(d);
        if self.w.ast.decls.get(e).kind() != DeclKind::UsingDirective {
            return Err(NoKey::NotAUnit);
        }
        match self.content_key_id(e) {
            Err(NoKey::NotAUnit) => {}
            of_unit => return of_unit,
        }
        let holder = self.unit_of(e).ok_or(NoKey::NotAUnit)?;
        let parent = self.unit_id(holder).map_err(|why| match why {
            NoUnitId::Key(why) => why,
            NoUnitId::NoFile => NoKey::NotAUnit,
        })?;
        let content = self.w.content_hash(e);
        if let Some(cause) = content.cause {
            return Err(NoKey::Indeterminate(cause));
        }
        let (parent, disc) = (Parent::Unit(parent), Some(content.digest));
        Ok(Key { kind: KeyKind::UsingDirective, parent, name: Name::Content, disc }.id())
    }

    /// [`Keys::unit_id_and_file`] for a content-keyed unit ([`Keys::content_key_id`]),
    /// scoped by the same one function ([`unit_id_of`]: [`is_tu_local`] and the file of
    /// its first declaration in this translation unit) and nothing else (design 232r
    /// §3.1): a content unit in an unnamed namespace is `local_unit_key(KeyId, file)`.
    pub fn content_unit_id_and_file(
        &mut self,
        e: DeclId,
    ) -> Result<(Digest, Option<Vec<u8>>), NoUnitId> {
        let raw = self.content_key_id(e).map_err(NoUnitId::Key)?;
        unit_id_of(&self.w, e, raw).ok_or(NoUnitId::NoFile)
    }

    /// The raw pre-image key (`id`, `kind`, and optional TU-local `local_file`) of a
    /// unit `d` that verify's `kept` list (`spec/verify.md` §9.2, R7.3) can exempt —
    /// covering both named entity units (`Role::Entity`, including `UsingShadow` and
    /// `ConstructorUsingShadow`) and content-keyed units (`Role::Content`:
    /// `UsingDirective`, `StaticAssert`, `FileScopeAsm`, `ConstevalBlock`,
    /// `UsingEnum`) through the `units::unit_class` + `Walk::key` +
    /// `unit_id_of` derivation that verify itself runs (WP-254 FR1, SF1: one
    /// derivation of one key). Whether a kept key is fit is decided by
    /// `cover()` and verify (`rule_use::fit`), not here (design 254r §3.2).
    ///
    /// Returns `Ok(None)` when `d`'s entity is not a keepable unit of the digest
    /// walk (e.g. a namespace, a class member whose key parent is a class, a
    /// hidden using-shadow, a `c_linkage` unit, an on-demand implicit declaration,
    /// a template pattern, or a non-unit declaration); returns `Err(NoUnitId)` when
    /// `d` is a digest unit whose key or TU-local declaring file cannot be formed.
    pub fn keepable_unit_key(&mut self, d: DeclId) -> Result<Option<KeepableUnitKey>, NoUnitId> {
        self.w.count_work(1);
        let e = self.w.entity(d);
        let kind = match info(self.w.ast.decls.get(e).kind()).role {
            Role::Entity(k) | Role::Content(k) if k != KeyKind::Namespace => k,
            _ => return Ok(None),
        };
        if !matches!(
            crate::units::unit_class(&self.w, e),
            Some(crate::units::UnitClass::Declared | crate::units::UnitClass::Derived)
        ) {
            return Ok(None);
        }
        let raw = self.key_id_raw(e).map_err(NoUnitId::Key)?;
        let Some(key) = self.w.key_bytes(e).and_then(|b| Key::from_bytes(&b).ok()) else {
            return Ok(None);
        };
        // Design 254r §3.2: no fitness check here. Fitness has one home,
        // `cover()` and verify (`rule_use::fit`); mutant M13 showed a call
        // here was pinned by nothing, so it was deleted.
        if key.id() != raw {
            return Ok(None);
        }
        let (_, local_file) = unit_id_of(&self.w, e, raw).ok_or(NoUnitId::NoFile)?;
        Ok(Some(KeepableUnitKey { id: raw, kind, local_file }))
    }

    /// The key and kind that can match an individual destination resident
    /// (verify §2.1). Use the same candidate test as the owned lists and
    /// the comparison. A content unit has a key for this exact image even
    /// though it cannot be named across a change by [`Keys::key`].
    pub fn resident_key(&mut self, d: DeclId) -> Option<(Digest, KeyKind)> {
        self.w.count_work(1);
        let e = self.w.entity(d);
        self.w.candidate_namespace(e)?;
        self.key_and_kind(e).ok()
    }

    fn key_id_raw(&mut self, e: DeclId) -> Result<Digest, NoKey> {
        self.key_and_kind(e).map(|(id, _)| id)
    }

    fn key_and_kind(&mut self, e: DeclId) -> Result<(Digest, KeyKind), NoKey> {
        self.w.ensure_ns_table();
        match self.w.key(e) {
            KeyRes::Key { id, kind, cause: None } => Ok((id, kind)),
            KeyRes::None(None) => Err(NoKey::NotAUnit),
            KeyRes::None(Some(c)) if c == LOCAL_ENTITY => Err(NoKey::NotAUnit),
            KeyRes::Key { cause: Some(c), .. } | KeyRes::None(Some(c)) => {
                Err(NoKey::Indeterminate(c))
            }
        }
    }

    /// Whether the rules may give a namespace a second key
    /// (`ns_refs.rs`): without, every namespace's key is `key_id`'s.
    pub(crate) fn ns_rules(&self) -> bool {
        self.w.ns_rules()
    }

    /// A5 (WP-141): the single key R1 writes for namespace `ns` named to
    /// find `found` (`None`: `Ref::views`, or no key).
    pub(crate) fn ns_found_key(&mut self, ns: DeclId, found: &[DeclId]) -> Option<Digest> {
        self.w.ensure_ns_table();
        self.w.ns_found_key(ns, found)
    }

    /// A5: the view keys of namespace `ns`.
    pub(crate) fn ns_view_keys(&mut self, ns: DeclId) -> Vec<Digest> {
        self.w.ensure_ns_table();
        self.w.ns_view_keys(ns).into_iter().map(|(_, k)| k).collect()
    }

    /// A5: the key an alias of namespace `ns` is read back with.
    pub(crate) fn ns_alias_key(&mut self, ns: DeclId) -> Option<Digest> {
        self.w.ensure_ns_table();
        self.w.ns_alias_key(ns)
    }

    /// A5: the key of the whole reading `d` (a using-directive or alias)
    /// writes for its target (`None`: not whole).
    pub(crate) fn ns_whole_key(&mut self, d: DeclId) -> Option<Digest> {
        self.w.ensure_ns_table();
        self.w.ns_whole_key(d)
    }

    /// The key itself (digest §3): `key(e)?.id() == key_id(e)?`, and the
    /// two refuse alike. Under `with_rules` it is the mapped key. Its
    /// `parent` is a key id: the key of the enclosing entity is `key` of
    /// that entity.
    pub fn key(&mut self, e: DeclId) -> Result<Key, NoKey> {
        self.w.count_work(1);
        let id = self.key_id(e)?;
        let key = self.w.key_bytes(e).and_then(|b| Key::from_bytes(&b).ok());
        match key {
            Some(k) if k.id() == id => Ok(k),
            Some(_) | None => {
                debug_assert!(false, "the key of {e:?} computed again is not the walk's");
                Err(NoKey::Indeterminate(KEY_AGAIN))
            }
        }
    }

    /// Deterministic work-step count recorded by this query session (key
    /// lookups and redeclaration-chain steps; WP-229).
    pub fn work_steps(&self) -> u64 {
        self.w.work_steps.get()
    }

    /// The key ids of the units of this translation unit that digest
    /// §2.2 derives from `e`, sorted, without duplicates: the resolved
    /// and `default_argument` units of `e`, and the units of the derived
    /// groups whose entity is reached from `e` through an instantiation
    /// (of `e`, of its members at any depth of classes, of the local
    /// types it owns, of their members), with their resolved and
    /// `default_argument` units, and every unit of such an entity that is
    /// explicitly instantiated (written in source, so its group is a
    /// declared one). Only units the walk writes are listed:
    /// an on-demand unit is listed when, and only when, this translation
    /// unit refers to it.
    ///
    /// The first call builds an index of every declaration's origins and
    /// runs the walk over the translation unit, as `digest` does, to know
    /// which units it writes.
    pub fn derived(&mut self, e: DeclId) -> Vec<Digest> {
        // Under a refused table no unit has a key to list.
        if self.rules.refused().is_some() {
            return Vec::new();
        }
        let e = self.w.entity(e);
        let mut found: Vec<DeclId> = Vec::new();
        {
            let origins = self.origins.get_or_insert_with(|| build_origins(&self.w));
            let mut seen: HashSet<DeclId> = HashSet::new();
            let mut stack = vec![e];
            seen.insert(e);
            while let Some(x) = stack.pop() {
                for &y in origins.get(&x).map_or(&[][..], Vec::as_slice) {
                    if seen.insert(y) {
                        stack.push(y);
                        found.push(y);
                    }
                }
            }
        }
        let (input, rules, read_only, existing, existing_local, existing_openings) = (
            self.input,
            self.rules,
            self.read_only,
            self.existing,
            self.existing_local,
            self.existing_openings,
        );
        let ast = self.w.ast;
        let written = self.written.get_or_insert_with(|| {
            let mut by: HashMap<DeclId, Vec<WalkUnit>> = HashMap::new();
            for u in
                walk_units(input, rules, read_only, existing, existing_local, existing_openings)
            {
                by.entry(u.entity).or_default().push(u);
            }
            by
        });
        let mut out: Vec<Digest> = Vec::new();
        let of = |x: DeclId| written.get(&x).map_or(&[][..], Vec::as_slice);
        out.extend(of(e).iter().filter(|u| u.part).map(|u| u.key));
        for y in found {
            // An explicit instantiation (`template int t<long>(long);`,
            // `extern template`, a member of an explicitly instantiated
            // class) is written in source, so the walk groups its units as
            // declared; it is still instantiated from `e` and changes with
            // it (`spec/landed/api/WP-095.md`, F3).
            let explicit = ast.governing_explicit_inst_kind(y).is_some();
            out.extend(of(y).iter().filter(|u| u.derived || explicit).map(|u| u.key));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The keys [`Keys::derived`] lists for every entity of this
    /// translation unit that has a unit of its own (not a part) in a
    /// declared group with a key in `keys` (strictly ascending), sorted,
    /// without duplicates: the units reached through an instantiation
    /// from such an entity (`spec/verify.md` §7.4, `consequence`). A key
    /// in `keys` that only a derived unit has names no entity here, so
    /// nothing is reached from it: a declaration cannot name a derived
    /// key into this list. Runs the walk once, as `derived` does.
    pub fn derived_from_keys(&mut self, keys: &[Digest]) -> Vec<Digest> {
        debug_assert!(keys.is_sorted(), "keys ascending");
        if keys.is_empty() || self.rules.refused().is_some() {
            return Vec::new();
        }
        let (input, rules, read_only, existing, existing_local, existing_openings) = (
            self.input,
            self.rules,
            self.read_only,
            self.existing,
            self.existing_local,
            self.existing_openings,
        );
        let written = self.written.get_or_insert_with(|| {
            let mut by: HashMap<DeclId, Vec<WalkUnit>> = HashMap::new();
            for u in
                walk_units(input, rules, read_only, existing, existing_local, existing_openings)
            {
                by.entry(u.entity).or_default().push(u);
            }
            by
        });
        // `!u.part` is implied by `!u.derived`: every part unit (resolved,
        // `default_argument`, operand, substitution) is written in a
        // derived group, and the walk only ever moves a unit into one
        // (test `wp288_every_part_unit_is_derived`). Kept to say which
        // unit names an entity: its own.
        let declared = |u: &WalkUnit| !u.derived && !u.part && keys.binary_search(&u.key).is_ok();
        let entities: Vec<DeclId> = written
            .iter()
            .filter(|(_, units)| units.iter().any(declared))
            .map(|(&e, _)| e)
            .collect();
        let mut out: Vec<Digest> = entities.into_iter().flat_map(|e| self.derived(e)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// `spec/verify.md` §2.1: the rule under which a post-image where `e`
    /// is declared `new_name` in the same scope has `e`'s key. Read from
    /// [`Keys::key`]: the rule's parents are both that key's parent (the
    /// same scope, in mapped terms; `c_linkage` for an entity with C
    /// language linkage, verify §2.3), its kind and discriminator the
    /// key's, its name `identifier(new_name)` and the name it is to be
    /// called by the key's.
    ///
    /// `new_name` must be an identifier as `slip declare` reads one
    /// (`[A-Za-z_][A-Za-z0-9_]*`, verify §2.3) and not the name `e` has.
    pub fn rename_rule(&mut self, e: DeclId, new_name: &[u8]) -> Result<Rule, NoKey> {
        // `invalid_argument` is judged first, as §7.5 rule 3 lists it,
        // from the text alone.
        if !is_identifier(new_name) {
            return Err(NoKey::BadName);
        }
        let k = self.key(e)?;
        match k.kind {
            KeyKind::Specialisation | KeyKind::PartialSpecialisation | KeyKind::Decomposition => {
                return Err(NoKey::NotRenamable);
            }
            _ => {}
        }
        let Name::Identifier(old) = &k.name else { return Err(NoKey::NotRenamable) };
        if old.as_slice() == new_name {
            return Err(NoKey::BadName);
        }
        Ok(Rule {
            parent: k.parent,
            kind: k.kind,
            name: Name::Identifier(new_name.to_vec()),
            disc: k.disc,
            to_parent: k.parent,
            to_name: k.name,
        })
    }

    /// Follows explicit/partial specialisations and deduction guides to their
    /// primary template entity for [`Keys::designator`].
    fn designator_target(w: &Walk<'_>, e: DeclId) -> DeclId {
        let ast = w.ast;
        let mut cur = w.entity(e);
        for _ in 0..64 {
            let r = w.representative(cur);
            if let Some((_, pi)) = ast.partial_spec_info(r) {
                let next = w.entity(pi.template);
                if next == cur {
                    break;
                }
                cur = next;
                continue;
            }
            if let Some((_, si)) = ast.spec_info(r) {
                let next = w.entity(si.template);
                if next == cur {
                    break;
                }
                cur = next;
                continue;
            }
            let guide = match ast.decls.get(r).kind() {
                DeclKind::CXXDeductionGuide => Some(r),
                DeclKind::FunctionTemplate => ast
                    .template_info(r)
                    .and_then(|ti| ti.pattern)
                    .filter(|&p| ast.decls.get(p).kind() == DeclKind::CXXDeductionGuide),
                _ => None,
            };
            if let Some(g) = guide
                && let DeclNameView::DeductionGuide(t) = ast.names.view(ast.decls.get(g).name())
            {
                let next = w.entity(t);
                if next == cur {
                    break;
                }
                cur = next;
                continue;
            }
            break;
        }
        cur
    }

    /// Builds the semantic enclosing namespace chain (outermost first) for
    /// [`Keys::designator`], memoising each canonical namespace's [`ScopeSeg`].
    fn designator_scope_chain(
        w: &mut Walk<'_>,
        ns_seg: &mut NsSegs,
        innermost_ns: Option<DeclId>,
    ) -> Option<Vec<ScopeSeg>> {
        let ast = w.ast;
        let mut scope: Vec<ScopeSeg> = Vec::new();
        let mut ns_cur = innermost_ns;
        for _ in 0..4096 {
            let Some(raw) = ns_cur else { break };
            let x = ast.redecl_context(raw);
            match ast.decls.get(x).kind() {
                DeclKind::TranslationUnit => break,
                DeclKind::Namespace => {
                    let nx = ast.primary_context(x);
                    let seg = ns_seg
                        .entry(nx)
                        .or_insert_with(|| {
                            let ns_redecls = w.redecls(nx);
                            // Pending Kiln request: `Ast::is_inline_namespace(entity)` beside
                            // `Ast::is_anonymous_namespace` (not public on `Ast` at pin `fba458ceb`;
                            // only `AstBuilder::is_inline_namespace` is private). Replace this
                            // redeclaration scan once Kiln exposes it.
                            let inline = ns_redecls.iter().any(|&d| {
                                ast.decls
                                    .namespace(d)
                                    .is_some_and(|nd| nd.flags & NamespaceData::INLINE != 0)
                            });
                            let unnamed = ast.decls.get(nx).name().is_empty()
                                || ns_redecls.iter().any(|&d| {
                                    ast.decls
                                        .namespace(d)
                                        .is_some_and(|nd| nd.flags & NamespaceData::ANONYMOUS != 0)
                                });
                            if unnamed {
                                Some(ScopeSeg::unnamed(inline))
                            } else if let DeclNameView::Identifier(sym) =
                                ast.names.view(ast.decls.get(nx).name())
                            {
                                let bytes = ast.symbols().as_str(sym).as_bytes().to_vec();
                                if bytes.is_empty() {
                                    Some(ScopeSeg::unnamed(inline))
                                } else {
                                    Some(ScopeSeg::named(bytes, inline))
                                }
                            } else {
                                None
                            }
                        })
                        .clone()?;
                    scope.push(seg);
                    ns_cur = ast.decls.get(nx).ctx();
                }
                _ => return None,
            }
        }
        scope.reverse();
        Some(scope)
    }

    /// The structured [`Designator`] of entity `e` (`224r` §1.2), built purely
    /// from Kiln AST records without inspecting or parsing any printed name.
    ///
    /// A using-declarator at namespace scope is designated by the namespace that
    /// holds it and the name it introduces (Kiln's name of the using-declaration,
    /// `plain_name`), `how = using_decl`: a qualified name of that namespace finds
    /// what it introduces (ruling on P-b's stop).
    ///
    /// Returns `None` for entities without a namespace-scope designator (class
    /// members, constructors, destructors, conversion functions, scoped
    /// enumerators, closures, unnamed types with no typedef/declarator,
    /// content-keyed units (using-directives and `using enum` among them),
    /// using-declarations at class or block scope, shadows, decompositions,
    /// bindings, and namespaces themselves).
    pub fn designator(&mut self, e: DeclId) -> Option<Designator> {
        Keys::designator_in(&mut self.w, &mut self.ns_seg, e)
    }

    /// [`Keys::designator`] on a walk of the caller's (`224r` §5: the one
    /// function behind `OwnershipEntry::designator` and
    /// `slip_digest::records::Record::designator`), with the caller's memo
    /// of namespace segments.
    pub(crate) fn designator_in(
        w: &mut Walk<'_>,
        ns_seg: &mut NsSegs,
        e: DeclId,
    ) -> Option<Designator> {
        let ast = w.ast;
        let cur = Keys::designator_target(w, e);

        let r = w.representative(cur);
        let node = ast.decls.get(r);
        let Role::Entity(kind) = info(node.kind()).role else {
            return None;
        };
        if !matches!(
            kind,
            KeyKind::Function
                | KeyKind::Variable
                | KeyKind::Class
                | KeyKind::Enumeration
                | KeyKind::Enumerator
                | KeyKind::Alias
                | KeyKind::ClassTemplate
                | KeyKind::FunctionTemplate
                | KeyKind::VariableTemplate
                | KeyKind::AliasTemplate
                | KeyKind::Concept
                | KeyKind::NamespaceAlias
                | KeyKind::UsingDeclaration
        ) {
            return None;
        }
        if ast.decls.record(r).is_some_and(|rec| rec.lambda.is_some())
            || crate::local::is_local_type(w, cur)
        {
            return None;
        }

        let block_first = w.is_local_extern(r);
        let redecls = w.redecls(cur);
        let is_undeclared_friend = |x: DeclId| -> bool {
            let f = ast.decls.get(x).misc().friend();
            if f != FriendKind::None {
                return f == FriendKind::Undeclared;
            }
            ast.template_info(x)
                .and_then(|ti| ti.pattern)
                .is_some_and(|p| ast.decls.get(p).misc().friend() == FriendKind::Undeclared)
        };
        let friend_first = !block_first
            && (w.friend_class(cur).is_some()
                || (!redecls.is_empty() && redecls.iter().all(|&x| is_undeclared_friend(x))));

        // Semantic enclosing namespace (`None` = global namespace; early `return None`
        // if the entity's scope is not a namespace).
        let innermost_ns = match designator_innermost_ns(ast, node.ctx(), kind, block_first)? {
            DesignatorNs::Global => None,
            DesignatorNs::In(ns) => Some(ns),
        };

        let scope = Keys::designator_scope_chain(w, ns_seg, innermost_ns)?;

        // Name and Kiln's simple-name spelling (no string operations on any printed name).
        let (name_decl, name) = match w.plain_name(r).ok()? {
            Some((n @ (Name::Identifier(_) | Name::Operator(_) | Name::LiteralOperator(_)), _)) => {
                (r, n)
            }
            Some(_) => return None,
            None => {
                if !matches!(kind, KeyKind::Class | KeyKind::Enumeration) {
                    return None;
                }
                let by = w.unnamed_tag_typedef_or_declarator(cur)?;
                match w.plain_name(by).ok()? {
                    Some((n @ Name::Identifier(_), _)) => (by, n),
                    _ => return None,
                }
            }
        };

        let mut spelling = String::new();
        AstNames::new(ast).write_name(name_decl, &mut spelling);
        if spelling.is_empty() {
            return None;
        }
        let how = if kind == KeyKind::UsingDeclaration {
            DesignatorHow::UsingDecl
        } else if block_first {
            DesignatorHow::BlockFirst
        } else if friend_first {
            DesignatorHow::FriendFirst
        } else {
            DesignatorHow::Declared
        };
        let des = Designator { scope, name, spelling: spelling.into_bytes(), how };
        des.validate().ok()?;
        Some(des)
    }
}

/// Semantic enclosing namespace for [`Keys::designator`].
enum DesignatorNs {
    Global,
    In(DeclId),
}

/// Innermost semantic enclosing namespace for [`Keys::designator`], or `None`
/// if the entity does not live at namespace scope (has no designator).
fn designator_innermost_ns(
    ast: &slip_kiln::kiln::ast::Ast,
    mut c: Option<DeclId>,
    kind: KeyKind,
    block_first: bool,
) -> Option<DesignatorNs> {
    if kind == KeyKind::Enumerator {
        let enum_decl = c?;
        if ast.decls.get(enum_decl).kind() != DeclKind::Enum || !ast.is_transparent(enum_decl) {
            return None;
        }
        c = ast.decls.get(enum_decl).ctx();
    }
    if block_first {
        // KR19 item 13: climb through functions, classes and transparent scopes
        // to the innermost enclosing namespace until Kiln exposes
        // `Ast::enclosing_namespace`.
        let mut found = DesignatorNs::Global;
        for _ in 0..4096 {
            let Some(raw) = c else { break };
            let x = ast.redecl_context(raw);
            match ast.decls.get(x).kind() {
                DeclKind::TranslationUnit => break,
                DeclKind::Namespace => {
                    found = DesignatorNs::In(ast.primary_context(x));
                    break;
                }
                _ => c = ast.decls.get(x).ctx(),
            }
        }
        return Some(found);
    }
    let Some(raw) = c else {
        return Some(DesignatorNs::Global);
    };
    let x = ast.redecl_context(raw);
    match ast.decls.get(x).kind() {
        DeclKind::TranslationUnit => Some(DesignatorNs::Global),
        DeclKind::Namespace => Some(DesignatorNs::In(ast.primary_context(x))),
        _ => None,
    }
}

/// `[A-Za-z_][A-Za-z0-9_]*`.
fn is_identifier(n: &[u8]) -> bool {
    match n.split_first() {
        Some((&first, rest)) => {
            (first.is_ascii_alphabetic() || first == b'_')
                && rest.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
        }
        None => false,
    }
}

/// For every entity, the entities whose origin it is: a specialisation
/// from its template (and from the pattern it was instantiated from), a
/// member of a specialisation from the member it was instantiated from,
/// anything Kiln records an `instantiated_from` for from that; a member
/// from its class, semantic and lexical; a local type from its owner;
/// the holding variable of a tuple-like binding from the binding; and
/// the unnamed object of an anonymous class from the class.
fn build_origins(w: &Walk<'_>) -> HashMap<DeclId, Vec<DeclId>> {
    let ast = w.ast;
    let mut edges: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
    let mut add = |from: DeclId, to: DeclId| {
        let from = w.entity(from);
        if from != to {
            let v = edges.entry(from).or_default();
            if !v.contains(&to) {
                v.push(to);
            }
        }
    };
    for d in ast.decls.ids() {
        let x = w.entity(d);
        if let Some((_, s)) = ast.spec_info(d) {
            add(s.template, x);
            add(s.from, x);
        }
        if let Some((_, m)) = ast.member_spec_info(d) {
            add(m.instantiated_from, x);
        }
        if let Some(p) = ast.templates.instantiated_from_map(d) {
            add(p, x);
        }
        let n = ast.decls.get(d);
        for c in [n.ctx(), ast.decls.lexical_ctx(d)].into_iter().flatten() {
            if ast.decls.record(c).is_some() {
                add(c, x);
            }
        }
        if crate::local::is_local_type(w, d)
            && let Some(o) = crate::local::owner(w, d)
        {
            add(o, x);
        }
        if let Some(&h) = ast.decls.cold.binding_var.get(d) {
            add(d, w.entity(h));
        }
        if matches!(n.kind(), DeclKind::Var | DeclKind::Field)
            && !matches!(ast.names.view(n.name()), DeclNameView::Identifier(s) if !ast.symbols().as_str(s).is_empty())
            && let Some(r) = n.ty().and_then(|q| ast.types.as_record(ast.types.canonical(q)))
        {
            add(r, x);
        }
    }
    edges
}

/// One unit the walk writes (the order unit left out), as
/// [`walk_units`] gives it.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkUnit {
    /// The entity (for a resolved, `default_argument`, operand or
    /// substitution unit, its owner).
    pub entity: DeclId,
    pub key: Digest,
    /// In a derived group (digest §2.2).
    pub derived: bool,
    /// A resolved, `default_argument`, operand or substitution unit.
    pub part: bool,
    /// For an entity's own unit, the cause the walk's `Walk::key` gives
    /// its key (`KeyRes::Key { cause }`), read from the walk's own memo
    /// once it has written every unit.
    pub key_cause: Option<Cause>,
}

/// The redeclaration-chain head for the digest unit. Promote a template
/// pattern to its template. A first pattern friend can share a unit with
/// a separate chain that has a written declaration. An instantiation-only
/// chain has its own derived unit (§2.2) and leaves the pattern's unit in
/// place even when Kiln identifies the two chains as one entity.
#[must_use]
pub fn entity(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> DeclId {
    let d = ast.described_template(d).unwrap_or(d);
    let key = ast.entity_key(d);
    let Some(chain) = ast.pattern_friend_declared(key) else { return key };
    if ast.first(d) == chain && !ast.is_pattern_friend_link(d) {
        return chain;
    }

    // A template's redeclarations and instantiation origins are recorded
    // on its pattern. The first declaration can be instantiated even when
    // a later declaration in the chain is written in the namespace.
    let pattern = ast.template_info(chain).and_then(|i| i.pattern).unwrap_or(chain);
    if ast.redecls_of(pattern).any(|r| ast.instantiated_from(r).is_none()) { chain } else { key }
}

/// Maps a class-, function-, or variable-template instantiation (implicit,
/// explicit, or undeclared — everything except an explicit specialisation or
/// partial specialisation) to its primary template entity (`09` §2 & §4 S2,
/// W4 & WA3).
fn canonical_unit_entity(
    ast: &slip_kiln::kiln::ast::Ast,
    entity: &dyn Fn(DeclId) -> DeclId,
    cur: DeclId,
) -> DeclId {
    if let Some((_, si)) = ast.spec_info(cur)
        && si.kind != SpecKind::ExplicitSpecialization
        && matches!(
            ast.decls.get(si.template).kind(),
            DeclKind::ClassTemplate | DeclKind::FunctionTemplate | DeclKind::VarTemplate
        )
    {
        return entity(si.template);
    }
    cur
}

/// Returns the enclosing namespace-scope unit entity (`09` §2) for declaration
/// `d`: walks up the semantic parent chain (`Decl::ctx()`) through enclosing
/// classes, enums and nested scopes until the semantic parent is a `Namespace`
/// or `TranslationUnit` (treating transparent `LinkageSpec` / `Export` wrappers
/// at namespace scope as transparent), and maps class-template instantiations
/// (implicit or explicit) to their primary template's unit (W4; explicit and
/// partial specialisations stay their own units under S7).
///
/// `entity` gives the entity of a declaration ([`entity`], or [`Keys::entity`] of
/// a walk): so a reader with no keys can ask too (an argument-dependent route's
/// bringer's carrier, WP-398).
#[must_use]
pub fn namespace_scope_unit_by(
    ast: &slip_kiln::kiln::ast::Ast,
    entity: &dyn Fn(DeclId) -> DeclId,
    d: DeclId,
) -> DeclId {
    let mut cur = entity(d);
    // MF-H1 (FR8): an entity first declared at block scope (`extern int x;`, `int h();`
    // in a function body) is a member of the innermost enclosing namespace, its own unit
    // in every observer whatever the declaration order; its tie to the function it is
    // declared in is `slip_refactor`'s `block_scope_ties`.
    if ast.is_block_scope_extern(cur) {
        return cur;
    }
    // SF-H1 (FR8): a member of an anonymous union or struct (an `IndirectField`, which a
    // namespace-scope `static union { int au; };` puts in the namespace) is written by the
    // anonymous record's text: its unit is that record's (the outermost one, for a nested
    // anonymous union), never its own.
    if ast.decls.get(cur).kind() == DeclKind::IndirectField
        && let Some(field) = ast.lists.iter::<DeclId>(ast.indirect_field_chain(cur)).last()
    {
        cur = field;
    }
    for _ in 0..256 {
        let Some(parent) = ast.decls.get(cur).ctx() else {
            return canonical_unit_entity(ast, entity, cur);
        };
        let parent_ent = entity(parent);
        match ast.decls.get(parent_ent).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => {
                return canonical_unit_entity(ast, entity, cur);
            }
            DeclKind::LinkageSpec | DeclKind::Export => {
                // Transparent iff the linkage spec itself sits at namespace/TU scope.
                // Re-derives Kiln's private `Ast::is_file_context` (Kiln request sent
                // to make `is_file_context` public; replace this check once exposed).
                let mut check = ast.decls.get(parent_ent).ctx();
                let mut at_ns_scope = false;
                for _ in 0..64 {
                    let Some(p) = check else { break };
                    match ast.decls.get(p).kind() {
                        DeclKind::Namespace | DeclKind::TranslationUnit => {
                            at_ns_scope = true;
                            break;
                        }
                        DeclKind::LinkageSpec | DeclKind::Export => {
                            check = ast.decls.get(p).ctx();
                        }
                        _ => break,
                    }
                }
                if at_ns_scope {
                    return canonical_unit_entity(ast, entity, cur);
                }
                cur = parent_ent;
            }
            _ => {
                cur = parent_ent;
            }
        }
    }
    canonical_unit_entity(ast, entity, cur)
}

/// Whether `e` is local to its translation unit (`spec/model.md` §3.1), the
/// one answer to that question: Kiln's `Ast::linkage` decides where it says
/// internal or external. An entity in an unnamed namespace with external
/// linkage (a function or variable with C language linkage, which is one
/// entity in every translation unit that declares it) is not local (WP-991).
/// An entity with no linkage of its own (a using-declaration, a typedef) is
/// local inside an unnamed namespace (`Ast::in_anonymous_namespace`).
#[must_use]
pub fn is_tu_local(ast: &slip_kiln::kiln::ast::Ast, e: DeclId) -> bool {
    use slip_kiln::kiln::ast::linkage::Linkage;
    match ast.linkage(e) {
        Linkage::Internal => true,
        Linkage::External => false,
        Linkage::None | Linkage::Module => ast.in_anonymous_namespace(e),
    }
}

/// The deduction guide that `d` is, that `d` is the function template of, or
/// that `d` is a specialisation of either of.
fn guide_of(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> Option<DeclId> {
    let template = ast.spec_info(d).map_or(d, |(_, spec)| spec.template);
    let guide = ast.template_info(template).and_then(|t| t.pattern).unwrap_or(template);
    (ast.decls.get(guide).kind() == DeclKind::CXXDeductionGuide).then_some(guide)
}

/// Whether `d` is a deduction guide that Kiln marks `IMPLICIT`, the function
/// template of one, or a specialisation of either: one made from a
/// constructor, for an aggregate or as the copy deduction candidate, or
/// formed from such a guide. What the digest itself decides about a guide goes
/// by this mark (`owned`, `operands::ledger`, `bodies`). Which guides have no
/// text is [`is_made_guide`].
pub(crate) fn is_marked_guide(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> bool {
    guide_of(ast, d).is_some_and(|guide| ast.decls.get(guide).has(DeclFlags::IMPLICIT))
}

/// Whether `d` is a deduction guide that Kiln made, the function template of
/// one, or a specialisation of either (WP-993): no source text declares it.
/// The one answer to that question.
///
/// Most have a mark ([`is_marked_guide`]). A guide that Kiln forms from
/// another guide, for an alias template or for a class that inherits
/// constructors, has the mark of that other guide, so one formed from a
/// written guide has none. Its link to the guide it was formed from tells it
/// apart. A written guide that is instantiated with the class around it has
/// a link of another kind, as a member of a specialisation: that one is text.
#[must_use]
pub fn is_made_guide(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> bool {
    guide_of(ast, d).is_some_and(|guide| {
        is_marked_guide(ast, guide)
            || ast
                .templates
                .instantiated_from_map(guide)
                .is_some_and(|from| ast.decls.get(from).kind() == DeclKind::CXXDeductionGuide)
    })
}

/// Whether declarations of `kind` have no ownership row of their own:
/// using-shadows and what is keyed by its content. A plan reads its units
/// from those rows, so it moves such a declaration only with the text
/// around it.
#[must_use]
pub fn no_ownership_row(kind: DeclKind) -> bool {
    matches!(
        kind,
        DeclKind::UsingShadow
            | DeclKind::ConstructorUsingShadow
            | DeclKind::UsingDirective
            | DeclKind::StaticAssert
            | DeclKind::FileScopeAsm
            | DeclKind::ConstevalBlock
            | DeclKind::UsingEnum
    )
}

/// A digest unit's pre-image key returned by [`Keys::keepable_unit_key`]:
/// its raw `KeyId`, `KeyKind`, and (for TU-local units) the declaring file that
/// `unit_id_of` hashes into `local_unit_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepableUnitKey {
    pub id: Digest,
    pub kind: KeyKind,
    pub local_file: Option<Vec<u8>>,
}

/// Why a unit has no unit id ([`Keys::unit_id`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoUnitId {
    /// It has no `KeyId` ([`Keys::key_id`]'s reason).
    Key(NoKey),
    /// A TU-local unit whose first declaration is in no file (no subject
    /// path that is a file path): nothing names it.
    NoFile,
}

/// A unit's **unit id** (`spec/model.md` §3.1), the one function that gives
/// it (review of P-b, finding 1): the fold's unit keys ([`Keys::unit_id`],
/// `slip_refactor`'s `relocate::unit_key_why`) and `slip declare` / `slip
/// units` (`records::Record::unit_id`) both take it from here. `raw` is the
/// `KeyId` of `e`'s entity. A unit that is not TU-local ([`is_tu_local`]) is
/// its `KeyId`; a TU-local one is `local_unit_key(KeyId, file)`, `file` the
/// subject path of the expansion file of its **first declaration in this
/// translation unit** (Kiln's declaration order: the entity,
/// `Walk::entity`). So a header-declared `static` defined in two `.cpp`
/// files is one unit id, the header's: its declaration text is shared. The
/// pair is the id and, for a TU-local unit, that file; `None` for a TU-local
/// unit declared in no file.
pub(crate) fn unit_id_of(
    w: &Walk<'_>,
    e: DeclId,
    raw: Digest,
) -> Option<(Digest, Option<Vec<u8>>)> {
    let e = w.entity(e);
    if !is_tu_local(w.ast, e) {
        return Some((raw, None));
    }
    let file = w.decl_file(e).filter(|p| slip_model::transform::is_file_path(p))?;
    Some((slip_model::migrate::local_unit_key(&raw, &file), Some(file)))
}

/// Every unit of the walk of `input` under `rules` but the order unit,
/// in the order the walk wrote them. The oracle of `tests/api_keys.rs`
/// (tests 1 and 3), and what [`Keys::derived`] lists from: the walk's
/// `Written` records, which are not public otherwise. Runs the whole
/// walk; changes no digest.
#[doc(hidden)]
pub fn walk_units(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: crate::ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
) -> Vec<WalkUnit> {
    let options = crate::Options {
        rules,
        read_only,
        existing,
        existing_local,
        existing_openings,
        detail: crate::Detail::None,
        names: false,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    };
    crate::walk::run_with(input, &options, |w, written, _| {
        written
            .iter()
            .filter_map(|u| {
                let entity = u.entity?;
                let part = u.resolved().is_some()
                    || u.default_argument().is_some()
                    || u.operands.is_some()
                    || u.substitution().is_some()
                    || u.nominee().is_some();
                let key_cause = match (part, w.key(entity)) {
                    (false, KeyRes::Key { cause, .. }) => cause,
                    _ => None,
                };
                Some(WalkUnit {
                    entity,
                    key: u.key,
                    derived: u.class == GroupClass::Derived,
                    part,
                    key_cause,
                })
            })
            .collect()
    })
}
