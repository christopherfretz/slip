//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3, WP-222 FR1).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from the
//! already-run `slip_digest::Output` (MF2: no second `slip_digest::digest`
//! call), resolves each entry directly from its carried `entity: DeclId` via
//! the pre-image `Keys` (WP-222 FR1: no re-keying under rules, no location/name
//! heuristics, fail closed with `unit_unknown: ownership_unkeyed` when an entity
//! has no pre-image key), and records:
//! - explicit/partial specialisations under `--from` classified by `Keys::owned` (SF1),
//! - written deduction guides under `--from` classified by `Keys::owned` of their
//!   template (S1), and
//! - internal-linkage namespace-scope entities under `--from` (including entities
//!   in unnamed namespaces and read-only files that are in no program-wide list; W3), and
//! - owned namespace-scope units under `--from` in no program-wide list (a namespace
//!   alias, a using-declaration, a function of C language linkage; WP-193 SF-D1).

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::FixedAs;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::written_refs::{QualLink, REF_INEXACT, RefRole, range_fault};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::source::SourceManager;
use slip_model::Digest;
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::{FileClass, is_file_path};

use super::{
    FileCache, FriendTies, NsCache, SpellTier, Spelled, deduction_guide_template,
    is_internal_linkage, is_synthetic_or_invalid, members, namespace_scope_unit, unit_key,
};

/// Design 254r §1.2 (P2): whether the text that binds a declaration to `--from` can be
/// rewritten, from the spelling of its **binding tokens** (never an expansion location).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Binding {
    /// Every binding token is a plain token of an owned file: the declaration moves.
    Editable,
    /// Some binding token is spelled in a `--rebuilt` file (a file token there, a token
    /// of a macro body defined there, or a token pasted by a macro defined there): `S1g`.
    Rebuilt,
    /// Otherwise some binding token is not a plain owned file token (a macro body, an
    /// argument, a pasted token, a read-only file, or no listed file wrote it): a named
    /// refusal (`macro_body` for an opening today; K2's declarator arm is WP-249).
    Uneditable,
}

/// Design 254r2 §2.3, `W`: the class of the file a root opening lies in, the expansion
/// file of its start ([`super::blocks::opening_start`] over `decl_extents` `full`; P1's
/// reading): the file's [`FileClass`] (an unlisted file is `ReadOnly`), or `NoFile`
/// when the start has no file location. `ReadOnly` and `NoFile` are one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpeningFile {
    Owned,
    Rebuilt,
    ReadOnly,
    NoFile,
}

/// The name of an opening that is Slip's to edit (design 254r2 §2.3, `Owned(·)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OwnedName {
    /// Every name token on the `--from` chain is a plain owned file token: planned,
    /// renamed or split.
    Editable,
    /// Some name token is not: the owned path's `macro_body` block refusal.
    Uneditable,
}

/// Design 254r2 §2.3: the one answer to "is this root `--from` opening Slip's to edit".
/// The fact (`rebuilt_root_units`, the declaration loop), the H check and the block
/// planner match on this and on nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpeningClass {
    /// Slip edits no byte of it: every unit in it has bit 5 (`S1g` under `Unwired`) and
    /// `check_rebuilt_root_h` runs on it.
    RebuiltRoot,
    /// The owned path, unchanged.
    Owned(OwnedName),
    /// Not planned and not `S1g`: its units are P1's.
    Foreign,
}

/// Design 254r2 §2.2: whether a written-ref row's role is declarative (a binding walked
/// by B-qual) or a reference (design 195-K). Exhaustive, no wildcard arm: a role added in
/// Kiln stops Slip's build until it is classed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowRoleClass {
    /// `Redecl`, `SpecTarget`, `Elaborated`: binds through its qualifier and enclosing
    /// opening.
    Declarative,
    /// Not a binding: a reference (design 195-K).
    Reference,
}

/// Design 254r2 §2.2's exhaustive role classification (no `_` arm).
pub(super) fn classify_ref_role(role: RefRole) -> RowRoleClass {
    match role {
        RefRole::Redecl | RefRole::SpecTarget | RefRole::Elaborated => RowRoleClass::Declarative,
        RefRole::Nns
        | RefRole::Expr
        | RefRole::Member
        | RefRole::Type
        | RefRole::Template
        | RefRole::Base
        | RefRole::MemInit
        | RefRole::UsingDecl
        | RefRole::UsingDirective
        | RefRole::NamespaceAlias
        | RefRole::Concept
        | RefRole::Designator
        | RefRole::Operator
        | RefRole::UdSuffix
        | RefRole::Label => RowRoleClass::Reference,
    }
}

/// Design 254r2 §2.3's table over `N` (the name tokens' [`Binding`]) × `W`
/// ([`OpeningFile`]). Total: every cell is named.
pub(super) fn opening_table(n: Binding, w: OpeningFile) -> OpeningClass {
    match (n, w) {
        (Binding::Rebuilt, _) | (_, OpeningFile::Rebuilt) => OpeningClass::RebuiltRoot,
        (Binding::Editable, OpeningFile::Owned) => OpeningClass::Owned(OwnedName::Editable),
        (Binding::Uneditable, OpeningFile::Owned) => OpeningClass::Owned(OwnedName::Uneditable),
        (Binding::Editable | Binding::Uneditable, OpeningFile::ReadOnly | OpeningFile::NoFile) => {
            OpeningClass::Foreign
        }
    }
}

/// One answer to P2 for every caller (design 254r2 §2.1): the opening class per root
/// `--from` opening, memoised, and the B-qual walk over Kiln's written-ref table.
pub(super) struct Bindings<'u> {
    pp: Option<&'u PpRecord>,
    openings: HashMap<DeclId, OpeningClass>,
}

/// What [`Bindings::bound_rows`] found (design 254r2 §2.2).
#[derive(Default)]
pub(super) struct BoundRows {
    /// Every entity (and unit) a `Rebuilt` declarative row holds.
    pub(super) held: HashSet<DeclId>,
    /// `Rebuilt` rows whose held set is empty (`m4.own.bqual_unattributed`).
    pub(super) unattributed: u64,
}

impl<'u> Bindings<'u> {
    pub(super) fn new(pp: Option<&'u PpRecord>) -> Self {
        Bindings { pp, openings: HashMap::new() }
    }

    /// Design 254r2 §2.3: the class of root `--from` opening `root`, from `N` (the name
    /// token of each opening on the `--from` chain, from `root` outwards; `kiln_ast`
    /// `NamespaceDef.name`) and `W` (the class of the expansion file of its start).
    pub(super) fn opening_class(
        &mut self,
        ast: &Ast,
        sm: &SourceManager,
        root: DeclId,
        ns_cache: &mut NsCache<'_>,
        file_cache: &mut FileCache<'_>,
    ) -> OpeningClass {
        if let Some(&c) = self.openings.get(&root) {
            return c;
        }
        let mut tokens: Vec<Spelled> = Vec::new();
        let mut cur = Some(root);
        for _ in 0..64 {
            let Some(p) = cur else { break };
            if !ns_cache.on_from_chain(ast, p) {
                break;
            }
            match ast.namespace_def(p).and_then(|def| def.name) {
                Some(name) => tokens.push(file_cache.spelled_class(sm, self.pp, name.lo)),
                None => tokens.push(Spelled::Outside),
            }
            // The enclosing opening of the chain, through linkage specifications and
            // `export` blocks.
            let mut up = ast.decls.lexical_ctx(p);
            while let Some(u) = up
                && matches!(ast.decls.get(u).kind(), DeclKind::LinkageSpec | DeclKind::Export)
            {
                up = ast.decls.lexical_ctx(u);
            }
            cur = up.filter(|&u| ast.decls.get(u).kind() == DeclKind::Namespace);
        }
        let n = decide(tokens);
        let w = match ast
            .decl_extents
            .get(root)
            .and_then(|ext| super::blocks::opening_start(sm, ext.full))
        {
            None => OpeningFile::NoFile,
            Some((f, _)) => match file_cache.class(f) {
                FileClass::Owned => OpeningFile::Owned,
                FileClass::Rebuilt => OpeningFile::Rebuilt,
                FileClass::ReadOnly => OpeningFile::ReadOnly,
            },
        };
        let c = opening_table(n, w);
        self.openings.insert(root, c);
        c
    }

    /// The root `--from` opening that lexically encloses `start` (`start` itself when it
    /// is one), through nested openings, classes, functions, linkage specifications.
    pub(super) fn enclosing_root(
        ast: &Ast,
        start: DeclId,
        ns_cache: &mut NsCache<'_>,
    ) -> Option<DeclId> {
        let mut cur = Some(start);
        for _ in 0..256 {
            let p = cur?;
            match ast.decls.get(p).kind() {
                DeclKind::Namespace if ns_cache.is_from_root(ast, p) => return Some(p),
                DeclKind::TranslationUnit => return None,
                _ => {}
            }
            cur = ast.decls.lexical_ctx(p);
        }
        None
    }

    /// Whether declaration `d` lies lexically inside a root `--from` opening of class
    /// `RebuiltRoot` (design 254r2 §2.1, the second source).
    pub(super) fn in_rebuilt_root(
        &mut self,
        ast: &Ast,
        sm: &SourceManager,
        d: DeclId,
        ns_cache: &mut NsCache<'_>,
        file_cache: &mut FileCache<'_>,
    ) -> bool {
        Self::enclosing_root(ast, d, ns_cache).is_some_and(|root| {
            self.opening_class(ast, sm, root, ns_cache, file_cache) == OpeningClass::RebuiltRoot
        })
    }

    /// Design 254r2 §2.2 (B-qual): every row of Kiln's written-ref table, once, classed
    /// by an exhaustive match on its role. A declarative row (`Redecl`, `SpecTarget`,
    /// `Elaborated`) binds its entity through its qualifier's `--from` chain components
    /// and through the root `--from` opening that lexically encloses it; when any of
    /// those is rebuilt, the row holds (a) its entity and that entity's unit, (b) the
    /// unit of every non-namespace qualifier component under `--from`, (c) for a
    /// `SpecTarget` row, each holder that specializes its entity (precision only). No
    /// declaration is consulted to decide whether a row is seen.
    pub(super) fn bound_rows(
        &mut self,
        ast: &Ast,
        sm: &SourceManager,
        keys: &Keys<'_>,
        ns_cache: &mut NsCache<'_>,
        file_cache: &mut FileCache<'_>,
    ) -> BoundRows {
        let refs = &ast.written_refs;
        let mut out = BoundRows::default();
        for (id, r) in refs.iter() {
            match classify_ref_role(r.role) {
                RowRoleClass::Declarative => {}
                RowRoleClass::Reference => continue,
            }
            // 1. Qualifier tokens: the components naming a namespace on the `--from`
            // chain; they count only when one of them is the `--from` namespace itself.
            let mut chain: Vec<Spelled> = Vec::new();
            let mut names_from = false;
            let mut classes: Vec<DeclId> = Vec::new();
            let mut link = r.qualifier.link();
            for _ in 0..64 {
                let QualLink::Entry(q) = link else { break };
                let qr = refs.get(q);
                if let Some(c) = qr.entity {
                    if ns_cache.on_from_chain(ast, c) {
                        names_from |= ns_cache.is_from_root(ast, c);
                        let exact =
                            qr.flags & REF_INEXACT == 0 && range_fault(sm, qr.range).is_none();
                        chain.push(if exact {
                            file_cache.spelled_class(sm, self.pp, qr.range.lo)
                        } else {
                            Spelled::Outside
                        });
                    } else if ast.decls.get(c).kind() != DeclKind::Namespace
                        && ns_cache.under_from(ast, c)
                    {
                        classes.push(c);
                    }
                }
                link = qr.qualifier.link();
            }
            if !names_from {
                chain.clear();
            }
            // 2. The root `--from` opening that lexically encloses the row, when the
            // row's entity is under `--from`.
            let entity = r.entity.filter(|&e| ns_cache.under_from(ast, e));
            let opening = match (entity, r.enclosing) {
                (Some(_), Some(enc)) => Self::enclosing_root(ast, enc, ns_cache),
                _ => None,
            };
            // 3. Neither: the row is not bound by this text.
            if chain.is_empty() && opening.is_none() {
                continue;
            }
            // 4. The class; only `Rebuilt` is consumed here (K2, WP-249, reads the rest).
            let rebuilt = chain.iter().any(|t| matches!(t, Spelled::In(FileClass::Rebuilt, _)))
                || opening.is_some_and(|o| {
                    self.opening_class(ast, sm, o, ns_cache, file_cache)
                        == OpeningClass::RebuiltRoot
                });
            if !rebuilt {
                continue;
            }
            // 5. The held entities. None at all: the row names nothing under `--from`
            // (a diagnosed declarator); counted, never guessed.
            if entity.is_none() && classes.is_empty() {
                out.unattributed = out.unattributed.saturating_add(1);
                continue;
            }
            if let Some(e) = entity {
                out.held.insert(keys.entity(e));
                out.held.insert(namespace_scope_unit(ast, keys, e));
            }
            for c in classes {
                out.held.insert(namespace_scope_unit(ast, keys, c));
            }
            if r.role == RefRole::SpecTarget
                && let Some(t) = entity
            {
                let t = keys.entity(t);
                for &h in refs.holders(id) {
                    let template = ast
                        .spec_info(h)
                        .map(|(_, si)| si.template)
                        .or_else(|| ast.partial_spec_info(h).map(|(_, pi)| pi.template));
                    if template.is_some_and(|x| keys.entity(x) == t) {
                        out.held.insert(keys.entity(h));
                        out.held.insert(namespace_scope_unit(ast, keys, h));
                    }
                }
            }
        }
        out
    }
}

/// Design 254r §1.2 rows 2–4 over the spelling of every binding token: any rebuilt one
/// holds (`S1g`); otherwise any that is not a plain owned file token refuses; otherwise
/// the declaration moves. No binding token at all is `Uneditable` (fail closed).
fn decide(tokens: impl IntoIterator<Item = Spelled>) -> Binding {
    let mut any = false;
    let mut editable = true;
    for t in tokens {
        any = true;
        match t {
            Spelled::In(FileClass::Rebuilt, _) => return Binding::Rebuilt,
            Spelled::In(FileClass::Owned, SpellTier::File) => {}
            _ => editable = false,
        }
    }
    if any && editable { Binding::Editable } else { Binding::Uneditable }
}

#[derive(Default)]
struct PerFileOwnership {
    entities: BTreeMap<Digest, OwnershipEntry>,
    local: BTreeMap<Digest, OwnershipEntry>,
}

/// Named extract-error prefix when a `made` or `fixed` (`FixedAs::M`) entity
/// carried by `slip_digest::Output` has no pre-image key (WP-222 FR1 F2).
pub(super) const OWNERSHIP_UNKEYED: &str = "unit_unknown: ownership_unkeyed";

/// Output of [`collect`]: per-file ownership facts plus the N4 counter of
/// declarations in unlisted files that could not be keyed.
pub(super) struct Collected {
    pub(super) rows: BTreeMap<Vec<u8>, OwnershipFact>,
    pub(super) unlisted_unkeyed: u64,
    /// Design 254r2 §2.1: every entity whose binding text is rebuilt, from the three
    /// sources (a rebuilt root's units, the declarations lexically in one, the
    /// declarative rows); read by every consumer of bit 5, [`add_link_endpoints`] too.
    pub(super) rebuilt_bound: HashSet<DeclId>,
    /// `m4.own.bqual_unattributed`: rebuilt declarative rows that hold nothing.
    pub(super) bqual_unattributed: u64,
}

#[allow(
    clippy::too_many_lines,
    reason = "merges made/fixed lists with template specialisations, guides, and internal units"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<Collected, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut bindings = Bindings::new(unit.pp_record());
    let bindings = &mut bindings;

    // Single fast pass over AST declarations filtered in O(1) by `ns_cache.under_from`:
    // - Skip `Namespace` and non-entity decl kinds (MF2': avoids O(openings^2) re-keying).
    // - Record per-entity `rebuilt_bound` (design 254r2 §2.1): the entity, and its unit,
    //   of every declaration lexically inside a root `--from` opening whose class is
    //   `RebuiltRoot` ([`Bindings::opening_class`]). The declarative rows (B-qual) are the
    //   third source, walked over Kiln's written-ref table ([`Bindings::bound_rows`]), never
    //   from a declaration.
    // - Content-keyed and using-shadow units are not keyed here: the units of a rebuilt
    //   root opening come from the one enumerator of an opening's units
    //   (`members::rebuilt_root_units`, design 254r §3.2) below.
    // - Record `unlisted_decls` for any declaration under `--from` in a file covered by
    //   none of `--owned`, `--readonly`, or `--rebuilt` (OWN-G2), so unlisted declaring
    //   files are never hidden when another read-only file declared the same entity first.
    // - Collect candidate explicit/partial specialisations (SF1), written deduction
    //   guides (S1), internal-linkage namespace-scope entities (W3 & MF-B), and owned
    //   plain units (SF-D1) to merge after `made`/`fixed`.
    let mut rebuilt_bound: HashSet<DeclId> = HashSet::new();
    let mut extra_candidates: Vec<(DeclId, DeclId, bool, Option<DeclId>)> = Vec::new();
    let mut seen_extra: HashSet<DeclId> = HashSet::new();
    let mut unlisted_decls: Vec<(slip_kiln::kiln::source::FileId, DeclId, DeclId)> = Vec::new();
    let mut seen_unlisted: HashSet<(slip_kiln::kiln::source::FileId, DeclId)> = HashSet::new();

    // Design 254r §3.2: the units of every root `--from` opening of class `RebuiltRoot`,
    // by the same enumerator as an owned opening's members (the first source).
    // Its `unjudged` units (no key) are recorded nowhere: H-M fails closed on them
    // (WP-254 T-B2, `h_unjudged`).
    let rebuilt_units =
        members::rebuilt_root_units(ast, sm, keys, ns_cache, file_cache, bindings).units;
    for u in &rebuilt_units {
        rebuilt_bound.insert(u.entity);
    }
    // Design 254r2 §2.2: the declarative rows (the third source).
    let bound = bindings.bound_rows(ast, sm, keys, ns_cache, file_cache);
    rebuilt_bound.extend(bound.held);

    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        // Using-shadows and content-keyed units (`UsingDirective`, `StaticAssert`,
        // `FileScopeAsm`, `ConstevalBlock`, `UsingEnum`) have no ownership row of their
        // own; a rebuilt root's are recorded from `rebuilt_units` (design 254r §3.2).
        if matches!(
            kind,
            DeclKind::UsingShadow
                | DeclKind::ConstructorUsingShadow
                | DeclKind::UsingDirective
                | DeclKind::StaticAssert
                | DeclKind::FileScopeAsm
                | DeclKind::ConstevalBlock
                | DeclKind::UsingEnum
        ) {
            continue;
        }
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::LinkageSpec
        ) || is_skipped_row(ast, kind, d)
        {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let e = keys.entity(d);
        // The second source: a declaration lexically inside a rebuilt root.
        if bindings.in_rebuilt_root(ast, sm, d, ns_cache, file_cache) {
            rebuilt_bound.insert(e);
            let u = namespace_scope_unit(ast, keys, d);
            rebuilt_bound.insert(u);
        }
        if let Some((fid, FileClass::ReadOnly)) =
            file_cache.expansion_class(sm, ast.decls.get(d).loc())
            && !file_cache.is_listed(fid)
            && seen_unlisted.insert((fid, e))
        {
            unlisted_decls.push((fid, d, e));
        }
        let is_spec =
            ast.spec_info(d).is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
                || ast.partial_spec_info(d).is_some();
        let guide_template = deduction_guide_template(ast, d);
        let is_guide = guide_template.is_some();
        // WP-232: an internal-linkage namespace-scope anonymous union's `IndirectField`
        // (e.g. `namespace { union { T s2; int k2; }; }`) is not listed in `made`/`fixed`
        // (it is TU-local) and its `namespace_scope_unit` is the anonymous union record,
        // not itself; record it in `local` with `is_unit = false, unit = Some(union_key)`
        // just as `made` records external-linkage `static union` `IndirectField`s in
        // `entities`, so SF-I2 keeps it whenever its union stays.
        let is_ns_indirect_field = kind == DeclKind::IndirectField
            && ast.decls.get(d).ctx().is_some_and(|c| {
                matches!(
                    ast.decls.get(c).kind(),
                    DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
                )
            });
        let is_internal_unit = is_internal_linkage(ast, e)
            && (namespace_scope_unit(ast, keys, d) == e || is_ns_indirect_field);
        // SF-D1 (WP-193 FR4): an owned namespace-scope unit the digest lists in neither
        // `made` nor `fixed` (a namespace alias, a using-declaration, a function of C
        // language linkage, whose keys no rule changes) can still be a mover a pin names:
        // record it under its name, so the policy resolver finds `stay <pin>`. Only an
        // owned one: a dependency's is never a pinned mover, and recording it would add
        // an S1 stay no rule asked for.
        let is_plain_unit = d == e
            && !is_spec
            && !is_guide
            && !is_internal_unit
            && keys.owned(e)
            && namespace_scope_unit(ast, keys, d) == e;
        if !is_spec && !is_guide && !is_internal_unit && !is_plain_unit {
            continue;
        }
        if !seen_extra.insert(e) {
            continue;
        }
        extra_candidates.push((d, e, is_spec, guide_template));
    }

    let fallback_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Map: file -> (program-wide entries, file-local internal-linkage entries).
    let mut by_file: BTreeMap<Vec<u8>, PerFileOwnership> = BTreeMap::new();
    let mut program_wide_keys: HashSet<Digest> = HashSet::new();

    for m in &digest_out.made {
        let file = if is_file_path(&m.file) {
            m.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let e = keys.entity(m.entity);
        let key = keys.key(e).map_err(|why| {
            let name = if m.name.is_empty() {
                slip_digest::display_name(ast, e)
            } else {
                m.name.clone()
            };
            format!(
                "{OWNERSHIP_UNKEYED}: made entity {name} at {}:{}:{} has no pre-image key ({why:?})",
                String::from_utf8_lossy(&file),
                m.line,
                m.column,
            )
        })?;
        let pre_key = key.id();
        let kind = key.kind;
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let namespace_path = if ns.is_empty() { rule.from.clone() } else { ns };
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, e, e);
        let designator = keys.designator(e);
        // OWN-G3: an owned entity (`made`) with a declaration in a root opening
        // written in a `--rebuilt` file is NOT a read-only dependency (`S1`):
        // it is an owned entity carrying `rebuilt_opening: true`, which the fold
        // holds as `S1g` while derived edits are unwired (and exports to `kept`
        // so verify accepts and guard RB stays quiet). A rebuilt fragment
        // included inside an owned block has `rebuilt_opening: false` and moves.
        let rebuilt_opening = rebuilt_bound.contains(&e);
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name.clone() };
        program_wide_keys.insert(pre_key);
        by_file.entry(file).or_default().entities.entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: false,
            rebuilt_opening,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path,
        });
    }

    for f in &digest_out.fixed {
        if f.as_ != FixedAs::M {
            continue;
        }
        let file = if is_file_path(&f.file) {
            f.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let e = keys.entity(f.entity);
        let key = keys.key(e).map_err(|why| {
            let name = if f.name.is_empty() {
                slip_digest::display_name(ast, e)
            } else {
                f.name.clone()
            };
            format!(
                "{OWNERSHIP_UNKEYED}: fixed entity {name} at {}:{}:{} has no pre-image key ({why:?})",
                String::from_utf8_lossy(&file),
                f.line,
                f.column,
            )
        })?;
        let pre_key = key.id();
        let kind = key.kind;
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let namespace_path = if ns.is_empty() { rule.from.clone() } else { ns };
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, e, e);
        let designator = keys.designator(e);
        let name = if f.name.is_empty() { format!("{pre_key}") } else { f.name.clone() };
        program_wide_keys.insert(pre_key);
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(pre_key)
            .and_modify(|cur| {
                cur.dependency = true;
                cur.rebuilt_opening = false;
                if name < cur.name {
                    cur.name.clone_from(&name);
                    if designator.is_some() {
                        cur.designator.clone_from(&designator);
                    }
                } else if cur.designator.is_none() && designator.is_some() {
                    cur.designator.clone_from(&designator);
                }
            })
            .or_insert(OwnershipEntry {
                key: pre_key,
                kind,
                dependency: true,
                rebuilt_opening: false,
                is_unit,
                unit: unit_of,
                designator,
                designator_known: true,
                name,
                namespace_path,
            });
    }

    let mut extra_public: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut extra_local: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();

    for (d, e, is_spec, guide_template) in extra_candidates {
        let is_guide = guide_template.is_some();
        let Ok(key) = keys.key(e) else { continue };
        let (id, key_kind) = (key.id(), key.kind);
        if !is_spec && !is_guide && program_wide_keys.contains(&id) {
            continue;
        }
        // P-b SF-1 (`spec/model.md` §3.1, one function): a TU-local entity's file is the
        // one `unit_id_of` scopes its unit id by (the file of its first declaration in
        // this TU), so the fold's `local_unit_key(KeyId, file)` over this blob's file is
        // that unit id; no file of its own is worked out here. A program-wide one is filed
        // where `d` is written.
        let Ok((_, local_file)) = keys.unit_id_and_file(e) else { continue };
        let file = match &local_file {
            Some(f) => Some(f.clone()),
            None => file_cache.expansion_file(sm, ast.decls.get(d).loc()).map(|(f, _)| f),
        };
        if let Some(file) = file {
            let dependency = !keys.owned(e) || guide_template.is_some_and(|t| !keys.owned(t));
            let rebuilt_opening = !dependency && rebuilt_bound.contains(&e);
            let ns =
                ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
            let ns = if ns.is_empty() { rule.from.clone() } else { ns };
            let mut name = slip_digest::display_name(ast, e);
            if name.is_empty() {
                name = format!("{id}");
            }
            let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
            let designator = keys.designator(e);
            let entry = OwnershipEntry {
                key: id,
                kind: key_kind,
                dependency,
                rebuilt_opening,
                is_unit,
                unit: unit_of,
                designator,
                designator_known: true,
                name,
                namespace_path: ns,
            };
            if local_file.is_some() {
                extra_local.push((file, entry));
            } else {
                extra_public.push((file, entry));
            }
        }
    }

    for (file, ent) in extra_public {
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.rebuilt_opening =
                    !cur.dependency && (cur.rebuilt_opening || ent.rebuilt_opening);
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    for (file, ent) in extra_local {
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&ent.key) {
            continue;
        }
        bucket
            .local
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.rebuilt_opening =
                    !cur.dependency && (cur.rebuilt_opening || ent.rebuilt_opening);
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    // Design 254r §3.2 (one enumerator): every unit of a rebuilt root opening that no
    // list above recorded (a using-declaration's shadows, a `using enum`'s, a
    // content-keyed unit, an anonymous union's object) is recorded here, under the key
    // the enumerator gave it, owned and `rebuilt_opening`. Nothing here judges a key:
    // `cover()` and verify do (verify §9.2). A dependency's unit is not recorded (P1
    // first: `S1` over `S1g`).
    for u in rebuilt_units {
        if !keys.owned(u.entity) {
            continue;
        }
        let file = match &u.local_file {
            Some(f) => Some(f.clone()),
            None => file_cache.expansion_file(sm, ast.decls.get(u.entity).loc()).map(|(f, _)| f),
        };
        let Some(file) = file else { continue };
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&u.raw) || bucket.local.contains_key(&u.raw) {
            continue;
        }
        let e = u.entity;
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{}", u.raw);
        }
        let designator = keys.designator(e);
        let entry = OwnershipEntry {
            key: u.raw,
            kind: u.kind,
            dependency: false,
            rebuilt_opening: true,
            is_unit: true,
            unit: None,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        if u.local_file.is_some() {
            bucket.local.insert(u.raw, entry);
        } else {
            bucket.entities.insert(u.raw, entry);
        }
    }

    // OWN-G2: ensure every unlisted file declaring a keyed entity under `--from` carries
    // an `OwnershipFact` entry even when another read-only file declared the same entity
    // earlier (`first_read_only` filed `fixed(M)` there) or the entity is not in `fixed(M)`
    // (e.g. a namespace alias, using-declaration, or `extern "C"` function).
    // N4: count declarations in unlisted files that cannot be keyed instead of dropping
    // them silently.
    let mut unlisted_unkeyed: u64 = 0;
    for (fid, d, e) in unlisted_decls {
        let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) else { continue };
        let Ok(key) = keys.key(e) else {
            unlisted_unkeyed = unlisted_unkeyed.saturating_add(1);
            continue;
        };
        let (id, key_kind) = (key.id(), key.kind);
        let Ok((_, local_file)) = keys.unit_id_and_file(e) else {
            unlisted_unkeyed = unlisted_unkeyed.saturating_add(1);
            continue;
        };
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&id) || bucket.local.contains_key(&id) {
            continue;
        }
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{id}");
        }
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
        let designator = keys.designator(e);
        let entry = OwnershipEntry {
            key: id,
            kind: key_kind,
            dependency: true,
            rebuilt_opening: false,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        if local_file.is_some() {
            bucket.local.insert(id, entry);
        } else {
            bucket.entities.insert(id, entry);
        }
    }

    let mut result = BTreeMap::new();
    for (file, acc) in by_file {
        if !acc.entities.is_empty() || !acc.local.is_empty() {
            result.insert(
                file,
                OwnershipFact {
                    entities: acc.entities.into_values().collect(),
                    local: acc.local.into_values().collect(),
                },
            );
        }
    }
    Ok(Collected {
        rows: result,
        unlisted_unkeyed,
        rebuilt_bound,
        bqual_unattributed: bound.unattributed,
    })
}

/// WP-192 review C2: every unit key a friend tie names (`FriendTies::endpoints`) gets an
/// ownership entry when no list of the digest gave it one, so the fold knows its side.
/// The one known case: a friend first declared in a class template's pattern (or in a
/// class nested in one) is an entity of its own (WJ3), a pattern member the digest lists
/// nowhere; its link to its class carries it into the stay set (S7) whenever the class
/// stays. Without an entry the fold cannot tell a read-only one (a hidden friend in a
/// dependency's class template, which stays with its class like the rest of its text)
/// from an owned one, and its WA3 guard fails the plan closed. The entry is a
/// dependency iff the entity is not owned (`Keys::owned`), as for any other entity, and
/// is filed under the file of its declaration.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_link_endpoints(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    rebuilt_bound: &HashSet<DeclId>,
    rows: &mut BTreeMap<Vec<u8>, OwnershipFact>,
) {
    if ties.endpoints.is_empty() {
        return;
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let present: HashSet<Digest> =
        rows.values().flat_map(|fact| fact.entities.iter().map(|e| e.key)).collect();
    let mut added: BTreeMap<Vec<u8>, Vec<OwnershipEntry>> = BTreeMap::new();
    for (&tie_key, &e) in &ties.endpoints {
        // A TU-local unit is in `local` already (W3 lists every one under `--from`, a
        // pattern's friend included); were one missing, WA3 would fail the fold closed.
        if present.contains(&tie_key) || is_internal_linkage(ast, e) || !ns_cache.under_from(ast, e)
        {
            continue;
        }
        let Ok(key) = keys.key(e) else { continue };
        let (id, kind) = (key.id(), key.kind);
        // The entry must name the key the link carries.
        if id != tie_key {
            continue;
        }
        let Some((file, _)) = file_cache.expansion_file(sm, ast.decls.get(e).loc()) else {
            continue;
        };
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{id}");
        }
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, e, e);
        let designator = keys.designator(e);
        let dependency = !keys.owned(e);
        let rebuilt_opening = !dependency && rebuilt_bound.contains(&keys.entity(e));
        let entry = OwnershipEntry {
            key: id,
            kind,
            dependency,
            rebuilt_opening,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        added.entry(file).or_default().push(entry);
    }
    for (file, entries) in added {
        let fact = rows
            .entry(file)
            .or_insert_with(|| OwnershipFact { entities: Vec::new(), local: Vec::new() });
        fact.entities.extend(entries);
        fact.entities.sort_by_key(|e| e.key);
    }
}

/// SF-I2 (FR9): whether `e` (seen at declaration `d`) is its own namespace-scope unit,
/// and, when it is not, the fold key of the unit whose text writes it (`None` when that
/// unit has no key or no file: the policy then cannot name the entity through it, and
/// says so).
fn unit_of(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
    e: DeclId,
) -> (bool, Option<Digest>) {
    let u = namespace_scope_unit(ast, keys, d);
    if u == e {
        return (true, None);
    }
    (false, unit_key(ast, sm, keys, file_cache, u))
}

/// A synthetic or invalid declaration has no row of its own, except (SF-H1, FR8) an
/// anonymous union's member (`IndirectField`): Kiln marks it implicit, but the digest
/// lists it, and its metadata says it is no unit of its own (its unit is the union's).
fn is_skipped_row(ast: &Ast, kind: DeclKind, d: DeclId) -> bool {
    if kind == DeclKind::IndirectField {
        return ast.decls.get(d).has(DeclFlags::INVALID);
    }
    is_synthetic_or_invalid(ast, d)
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::written_refs::RefRole;

    use super::{
        Binding, OpeningClass, OpeningFile, OwnedName, RowRoleClass, classify_ref_role,
        opening_table,
    };

    /// Design 254r2 §2.2 (WP-271 SF-1): every `RefRole` variant mapped exhaustively (no
    /// `_` arm) to its design column (`Declarative` vs `Reference`). Swapping any arm of
    /// [`classify_ref_role`] (such as MR2 moving `UsingDecl` into `Declarative`) fails
    /// by variant name; adding a `RefRole` variant in Kiln stops the build until classed.
    #[test]
    fn ref_role_table_is_the_design_table() {
        use RowRoleClass::{Declarative, Reference};
        const ALL: [(RefRole, RowRoleClass); 18] = [
            (RefRole::Redecl, Declarative),
            (RefRole::SpecTarget, Declarative),
            (RefRole::Elaborated, Declarative),
            (RefRole::Nns, Reference),
            (RefRole::Expr, Reference),
            (RefRole::Member, Reference),
            (RefRole::Type, Reference),
            (RefRole::Template, Reference),
            (RefRole::Base, Reference),
            (RefRole::MemInit, Reference),
            (RefRole::UsingDecl, Reference),
            (RefRole::UsingDirective, Reference),
            (RefRole::NamespaceAlias, Reference),
            (RefRole::Concept, Reference),
            (RefRole::Designator, Reference),
            (RefRole::Operator, Reference),
            (RefRole::UdSuffix, Reference),
            (RefRole::Label, Reference),
        ];
        // Exhaustive match (no `_` arm) so a new Kiln `RefRole` breaks this test at
        // compile time and forces `ALL` to stay complete.
        let expected = |r: RefRole| match r {
            RefRole::Redecl | RefRole::SpecTarget | RefRole::Elaborated => Declarative,
            RefRole::Nns
            | RefRole::Expr
            | RefRole::Member
            | RefRole::Type
            | RefRole::Template
            | RefRole::Base
            | RefRole::MemInit
            | RefRole::UsingDecl
            | RefRole::UsingDirective
            | RefRole::NamespaceAlias
            | RefRole::Concept
            | RefRole::Designator
            | RefRole::Operator
            | RefRole::UdSuffix
            | RefRole::Label => Reference,
        };
        let mut seen: Vec<RefRole> = Vec::with_capacity(ALL.len());
        for (role, want) in ALL {
            assert!(!seen.contains(&role), "duplicate RefRole variant in ALL: {role:?}");
            seen.push(role);
            assert_eq!(want, expected(role), "table drift on RefRole::{role:?}");
            assert_eq!(
                classify_ref_role(role),
                want,
                "classify_ref_role(RefRole::{role:?}) disagreed with design 254r2 §2.2"
            );
        }
    }

    /// Design 254r2 §2.3's table, every cell, the `NoFile` column included (no fixture
    /// can place an opening's start in no file; `own_g_opening_class_table` covers the
    /// other nine cells with fixtures).
    #[test]
    fn opening_table_is_the_design_table() {
        use Binding as N;
        use OpeningClass::{Foreign, Owned, RebuiltRoot};
        use OpeningFile as W;
        let want = [
            (N::Rebuilt, W::Owned, RebuiltRoot),
            (N::Rebuilt, W::Rebuilt, RebuiltRoot),
            (N::Rebuilt, W::ReadOnly, RebuiltRoot),
            (N::Rebuilt, W::NoFile, RebuiltRoot),
            (N::Editable, W::Owned, Owned(OwnedName::Editable)),
            (N::Editable, W::Rebuilt, RebuiltRoot),
            (N::Editable, W::ReadOnly, Foreign),
            (N::Editable, W::NoFile, Foreign),
            (N::Uneditable, W::Owned, Owned(OwnedName::Uneditable)),
            (N::Uneditable, W::Rebuilt, RebuiltRoot),
            (N::Uneditable, W::ReadOnly, Foreign),
            (N::Uneditable, W::NoFile, Foreign),
        ];
        for (n, w, class) in want {
            assert_eq!(opening_table(n, w), class, "{n:?} x {w:?}");
        }
    }
}
