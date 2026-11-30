//! Memoized per-unit semantic context for [`super::RequalifyEngine`]:
//! namespace chains (`NsSegment`), post-image `home(E)`, context `ctx(p)`,
//! per-inclusion read-only classification, block dispositions, and namespace
//! qualifier decomposition.
//!
//! Every lookup into the stay set and block dispositions goes through
//! `BasisLookup` (binary search on sorted tables; positive and negative lookups
//! recorded in shard section 41 `consulted`), and is memoized per `DeclId` so
//! 300,000 references complete well under 1 s (`09` §14.3, §17.4).

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::written_refs::{QualLink, WrittenRefId, WrittenRefs};
use slip_kiln::kiln::source::{FileId, FileOrigin, Loc, SourceManager};
use slip_kiln::written;
use slip_model::Digest;
use slip_model::migrate::{BasisLookup, BasisPartLoader, BlockDisposition, MigrateRule};
use slip_model::transform::{FileClass, Ownership};

use crate::relocate::{
    FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key,
};

/// One namespace segment on an entity's enclosing namespace path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NsSegment {
    /// Primary namespace declaration in Kiln's AST (`ast.primary_context`).
    pub decl: Option<DeclId>,
    /// Name bytes (empty when `is_anonymous == true`).
    pub name: Vec<u8>,
    /// `true` for an unnamed namespace.
    pub is_anonymous: bool,
    /// `true` for an `inline` namespace.
    pub is_inline: bool,
}

/// Memoized semantic information for a referenced entity `E`.
#[derive(Clone, Debug)]
pub(crate) struct EntityInfo {
    /// Fold unit key (`local_unit_key` for TU-local units, raw `KeyId` for
    /// program-wide units); `None` if unkeyed.
    pub unit_key: Option<Digest>,
    /// Pre-image digest `KeyId` of `written::origin(unit, referent)` — used as
    /// `K` in `Piece::Spelled { key: K, text }` (`spec/verify.md` §10.2).
    pub origin_key: Option<Digest>,
    /// Display name of `unit_ent` per `09` §11.2 (for pin sets and subjects).
    pub unit_display: String,
    /// Whether `unit_ent` lies under `rule.from`.
    pub under_from: bool,
    /// Whether `unit_ent` moves (true iff `under_from && !is_stay`).
    pub moves: bool,
    /// Pre-image enclosing namespace segments (outermost first).
    pub pre_ns: Vec<NsSegment>,
    /// Post-image enclosing namespace segments (`home(E)`, outermost first).
    pub home_ns: Vec<NsSegment>,
}

/// Memoized semantic information for a context `ctx(p)` (`09` §2).
#[derive(Clone, Debug)]
pub(crate) struct CtxInfo {
    /// Enclosing namespace-scope unit key if `ctx(p)` is a named unit (`None`
    /// for global scope, namespace-level `static_assert`, etc.).
    pub unit_key: Option<Digest>,
    /// Display name of `ctx(p)`'s unit for pin sets / subjects.
    pub unit_display: String,
    /// Whether `ctx(p)` moves.
    pub moves: bool,
    /// Pre-image enclosing namespace segments of `ctx(p)`.
    pub pre_ns: Vec<NsSegment>,
    /// Post-image enclosing namespace segments of `ctx(p)`.
    pub post_ns: Vec<NsSegment>,
}

/// Decomposed namespace qualifier chain immediately preceding a reference.
#[derive(Clone, Debug)]
pub(crate) struct NsQualChain {
    /// Outermost-first `Role::Nns` entries whose referent is a `Namespace` or
    /// `NamespaceAlias`. Stops before any class/enum/template/typedef component.
    pub components: Vec<WrittenRefId>,
    /// Whether this namespace qualifier begins with a leading `::`.
    pub global: bool,
    /// Token location of the leading `::` when `global == true`, if recorded
    /// in Kiln's `RefLead` table.
    pub global_colon: Option<Loc>,
}

/// Memoized per-unit context used by [`super::RequalifyEngine`].
pub(crate) struct UnitContext<'a, 'u, 'k, 'b, L: BasisPartLoader> {
    pub unit: &'a Unit<'u>,
    pub rule: &'a MigrateRule,
    pub main_file: FileId,
    pub keys: &'a mut Keys<'k>,
    pub basis: &'a mut BasisLookup<'b, L>,
    pub ns_cache: NsCache<'a>,
    pub file_cache: FileCache<'a>,
    /// Memoized `DeclKind::Namespace` (primary) -> `Vec<NsSegment>`.
    ns_segs: HashMap<DeclId, Vec<NsSegment>>,
    /// Memoized `referent DeclId` -> `EntityInfo`.
    entities: HashMap<DeclId, EntityInfo>,
    /// Memoized `enclosing Option<DeclId>` -> `CtxInfo`.
    ctxs: HashMap<Option<DeclId>, CtxInfo>,
    /// Memoized `Namespace opening DeclId` -> whether that block moves.
    block_moves_cache: HashMap<DeclId, bool>,
    /// Memoized per-inclusion read-only check keyed by inclusion entry start.
    ro_inclusion_cache: HashMap<Loc, bool>,
    /// Memoized WA3/SF6 check: whether an untouched `UsingDirective`,
    /// `NamespaceAlias`, or `Using` declaration still reliably denotes its
    /// pre-image target post-image.
    decl_target_reliable: HashMap<DeclId, bool>,
    /// Lazily-built map of `Role::UsingDirective` `range.hi` raw loc -> `WrittenRefId`s
    /// (Kiln records `ext.name` on `UsingDirective` without claiming its written ref).
    udir_refs_by_hi: Option<HashMap<u32, Vec<WrittenRefId>>>,
    /// Lazily-built map of template parameter -> owning template declaration.
    template_params: Option<HashMap<DeclId, DeclId>>,
    /// Rule `to` segments (pre-built once).
    to_segs: Vec<NsSegment>,
}

impl<'a, 'u, 'k, 'b, L: BasisPartLoader> UnitContext<'a, 'u, 'k, 'b, L> {
    pub(crate) fn new(
        unit: &'a Unit<'u>,
        rule: &'a MigrateRule,
        ownership: &'a Ownership,
        keys: &'a mut Keys<'k>,
        basis: &'a mut BasisLookup<'b, L>,
        subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
    ) -> Result<Self, String> {
        let main_file = unit.main_file().ok_or_else(|| "unit has no main file".to_owned())?;
        let to_segs = rule
            .to
            .iter()
            .map(|name| NsSegment {
                decl: None,
                name: name.clone(),
                is_anonymous: false,
                is_inline: false,
            })
            .collect();
        Ok(UnitContext {
            unit,
            rule,
            main_file,
            keys,
            basis,
            ns_cache: NsCache::new(rule),
            file_cache: FileCache::new(ownership, subject_path),
            ns_segs: HashMap::new(),
            entities: HashMap::new(),
            ctxs: HashMap::new(),
            block_moves_cache: HashMap::new(),
            ro_inclusion_cache: HashMap::new(),
            decl_target_reliable: HashMap::new(),
            udir_refs_by_hi: None,
            template_params: None,
            to_segs,
        })
    }

    pub(crate) fn ast(&self) -> &Ast {
        self.unit.ast()
    }

    pub(crate) fn sm(&self) -> &SourceManager {
        self.unit.sm()
    }

    /// Whether `file` is a real disk file (not `<built-in>`, `<scratch space>`,
    /// or virtual buffer).
    pub(crate) fn is_real_file(&self, file: FileId) -> bool {
        self.sm().file_origin(file) != FileOrigin::Virtual && self.unit.real_path(file).is_some()
    }

    /// Whether `file` was loaded cleanly without UTF-8 recoding.
    pub(crate) fn is_clean_file(&self, file: FileId) -> bool {
        self.sm().load_report(file).is_clean()
    }

    /// Canonical file path of `file`, if any.
    pub(crate) fn file_path(&mut self, file: FileId) -> Option<Vec<u8>> {
        self.file_cache.path(file).map(<[u8]>::to_vec)
    }

    /// Ownership class of `file`.
    pub(crate) fn file_class(&mut self, file: FileId) -> FileClass {
        if !self.is_real_file(file) {
            return FileClass::ReadOnly;
        }
        self.file_cache.class(file)
    }

    /// Per-inclusion read-only check for file location `loc` (`09` §6.2 R1):
    /// `true` iff `loc` is in a read-only file OR entered through an include
    /// chain that passes through a read-only file.
    pub(crate) fn is_read_only_loc(&mut self, loc: Loc) -> bool {
        if !loc.is_valid() {
            return false;
        }
        let exp = if loc.is_macro() { self.sm().expansion_loc(loc) } else { loc };
        if !exp.is_valid() || exp.is_macro() {
            return false;
        }
        let Some((file, _)) = self.sm().offset_of(exp) else {
            return false;
        };
        if !self.is_real_file(file) {
            return false;
        }
        if self.file_cache.class(file) == FileClass::ReadOnly {
            return true;
        }
        // Check per-inclusion chain: walk `include_loc` memoized by inclusion start.
        let entry_start = self.sm().entry_bounds(exp).map_or(exp, |(lo, _)| lo);
        if let Some(&cached) = self.ro_inclusion_cache.get(&entry_start) {
            return cached;
        }
        let mut cur = self.sm().include_loc(exp);
        let mut ro = false;
        for _ in 0..512 {
            if !cur.is_valid() {
                break;
            }
            let cur_exp = if cur.is_macro() { self.sm().expansion_loc(cur) } else { cur };
            if let Some((f, _)) = self.sm().offset_of(cur_exp)
                && self.is_real_file(f)
                && self.file_cache.class(f) == FileClass::ReadOnly
            {
                ro = true;
                break;
            }
            cur = self.sm().include_loc(cur_exp);
        }
        self.ro_inclusion_cache.insert(entry_start, ro);
        ro
    }

    /// Pre-image enclosing namespace segments of namespace `ns_decl`
    /// (outermost first, including `ns_decl` itself).
    pub(crate) fn namespace_segments(&mut self, ns_decl: DeclId) -> Vec<NsSegment> {
        let ast = self.unit.ast();
        if ast.decls.get(ns_decl).kind() != DeclKind::Namespace {
            return Vec::new();
        }
        let primary = ast.primary_context(ns_decl);
        if let Some(cached) = self.ns_segs.get(&primary) {
            return cached.clone();
        }
        let mut segs = Vec::new();
        let mut cur = Some(primary);
        for _ in 0..256 {
            let Some(x) = cur else { break };
            let node = ast.decls.get(x);
            match node.kind() {
                DeclKind::TranslationUnit => break,
                DeclKind::Namespace => {
                    let p = ast.primary_context(x);
                    let ns_data = ast.decls.namespace(x).or_else(|| ast.decls.namespace(p));
                    let is_anon = ns_data.is_some_and(|n| n.flags & NamespaceData::ANONYMOUS != 0)
                        || node.name().is_empty();
                    let is_inline = ns_data.is_some_and(NamespaceData::is_inline);
                    let name = if is_anon {
                        Vec::new()
                    } else {
                        let mut s = String::new();
                        ast.write_decl_name(x, false, &mut s);
                        s.into_bytes()
                    };
                    segs.push(NsSegment { decl: Some(p), name, is_anonymous: is_anon, is_inline });
                }
                _ => {}
            }
            cur = node.ctx();
        }
        segs.reverse();
        self.ns_segs.insert(primary, segs.clone());
        segs
    }

    /// Nearest enclosing `DeclKind::Namespace` of declaration `d` (or `None`
    /// for global scope / `TranslationUnit`).
    pub(crate) fn nearest_namespace(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.unit.ast();
        let mut cur = Some(d);
        for _ in 0..256 {
            let x = cur?;
            let node = ast.decls.get(x);
            match node.kind() {
                DeclKind::Namespace => return Some(x),
                DeclKind::TranslationUnit => return None,
                _ => cur = node.ctx(),
            }
        }
        None
    }

    /// Applies `rule` (`from -> to`) to `pre_segs` when `moves == true`.
    fn apply_rule(&self, pre_segs: &[NsSegment], moves: bool) -> Vec<NsSegment> {
        if !moves || !segs_start_with(pre_segs, &self.rule.from) {
            return pre_segs.to_vec();
        }
        let mut out =
            Vec::with_capacity(self.to_segs.len() + pre_segs.len() - self.rule.from.len());
        out.extend(self.to_segs.iter().cloned());
        out.extend(pre_segs[self.rule.from.len()..].iter().cloned());
        out
    }

    /// Memoized [`EntityInfo`] for `referent`, consulting `basis.is_stay` on
    /// first visit (recording positive and negative lookups in `Consulted`).
    pub(crate) fn entity_info(&mut self, referent: DeclId) -> Result<EntityInfo, String> {
        if let Some(cached) = self.entities.get(&referent) {
            return Ok(cached.clone());
        }
        let ast = self.unit.ast();
        let sm = self.unit.sm();
        let orig = written::origin(self.unit, referent);
        let origin_key = self.keys.key_id(orig).ok();

        let target = ast.described_template(referent).unwrap_or(referent);
        let unit_ent = namespace_scope_unit(ast, self.keys, target);
        let under_from = self.ns_cache.under_from(ast, unit_ent);
        let u_key = unit_key(ast, sm, self.keys, &mut self.file_cache, unit_ent);
        let moves = if under_from {
            if let Some(k) = u_key {
                !self.basis.is_stay(&k)?
            } else {
                // Unkeyed unit (WP-175 FR10): its block keeps its old name.
                false
            }
        } else {
            false
        };

        let pre_ns = match self.nearest_namespace(unit_ent) {
            Some(ns) => self.namespace_segments(ns),
            None => Vec::new(),
        };
        let home_ns = self.apply_rule(&pre_ns, moves);
        let mut unit_display = slip_digest::display_name(ast, unit_ent);
        if unit_display.is_empty()
            && let Some(k) = u_key
        {
            unit_display = format!("{k}");
        }
        let info = EntityInfo {
            unit_key: u_key,
            origin_key,
            unit_display,
            under_from,
            moves,
            pre_ns,
            home_ns,
        };
        self.entities.insert(referent, info.clone());
        Ok(info)
    }

    /// Memoized [`CtxInfo`] for `enclosing` (`09` §2: `ctx(p)`).
    pub(crate) fn ctx_info(&mut self, enclosing: Option<DeclId>) -> Result<CtxInfo, String> {
        if let Some(cached) = self.ctxs.get(&enclosing) {
            return Ok(cached.clone());
        }
        let info = self.compute_ctx_info(enclosing)?;
        self.ctxs.insert(enclosing, info.clone());
        Ok(info)
    }

    fn compute_ctx_info(&mut self, enclosing: Option<DeclId>) -> Result<CtxInfo, String> {
        let Some(enc) = enclosing else {
            return Ok(CtxInfo {
                unit_key: None,
                unit_display: String::new(),
                moves: false,
                pre_ns: Vec::new(),
                post_ns: Vec::new(),
            });
        };
        let ast = self.unit.ast();
        let kind = ast.decls.get(enc).kind();
        if kind == DeclKind::TranslationUnit {
            return Ok(CtxInfo {
                unit_key: None,
                unit_display: String::new(),
                moves: false,
                pre_ns: Vec::new(),
                post_ns: Vec::new(),
            });
        }
        // Namespace-level constructs without a named unit of their own
        // (`Namespace`, `StaticAssert`, `UsingDirective`, `LinkageSpec`,
        // `Export`): follow the enclosing namespace block's disposition.
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::StaticAssert
                | DeclKind::UsingDirective
                | DeclKind::Using
                | DeclKind::UsingEnum
                | DeclKind::NamespaceAlias
                | DeclKind::LinkageSpec
                | DeclKind::Export
        ) {
            let Some(ns) = self.nearest_namespace(enc) else {
                return Ok(CtxInfo {
                    unit_key: None,
                    unit_display: String::new(),
                    moves: false,
                    pre_ns: Vec::new(),
                    post_ns: Vec::new(),
                });
            };
            let pre_ns = self.namespace_segments(ns);
            let under_from = segs_start_with(&pre_ns, &self.rule.from);
            let moves = if under_from { self.block_moves(ns)? } else { false };
            let post_ns = self.apply_rule(&pre_ns, moves);
            return Ok(CtxInfo {
                unit_key: None,
                unit_display: String::new(),
                moves,
                pre_ns,
                post_ns,
            });
        }

        // Resolve template pattern or lambda closure to its owning namespace-scope unit.
        let mut cur = ast.described_template(enc).unwrap_or(enc);
        cur = namespace_scope_unit(ast, self.keys, cur);
        for _ in 0..64 {
            let Some(owner) = ast.closure_owner(cur) else { break };
            if matches!(
                ast.decls.get(owner).kind(),
                DeclKind::Namespace
                    | DeclKind::TranslationUnit
                    | DeclKind::LinkageSpec
                    | DeclKind::Export
            ) {
                // Closure owned by a namespace-level `static_assert`: follow its block.
                return self.compute_ctx_info(Some(owner));
            }
            let text_owner = self.closure_text_owner(owner).unwrap_or(owner);
            let next = namespace_scope_unit(ast, self.keys, text_owner);
            if next == cur {
                break;
            }
            cur = next;
        }
        // Check again in case `cur` resolved to a namespace/TU.
        if matches!(
            ast.decls.get(cur).kind(),
            DeclKind::Namespace | DeclKind::TranslationUnit | DeclKind::StaticAssert
        ) {
            return self.compute_ctx_info(Some(cur));
        }

        let ent = self.entity_info(cur)?;
        Ok(CtxInfo {
            unit_key: ent.unit_key,
            unit_display: ent.unit_display,
            moves: ent.moves,
            pre_ns: ent.pre_ns,
            post_ns: ent.home_ns,
        })
    }

    fn closure_text_owner(&mut self, o: DeclId) -> Option<DeclId> {
        let ast = self.unit.ast();
        match ast.decls.get(o).kind() {
            DeclKind::ParmVar => {
                ast.decls.get(o).ctx().filter(|&f| ast.decls.function(f).is_some())
            }
            DeclKind::TemplateTypeParm
            | DeclKind::NonTypeTemplateParm
            | DeclKind::TemplateTemplateParm => {
                let map = self.template_params.get_or_insert_with(|| build_template_params(ast));
                let mut cur = o;
                for _ in 0..64 {
                    let t = map.get(&cur).copied()?;
                    if ast.template_parm(t).is_none() {
                        return Some(t);
                    }
                    cur = t;
                }
                None
            }
            _ => Some(o),
        }
    }

    /// Whether the specific namespace opening `ns_decl` (under `rule.from`)
    /// moves in the post-image, determined from its root opening's
    /// `BlockDisposition` in the basis (`AllMovers` or `Mixed` => moves).
    pub(crate) fn block_moves(&mut self, ns_decl: DeclId) -> Result<bool, String> {
        if let Some(&cached) = self.block_moves_cache.get(&ns_decl) {
            return Ok(cached);
        }
        let ast = self.unit.ast();
        let sm = self.unit.sm();
        // Walk up to the root opening (`path_with_anon == rule.from`).
        let mut root = None;
        let mut cur = Some(ns_decl);
        for _ in 0..256 {
            let Some(x) = cur else { break };
            let node = ast.decls.get(x);
            if node.kind() == DeclKind::Namespace
                && !is_synthetic_or_invalid(ast, x)
                && self.ns_cache.path_with_anon(ast, x) == self.rule.from
            {
                root = Some(x);
                break;
            }
            cur = node.ctx();
        }
        let moves = if let Some(r) = root
            && let Some(ext) = ast.decl_extents.get(r)
            && ext.full.lo.is_valid()
        {
            let lo_loc = if ext.full.lo.is_macro() {
                sm.expansion_span(ext.full.lo).lo
            } else {
                ext.full.lo
            };
            if let Some((f, off)) = sm.offset_of(lo_loc)
                && let Some(path) = self.file_cache.path(f).map(<[u8]>::to_vec)
            {
                match self.basis.block_decision(&path, u64::from(off))? {
                    Some(d) => matches!(
                        d.disposition,
                        BlockDisposition::AllMovers | BlockDisposition::Mixed
                    ),
                    None => false,
                }
            } else {
                false
            }
        } else {
            false
        };
        self.block_moves_cache.insert(ns_decl, moves);
        Ok(moves)
    }

    /// Decomposes the immediate namespace qualifier chain of entry `id`
    /// (stopping before any non-namespace component such as a class, enum,
    /// template, or typedef).
    pub(crate) fn ns_qualifier_chain(&self, id: WrittenRefId) -> NsQualChain {
        let ast = self.unit.ast();
        let table = &ast.written_refs;
        let mut components = Vec::new();
        let mut prev_id = id;
        let mut link = table.get(id).qualifier.link();
        let mut global = false;
        let mut global_colon = None;

        for _ in 0..256 {
            match link {
                QualLink::Global => {
                    global = true;
                    global_colon = table.lead(prev_id).map(|l| l.colon).filter(|l| l.is_valid());
                    break;
                }
                QualLink::Entry(q) if q.index() < prev_id.index() => {
                    let qe = table.get(q);
                    let is_ns = qe.entity.is_some_and(|ent| {
                        matches!(
                            ast.decls.get(ent).kind(),
                            DeclKind::Namespace | DeclKind::NamespaceAlias
                        )
                    });
                    if !is_ns {
                        break;
                    }
                    components.push(q);
                    prev_id = q;
                    link = qe.qualifier.link();
                }
                QualLink::None | QualLink::Specifier | QualLink::Entry(_) => break,
            }
        }
        components.reverse();
        NsQualChain { components, global, global_colon }
    }

    /// Returns the set of primary `DeclId`s of inline namespaces explicitly
    /// written in `qual.components`.
    pub(crate) fn written_inline_ns(&self, qual: &NsQualChain) -> HashSet<DeclId> {
        let ast = self.unit.ast();
        let table = &ast.written_refs;
        let mut out = HashSet::new();
        for &qid in &qual.components {
            if let Some(ent) = table.get(qid).entity
                && ast.decls.get(ent).kind() == DeclKind::Namespace
            {
                let p = ast.primary_context(ent);
                if ast.decls.namespace(ent).is_some_and(NamespaceData::is_inline)
                    || ast.decls.namespace(p).is_some_and(NamespaceData::is_inline)
                {
                    out.insert(p);
                }
            }
        }
        out
    }

    /// Resolves the pre-image named, non-inline target namespace path of a
    /// `UsingDirective` or `NamespaceAlias` declaration.
    pub(crate) fn target_namespace_path(&mut self, decl: DeclId) -> Option<Vec<Vec<u8>>> {
        let ast = self.unit.ast();
        let target = ast.using_target(decl)?;
        let resolved = ast.resolve_alias(target);
        if ast.decls.get(resolved).kind() != DeclKind::Namespace {
            return None;
        }
        let segs = self.namespace_segments(resolved);
        Some(visible_names(&segs, None))
    }

    /// Returns `true` iff an untouched `UsingDirective`, `NamespaceAlias`, or
    /// `Using` declaration `decl` is guaranteed to still denote its pre-image
    /// target post-image (WA3 / SF6: fail closed on targets written relative
    /// to or inside a moved block/context, or traversing an unreliable alias
    /// or directive).
    pub(crate) fn untouched_decl_target_reliable(&mut self, decl: DeclId) -> Result<bool, String> {
        if let Some(&cached) = self.decl_target_reliable.get(&decl) {
            return Ok(cached);
        }
        let mut visiting = HashSet::new();
        let ok = self.compute_decl_target_reliable(decl, &mut visiting)?;
        self.decl_target_reliable.insert(decl, ok);
        Ok(ok)
    }

    fn compute_decl_target_reliable(
        &mut self,
        decl: DeclId,
        visiting: &mut HashSet<DeclId>,
    ) -> Result<bool, String> {
        if let Some(&cached) = self.decl_target_reliable.get(&decl) {
            return Ok(cached);
        }
        if !visiting.insert(decl) {
            return Ok(false);
        }

        let kind = self.unit.ast().decls.get(decl).kind();
        let in_moved = if matches!(
            kind,
            DeclKind::NamespaceAlias | DeclKind::Using | DeclKind::UsingEnum
        ) {
            self.entity_info(decl)?.moves
        } else {
            let parent = self.unit.ast().decls.get(decl).ctx();
            self.ctx_info(parent)?.moves
        };

        // Collect target written ref ids for `decl`:
        // - `NamespaceAlias` and `Using` claim their target refs via `enclosed_by(decl)`.
        // - `UsingDirective` records `ext.name` (ending at the target `WrittenRef`'s `range.hi`)
        //   without claiming it under `enclosed_by(decl)`, so match via `udir_refs_by_hi`.
        let mut target_wids: Vec<WrittenRefId> = {
            let table = &self.unit.ast().written_refs;
            table
                .enclosed_by(decl)
                .filter(|(_, r)| {
                    matches!(
                        r.role,
                        written::Role::UsingDirective
                            | written::Role::NamespaceAlias
                            | written::Role::UsingDecl
                    )
                })
                .map(|(wid, _)| wid)
                .collect()
        };
        if target_wids.is_empty()
            && self.unit.ast().decls.get(decl).kind() == DeclKind::UsingDirective
            && let Some(ext) = self.unit.ast().decl_extents.get(decl)
            && ext.name.hi.is_valid()
        {
            let ast = self.unit.ast();
            let map = self.udir_refs_by_hi.get_or_insert_with(|| {
                let mut m: HashMap<u32, Vec<WrittenRefId>> = HashMap::new();
                for (wid, r) in ast.written_refs.iter() {
                    if r.role == written::Role::UsingDirective {
                        m.entry(r.range.hi.to_raw()).or_default().push(wid);
                    }
                }
                m
            });
            if let Some(wids) = map.get(&ext.name.hi.to_raw()) {
                target_wids.extend(wids.iter().copied());
            }
        }

        // Gather metadata for all target written refs before mutable calls.
        let targets: Vec<(
            WrittenRefId,
            bool,
            Vec<(Option<DeclId>, Option<DeclId>)>,
            Option<DeclId>,
            Option<DeclId>,
        )> = {
            let table = &self.unit.ast().written_refs;
            target_wids
                .into_iter()
                .map(|wid| {
                    let r = table.get(wid);
                    let qual = self.ns_qualifier_chain(wid);
                    let comps = qual
                        .components
                        .iter()
                        .map(|&qid| (table.get(qid).entity, table.using_directive(qid)))
                        .collect();
                    (wid, qual.global, comps, r.entity, table.using_directive(wid))
                })
                .collect()
        };

        if targets.is_empty() {
            return Ok(false);
        }

        for (_wid, is_global, comps, ent_opt, ref_udir) in targets {
            // A target written without leading `::` inside a moving block or
            // moving function/class resolves relative to the moved scope
            // post-image, so its post-image target is unknown (WA3 / SF6).
            if in_moved && !is_global {
                return Ok(false);
            }

            // Check any written using-directive that found the first component
            // (or the target itself when unqualified).
            let first_udir = comps.first().and_then(|&(_, u)| u).or(ref_udir);
            if let Some(u) = first_udir
                && !is_synthetic_or_invalid(self.unit.ast(), u)
                && !self.compute_decl_target_reliable(u, visiting)?
            {
                return Ok(false);
            }

            // Check every `NamespaceAlias` traversed by the qualifier or named
            // directly as the target.
            let mut alias_decls = Vec::new();
            for (comp_ent, _) in &comps {
                if let Some(e) = *comp_ent
                    && self.unit.ast().decls.get(e).kind() == DeclKind::NamespaceAlias
                {
                    alias_decls.push(e);
                }
            }
            if let Some(e) = ent_opt
                && self.unit.ast().decls.get(e).kind() == DeclKind::NamespaceAlias
            {
                alias_decls.push(e);
            }
            for alias_decl in alias_decls {
                // If an alias itself moves while `decl` accesses it from outside
                // (or via a qualifier), its enclosing namespace moved, so fail closed.
                let alias_in_moved = self.entity_info(alias_decl)?.moves;
                if alias_in_moved && (!in_moved || !comps.is_empty()) {
                    return Ok(false);
                }
                if !self.compute_decl_target_reliable(alias_decl, visiting)? {
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }

    /// Returns the canonical visible path of a `WrittenRefId` namespace
    /// component's referent (resolving aliases to their pre-image target).
    pub(crate) fn ns_entry_name(&self, table: &WrittenRefs, qid: WrittenRefId) -> Option<Vec<u8>> {
        let ast = self.unit.ast();
        let ent = table.get(qid).entity?;
        let mut s = String::new();
        ast.write_decl_name(ent, false, &mut s);
        (!s.is_empty()).then(|| s.into_bytes())
    }
}

/// Returns `true` iff `segs` begins with the named components in `prefix`.
pub(crate) fn segs_start_with(segs: &[NsSegment], prefix: &[Vec<u8>]) -> bool {
    if segs.len() < prefix.len() {
        return false;
    }
    segs.iter()
        .zip(prefix.iter())
        .all(|(s, p)| !s.is_anonymous && s.name.as_slice() == p.as_slice())
}

/// Filters `segs` to the spelled namespace path (`09` §6.2 R4): omits
/// anonymous namespaces, and omits inline namespaces unless their primary
/// `DeclId` is in `written_inline`.
pub(crate) fn visible_names(
    segs: &[NsSegment],
    written_inline: Option<&HashSet<DeclId>>,
) -> Vec<Vec<u8>> {
    segs.iter()
        .filter(|s| {
            !s.is_anonymous
                && (!s.is_inline
                    || written_inline.is_some_and(|w| s.decl.is_some_and(|d| w.contains(&d))))
        })
        .map(|s| s.name.clone())
        .collect()
}

/// Returns the non-anonymous, non-inline namespace path (for matching against
/// nominated directive paths and context chains).
pub(crate) fn canonical_visible_names(segs: &[NsSegment]) -> Vec<Vec<u8>> {
    visible_names(segs, None)
}

fn build_template_params(ast: &Ast) -> HashMap<DeclId, DeclId> {
    let mut m = HashMap::new();
    for d in ast.decls.ids() {
        let list = ast
            .template_info(d)
            .map(|i| i.params)
            .or_else(|| ast.partial_spec_info(d).map(|(_, i)| i.params))
            .or_else(|| ast.template_parm(d).and_then(|p| p.params));
        if let Some(l) = list {
            for x in ast.lists.iter::<DeclId>(ast.templates.param_list(l).params) {
                m.entry(x).or_insert(d);
            }
        }
    }
    m
}
