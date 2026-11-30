//! Raw fact writers for namespace migration (`spec/migrate.md` §2–§3,
//! work package WP-175).
//!
//! Each writer computes a pure function of one translation unit and the run's
//! [`MigrateRule`] and [`Ownership`]. Nothing here reads a stay set, a policy,
//! a basis, or another observer, and nothing here writes edit claims.

pub mod blocks;
mod defined;
mod existing;
mod members;
mod ownership;
mod primaries;
mod survey_adl;
mod survey_directives;
mod survey_names;
mod survey_pp;

pub use blocks::{MigrateClaimBuilder, MigratePlan, plan_blocks, plan_unit};

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, NamespaceData, VarStorage};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::pp::{Conditional, IncOutcome};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{FactBlob, FactRow, Facts, MigrateRule, local_unit_key};
use slip_model::transform::{FileClass, Ownership, is_file_path};

/// Sink for publishing content-addressed [`FactBlob`]s.
///
/// [`publish_facts`] queries [`BlobSink::has_blob`] first and never calls
/// [`BlobSink::put_blob`] when a blob with that content digest is already
/// present (`WP-175` decision 2).
pub trait BlobSink {
    /// Returns `true` iff a blob with content digest `id` is already stored.
    fn has_blob(&self, id: &Digest) -> Result<bool, String>;
    /// Writes `bytes` under content digest `id`.
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String>;
}

impl BlobSink for BTreeMap<Digest, Vec<u8>> {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.contains_key(id))
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.insert(*id, bytes.to_vec());
        Ok(())
    }
}

/// All raw facts extracted from one translation unit.
#[derive(Clone, Debug)]
pub struct ObserverFacts {
    pub rule: MigrateRule,
    /// `true` iff preprocessing completed without error.
    pub pp_complete: bool,
    /// Per-file [`FactBlob`]s keyed by their content digest `BLAKE3(bytes)`.
    pub blobs: BTreeMap<Digest, (FactBlob, Vec<u8>)>,
    /// Total encoded payload bytes of WP-192's survey fact rows (`16..=28`) for
    /// this observer (`m4.s0.fact_bytes`).
    pub survey_fact_bytes: u64,
    /// Number of token-table passes made to build the directive table for this
    /// translation unit (`m4.s0.directive_table_passes`, always 1).
    pub directive_table_passes: u64,
}

/// Returns the [`slip_digest::Options`] that produce the `made` and `fixed`
/// ownership lists required by [`extract_facts_from_digest`].
pub fn digest_options<'a>(rules: &'a RuleTable, ro_files: &'a ReadOnlyFiles) -> Options<'a> {
    Options {
        rules,
        read_only: ReadOnly::files(ro_files),
        existing: &[],
        existing_local: &[],
        detail: Detail::None,
        names: false,
        rule_use: true,
        reach_net: false,
        owned_lists: false,
    }
}

/// Extracts all raw facts (`ownership`, `defined`, `used_declared_only`,
/// `members`, `primaries`, `existing`, and the observer fact) from one parsed
/// translation unit, **reusing** the `slip_digest::Output` already computed
/// by the map job's digest walk (MF2: no second `slip_digest::digest` pass).
///
/// Pure function of `(unit, digest_out, rule, ownership)`: takes no stay set,
/// policy, basis or other observer (`WP-175` decision 1).
///
/// # Errors
///
/// Returns `Err` if `rule` is invalid, if the unit was not parsed with
/// declaration extents (`ParseOptions::written`), or (`unit_unknown`, MF-F1) if an
/// owned unit is written in a namespace opened by one included file and closed by
/// another, inside no opening of any file (`spec/migrate.md` §4.3).
pub fn extract_facts_from_digest(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<ObserverFacts, String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    if !unit.ast().decl_extents.is_on() {
        return Err("extract_facts requires a unit parsed with ParseOptions::written".to_owned());
    }

    let pp_complete = is_pp_complete(unit);
    let ro_files = ReadOnlyFiles::new(Some(ownership), unit.sm(), subject_path);
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::with_read_only(&input, ReadOnly::files(&ro_files));

    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);

    let own_rows =
        ownership::collect(unit, digest_out, rule, &mut keys, &mut ns_cache, &mut file_cache);
    let (def_rows, used_rows) =
        defined::collect(unit, rule, pp_complete, &mut keys, &mut ns_cache, &mut file_cache);
    let mut ties = friend_ties(unit, &mut keys, &mut ns_cache, &mut file_cache);
    block_scope_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, &mut ties)?;
    let mem_rows =
        members::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache, &mut ties)?;
    let pri_rows = primaries::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache, &ties);
    let ex_rows = existing::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache);

    // Group rows by canonical file path.
    let mut by_file: BTreeMap<Vec<u8>, Vec<FactRow>> = BTreeMap::new();
    for (file, fact) in own_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in def_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in mem_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in pri_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in ex_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in used_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }

    let (survey_fact_bytes, directive_table_passes) =
        collect_survey_rows(unit, rule, &mut keys, &mut ns_cache, &mut file_cache, &mut by_file);

    let mut blobs: BTreeMap<Digest, (FactBlob, Vec<u8>)> = BTreeMap::new();
    for (file, mut rows) in by_file {
        if rows.is_empty() || !is_file_path(&file) {
            continue;
        }
        rows.sort_by_key(|r| r.kind);
        let blob = FactBlob::new(file, rows);
        blob.validate().map_err(|e| format!("internal invalid FactBlob: {e}"))?;
        let bytes = blob.to_bytes();
        let id = content_digest(&bytes);
        blobs.insert(id, (blob, bytes));
    }

    Ok(ObserverFacts {
        rule: rule.clone(),
        pp_complete,
        blobs,
        survey_fact_bytes,
        directive_table_passes,
    })
}

/// Collects WP-192 survey raw facts (kinds `16..=28`) into `by_file`, sharing
/// one pre-filtered written-reference scan, and returns
/// `(survey_fact_bytes, directive_table_passes)`.
fn collect_survey_rows(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    by_file: &mut BTreeMap<Vec<u8>, Vec<FactRow>>,
) -> (u64, u64) {
    let ast = unit.ast();
    let sm = unit.sm();
    let has_using_to = ast.decls.ids().any(|d| {
        ast.decls.get(d).kind() == DeclKind::UsingDirective
            && ast.using_target(d).is_some_and(|t| {
                ast.decls.get(t).kind() == DeclKind::Namespace && ns_cache.under_to(ast, t)
            })
    });
    let all_refs = slip_kiln::written::all_written_refs_where(unit, |id, e| {
        let Some(referent) = e.entity else { return false };
        if file_cache.loc_class(sm, e.range.lo).is_some_and(|(_, c)| c != FileClass::ReadOnly) {
            return true;
        }
        if ns_cache.under_from(ast, referent) {
            return true;
        }
        if e.found.is_some_and(|f| ns_cache.under_from(ast, f)) {
            return true;
        }
        if e.enclosing.is_some_and(|enc| ns_cache.under_to(ast, enc)) {
            return true;
        }
        if has_using_to {
            return true;
        }
        if e.how == slip_kiln::written::Lookup::Adl
            && let Some(kset) = ast.written_refs.adl_set(id)
            && (kset.namespaces().iter().any(|&ns| ns_cache.under_from(ast, ns))
                || kset.classes().iter().any(|&c| ns_cache.under_from(ast, c))
                || kset.enums().iter().any(|&en| ns_cache.under_from(ast, en)))
        {
            return true;
        }
        false
    });
    let (sig_rows, adl_rows) =
        survey_adl::collect(unit, &all_refs, rule, keys, ns_cache, file_cache);
    let names_out = survey_names::collect(unit, &all_refs, rule, keys, ns_cache, file_cache);
    let dir_out = survey_directives::collect(
        unit,
        &all_refs,
        &names_out.dest_closure_idents,
        rule,
        keys,
        ns_cache,
        file_cache,
    );
    let pp_out = survey_pp::collect(unit, &all_refs, rule, keys, ns_cache, file_cache);

    let mut survey_fact_bytes: u64 = 0;
    let mut push_survey = |file: Vec<u8>, row: FactRow| {
        survey_fact_bytes = survey_fact_bytes.saturating_add(row.payload.len() as u64);
        by_file.entry(file).or_default().push(row);
    };
    for (file, fact) in sig_rows {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in adl_rows {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.names {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.root_entities {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.shadows {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in dir_out.directives {
        push_survey(file, fact.into_row());
    }
    if let Some((file, fact)) = dir_out.directive_table {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in pp_out.macro_names {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in dir_out.aliases {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in pp_out.uncovered {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in pp_out.strings_rtti {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.readonly_refs {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.generated {
        push_survey(file, fact.into_row());
    }
    for (file, fact) in names_out.s5_decls {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    (survey_fact_bytes, dir_out.directive_table_passes)
}

/// Convenience wrapper over [`extract_facts_from_digest`] for callers that do
/// not already hold the unit's [`slip_digest::Output`]: runs `slip_digest::digest`
/// once under `rule` and `ownership`, then extracts all raw facts.
///
/// Map jobs that already run `slip_digest::digest` should call
/// [`extract_facts_from_digest`] directly to avoid a second digest walk.
///
/// # Errors
///
/// Same as [`extract_facts_from_digest`], plus rule-table construction errors.
pub fn extract_facts(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<ObserverFacts, String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    if !unit.ast().decl_extents.is_on() {
        return Err("extract_facts requires a unit parsed with ParseOptions::written".to_owned());
    }
    let key_rule = rule.to_key_rule();
    let rules = RuleTable::new(vec![key_rule]).map_err(|e| format!("rule table: {e}"))?;
    let ro_files = ReadOnlyFiles::new(Some(ownership), unit.sm(), subject_path);
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    };
    let options = digest_options(&rules, &ro_files);
    let out = slip_digest::digest(&input, &options);
    extract_facts_from_digest(unit, &out, rule, ownership, subject_path)
}

/// Publishes each distinct [`FactBlob`] of `facts` to `sink`, skipping any
/// blob already present (`WP-175` decision 2), and returns the shard's
/// section 40 [`Facts`] payload.
pub fn publish_facts(facts: &ObserverFacts, sink: &mut dyn BlobSink) -> Result<Facts, String> {
    let mut blob_ids = Vec::with_capacity(facts.blobs.len());
    for (id, (_, bytes)) in &facts.blobs {
        debug_assert_eq!(content_digest(bytes), *id);
        if !sink.has_blob(id)? {
            sink.put_blob(id, bytes)?;
        }
        blob_ids.push(*id);
    }
    Ok(Facts { rule: facts.rule.clone(), pp_complete: facts.pp_complete, blobs: blob_ids })
}

/// Whether preprocessing of `unit` completed cleanly.
pub(super) fn is_pp_complete(unit: &Unit<'_>) -> bool {
    if unit.errors() > 0 {
        return false;
    }
    if let Some(pp) = unit.pp_record() {
        if pp.conds().iter().any(Conditional::is_unterminated) {
            return false;
        }
        if pp.incs().iter().any(|inc| {
            matches!(
                inc.outcome,
                IncOutcome::NotFound | IncOutcome::DepthLimit | IncOutcome::Malformed
            )
        }) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Per-TU caches (MF2: O(1) namespace-path & file-ownership lookups)

/// Marker segment used for anonymous nested namespaces in `MembersFact` /
/// `OwnershipFact` namespace paths (`09` §8, W3).
const ANON_NS_SEGMENT: &[u8] = b"(anonymous)";

/// Cached classification of one `Namespace` declaration.
pub(super) struct NsInfo {
    /// Full canonical path if no enclosing namespace is anonymous; `None` if anonymous.
    pub canonical_path: Option<Vec<Vec<u8>>>,
    /// Full namespace path with `"(anonymous)"` for each anonymous segment (W3).
    pub path_with_anon: Vec<Vec<u8>>,
    /// `true` iff `path_with_anon` starts with `rule.from` (so nested unnamed
    /// namespaces under `rule.from` are included, while a top-level unnamed
    /// namespace containing `from` is excluded; W3).
    pub under_from: bool,
    /// `true` iff `path_with_anon` starts with `rule.to` (including inside
    /// an anonymous namespace beneath `rule.to`, for local residents).
    pub under_to: bool,
}

/// Memoises namespace-path classification per `DeclKind::Namespace` `DeclId`
/// so declarations in system headers (`std`, `__gnu_cxx`, …) are rejected in
/// O(1) with zero string/vector allocations.
pub(crate) struct NsCache<'a> {
    rule: &'a MigrateRule,
    by_ns: HashMap<DeclId, NsInfo>,
}

impl<'a> NsCache<'a> {
    pub(crate) fn new(rule: &'a MigrateRule) -> Self {
        NsCache { rule, by_ns: HashMap::new() }
    }

    /// Finds the innermost `DeclKind::Namespace` at or enclosing `d`, if any.
    fn nearest_ns(ast: &Ast, d: DeclId) -> Option<DeclId> {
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

    fn info_of_ns(&mut self, ast: &Ast, ns: DeclId) -> &NsInfo {
        if !self.by_ns.contains_key(&ns) {
            let mut path_with_anon: Vec<Vec<u8>> = Vec::new();
            let mut has_anon = false;
            let mut cur = Some(ns);
            for _ in 0..256 {
                let Some(x) = cur else { break };
                let node = ast.decls.get(x);
                match node.kind() {
                    DeclKind::TranslationUnit => break,
                    DeclKind::Namespace => {
                        let is_anon = ast
                            .decls
                            .namespace(x)
                            .is_some_and(|n| n.flags & NamespaceData::ANONYMOUS != 0);
                        if is_anon || node.name().is_empty() {
                            has_anon = true;
                            path_with_anon.push(ANON_NS_SEGMENT.to_vec());
                        } else {
                            let mut s = String::new();
                            ast.write_decl_name(x, false, &mut s);
                            if s.is_empty() {
                                has_anon = true;
                                path_with_anon.push(ANON_NS_SEGMENT.to_vec());
                            } else {
                                path_with_anon.push(s.into_bytes());
                            }
                        }
                    }
                    _ => {}
                }
                cur = node.ctx();
            }
            path_with_anon.reverse();
            let canonical_path = (!has_anon).then(|| path_with_anon.clone());
            let under_from = path_with_anon.starts_with(&self.rule.from);
            let under_to = path_with_anon.starts_with(&self.rule.to);
            self.by_ns.insert(ns, NsInfo { canonical_path, path_with_anon, under_from, under_to });
        }
        self.by_ns.get(&ns).expect("just inserted")
    }

    /// O(1) amortised check: whether `d` lies under `rule.from` (including inside
    /// a nested unnamed namespace beneath `rule.from`, W3).
    pub(crate) fn under_from(&mut self, ast: &Ast, d: DeclId) -> bool {
        let Some(ns) = Self::nearest_ns(ast, d) else { return false };
        self.info_of_ns(ast, ns).under_from
    }

    /// O(1) amortised check: whether `d` lies under `rule.to` (including inside
    /// an anonymous namespace beneath `rule.to`, for local residents).
    pub(super) fn under_to(&mut self, ast: &Ast, d: DeclId) -> bool {
        let Some(ns) = Self::nearest_ns(ast, d) else { return false };
        self.info_of_ns(ast, ns).under_to
    }

    /// Returns the canonical namespace path enclosing `d` (outermost first), or
    /// `None` if `d` is inside an anonymous namespace.
    pub(super) fn canonical_path(&mut self, ast: &Ast, d: DeclId) -> Option<Vec<Vec<u8>>> {
        let Some(ns) = Self::nearest_ns(ast, d) else { return Some(Vec::new()) };
        self.info_of_ns(ast, ns).canonical_path.clone()
    }

    /// Returns the namespace path enclosing `d` (outermost first), representing
    /// each anonymous namespace segment as `"(anonymous)"` (W3).
    pub(crate) fn path_with_anon(&mut self, ast: &Ast, d: DeclId) -> Vec<Vec<u8>> {
        let Some(ns) = Self::nearest_ns(ast, d) else { return Vec::new() };
        self.info_of_ns(ast, ns).path_with_anon.clone()
    }
}

/// Memoises subject path and [`FileClass`] per [`FileId`] (MF2).
pub(crate) struct FileCache<'a> {
    pub(super) ownership: &'a Ownership,
    subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
    entries: HashMap<FileId, (Option<Vec<u8>>, FileClass)>,
}

impl<'a> FileCache<'a> {
    pub(crate) fn new(
        ownership: &'a Ownership,
        subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
    ) -> Self {
        FileCache { ownership, subject_path, entries: HashMap::new() }
    }

    fn get(&mut self, file: FileId) -> &(Option<Vec<u8>>, FileClass) {
        self.entries.entry(file).or_insert_with(|| {
            let path = (self.subject_path)(file);
            if is_file_path(&path) {
                let class = self.ownership.class(&path);
                (Some(path), class)
            } else {
                (None, FileClass::ReadOnly)
            }
        })
    }

    /// Canonical file path of `file`, or `None` if not a file path.
    pub(crate) fn path(&mut self, file: FileId) -> Option<&[u8]> {
        self.get(file).0.as_deref()
    }

    /// Ownership [`FileClass`] of `file`.
    pub(crate) fn class(&mut self, file: FileId) -> FileClass {
        self.get(file).1
    }

    /// Whether `file` is owned (`FileClass::Owned`).
    pub(super) fn is_owned(&mut self, file: FileId) -> bool {
        self.class(file) == FileClass::Owned
    }

    /// [`FileId`] and [`FileClass`] of `loc` (expansion location) without
    /// cloning the file path.
    pub(super) fn loc_class(
        &mut self,
        sm: &SourceManager,
        loc: Loc,
    ) -> Option<(FileId, FileClass)> {
        if !loc.is_valid() {
            return None;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let (file, _) = sm.offset_of(exp)?;
        let (path_opt, class) = self.get(file);
        path_opt.as_ref()?;
        Some((file, *class))
    }

    /// Canonical file path and [`FileClass`] of `loc` (expansion location).
    pub(super) fn loc_file(
        &mut self,
        sm: &SourceManager,
        loc: Loc,
    ) -> Option<(Vec<u8>, FileClass)> {
        if !loc.is_valid() {
            return None;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let (file, _) = sm.offset_of(exp)?;
        let (path_opt, class) = self.get(file);
        Some((path_opt.clone()?, *class))
    }
}

// ---------------------------------------------------------------------------
// Friend ties (`09` §7 U4 as amended by WP-175 FR4, WB4)

/// Entities declared in this observer by a declaration written in another unit's text
/// that cannot be requalified, tied to that unit: same side, both ways (S7-style "iff").
///
/// - WB4: an unqualified friend declaration not visible to ordinary lookup
///   (`FriendKind::Undeclared`: the entity's first declaration, or a redeclaration while
///   it is still hidden) in class `C`, tied to `C`'s unit.
/// - MF-H1 (FR8): a block-scope `extern` variable or block-scope function declaration,
///   which names a member of the innermost enclosing namespace, tied to the unit of its
///   function ([`block_scope_ties`]).
#[derive(Default)]
pub(super) struct FriendTies {
    /// `(tied entity's unit key, writing unit's key, file of the declaration)`.
    pub links: BTreeSet<(Digest, Digest, Vec<u8>)>,
    /// Writing unit key (the class, or the block declaration's function's unit) -> the
    /// tied unit keys its text writes.
    pub by_class: HashMap<Digest, BTreeSet<Digest>>,
    /// FR10: a class with no unit key (its unit entity) -> the unit keys its friend
    /// declarations first declare. Recorded at the class's spans, where the class's own
    /// `unkeyed` entry pins the block, so the friend stays with it.
    pub by_keyless_class: HashMap<DeclId, BTreeSet<Digest>>,
    /// FR10: a class's unit key -> the friends it first declares that have no unit key
    /// (`(name, cause)`), each recorded as an `unkeyed` entry at the class's spans.
    pub unkeyed_by_class: HashMap<Digest, BTreeSet<(String, String)>>,
}

/// Collects the [`FriendTies`] of one translation unit: functions, function templates,
/// classes and class templates under `--from` first declared by a friend declaration.
pub(super) fn friend_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> FriendTies {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out = FriendTies::default();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.misc().friend() != FriendKind::Undeclared || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(class) = ast.decls.lexical_ctx(d) else { continue };
        if ast.decls.record(class).is_none() {
            continue;
        }
        // A friend function template's (or class template's) pattern stands for its template.
        let target = ast.described_template(d).unwrap_or(d);
        let friend_ent = namespace_scope_unit(ast, keys, target);
        if !ns_cache.under_from(ast, friend_ent) {
            continue;
        }
        let class_ent = namespace_scope_unit(ast, keys, class);
        if class_ent == friend_ent || !ns_cache.under_from(ast, class_ent) {
            continue;
        }
        // FR10: a friend with no key moves with its class's block while nothing tracks
        // it: it is an `unkeyed` entry at the class's spans, which pins the block. A
        // class with no key is one itself (`members.rs`); its keyed friends are recorded
        // at its spans so the pin keeps them with it.
        let fk = match unit_key_why(ast, sm, keys, file_cache, friend_ent) {
            Ok(fk) => fk,
            Err(why) => {
                if let Ok(ck) = unit_key_why(ast, sm, keys, file_cache, class_ent) {
                    let name = slip_digest::display_name(ast, friend_ent);
                    let cause = why.unwrap_or_else(|| "no unit key".to_owned());
                    out.unkeyed_by_class.entry(ck).or_default().insert((name, cause));
                }
                continue;
            }
        };
        let Ok(ck) = unit_key_why(ast, sm, keys, file_cache, class_ent) else {
            out.by_keyless_class.entry(class_ent).or_default().insert(fk);
            continue;
        };
        if fk == ck {
            continue;
        }
        let Some((file, _)) = file_cache.loc_file(sm, node.loc()) else { continue };
        out.by_class.entry(ck).or_default().insert(fk);
        out.links.insert((fk, ck, file));
    }
    out
}

/// MF-H1 (FR8, WH1): ties every block-scope `extern` variable and block-scope function
/// declaration whose entity is under `--from` to the namespace-scope unit of the function
/// it is written in. Such a declaration names a member of the innermost enclosing namespace
/// and its declarator cannot be qualified ([basic.link], [dcl.meaning]), so the entity and
/// the function's unit must have one disposition in every observer: the tie is emitted
/// whatever the declaration order (block first, or after a namespace-scope declaration),
/// and the entity is recorded at the function's unit's spans, as a friend is at its class
/// (`spec/migrate.md` §2.2, kind 3; `09` §5.3). A lambda's body is written by the
/// closure's owner (a namespace-scope variable initialised by it, a function whose default
/// argument it is, MF-I1 (FR9): the template whose template parameter's default argument
/// it is); a closure owned by no declaration fails the extract closed.
///
/// MF-I1 (FR9): once the entity is known to be under `--from`, the tie is written or the
/// extract fails closed (`unit_unknown`): a writer not under `--from`, a unit with no key
/// and a declaration with no file are never skipped. Only a writer that is the entity's own
/// unit (`int h() { int h(); }`) writes no tie.
pub(super) fn block_scope_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
) -> Result<(), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut params: Option<HashMap<DeclId, DeclId>> = None;
    for d in ast.decls.ids() {
        if !is_block_scope_namespace_member(ast, d) || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        let Some(function) = node.ctx() else { continue };
        let target = keys.entity(d);
        if !ns_cache.under_from(ast, target) {
            continue;
        }
        let name = || slip_digest::display_name(ast, target);
        let mut writer = namespace_scope_unit(ast, keys, function);
        // A lambda at namespace scope (a variable's initializer, a default argument, a
        // template parameter's default argument): its closure is no unit; the declaration
        // its text is part of is (`Ast::closure_owner`, mapped as `slip_digest`'s
        // `closure_owner` maps it: a parameter to its function, a template parameter to
        // its template).
        for _ in 0..64 {
            let Some(owner) = ast.closure_owner(writer) else { break };
            if matches!(
                ast.decls.get(owner).kind(),
                DeclKind::Namespace
                    | DeclKind::TranslationUnit
                    | DeclKind::LinkageSpec
                    | DeclKind::Export
            ) {
                return Err(format!(
                    "unit_unknown: {} under --from is declared at block scope in a lambda \
                     owned by no declaration, so no unit carries its text and it cannot be \
                     requalified (`spec/migrate.md` §2.2, kind 3)",
                    name()
                ));
            }
            let Some(text_owner) = closure_text_owner(ast, &mut params, owner) else {
                return Err(format!(
                    "unit_unknown: {} under --from is declared at block scope in a lambda \
                     whose owner (a parameter or a template parameter) has no function or \
                     template, so no unit carries its text (`spec/migrate.md` §2.2, kind 3)",
                    name()
                ));
            };
            writer = namespace_scope_unit(ast, keys, text_owner);
        }
        if writer == target {
            continue;
        }
        let fail = |what: &str| {
            format!(
                "unit_unknown: {} under --from is declared at block scope, and {what}, so its \
                 tie to the unit whose text writes the declaration cannot be recorded \
                 (`spec/migrate.md` §2.2, kind 3)",
                name()
            )
        };
        if !ns_cache.under_from(ast, writer) {
            return Err(fail("the unit whose text writes it is not under --from"));
        }
        let Some(tk) = unit_key(ast, sm, keys, file_cache, target) else {
            return Err(fail("it has no unit key"));
        };
        let Some(wk) = unit_key(ast, sm, keys, file_cache, writer) else {
            return Err(fail("the unit whose text writes it has no unit key"));
        };
        if tk == wk {
            continue;
        }
        let Some((file, _)) = file_cache.loc_file(sm, node.loc()) else {
            return Err(fail("the declaration is in no file"));
        };
        out.by_class.entry(wk).or_default().insert(tk);
        out.links.insert((tk, wk, file));
    }
    Ok(())
}

/// MF-I1 (FR9): the declaration whose text holds closure owner `o`
/// (`Ast::closure_owner`), as `slip_digest`'s `closure_owner` maps it: a function
/// parameter's function, a template parameter's template (Kiln gives a template parameter
/// the template's context, not the template), and otherwise `o` itself. `None` for a
/// parameter with no function or a template parameter of no template. `params` is the
/// template-parameter map, built once per translation unit when first needed.
fn closure_text_owner(
    ast: &Ast,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    o: DeclId,
) -> Option<DeclId> {
    match ast.decls.get(o).kind() {
        DeclKind::ParmVar => ast.decls.get(o).ctx().filter(|&f| ast.decls.function(f).is_some()),
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => {
            // A parameter of a template template parameter's own head
            // (`template <template <class U = ...> class TT>`) belongs to `TT`, whose
            // template is the one to take.
            let map = params.get_or_insert_with(|| template_params(ast));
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

/// Template parameter -> the template (or partial specialisation) whose head declares it.
fn template_params(ast: &Ast) -> HashMap<DeclId, DeclId> {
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

/// True iff `d` is a block-scope `extern` variable or block-scope function declaration:
/// Kiln's `local_extern` bit, or (as `slip_digest` reads it, the way Kiln's mangler does)
/// a function, or a variable declared `extern`, whose semantic context is a function.
fn is_block_scope_namespace_member(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    if n.misc().local_extern() {
        return true;
    }
    let candidate = n.kind() == DeclKind::Function
        || (n.kind() == DeclKind::Var
            && ast.decls.var(d).is_some_and(|v| v.spec.storage() == VarStorage::Extern));
    candidate && n.ctx().is_some_and(|c| ast.decls.function(c).is_some())
}

// ---------------------------------------------------------------------------
// Shared AST helpers

/// Maps a class-, function-, or variable-template instantiation (implicit,
/// explicit, or undeclared — everything except an explicit specialisation or
/// partial specialisation) to its primary template entity (`09` §2 & §4 S2,
/// W4 & WA3).
fn canonical_unit_entity(ast: &Ast, keys: &Keys<'_>, cur: DeclId) -> DeclId {
    if let Some((_, si)) = ast.spec_info(cur)
        && si.kind != SpecKind::ExplicitSpecialization
        && matches!(
            ast.decls.get(si.template).kind(),
            DeclKind::ClassTemplate | DeclKind::FunctionTemplate | DeclKind::VarTemplate
        )
    {
        return keys.entity(si.template);
    }
    cur
}

/// True iff `e` is a TU-local entity (internal linkage or inside an unnamed
/// namespace) whose identity must be scoped by `(key, declaring_file)` (MF-B).
pub(super) fn is_internal_linkage(ast: &Ast, e: DeclId) -> bool {
    ast.in_anonymous_namespace(e) || ast.linkage(e) == Linkage::Internal
}

/// Returns the fold unit key for namespace-scope entity `unit_ent`: its raw
/// pre-image `KeyId` for program-wide entities, or `local_unit_key(raw, decl_file)`
/// scoped by the first declaration's file for internal-linkage / unnamed-namespace
/// entities (MF-B).
pub(crate) fn unit_key(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    unit_ent: DeclId,
) -> Option<Digest> {
    unit_key_why(ast, sm, keys, file_cache, unit_ent).ok()
}

/// [`unit_key`], with why a unit has none (WP-175 fix round 10): `Err(Some(cause))`
/// for a unit nothing can track, whose block must keep its name (an indeterminate key,
/// `NoKey::Indeterminate`, or a TU-local unit whose declaration is in no file);
/// `Err(None)` for text that is no unit keyed by name (content-keyed: `static_assert`,
/// a using-directive, `asm`; or no unit at all), which moves with its block as text.
pub(super) fn unit_key_why(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    unit_ent: DeclId,
) -> Result<Digest, Option<String>> {
    let raw = match keys.key_id(unit_ent) {
        Ok(raw) => raw,
        Err(slip_digest::query::NoKey::Indeterminate(cause)) => {
            return Err(Some(format!("indeterminate: {cause}")));
        }
        Err(_) => return Err(None),
    };
    if is_internal_linkage(ast, unit_ent) {
        let Some((decl_file, _)) = file_cache.loc_file(sm, ast.decls.get(unit_ent).loc()) else {
            return Err(Some("a TU-local unit declared in no file".to_owned()));
        };
        Ok(local_unit_key(&raw, &decl_file))
    } else {
        Ok(raw)
    }
}

/// Returns the enclosing namespace-scope unit entity (`09` §2) for declaration
/// `d`: walks up the semantic parent chain (`Decl::ctx()`) through enclosing
/// classes, enums and nested scopes until the semantic parent is a `Namespace`
/// or `TranslationUnit` (treating transparent `LinkageSpec` / `Export` wrappers
/// at namespace scope as transparent), and maps class-template instantiations
/// (implicit or explicit) to their primary template's unit (W4; explicit and
/// partial specialisations stay their own units under S7).
///
/// Used by MF1 (`members.rs`) and SF2 (`defined.rs`).
pub(crate) fn namespace_scope_unit(ast: &Ast, keys: &Keys<'_>, d: DeclId) -> DeclId {
    let mut cur = keys.entity(d);
    // MF-H1 (FR8): an entity first declared at block scope (`extern int x;`, `int h();`
    // in a function body) is a member of the innermost enclosing namespace, its own unit
    // in every observer whatever the declaration order; its tie to the function it is
    // declared in is [`block_scope_ties`].
    if is_block_scope_namespace_member(ast, cur) {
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
            return canonical_unit_entity(ast, keys, cur);
        };
        let parent_ent = keys.entity(parent);
        match ast.decls.get(parent_ent).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => {
                return canonical_unit_entity(ast, keys, cur);
            }
            DeclKind::LinkageSpec | DeclKind::Export => {
                // Transparent iff the linkage spec itself sits at namespace/TU scope.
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
                    return canonical_unit_entity(ast, keys, cur);
                }
                cur = parent_ent;
            }
            _ => {
                cur = parent_ent;
            }
        }
    }
    canonical_unit_entity(ast, keys, cur)
}

/// If `d` is a deduction guide (direct or the pattern of a function template),
/// returns the template `DeclId` it deduces (`09` §4 S1/S7).
pub(super) fn deduction_guide_template(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let guide = match ast.decls.get(d).kind() {
        DeclKind::CXXDeductionGuide => d,
        DeclKind::FunctionTemplate => ast
            .template_info(d)
            .and_then(|i| i.pattern)
            .filter(|&p| ast.decls.get(p).kind() == DeclKind::CXXDeductionGuide)?,
        _ => return None,
    };
    match ast.names.view(ast.decls.get(guide).name()) {
        DeclNameView::DeductionGuide(template) => Some(template),
        _ => None,
    }
}

/// True if `d` is an implicit or invalid declaration that should be skipped.
pub(crate) fn is_synthetic_or_invalid(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    n.has(DeclFlags::IMPLICIT) || n.has(DeclFlags::INVALID)
}
