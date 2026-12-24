//! Raw fact writers for namespace migration (`spec/migrate.md` §2–§3,
//! work package WP-175).
//!
//! Each writer computes a pure function of one translation unit and the run's
//! [`MigrateRule`] and [`Ownership`]. Nothing here reads a stay set, a policy,
//! a basis, or another observer, and nothing here writes edit claims.

pub mod blocks;
mod body;
pub mod chains;
mod defined;
mod destination;
pub mod directives;
mod existing;
pub(crate) mod fates;
#[doc(hidden)]
pub mod harness;
mod holder;
mod holds;
mod keyless;
mod macro_openings;
mod members;
mod ownership;
mod primaries;
mod readings;
pub mod requalify;
mod survey_adl;
mod survey_directives;
mod survey_names;
mod survey_owned_refs;
mod survey_pp;
mod witness_order;
mod wrap;
mod wrap_directives;

pub use blocks::{
    MigrateClaimBuilder, MigratePlan, RootSegment, RootSegments, plan_blocks, plan_unit,
};

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::{Keys, NoKey, NoUnitId};
use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, FriendTarget, NamespaceData};
use slip_kiln::kiln::ast::friend_form::{
    FriendBindingRule, FriendBindingStatus, FriendEntity, FriendFormFlags,
};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::{DeclName, DeclNameView};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::pp::{Conditional, IncOutcome, MadeKind, Origin, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{FactBlob, FactRow, Facts, MigrateRule, PrimariesFact, PrimaryLink};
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

/// Exact deterministic work counters recorded during [`extract_facts_from_digest`]
/// (WP-229): load-independent counts of calls into the shared extraction caches
/// (`Keys`, `NsCache`, `FileCache`), the counted preprocessor/opening searches in
/// `members.rs`, and assembled blob rows (snapshotted after `collect_survey_rows`
/// and `build_fact_blobs`).
///
/// These counters do **not** observe pure inner loops inside individual extract
/// passes (`ownership`, `defined`, `primaries`, `existing`, `destination`,
/// `readings`, `survey_*`) that bypass those shared caches and searches.
/// Uncounted quadratic loops in any pass are caught by the widened, interleaved
/// thread on-CPU scaling check in
/// `relocate_fold::fold_mf2_openings_linear_growth_1600_vs_25600`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtractWork {
    /// Key query and redeclaration-chain steps recorded by `slip_digest::query::Keys`
    /// across all passes (snapshotted after `collect_survey_rows`).
    pub key_steps: u64,
    /// Preprocessor barrier binary-search / scan steps (`conds`, `incs`,
    /// `defs_undefs`) and opening/include index searches (`innermost_opening`,
    /// `compute_include_targets`) in `members.rs`.
    pub pp_barrier_checks: u64,
    /// Shared `NsCache` and `FileCache` lookup steps invoked by extract passes
    /// plus assembled blob rows.
    pub lookup_steps: u64,
}

impl ExtractWork {
    /// Combined deterministic work units (`key_steps + pp_barrier_checks + lookup_steps`).
    pub fn total(self) -> u64 {
        self.key_steps.saturating_add(self.pp_barrier_checks).saturating_add(self.lookup_steps)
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
    /// Encoded payload bytes of kind 29 (`m4.survey.owned_refs_bytes`).
    pub owned_refs_bytes: u64,
    /// Number of token-table passes made to build the directive table for this
    /// translation unit (`m4.s0.directive_table_passes`, always 1).
    pub directive_table_passes: u64,
    /// WP-254 FR1 (N4): declarations under `--from` in unlisted files that could not be
    /// keyed (counted rather than silently dropped in `ownership::collect`).
    pub unlisted_unkeyed: u64,
    /// Design 254r2 §2.2 (`m4.own.bqual_unattributed`): declarative written-ref rows
    /// whose binding text is rebuilt and that name nothing under `--from` (a diagnosed
    /// declarator), counted rather than guessed.
    pub bqual_unattributed: u64,
    /// WP-406: ordinary routes the paired-route rule judged alive on both sides
    /// (`m4.survey.paired_routes`; kind-35 definition routes and kind-7 rows).
    pub paired_routes: u64,
    /// WP-255: the recorded directives by Kiln's witness answer and the inexact ones
    /// by gap reason (`m4.survey.udir_witness.*`), each only when not 0.
    pub directive_witnesses: BTreeMap<String, u64>,
    /// Exact deterministic work counters recorded during fact extraction (WP-229).
    pub work: ExtractWork,
}

/// Returns the [`slip_digest::Options`] that produce the `made` and `fixed`
/// ownership lists required by [`extract_facts_from_digest`].
pub fn digest_options<'a>(rules: &'a RuleTable, ro_files: &'a ReadOnlyFiles) -> Options<'a> {
    Options {
        rules,
        read_only: ReadOnly::files(ro_files),
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::None,
        names: false,
        rule_use: true,
        reach_net: false,
        tokens: &[],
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
/// `digest_out` must be `slip_digest::digest`'s output for this same parse of `unit`:
/// its `made` and `fixed` entries carry `DeclId`s of this unit's AST. Nothing checks
/// this; `slip_digest::Output` carries no fingerprint of the parse it came from
/// (review 222b N3).
///
/// # Errors
///
/// Returns `Err` if `rule` is invalid, if the unit was not parsed with
/// declaration extents (`ParseOptions::written`), or (`unit_unknown`, MF-F1) if an
/// owned unit is written in a namespace opened by one included file and closed by
/// another, inside no opening of any file (`spec/migrate.md` §4.3). Also `unit_unknown`
/// when a keyless unit is found by argument-dependent lookup whose recorded set does not
/// say which classes it depends on (WP-217, `keyless.rs`), and `use_unplaced` when Kiln
/// marks a declared-only member under `--from` odr-used, the S2 use scan found no use of
/// it, and the unit has no main file to record the use in (WP-217, `defined.rs`), and
/// `ownership_unkeyed` when a `made` or `fixed` (`FixedAs::M`) entity carried by
/// `digest_out` has no pre-image key (WP-222 FR1, `ownership.rs`). Also
/// `lookup_unknown` when a reference found through a using-directive path has a path
/// Kiln could not verify (`FailClosed`, WP-245, `survey_directives.rs`).
#[allow(
    clippy::too_many_lines,
    reason = "runs all extract passes over one unit and assembles per-file FactBlobs"
)]
pub fn extract_facts_from_digest(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<ObserverFacts, String> {
    extract_with_declarations(unit, digest_out, rule, ownership, subject_path, None)
}

/// Same extraction as [`extract_facts_from_digest`], optionally retaining
/// written declaration locations from the already parsed unit.
#[allow(clippy::too_many_lines, reason = "the extraction passes share one set of caches")]
pub fn extract_with_declarations(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    written: Option<&mut Vec<u8>>,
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

    let ownership::Collected {
        rows: mut own_rows,
        unlisted_unkeyed,
        rebuilt_bound,
        bqual_unattributed,
    } = ownership::collect(unit, digest_out, rule, &mut keys, &mut ns_cache, &mut file_cache)?;
    let def_rows = defined::collect(unit, &mut keys, &mut ns_cache, &mut file_cache)?;
    let mut written_friends = BTreeSet::new();
    let mut ties = decl_only_ties(
        unit,
        &mut keys,
        &mut ns_cache,
        &mut file_cache,
        written.is_some().then_some(&mut written_friends),
    )?;
    keyless::use_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, &mut ties)?;
    keyless::macro_using_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, &mut ties)?;
    let mut hold_rows =
        holds::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache, &mut ties)?;
    let rd = slip_kiln::readings::Readings::of(unit);
    let mut pp_barrier_checks = 0u64;
    let (mem_rows, role_rows) = members::collect(
        unit,
        &rd,
        &mut keys,
        &mut ns_cache,
        &mut file_cache,
        &mut ties,
        &mut pp_barrier_checks,
    )?;
    let pri_rows = primaries::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache, &ties);
    ownership::add_link_endpoints(
        unit,
        rule,
        &mut keys,
        &mut ns_cache,
        &mut file_cache,
        &ties,
        &rebuilt_bound,
        &mut own_rows,
    );
    let ex_rows = existing::collect(unit, rule, &mut keys, &mut ns_cache, &mut file_cache);
    let dest_rows = destination::collect(unit, rule, &mut file_cache)?;
    let read_rows = readings::collect(unit, &rd, role_rows, &mut file_cache);

    // Group rows by canonical file path.
    let mut by_file: BTreeMap<Vec<u8>, Vec<FactRow>> = BTreeMap::new();
    for (file, fact) in own_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, (defined, odr_uses)) in def_rows {
        let rows = by_file.entry(file).or_default();
        rows.push(defined.into_row());
        if let Some(odr_uses) = odr_uses {
            rows.push(odr_uses.into_row());
        }
    }
    for (file, fact) in mem_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, rows) in pri_rows {
        by_file.entry(file).or_default().extend(rows);
    }
    let mut physical_by_file = BTreeMap::<_, Vec<_>>::new();
    for (dependent, primary, file) in ties.physical_links {
        physical_by_file.entry(file).or_default().push(PrimaryLink { dependent, primary });
    }
    for (file, links) in physical_by_file {
        by_file.entry(file).or_default().push(PrimariesFact { links }.into_physical_friends_row());
    }
    for (file, fact) in ex_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    let paired_reach = std::mem::take(&mut hold_rows.paired_reach);
    for (file, row) in hold_rows.into_rows() {
        by_file.entry(file).or_default().push(row);
    }
    for (file, fact) in dest_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in read_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }

    let root_name = rule.from.last().expect("validated migration root");
    for (file, uses) in body::collect(unit, root_name, &mut keys, &mut ns_cache, &mut file_cache) {
        by_file.entry(file).or_default().push(slip_model::migrate::body::BodyUse::row(&uses));
    }
    for (file, uses) in macro_openings::collect(unit, root_name, &mut ns_cache, &mut file_cache) {
        let row = slip_model::migrate::MacroOpeningUse::fact_row(&uses);
        by_file.entry(file).or_default().push(row);
    }

    let (survey_fact_bytes, directive_table_passes, directive_witnesses) = collect_survey_rows(
        unit,
        rule,
        &paired_reach.reach,
        &mut keys,
        &mut ns_cache,
        &mut file_cache,
        &mut by_file,
    )?;
    let mut owned_refs_bytes = 0u64;
    for (file, fact) in survey_owned_refs::collect(unit, &mut keys, &mut ns_cache, &mut file_cache)
    {
        let row = fact.into_row();
        owned_refs_bytes = owned_refs_bytes.saturating_add(row.payload.len() as u64);
        by_file.entry(file).or_default().push(row);
    }
    let (blobs, blob_rows) = build_fact_blobs(by_file)?;

    let work = ExtractWork {
        key_steps: keys.work_steps(),
        pp_barrier_checks,
        lookup_steps: ns_cache.steps().saturating_add(file_cache.steps()).saturating_add(blob_rows),
    };
    if let Some(bytes) = written {
        *bytes = wrap::written_declarations(
            unit,
            &mut keys,
            &mut ns_cache,
            ownership,
            subject_path,
            written_friends,
        );
    }
    Ok(ObserverFacts {
        rule: rule.clone(),
        pp_complete,
        blobs,
        survey_fact_bytes,
        owned_refs_bytes,
        directive_table_passes,
        unlisted_unkeyed,
        bqual_unattributed,
        paired_routes: paired_reach.routes,
        directive_witnesses,
        work,
    })
}

/// Declaration-only ties needed by `members::collect` (shared by
/// [`extract_facts_from_digest`] and `discover_members`, WP-482): friend links,
/// block-scope declarations of `--from` entities, and keyless
/// specialisation/deduction-guide primary links (WJ1). Reads only declarations,
/// extents, and unit keys — never `written_refs`, `odr_uses`, or `lookups` — so
/// it runs identically under `decl_extents_only` survey-discovery parses.
fn decl_only_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    written: Option<&mut BTreeSet<(Digest, Digest)>>,
) -> Result<FriendTies, String> {
    let mut ties = friend_ties(unit, keys, ns_cache, file_cache)?;
    // Only the original friend links denote declarations written in
    // the class. Block-scope declarations also populate by_class.
    if let Some(snapshot) = written {
        for (&class, friends) in &ties.by_class {
            snapshot.extend(friends.iter().map(|&friend| (friend, class)));
        }
    }
    block_scope_ties(unit, keys, ns_cache, file_cache, &mut ties)?;
    keyless::specialisation_ties(unit, keys, ns_cache, file_cache, &mut ties);
    Ok(ties)
}

/// Runs only the member and wrap-directive placement queries needed for
/// round-0 placement discovery (WP-482): shares [`decl_only_ties`] with
/// [`extract_facts_from_digest`], skips the semantic digest, ownership,
/// defined, use/macro-using keyless ties, holds, primaries, existing,
/// destination, macro-opening, and survey row writers, and constructs neither
/// `slip_digest::Output` nor [`ObserverFacts`].
///
/// # Errors
///
/// Returns `Err` if `rule` is invalid, if the unit was not parsed with
/// declaration extents (`decl_extents`), or if `decl_only_ties` or
/// `members::collect` fails.
pub fn discover_survey_placements(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<(), String> {
    discover_members(unit, rule, ownership, subject_path).map(drop)
}

fn discover_members(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<BTreeMap<Vec<u8>, slip_model::migrate::MembersFact>, String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    if !unit.ast().decl_extents.is_on() {
        return Err(
            "discover_survey_placements requires a unit parsed with decl_extents".to_owned()
        );
    }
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
    let mut ties = decl_only_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, None)?;
    let rd = slip_kiln::readings::Readings::of(unit);
    let mut pp_barrier_checks = 0u64;
    let (members, _) = members::collect(
        unit,
        &rd,
        &mut keys,
        &mut ns_cache,
        &mut file_cache,
        &mut ties,
        &mut pp_barrier_checks,
    )?;
    Ok(members)
}

#[cfg(test)]
mod discovery_tests;

type FactBlobMap = BTreeMap<Digest, (FactBlob, Vec<u8>)>;

fn build_fact_blobs(
    by_file: BTreeMap<Vec<u8>, Vec<FactRow>>,
) -> Result<(FactBlobMap, u64), String> {
    let mut blobs: FactBlobMap = BTreeMap::new();
    let mut blob_rows = 0u64;
    for (file, mut rows) in by_file {
        if rows.is_empty() || !is_file_path(&file) {
            continue;
        }
        blob_rows = blob_rows.saturating_add(rows.len() as u64);
        rows.sort_by_key(|r| r.kind);
        let blob = FactBlob::new(file, rows);
        blob.validate().map_err(|e| format!("internal invalid FactBlob: {e}"))?;
        let bytes = blob.to_bytes();
        let id = content_digest(&bytes);
        blobs.insert(id, (blob, bytes));
    }
    Ok((blobs, blob_rows))
}

/// Collects WP-192 survey raw facts (kinds `16..=28`) into `by_file`, sharing
/// one pre-filtered written-reference scan, and returns
/// `(survey_fact_bytes, directive_table_passes, directive_witnesses)`, or the directives survey's
/// `lookup_unknown` (a `FailClosed` directive path, WP-245).
fn collect_survey_rows(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    paired_reach: &[(DeclId, Option<Digest>)],
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    by_file: &mut BTreeMap<Vec<u8>, Vec<FactRow>>,
) -> Result<(u64, u64, BTreeMap<String, u64>), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let has_using_to = ast.decls.ids().any(|d| {
        ast.decls.get(d).kind() == DeclKind::UsingDirective
            && ast.using_target(d).is_some_and(|t| {
                ast.decls.get(t).kind() == DeclKind::Namespace && ns_cache.under_to(ast, t)
            })
    });
    let mut holder_cache = holder::HolderCache::default();
    let all_refs = slip_kiln::written::all_written_refs_where(unit, |id, e| {
        let Some(referent) = e.entity else { return false };
        if file_cache.expansion_class(sm, e.range.lo).is_some_and(|(_, c)| c != FileClass::ReadOnly)
        {
            return true;
        }
        if ns_cache.under_from(ast, referent) {
            return true;
        }
        if e.found.is_some_and(|f| ns_cache.under_from(ast, f)) {
            return true;
        }
        if holder::lexical_writer_of(ast, id, &mut holder_cache)
            .is_some_and(|enc| ns_cache.under_to(ast, enc))
        {
            return true;
        }
        if has_using_to {
            return true;
        }
        if let Some(kset) = ast.written_refs.adl_set(id)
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
        paired_reach,
        &names_out.dest_closure_idents,
        rule,
        keys,
        ns_cache,
        file_cache,
    )?;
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
    Ok((survey_fact_bytes, dir_out.directive_table_passes, dir_out.witness_counts))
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
pub(super) struct NsCache<'a> {
    rule: &'a MigrateRule,
    by_ns: HashMap<DeclId, NsInfo>,
    steps: u64,
}

impl<'a> NsCache<'a> {
    pub(super) fn new(rule: &'a MigrateRule) -> Self {
        NsCache { rule, by_ns: HashMap::new(), steps: 0 }
    }

    pub(super) fn steps(&self) -> u64 {
        self.steps
    }

    /// Finds the innermost `DeclKind::Namespace` at or enclosing `d`, if any.
    fn nearest_ns(&mut self, ast: &Ast, d: DeclId) -> Option<DeclId> {
        let mut cur = Some(d);
        for _ in 0..256 {
            let x = cur?;
            self.steps = self.steps.saturating_add(1);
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
        self.steps = self.steps.saturating_add(1);
        if !self.by_ns.contains_key(&ns) {
            let mut path_with_anon: Vec<Vec<u8>> = Vec::new();
            let mut has_anon = false;
            let mut cur = Some(ns);
            for _ in 0..256 {
                let Some(x) = cur else { break };
                self.steps = self.steps.saturating_add(1);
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
    pub(super) fn under_from(&mut self, ast: &Ast, d: DeclId) -> bool {
        let Some(ns) = self.nearest_ns(ast, d) else { return false };
        self.info_of_ns(ast, ns).under_from
    }

    /// Whether `ns` is a namespace around both `rule.from` and `rule.to`, or an inline
    /// or unnamed one in such a namespace: what it holds is found from either side.
    pub(super) fn around_rule(&mut self, ast: &Ast, ns: DeclId) -> bool {
        let named = std::iter::successors(Some(ns), |&c| ast.decls.get(c).ctx())
            .find(|&c| !ast.is_inline_namespace(c) && !ast.is_anonymous_namespace(c));
        let path = named.map(|c| self.path_with_anon(ast, c)).unwrap_or_default();
        [&self.rule.from, &self.rule.to]
            .iter()
            .all(|side| path.len() < side.len() && side.starts_with(&path))
    }

    /// FR11: whether namespace `ns` is strictly inside `rule.from` (its path is longer
    /// than `from` and starts with it).
    pub(super) fn strictly_under_from(&mut self, ast: &Ast, ns: DeclId) -> bool {
        let from_len = self.rule.from.len();
        let Some(n) = self.nearest_ns(ast, ns) else { return false };
        let info = self.info_of_ns(ast, n);
        info.under_from && info.path_with_anon.len() > from_len
    }

    /// O(1) amortised check: whether namespace `ns` has path equal to `rule.from`.
    pub(super) fn is_from_root(&mut self, ast: &Ast, ns: DeclId) -> bool {
        let from_len = self.rule.from.len();
        let Some(n) = self.nearest_ns(ast, ns) else { return false };
        let info = self.info_of_ns(ast, n);
        info.under_from && info.path_with_anon.len() == from_len
    }

    /// Whether namespace `ns` names a namespace on the `--from` chain: `rule.from` or one
    /// of its enclosing namespaces (design 254r §1.2, B-qual).
    pub(super) fn on_from_chain(&mut self, ast: &Ast, ns: DeclId) -> bool {
        if ast.decls.get(ns).kind() != DeclKind::Namespace {
            return false;
        }
        let rule = self.rule;
        let info = self.info_of_ns(ast, ns);
        !info.path_with_anon.is_empty()
            && info.canonical_path.is_some()
            && rule.from.starts_with(&info.path_with_anon)
    }

    /// O(1) amortised check: whether `d` lies under `rule.to` (including inside
    /// an anonymous namespace beneath `rule.to`, for local residents).
    pub(super) fn under_to(&mut self, ast: &Ast, d: DeclId) -> bool {
        let Some(ns) = self.nearest_ns(ast, d) else { return false };
        self.info_of_ns(ast, ns).under_to
    }

    /// Returns the canonical namespace path enclosing `d` (outermost first), or
    /// `None` if `d` is inside an anonymous namespace.
    pub(super) fn canonical_path(&mut self, ast: &Ast, d: DeclId) -> Option<Vec<Vec<u8>>> {
        let Some(ns) = self.nearest_ns(ast, d) else { return Some(Vec::new()) };
        self.info_of_ns(ast, ns).canonical_path.clone()
    }

    /// Returns the namespace path enclosing `d` (outermost first), representing
    /// each anonymous namespace segment as `"(anonymous)"` (W3).
    pub(super) fn path_with_anon(&mut self, ast: &Ast, d: DeclId) -> Vec<Vec<u8>> {
        let Some(ns) = self.nearest_ns(ast, d) else { return Vec::new() };
        self.info_of_ns(ast, ns).path_with_anon.clone()
    }
}

/// How a token reached the text: written in a file (tier 0), a macro argument (tier 1),
/// a macro replacement-list token (tier 2), or made by `##` in a definition (tier 3)
/// (design 254r §1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpellTier {
    File,
    Arg,
    Body,
    Made,
}

/// [`FileCache::spelled_class`]: the list class of the file a token was written in and
/// how, or `Outside` when no listed file wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelled {
    In(FileClass, SpellTier),
    Outside,
}

/// Memoises subject path, [`FileClass`] and whether an ownership entry covers it per [`FileId`] (MF2).
pub(super) struct FileCache<'a> {
    pub(super) ownership: &'a Ownership,
    subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
    entries: HashMap<FileId, (Option<Vec<u8>>, FileClass, bool)>,
    steps: u64,
}

impl<'a> FileCache<'a> {
    pub(super) fn new(
        ownership: &'a Ownership,
        subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
    ) -> Self {
        FileCache { ownership, subject_path, entries: HashMap::new(), steps: 0 }
    }

    pub(super) fn steps(&self) -> u64 {
        self.steps
    }

    fn get(&mut self, file: FileId) -> &(Option<Vec<u8>>, FileClass, bool) {
        self.steps = self.steps.saturating_add(1);
        self.entries.entry(file).or_insert_with(|| {
            let path = (self.subject_path)(file);
            if is_file_path(&path) {
                let (class, idx) = self.ownership.class_of(&path);
                (Some(path), class, idx.is_some())
            } else {
                (None, FileClass::ReadOnly, false)
            }
        })
    }

    /// Canonical file path of `file`, or `None` if not a file path.
    pub(super) fn path(&mut self, file: FileId) -> Option<&[u8]> {
        self.get(file).0.as_deref()
    }

    /// Ownership [`FileClass`] of `file`.
    pub(super) fn class(&mut self, file: FileId) -> FileClass {
        self.get(file).1
    }

    /// Whether `file` is covered by an entry in `owned`, `readonly`, or `rebuilt` (OWN-G2).
    pub(super) fn is_listed(&mut self, file: FileId) -> bool {
        self.get(file).2
    }

    /// Whether `file` is owned (`FileClass::Owned`).
    pub(super) fn is_owned(&mut self, file: FileId) -> bool {
        self.class(file) == FileClass::Owned
    }

    /// [`FileId`] and [`FileClass`] of `loc` (expansion location) without
    /// cloning the file path.
    pub(super) fn expansion_class(
        &mut self,
        sm: &SourceManager,
        loc: Loc,
    ) -> Option<(FileId, FileClass)> {
        if !loc.is_valid() {
            return None;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let (file, _) = sm.offset_of(exp)?;
        let (path_opt, class, _) = self.get(file);
        path_opt.as_ref()?;
        Some((file, *class))
    }

    /// Where the token at `loc` was **written** (design 254r §1.2, P2: can its text be
    /// rewritten), never where a macro holding it was used (that is
    /// [`FileCache::expansion_class`], P1). Composes two Kiln records only:
    /// `SourceManager::spelling_loc` for a token somebody wrote (a file token, a
    /// replacement-list token, a macro-argument token, through any depth), and
    /// `PpRecord::origin` → `Origin::Made { exp, kind: Paste }` → the pasting
    /// definition's `#define` for a token made by `##`. A macro has no class of its own:
    /// it is the class of the file its `#define` is spelled in, however that file was
    /// reached (`-include` too). Everything else (another kind of made token, an
    /// imported or unknown location, a builtin, predefined, command-line or restored
    /// definition, a location in no listed file path) is [`Spelled::Outside`].
    pub(super) fn spelled_class(
        &mut self,
        sm: &SourceManager,
        pp: Option<&PpRecord>,
        loc: Loc,
    ) -> Spelled {
        if !loc.is_valid() {
            return Spelled::Outside;
        }
        if !loc.is_macro() {
            return self.spelled_at(sm, loc, SpellTier::File);
        }
        let Some(pp) = pp else { return Spelled::Outside };
        match pp.origin(sm, loc) {
            Origin::File(at) => self.spelled_at(sm, at, SpellTier::File),
            Origin::Body { exp, .. } => {
                if !pp.def(pp.exp(exp).def).source.is_file() {
                    return Spelled::Outside;
                }
                self.spelled_at(sm, sm.spelling_loc(loc), SpellTier::Body)
            }
            Origin::Arg { .. } => self.spelled_at(sm, sm.spelling_loc(loc), SpellTier::Arg),
            Origin::Made { exp: Some(e), kind: MadeKind::Paste, .. } => {
                let def = pp.def(pp.exp(e).def);
                if !def.source.is_file() {
                    return Spelled::Outside;
                }
                self.spelled_at(sm, def.hash, SpellTier::Made)
            }
            Origin::Made { .. } | Origin::Imported { .. } | Origin::Unknown => Spelled::Outside,
        }
    }

    /// [`Spelled`] of the file location `at` (the list class of its file by its own
    /// path), or `Outside` when it is a macro location or in no file path.
    fn spelled_at(&mut self, sm: &SourceManager, at: Loc, tier: SpellTier) -> Spelled {
        if !at.is_valid() || at.is_macro() {
            return Spelled::Outside;
        }
        let Some((file, _)) = sm.offset_of(at) else { return Spelled::Outside };
        let (path_opt, class, _) = self.get(file);
        if path_opt.is_none() {
            return Spelled::Outside;
        }
        Spelled::In(*class, tier)
    }

    /// Canonical file path and [`FileClass`] of `loc` (expansion location).
    pub(super) fn expansion_file(
        &mut self,
        sm: &SourceManager,
        loc: Loc,
    ) -> Option<(Vec<u8>, FileClass)> {
        if !loc.is_valid() {
            return None;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let (file, _) = sm.offset_of(exp)?;
        let (path_opt, class, _) = self.get(file);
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
    /// Friend links whose name can take the path of its namespace. The fold drops one
    /// if every reader says so and a dependency declares the friend.
    pub path_links: BTreeSet<(Digest, Digest, Vec<u8>)>,
    /// Links in `links` backed by a definition inside the class's text.
    physical_links: BTreeSet<(Digest, Digest, Vec<u8>)>,
    /// Writing unit key (the class, or the block declaration's function's unit) -> the
    /// tied unit keys its text writes.
    pub by_class: HashMap<Digest, BTreeSet<Digest>>,
    /// FR10/FR11: a unit with no key (its unit entity) -> the keyed units that must stay
    /// with it: the friends a keyless class first declares (FR10), the keyed primary of a
    /// keyless specialisation (WJ1), the units that use it by a name only their namespace
    /// finds (WJ2). Recorded at its spans, where its own `unkeyed` entry pins the block,
    /// so they stay with it; when no opening of this translation unit holds it, an
    /// `unkeyed` entry at each partner's spans instead (`members.rs`).
    pub by_keyless_unit: HashMap<DeclId, BTreeSet<Digest>>,
    /// FR10: a class's unit key -> the friends it first declares that have no unit key
    /// (`(name, cause)`), each recorded as an `unkeyed` entry at the class's spans.
    /// FR11: also any keyed unit tied to a keyless unit no opening holds.
    pub unkeyed_by_class: HashMap<Digest, BTreeSet<(String, String)>>,
    /// FR11 (WJ2): a content-keyed unit (its entity: a `static_assert`, a using-enum, a
    /// using-directive) whose text uses a keyless unit -> `unkeyed` entries at its spans.
    pub unkeyed_by_text: HashMap<DeclId, BTreeSet<(String, String)>>,
    /// FR11 (WJ2): uses of a keyless unit held by no declaration (a namespace's own
    /// text): `unkeyed` entries at the member span holding the location.
    pub unkeyed_at: Vec<keyless::TextUse>,
    /// FR11: each keyless unit's `(name, cause)`.
    pub keyless_label: HashMap<DeclId, (String, String)>,
    /// Unit entities on friend links or written at a class's member span. Even when
    /// the digest does not list one (such as a hidden friend in a class template's
    /// pattern), the fold needs its ownership entry.
    pub endpoints: BTreeMap<Digest, DeclId>,
}

impl FriendTies {
    /// Ties keyed unit `key` to keyless unit `keyless`.
    pub(super) fn tie(&mut self, keyless: DeclId, key: Digest) {
        self.by_keyless_unit.entry(keyless).or_default().insert(key);
    }

    /// Remembers keyless unit `r`'s name and cause.
    pub(super) fn label(&mut self, ast: &Ast, r: DeclId, cause: &str) {
        self.keyless_label
            .entry(r)
            .or_insert_with(|| (slip_digest::display_name(ast, r), cause.to_owned()));
    }
}

/// Collects the ties from Kiln's resolved friends in this observer.
#[allow(clippy::too_many_lines, reason = "the reasons that end a friend's tie, in order")]
pub(super) fn friend_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<FriendTies, String> {
    let ast = unit.ast();
    let mut out = FriendTies::default();
    let mut holders = holder::HolderCache::default();
    let mut friend_names = None;
    let mut without_path = None;
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.kind() != DeclKind::Friend || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(class) = node.ctx() else { continue };
        let class_ent = holder::unit_or_closure(ast, keys, &mut holders, class);
        if !ns_cache.under_from(ast, class_ent) {
            continue;
        }

        let binding = ast.friend_binding(d);
        let written_target = ast.decls.friend_target(d);
        let qualified = binding.rule == FriendBindingRule::Qualified;
        // Every other name in a function's declarator needs its path too.
        let mut paths_for_all = || {
            !requalify::befriends_function(ast, d)
                || !without_path
                    .get_or_insert_with(|| {
                        requalify::friends_without_path(unit, ns_cache, file_cache)
                    })
                    .contains(&node.loc())
        };
        // An ordinary reference: its name has a path already.
        if qualified && paths_for_all() {
            continue;
        }
        let takes_path = !qualified
            && finds_friend(ast, d)
            && qualifiable_friend(unit, &mut friend_names, d, written_target)
            && paths_for_all();
        // The friend in the pattern of a class template looks like a first declaration
        // written there, whatever its name finds.
        let written_member =
            (!takes_path).then(|| written_friend_member(unit, d, class, written_target)).flatten();
        if let Some((member, definition)) = written_member {
            let member = ast.described_template(member).unwrap_or(member);
            let member_ent = holder::unit_or_closure(ast, keys, &mut holders, member);
            record_friend_unit(
                unit,
                keys,
                file_cache,
                &mut out,
                FriendPlacement::Written(definition),
                member_ent,
                class_ent,
            );
        }

        let bound = binding.bound.or_else(|| match ast.friend_entity(d) {
            FriendEntity::Redeclares(entity) => Some(entity),
            FriendEntity::NewFriendOnly(entity) => ast
                .pattern_friend_declared(ast.entity_key(entity))
                .filter(|&chain| keys.entity(entity) == chain),
            FriendEntity::NamedPerSpecialization(_) | FriendEntity::Type => None,
        });
        let Some(bound) = bound else {
            if qualified || binding.status() == FriendBindingStatus::DeferredToInstantiation {
                continue;
            }
            let form = ast.decls.friend_form_row(d);
            let dependent_form =
                form.is_some_and(|row| row.flags.contains(FriendFormFlags::DEPENDENT));
            let dependent_type = matches!(
                written_target,
                FriendTarget::Type { ty, .. } if ast.types.is_dependent(ty)
            );
            if dependent_form || dependent_type {
                continue;
            }
            return Err(format!(
                "unit_unknown: friend of {} under --from has no recorded binding",
                slip_digest::display_name(ast, class_ent)
            ));
        };

        let mut tie_to = |target| {
            let target = ast.described_template(target).unwrap_or(target);
            let friend_ent = holder::unit_or_closure(ast, keys, &mut holders, target);
            record_friend_unit(
                unit,
                keys,
                file_cache,
                &mut out,
                if takes_path {
                    FriendPlacement::Path(node.loc())
                } else {
                    FriendPlacement::Binding(node.loc())
                },
                friend_ent,
                class_ent,
            );
        };
        if binding.introduces {
            for redecl in ast.redecls_of(bound) {
                let row = ast.decls.get(redecl);
                if row.misc().friend() == FriendKind::None
                    && row.ctx().is_some_and(|c| {
                        let scope = ast.redecl_context(c);
                        matches!(
                            ast.decls.get(scope).kind(),
                            DeclKind::Namespace | DeclKind::TranslationUnit
                        )
                    })
                {
                    tie_to(redecl);
                }
            }
        } else {
            tie_to(bound);
        }
    }
    Ok(out)
}

/// Whether a lookup at friend declaration `d` finds its entity, or the template of
/// that: some declaration before `d` is no friend and not at block scope. This asks
/// Kiln's chain of declarations and not the friend status of the function that `d`
/// declares, which is `Undeclared` for each friend in the pattern of a class
/// template, as in Clang ([temp.friend]/1).
fn finds_friend(ast: &Ast, d: DeclId) -> bool {
    let binding = ast.friend_binding(d);
    let entity = match ast.friend_entity(d) {
        FriendEntity::Redeclares(entity) => Some(entity),
        FriendEntity::Type => binding.bound,
        FriendEntity::NewFriendOnly(_) | FriendEntity::NamedPerSpecialization(_) => None,
    };
    let Some(entity) = entity.filter(|_| !binding.introduces) else { return false };
    let named = ast.spec_info(entity).map_or(entity, |(_, info)| info.template);
    ast.redecls_of(ast.entity_key(named)).any(|r| {
        r < d
            && ast.decls.get(r).misc().friend() == FriendKind::None
            && !is_block_scope_namespace_member(ast, r)
    })
}

/// Whether a read-only file declares `d`'s entity where a lookup in its
/// namespace finds it: not as a friend and not at block scope. Such an entity
/// stays in every observer (S1), and a path finds it.
fn declared_in_dependency(
    ast: &Ast,
    sm: &SourceManager,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
) -> bool {
    ast.redecls_of(ast.entity_key(d)).any(|r| {
        let row = ast.decls.get(r);
        row.misc().friend() == FriendKind::None
            && !is_block_scope_namespace_member(ast, r)
            && file_cache
                .expansion_file(sm, row.loc())
                .is_some_and(|(_, class)| class == FileClass::ReadOnly)
    })
}

/// Whether the name of friend declaration `d` can take the path of the
/// namespace that declares its entity. A definition cannot ([class.friend]/6),
/// an operator name is not respelled, a name made by a macro belongs to every
/// expansion, and an inline namespace the text does not name is not spelled.
/// A C function that another scope declares too has a second name there. A
/// function that is first declared at block scope gets no verdict from the
/// judge, so an image that respells it is refused with every reader of it.
/// `names` is the unit's written friend names, collected at the first question.
/// An instantiated friend has the location of the written one.
fn qualifiable_friend(
    unit: &Unit<'_>,
    names: &mut Option<HashMap<Loc, (DeclId, Loc)>>,
    d: DeclId,
    target: FriendTarget,
) -> bool {
    let ast = unit.ast();
    if let FriendTarget::Decl(target) = target {
        let decl = ast.template_info(target).and_then(|info| info.pattern).unwrap_or(target);
        if written_friend_definition(ast, unit.sm(), decl).is_some() {
            return false;
        }
    }
    let names = names.get_or_insert_with(|| {
        let refs = &ast.written_refs;
        refs.iter()
            .filter_map(|(id, row)| Some((refs.declared(id)?, (row.entity?, row.range.lo))))
            .filter(|&(d, _)| ast.decls.get(d).kind() == DeclKind::Friend)
            .map(|(d, name)| (ast.decls.get(d).loc(), name))
            .collect()
    });
    let Some(&(entity, name)) = names.get(&ast.decls.get(d).loc()) else { return false };
    if is_block_scope_namespace_member(ast, ast.entity_key(entity)) {
        return false;
    }
    let home = ast.enclosing_namespace(entity);
    let elsewhere = ast.redecls_of(ast.entity_key(entity)).any(|r| {
        ast.decls.get(r).misc().friend() == FriendKind::None && ast.enclosing_namespace(r) != home
    });
    if elsewhere {
        return false;
    }
    let node = ast.decls.get(entity);
    let in_inline = std::iter::successors(node.ctx(), |&c| ast.decls.get(c).ctx())
        .any(|c| ast.decls.namespace(c).is_some_and(NamespaceData::is_inline));
    node.name().as_ident().is_some() && name.is_file() && !in_inline
}

/// A friend written at the class's member span, plus its definition location
/// when the class physically writes the definition.
fn written_friend_member(
    unit: &Unit<'_>,
    friend: DeclId,
    class: DeclId,
    target: FriendTarget,
) -> Option<(DeclId, Option<Loc>)> {
    let ast = unit.ast();
    match target {
        FriendTarget::Decl(target) => {
            let decl = ast.template_info(target).and_then(|info| info.pattern).unwrap_or(target);
            let owner = ast.decls.lexical_ctx(friend);
            let definition = owner
                .filter(|owner| ast.decls.lexical_ctx(decl) == Some(*owner))
                .and_then(|_| written_friend_definition(ast, unit.sm(), decl));
            (definition.is_some()
                || (ast.decls.get(decl).misc().friend() == FriendKind::Undeclared
                    && ast.decls.lexical_ctx(decl) == Some(class)))
            .then_some((target, definition))
        }
        FriendTarget::Type { owned_tag, .. } => owned_tag.map(|tag| (tag, None)),
    }
}

/// Returns the location of the friend definition written inside the class. A
/// substituted friend has no extent of its own, so use Kiln's written pattern.
fn written_friend_definition(ast: &Ast, sm: &SourceManager, decl: DeclId) -> Option<Loc> {
    let written = ast.function_pattern(decl);
    let function = ast.decls.function(written)?;
    if ast.definition(written) != Some(written) && !function.spec.is_deleted() {
        return None;
    }
    let class = ast.decls.lexical_ctx(written)?;
    ast.decls.record(class)?;
    let extent = ast.decl_extent(written)?.full;
    let (file, lo, hi) = members::file_span_offsets(sm, extent)?;
    let (class_file, class_lo, class_hi) =
        members::file_span_offsets(sm, ast.decl_extent(class)?.body)?;
    (class_file == file && class_lo <= lo && hi <= class_hi).then_some(extent.lo)
}

#[derive(Clone, Copy)]
enum FriendPlacement {
    Written(Option<Loc>),
    Binding(Loc),
    /// A binding edge whose name can take a path.
    Path(Loc),
}

/// Records a written member and its physical definition, or a binding edge
/// to a separate declaration selected by Kiln.
fn record_friend_unit(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
    placement: FriendPlacement,
    friend_ent: DeclId,
    class_ent: DeclId,
) {
    let ast = unit.ast();
    let sm = unit.sm();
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
            return;
        }
    };
    let ck = match unit_key_why(ast, sm, keys, file_cache, class_ent) {
        Ok(ck) => ck,
        Err(why) => {
            if let Some(cause) = why {
                out.label(ast, class_ent, &cause);
            }
            out.tie(class_ent, fk);
            return;
        }
    };
    if fk == ck {
        return;
    }
    let loc = match placement {
        FriendPlacement::Written(definition) => {
            out.by_class.entry(ck).or_default().insert(fk);
            out.endpoints.entry(fk).or_insert(friend_ent);
            let Some(loc) = definition else { return };
            loc
        }
        FriendPlacement::Binding(loc) | FriendPlacement::Path(loc) => loc,
    };
    let Some((file, _)) = file_cache.expansion_file(sm, loc) else { return };
    let link = (fk, ck, file);
    if matches!(placement, FriendPlacement::Written(_)) {
        out.physical_links.insert(link.clone());
    }
    if matches!(placement, FriendPlacement::Path(_)) {
        out.path_links.insert(link);
    } else {
        out.links.insert(link);
    }
    out.endpoints.entry(fk).or_insert(friend_ent);
    out.endpoints.entry(ck).or_insert(class_ent);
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
    let mut holders = holder::HolderCache::default();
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
        let mut writer =
            past_requires_body(ast, keys, function, namespace_scope_unit(ast, keys, function));
        // A lambda at namespace scope (a variable's initializer, a default argument, a
        // template parameter's default argument): its closure is no unit; the declaration
        // its text is part of is (`Ast::closure_owner`, mapped through `holder::closure_owner`:
        // Kiln's `text_owner` plus parameter projection).
        for _ in 0..64 {
            match holder::closure_owner(ast, &mut holders, writer) {
                holder::ClosureStep::None => break,
                holder::ClosureStep::Outside | holder::ClosureStep::NamespaceOrBlock => {
                    return Err(format!(
                        "unit_unknown: {} under --from is declared at block scope in a lambda \
                         owned by no declaration, so no unit carries its text and it cannot be \
                         requalified (`spec/migrate.md` §2.2, kind 3)",
                        name()
                    ));
                }
                holder::ClosureStep::UnattachedParam => {
                    return Err(format!(
                        "unit_unknown: {} under --from is declared at block scope in a lambda \
                         whose owner (a parameter or a template parameter) has no function or \
                         template, so no unit carries its text (`spec/migrate.md` §2.2, kind 3)",
                        name()
                    ));
                }
                holder::ClosureStep::Decl(text_owner) => {
                    writer = past_requires_body(
                        ast,
                        keys,
                        text_owner,
                        namespace_scope_unit(ast, keys, text_owner),
                    );
                }
            }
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
        let Some((file, _)) = file_cache.expansion_file(sm, node.loc()) else {
            return Err(fail("the declaration is in no file"));
        };
        out.by_class.entry(wk).or_default().insert(tk);
        out.links.insert((tk, wk, file));
    }
    Ok(())
}

/// N-L3 (WP-175 re-check l): the unit whose text holds declaration `d`, given `w`, its
/// [`namespace_scope_unit`]: `w`, unless `w` is a requires-expression's body
/// (`RequiresExprBody`) at namespace scope (`concept C = requires { [] {...}; };`, a
/// requires-expression in a template's requires-clause). The body is no declaration a
/// reader names and has no closure owner, so the walk does not stop there: it takes the
/// outermost closure type between `d` and the body, whose `Ast::closure_owner` is the
/// declaration holding the requires-expression (the concept, or the template whose
/// requires-clause it is), as Kiln's `closure_owner_default` looks past the body. The
/// body itself when no closure is on the way (a requires-expression's parameter).
pub(super) fn past_requires_body(ast: &Ast, keys: &Keys<'_>, d: DeclId, w: DeclId) -> DeclId {
    if ast.decls.get(w).kind() != DeclKind::RequiresExprBody {
        return w;
    }
    let mut cur = keys.entity(d);
    let mut closure = None;
    for _ in 0..256 {
        if cur == w {
            return closure.unwrap_or(w);
        }
        if ast.closure_lambda(cur).is_some() {
            closure = Some(cur);
        }
        let Some(p) = ast.decls.get(cur).ctx() else { break };
        cur = keys.entity(p);
    }
    w
}

/// True iff `d` is a block-scope `extern` variable or block-scope function declaration:
/// Kiln's `Ast::is_block_scope_extern` (WP-219 T9).
fn is_block_scope_namespace_member(ast: &Ast, d: DeclId) -> bool {
    ast.is_block_scope_extern(d)
}

// ---------------------------------------------------------------------------
// Shared AST helpers

/// Maps a class-, function-, or variable-template instantiation (implicit,
/// explicit, or undeclared — everything except an explicit specialisation or
/// partial specialisation) to its primary template entity (`09` §2 & §4 S2,
/// W4 & WA3).
fn canonical_unit_entity(ast: &Ast, entity: &dyn Fn(DeclId) -> DeclId, cur: DeclId) -> DeclId {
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

/// True iff `e` is a TU-local entity (internal linkage or inside an unnamed
/// namespace) whose identity must be scoped by `(key, declaring_file)` (MF-B).
/// The criterion of a unit id (`spec/model.md` §3.1), shared with `slip
/// declare` and `slip units`: [`slip_digest::query::is_tu_local`].
pub(super) fn is_internal_linkage(ast: &Ast, e: DeclId) -> bool {
    slip_digest::query::is_tu_local(ast, e)
}

/// Returns the fold unit key (the unit id, `spec/model.md` §3.1) for namespace-scope
/// entity `unit_ent`: its raw pre-image `KeyId` for program-wide entities, or
/// `local_unit_key(raw, decl_file)` scoped by the file of its first declaration in the
/// TU for internal-linkage / unnamed-namespace entities (MF-B), as
/// `slip_digest::query::Keys::unit_id` gives it.
pub(super) fn unit_key(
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
///
/// `_sm` and `_file_cache` are no longer read: the file a TU-local unit id hashes is
/// `slip_digest`'s (`Keys::unit_id`), never worked out here.
pub(super) fn unit_key_why(
    ast: &Ast,
    _sm: &SourceManager,
    keys: &mut Keys<'_>,
    _file_cache: &mut FileCache<'_>,
    unit_ent: DeclId,
) -> Result<Digest, Option<String>> {
    // The one function that gives a unit id (`slip_digest::query::unit_id_of`, review
    // of P-b finding 1): `slip units` and `slip declare` take theirs from it too.
    match keys.unit_id(unit_ent) {
        Ok(id) => Ok(id),
        Err(NoUnitId::Key(NoKey::Indeterminate(cause))) => {
            Err(Some(format!("indeterminate: {cause}")))
        }
        Err(NoUnitId::Key(_)) => Err(None),
        Err(NoUnitId::NoFile) => {
            // N-J1 (FR11): the file is the expansion file, so a TU-local unit a macro
            // writes is in the file of its invocation; one with no file at all (a
            // predefined or command-line buffer) is not known to arise. Kept as a cause,
            // and asserted unreachable in debug builds (`spec/migrate.md` §4.4).
            debug_assert!(
                false,
                "N-J1: a TU-local unit under --from declared in no file: {}",
                slip_digest::display_name(ast, unit_ent)
            );
            Err(Some("a TU-local unit declared in no file".to_owned()))
        }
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
pub(super) fn namespace_scope_unit(ast: &Ast, keys: &Keys<'_>, d: DeclId) -> DeclId {
    namespace_scope_unit_by(ast, &|x| keys.entity(x), d)
}

/// [`namespace_scope_unit`] with the entity of a declaration given as `entity`
/// (the walk's, [`Keys::entity`], which [`slip_digest::query::entity`] is): for
/// a reader with no keys, the requalifier's rows (an argument-dependent route's
/// bringer's carrier, WP-398).
pub(super) fn namespace_scope_unit_by(
    ast: &Ast,
    entity: &dyn Fn(DeclId) -> DeclId,
    d: DeclId,
) -> DeclId {
    let mut cur = entity(d);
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

/// The re-declarations of each namespace alias (WP-192 fix round 2, WB2).
///
/// **Kiln workaround** (`docs/requests/kiln-workarounds.md`, "namespace alias
/// re-declarations"): Kiln links no redeclaration chain for a `NamespaceAlias`
/// (`kiln/spec/ast.md` §4.2: an alias's `prev` "is not yet a redeclaration-chain
/// link"), so [`Ast::first`] is the declaration itself, and
/// `namespace GL = legacy::in; namespace GL = legacy::in;` are two unrelated
/// declarations to every map keyed by it. A use names the one declaration Kiln's
/// lookup chose (after the second, the second). Here an alias's re-declarations are the alias declarations with the same
/// declaring scope ([`alias_scope`]), the same name and the same namespace
/// ([`Ast::resolve_alias`]): exactly what [namespace.alias]/2 allows a
/// re-declaration to be. Removed when Kiln chains them (then `ast.first(d)` and
/// `ast.redecls` serve).
///
/// A block-scope alias's scope is its function (Kiln records no block): two
/// declarations of one name and namespace in sibling blocks of one function are
/// grouped too. That over-credits reach, never under-credits it.
pub(super) struct AliasRedecls {
    /// Each alias with re-declarations -> the group's first declaration (lowest id).
    canon: HashMap<DeclId, DeclId>,
    /// The group's first declaration -> every declaration of the group, ascending.
    groups: HashMap<DeclId, Vec<DeclId>>,
}

impl AliasRedecls {
    /// One pass over the translation unit's declarations.
    pub(super) fn build(ast: &Ast) -> AliasRedecls {
        let mut by_identity: HashMap<(DeclId, DeclName, DeclId), Vec<DeclId>> = HashMap::new();
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::NamespaceAlias {
                continue;
            }
            let Some(scope) = alias_scope(ast, d) else { continue };
            let target = ast.resolve_alias(d);
            if target == d {
                continue;
            }
            by_identity.entry((scope, ast.decls.get(d).name(), target)).or_default().push(d);
        }
        let mut canon = HashMap::new();
        let mut groups = HashMap::new();
        for (_, mut decls) in by_identity {
            if decls.len() < 2 {
                continue;
            }
            decls.sort_unstable();
            let first = decls[0];
            for &d in &decls {
                canon.insert(d, first);
            }
            groups.insert(first, decls);
        }
        AliasRedecls { canon, groups }
    }

    /// The representative of `d`'s re-declarations (its first declaration); `d` itself
    /// for an alias declared once, or for any other declaration.
    pub(super) fn canon(&self, d: DeclId) -> DeclId {
        self.canon.get(&d).copied().unwrap_or(d)
    }

    /// Every declaration of the alias `d` declares, `d` included, ascending.
    pub(super) fn all(&self, d: DeclId) -> impl Iterator<Item = DeclId> + '_ {
        let group = self.canon.get(&d).and_then(|c| self.groups.get(c));
        let single = group.is_none().then_some(d);
        group.into_iter().flatten().copied().chain(single)
    }
}

/// The scope that declares namespace alias `d`: its semantic context through
/// transparent linkage and `export` blocks (`Ast::redecl_context`), a namespace
/// by its first declaration (`Ast::primary_context`), the translation unit, or
/// (block scope) the function.
pub(super) fn alias_scope(ast: &Ast, d: DeclId) -> Option<DeclId> {
    ast.decls.get(d).ctx().map(|c| ast.primary_context(ast.redecl_context(c)))
}

/// True if `d` is an implicit or invalid declaration that should be skipped.
pub(super) fn is_synthetic_or_invalid(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    n.has(DeclFlags::IMPLICIT) || n.has(DeclFlags::INVALID)
}
