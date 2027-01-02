//! The verify task (`spec/verify.md` §5): one observer, one round, an
//! image, the declared changes; one shard of phase `verify` with a
//! verdict. Work package WP-052.
//!
//! [`verify`] does steps 0 to 6 of §5.2 with every guard of §5.3, writes
//! the post shard of §5.4 and the counters of §7.2; the shard's `binding`
//! of §9.1 in every shard (work package WP-114; under a rule table that is
//! not empty since WP-121), and its `rule_use` in an `ok` shard under a
//! rule table that is not empty (WP-121). It takes everything
//! it is parameterised by from [`Params`]; it reads neither the job's
//! `post` nor the worker's arguments (`spec/exec.md` §8.6).
//!
//! This decides verdicts. A verdict `verified` is made in two places
//! only: at the sums (step 3, `compare::verified`) and from a comparison
//! without findings (step 5, `compare::verdict`). Every other path ends
//! in an `unverifiable` verdict, a shard without a verdict (the
//! post-image does not parse), or the job's `Err`.

mod differing;
mod expansions;
pub(crate) mod map_digests;
pub(crate) mod outcome_digest;
mod pre_cache;
mod source_keys;
mod spelling_query;

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::hash::BuildHasher;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use slip_digest::map::{counters as walk_counters, with_input};
use slip_digest::spelling::{
    Requirement, Spelling, WalkInputs, check_and_ask, check_pre_string_claims,
    check_spellings_and_heads_with_requirements, exact_name_claims, qualified_name_claims,
};
use slip_digest::{
    Detail, MarkableEdit, NamesUnit, NominationWitnesses, Options, Output, ReadOnly, ReadOnlyFiles,
    Relax, RelaxScope, RelaxSide, RelaxTables, digest, digest_post, digest_relaxed,
    markable_edits_from_overlay,
};
use slip_exec::store::Store;
use slip_exec::worker::Job;
use slip_kiln::{Lookups, ParseOptions, observer_frontend_runs};
use slip_model::agreement::{Binding, ExistingUse, RuleUse, Surplus, Use};
use slip_model::declared::{Declared, ExistingOpening};
use slip_model::differing::DifferingRow;
use slip_model::digests::{Digests, Group, GroupClass, GroupSum};
use slip_model::formats::{clip_message, content_id};
use slip_model::fresh_name::{
    FreshCondition, FreshName, FreshState, OneName, new_names, one_new_name,
};
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::MigrateRule;
use slip_model::names::{NameNote, Names, NamesEntry};
use slip_model::overlay::Overlay;
use slip_model::owned_lists::OwnedList;
use slip_model::ownership::{FixedAs, FixedEntry, MadeEntry, OwnershipList};
use slip_model::relaxed::{Accepted, AttemptFeed, KeptPart, MemberContent, RelaxedUnit, SiteKind};
use slip_model::spellings::{Failed, Span, Spellings};
use slip_model::transform::Ownership;
use slip_model::verdict::{
    AttemptBlame, Blame, BlameClass, ByOutcome, Causes, ClearedNomination, Finding, FindingCause,
    FindingKind, FindingName, NotWaived, OneSidedDerivedSection, OneSidedSide, Verdict,
    VerdictKind,
};
use slip_model::{Command, Counter, Digest, FileRef, Observer, Phase, Shard, Status};
use slip_refactor::relocate::image_lookups_are_whole;
use slip_verify::compare::{
    AtSums, CompareError, Comparison, Exemptions, RelaxedContext, RelaxedStats, Unproven, at_sums,
    comparable, compare_groups_kept, contents_differ, names_changed, unverifiable, verdict,
    verified,
};
use slip_verify::guards::{
    OverlayGuard, SPANS_MISMATCH_REASON, check_overlay_spans, overlay_inputs,
};
use slip_verify::outcome;

use crate::args::SpellingQuery;
use crate::image::{Image, Resolver, Side, show_path};
use crate::skipped_includes::SkippedIncludes;
use crate::symbols::Compilers;
use crate::worker::post::{Loaded, Read, reads};
use crate::{locate, negatives};

/// A verify job's parameters (`spec/verify.md` §5; `spec/exec.md` §8.6).
/// The worker makes them from `job.post` and its own options, in one
/// place; nothing under [`verify`] reads either.
#[derive(Clone, Debug)]
pub struct Params {
    /// This run sees every compile of its databases.
    pub closed_world: bool,
    /// What the post walk is told of the skipped `#include`s of read-only
    /// files (`spec/verify.md` §2.1 limit (iii); WP-242).
    pub skipped_includes: SkippedIncludes,
    /// The round of the map shard compared against (`Job.post.pre`,
    /// §5.2 step 0). Not in `spec/exec.md` §8.6's `Params` as written:
    /// without it `verify` would have to read the job's `post`.
    pub pre: u64,
    pub declared: Declared,
    /// The content id of the `DECL` container `declared` was read from
    /// (`Job.post.declared`): the `declared` of the shard's `binding`
    /// (`spec/verify.md` §9.1).
    pub declared_id: Digest,
    pub image: Image,
    /// The rule of the migration the image is of, when its judge asks: a reader whose
    /// image has a lookup that is not whole for the move is `unverifiable`
    /// (`spec/verify.md` §5.2 step 2, WP-905).
    pub moved: Option<MigrateRule>,
    /// The run is one of `slip rename` (`--rename-request`): its one rule may be
    /// that of a namespace (`one_new_name`). A migration never says so.
    pub rename_request: bool,
    /// Whether the front end digests what the source and the image of such a
    /// reader resolve to, and compares the two (section 59, WP-953).
    pub outcome_digest: bool,
    /// Whether the front end is asked, for each name that the image refutes, which
    /// spellings reach the wanted declaration (section 61, WP-985).
    pub spelling_query: SpellingQuery,
    /// Whose symbols the shard gets, as the front end names them (section 57).
    pub symbols: Option<Arc<Compilers>>,
    /// Where a job writes what its parse of the source had, if its digests are not the
    /// map's (`spec/landed/migrate/WP-1119.md`).
    pub evidence: Option<PathBuf>,
    /// The findings a verdict keeps.
    pub limit: usize,
    /// The findings that are named (and, from WP-054, localised).
    pub locate: usize,
}

/// The pre shard of step 0, as read from the store.
struct Pre {
    // The exact earlier image, for span guards and the detailed pre walk.
    buffers: BTreeMap<Vec<u8>, Arc<[u8]>>,
    shard: Shard,
    /// Its content id.
    id: Digest,
}

/// Step 4 gives its comparison and the images only after its guards.
type PreParse = (PreImage, Result<Comparison, CompareError>, Option<locate::Side>);

/// What step 4 gives when its guards hold: the comparison, and the pre
/// side of step 6.
type Compared = (Result<Comparison, CompareError>, Option<locate::Side>, PreImage);

/// What step 5's tier (`spec/verify.md` §4 step 5, WP-342) reads of step
/// 4's walk of the pre-image: its digests, with the unit lists of `G`, and
/// what it says of each indeterminate key.
struct PreImage {
    /// [`map_digests::odd`] of it.
    odd: Option<String>,
    body_answers: expansions::Answers,
    directives: Directives,
    aliases: Aliases,
    digests: Digests,
    keys: Vec<outcome::KeyFacts>,
    /// `slip_digest::Output::nomination_keys` of the pre-image (WP-250).
    nominations: Vec<(Digest, KeyKind)>,
    /// `slip_digest::Output::directive_nominees` of the pre-image (WP-255).
    nominees: Vec<(Digest, String)>,
    /// Without a namespace rule, the pre-image's string sites a claim
    /// marks that [`qualified_name_claims`] gives and that does not hold
    /// (counter `verify.strings.qualified_name`, §7.4; WP-285).
    string_qualified: u64,
    /// Rule S on the pre-image (§4.5, WP-291): the sides of the
    /// determinate `derived_changed` findings' keys, and each declared
    /// site's place condition.
    sites: crate::verify_sites::PreSites,
}

/// `spec/verify.md` §5.2: the verify job of `job` with `params`, reading
/// the pre shard from `store`. The shard returned is for `job`'s observer,
/// phase `verify` and round; the worker validates and publishes it.
///
/// # Errors
///
/// A failure of the job, never a verdict: a job that is not of phase
/// `verify` or has a `transform`; a store that cannot be read; a pre shard
/// that is there but is not a valid shard of this observer, phase `map`
/// and round `params.pre`; an `OwnedList` blob named by the pre shard's
/// section 43 (`owned_lists`) that cannot be read from `store`, is missing,
/// or cannot be decoded when `Declared.existing_openings` is not empty; a
/// parse that fails (`Image::parse`); a `CompareError` (step 5), with the
/// observer's main file.
pub fn verify(store: &Store, job: &Job, params: &Params) -> Result<Shard, String> {
    verify_caching(store, job, params, &mut HashSet::new())
}

/// [`verify`], remembering the content ids of ownership list blobs already
/// published to `store` in `published` so a worker skips redundant
/// `Store::publish_blob` calls across observers (`spec/model.md` §8.9,
/// WP-150 stage 2).
///
/// # Errors
///
/// As [`verify`] (including an `OwnedList` blob named by section 43 that
/// cannot be read, is missing, or cannot be decoded when
/// `Declared.existing_openings` is not empty), plus a failure publishing an
/// ownership list blob.
pub fn verify_caching<S: BuildHasher>(
    store: &Store,
    job: &Job,
    params: &Params,
    published: &mut HashSet<Digest, S>,
) -> Result<Shard, String> {
    let sites = crate::verify_sites::sites(
        store,
        &params.declared,
        params.image.overlay_of().map(|(_, o)| o),
    );
    verify_caching_diagnostics(store, job, params, &sites, published, None, None, None)
}

#[allow(clippy::too_many_lines, reason = "the steps of §5.2 in their order, one guard each")]
#[allow(
    clippy::too_many_arguments,
    reason = "declared sites and the optional placement sink are independent verification inputs"
)]
pub(crate) fn verify_caching_diagnostics<S: BuildHasher>(
    store: &Store,
    job: &Job,
    params: &Params,
    declared_sites: &crate::verify_sites::Sites,
    published: &mut HashSet<Digest, S>,
    diagnostics: Option<&mut slip_kiln::diagnostics::Capture>,
    observation: Option<crate::worker::Observation<'_>>,
    placement: Option<&mut crate::verify_diagnostics::Placement>,
) -> Result<Shard, String> {
    let ladders = matches!(diagnostics, Some(slip_kiln::diagnostics::Capture::Ladder(_)));
    if job.phase != Phase::Verify {
        return Err("the verify task runs phase verify only; the job is of phase map".to_owned());
    }
    if job.transform.is_some() {
        return Err("a verify job with a transform".to_owned());
    }
    let files = params.declared.files();
    let observer = &job.observer;
    if !params.image.has_roles_of(observer.id) {
        // The verdict would not say that it was made with them.
        return Err(format!("the image has the roles of another reader than {}", observer.id));
    }

    // Step 0: the pre shard.
    let mut pre = read_pre(store, job, params.pre)?;
    let stored = pre.as_mut().and_then(|p| p.shard.digests.as_mut());
    let before = map_digests::before(params.evidence.as_deref(), observer.id);
    map_digests::spoil(stored, &observer.main.path, before);
    let pre_digests = pre
        .as_ref()
        .filter(|p| p.shard.outcome.status == Status::Ok)
        .and_then(|p| p.shard.digests.as_ref());
    // WP-223 FR1 (WA1): an entry `(n, F)` in `Declared.existing_openings`
    // applies to this observer ONLY if its own pre-image map shard records
    // an owned opening of `n` in `F` (section 43 `owned_lists`).
    let active_openings = active_existing_openings(
        store,
        pre.as_ref().map(|p| &p.shard),
        files,
        params.declared.existing_openings(),
    )?;

    // Step 1: the post-image, with detail `differing` from the pre shard's
    // sums when it is usable.
    let sums: Vec<GroupSum> =
        pre_digests.map(|d| d.groups.iter().map(Group::sum).collect()).unwrap_or_default();
    let detail = if pre_digests.is_some() { Detail::Differing(&sums) } else { Detail::None };
    let mut work = slip_model::VerifyWork::default();
    let sides = outcome_digest::Sides::asked(params, ladders);
    let walk = VerifyWalk {
        sides: sides.as_ref(),
        ladders,
        store,
        params,
        observer,
        pre,
        active_openings: &active_openings,
        declared_sites,
        work: &mut work,
    };
    let before = observer_frontend_runs();
    let (mut shard, judged) =
        step_1(store, walk, job.round, detail, diagnostics, observation, placement)?;
    let mut tells_places = false;
    if let Some(sides) = sides {
        let digest = sides.record(store, job, &shard);
        tells_places = digest.as_ref().is_some_and(|(_, tells)| *tells);
        shard.outcome_digest = digest.map(|(said, _)| said);
        if shard.outcome.status == Status::Ok {
            sides.record_counts(&mut shard);
        }
    }
    work.frontend_runs += observer_frontend_runs() - before;
    slip_exec::worker::set_verify_work(work);
    if shard.outcome.status != Status::Ok {
        // `not_parsed`: the parse task's shard, no digests, no verdict.
        return Ok(shard);
    }
    let Some(Judged { mut post, verdict, made, fixed, symbols, owners }) = judged else {
        return Err("the post-image parsed without error and the walk did not run".to_owned());
    };
    // Publish only after the parse and its callback have both succeeded.
    if params.symbols.is_some() {
        shard.symbols =
            Some(crate::symbols::publish(store, &observer.main.path, &symbols, &owners)?);
    }
    if !params.declared.rules().is_empty() {
        shard.pending_sites = crate::migrate_run::pending::publish(
            store,
            post.ownership_pending.as_ref().or(post.applied_pending.as_ref()),
            &post.skipped_includes,
        )?;
        post.ownership = Some(publish_ownership_lists(store, &made, &fixed, published)?);
    }
    if tells_places {
        let name = slip_verify::run::LITERAL_TABLE_COUNTER.to_owned();
        post.counters.push(Counter { name, value: 1 });
    }
    post.counters.append(&mut shard.counters);
    Ok(post.finish(&mut shard, verdict))
}

/// State kept while the front end owns the post unit. Only the final
/// loading iteration consumes the pre shard and runs the comparison.
struct VerifyWalk<'a> {
    sides: Option<&'a outcome_digest::Sides<'a>>,
    ladders: bool,
    store: &'a Store,
    params: &'a Params,
    observer: &'a Observer,
    pre: Option<Pre>,
    active_openings: &'a [ExistingOpening],
    declared_sites: &'a crate::verify_sites::Sites,
    work: &'a mut slip_model::VerifyWork,
}

struct Judged {
    post: Post,
    verdict: Verdict,
    made: Vec<slip_digest::Made>,
    fixed: Vec<slip_digest::Fixed>,
    symbols: Vec<slip_digest::symbols::Symbol>,
    owners: slip_model::migrate::symbols::Owners,
}

impl VerifyWalk<'_> {
    fn judge(
        &mut self,
        unit: &slip_kiln::Unit<'_>,
        input: &slip_digest::Input<'_>,
        mut output: Output,
        through: Option<Through<'_>>,
    ) -> Result<Judged, String> {
        let lookups = unit.lookups().ok_or("the front end recorded no lookup log")?;
        let mut made = std::mem::take(&mut output.made);
        let mut fixed = std::mem::take(&mut output.fixed);
        let symbols = std::mem::take(&mut output.symbols);
        let owners = std::mem::take(&mut output.owners);
        // Kiln runs this callback on its own thread. Count nested calls
        // here, separately from the worker thread's post loading loop.
        let before = observer_frontend_runs();
        let overlay = through.as_ref().map(|t| (t.loaded.overlay(), t.loaded.entries().to_vec()));
        let (mut post, verdict) =
            compare_live(self, unit.inputs(), lookups, input, output, through)?;
        self.work.frontend_runs += observer_frontend_runs() - before;
        moved_onto_existing(&post.one_sided, &mut made, &mut fixed);
        // Asked only of an observer that the comparison refuses.
        if verdict.kind == VerdictKind::Mismatch
            && let Some((overlay, read)) = overlay
        {
            let declared = &self.params.declared;
            post.fresh_name = fresh_name(unit, self.params, overlay, &post);
            if post.fresh_name.is_none() {
                post.fresh_names = fresh_names(unit, declared, overlay, &read, &post);
            }
        }
        Ok(Judged { post, verdict, made, fixed, symbols, owners })
    }
}

/// WP-1152. `Declared.existing` has keys of the whole program, and an entity that comes to one of
/// them in this image is matched like the one that had it before. This observer's own comparison
/// (`one_sided`) tells the two apart: the key from which the rule makes the other one is gone, and
/// the other one is new. Such an entity is in `made` and not in `fixed`, so the fold
/// (`spec/verify.md` §9.6) joins it with the one that another observer had there before. Where
/// this observer had both, the key is not new, and its own comparison answers.
fn moved_onto_existing(
    one_sided: &HashSet<(FindingKind, Digest)>,
    made: &mut Vec<slip_digest::Made>,
    fixed: &mut Vec<slip_digest::Fixed>,
) {
    fixed.retain(|f| {
        let came = f.moved.filter(|(was, _)| {
            one_sided.contains(&(FindingKind::Removed, *was))
                && one_sided.contains(&(FindingKind::Added, f.key))
        });
        let Some((key, rule)) = came else { return true };
        made.push(slip_digest::Made {
            key,
            rule,
            post: Some(f.key),
            file: f.file.clone(),
            line: f.line,
            column: f.column,
            name: f.name.clone(),
            entity: f.entity,
        });
        false
    });
}

/// Section 71 (`spec/landed/verify/WP-948.md`): in one rename request
/// ([`one_new_name`]), what the front end's records
/// of the image say of the two names. By itself it accepts nothing.
fn fresh_name(
    unit: &slip_kiln::Unit<'_>,
    params: &Params,
    overlay: &Overlay,
    post: &Post,
) -> Option<FreshName> {
    let name = one_new_name(params.declared.rules(), params.rename_request)?;
    Some(fresh_facts(unit, name, overlay, post))
}

/// Whether an edit wrote `[lo, hi)` of the image's file at `path`.
fn wrote(overlay: &Overlay, path: &[u8], lo: u64, hi: u64) -> bool {
    overlay.find(path).is_some_and(|index| {
        overlay
            .obligations_of(index)
            .any(|i| overlay.spellings.get(i).is_some_and(|o| (o.lo, o.hi) == (lo, hi)))
            || overlay.files[index].spans.iter().any(|s| {
                // An edit may keep the bytes that the two names share.
                (s.post_lo < hi && lo < s.post_hi)
                    || (s.post_lo == s.post_hi && lo <= s.post_lo && s.post_lo <= hi)
            })
    })
}

fn fresh_facts(
    unit: &slip_kiln::Unit<'_>,
    OneName { was, now, namespace }: OneName<'_>,
    overlay: &Overlay,
    post: &Post,
) -> FreshName {
    let wrote = |path: &[u8], lo: u64, hi: u64| wrote(overlay, path, lo, hi);
    let rename = slip_kiln::fresh_name::Rename { was, now, namespace, wrote: &wrote };
    let mut facts = slip_kiln::fresh_name::facts(unit, &rename);
    let FreshKeys { keys, beside, others, stop: _ } = post.fresh_keys.clone();
    (facts.keys, facts.beside, facts.others) = (keys, beside, others);
    let spellings = post.spellings.as_ref().map(|(s, _)| s);
    facts.n1 = with_spelling_checks(facts.n1, spellings, now);
    facts
}

/// Section 72 (`spec/landed/edits/WP-1005.md` §4): the facts of each rename
/// of a batch that has a fact in the reader (one of its rules met an entity)
/// or an edit in a file that the reader read (`read`: those files as they
/// are in the image). A rename that the rule for one rename does not cover,
/// alone or beside the others, fails its last condition.
fn fresh_names(
    unit: &slip_kiln::Unit<'_>,
    declared: &Declared,
    overlay: &Overlay,
    read: &[(&[u8], Arc<[u8]>)],
    post: &Post,
) -> Option<Vec<FreshName>> {
    let names = new_names(declared.rules())?;
    let used = |rule: usize| {
        let uses = post.rule_use.iter().flat_map(|u| &u.uses);
        uses.into_iter().any(|u| u.rule == rule as u64)
    };
    let edited = |now: &str| {
        read.iter().any(|(path, bytes)| {
            slip_kiln::scan::scan(bytes, now.as_bytes())
                .iter()
                .any(|h| !h.mention && wrote(overlay, path, h.lo, h.hi))
        })
    };
    let of_reader: Vec<_> =
        names.iter().filter(|n| n.rules.iter().any(|&r| used(r)) || edited(n.now)).collect();
    let facts = |n: &&slip_model::fresh_name::NewName<'_>| {
        // No line of a batch is of a namespace.
        let name = OneName { was: n.was, now: n.now, namespace: false };
        let mut facts = fresh_facts(unit, name, overlay, post);
        let why = if !n.one_scope {
            "the rename is of entities of several scopes"
        } else if of_reader.iter().any(|o| o.was == n.was && o.now != n.now) {
            // The rule says that every written A is one entity's; the names
            // of two entities cannot be told apart once both are A again.
            "another rename of the batch has the same old name in the reader"
        } else if declared.tokens().iter().any(|t| {
            // In whatever file: alone, the rename has the rule for no reader.
            // One that is no rename's is not told apart: it counts for each.
            !names.iter().any(|o| o.now != n.now && t.now == o.now.as_bytes())
        }) {
            "the rename has a declared token"
        } else {
            return facts;
        };
        if facts.records.is_held() {
            facts.records = FreshCondition::bare(FreshState::Fails, why, n.now);
        }
        facts
    };
    let list: Vec<FreshName> = of_reader.iter().map(facts).collect();
    (names.len() > 1 && !list.is_empty()).then_some(list)
}

/// N1 holds only when every spelling check of the reader passed too.
fn with_spelling_checks(
    n1: FreshCondition,
    spellings: Option<&Spellings>,
    now: &str,
) -> FreshCondition {
    if spellings.is_none_or(|s| s.failed.is_empty() && s.incomplete.is_empty()) || !n1.is_held() {
        return n1;
    }
    let why = "a spelling check of the rename did not pass";
    FreshCondition::bare(FreshState::Fails, why, now)
}

#[allow(clippy::too_many_lines, reason = "the steps of §5.2 in their order, one guard each")]
fn compare_live(
    walk: &mut VerifyWalk<'_>,
    post_inputs: &[FileRef],
    lookups: &Lookups,
    input: &slip_digest::Input<'_>,
    mut output: Output,
    mut through: Option<Through<'_>>,
) -> Result<(Post, Verdict), String> {
    let (params, observer, active_openings) = (walk.params, walk.observer, walk.active_openings);
    let declared_sites = walk.declared_sites;
    let pre = walk.pre.take();
    let pre_id = pre.as_ref().map_or(Digest([0; 32]), |p| p.id);
    let rules = params.declared.rules();
    let files = params.declared.files();
    let rules_id = params.declared.rules_id();
    let read_only_cuts = std::mem::take(&mut output.read_only_cuts);
    let created = params.declared.created();
    output.imports.retain(|row| {
        created.binary_search(&row.declaration).is_ok()
            && created.binary_search(&row.shadow).is_ok()
    });
    let mut post = Post::new(output, rules_id, !rules.is_empty());
    post.read_only_cuts = read_only_cuts_section(&read_only_cuts);
    if through.is_some() && slip_digest::has_linker_text(input) {
        let name = slip_verify::run::LINKER_TEXT_COUNTER.to_owned();
        post.counters.push(Counter { name, value: 1 });
    }
    post.spellings = through.as_mut().and_then(|t| t.spellings.take());
    let unverifiable_now =
        |post: Post, reason: &str| Ok((post, unverifiable(reason, pre_id, rules_id)));

    // Step 2: P1 to P3, G1, L1, G4, G5, G6, O2, N1, C.
    let Some(pre) = pre else {
        return unverifiable_now(post, "pre-image: no map shard");
    };
    if pre.shard.outcome.status != Status::Ok {
        let reason = format!("pre-image: the map shard is {}", pre.shard.outcome.status.name());
        return unverifiable_now(post, &reason);
    }
    // WP-136 (`spec/digest.md` §10, §12): carry the pre-image map shard's
    // `digest.invalid.unmarked` count into the verify shard so `Report`
    // flags an invariant breach on either side.
    post.pre_unmarked = pre
        .shard
        .counters
        .iter()
        .find(|c| c.name == "digest.invalid.unmarked")
        .map_or(0, |c| c.value);
    let Some(pre_digests) = pre.shard.digests.as_ref() else {
        return unverifiable_now(post, "pre-image: the map shard has no digests");
    };
    let guards = step_2_guards(params, observer, &pre, post_inputs, lookups, through.as_ref());
    if let Some(reason) = guards {
        return unverifiable_now(post, &reason);
    }
    // The declared world, not `closed_world`: a judge verifies with that one off.
    let closed_world = params.skipped_includes.closed_world;
    let whole = params.moved.as_ref();
    let whole = whole.map(|rule| image_lookups_are_whole(input.ast, rule, closed_world));
    if let Some(Err(reason)) = whole {
        return unverifiable_now(post, &reason);
    }
    if let Some(reason) = not_comparable(pre_digests, &post.digests) {
        return unverifiable_now(post, &reason);
    }
    // §4.4 (WP-112): the notes, on both paths that compare (a declared
    // rename leaves the sums equal). A map shard with digests has names
    // (`spec/model.md` §8.7), so this guard cannot fire on a shard the
    // store gave back; it is kept so that no note is ever "none" by default.
    let Some(pre_names) = pre.shard.names.as_ref() else {
        return unverifiable_now(post, "pre-image: the map shard has no names section");
    };
    let notes = names_changed(&pre_names.units, &post.names.units);
    post.note(&notes);

    let unmappable = params.declared.site_scoped()
        && declared_sites.unmappable(pre.shard.inputs.as_deref(), Some(post_inputs));
    if unmappable {
        post.counters
            .push(Counter { name: "verify.sites.refused.unmappable_place".to_owned(), value: 1 });
    }
    // Step 3: the sums.
    let g = match at_sums(pre_digests, &post.digests) {
        AtSums::Equal if unmappable => return unverifiable_now(post, "unmappable_place"),
        AtSums::Equal => {
            if let Some(t) = through.as_mut().filter(|t| t.body.needs_pre()) {
                post.reparsed += 1;
                let Some(answers) =
                    t.body.equal_sums(observer, params, &pre, t.loaded.overlay(), walk.ladders)?
                else {
                    return unverifiable_now(
                        post,
                        "pre-image: macro expansion inputs no longer match the map",
                    );
                };
                t.body.apply(answers, t.loaded.overlay(), &mut post.spellings)?;
            }
            return Ok((post, verified(pre.id, rules_id)));
        }
        AtSums::Differing(g) => g,
    };
    if g.is_empty() {
        // `at_sums` names a group whenever the `tu` digests differ or a
        // group is flagged, and `comparable` tied each `tu` to its groups:
        // an empty `G` here is a defect, not a comparison of nothing.
        return Err("at_sums gave no differing group for sums that differ".to_owned());
    }
    post.differing = g.len() as u64;

    // Record the post lookup bindings before doing the pre-image work.
    let witness = (params.locate > 0).then(|| {
        PostWitness::capture(params.image.command(&observer.command), post_inputs, lookups)
    });

    // Step 4: the pre-image, and R1, G2, R2.
    let ns_used =
        post.rule_use.as_ref().is_some_and(|ru| namespace_rule_used(&params.declared, &ru.uses));
    let edits = overlay_markable_edits(through.as_ref().map(|t| t.loaded.overlay()));
    let mut post_held = HashSet::new();
    if let Some((spellings, _)) = &post.spellings {
        for span in &spellings.held {
            for idx in span.first..span.first.saturating_add(span.count) {
                post_held.insert(idx);
            }
        }
    }
    // Without a namespace rule a claim's post range must be exactly the
    // name (WP-285): `held` alone accepts any answering name ending there.
    if let Some(exact) = through.as_ref().and_then(|t| t.exact.as_ref()) {
        post_held.retain(|idx| exact.contains(idx));
    }
    let parsed = pre_image(
        walk.sides,
        walk.store,
        walk.work,
        observer,
        params,
        &pre,
        &g,
        &post.digests,
        &post.relaxed_units,
        &post.attempts,
        &post.contents,
        &post.kept_parts,
        post.relax_scope.as_ref(),
        ns_used,
        &edits,
        &post_held,
        through.as_ref().map(|t| (&t.body, t.loaded.overlay())),
        declared_sites,
        walk.ladders,
    )?;
    post.reparsed += 1;
    let (comparison, pre_side, mut pre_image) = match parsed {
        Ok(parsed) => parsed,
        Err(reason) => return unverifiable_now(post, &reason),
    };
    if let Some(t) = &mut through {
        t.body.apply(
            std::mem::take(&mut pre_image.body_answers),
            t.loaded.overlay(),
            &mut post.spellings,
        )?;
    }

    // Step 5: the verdict from the comparison.
    let mut comparison = compared(comparison, observer)?;
    // Step 1b is not for an observer whose image is its pre-image byte for
    // byte (§5.5): nothing there can move an instantiation (WP-631). A base
    // image is an edited one, so equal to it is not unchanged.
    if through.is_some()
        && pre.shard.base_image.is_none()
        && pre.shard.inputs.as_deref() == Some(post_inputs)
    {
        comparison.findings.retain(|f| f.kind != FindingKind::SideEffectUnplaced);
    }
    comparison.notes = notes;
    let one_sided = comparison.findings.iter().filter_map(|f| Some((f.kind, f.key?)));
    post.one_sided = one_sided
        .filter(|(kind, _)| matches!(kind, FindingKind::Removed | FindingKind::Added))
        .collect();
    post.relaxed = std::mem::take(&mut comparison.accepted);
    post.relaxed_stats = comparison.relaxed_stats;
    post.indeterminate_attempts = std::mem::take(&mut comparison.indeterminate_attempts);
    // Rule S (§4.5, WP-291): the post-image's sides from a parse of its
    // own through the same entries as step 1's (G3), when the pre-image
    // gave a side.
    let post_sites = match through.as_ref() {
        Some(t) if pre_image.sites.sides.iter().any(|(_, s)| s.is_ok()) => {
            let overlay = t.loaded.overlay();
            let (pre_sites, sites) = (&pre_image.sites, declared_sites);
            let f = |input: &slip_digest::Input<'_>, tokens: slip_kiln::Tokens<'_>| {
                crate::verify_sites::post_sites(input, tokens, pre_sites, sites, overlay)
            };
            let (again, value) = overlay_tokens(params, t.loaded, observer, t.round, f)?;
            post.reparsed += 1;
            value.filter(|_| {
                again.outcome.status == Status::Ok && again.inputs.as_deref() == Some(post_inputs)
            })
        }
        _ => None,
    };
    let decided = crate::verify_sites::decide(
        &pre_image.sites,
        post_sites.as_ref(),
        comparison.only_pre + comparison.only_post,
    );
    drop(post_sites);
    let (accepted, rest) = crate::verify_sites::split(&comparison.findings, &decided);
    // Step 5 of §4 (WP-342): the tier, from every finding, before the
    // verdict keeps the first `limit`; Rule S's accepted findings waived
    // by outcome under `declared_site`.
    let mut matched = cleared_nominations(
        &comparison.findings,
        &pre_image.directives,
        &post.directives,
        &post.nomination_witnesses,
    );
    let aliases = cleared_aliases(&comparison.findings, &pre_image.aliases, &post.aliases);
    let clear_aliases = aliases.len() as u64;
    matched.clear.extend(aliases);
    matched.clear.sort_unstable_by_key(|n| n.removed);
    if matched.moved_parent != 0 {
        post.counters.push(Counter {
            name: "verify.findings.nomination_excluded.moved_parent".into(),
            value: matched.moved_parent,
        });
    }
    let pairs = &matched.clear;
    post.outcome = crate::verify_sites::tier_with_sites(&comparison.findings, &decided, |f| {
        tier(f, &g, &pre_image, &pre.shard.counters, &post, pairs)
    });
    // Keep concrete mismatches for diagnosis. An invalid place also
    // bars a verified tier or a waiver through another, valid site.
    if unmappable && !matches!(post.outcome, Some(Err(_))) {
        post.outcome = None;
        return unverifiable_now(post, "unmappable_place");
    }
    for f in &comparison.findings {
        post.by_kind[kind_index(f.kind)] += 1;
    }
    post.operands_one_sided = comparison.operands_one_sided;
    post.counters.extend(crate::verify_sites::counters(accepted, &decided));
    // WP-279: what the tier did not waive, and each indeterminate
    // finding's cause; informational, read by no verdict.
    let (mut equal_undecided, mut rows) = (None, Vec::new());
    if matches!(post.outcome, Some(Err(_))) {
        post.not_waived = not_waived(&rest, &g, &pre_image, &pre.shard.counters, &post, pairs);
        // WP-794, WP-799: no verdict and no tier reads it. A migration with
        // ladders may ask the compiler about such an observer.
        let open = undecided(
            &comparison.findings,
            &g,
            TierSide {
                digests: &pre_image.digests,
                keys: &pre_image.keys,
                counters: &pre.shard.counters,
            },
            TierSide { digests: &post.digests, keys: &post.outcome_keys, counters: &post.counters },
            pairs,
            &comparison,
        );
        post.fresh_keys = fresh_keys(
            &comparison.findings,
            open.as_ref(),
            (&pre_image.keys, &post.outcome_keys),
            pairs,
            params.rename_request,
            |others, pre_keys, post_keys| {
                tier_of(
                    others,
                    &g,
                    TierSide {
                        digests: &pre_image.digests,
                        keys: pre_keys,
                        counters: &pre.shard.counters,
                    },
                    TierSide { digests: &post.digests, keys: post_keys, counters: &post.counters },
                    post.relaxed.len(),
                    &post.indeterminate_attempts,
                    pairs,
                )
            },
        );
        if let Some(outcome::Undecided { equal, differing }) = open {
            if equal > 0 && (differing.is_empty() || walk.ladders) {
                let name = slip_verify::run::EQUAL_UNDECIDED_COUNTER.to_owned();
                equal_undecided = Some(Counter { name, value: equal });
            }
            if walk.ladders {
                rows = differing.into_iter().cloned().collect();
            }
            // Of an observer that is listed as undecided the 0 is written too:
            // without the counter nothing accepts it (WP-908).
            // `relaxed_counters` writes any other value.
            let listed = equal_undecided.is_some() || !rows.is_empty();
            if listed && comparison.relaxed_stats.found_differs == 0 {
                let name = slip_verify::run::FOUND_DIFFERS_COUNTER.to_owned();
                post.counters.push(Counter { name, value: 0 });
            }
        }
    }
    post.finding_causes = finding_causes(&comparison.findings, &pre_image.keys, &post.outcome_keys);
    // WP-285: string sites refused because a mark is a qualified name.
    if pre_image.string_qualified > 0 {
        let name = slip_verify::run::STRING_QUALIFIED_COUNTER.to_owned();
        post.counters.push(Counter { name, value: pre_image.string_qualified });
    }
    // The `consequence` label (§7.4): read by no verdict and no tier.
    let (n, only) = consequence_counts(&rest, &decided.consequences, |rest| {
        tier(rest, &g, &pre_image, &pre.shard.counters, &post, pairs)
    });
    post.counters.extend(consequence_counters(n, only));
    // WP-250: count differences independently of the tier.
    let nominated =
        outcome::nominations(&comparison.findings, &pre_image.nominations, &post.nominations);
    if nominated > 0 {
        let name = slip_verify::run::NOMINATIONS_COUNTER.to_owned();
        post.counters.push(Counter { name, value: nominated });
    }
    // WP-609: read by the publication gate alone.
    if comparison.recorded_part_differs > 0 {
        let name = slip_verify::run::RECORDED_PART_COUNTER.to_owned();
        post.counters.push(Counter { name, value: comparison.recorded_part_differs });
    }
    // WP-255: Kiln's witnesses of each dropped nomination's directives.
    post.counters.extend(nomination_witness_counters(
        &outcome::dropped_directives(
            &comparison.findings,
            (&pre_image.nominations, &pre_image.nominees),
            (&post.nominations, &post.nominees),
            |key| post.nomination_witnesses.binary_search_by(|(k, _)| k.cmp(&key)).is_ok(),
        ),
        &post.nomination_witnesses,
        clear_aliases,
    ));
    drop(pre_image);
    let mut one_sided = std::mem::take(&mut comparison.one_sided_derived);
    one_sided.truncate(params.limit);
    // WP-287: what the blame of step 5 reads after step 6, kept before the
    // verdict keeps the first `limit` findings. Read by no verdict.
    let locate_n = params.locate;
    let mut keys = locate::traced(&comparison.findings, params.limit, locate_n);
    if locate_n > 0 {
        keys.extend(locate::wanted_one_sided(&one_sided, locate_n, OneSidedSide::Post));
        keys.extend(post.fresh_keys.stop.as_ref().and_then(|f| f.key));
        keys.sort_unstable();
        keys.dedup();
    }
    let determinate: Vec<Finding> =
        comparison.findings.iter().filter(|f| !f.kind.has_cause()).cloned().collect();
    let unproven = std::mem::take(&mut comparison.unproven);
    let assertion_pairs = std::mem::take(&mut comparison.assertion_pairs);
    let mut v = verdict(comparison, pre.id, rules_id, params.limit);
    let mut sides = (None, None);

    let named = params.skipped_includes.owned_named(files, &params.image);
    let policy = params.skipped_includes.policy(&named);
    // Step 6: trace just the chosen keys on the same live post unit.
    // G3 still rechecks what a fresh parse would read, including files
    // reached by a different spelling and the overlay's disk fallbacks.
    let trace = |wanted: &[Digest], rows: (&[Digest], &[Digest])| {
        let side = locate::take(
            input,
            rules,
            files,
            Some(&policy),
            params.declared.existing(),
            params.declared.existing_local(),
            active_openings,
            params.declared.tokens(),
            wanted,
            rows,
        );
        (*side.tu() == post.digests.tu
            && witness.as_ref().is_some_and(|w| {
                w.matches(&params.image.command(&observer.command), post_inputs, through.as_ref())
            }))
        .then_some(side)
    };
    if v.total > 0 && locate_n > 0 {
        let (sets_only, others) = differing::by_place(&rows, &assertion_pairs);
        if let Some(post_side) = trace(&keys, (&others, &sets_only)) {
            if !rows.is_empty() {
                post.differing_rows =
                    differing::section(&rows, &assertion_pairs, pre_side.as_ref(), &post_side);
            }
            locate::fill(&mut v.findings, locate_n, pre_side.as_ref(), &post_side);
            post.fresh_keys.locate(pre_side.as_ref(), &post_side);
            if params.declared.site_scoped()
                && let Some(before) = &pre_side
            {
                for f in v.findings.iter_mut().take(locate_n) {
                    if let Some(key) = f.key
                        && f.kind == FindingKind::Changed
                        && params.declared.changed().binary_search(&key).is_ok()
                        && !decided.accepted.contains_key(&key)
                    {
                        let why = if declared_sites.owners.contains_key(&key) {
                            "unaligned or changed outside hole"
                        } else {
                            "unmappable_place"
                        };
                        locate::site_difference(f, before, &post_side, why);
                    }
                }
            }
            if !walk.ladders {
                for place in v.findings.iter_mut().filter_map(|f| f.location.as_mut()) {
                    place.pre.source = None;
                    place.post.source = None;
                }
            }
            locate::fill_one_sided(&mut one_sided, locate_n, pre_side.as_ref(), Some(&post_side));
            (post.unstable, post.panicked) = locate::unplaced(pre_side.as_ref(), &post_side);
            sides = (pre_side, Some(post_side));
        } else {
            post.by_kind = [0; FindingKind::COUNT];
            post.outcome = None;
            post.not_waived.clear();
            post.finding_causes.clear();
            post.operands_one_sided = 0;
            one_sided.clear();
            equal_undecided = None;
            v = unverifiable("post-image: changed during the job", pre.id, rules_id);
        }
    } else if !one_sided.is_empty() && locate_n > 0 {
        let post_keys = locate::wanted_one_sided(&one_sided, locate_n, OneSidedSide::Post);
        // Report-only: G3 failure omits post names without changing the verdict.
        let post_side = if post_keys.is_empty() { None } else { trace(&post_keys, (&[], &[])) };
        locate::fill_one_sided(&mut one_sided, locate_n, pre_side.as_ref(), post_side.as_ref());
    }
    // Nothing speaks of an observer whose differing rows have no places.
    post.counters
        .extend(equal_undecided.filter(|_| rows.is_empty() || post.differing_rows.is_some()));
    post.one_sided_derived = (!one_sided.is_empty()
        && matches!(v.kind, VerdictKind::Verified | VerdictKind::Mismatch))
    .then_some(OneSidedDerivedSection { entries: one_sided });
    post.blame = blame_section(&v, &determinate, &unproven, sides.0.as_ref(), sides.1.as_ref());
    Ok((post, v))
}

/// Whether `declared` contains at least one namespace rule (`m4-trusted-base-gaps.md` §5.1).
pub(crate) fn has_namespace_rule(declared: &Declared) -> bool {
    declared.rules().rules().iter().any(|r| r.kind == KeyKind::Namespace)
}

/// Whether relaxed-pair recording and walking are active for `declared` given
/// `sites_enabled` ([`Relax::any_site_enabled`] in production).
pub fn relaxed_active_for(declared: &Declared, sites_enabled: bool) -> bool {
    sites_enabled && has_namespace_rule(declared)
}

/// Whether relaxed-pair recording and walking are active for `declared`:
/// requires BOTH a relaxed site kind enabled in production
/// ([`Relax::any_site_enabled`]) AND at least one namespace rule in `declared`.
pub fn relaxed_active(declared: &Declared) -> bool {
    relaxed_active_for(declared, Relax::any_site_enabled())
}

/// Parse options for `post_walk`, `overlay_walk`, and `pre_image`
/// (`spec/verify.md` §5.2; `m4-trusted-base-gaps.md` §1.1 S7; WP-187 S2;
/// WP-482): enables `written_refs` and `pp_record` on top of `base` iff
/// [`relaxed_active_for`] holds, leaving `base` untouched otherwise.
/// (`RelaxTables::from_unit` reads `written_refs` and `pp_record` only, never
/// `decl_extents`.)
pub fn job_parse_options_for<'a>(
    declared: &Declared,
    mut base: ParseOptions<'a>,
    sites_enabled: bool,
) -> ParseOptions<'a> {
    if relaxed_active_for(declared, sites_enabled) {
        base.written_refs = true;
        base.pp_record = true;
    }
    base
}

/// Production [`job_parse_options_for`] using [`Relax::any_site_enabled`].
pub fn job_parse_options<'a>(declared: &Declared, base: ParseOptions<'a>) -> ParseOptions<'a> {
    job_parse_options_for(declared, base, Relax::any_site_enabled())
}

/// Parse options for step 4 (`spec/verify.md` §5.2; `m4-trusted-base-gaps.md` §1.1 S7;
/// WP-187 deliverable 4): written references (with pattern nodes and specialisation
/// rows) and the preprocessing record are enabled whenever a relaxed site kind is
/// on and `declared` has a namespace rule, and off otherwise.
pub fn step4_parse_options(declared: &Declared) -> ParseOptions<'static> {
    job_parse_options(declared, ParseOptions::default())
}

/// [`step4_parse_options`] with `sites_enabled` supplied explicitly (used by
/// tests to verify the enabled path while no site kind is switched on in
/// production).
pub fn step4_parse_options_for(declared: &Declared, sites_enabled: bool) -> ParseOptions<'static> {
    job_parse_options_for(declared, ParseOptions::default(), sites_enabled)
}

/// Markable edits for G-str (`m4-trusted-base-gaps.md` §4.2, §5.1; WP-188):
/// non-empty only when the post-image is an `OVLY` v2 overlay with at least
/// one markable span, a span whose post range is one spelled obligation's
/// (a claim on the edited name). With or without a namespace rule (WP-285):
/// the rule supplies no step of G-str's argument.
fn overlay_markable_edits(overlay: Option<&Overlay>) -> Vec<MarkableEdit> {
    overlay.map(markable_edits_from_overlay).unwrap_or_default()
}

/// How many string sites of the pre-image's relaxed units `relaxed` have
/// a mark in `claims` (WP-285, counter `verify.strings.qualified_name`).
fn qualified_string_sites(relaxed: &[RelaxedUnit], claims: &HashSet<u64>) -> u64 {
    if claims.is_empty() {
        return 0;
    }
    let sites = relaxed.iter().flat_map(|u| &u.sites);
    let n = sites
        .filter(|s| s.kind != SiteKind::Set && s.marks.iter().any(|m| claims.contains(m)))
        .count();
    n as u64
}

/// Whether relaxed recording and walking are active for an overlay job with
/// `edits`: G-pat's set sites under a namespace rule
/// ([`relaxed_active_for`]), or G-str's string sites when `edits` is not
/// empty, whatever the rules (WP-285).
fn relaxed_active_with_edits(declared: &Declared, edits: &[MarkableEdit]) -> bool {
    relaxed_active_for(declared, Relax::set_sites_enabled())
        || (Relax::string_sites_enabled() && !edits.is_empty())
}

/// Production [`ParseOptions`] for tree `post_walk` (WP-482).
pub(crate) fn post_walk_parse_options(declared: &Declared) -> ParseOptions<'static> {
    let sites_on = Relax::set_sites_enabled();
    let mut base = ParseOptions::default();
    base.lookups = true;
    // The digest's ledger of written names reads `written_refs` alone, never
    // `decl_extents` (L0, `image::parse_with`, WP-482).
    base.written_refs = true;
    let mut parse_opts = job_parse_options_for(declared, base, sites_on);
    // The ownership walk's skipped-group checks, and section 44's pending
    // causes, read the preprocessing record under any rule (WP-180).
    parse_opts.pp_record |= !declared.rules().is_empty();
    // And the file each skipped `#include` names (limit (iii), WP-242).
    parse_opts.resolve_skipped_includes |= !declared.rules().is_empty();
    parse_opts
}

/// Production [`ParseOptions`] for `overlay_walk` (WP-482).
pub(crate) fn overlay_walk_parse_options<'a>(
    declared: &Declared,
    rename_request: bool,
    loaded: &'a Loaded<'a>,
    edits: &[MarkableEdit],
) -> ParseOptions<'a> {
    let mut base = loaded.parse_options();
    base.lookups = true;
    let mut options = parse_options_with_edits(declared, base, edits);
    // As in `post_walk`: the record under any rule (WP-180). And under
    // any obligation: a name range in a replacement list (tier 2) is
    // Kiln's `PpRecord::written_range` (§10.2; WP-369), a head obligation
    // reads the record's body tokens and expansions (WP-385), and
    // `spelling::referring_decl`/`using_of`/`using_around` read
    // `decl_extents` (WP-482: off when there are no obligations).
    let obligated = loaded.overlay().obligation_count() != 0;
    options.pp_record |= !declared.rules().is_empty() || obligated;
    options.resolve_skipped_includes |= !declared.rules().is_empty();
    // Section 71 reads the names of the declarations too (WP-948).
    options.decl_extents_only |= obligated
        || one_new_name(declared.rules(), rename_request).is_some()
        || new_names(declared.rules()).is_some_and(|names| names.len() > 1);
    options
}

// Both halves of a nomination need the written semicolon (WP-500).
// WP-482's written_refs alone does not request declaration extents.
// Check the effective recording before admitting either parse, including
// a pre-image cache hit. An unavailable record is not a missing directive.
pub(crate) fn directive_recording(
    options: &mut ParseOptions<'_>,
    ladder: bool,
    side: Side,
) -> Result<(), String> {
    options.decl_extents_only |= ladder;
    // Which code is compiled decides about a row that differs (WP-799).
    options.odr_uses |= ladder;
    check_directive_recording(options, ladder, side)
}

fn check_directive_recording(
    options: &ParseOptions<'_>,
    ladder: bool,
    side: Side,
) -> Result<(), String> {
    if ladder && !options.effective_recording().decl_extents {
        let image = match side {
            Side::Pre => "pre",
            Side::Post => "post",
        };
        return Err(format!("unknown directive extent: {image} ladder parse lacks decl_extents"));
    }
    Ok(())
}

/// Production [`ParseOptions`] for Step 4 `pre_image` (WP-482).
pub(crate) fn pre_image_parse_options(
    declared: &Declared,
    edits: &[MarkableEdit],
) -> ParseOptions<'static> {
    let mut base = ParseOptions::default();
    // Snapshot admission compares this parse's lookup facts with the map shard.
    base.lookups = true;
    // L0: the digest's ledger of written names reads `written_refs` alone,
    // never `decl_extents` (`image::parse_with`, WP-482).
    base.written_refs = true;
    parse_options_with_edits(declared, base, edits)
}

/// How a judgment parses the source: step 4, and the outcome digest when step 4 did not
/// (WP-1135). `ladder`: with ladders, as every judgment of a run.
fn source_options(
    asked: Option<&outcome_digest::Sides<'_>>,
    declared: &Declared,
    edits: &[MarkableEdit],
    ladder: bool,
) -> Result<ParseOptions<'static>, String> {
    let mut options = pre_image_parse_options(declared, edits);
    directive_recording(&mut options, ladder, Side::Pre)?;
    outcome_digest::Sides::recording(asked, &mut options);
    Ok(options)
}

/// [`job_parse_options_for`] for an overlay job with `edits`: `written_refs`
/// and `pp_record` on whenever [`relaxed_active_with_edits`] holds (WP-482).
fn parse_options_with_edits<'a>(
    declared: &Declared,
    mut base: ParseOptions<'a>,
    edits: &[MarkableEdit],
) -> ParseOptions<'a> {
    if relaxed_active_with_edits(declared, edits) {
        base.written_refs = true;
        base.pp_record = true;
    }
    base
}

/// Whether `uses` records at least one namespace rule with a non-zero count
/// (`m4-trusted-base-gaps.md` §3.3).
fn namespace_rule_used(declared: &Declared, uses: &[Use]) -> bool {
    let rules = declared.rules().rules();
    uses.iter().any(|u| {
        usize::try_from(u.rule)
            .ok()
            .and_then(|i| rules.get(i))
            .is_some_and(|r| r.kind == KeyKind::Namespace)
            && (u.via > 0 || u.direct > 0 || u.kept_via > 0)
    })
}

/// Filters `declared_openings` (`Declared.existing_openings`) down to those
/// `(key, file)` pairs for which this observer's pre-image map shard records
/// an owned opening (`Space::opened == true` in an `OwnedList` blob of
/// section 43, formed under matching `Ownership` and complete) — WP-223 FR1
/// (WA1): presence is per observer, from its own pre-image, and never matches
/// post-image openings alone.
///
/// Returns an empty list (inert / fail-closed) when `declared_openings` is
/// empty, when `pre_shard` is missing or not `ok`, when `pre_shard` has no
/// complete section 43 under matching `files`, or when `files` is `None`.
///
/// # Errors
///
/// A blob named by `pre_shard.owned_lists` cannot be read from `store` or
/// cannot be decoded.
pub(crate) fn active_existing_openings(
    store: &Store,
    pre_shard: Option<&Shard>,
    files: Option<&Ownership>,
    declared_openings: &[ExistingOpening],
) -> Result<Vec<ExistingOpening>, String> {
    if declared_openings.is_empty() {
        return Ok(Vec::new());
    }
    let Some(shard) = pre_shard.filter(|s| s.outcome.status == Status::Ok) else {
        return Ok(Vec::new());
    };
    let Some(files) = files else {
        return Ok(Vec::new());
    };
    let Some(ol) = shard.owned_lists.as_ref() else {
        return Ok(Vec::new());
    };
    if ol.files != content_digest(&files.to_bytes()) {
        return Ok(Vec::new());
    }
    let incomplete = shard.counters.iter().any(|c| {
        (c.name == "map.owned.incomplete"
            || c.name == "map.owned.unkeyed"
            || c.name.starts_with("map.owned.cause."))
            && c.value > 0
    });
    if incomplete {
        return Ok(Vec::new());
    }
    let mut pre_openings: HashSet<(Digest, Vec<u8>)> = HashSet::new();
    for list_id in &ol.lists {
        let bytes = store
            .read_blob(list_id)
            .map_err(|e| format!("cannot read owned list {list_id}: {e}"))?
            .ok_or_else(|| format!("owned list {list_id} is missing from the store"))?;
        let list = OwnedList::from_bytes(&bytes)
            .map_err(|e| format!("owned list {list_id} cannot be decoded: {e}"))?;
        if !declared_openings.iter().any(|eo| eo.file == list.file) {
            continue;
        }
        for sp in &list.spaces {
            if sp.opened {
                pre_openings.insert((sp.space.id(), list.file.clone()));
            }
        }
    }
    Ok(declared_openings
        .iter()
        .filter(|eo| pre_openings.contains(&(eo.key, eo.file.clone())))
        .cloned()
        .collect())
}

/// Step 1 (§5.2): the post-image parsed and walked under the declared
/// rules, with the read-only files decided from each buffer's real path
/// (`Input::subject_path` maps the real path, never the path as the front
/// end spells it; `spec/verify.md` §2.1), and the lookups for L1.
///
/// §9.1: the shard has `binding`, whatever the parse's outcome and the
/// rule table (a `failed` one would be the coordinator's, which has none;
/// WP-114 removed §9.3's exception for a tree image and no rule); under a
/// rule table that is not empty the walk counts the rule use.
fn post_walk(mut walk: VerifyWalk<'_>, round: u64, detail: Detail<'_>) -> Result<Step1, String> {
    let (params, observer, existing_openings) = (walk.params, walk.observer, walk.active_openings);
    let (rules, files) = (params.declared.rules(), params.declared.files());
    let kept = params.declared.kept();
    let existing = params.declared.existing();
    let existing_local = params.declared.existing_local();
    // Tree form has no overlay spans, so G-str is inactive there (`O5`).
    let sites_on = Relax::set_sites_enabled();
    let relax_on = relaxed_active_for(&params.declared, sites_on);
    let named = params.skipped_includes.owned_named(files, &params.image);
    let policy = params.skipped_includes.policy(&named);
    let mut parse_opts = post_walk_parse_options(&params.declared);
    outcome_digest::Sides::recording(walk.sides, &mut parse_opts);
    let (mut shard, walked) = params.image.parse_unit(
        observer,
        Side::Post,
        Phase::Verify,
        round,
        parse_opts,
        None,
        |unit, subject| {
            let walked = (unit.errors() == 0).then(|| {
                let tables = relax_on.then(|| RelaxTables::from_unit(unit));
                with_input(unit, subject, |input| {
                    let read_only = ReadOnlyFiles::new(files, input.sm, input.subject_path);
                    let options = Options {
                        rules,
                        read_only: ReadOnly::files(&read_only).with_skipped_includes(&policy),
                        existing,
                        existing_local,
                        existing_openings,
                        detail,
                        names: false,
                        rule_use: !rules.is_empty(),
                        reach_net: false,
                        tokens: params.declared.tokens(),
                        owned_lists: false,
                        symbols: params.symbols.as_ref().map(|by| by.asked(observer, rules)),
                    };
                    // `Declared.kept` decides a namespace rule's `direct` and
                    // `kept_via` (§9.2, WP-111).
                    let relax =
                        tables.map(|t| Relax::production(t).with_main(unit.private_main_file()));
                    let output = digest_post(input, &options, kept, relax, unit.pp_record());
                    walk.judge(unit, input, output, None)
                })?
            });
            outcome_digest::Sides::take_image(walk.sides, unit);
            walked
        },
    )?;
    if shard.outcome.status != Status::Failed {
        shard.binding = Some(binding(params));
    }
    Ok((shard, walked.flatten().transpose()?))
}

/// The `binding` of the job's shards (`spec/verify.md` §9.1), from its
/// parameters, which are `Job.post`'s: the content id of the image's
/// `OVLY` (absent for a tree), the declared changes' content id, the round
/// of the pre shard.
fn binding(params: &Params) -> Binding {
    Binding { overlay: params.image.overlay_id(), declared: params.declared_id, pre: params.pre }
}

/// The parse shard and, for a usable unit, steps 2–6 on that unit.
type Step1 = (Shard, Option<Judged>);

fn step_1(
    store: &Store,
    walk: VerifyWalk<'_>,
    round: u64,
    detail: Detail<'_>,
    diagnostics: Option<&mut slip_kiln::diagnostics::Capture>,
    observation: Option<crate::worker::Observation<'_>>,
    placement: Option<&mut crate::verify_diagnostics::Placement>,
) -> Result<Step1, String> {
    match walk.params.image.overlay_of() {
        None => post_walk(walk, round, detail),
        Some((id, overlay)) => overlay_walk(
            store,
            walk,
            Loaded::new(overlay, id),
            round,
            detail,
            diagnostics,
            observation,
            placement,
        ),
    }
}

/// What step 1's parse of an overlay image gives beside M1's: the blobs
/// given, how the unit read each input (for guard O1) and section 26.
struct Through<'o> {
    body: expansions::BodyChecks,
    round: u64,
    loaded: &'o Loaded<'o>,
    read: Vec<Read>,
    spellings: Option<(Spellings, Vec<Counter>)>,
    /// Without a namespace rule, the claims whose post range is exactly one
    /// name in this parse ([`exact_name_claims`], WP-285); `None` under a
    /// namespace rule, where the spelling check alone decides the post side.
    exact: Option<HashSet<u64>>,
}

/// Missing overlay files and, on the final error-free unit, its verdict.
type LoopParse = (Vec<usize>, Option<Result<Judged, String>>);

/// Step 1 (§5.2) of an overlay image: the loading loop of §5.1 "Loading",
/// whose last parse is step 1's. `first` is the pre shard's `inputs` when
/// it is usable: the overlay files among them are given first; without, every
/// file of the overlay is. Each parse that read, from the file system, an
/// overlay file not given (by path or identity, `Loaded::missing`; the unit
/// with errors or without) gives those and parses again. The walk runs only
/// in the last parse: the one that read no such file, or the one the test
/// hook (`Image::with_loading_limit`) stops at. In it, after the walk and on
/// the same input, the checks of §10.2 over the obligations of the overlay
/// files the unit read, with the declared rules and the walk's read-only
/// files. Only the run record counts the loading retries.
///
/// The parse is the observer's own command with the overlay given, Kiln's
/// written-reference tables when the overlay has obligations, and the
/// lookup log (for G5's `#line` part). The shard has `binding` (its
/// `overlay` the image's) unless the parse failed.
///
/// # Errors
///
/// [`Loaded::load`]'s (a blob absent or invalid: the job fails); the
/// parse's; the walk's.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "overlay loading loop, relaxed walk, and spelling check"
)]
fn overlay_walk(
    store: &Store,
    mut walk: VerifyWalk<'_>,
    mut loaded: Loaded<'_>,
    round: u64,
    detail: Detail<'_>,
    mut diagnostics: Option<&mut slip_kiln::diagnostics::Capture>,
    mut observation: Option<crate::worker::Observation<'_>>,
    mut placement: Option<&mut crate::verify_diagnostics::Placement>,
) -> Result<Step1, String> {
    let (params, observer, existing_openings) = (walk.params, walk.observer, walk.active_openings);
    // §5.1: start with the pre shard's inputs, or all overlay files
    // when there is no usable pre shard.
    let first = walk
        .pre
        .as_ref()
        .filter(|p| p.shard.outcome.status == Status::Ok && p.shard.digests.is_some())
        .and_then(|p| p.shard.inputs.as_deref());
    // One `stat` per entry: two entries of one file fail the job; an entry
    // with no file now is never given (`Loaded::index`).
    loaded.index()?;
    match first {
        Some(inputs) => loaded.load(store, &mut inputs.iter().map(|f| f.path.as_slice()))?,
        None => loaded.load_all(store)?,
    };
    let (rules, files, kept) =
        (params.declared.rules(), params.declared.files(), params.declared.kept());
    let existing = params.declared.existing();
    let existing_local = params.declared.existing_local();
    let named = params.skipped_includes.owned_named(files, &params.image);
    let policy = params.skipped_includes.policy(&named);
    let limit = params.image.loading_limit();
    let edits = overlay_markable_edits(Some(loaded.overlay()));
    let relax_on = relaxed_active_with_edits(&params.declared, &edits);
    let mut parses = 0usize;
    loop {
        parses += 1;
        let stop = limit.is_some_and(|n| parses >= n);
        let l = &loaded;
        let obligated = l.overlay().obligation_count() != 0;
        let mut options =
            overlay_walk_parse_options(&params.declared, params.rename_request, l, &edits);
        if observation.is_some() {
            options.written = true;
            options.odr_uses = true;
            options.pp_record = true;
        }
        let ladder = matches!(diagnostics, Some(slip_kiln::diagnostics::Capture::Ladder(_)));
        directive_recording(&mut options, ladder, Side::Post)?;
        outcome_digest::Sides::recording(walk.sides, &mut options);
        spelling_query::recording(params.spelling_query.asks(), &mut options);
        let mut asked: Option<spelling_query::Answers> = None;
        let (mut openings, mut twice) = (BTreeMap::new(), Vec::new());
        let (mut shard, ran): (Shard, Option<LoopParse>) = params.image.parse_unit(
            observer,
            Side::Post,
            Phase::Verify,
            round,
            options,
            diagnostics.as_deref_mut(),
            |unit, subject| {
                let read = reads(unit);
                let missing = l.missing(unit.inputs(), &read);
                if ladder && missing.is_empty() && unit.errors() != 0 {
                    openings = slip_kiln::diagnostics::namespace_openings(unit);
                    twice = slip_refactor::declared_twice::rows(unit, subject);
                }
                if !missing.is_empty() && !stop {
                    return (missing, None);
                }
                if unit.errors() != 0 {
                    if params.spelling_query.asks() {
                        let of = with_input(unit, subject, |input| {
                            let read_only = ReadOnlyFiles::new(files, input.sm, input.subject_path);
                            let walk = WalkInputs {
                                rules,
                                read_only: ReadOnly::files(&read_only)
                                    .with_skipped_includes(&policy),
                                existing,
                                existing_local,
                                existing_openings,
                            };
                            let ranges = params.spelling_query.uses();
                            let of = (l, observer, ranges);
                            spelling_query::Answers::of_diagnosed(unit, input, &walk, of)
                        });
                        asked = Some(of.unwrap_or_else(spelling_query::Answers::failed));
                    }
                    outcome_digest::Sides::take_image(walk.sides, unit);
                    return (missing, None);
                }
                if let (Some(observe), Some(files)) = (&mut observation, files) {
                    observe.observe(unit, files);
                }
                let tables = relax_on.then(|| RelaxTables::from_unit(unit));
                // A diagnosed parse discards even a stack error below. Check
                // entry here, where a skipped and a discarded walk differ.
                #[cfg(test)]
                assert_eq!(unit.errors(), 0, "diagnosed overlay entered the digest");
                let walked = with_input(unit, subject, |input| {
                    let read_only = ReadOnlyFiles::new(files, input.sm, input.subject_path);
                    let options = Options {
                        rules,
                        read_only: ReadOnly::files(&read_only).with_skipped_includes(&policy),
                        existing,
                        existing_local,
                        existing_openings,
                        detail,
                        names: false,
                        rule_use: !rules.is_empty(),
                        reach_net: false,
                        tokens: params.declared.tokens(),
                        owned_lists: false,
                        symbols: params.symbols.as_ref().map(|by| by.asked(observer, rules)),
                    };
                    let relax = tables.map(|t| {
                        Relax::for_strings(t, RelaxSide::Post, &edits)
                            .with_main(unit.private_main_file())
                    });
                    let output = match placement.as_deref_mut() {
                        Some(rows) => slip_digest::records::digest_with_creations(
                            input,
                            &options,
                            kept,
                            relax,
                            unit.pp_record(),
                            &mut rows.sides,
                            (
                                params.declared.created(),
                                &mut rows.created,
                                // Only a later pass needs these.
                                observation.is_some().then_some(&mut rows.renamed),
                            ),
                        ),
                        None => digest_post(input, &options, kept, relax, unit.pp_record()),
                    };
                    let checked = obligated.then(|| {
                        let (obligations, mut indices) = l.obligations(unit.inputs())?;
                        let (heads, head_indices) = l.heads(unit.inputs())?;
                        let walk_inputs = WalkInputs {
                            rules,
                            read_only: ReadOnly::files(&read_only).with_skipped_includes(&policy),
                            existing,
                            existing_local,
                            existing_openings,
                        };
                        let requirements =
                            candidate_requirements(l.overlay(), observer.id, &indices)?;
                        let (obs, needs) = (&obligations, &requirements);
                        let (mut res, by_head, refuted) = if params.spelling_query.asks() {
                            let ranges = params.spelling_query.uses();
                            check_and_ask(unit, input, &walk_inputs, obs, &heads, needs, ranges)
                        } else {
                            let (res, by_head) = check_spellings_and_heads_with_requirements(
                                unit,
                                input,
                                &walk_inputs,
                                obs,
                                &heads,
                                needs,
                            );
                            (res, by_head, Vec::new())
                        };
                        // The members after the spellings, head by head:
                        // the numbering of `Overlay::obligation`.
                        let body = if has_namespace_rule(&params.declared) {
                            expansions::BodyChecks::capture(
                                unit,
                                input,
                                &walk_inputs,
                                &edits,
                                &indices,
                                &requirements,
                            )
                        } else {
                            expansions::BodyChecks::default()
                        };
                        res.extend(by_head.into_iter().flatten());
                        indices.extend(head_indices);
                        asked = Some(spelling_query::Answers::of(refuted, &indices, false));
                        Ok::<_, String>((res, indices, body))
                    });
                    let exact = (!has_namespace_rule(&params.declared) && !edits.is_empty())
                        .then(|| exact_name_claims(unit, input, &edits, RelaxSide::Post));
                    let (spellings, body) = match checked.transpose()? {
                        Some((results, indices, mut body)) => {
                            let slots = l.overlay().spellings.len() as u64;
                            let section = spellings_section(&results, &indices, slots)?;
                            body.remember(results, indices);
                            (Some(section), body)
                        }
                        None => (None, expansions::BodyChecks::default()),
                    };
                    let through = Through { round, loaded: l, read, spellings, exact, body };
                    walk.judge(unit, input, output, Some(through))
                });
                outcome_digest::Sides::take_image(walk.sides, unit);
                (missing, Some(walked.flatten()))
            },
        )?;
        if let (Some(observe), Some(files)) = (&mut observation, files)
            && observe.walked.is_some()
            && shard.outcome.status == Status::Ok
        {
            observe.publish(store, files, shard.clone())?;
        }
        if shard.outcome.status != Status::Failed {
            shard.binding = Some(binding(params));
        }
        if let Some(slip_kiln::diagnostics::Capture::Ladder(unit)) = &mut diagnostics {
            unit.openings = openings;
            unit.declared = slip_refactor::declared_twice::named(twice, unit);
            source_keys::add(&mut unit.declared, walk.pre.as_ref(), observer, params, &loaded);
        }
        if params.spelling_query.asks() {
            let errors = match diagnostics.as_deref() {
                Some(slip_kiln::diagnostics::Capture::Ladder(unit)) => Some(unit),
                _ => None,
            };
            // An overlay without an obligation has no name to refute.
            let asked = asked.or_else(|| ran.is_some().then(Default::default));
            let status = shard.outcome.status;
            shard.spelling_answers = spelling_query::Answers::section(asked, status, errors);
        }
        let Some((missing, walked)) = ran else {
            // A stopped parse gives input identities but never runs the
            // walk. As in the completed case, retry only for files this
            // parse actually reached, including aliases of replacements.
            if let Some(slip_kiln::diagnostics::Capture::Ladder(unit)) = &mut diagnostics
                && let Some(inputs) = &shard.inputs
            {
                let entries: Vec<_> = inputs
                    .iter()
                    .filter_map(|f| loaded.entry_of(&f.path))
                    .filter(|&i| !loaded.is_gone(i))
                    .collect();
                let added = loaded.load_indices(store, &mut entries.into_iter())?;
                if retry_stopped_overlay(unit, added != 0, stop) {
                    continue;
                }
            }
            return Ok((shard, None));
        };
        if !missing.is_empty() && !stop {
            if loaded.load_indices(store, &mut missing.into_iter())? == 0 {
                unreachable!("the files missing are files not given");
            }
            continue;
        }
        if shard.outcome.status != Status::Ok {
            if !missing.is_empty()
                && let Some(points) = diagnostics
            {
                points.clear();
            }
            return Ok((shard, None));
        }
        return Ok((shard, walked.transpose()?));
    }
}

/// Step 2's guards on what the post-image parse read: [`image_guards`] for
/// a tree, [`overlay_guards`] with the loaded blobs and how the unit read
/// each input for an overlay image.
fn step_2_guards(
    params: &Params,
    observer: &Observer,
    pre: &Pre,
    post_inputs: &[FileRef],
    lookups: &Lookups,
    through: Option<&Through<'_>>,
) -> Option<String> {
    match through {
        Some(t) => overlay_guards(params, observer, pre, post_inputs, t.loaded, &t.read),
        None => image_guards(params, observer, pre, post_inputs, lookups),
    }
}

/// Step 6's G3. A live input proves which bytes the trace uses, but does
/// not by itself detect a concurrent edit. Keep the command and the
/// successful lookup bindings, including hard-link classes, and recheck
/// them, the misses and every effective input before using the trace.
struct PostWitness {
    command: Command,
    found: Option<slip_model::Found>,
    missed: Vec<Vec<u8>>,
}

impl PostWitness {
    fn capture(command: Command, inputs: &[FileRef], lookups: &Lookups) -> Self {
        let found =
            negatives::record(negatives::found_places(&command.directory, lookups), inputs).ok();
        let missed = negatives::places(&command.directory, lookups);
        Self { command, found, missed }
    }

    fn matches(
        &self,
        command: &Command,
        inputs: &[FileRef],
        through: Option<&Through<'_>>,
    ) -> bool {
        let Some(found) = &self.found else { return false };
        let places = found.places.iter().map(|p| p.path.clone()).collect();
        if &self.command != command
            || negatives::record(places, inputs).as_ref() != Ok(found)
            || self.missed.iter().any(|p| negatives::exists(p))
        {
            return false;
        }
        let Some(t) = through else {
            return inputs.iter().all(|f| still_there(f).is_ok());
        };
        // Replay only the bindings of the entries given to the final
        // parse. Kiln identifies them by device and inode, including
        // consulted files and hard links. Their bytes are the immutable
        // blobs already checked by Loaded, never the pre-image on disk.
        let mut entries = BTreeMap::new();
        for (path, _) in t.loaded.entries() {
            if let Some(id) = file_identity(path)
                && entries.insert(id, *path).is_some()
            {
                return false;
            }
        }
        inputs.iter().zip(&t.read).all(|(file, read)| {
            let entry = file_identity(&file.path).and_then(|id| entries.get(&id));
            match entry {
                Some(path) => {
                    let overlay = t.loaded.overlay();
                    *read != Read::Disk
                        && as_recorded(&file.path)
                        && overlay.find(path).is_some_and(|i| {
                            let post = &overlay.files[i].post;
                            (post.size, post.content) == (file.size, file.content)
                        })
                }
                None => *read != Read::Overlay && still_there(file).is_ok(),
            }
        })
    }
}

// A stopped parse of an incomplete overlay cannot supply final locations.
// A retry starts with a fresh capture, even if the parse limit prevents it.
fn retry_stopped_overlay(
    unit: &mut slip_kiln::diagnostics::UnitEvidence,
    added: bool,
    stop: bool,
) -> bool {
    if added {
        unit.diagnostics.clear();
    }
    added && !stop
}

fn file_identity(path: &[u8]) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(OsStr::from_bytes(path)).ok()?;
    meta.is_file().then(|| (meta.dev(), meta.ino()))
}

/// The overlay with the unit's tokens too: Rule S's post-image
/// parse (§4.5, WP-291).
///
/// # Errors
///
/// The parse's; `with_input`'s.
fn overlay_tokens<R: Send>(
    params: &Params,
    loaded: &Loaded<'_>,
    observer: &Observer,
    round: u64,
    f: impl FnOnce(&slip_digest::Input<'_>, slip_kiln::Tokens<'_>) -> R + Send,
) -> Result<(Shard, Option<R>), String> {
    let mut options = loaded.parse_options();
    options.decl_extents_only = true;
    options.pp_record |= !params.declared.rules().is_empty();
    let (shard, ran) = params.image.parse_unit(
        observer,
        Side::Post,
        Phase::Verify,
        round,
        options,
        None,
        |unit, subject| {
            (unit.errors() == 0).then(|| with_input(unit, subject, |input| f(input, unit.tokens())))
        },
    )?;
    let value = ran.flatten().transpose()?;
    let ok = shard.outcome.status == Status::Ok;
    Ok((shard, value.filter(|_| ok)))
}

fn candidate_requirements(
    overlay: &Overlay,
    observer: Digest,
    indices: &[u64],
) -> Result<Vec<Option<Requirement>>, String> {
    if overlay.spelling_roles.is_empty() {
        return Ok(Vec::new());
    }
    indices
        .iter()
        .map(|&index| {
            overlay
                .spelling_role(index, observer)
                .map(|role| {
                    Requirement::from_wire(role)
                        .ok_or_else(|| format!("spelling {index} has unknown requirement {role}"))
                })
                .transpose()
        })
        .collect()
}

/// Section 26 (§10.4) from `check_spellings_and_heads`'s answers, parallel
/// to `indices` (each obligation's number, `Overlay::obligation`,
/// ascending; the head members' from `heads_at`, the overlay's number of
/// `spellings`), with the head members left incomplete (section 50,
/// `spec/landed/verify/WP-385.md` §5), and its counters
/// `verify.spelling.*`.
///
/// # Errors
///
/// The answers are not one per obligation, the indices not ascending, or a
/// spelling (not a head member) incomplete: a defect, never a section that
/// says less.
fn spellings_section(
    results: &[Spelling],
    indices: &[u64],
    heads_at: u64,
) -> Result<(Spellings, Vec<Counter>), String> {
    if results.len() != indices.len() || !indices.windows(2).all(|w| w[0] < w[1]) {
        return Err("the spelling checks are not one per obligation, in order".to_owned());
    }
    let mut held: Vec<Span> = Vec::new();
    let mut failed: Vec<Failed> = Vec::new();
    let mut incomplete: Vec<u64> = Vec::new();
    for (result, &index) in results.iter().zip(indices) {
        match result {
            Spelling::Holds => match held.last_mut() {
                Some(span) if span.first + span.count == index => span.count += 1,
                _ => held.push(Span { first: index, count: 1 }),
            },
            Spelling::NotSeen => {}
            Spelling::Incomplete if index >= heads_at => incomplete.push(index),
            Spelling::Incomplete => {
                return Err(format!("the spelling check of obligation {index} is incomplete"));
            }
            Spelling::Fails { found, found_name } => {
                failed.push(Failed { index, found: *found, name: found_name.clone() });
            }
        }
    }
    let seen = indices.len() as u64;
    let holds: u64 = held.iter().map(|s| s.count).sum();
    let fails = failed.len() as u64;
    let counters = [
        ("verify.spelling.fails", fails),
        ("verify.spelling.holds", holds),
        ("verify.spelling.not_seen", seen - holds - fails),
        ("verify.spelling.obligations", seen),
    ]
    .iter()
    .map(|&(name, value)| Counter { name: name.to_owned(), value })
    .collect();
    Ok((Spellings { seen, held, failed, incomplete }, counters))
}

/// Step 4 (§5.2): the pre-image parsed with detail for the groups of `G`,
/// with the comparison (step 5's `compare_groups`) and the pre side of
/// step 6 done inside the same parse, then guards R1, G2 and R2 in that
/// order. `Ok(Err(reason))` is the first guard that fails; `Err` a failure
/// of the job (the parse failed, or the walk did not run after a parse
/// without error).
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "step 4 pre-image parse, step 1a/2r compare, and R1/G2/R2 guards"
)]
fn pre_image(
    asked: Option<&outcome_digest::Sides<'_>>,
    store: &Store,
    work: &mut slip_model::VerifyWork,
    observer: &Observer,
    params: &Params,
    pre: &Pre,
    g: &[(GroupClass, Vec<u8>)],
    post_digests: &Digests,
    post_relaxed: &[RelaxedUnit],
    post_attempts: &[AttemptFeed],
    post_contents: &[MemberContent],
    post_kept: &[KeptPart],
    post_relax_scope: Option<&RelaxScope>,
    namespace_rule_used: bool,
    edits: &[MarkableEdit],
    post_held: &HashSet<u64>,
    body: Option<(&expansions::BodyChecks, &Overlay)>,
    declared_sites: &crate::verify_sites::Sites,
    ladder: bool,
) -> Result<Result<Compared, String>, String> {
    let in_g = |grp: &&Group| {
        g.binary_search_by(|(c, f)| (*c, f.as_slice()).cmp(&(grp.class, &grp.file))).is_ok()
    };
    let post_g: Vec<&Group> = post_digests.groups.iter().filter(in_g).collect();
    let exemptions = Exemptions::from_declared(&params.declared);
    let (limit, locate_n) = (params.limit, params.locate);
    let no_rules = RuleTable::empty();
    let stored = pre.shard.digests.as_ref();
    let sums: Vec<GroupSum> =
        stored.map_or(&[][..], |d| &d.groups).iter().map(Group::sum).collect();
    let options = Options {
        rules: &no_rules,
        read_only: ReadOnly::EVERY_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::GroupsAndOthers(g, &sums),
        names: false,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    };
    let relax_on = relaxed_active_with_edits(&params.declared, edits);
    let has_ns_rule = has_namespace_rule(&params.declared);
    let entries: Vec<_> =
        pre.buffers.iter().map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes))).collect();
    let mut parse_opts = source_options(asked, &params.declared, edits, ladder)?;
    parse_opts.overlay = &entries;
    parse_opts.decl_extents_only |= !declared_sites.pre.is_empty();
    // Macro bodies are compared by `written::recorded` rows, which need both
    // records of the original too (WP-549).
    parse_opts.decl_extents_only |= body.is_some_and(|(checks, _)| checks.any());
    let parsed = pre_cache::run(
        store,
        observer,
        params,
        pre,
        pre_cache::Request { options: parse_opts, ladder, sides: asked },
        work,
        |unit, subject| {
            (unit.errors() == 0).then(|| {
                let tables = relax_on.then(|| RelaxTables::from_unit(unit));
                with_input(unit, subject, |input| {
                    let out = match (tables, post_relax_scope) {
                        (Some(t), Some(scope)) => {
                            // Classify every pre-image buffer against the run's ownership so
                            // G-pat's post-walk `scoped_of_entity` distinguishes owned movers
                            // from read-only source members (WP-189 FR1 MF1 / WA1). Strict
                            // digests remain invariant because `rules` is empty and
                            // `owned_lists` is false.
                            let classify_path =
                                |file| unit.real_path(file).map(subject).unwrap_or_default();
                            let ro_files = ReadOnlyFiles::new(
                                params.declared.files(),
                                input.sm,
                                &classify_path,
                            );
                            let pre_opts =
                                Options { read_only: ReadOnly::files(&ro_files), ..options };
                            digest_relaxed(
                                input,
                                &pre_opts,
                                &[],
                                Relax::for_pre(t, scope, edits).with_main(unit.private_main_file()),
                            )
                        }
                        (Some(t), None) => digest_relaxed(
                            input,
                            &options,
                            &[],
                            Relax::for_strings(t, RelaxSide::Pre, edits)
                                .with_main(unit.private_main_file()),
                        ),
                        (None, _) => digest(input, &options),
                    };
                    let pre_g: Vec<&Group> = out.digests.groups.iter().filter(in_g).collect();
                    let post_alts =
                        post_digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
                    // The context is built for every comparison
                    // (WP-289): step 3 decides a failed attempt through
                    // the selection it fed with or without a relaxed
                    // site kind or a namespace rule. Its string claims
                    // hold only where relaxed recording is on.
                    let (pre_held, string_qualified) = if relax_on {
                        let mut pre_held = check_pre_string_claims(unit, input, edits);
                        // Without a namespace rule, the pre range too
                        // is exactly the name (WP-285).
                        if !has_ns_rule {
                            let exact = exact_name_claims(unit, input, edits, RelaxSide::Pre);
                            pre_held.retain(|idx| exact.contains(idx));
                        }
                        // A qualified reference's name in a stringized
                        // argument never holds without a namespace rule:
                        // count the sites it marks (WP-285).
                        let string_qualified = if has_ns_rule {
                            0
                        } else {
                            let mut q = qualified_name_claims(unit, input, edits);
                            q.retain(|id| !pre_held.contains(id));
                            qualified_string_sites(&out.relaxed, &q)
                        };
                        (pre_held, string_qualified)
                    } else {
                        (HashSet::new(), 0)
                    };
                    let body_answers = body
                        .map(|(claims, overlay)| claims.compare(unit, input, overlay))
                        .unwrap_or_default();
                    let claim_holds =
                        |id: u64| expansions::holds(&body_answers, &pre_held, post_held, id);
                    let pre_alts =
                        out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
                    let rcx = RelaxedContext {
                        pre: &out.relaxed,
                        post: post_relaxed,
                        pre_alternates: pre_alts,
                        has_namespace_rule: has_ns_rule,
                        namespace_rule_used,
                        closed_world: params
                            .closed_world
                            .then(|| params.declared.files())
                            .flatten(),
                        claim_holds: &claim_holds,
                        pre_attempts: &out.attempts,
                        post_attempts,
                    };
                    let mut comparison = compare_groups_kept(
                        &pre_g,
                        &post_g,
                        post_alts,
                        &exemptions,
                        Some(&rcx),
                        [&out.kept_parts, post_kept],
                    );
                    if let Ok(c) = &mut comparison {
                        c.found(contents_differ(&out.contents, post_contents));
                    }
                    let side = match &comparison {
                        Ok(c) if locate_n > 0 => {
                            let mut keys = locate::traced(&c.findings, limit, locate_n);
                            let kept_one_sided =
                                &c.one_sided_derived[..c.one_sided_derived.len().min(limit)];
                            keys.extend(locate::wanted_one_sided(
                                kept_one_sided,
                                locate_n,
                                OneSidedSide::Pre,
                            ));
                            keys.sort_unstable();
                            keys.dedup();
                            (!c.findings.is_empty() || !keys.is_empty()).then(|| {
                                let rows = differing::candidates(&c.findings);
                                let patterns =
                                    differing::patterns(&c.sets_only, &c.assertion_pairs);
                                locate::take(
                                    input,
                                    &no_rules,
                                    None,
                                    None,
                                    &[],
                                    &[],
                                    &[],
                                    &[],
                                    &keys,
                                    if ladder { (&rows, &patterns) } else { (&[], &[]) },
                                )
                            })
                        }
                        _ => None,
                    };
                    // Rule S (§4.5, WP-291) on the pre-image.
                    let sites = match &comparison {
                        Ok(c) => {
                            let mut sides = crate::verify_sites::pre_sites(
                                input,
                                unit.tokens(),
                                &crate::verify_sites::candidates(&c.findings, declared_sites),
                                &declared_sites.pre,
                            );
                            crate::verify_sites::restrict_direct(&mut sides.sides, declared_sites);
                            sides
                        }
                        Err(_) => crate::verify_sites::PreSites::default(),
                    };
                    let main = (input, &*observer.main.path);
                    let odd = params.evidence.as_ref();
                    let odd =
                        odd.and_then(|_| map_digests::odd(stored, &out.digests, main, &options));
                    let image = PreImage {
                        odd,
                        body_answers,
                        keys: key_facts(&out),
                        digests: out.digests,
                        nominations: out.nomination_keys,
                        nominees: out.directive_nominees,
                        string_qualified,
                        sites,
                        directives: out.directives,
                        aliases: out.aliases,
                    };
                    (image, comparison, side)
                })
            })
        },
    )?;
    let (pre_parsed, comparison, pre_side) = match parsed {
        Ok(value) => value,
        Err(reason) => return Ok(Err(reason)),
    };
    // R2.
    if let Some(reason) = map_digests::differ(stored, &pre_parsed.digests) {
        if let Some(odd) = &pre_parsed.odd {
            map_digests::keep(params.evidence.as_deref(), observer.id, odd, work.pre_cached);
        }
        return Ok(Err(reason));
    }
    Ok(Ok((comparison, pre_side, pre_parsed)))
}

/// What the post shard is made of, gathered along the steps.
struct Post {
    directives: Directives,
    aliases: Aliases,
    /// The walk's counters of step 1.
    counters: Vec<Counter>,
    /// Step 1's `digests`, with the unit lists of detail `differing`.
    digests: Digests,
    /// Step 1's rule use (§9.1), when the rule table is not empty.
    rule_use: Option<RuleUse>,
    /// `verify.groups.differing`.
    differing: u64,
    /// `verify.reparsed`.
    reparsed: u64,
    /// The findings of each kind, by [`kind_index`].
    by_kind: [u64; FindingKind::COUNT],
    /// The keys that the comparison finds in one image only (`removed`, `added`), all of them
    /// (WP-1152). In memory only.
    one_sided: HashSet<(FindingKind, Digest)>,
    /// `verify.derived.operands_one_sided` (§4 step 3, WP-156 fix round
    /// 5), present only when not 0.
    operands_one_sided: u64,
    /// Step 1's names digests, and from step 2 the notes (§4.4, WP-112).
    names: Names,
    /// Step 1's names digests with each key's file and name, by key.
    name_strings: Vec<NamesUnit>,
    /// `verify.traces.unstable` (§7.2), present only when not 0.
    unstable: u64,
    /// `verify.traces.panicked` (§7.2): the images whose second writing
    /// panicked; present only when not 0.
    panicked: u64,
    /// `verify.invalid.unmarked.pre` (WP-136, §7.2): the pre-image map
    /// shard's `digest.invalid.unmarked` count; present only when not 0.
    pre_unmarked: u64,
    /// Step 1's checks of §10.2 (section 26) and their counters of §10.4,
    /// with an overlay image that has obligations.
    spellings: Option<(Spellings, Vec<Counter>)>,
    /// Section 23 (WP-143 Item 5), when it is not empty.
    surplus: Option<Vec<Surplus>>,
    /// Section 34 (WP-144), when it is not empty.
    existing_use: Option<ExistingUse>,
    /// Section 39 (WP-294): the homes of the declared tokens step 1's walk
    /// compared mapped, when there is one.
    token_homes: Option<Vec<slip_model::TokenHomes>>,
    /// Section 35 (WP-150 stage 2): the sorted ownership list blob ids and
    /// their five `verify.ownership.*` counters, when the rule table is not
    /// empty.
    ownership: Option<(Vec<Digest>, Vec<Counter>)>,
    /// Post-image relaxed units from step 1 (`spec/digest.md` §8, WP-187).
    relaxed_units: Vec<RelaxedUnit>,
    /// Post-image failed attempts' selection places from step 1 (WP-345).
    attempts: Vec<AttemptFeed>,
    /// Post-image members of class instances that are keyed by content (WP-908).
    contents: Vec<MemberContent>,
    /// What the post-image's successful substitutions keep (WP-937).
    kept_parts: Vec<KeptPart>,
    /// Used-namespace-rule scope from step 1 for step 4 (`spec/digest.md` §8.1, WP-189).
    relax_scope: Option<RelaxScope>,
    /// Section 54 (WP-187): accepted relaxed-pair differences from step 2r.
    relaxed: Vec<Accepted>,
    /// Section 56 (WP-799): the rows that the compiled code may decide.
    differing_rows: Option<Vec<DifferingRow>>,
    /// Step 2r counters (`verify.relaxed.*`, emitted when non-zero).
    relaxed_stats: RelaxedStats,
    /// Step 3's one-sided indeterminate failed attempts whose attempt
    /// decision holds (WP-299), ascending: read by step 5's R4 alone.
    indeterminate_attempts: Vec<Digest>,
    /// Section 44 (WP-180 fix round 4, MF-D1): the skipped-group causes
    /// step 1's walk dropped because no rule matched a key of the unit,
    /// under a rule table that is not empty.
    ownership_pending: Option<slip_digest::OwnershipPending>,
    /// Input sites remain available in section 52 even for applied causes.
    applied_pending: Option<slip_digest::OwnershipPending>,
    /// Section 47 (WP-180 limit (iii) option (c)): read-only skipped
    /// conditional groups hidden by a command-line `-D` or `-U` under a
    /// non-empty rule table, and their summed count for
    /// `verify.ownership.cmdline_skipped_groups`.
    cmdline_skipped: Option<Vec<slip_model::ownership::CmdlineSkipped>>,
    cmdline_skipped_count: u64,
    /// The skipped `#include`s of read-only files (limit (iii), WP-242),
    /// published with the pending groups.
    skipped_includes: slip_model::ownership::SkippedIncludes,
    /// `verify.ownership.cmdline_once_guard_skips` (WP-247 fix round 1,
    /// limit (iii)): command-line-decided guard and once skips of read-only
    /// files, counted under a non-empty rule table.
    cmdline_once_guard_count: u64,
    /// Section 64 (ignorable): read-only files that cut an include chain to
    /// owned code (entered directly or WP-180 guard-skip tainted),
    /// regardless of `cmd.directory` or `--readonly`.
    read_only_cuts: Option<slip_model::ownership::ReadOnlyCuts>,
    /// What step 1's walk says of each indeterminate key, for the tier of
    /// §4 step 5 (WP-342).
    outcome_keys: Vec<outcome::KeyFacts>,
    /// `slip_digest::Output::nomination_keys` of the post-image (WP-250).
    nominations: Vec<(Digest, KeyKind)>,
    /// `slip_digest::Output::nomination_witnesses` of the post-image (WP-255).
    nomination_witnesses: Vec<(Digest, NominationWitnesses)>,
    /// `slip_digest::Output::directive_nominees` of the post-image (WP-255).
    nominees: Vec<(Digest, String)>,
    /// The tier of §4 step 5 (WP-342): section 49 when the observer is
    /// in it, else the rule that kept it out.
    outcome: Option<Result<ByOutcome, outcome::Refused>>,
    /// Section 68 (`one_sided_derived`, ignorable): listed unmarked one-sided
    /// derived keys with side, display name, and first-mark position.
    one_sided_derived: Option<OneSidedDerivedSection>,
    /// Section 71 (WP-948): set after the comparison, beside a `mismatch`.
    fresh_name: Option<FreshName>,
    /// Section 72 (WP-1005), for a batch of renames.
    fresh_names: Option<Vec<FreshName>>,
    /// What the sections 71 and 72 say of the findings.
    fresh_keys: FreshKeys,
    /// When the tier refused: what each rule did not waive (WP-279).
    not_waived: Vec<NotWaived>,
    /// The cause of each indeterminate finding's key (§4 step 5
    /// "Causes", WP-279).
    finding_causes: BTreeMap<Digest, String>,
    /// Section 67 (§4 step 5 "Blame", WP-287).
    blame: Option<Blame>,
}

type Directives = BTreeMap<Digest, Option<Vec<slip_digest::DirectiveOccurrence>>>;
type Aliases = BTreeMap<Digest, Option<Vec<slip_digest::AliasOccurrence>>>;

#[derive(Default)]
struct MatchedNominations {
    clear: Vec<ClearedNomination>,
    moved_parent: u64,
}

/// WP-492: match a removed key against the added key's whole reading.
/// Positions are for reporting only. A repeat must have the same file
/// multiset on both sides and Kiln must clear every occurrence.
fn cleared_nominations(
    findings: &[Finding],
    pre: &Directives,
    post: &Directives,
    answers: &[(Digest, NominationWitnesses)],
) -> MatchedNominations {
    let mut result = MatchedNominations::default();
    let removed: HashSet<_> =
        findings.iter().filter(|f| f.kind == FindingKind::Removed).filter_map(|f| f.key).collect();
    if removed.is_empty() {
        return result;
    }
    let mut pairs = BTreeMap::new();
    for added in findings.iter().filter(|f| f.kind == FindingKind::Added).filter_map(|f| f.key) {
        let Some(Some(after)) = post.get(&added) else { continue };
        let Some(first) = after.first() else { continue };
        let whole = first.whole;
        if whole == added || !removed.contains(&whole) || !after.iter().all(|d| d.whole == whole) {
            continue;
        }
        // A second candidate for the same removal invalidates both.
        let std::collections::btree_map::Entry::Vacant(entry) = pairs.entry(whole) else {
            pairs.insert(whole, None);
            continue;
        };
        let slot = entry.insert(None);
        let Some(Some(before)) = pre.get(&whole) else { continue };
        if before.len() != after.len() || !before.iter().all(|d| d.whole == whole) {
            continue;
        }
        let mut files: Vec<_> = before.iter().map(|d| &d.site.file).collect();
        files.sort_unstable();
        let mut sites: Vec<_> = after.iter().map(|d| d.site.clone()).collect();
        sites.sort_unstable();
        if !files.into_iter().eq(sites.iter().map(|s| &s.file)) {
            continue;
        }
        if after.iter().any(|d| d.moved_parent) {
            result.moved_parent += 2;
            continue;
        }
        let Ok(i) = answers.binary_search_by_key(&added, |a| a.0) else { continue };
        if matches!(answers[i].1, NominationWitnesses::Clear) {
            *slot = Some(ClearedNomination { removed: whole, added, sites });
        }
    }
    result.clear = pairs.into_values().flatten().collect();
    result
}

/// The changed namespace aliases whose target is the source's with the rule
/// applied back to it (`spec/verify.md` §4 step 5 R1): every occurrence reads as
/// the source's one digest. What a name written through the alias finds is
/// compared in the unit that writes it.
fn cleared_aliases(findings: &[Finding], pre: &Aliases, post: &Aliases) -> Vec<ClearedNomination> {
    let clear = |f: &Finding| {
        let key = f.key?;
        let (before, after) = (pre.get(&key)?.as_ref()?, post.get(&key)?.as_ref()?);
        let digest = f.pre?;
        // `before` for safety: two digests of one key in an image are a collision, whose
        // finding is `indeterminate` (`slip_digest` `units::collides`).
        if !before.iter().chain(after).all(|a| a.whole == digest) {
            return None;
        }
        let mut files: Vec<_> = before.iter().map(|a| &a.site.file).collect();
        files.sort_unstable();
        let mut sites: Vec<_> = after.iter().map(|a| a.site.clone()).collect();
        sites.sort_unstable();
        let same = files.into_iter().eq(sites.iter().map(|s| &s.file));
        same.then_some(ClearedNomination { removed: key, added: key, sites })
    };
    findings.iter().filter(|f| f.kind == FindingKind::Changed).filter_map(clear).collect()
}

/// The counters of WP-255 (`spec/verify.md` §7.2).
/// The dropped nominations `dropped` (`outcome::dropped_directives`: each
/// post-image directive key with the findings it stands for), counted by
/// Kiln's answer for the key: `nominations_clear` for one whose post-image
/// directives Kiln answers with no witness reaching a moved declaration,
/// `nominations_witnessed` for one with witnesses, and
/// `nomination_gap.<reason>` per reason of an inexact answer. A key the walk
/// did not answer (its reading is whole) is neither. Each only when not 0.
/// The cleared `aliases` ([`cleared_aliases`]) are clear, one finding each.
fn nomination_witness_counters(
    dropped: &[(Digest, u64)],
    answers: &[(Digest, NominationWitnesses)],
    aliases: u64,
) -> Vec<Counter> {
    use slip_verify::run::{
        NOMINATION_GAP_COUNTER_PREFIX, NOMINATIONS_CLEAR_COUNTER, NOMINATIONS_WITNESSED_COUNTER,
    };
    let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
    if aliases > 0 {
        by_name.insert(NOMINATIONS_CLEAR_COUNTER.to_owned(), aliases);
    }
    for &(key, findings) in dropped {
        let Ok(at) = answers.binary_search_by(|(k, _)| k.cmp(&key)) else { continue };
        match &answers[at].1 {
            NominationWitnesses::Clear => {
                *by_name.entry(NOMINATIONS_CLEAR_COUNTER.to_owned()).or_default() += findings;
            }
            NominationWitnesses::Witnessed(_) => {
                *by_name.entry(NOMINATIONS_WITNESSED_COUNTER.to_owned()).or_default() += findings;
            }
            NominationWitnesses::Unknown(reasons) => {
                for reason in reasons {
                    let name = format!("{NOMINATION_GAP_COUNTER_PREFIX}{}", reason.name());
                    *by_name.entry(name).or_default() += findings;
                }
            }
        }
    }
    by_name.into_iter().map(|(name, value)| Counter { name, value }).collect()
}

/// Step 2r's counters (`spec/verify.md` §7.2), each written only when non-zero.
fn relaxed_counters(stats: &RelaxedStats) -> [(&'static str, u64); 21] {
    [
        ("verify.relaxed.accepted", stats.accepted),
        ("verify.relaxed.patterns", stats.patterns),
        ("verify.relaxed.strings", stats.strings),
        (slip_verify::run::DEFERRED_STRINGS, stats.deferred_strings),
        (slip_verify::run::UNWITNESSED_STRINGS, stats.unwitnessed_strings),
        ("verify.relaxed.refused", stats.refused),
        ("verify.relaxed.refused.no_unit", stats.refused_no_unit),
        ("verify.relaxed.refused.digest", stats.refused_digest),
        ("verify.relaxed.refused.keep", stats.refused_keep),
        ("verify.relaxed.refused.site", stats.refused_site),
        ("verify.relaxed.sets_only", stats.sets_only),
        ("verify.relaxed.gained", stats.gained),
        ("verify.relaxed.lost", stats.lost),
        ("verify.relaxed.assertion_pairs", stats.assertion_pairs),
        ("verify.relaxed.assertion_pairs_refused.alike", stats.pairs_refused_alike),
        ("verify.relaxed.assertion_pairs_refused.units", stats.pairs_refused_units),
        ("verify.relaxed.assertion_pairs_refused.operands", stats.pairs_refused_operands),
        ("verify.relaxed.assertion_pairs_refused.step", stats.pairs_refused_step),
        (slip_verify::run::FOUND_DIFFERS_COUNTER, stats.found_differs),
        ("verify.relaxed.attempts_accepted", stats.attempts_accepted),
        ("verify.relaxed.attempts_unproven", stats.attempts_unproven),
    ]
}

#[allow(clippy::too_many_arguments, reason = "optional non-zero counters gathered in Post::finish")]
fn push_optional_counters(
    counters: &mut Vec<Counter>,
    operands_one_sided: u64,
    unstable: u64,
    panicked: u64,
    pre_unmarked: u64,
    cmdline_skipped_count: u64,
    cmdline_once_guard_count: u64,
    relaxed_stats: &RelaxedStats,
) {
    for (name, value) in [
        ("verify.derived.operands_one_sided", operands_one_sided),
        ("verify.traces.unstable", unstable),
        ("verify.traces.panicked", panicked),
        ("verify.invalid.unmarked.pre", pre_unmarked),
        (slip_verify::run::CMDLINE_SKIPPED_COUNTER, cmdline_skipped_count),
        (slip_verify::run::CMDLINE_ONCE_GUARD_COUNTER, cmdline_once_guard_count),
    ]
    .into_iter()
    .chain(relaxed_counters(relaxed_stats))
    {
        if value > 0 {
            counters.push(Counter { name: name.to_owned(), value });
        }
    }
}

/// The counters of §7.2 that `finish` writes whatever their value: the
/// verdict's totals, the differing groups and the reparsed units.
fn verdict_counters(
    v: &Verdict,
    differing: u64,
    reparsed: u64,
    by_kind: &[u64; FindingKind::COUNT],
) -> Vec<Counter> {
    let by_name = [
        ("verify.groups.differing", differing),
        ("verify.findings", v.total),
        ("verify.derived.only_pre", v.only_pre),
        ("verify.derived.only_post", v.only_post),
        // WP-155: the one-sided derived keys step 3 found emitted.
        ("verify.derived.only_pre.emitted", by_kind[kind_index(FindingKind::DerivedOnlyPre)]),
        ("verify.derived.only_post.emitted", by_kind[kind_index(FindingKind::DerivedOnlyPost)]),
        ("verify.exemptions.used", v.used.len() as u64),
        ("verify.reparsed", reparsed),
    ];
    by_name.iter().map(|&(n, value)| Counter { name: n.to_owned(), value }).collect()
}

impl Post {
    /// Step 1's walk counters include every counter the tier reads.
    /// The parse's input and token counters join them before `finish`.
    fn new(output: Output, rules_id: Digest, counted: bool) -> Post {
        let counters = walk_counters(&output);
        let outcome_keys = key_facts(&output);
        let nominations = output.nomination_keys.clone();
        let nomination_witnesses = output.nomination_witnesses.clone();
        let nominees = output.directive_nominees.clone();
        let surplus = (!output.namespace_surplus.is_empty()).then_some(output.namespace_surplus);
        let existing_use = (!output.existing_use.is_empty()).then_some(output.existing_use);
        let token_homes = (!output.token_homes.is_empty()).then_some(output.token_homes);
        let ownership_pending = output.ownership_pending.filter(|_| counted);
        let cmdline_skipped = if counted && !output.cmdline_skipped_groups.is_empty() {
            cmdline_skipped_section(&output.cmdline_skipped_groups)
        } else {
            None
        };
        let cmdline_skipped_count: u64 =
            cmdline_skipped.as_ref().map_or(0, |v| v.iter().map(|c| c.count).sum());
        let cmdline_once_guard_count = if counted { output.cmdline_once_guard_skips } else { 0 };
        Post {
            counters,
            rule_use: counted.then_some(RuleUse {
                rules: rules_id,
                uses: output.rule_use,
                kept: output.kept,
                named: output.named,
                named_more: output.named_more,
                created: output.imports,
            }),
            digests: output.digests,
            differing: 0,
            reparsed: 0,
            by_kind: [0; FindingKind::COUNT],
            one_sided: HashSet::new(),
            operands_one_sided: 0,
            names: Names {
                units: output
                    .name_strings
                    .iter()
                    .map(|n| NamesEntry { key: n.key, names: n.names })
                    .collect(),
                notes: Vec::new(),
            },
            name_strings: output.name_strings,
            unstable: 0,
            panicked: 0,
            pre_unmarked: 0,
            spellings: None,
            surplus,
            existing_use,
            token_homes,
            ownership: None,
            relaxed_units: output.relaxed,
            attempts: output.attempts,
            contents: output.contents,
            kept_parts: output.kept_parts,
            relax_scope: output.relax_scope,
            relaxed: Vec::new(),
            differing_rows: None,
            relaxed_stats: RelaxedStats::default(),
            indeterminate_attempts: Vec::new(),
            ownership_pending,
            applied_pending: output.applied_pending.filter(|_| counted),
            cmdline_skipped,
            cmdline_skipped_count,
            skipped_includes: output.skipped_includes,
            cmdline_once_guard_count,
            read_only_cuts: None,
            outcome_keys,
            nominations,
            nomination_witnesses,
            directives: output.directives,
            aliases: output.aliases,
            nominees,
            outcome: None,
            one_sided_derived: None,
            fresh_name: None,
            fresh_names: None,
            fresh_keys: FreshKeys::none(),
            not_waived: Vec::new(),
            finding_causes: BTreeMap::new(),
            blame: None,
        }
    }

    /// The notes of `keys` (ascending, each with a names digest in step
    /// 1), with the file and name of the key's unit (§4.4).
    fn note(&mut self, keys: &[Digest]) {
        self.names.notes = name_notes(&self.name_strings, keys);
    }

    /// The post shard of §5.4: step 1's outcome and inputs (already in
    /// `shard`), its counters and those of §7.2, sorted by name; step 1's
    /// `digests` without unit lists; `v`.
    #[allow(clippy::too_many_lines, reason = "one line for each part of the outcome")]
    fn finish(self, shard: &mut Shard, v: Verdict) -> Shard {
        let Post {
            directives: _,
            aliases: _,
            one_sided: _,
            mut counters,
            mut digests,
            rule_use,
            differing,
            reparsed,
            by_kind,
            operands_one_sided,
            mut names,
            name_strings: _,
            unstable,
            panicked,
            pre_unmarked,
            spellings,
            surplus,
            existing_use,
            token_homes,
            ownership,
            relaxed_units: _,
            attempts: _,
            contents: _,
            kept_parts: _,
            relax_scope: _,
            relaxed,
            differing_rows,
            relaxed_stats,
            indeterminate_attempts: _,
            ownership_pending,
            applied_pending: _,
            cmdline_skipped,
            cmdline_skipped_count,
            skipped_includes: _,
            cmdline_once_guard_count,
            read_only_cuts,
            outcome_keys: _,
            nominations: _,
            nomination_witnesses: _,
            nominees: _,
            outcome,
            one_sided_derived,
            fresh_name,
            fresh_names,
            fresh_keys: _,
            not_waived,
            finding_causes,
            blame,
        } = self;
        counters.extend(verdict_counters(&v, differing, reparsed, &by_kind));
        push_optional_counters(
            &mut counters,
            operands_one_sided,
            unstable,
            panicked,
            pre_unmarked,
            cmdline_skipped_count,
            cmdline_once_guard_count,
            &relaxed_stats,
        );
        let refused = matches!(outcome, Some(Err(_)));
        let by_outcome = tier_counters(outcome, &v, &mut counters);
        let not_waived = if refused && by_outcome.is_none() { not_waived } else { Vec::new() };
        let causes = causes_section(&v, &finding_causes, not_waived);
        extend_finding_counters(&mut counters, by_kind);
        let spellings = spellings.map(|(section, spelling_counters)| {
            counters.extend(spelling_counters);
            section
        });
        let ownership = ownership.map(|(lists, ownership_counters)| {
            counters.extend(ownership_counters);
            lists
        });
        counters.sort_by(|a, b| a.name.cmp(&b.name));
        for grp in &mut digests.groups {
            grp.units = None;
        }
        let mut out = shard.clone();
        out.counters = counters;
        out.digests = Some(digests);
        let compared = matches!(v.kind, VerdictKind::Verified | VerdictKind::Mismatch);
        // Notes only beside a comparison (`spec/model.md` §8.7).
        if !compared {
            names.notes.clear();
        }
        out.names = Some(names);
        out.verdict = Some(v);
        out.rule_use = rule_use;
        out.spellings = spellings;
        out.surplus = surplus;
        out.existing_use = existing_use;
        out.token_homes = token_homes;
        out.ownership = ownership;
        out.relaxed = (!relaxed.is_empty() && compared).then_some(relaxed);
        out.differing_rows = differing_rows;
        out.ownership_pending = ownership_pending.as_ref().map(pending_section);
        out.cmdline_skipped = cmdline_skipped;
        out.read_only_cuts = read_only_cuts;
        out.by_outcome = by_outcome;
        out.causes = causes;
        out.blame = blame;
        out.one_sided_derived = one_sided_derived;
        out.fresh_name = fresh_name;
        out.fresh_names = fresh_names;
        out
    }
}

fn extend_finding_counters(counters: &mut Vec<Counter>, by_kind: [u64; FindingKind::COUNT]) {
    counters.extend(
        KINDS
            .iter()
            .zip(by_kind)
            .map(|(&(_, n), value)| Counter { name: format!("verify.findings.{n}"), value }),
    );
}

/// Of `findings`, how many are `derived_changed` with a key in
/// `consequences` (`verify_sites::Decided::consequences`), and whether there is one and
/// the tier of §4 step 5 (`tier`, given the other findings) would waive
/// every other finding: what `verify.findings.consequence` and
/// `verify.outcome.consequence_only` count (§7.2). A label: the observer
/// stays where §4 put it.
fn consequence_counts(
    findings: &[Finding],
    consequences: &[Digest],
    tier: impl FnOnce(&[Finding]) -> Option<Result<ByOutcome, outcome::Refused>>,
) -> (u64, bool) {
    let is = |f: &Finding| {
        f.kind == FindingKind::DerivedChanged
            && f.key.is_some_and(|k| consequences.binary_search(&k).is_ok())
    };
    let n = findings.iter().filter(|f| is(f)).count() as u64;
    if n == 0 {
        return (0, false);
    }
    let rest: Vec<Finding> = findings.iter().filter(|f| !is(f)).cloned().collect();
    let only = rest.is_empty() || matches!(tier(&rest), Some(Ok(b)) if b.keys == rest.len() as u64);
    (n, only)
}

/// The counters of §7.2 for [`consequence_counts`]'s `(n, only)`:
/// `verify.findings.consequence` when `n` is not 0, and
/// `verify.outcome.consequence_only` when `only` too. A label.
fn consequence_counters(n: u64, only: bool) -> Vec<Counter> {
    let mut v = Vec::new();
    if n > 0 {
        v.push(Counter { name: slip_verify::run::CONSEQUENCE_COUNTER.to_owned(), value: n });
        if only {
            let name = slip_verify::run::CONSEQUENCE_ONLY_COUNTER.to_owned();
            v.push(Counter { name, value: 1 });
        }
    }
    v
}

/// Section 67 (`blame`, WP-287; `spec/verify.md` §4 step 5 "Blame"):
/// beside a `mismatch` verdict `v`, the field ([`locate::field`]) of each
/// listed determinate finding with a key, the reason
/// (`Comparison::unproven`) of each listed `derived_changed` finding that
/// is an attempt left unproven, and the classes of all `determinate`
/// findings (the comparison's, listed or not): the kind, a space, and the
/// reason if it has one, else the field. `None` without a determinate
/// finding. The traces are step 6's (`None` when it did not run).
fn blame_section(
    v: &Verdict,
    determinate: &[Finding],
    unproven: &[(Digest, Unproven)],
    pre: Option<&locate::Side>,
    post: Option<&locate::Side>,
) -> Option<Blame> {
    if v.kind != VerdictKind::Mismatch || determinate.is_empty() {
        return None;
    }
    let reason = |f: &Finding| -> Option<Unproven> {
        let key = f.key.filter(|_| f.kind == FindingKind::DerivedChanged)?;
        unproven.binary_search_by(|(k, _)| k.cmp(&key)).ok().map(|i| unproven[i].1)
    };
    let mut classes: BTreeMap<String, u64> = BTreeMap::new();
    for f in determinate {
        let detail = reason(f).map_or_else(|| locate::field(f, pre, post), |r| r.reason);
        let kind = KINDS[kind_index(f.kind)].1;
        *classes.entry(format!("{kind} {detail}")).or_default() += 1;
    }
    let mut fields = Vec::new();
    let mut reasons = Vec::new();
    let mut attempts = Vec::new();
    for (i, f) in v.findings.iter().enumerate() {
        if f.kind.has_cause() || f.key.is_none() {
            continue;
        }
        fields.push((i as u64, locate::field(f, pre, post)));
        if let Some(r) = reason(f) {
            reasons.push((i as u64, r.reason));
            if r.holder.is_some() || r.outer.is_some() {
                attempts.push(AttemptBlame { finding: i as u64, holder: r.holder, outer: r.outer });
            }
        }
    }
    let names: Vec<String> = fields
        .iter()
        .chain(&reasons)
        .map(|&(_, n)| n)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    // `names` is made from these entries, so every lookup finds its name.
    let indexed = |list: Vec<(u64, &str)>| -> Vec<FindingName> {
        list.into_iter()
            .filter_map(|(finding, n)| {
                let at = names.binary_search_by(|m| m.as_str().cmp(n)).ok()?;
                Some(FindingName { finding, name: at as u64 })
            })
            .collect()
    };
    Some(Blame {
        attempts,
        fields: indexed(fields),
        reasons: indexed(reasons),
        names,
        classes: classes.into_iter().map(|(class, keys)| BlameClass { class, keys }).collect(),
    })
}

/// Section 66 (`causes`, WP-279; `spec/verify.md` §4 step 5 "Causes"):
/// beside a `mismatch` verdict, the cause of each listed indeterminate
/// finding whose key a walk has indeterminate, and `not_waived`; `None`
/// when both would be empty.
fn causes_section(
    v: &Verdict,
    causes: &BTreeMap<Digest, String>,
    not_waived: Vec<NotWaived>,
) -> Option<Causes> {
    if v.kind != VerdictKind::Mismatch {
        return None;
    }
    let listed: Vec<(u64, &str)> = v
        .findings
        .iter()
        .enumerate()
        .filter(|(_, f)| f.kind.has_cause())
        .filter_map(|(i, f)| Some((i as u64, causes.get(&f.key?)?.as_str())))
        .collect();
    let names: Vec<String> = listed
        .iter()
        .map(|&(_, c)| c)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let findings: Vec<FindingCause> = listed
        .iter()
        .map(|&(finding, c)| {
            let at = names.binary_search_by(|n| n.as_str().cmp(c));
            let at = at.unwrap_or_else(|_| unreachable!("every cause is named"));
            FindingCause { finding, cause: at as u64 }
        })
        .collect();
    (!findings.is_empty() || !not_waived.is_empty()).then_some(Causes {
        names,
        findings,
        not_waived,
    })
}

/// What the fresh-name rule reads of an observer's findings: `keys`, `beside`
/// and `others` of [`FreshName`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct FreshKeys {
    keys: u64,
    beside: u64,
    others: FreshCondition,
    /// The finding that `others` fails for. It has its name and its place only
    /// after step 6 ([`FreshKeys::locate`]).
    stop: Option<Finding>,
}

impl FreshKeys {
    /// The rule has nothing to decide.
    fn none() -> FreshKeys {
        FreshKeys { keys: 0, beside: 0, others: FreshCondition::holds(), stop: None }
    }

    /// `finding`, if the reason is about one, stops the observer.
    fn stopped(why: &str, finding: Option<&Finding>) -> FreshKeys {
        let others = FreshCondition::bare(FreshState::Fails, why, "");
        FreshKeys { others, stop: finding.cloned(), ..FreshKeys::none() }
    }

    /// Gives `others` the name of the finding that it fails for, and the place in
    /// the image, as the verdict's findings have them.
    fn locate(&mut self, pre: Option<&locate::Side>, post: &locate::Side) {
        let Some(stop) = &mut self.stop else { return };
        locate::fill(std::slice::from_mut(stop), 1, pre, post);
        self.others.name.clone_from(&stop.name);
        if let Some(at) = stop.location.as_ref().map(|w| &w.post)
            && !at.file.is_empty()
            && at.line > 0
            && at.column > 0
        {
            self.others.file.clone_from(&at.file);
            (self.others.line, self.others.column) = (at.line, at.column);
        }
    }
}

/// Splits `findings` into the keys that both images leave undecided and equal
/// for substitutions alone (WP-948) and the others, and joins the two
/// acceptances (`spec/landed/verify/WP-1066.md`): `tier` is asked about the
/// others and each image's facts (`keys`, pre and post) without those of the
/// first, so it answers as for an observer that has only them. `open` is what
/// [`undecided`] says of all of them: no key may differ.
///
/// Outside a rename request (`request`) nothing is joined: one other finding
/// leaves the observer to the tier, `tier` is not asked and no finding is named.
fn fresh_keys(
    findings: &[Finding],
    open: Option<&outcome::Undecided<'_>>,
    (pre, post): (&[outcome::KeyFacts], &[outcome::KeyFacts]),
    pairs: &[ClearedNomination],
    request: bool,
    tier: impl FnOnce(
        &[Finding],
        &[outcome::KeyFacts],
        &[outcome::KeyFacts],
    ) -> Option<Result<ByOutcome, outcome::Refused>>,
) -> FreshKeys {
    let (alone, others): (Vec<&Finding>, Vec<&Finding>) =
        findings.iter().partition(|f| outcome::substitution_alone(f, pre, post));
    if alone.is_empty() || (!request && !others.is_empty()) {
        return FreshKeys::none();
    }
    let stopped = |why: &str, finding: Option<&Finding>| {
        if request { FreshKeys::stopped(why, finding) } else { FreshKeys::none() }
    };
    if !others.is_empty() {
        let mut decided: Vec<Digest> = alone.iter().filter_map(|f| f.key).collect();
        decided.sort_unstable();
        let rest = |facts: &[outcome::KeyFacts]| -> Vec<outcome::KeyFacts> {
            let is_other = |k: &&outcome::KeyFacts| decided.binary_search(&k.key).is_err();
            facts.iter().filter(is_other).cloned().collect()
        };
        let (pre, post) = (rest(pre), rest(post));
        let others: Vec<Finding> = others.iter().copied().cloned().collect();
        match tier(&others, &pre, &post) {
            Some(Ok(_)) => {}
            Some(Err(refused)) => {
                let finding = outcome::refused_finding(&refused, &others, &pre, &post, pairs);
                return stopped(&format!("the tier does not accept it: {refused}"), finding);
            }
            None => return stopped("the tier gives no answer", None),
        }
    }
    let cleared: u64 = pairs.iter().map(ClearedNomination::findings).sum();
    match open {
        Some(open) if !open.differing.is_empty() => {
            stopped("its key differs between the images", Some(open.differing[0]))
        }
        Some(open) if open.equal + cleared == findings.len() as u64 => FreshKeys {
            keys: alone.len() as u64,
            beside: others.len() as u64,
            others: FreshCondition::holds(),
            stop: None,
        },
        _ => stopped("the records of the reader are not whole", None),
    }
}

/// The note of each of `keys` that `strings` has, in their order. The key says which
/// unit it is; the name is for people, so a long one is cut (`spec/model.md` §8.7).
fn name_notes(strings: &[NamesUnit], keys: &[Digest]) -> Vec<NameNote> {
    let note = |key: &Digest| {
        let i = strings.binary_search_by(|n| n.key.cmp(key)).ok()?;
        let NamesUnit { key, file, name, .. } = &strings[i];
        Some(NameNote { key: *key, file: file.clone(), name: clip_message(name).to_owned() })
    };
    keys.iter().filter_map(note).collect()
}

/// The cause of the key of each indeterminate finding of `findings`
/// ([`outcome::finding_cause`]), clipped to 4096 bytes, by key; a key
/// neither walk has is left out.
fn finding_causes(
    findings: &[Finding],
    pre: &[outcome::KeyFacts],
    post: &[outcome::KeyFacts],
) -> BTreeMap<Digest, String> {
    findings
        .iter()
        .filter(|f| f.kind.has_cause())
        .filter_map(|f| {
            let key = f.key?;
            let cause = outcome::finding_cause(&key, pre, post)?;
            Some((key, clip_message(cause).to_owned()))
        })
        .collect()
}

/// §7.2 (WP-342): the tier's counters, beside a `mismatch` verdict only;
/// the section 49 that goes with them, if any.
fn tier_counters(
    outcome: Option<Result<ByOutcome, outcome::Refused>>,
    v: &Verdict,
    counters: &mut Vec<Counter>,
) -> Option<ByOutcome> {
    match outcome.filter(|_| v.kind == VerdictKind::Mismatch) {
        Some(Ok(b)) if b.keys == v.total => {
            counters.push(Counter { name: "verify.outcome.waived".to_owned(), value: b.keys });
            Some(b)
        }
        Some(Err(r)) => {
            let name = format!("verify.outcome.refused.{}", r.rule());
            counters.push(Counter { name, value: 1 });
            None
        }
        Some(Ok(_)) | None => None,
    }
}

/// What `output` says of each indeterminate key, for the tier
/// (`spec/verify.md` §4 step 5, WP-342): its causes as the walk prints
/// them, its units' kinds, and for a substitution Kiln's key kind and
/// the template.
fn key_facts(output: &Output) -> Vec<outcome::KeyFacts> {
    key_facts_of(&output.all_causes, &output.outcome_keys)
}

/// [`key_facts`] from the walk's `all_causes` and `outcome_keys`, one
/// entry each per key: every cause of a key, not only its first.
fn key_facts_of(
    all_causes: &[(Digest, Vec<slip_digest::Cause>)],
    outcome_keys: &[slip_digest::OutcomeKey],
) -> Vec<outcome::KeyFacts> {
    all_causes
        .iter()
        .zip(outcome_keys)
        .map(|((key, causes), o)| {
            debug_assert_eq!(*key, o.key, "outcome_keys follows all_causes");
            outcome::KeyFacts {
                key: *key,
                pending_defaults: o.pending_defaults.clone(),
                kinds: o.kinds.clone(),
                causes: causes.iter().map(ToString::to_string).collect(),
                subst_kind: o.subst_kind.to_owned(),
                template: o.template.clone(),
                choices: o.choices.clone(),
            }
        })
        .collect()
}

/// Step 5 of `spec/verify.md` §4 (WP-342, WP-350): whether the observer
/// is `verified-by-outcome`, over every finding of the comparison and its
/// step 2r pairs; `None` when there is no finding (the observer is
/// `verified`).
fn tier(
    findings: &[Finding],
    g: &[(GroupClass, Vec<u8>)],
    pre: &PreImage,
    pre_counters: &[Counter],
    post: &Post,
    pairs: &[ClearedNomination],
) -> Option<Result<ByOutcome, outcome::Refused>> {
    tier_of(
        findings,
        g,
        TierSide { digests: &pre.digests, keys: &pre.keys, counters: pre_counters },
        TierSide { digests: &post.digests, keys: &post.outcome_keys, counters: &post.counters },
        post.relaxed.len(),
        &post.indeterminate_attempts,
        pairs,
    )
}

/// What the tier did not waive (WP-279, [`outcome::not_waived`]), over
/// the same images as [`tier`].
fn not_waived(
    findings: &[Finding],
    g: &[(GroupClass, Vec<u8>)],
    pre: &PreImage,
    pre_counters: &[Counter],
    post: &Post,
    pairs: &[ClearedNomination],
) -> Vec<NotWaived> {
    not_waived_of(
        findings,
        g,
        TierSide { digests: &pre.digests, keys: &pre.keys, counters: pre_counters },
        TierSide { digests: &post.digests, keys: &post.outcome_keys, counters: &post.counters },
        post.relaxed.len(),
        &post.indeterminate_attempts,
        pairs,
    )
}

/// [`not_waived`] over each image's [`TierSide`], read as [`tier_of`] reads it.
fn not_waived_of(
    findings: &[Finding],
    g: &[(GroupClass, Vec<u8>)],
    pre: TierSide<'_>,
    post: TierSide<'_>,
    relaxed: usize,
    attempts: &[Digest],
    nominations: &[ClearedNomination],
) -> Vec<NotWaived> {
    let (pre_g, post_g) = (groups_in(g, pre.digests), groups_in(g, post.digests));
    let pre = outcome::Image { keys: pre.keys, groups: &pre_g, counters: pre.counters };
    let post = outcome::Image { keys: post.keys, groups: &post_g, counters: post.counters };
    outcome::not_waived_with_nominations(findings, &pre, &post, relaxed, attempts, nominations)
}

/// [`outcome::undecided`] over each image's [`TierSide`].
fn undecided<'f>(
    findings: &'f [Finding],
    g: &[(GroupClass, Vec<u8>)],
    pre: TierSide<'_>,
    post: TierSide<'_>,
    nominations: &[ClearedNomination],
    comparison: &Comparison,
) -> Option<outcome::Undecided<'f>> {
    let (pre_g, post_g) = (groups_in(g, pre.digests), groups_in(g, post.digests));
    let pre = outcome::Image { keys: pre.keys, groups: &pre_g, counters: pre.counters };
    let post = outcome::Image { keys: post.keys, groups: &post_g, counters: post.counters };
    let Comparison { sets_only, assertion_pairs, .. } = comparison;
    outcome::undecided(findings, &pre, &post, nominations, sets_only, assertion_pairs)
}

/// The groups of `digests` that are in `g` (ascending by class and file).
fn groups_in<'a>(g: &[(GroupClass, Vec<u8>)], digests: &'a Digests) -> Vec<&'a Group> {
    let in_g = |grp: &&Group| {
        g.binary_search_by(|(c, f)| (*c, f.as_slice()).cmp(&(grp.class, &grp.file))).is_ok()
    };
    digests.groups.iter().filter(in_g).collect()
}

/// One image as [`tier_of`] reads it: its digests (with the unit lists
/// of the differing groups), its key facts and its counters.
#[derive(Clone, Copy)]
struct TierSide<'a> {
    digests: &'a Digests,
    keys: &'a [outcome::KeyFacts],
    counters: &'a [Counter],
}

/// [`tier`] over each image's [`TierSide`]: R4 reads every group of `g`
/// (ascending by class and file) in each image; `relaxed` is the count of
/// relaxed pairs step 2r accepted (WP-350's R2 operand rule); `attempts`
/// the keys R4 waives as one-sided failed attempts (WP-299).
fn tier_of(
    findings: &[Finding],
    g: &[(GroupClass, Vec<u8>)],
    pre: TierSide<'_>,
    post: TierSide<'_>,
    relaxed: usize,
    attempts: &[Digest],
    nominations: &[ClearedNomination],
) -> Option<Result<ByOutcome, outcome::Refused>> {
    if findings.is_empty() {
        return None;
    }
    let (pre_g, post_g) = (groups_in(g, pre.digests), groups_in(g, post.digests));
    let pre = outcome::Image { keys: pre.keys, groups: &pre_g, counters: pre.counters };
    let post = outcome::Image { keys: post.keys, groups: &post_g, counters: post.counters };
    Some(outcome::by_outcome_with_nominations(
        findings,
        &pre,
        &post,
        relaxed,
        attempts,
        nominations,
    ))
}

/// Section 44 of the walk's dropped skipped-group finding (`spec/model.md`
/// §8, `spec/verify.md` §9.3; WP-180 fix round 4, MF-D1): the causes as the
/// walk prints them, sorted and without duplicates, and the opener.
fn pending_section(p: &slip_digest::OwnershipPending) -> slip_model::ownership::Pending {
    let mut causes: Vec<String> =
        p.causes.iter().map(|c| clip_message(&c.to_string()).to_owned()).collect();
    causes.sort();
    causes.dedup();
    let (file, line, column) = p.opener.clone().unwrap_or_default();
    let (line, column) = if line == 0 || column == 0 { (0, 0) } else { (line, column) };
    slip_model::ownership::Pending { causes, file, line, column }
}

/// Section 47 of the walk's command-line-hidden read-only skipped groups
/// (`spec/model.md` §8, `spec/verify.md` §2.1 limit (iii); WP-180 limit (iii)
/// option (c)): strictly ascending by `(file, line, column)` with sorted,
/// deduplicated, non-empty macro names clipped to `MESSAGE_MAX`.
fn cmdline_skipped_section(
    groups: &[slip_digest::CmdlineSkippedGroup],
) -> Option<Vec<slip_model::ownership::CmdlineSkipped>> {
    type SiteMap = BTreeMap<(Vec<u8>, u64, u64), (u64, std::collections::BTreeSet<String>)>;
    let mut by_site: SiteMap = BTreeMap::new();
    for g in groups {
        if g.count == 0 {
            continue;
        }
        let (line, column) = if g.line == 0 || g.column == 0 { (0, 0) } else { (g.line, g.column) };
        let entry = by_site.entry((g.file.clone(), line, column)).or_default();
        entry.0 = entry.0.saturating_add(g.count);
        for m in &g.macros {
            let clipped = clip_message(m);
            if !clipped.is_empty() {
                entry.1.insert(clipped.to_owned());
            }
        }
    }
    let out: Vec<slip_model::ownership::CmdlineSkipped> = by_site
        .into_iter()
        .filter(|(_, (count, macros))| *count > 0 && !macros.is_empty())
        .map(|((file, line, column), (count, macros))| slip_model::ownership::CmdlineSkipped {
            file,
            line,
            column,
            count,
            macros: macros.into_iter().collect(),
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// Groups the walk's `made` and `fixed` entries by `(file, through)`,
/// encodes each non-empty group as an [`OwnershipList`] blob, publishes it
/// via [`Store::publish_blob`] unless its content id is already in
/// `published`, and returns `(list_ids, counters)` (`spec/model.md` §8.9,
/// WP-150 stage 2).
///
/// The returned `list_ids` are strictly ascending (empty when there are no
/// entries). The counters (`verify.ownership.made`, `.fixed`, `.lists`,
/// `.bytes`, `.clipped`) are a deterministic function of this observer's
/// lists, never of `published`.
#[derive(Default)]
struct OwnershipGroup {
    made: Vec<MadeEntry>,
    /// Each `FixedEntry` paired with whether its display `name` was clipped
    /// to at most `MESSAGE_MAX` (4096) bytes (`verify.ownership.clipped`).
    fixed: Vec<(FixedEntry, bool)>,
}

fn publish_ownership_lists<S: BuildHasher>(
    store: &Store,
    made: &[slip_digest::Made],
    fixed: &[slip_digest::Fixed],
    published: &mut HashSet<Digest, S>,
) -> Result<(Vec<Digest>, Vec<Counter>), String> {
    let mut groups: BTreeMap<(&[u8], &[u8]), OwnershipGroup> = BTreeMap::new();
    for m in made {
        let entry =
            MadeEntry { key: m.key, post: m.post, rule: m.rule, line: m.line, column: m.column };
        groups.entry((m.file.as_slice(), &[])).or_default().made.push(entry);
    }
    for f in fixed {
        let clipped = clip_message(&f.name);
        let was_clipped = clipped.len() < f.name.len();
        let entry = FixedEntry {
            key: f.key,
            as_: match f.as_ {
                slip_digest::FixedAs::T => FixedAs::T,
                slip_digest::FixedAs::M => FixedAs::M,
                slip_digest::FixedAs::Unkeyable => FixedAs::Unkeyable,
            },
            line: f.line,
            column: f.column,
            name: clipped.to_owned(),
        };
        groups
            .entry((f.file.as_slice(), f.through.as_slice()))
            .or_default()
            .fixed
            .push((entry, was_clipped));
    }
    let mut ids: Vec<Digest> = Vec::with_capacity(groups.len());
    let mut made_total: u64 = 0;
    let mut fixed_total: u64 = 0;
    let mut unkeyable_total: u64 = 0;
    let mut bytes_total: u64 = 0;
    let mut clipped_total: u64 = 0;
    for ((file, through), OwnershipGroup { made: mut made_entries, fixed: mut fixed_entries }) in
        groups
    {
        made_entries.sort_by_key(|m| (m.key, m.post, m.rule, m.line, m.column));
        made_entries.dedup_by_key(|m| (m.key, m.post));
        fixed_entries.sort_by(|(a, _), (b, _)| {
            (a.key, a.as_, a.line, a.column, &a.name)
                .cmp(&(b.key, b.as_, b.line, b.column, &b.name))
        });
        fixed_entries.dedup_by_key(|(f, _)| (f.key, f.as_));
        clipped_total += fixed_entries.iter().filter(|(_, clipped)| *clipped).count() as u64;
        let fixed_entries: Vec<FixedEntry> = fixed_entries.into_iter().map(|(f, _)| f).collect();
        let list = OwnershipList {
            file: file.to_vec(),
            through: through.to_vec(),
            made: made_entries,
            fixed: fixed_entries,
        };
        let bytes = list.to_bytes();
        let id = content_digest(&bytes);
        if !published.contains(&id) {
            let stored = store
                .publish_blob(&bytes)
                .map_err(|e| format!("cannot publish ownership list {id}: {e}"))?;
            debug_assert_eq!(stored, id);
            published.insert(id);
        }
        made_total += list.made.len() as u64;
        fixed_total += list.fixed.len() as u64;
        unkeyable_total += list.made.iter().filter(|m| m.post.is_none()).count() as u64
            + list.fixed.iter().filter(|f| f.as_ == FixedAs::Unkeyable).count() as u64;
        bytes_total += bytes.len() as u64;
        ids.push(id);
    }
    ids.sort();
    ids.dedup();
    let counters = [
        ("verify.ownership.bytes", bytes_total),
        ("verify.ownership.clipped", clipped_total),
        ("verify.ownership.fixed", fixed_total),
        ("verify.ownership.lists", ids.len() as u64),
        ("verify.ownership.made", made_total),
        ("verify.ownership.unkeyable", unkeyable_total),
    ]
    .iter()
    .map(|&(name, value)| Counter { name: name.to_owned(), value })
    .collect();
    Ok((ids, counters))
}

/// Section 64 (`read_only_cuts`, ignorable) of an `ok` verify shard
/// (`spec/model.md` §8, `spec/verify.md` §9.3, §9.4): read-only files that cut
/// an include chain to owned code (entered directly or WP-180
/// guard-skip tainted), regardless of `cmd.directory` or `--readonly`.
fn read_only_cuts_section(
    details: &[slip_digest::CutDetail],
) -> Option<slip_model::ownership::ReadOnlyCuts> {
    use slip_model::ownership::{ReadOnlyCut, ReadOnlyCuts};
    use slip_model::transform::is_file_path;
    let mut cuts = Vec::new();
    let mut cuts_more: u64 = 0;
    for d in details {
        if !is_file_path(&d.file) {
            continue;
        }
        let has_any =
            d.entered.iter().any(|p| is_file_path(p)) || d.tainted.iter().any(|p| is_file_path(p));
        if !has_any {
            continue;
        }
        if cuts.len() >= ReadOnlyCut::CUTS_MAX {
            cuts_more = cuts_more.saturating_add(1);
            continue;
        }
        let mut entered: Vec<Vec<u8>> =
            d.entered.iter().filter(|p| is_file_path(p)).cloned().collect();
        let entered_more = entered.len().saturating_sub(ReadOnlyCut::FILES_MAX) as u64;
        entered.truncate(ReadOnlyCut::FILES_MAX);
        let mut tainted: Vec<Vec<u8>> =
            d.tainted.iter().filter(|p| is_file_path(p)).cloned().collect();
        let tainted_more = tainted.len().saturating_sub(ReadOnlyCut::FILES_MAX) as u64;
        tainted.truncate(ReadOnlyCut::FILES_MAX);
        cuts.push(ReadOnlyCut {
            file: d.file.clone(),
            entered,
            entered_more,
            tainted,
            tainted_more,
        });
    }
    (!cuts.is_empty()).then_some(ReadOnlyCuts { cuts, cuts_more })
}

/// The nine kinds, in the order of `by_kind`, with their counter word.
const KINDS: [(FindingKind, &str); FindingKind::COUNT] = [
    (FindingKind::Changed, "changed"),
    (FindingKind::Removed, "removed"),
    (FindingKind::Added, "added"),
    (FindingKind::Indeterminate, "indeterminate"),
    (FindingKind::DerivedChanged, "derived_changed"),
    (FindingKind::DerivedIndeterminate, "derived_indeterminate"),
    (FindingKind::DerivedOnlyPre, "derived_only_pre"),
    (FindingKind::DerivedOnlyPost, "derived_only_post"),
    (FindingKind::SideEffectUnplaced, "side_effect_unplaced"),
];

fn kind_index(kind: FindingKind) -> usize {
    KINDS
        .iter()
        .position(|&(k, _)| k == kind)
        .unwrap_or_else(|| unreachable!("every kind is listed"))
}

/// Guard C (§5.3): the reason of the `unverifiable` verdict when `pre`
/// and `post` cannot be compared. Both have been validated by then (the
/// pre shard by its decoder, the post digests by the walk that made
/// them), so this is reached only by a defect; it is kept, and tested
/// below, because §4.1 trusts what it checks.
fn not_comparable(pre: &Digests, post: &Digests) -> Option<String> {
    comparable(pre, post).err().map(|e| format!("digests: {e}"))
}

/// Step 5: a `CompareError` fails the job, naming the observer and its
/// main file. Both lists come from walks this job ran with detail for the
/// groups of `G`, so this too is reached only by a defect.
fn compared(
    comparison: Result<Comparison, CompareError>,
    observer: &Observer,
) -> Result<Comparison, String> {
    comparison.map_err(|e| {
        format!("{e} (observer {}, main file {})", observer.id, show_path(&observer.main.path))
    })
}

/// Step 0: the observer's shard of phase `map` and round `round`. `None`
/// if the store has none. A file that is there but is not a valid shard,
/// or is a shard of another observer, phase or round, fails the job: the
/// store was altered, and no verdict is made from it.
fn read_pre(store: &Store, job: &Job, round: u64) -> Result<Option<Pre>, String> {
    let path = store.shard_path(&job.plan, Phase::Map, round, &job.observer.id);
    let Some(bytes) = store
        .read_shard(&job.plan, Phase::Map, round, &job.observer.id)
        .map_err(|e| format!("cannot read the map shard: {e}"))?
    else {
        return Ok(None);
    };
    let invalid = |e: &dyn std::fmt::Display| {
        format!("the map shard {} is not a valid shard: {e}", path.display())
    };
    let shard = Shard::from_bytes(&bytes).map_err(|e| invalid(&e))?;
    let id = content_id(&bytes).map_err(|e| invalid(&e))?;
    if shard.observer != job.observer.id || shard.phase != Phase::Map || shard.round != round {
        return Err(format!(
            "the map shard {} is for observer {} {:?} round {}, not observer {} map round {round}",
            path.display(),
            shard.observer,
            shard.phase,
            shard.round,
            job.observer.id
        ));
    }
    let mut buffers = BTreeMap::new();
    if let Some(base) = shard.base_image {
        let (_, oid, overlay) = crate::worker::read_base_image_overlay(store, base, &mut None)?;
        let mut loaded = Loaded::new(&overlay, oid);
        loaded.index()?;
        loaded.load_all(store)?;
        for (path, bytes) in loaded.entries() {
            buffers.insert(path.to_vec(), Arc::clone(bytes));
        }
    }
    Ok(Some(Pre { buffers, shard, id }))
}

/// Guard G2: the first path, in path order, whose entry is not the same
/// (path, size and digest) in both lists or is in one only. Both lists
/// are sorted by path, as a shard's `inputs` are.
fn first_difference<'a>(left: &'a [FileRef], right: &'a [FileRef]) -> Option<&'a [u8]> {
    let (mut i, mut j) = (0, 0);
    loop {
        match (left.get(i), right.get(j)) {
            (None, None) => return None,
            (Some(x), None) => return Some(&x.path),
            (None, Some(y)) => return Some(&y.path),
            (Some(x), Some(y)) => match x.path.cmp(&y.path) {
                std::cmp::Ordering::Less => return Some(&x.path),
                std::cmp::Ordering::Greater => return Some(&y.path),
                std::cmp::Ordering::Equal if x != y => return Some(&x.path),
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                }
            },
        }
    }
}

/// Step 2's guards on what the post-image parse read and looked at, in
/// this order (§5.3): [`post_parse_guards`], then O2 (both parts), N1 and N2 of the tree
/// form (not with the identity, where every change since the map phase is
/// the edit compared). The reason of the first that fails. They run before
/// the comparison, so whatever it finds.
fn image_guards(
    params: &Params,
    observer: &Observer,
    pre: &Pre,
    post_inputs: &[FileRef],
    lookups: &Lookups,
) -> Option<String> {
    let mut resolver = params.image.resolver();
    if let Some(reason) =
        post_parse_guards(&params.image, &mut resolver, &observer.command, post_inputs, lookups)
    {
        return Some(reason);
    }
    if params.image.is_identity() {
        return None;
    }
    let pre_inputs = pre.shard.inputs.as_deref().unwrap_or_default();
    if let Some(path) = drifted(&mut resolver, post_inputs, pre_inputs) {
        return Some(format!("pre-image: {} changed since the map phase", show_path(path)));
    }
    if let Some((path, how)) = left_behind(&mut resolver, post_inputs, pre_inputs) {
        return Some(how.reason(path));
    }
    negatives_guards(&mut resolver, pre, pre_inputs)
}

/// Guards N1 then N2 (§5.3) of the pre shard; the reason of the first that
/// fails. With a resolver of no root (the overlay form) every negative
/// input and every place is checked.
fn negatives_guards(
    resolver: &mut Resolver<'_>,
    pre: &Pre,
    pre_inputs: &[FileRef],
) -> Option<String> {
    // N1: no file has appeared, outside the subject roots, where the map
    // parse looked for one and found none. Without the record, fail closed.
    let Some(negatives) = pre.shard.negatives.as_deref() else {
        return Some(
            "pre-image: the map shard has no negative inputs (run `slip parse` again)".to_owned(),
        );
    };
    if let Some(path) = negatives::appeared(resolver, negatives) {
        return Some(format!("pre-image: {} appeared since the map phase", show_path(path)));
    }
    // N2: every found lookup of the map parse leads where it led, and the
    // inputs that were one file are one file. Without the record, fail
    // closed.
    let Some(found) = pre.shard.found.as_ref() else {
        return Some(
            "pre-image: the map shard has no record of where its lookups led (run `slip parse` again)"
                .to_owned(),
        );
    };
    negatives::found_moved(resolver, found, pre_inputs)
}

/// Step 2's guards of the overlay form (§5.1 "What guards it", §5.3), over
/// step 1's last parse, in this order; the reason of the first that fails:
///
/// - G4, on the observer's command (the post command);
/// - O1, the part only the unit answers ([`Loaded::not_overlaid`]): no
///   input that is an overlay file, by path or identity, was read from the
///   file system;
/// - O1 then O2 by path (`slip_verify::guards::overlay_inputs`): an input
///   the overlay names has the overlay's post content, one it does not and
///   the pre shard lists has the content listed there;
/// - the subject's sums (WP-074): each input of the pre shard that the
///   overlay names was the overlay's `pre` (the overlay was made from the
///   files the map phase read), and each that the post-image parse does not
///   list is still on disk as listed ([`left_behind`], with no subject
///   root: every such input is checked);
/// - N1 over every negative input of the pre shard, then N2 (with no
///   subject root, every place is checked).
///
/// G1, L1 and G6 guard the tree form's rewrite and do not run; G5 has
/// nothing to check (no map pair).
fn overlay_guards(
    params: &Params,
    observer: &Observer,
    pre: &Pre,
    post_inputs: &[FileRef],
    loaded: &Loaded<'_>,
    read: &[Read],
) -> Option<String> {
    if let Some(word) = response_file(&observer.command) {
        return Some(format!(
            "post-image: the command names the response file {}, whose words slip cannot examine",
            show_path(word)
        ));
    }
    if read.len() != post_inputs.len() {
        return Some("post-image: the parse's inputs are not those read".to_owned());
    }
    if let Some(path) = loaded.not_overlaid(post_inputs, read) {
        return Some(OverlayGuard::O1(path.to_vec()).reason());
    }
    let overlay: &Overlay = loaded.overlay();
    let pre_inputs = pre.shard.inputs.as_deref().unwrap_or_default();
    match overlay_inputs(pre_inputs, post_inputs, overlay) {
        Ok(()) => {}
        // An input that is an overlay file by identity (another name of
        // it): its bytes are the overlay's, not drift (WP-074 review F3).
        Err(OverlayGuard::O2(path)) => {
            return Some(match loaded.alias_of(&path) {
                Some(entry) => format!(
                    "pre-image: {} is another name of the overlay's {}",
                    show_path(&path),
                    show_path(entry)
                ),
                None => OverlayGuard::O2(path).reason(),
            });
        }
        Err(guard) => return Some(guard.reason()),
    }
    if let Some(f) = pre_inputs.iter().find(|f| {
        overlay.find(&f.path).is_some_and(|i| {
            let o = &overlay.files[i].pre;
            (o.size, o.content) != (f.size, f.content)
        })
    }) {
        return Some(format!(
            "pre-image: the overlay was made from another {} than the map phase read",
            show_path(&f.path)
        ));
    }
    // OVLY v2 span guard (`spec/edits.md` §7.1, `spec/verify.md` §5.3, WP-188):
    // outside each file's spans, pre and post bytes must be equal gap by gap.
    if overlay.has_spans() {
        for &(path, ref post_bytes) in loaded.entries() {
            let Some(i) = overlay.find(path) else { continue };
            let file = &overlay.files[i];
            let disk;
            let pre_bytes: &[u8] = if let Some(bytes) = pre.buffers.get(path) {
                bytes
            } else if let Ok(bytes) = std::fs::read(OsStr::from_bytes(path)) {
                disk = bytes;
                &disk
            } else {
                return Some(format!("pre-image: {} changed since the map phase", show_path(path)));
            };
            if pre_bytes.len() as u64 != file.pre.size
                || content_digest(pre_bytes) != file.pre.content
            {
                if pre_inputs.iter().any(|p| p.path == path) {
                    return Some(format!(
                        "pre-image: {} changed since the map phase",
                        show_path(path)
                    ));
                }
                return Some(SPANS_MISMATCH_REASON.to_owned());
            }
            if !check_overlay_spans(pre_bytes, post_bytes, &file.spans) {
                return Some(SPANS_MISMATCH_REASON.to_owned());
            }
        }
    }
    let mut resolver = params.image.resolver();
    if let Some((path, how)) = left_behind(&mut resolver, post_inputs, pre_inputs) {
        return Some(how.reason(path));
    }
    negatives_guards(&mut resolver, pre, pre_inputs)
}

/// The guards of §5.3 that need only the post-image parse, in this order:
/// G1, L1, G4, G5, then G6 of the tree form (not with the identity). The
/// reason of the first that fails. `slip declare` and `slip units
/// --post-image` check them too (`spec/exec.md` §8.8).
pub(crate) fn post_parse_guards(
    image: &Image,
    resolver: &mut Resolver<'_>,
    command: &Command,
    post_inputs: &[FileRef],
    lookups: &Lookups,
) -> Option<String> {
    if let Some(read) = post_inputs.iter().find(|f| resolver.under_subject(&f.path)) {
        return Some(format!("post-image: read {}, a file of the subject", show_path(&read.path)));
    }
    let post = image.post_command(command);
    if let Some(reason) = resolver.looked_in_subject(&post.command.directory, lookups) {
        return Some(reason);
    }
    if let Some(word) = response_file(&post.command) {
        return Some(format!(
            "post-image: the command names the response file {}, whose words slip cannot examine",
            show_path(word)
        ));
    }
    if let Some(reason) = post.conflict {
        return Some(reason);
    }
    if let Some((name, prefix)) = mapped_line_name(&post.maps, lookups) {
        return Some(format!(
            "post-image: the #line name {name} begins with {}, which the post command maps",
            show_path(prefix)
        ));
    }
    if image.is_identity() {
        return None;
    }
    g6(resolver, &post.command.directory, post_inputs, lookups)
}

/// Guard G6 (§5.3): its three parts in order, (i) over every file read
/// before (ii), then (iii).
fn g6(
    resolver: &mut Resolver<'_>,
    directory: &[u8],
    inputs: &[FileRef],
    lookups: &Lookups,
) -> Option<String> {
    resolver
        .link_differs(directory, lookups)
        .or_else(|| inputs.iter().find_map(|f| resolver.subject_route_link(&f.path)))
        .or_else(|| resolver.leaves_elsewhere(directory, lookups))
}

/// Guard G5's second part (§5.3): the first `#line` name of the post
/// parse that a map pair of the post command applies to, with the pair's
/// post prefix. The name is the source's text, which the real post-image
/// keeps; the pair would make it another.
fn mapped_line_name<'a>(
    maps: &'a [(Vec<u8>, Vec<u8>)],
    lookups: &'a Lookups,
) -> Option<(&'a str, &'a [u8])> {
    lookups.line_names.iter().find_map(|name| {
        maps.iter()
            .find(|(post, _)| name.as_bytes().starts_with(post))
            .map(|(post, _)| (name.as_str(), post.as_slice()))
    })
}

/// Guard G4 (§5.3): the first word after `argv[0]` that Kiln's driver
/// reads as a response file (`@` and a name; `kiln_driver/src/rsp.rs`).
fn response_file(command: &Command) -> Option<&[u8]> {
    command.argv.iter().skip(1).map(Vec::as_slice).find(|w| w.len() > 1 && w[0] == b'@')
}

/// Guard O2 of the tree form (§5.3): the first entry of the post-image
/// parse's `inputs`, in path order, that is under no post root (nor, after
/// G1, under a subject root), that the pre shard's `inputs` also list, and
/// whose size or digest is not the one listed there. Both lists are sorted
/// by path.
fn drifted<'a>(
    resolver: &mut Resolver<'_>,
    post: &'a [FileRef],
    pre: &[FileRef],
) -> Option<&'a [u8]> {
    post.iter()
        .filter(|f| match pre.binary_search_by(|p| p.path.cmp(&f.path)) {
            Ok(i) => pre[i] != **f,
            Err(_) => false,
        })
        .find(|f| !resolver.under_post(&f.path))
        .map(|f| f.path.as_slice())
}

/// What became of a file the map parse read and the post-image parse did
/// not (O2's second part).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Left {
    /// No regular file is at the path now.
    Gone,
    /// The path leads, through a link made since, to this other real
    /// path: not the file the map parse read there (two inputs made one by
    /// a link, or a directory on the way replaced by a link).
    Moved(Vec<u8>),
    /// The file exists, but `slip_spelling::real_path` could not resolve its
    /// spelling on disk (e.g. an unlistable directory or ambiguous name).
    Unresolvable(String),
    /// The file there has another size or content, or cannot be read.
    Changed,
}

impl Left {
    /// The reason of the `unverifiable` verdict for the input at `path`.
    fn reason(&self, path: &[u8]) -> String {
        let path = show_path(path);
        match self {
            Left::Gone => {
                format!("pre-image: {path} is gone since the map phase (run `slip parse` again)")
            }
            Left::Moved(real) => format!(
                "pre-image: {path} now leads to {}, not the file the map parse read (run `slip parse` again)",
                show_path(real)
            ),
            Left::Unresolvable(detail) => {
                format!("pre-image: {path} cannot be resolved: {detail} (run `slip parse` again)")
            }
            Left::Changed => {
                format!("pre-image: {path} changed since the map phase (run `slip parse` again)")
            }
        }
    }
}

/// Guard O2's second part, of the tree form (§5.3): the first entry of the
/// pre shard's `inputs`, in path order, whose path the post-image parse's
/// `inputs` do not list (the same path identity as [`drifted`]: the bytes
/// of the path), that is not a file of the subject as recorded, and at
/// which there is no longer the file the map parse read: a regular file
/// whose real path is the recorded path, of the size and content digest
/// listed. Both lists are sorted by path. A file the map parse read and
/// the post parse did not is no file the comparison looks at: gone,
/// changed or reached elsewhere, the pre shard no longer describes the
/// pre-image (a header deleted, so that the search now finds another, the
/// post-image's edit compensating).
///
/// "A file of the subject as recorded": under a subject root
/// (`Resolver::under_subject`) judged on the recorded path only while that
/// path is still as recorded ([`as_recorded`]); through a link made since
/// (a directory of the dependency replaced by a link into the subject),
/// the entry is checked, not skipped.
fn left_behind<'a>(
    resolver: &mut Resolver<'_>,
    post: &[FileRef],
    pre: &'a [FileRef],
) -> Option<(&'a [u8], Left)> {
    pre.iter()
        .filter(|p| post.binary_search_by(|f| f.path.cmp(&p.path)).is_err())
        .filter(|p| !(as_recorded(&p.path) && resolver.under_subject(&p.path)))
        .find_map(|p| still_there(p).err().map(|how| (p.path.as_slice(), how)))
}

/// Whether `path`, a real path when the map parse recorded it, is still
/// one: the path, or the nearest ancestor of it that exists, is its own
/// real path now (no symbolic link has been made on the way since, and its
/// spelling on disk matches). Any error from `real_path` (including an
/// unlistable directory) returns `false`, so a subject file in an
/// unlistable directory is checked rather than skipped.
pub(crate) fn as_recorded(path: &[u8]) -> bool {
    as_recorded_with(path, slip_spelling::real_path)
}

fn as_recorded_with(
    path: &[u8],
    real_path: impl Fn(&Path) -> Result<PathBuf, slip_spelling::SpellingError>,
) -> bool {
    let mut at = Path::new(OsStr::from_bytes(path));
    loop {
        if at.symlink_metadata().is_ok() {
            return real_path(at).is_ok_and(|real| real == at);
        }
        match at.parent() {
            Some(up) => at = up,
            None => return true,
        }
    }
}

/// Whether the file the map parse read at `f.path` is still there: a
/// regular file (links followed now) whose real path is `f.path`, of `f`'s
/// size and content digest.
fn still_there(f: &FileRef) -> Result<(), Left> {
    still_there_with(f, slip_spelling::real_path)
}

fn still_there_with(
    f: &FileRef,
    real_path: impl Fn(&Path) -> Result<PathBuf, slip_spelling::SpellingError>,
) -> Result<(), Left> {
    let path = Path::new(OsStr::from_bytes(&f.path));
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => {
            match real_path(path) {
                Ok(real) if real == path => {}
                Ok(real) => return Err(Left::Moved(real.into_os_string().into_vec())),
                Err(e) if e.is_not_found() => return Err(Left::Gone),
                Err(e) => return Err(Left::Unresolvable(e.detail())),
            }
            if m.len() != f.size {
                return Err(Left::Changed);
            }
        }
        _ => return Err(Left::Gone),
    }
    match std::fs::read(path) {
        Ok(bytes) if bytes.len() as u64 == f.size && content_digest(&bytes) == f.content => Ok(()),
        _ => Err(Left::Changed),
    }
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
#[path = "../tests/common/wp504_overlay.rs"]
mod wp504_overlay;

#[cfg(test)]
mod tests {
    use slip_model::digests::{GroupClass, SCHEME, tu_digest};
    use slip_model::{Command, Language, Origin};

    use super::*;

    fn digests(scheme: u64) -> Digests {
        let groups = vec![Group {
            class: GroupClass::Tu,
            file: Vec::new(),
            count: 0,
            indeterminate: 0,
            digest: Digest([1; 32]),
            units: None,
        }];
        Digests { scheme, tu: tu_digest(&groups), groups, alt: None }
    }

    // §5.3 C: the reason is `digests: ` and `comparable`'s message, for
    // either image; none when both can be compared. Unit level: no
    // validated shard and no walk gives digests that fail it.
    #[test]
    fn c_digests_not_comparable() {
        let good = digests(SCHEME);
        assert_eq!(not_comparable(&good, &good), None);
        let other = digests(SCHEME + 1);
        let expect = |image: &str| {
            format!(
                "digests: the {image}-image digests have scheme {}; this build implements scheme {SCHEME}",
                SCHEME + 1
            )
        };
        assert_eq!(not_comparable(&other, &good), Some(expect("pre")));
        assert_eq!(not_comparable(&good, &other), Some(expect("post")));
        let mut bad_tu = digests(SCHEME);
        bad_tu.tu = Digest([9; 32]);
        assert_eq!(
            not_comparable(&good, &bad_tu).as_deref(),
            Some("digests: the post-image tu digest is not the digest of its groups")
        );
    }

    /// WP-1027 (`spec/model.md` §8.7): the name of a note is cut to what the format
    /// takes, at a character boundary. Two names with one beginning stay two notes.
    #[test]
    fn wp1027_the_name_of_a_note_is_cut_at_the_limit() {
        use slip_model::formats::MESSAGE_MAX;
        let exact = "n".repeat(MESSAGE_MAX);
        // The last character starts in front of the limit and ends behind it.
        let across = "n".repeat(MESSAGE_MAX - 1) + "\u{e9}";
        let names = [exact.clone(), format!("{exact}a"), format!("{exact}b"), across];
        let digest = |i: usize| Digest([u8::try_from(i).unwrap(); 32]);
        let unit = |(i, name): (usize, &String)| NamesUnit {
            key: digest(i),
            names: digest(9),
            file: b"/s/a.h".to_vec(),
            name: name.clone(),
        };
        let strings: Vec<_> = names.iter().enumerate().map(unit).collect();
        let note = |(i, name): (usize, &str)| NameNote {
            key: digest(i),
            file: b"/s/a.h".to_vec(),
            name: name.to_owned(),
        };
        let cut = [&*exact, &*exact, &*exact, &exact[1..]];
        let want: Vec<_> = cut.into_iter().enumerate().map(note).collect();
        let keys: Vec<_> = (0..5).map(digest).collect();
        assert!(name_notes(&strings, &keys) == want, "a name is not cut as it should be");
    }

    // §5.2 step 5: a `CompareError` fails the job, with the observer and
    // its main file; a comparison passes through.
    #[test]
    fn s5_2_compare_error_fails_the_job() {
        let command =
            Command { directory: b"/d".to_vec(), argv: vec![b"c++".to_vec()], env: Vec::new() };
        let observer = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef { path: b"/d/a\xff.cpp".to_vec(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let e = CompareError::MissingUnits {
            class: GroupClass::Declared,
            file: b"/d/h.h".to_vec(),
            post: true,
        };
        let err = compared(Err(e.clone()), &observer).unwrap_err();
        assert_eq!(err, format!("{e} (observer {}, main file /d/a\\xff.cpp)", observer.id));
        let ok = slip_verify::compare::compare_groups(
            &[],
            &[],
            &Exemptions::from_declared(&Declared::none()),
        );
        assert!(compared(ok, &observer).is_ok());
    }

    // A second path now selects another previously-read input with the
    // same bytes. Checking just the set of inputs would miss the switch.
    #[test]
    fn g3_rechecks_lookup_routes_misses_and_content() {
        let root = case_scratch::Scratch::in_test_root_or("wp483-g3", test_target_tmp)
            .unwrap()
            .canonicalized()
            .unwrap();
        let command = Command {
            directory: root.as_os_str().as_bytes().to_vec(),
            argv: vec![b"c++".to_vec()],
            env: Vec::new(),
        };
        let inputs = ["a.h", "b.h"].map(|name| {
            let path = root.join(name);
            std::fs::write(&path, b"abc").unwrap();
            FileRef {
                path: path.into_os_string().into_vec(),
                size: 3,
                content: content_digest(b"abc"),
            }
        });
        let alias = root.join("which.h");
        std::os::unix::fs::symlink("a.h", &alias).unwrap();
        let lookups = Lookups {
            found: vec![(".".into(), "which.h".into())],
            missed: vec![(".".into(), "missing.h".into())],
            ..Lookups::default()
        };
        let w = PostWitness::capture(command.clone(), &inputs, &lookups);
        let unchanged = || w.matches(&command, &inputs, None);
        assert!(unchanged());
        let mut different = command.clone();
        different.argv.push(b"-DOTHER".to_vec());
        assert!(!w.matches(&different, &inputs, None));
        std::fs::write(root.join("missing.h"), b"").unwrap();
        assert!(!unchanged());
        std::fs::remove_file(root.join("missing.h")).unwrap();
        assert!(unchanged());
        std::fs::write(root.join("b.h"), b"def").unwrap();
        assert!(!unchanged());
        std::fs::write(root.join("b.h"), b"abc").unwrap();
        assert!(unchanged());
        std::fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink("b.h", &alias).unwrap();
        assert!(!unchanged());
    }

    // §2.1 (WP-164 fix round 1): `still_there` carries non-not-found
    // `real_path` error detail in `Left::Unresolvable` (not `Gone`), and
    // `as_recorded` returns `false` on any `real_path` error.
    #[test]
    fn s2_1_real_path_error_paths() {
        let dir = case_scratch::Scratch::in_test_root_or("wp164-err", test_target_tmp).unwrap();
        let file = dir.join("x.h");
        std::fs::write(&file, b"int x;\n").unwrap();
        let f = FileRef {
            path: file.as_os_str().as_bytes().to_vec(),
            size: 7,
            content: content_digest(b"int x;\n"),
        };

        let unlistable = |p: &Path| {
            Err(slip_spelling::SpellingError::Unlistable {
                path: p.as_os_str().as_bytes().to_vec(),
                dir: dir.as_os_str().as_bytes().to_vec(),
                error: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
            })
        };
        let got = still_there_with(&f, unlistable).unwrap_err();
        assert!(matches!(got, Left::Unresolvable(_)), "{got:?}");
        let msg = got.reason(&f.path);
        assert!(msg.contains("cannot be resolved:") && msg.contains("cannot be listed"), "{msg}");
        assert!(!as_recorded_with(&f.path, unlistable));

        let missing = |p: &Path| {
            Err(slip_spelling::SpellingError::Missing {
                path: p.as_os_str().as_bytes().to_vec(),
                at: p.as_os_str().as_bytes().to_vec(),
            })
        };
        assert_eq!(still_there_with(&f, missing), Err(Left::Gone));
        assert!(!as_recorded_with(&f.path, missing));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wp465_stopped_parse_discards_provisional_evidence_at_overlay_limit() {
        use slip_kiln::diagnostics::{Diagnostic, UnitEvidence};
        let mut unit = UnitEvidence {
            openings: BTreeMap::default(),
            declared: Vec::new(),
            cut_short: true,
            diagnostics: vec![Diagnostic {
                id: String::new(),
                message: "provisional".into(),
                sites: vec![],
            }],
        };
        assert!(!retry_stopped_overlay(&mut unit, false, true));
        assert_eq!(unit.diagnostics.len(), 1);
        let mut retried = unit.clone();
        assert!(retry_stopped_overlay(&mut retried, true, false));
        assert!(!retry_stopped_overlay(&mut unit, true, true));
        assert!(unit.cut_short && unit.diagnostics.is_empty());
    }

    fn stopped_overlay(
        dir: &Path,
        store: &Store,
    ) -> (Job, Image, slip_model::overlay::OverlayFile) {
        use crate::worker::MapTask;
        use slip_exec::worker::Task;
        use slip_model::overlay::{Content, OverlayFile};

        let content =
            |bytes: &[u8]| Content { size: bytes.len() as u64, content: content_digest(bytes) };
        let file = |name: &str, pre: &[u8], post: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, pre).unwrap();
            store.publish_blob(post).unwrap();
            OverlayFile {
                path: path.into_os_string().into_vec(),
                pre: content(pre),
                post: content(post),
                spans: vec![],
            }
        };
        let main = file("a.cpp", b"int a;\n", b"#include \"new.h\"\nint a;\n");
        let header = file(
            "new.h",
            b"int x = disk_error;\n#include \"wp465_missing.h\"\n",
            b"int x = overlay_error;\n#include \"wp465_missing.h\"\n",
        );
        let command = Command {
            directory: dir.as_os_str().as_bytes().to_vec(),
            argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), main.path.clone()],
            env: vec![],
        };
        let mut job = Job {
            store: store.root().as_os_str().as_bytes().to_vec(),
            plan: Digest([1; 32]),
            phase: Phase::Map,
            round: 1,
            observer: Observer {
                id: command.observer_id(),
                command,
                language: Language::Cxx,
                main: FileRef {
                    path: main.path.clone(),
                    size: main.pre.size,
                    content: main.pre.content,
                },
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            },
            transform: None,
            post: None,
            files: None,
            base_image: None,
        };
        let pre = MapTask::new().run(&job).unwrap();
        assert_eq!(pre.outcome.status, Status::Ok);
        assert!(pre.inputs.as_ref().unwrap().iter().all(|f| f.path != header.path));
        store.publish_shard(&job.plan, Phase::Map, 1, &job.observer.id, &pre.to_bytes()).unwrap();
        job.phase = Phase::Verify;
        let overlay = Overlay {
            edits: Digest([2; 32]),
            files: vec![main, header.clone()],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        overlay.validate().unwrap();
        let id = content_id(&overlay.to_bytes()).unwrap();
        let image = Image::overlay(id, Arc::new(overlay));
        (job, image, header)
    }

    /// WP-1099, `spec/landed/exec/WP-1090.md`: a job never judges its reader with the roles of
    /// another one.
    #[test]
    fn wp1099_an_image_with_the_roles_of_another_reader_is_refused() {
        use crate::image::read_overlay_for;
        use slip_exec::store::Object;
        use slip_model::overlay::{Obligation, OverlaySpan, SpellingRole};

        let (dir, store) = test_store("wp1099-roles");
        let dir = dir.canonicalized().unwrap();
        let (job, image, _) = stopped_overlay(&dir, &store);
        let (own, other) = (job.observer.id, Digest([7; 32]));
        let mut overlay = image.overlay_of().unwrap().1.clone();
        // The name in `new.h`, `disk_error` before the edit, which both readers read.
        let span = OverlaySpan { pre_lo: 8, pre_hi: 18, post_lo: 8, post_hi: 21 };
        overlay.files[1].spans = vec![span];
        overlay.spellings = vec![Obligation { file: 1, lo: 8, hi: 21, key: Digest([3; 32]) }];
        let role = |observer| SpellingRole {
            spelling: 0,
            observer,
            role: 1,
            pre_lo: span.pre_lo,
            pre_hi: span.pre_hi,
            candidate_only: false,
        };
        overlay.spelling_roles = vec![role(own), role(other)];
        overlay.spelling_roles.sort_unstable_by_key(|row| row.observer);
        overlay.validate().unwrap();
        let id = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
        let declared_id = store.publish_declared(&Declared::none().to_bytes()).unwrap();
        let verified = |reader| {
            let params = Params {
                closed_world: false,
                skipped_includes: SkippedIncludes::default(),
                pre: 1,
                declared: Declared::none(),
                declared_id,
                image: read_overlay_for(&store, &id, reader).unwrap(),
                moved: None,
                rename_request: false,
                outcome_digest: false,
                spelling_query: SpellingQuery::Off,
                evidence: None,
                symbols: None,
                limit: 64,
                locate: 16,
            };
            verify(&store, &job, &params).map(|shard| shard.observer)
        };
        let why = format!("the image has the roles of another reader than {own}");
        assert_eq!(verified(other), Err(why));
        assert_eq!(verified(own), Ok(own));
    }

    // WP-465, spec/verify.md §5.1. The edit introduces an include, so the
    // first parse sees the header on disk. Both versions stop the parser
    // after a diagnostic with a written site, but only the overlay's sites
    // can be used for blame.
    #[test]
    fn wp465_stopped_overlay_at_loading_limit_discards_only_provisional_sites() {
        use slip_kiln::diagnostics::{Capture, UnitEvidence};

        let (dir, store) = test_store("wp465-loading-limit");
        let dir = dir.canonicalized().unwrap();
        let (job, image, header) = stopped_overlay(&dir, &store);
        let declared_id = store.publish_declared(&Declared::none().to_bytes()).unwrap();
        for (limit, expected) in [(1, header.pre), (2, header.post)] {
            let params = Params {
                closed_world: false,
                skipped_includes: SkippedIncludes::default(),
                pre: 1,
                declared: Declared::none(),
                declared_id,
                image: image.clone().with_loading_limit(limit),
                moved: None,
                rename_request: false,
                outcome_digest: false,
                spelling_query: SpellingQuery::Off,
                evidence: None,
                symbols: None,
                limit: 64,
                locate: 16,
            };
            let mut capture = Capture::Ladder(UnitEvidence::default());
            let shard = verify_caching_diagnostics(
                &store,
                &job,
                &params,
                &crate::verify_sites::Sites::default(),
                &mut HashSet::new(),
                Some(&mut capture),
                None,
                None,
            )
            .unwrap();
            assert_eq!(shard.outcome.status, Status::Diagnosed);
            assert_eq!(shard.outcome.errors, 2);
            let input = shard.inputs.unwrap().into_iter().find(|f| f.path == header.path).unwrap();
            assert_eq!(input.content, expected.content);
            let Capture::Ladder(unit) = capture else { unreachable!() };
            assert!(unit.cut_short);
            if limit == 1 {
                assert!(unit.diagnostics.is_empty(), "provisional sites escaped: {unit:?}");
            } else {
                assert_eq!(unit.diagnostics.len(), 2);
                assert!(unit.diagnostics[0].sites.iter().any(|s| s.file == input && s.lo == 8));
            }
        }
    }

    fn test_target_tmp() -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        exe.parent().and_then(Path::parent).and_then(Path::parent).unwrap().join("tmp")
    }

    fn test_store(label: &str) -> (case_scratch::Scratch, Store) {
        let dir =
            case_scratch::Scratch::in_test_root_or(&format!("wp150-{label}"), test_target_tmp)
                .unwrap();
        let store = Store::open(&dir.join("store"), slip_exec::store::Access::Shared).unwrap();
        (dir, store)
    }

    #[test]
    fn wp504_diagnosed_overlay_never_enters_the_digest() {
        let (dir, store) = test_store("wp504-overlay");
        let path = dir.join("r.cpp");
        let pre = "struct C { int x,y; C() : x(1), y(2) {} };";
        let post = "struct C { int x,y; C() : x(1), missing(2) {} };";
        std::fs::write(&path, pre).unwrap();
        let (id, overlay) = wp504_overlay::publish(&store, &path, pre, post);
        let file = &overlay.files[0];
        let command = Command {
            directory: dir.as_os_str().as_bytes().to_vec(),
            argv: vec![b"c++".to_vec(), b"-std=c++17".to_vec(), file.path.clone()],
            env: vec![],
        };
        let observer = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: file.path.clone(),
                size: file.pre.size,
                content: file.pre.content,
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let declared = Declared::none();
        let params = Params {
            closed_world: false,
            skipped_includes: SkippedIncludes::default(),
            pre: 0,
            declared_id: content_id(&declared.to_bytes()).unwrap(),
            declared,
            image: Image::overlay(id, overlay.into()),
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: SpellingQuery::Off,
            evidence: None,
            symbols: None,
            limit: 1,
            locate: 1,
        };
        let walk = VerifyWalk {
            sides: None,
            ladders: false,
            store: &store,
            params: &params,
            observer: &observer,
            pre: None,
            active_openings: &[],
            declared_sites: &crate::verify_sites::Sites::default(),
            work: &mut slip_model::VerifyWork::default(),
        };
        let (shard, judged) = step_1(&store, walk, 0, Detail::None, None, None, None).unwrap();
        assert_eq!(shard.binding.unwrap().overlay, Some(id));
        assert_eq!(shard.outcome.status, Status::Diagnosed);
        assert_eq!(shard.outcome.errors, 1);
        assert!(judged.is_none());
    }

    /// `acme::put` drops out of the call that `can<K>` asks for, a row that
    /// differs. A local class of a lambda has the undecided ones.
    const DEP: &str = "#pragma once
struct X { explicit constexpr X() {} };
struct Y { };
struct B { };
constexpr int k(Y, const B &) { return 7; }
namespace other { struct Os { }; template <class T> int put(Os, const T &) { return 7; } }
namespace legacy { }
namespace acme {
constexpr int other(X, const B &) { return 9; }
struct Out { };
template <class T, class = decltype(T() + 1)> int put(Out, T) { return 3; }
}
";
    const MAIN: &str = "#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; struct E : B { int v; }; }
template <class T, class = void> struct can { static constexpr int v = 5; };
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; };
int use() { return can<legacy::K>::v; }
template <class T> T &&dv();
template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>
constexpr int ask(L, int) { return 7; }
template <class F, class A, class L> constexpr int ask(L, long) { return 50; }
constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };
int main() { char a[([] { struct L { }; return ask<decltype(t), legacy::E, L>(L{}, 0); }())]; return sizeof a; }
";

    /// The two trees of [`DEP`] and [`MAIN`] below `dir`: as written, and moved.
    fn source_and_image(dir: &Path) -> [PathBuf; 2] {
        let [subject, image] = ["s", "image"].map(|name| dir.join(name));
        for (tree, main) in [
            (&subject, MAIN.to_owned()),
            (
                &image,
                MAIN.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ] {
            std::fs::create_dir_all(tree.join("dep")).unwrap();
            std::fs::write(tree.join("dep/t.h"), DEP).unwrap();
            std::fs::write(tree.join("m.cpp"), main).unwrap();
        }
        [subject, image]
    }

    /// The verify job of the C++20 unit `main` below `subject`, of which the sources of
    /// `dep` are read only and `legacy` moves to `acme`. Its map shard is in `store`.
    fn mapped_job(store: &Store, subject: &Path, main: &str) -> (Job, Declared) {
        use crate::worker::MapTask;
        use slip_exec::worker::Task;
        use slip_model::keys::{KeyKind, Name, Parent, Rule};
        use slip_model::transform::Ownership;

        let bytes = |path: &Path| path.as_os_str().as_bytes().to_vec();
        let path = bytes(&subject.join(main));
        let command = Command {
            directory: bytes(subject),
            argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
            env: vec![],
        };
        let observer = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef { path, size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let files =
            Ownership { owned: vec![bytes(subject)], readonly: vec![bytes(&subject.join("dep"))] };
        let root = |name: &str| Name::Identifier(name.as_bytes().to_vec());
        let rule = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: root("acme"),
            disc: None,
            to_parent: Parent::Root,
            to_name: root("legacy"),
        };
        let declared =
            Declared::new(vec![rule], vec![], vec![], vec![]).unwrap().with_files(Some(files));
        let mut job = Job {
            store: bytes(store.root()),
            plan: Digest([1; 32]),
            phase: Phase::Map,
            round: 0,
            observer,
            transform: None,
            post: None,
            files: None,
            base_image: None,
        };
        let pre = MapTask::new().run(&job).unwrap();
        assert_eq!(pre.outcome.status, Status::Ok, "{:?}", pre.outcome);
        store.publish_shard(&job.plan, Phase::Map, 0, &job.observer.id, &pre.to_bytes()).unwrap();
        job.phase = Phase::Verify;
        (job, declared)
    }

    /// A reader with equal undecided rows and one that differs. Only when the
    /// job has placed the latter does it offer the reader to the comparison of
    /// the compiled code: without the section nothing says that a row differs,
    /// and the equal ones alone would let the comparison accept the reader.
    #[test]
    fn rows_that_differ_without_places_offer_no_reader() {
        use slip_kiln::diagnostics::{Capture, UnitEvidence};

        let (dir, store) = test_store("no-places");
        let dir = dir.canonicalized().unwrap();
        let bytes = |path: &Path| path.as_os_str().as_bytes().to_vec();
        let [subject, image] = source_and_image(&dir);
        let (job, declared) = mapped_job(&store, &subject, "m.cpp");
        let map = crate::image::RootMap { subject: bytes(&subject), post: bytes(&image) };
        let judged = |locate| {
            let params = Params {
                closed_world: true,
                skipped_includes: SkippedIncludes::default(),
                pre: 0,
                declared_id: content_id(&declared.to_bytes()).unwrap(),
                declared: declared.clone(),
                image: Image::new(vec![map.clone()]).unwrap(),
                moved: None,
                rename_request: false,
                outcome_digest: false,
                spelling_query: SpellingQuery::Off,
                evidence: None,
                symbols: None,
                limit: 64,
                locate,
            };
            let mut capture = Capture::Ladder(UnitEvidence::default());
            let sites = crate::verify_sites::Sites::default();
            let seen = &mut HashSet::new();
            verify_caching_diagnostics(
                &store,
                &job,
                &params,
                &sites,
                seen,
                Some(&mut capture),
                None,
                None,
            )
            .unwrap()
        };
        let equal =
            |shard: &Shard| counter_of(&shard.counters, slip_verify::run::EQUAL_UNDECIDED_COUNTER);
        let placed = judged(16);
        assert!(placed.differing_rows.is_some_and(|rows| !rows.is_empty()), "{:?}", placed.verdict);
        let judged_again = judged(16);
        assert!(equal(&judged_again).is_some_and(|n| n > 0));
        // WP-937: the row that differs is the bindings of the deduction of `acme::put`.
        // Its match only tried another candidate, and the relaxed digest leaves that out.
        let found = counter_of(&judged_again.counters, slip_verify::run::FOUND_DIFFERS_COUNTER);
        assert_eq!(found, Some(0), "{:?}", judged_again.differing_rows);
        // The job names no finding, so it places no row.
        let unplaced = judged(0);
        assert_eq!(unplaced.differing_rows, None);
        assert_eq!(equal(&unplaced), None);
    }

    /// The shard of a reader that has a namespace nomination, `pre` in the source and
    /// `post` in the image, and beside it a key that both leave undecided. The image is
    /// that of a move: the namespace has a part that keeps the old name.
    fn beside_an_undecided_key(label: &str, pre: &str, post: &str) -> Shard {
        let (dir, store) = test_store(&format!("wp1081-{label}"));
        let subject = dir.canonicalized().unwrap().join("s");
        std::fs::create_dir_all(subject.join("dep")).unwrap();
        let dep = "namespace legacy { int stay(); }\nnamespace acme { struct Dep {}; }\n\
                   namespace third { int other(); }\n";
        std::fs::write(subject.join("dep/t.h"), dep).unwrap();
        let text = |root: &str, nomination: &str| {
            format!(
                "#include \"dep/t.h\"\nnamespace {root} {{ class Widget {{}}; }}\n{nomination}\n\
                 template <class T> concept HasElement = requires {{ typename T::element_type; }};\n\
                 static_assert(!HasElement<{root}::Widget>);\n"
            )
        };
        let path = subject.join("m.cpp");
        let (pre, post) = (text("legacy", pre), text("acme", post));
        std::fs::write(&path, &pre).unwrap();
        let (job, declared) = mapped_job(&store, &subject, "m.cpp");
        let (id, overlay) = wp504_overlay::publish(&store, &path, &pre, &post);
        let params = Params {
            closed_world: true,
            skipped_includes: SkippedIncludes::default(),
            pre: 0,
            declared_id: content_id(&declared.to_bytes()).unwrap(),
            declared,
            image: Image::overlay(id, overlay.into()),
            moved: None,
            rename_request: true,
            outcome_digest: false,
            spelling_query: SpellingQuery::Off,
            evidence: None,
            symbols: None,
            limit: 64,
            locate: 16,
        };
        verify_caching(&store, &job, &params, &mut HashSet::new()).unwrap()
    }

    /// Asserts that the findings of `shard` are one undecided key beside `others`,
    /// which the tier accepts, and that both parts are counted.
    fn joined_beside(shard: &Shard, others: &[FindingKind]) {
        let verdict = shard.verdict.as_ref().unwrap();
        let facts = shard.fresh_name.as_ref().unwrap_or_else(|| panic!("{verdict:?}"));
        assert!(facts.others.is_held(), "{:?} {verdict:?}", facts.others);
        assert_eq!((facts.keys, facts.beside), (1, others.len() as u64), "{verdict:?}");
        let kinds: Vec<_> = verdict.findings.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [others, &[FindingKind::DerivedIndeterminate]].concat());
        let equal = counter_of(&shard.counters, slip_verify::run::EQUAL_UNDECIDED_COUNTER);
        assert_eq!(equal, Some(1), "{:?}", shard.counters);
    }

    /// `spec/landed/verify/WP-1066.md` §2, in a whole job: the tier gets the cleared pair
    /// of a using-directive with the other findings, and the split counts both.
    #[test]
    fn wp1081_a_cleared_directive_beside_an_undecided_key() {
        let using = "using namespace legacy;";
        let shard = beside_an_undecided_key("directive", using, using);
        joined_beside(&shard, &[FindingKind::Removed, FindingKind::Added]);
    }

    /// The same of an alias, which is one finding.
    #[test]
    fn wp1081_a_cleared_alias_beside_an_undecided_key() {
        let (pre, post) = ("namespace la = legacy;", "namespace la = acme;");
        let shard = beside_an_undecided_key("alias", pre, post);
        joined_beside(&shard, &[FindingKind::Changed]);
    }

    /// An alias that names another namespace in the image is not cleared: the reader is
    /// refused, and for the alias.
    #[test]
    fn wp1081_an_alias_that_differs_beside_an_undecided_key_is_refused() {
        let (pre, post) = ("namespace la = legacy;", "namespace la = third;");
        let shard = beside_an_undecided_key("alias-differs", pre, post);
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        let facts = shard.fresh_name.as_ref().unwrap();
        assert_eq!((facts.keys, facts.beside), (0, 0));
        let why = "the tier does not accept it: R1: a finding of kind Changed";
        assert_eq!((facts.others.why.as_str(), facts.others.name.as_str()), (why, "la"));
        let equal = counter_of(&shard.counters, slip_verify::run::EQUAL_UNDECIDED_COUNTER);
        assert_eq!(equal, None, "{:?}", shard.counters);
    }

    fn counter_of(counters: &[Counter], name: &str) -> Option<u64> {
        counters.iter().find(|c| c.name == name).map(|c| c.value)
    }

    // WP-150 stage 2 fix round 1 (SF1 #6, #7):
    // - Writer dedup preserves both `T` and `M` fixed entries for the same key.
    // - Writer dedup preserves multiple `made` entries with the same key and
    //   distinct `post` values (including `None` vs `Some`).
    #[test]
    fn wp150_stage2_publish_dedup() {
        let (dir, store) = test_store("dedup");
        let mut published = HashSet::new();
        let key = Digest([0x42; 32]);
        let dummy_entity = slip_digest::DeclId::new(1);
        let made_entry = |rule, post, line| slip_digest::Made {
            key,
            rule,
            post,
            file: b"/s/a.h".to_vec(),
            line,
            column: 1,
            name: "a".to_owned(),
            entity: dummy_entity,
        };
        let fixed_entry = |as_, line, name: &str| slip_digest::Fixed {
            key,
            as_,
            file: b"/s/a.h".to_vec(),
            line,
            column: 1,
            name: name.to_owned(),
            through: Vec::new(),
            moved: None,
            entity: dummy_entity,
        };
        let made = vec![
            made_entry(0, None, 1),
            made_entry(1, Some(Digest([0x10; 32])), 2),
            made_entry(2, Some(Digest([0x10; 32])), 3),
            made_entry(1, Some(Digest([0x20; 32])), 4),
        ];
        let fixed = vec![
            fixed_entry(slip_digest::FixedAs::T, 10, "old::f(int)"),
            fixed_entry(slip_digest::FixedAs::T, 11, "dup"),
            fixed_entry(slip_digest::FixedAs::M, 12, "old::f(int)"),
            fixed_entry(slip_digest::FixedAs::Unkeyable, 13, "old::f(int)"),
        ];

        let (ids, counters) =
            publish_ownership_lists(&store, &made, &fixed, &mut published).unwrap();
        assert_eq!(ids.len(), 1);
        let bytes = store.read_blob(&ids[0]).unwrap().unwrap();
        let list = OwnershipList::from_bytes(&bytes).unwrap();
        assert_eq!(list.made.len(), 3, "all three distinct (key, post) made entries kept");
        assert_eq!(
            list.made.iter().map(|m| m.post).collect::<Vec<_>>(),
            vec![None, Some(Digest([0x10; 32])), Some(Digest([0x20; 32]))]
        );
        assert_eq!(
            list.fixed.len(),
            3,
            "T, M, and Unkeyable fixed entries for the same key are all kept"
        );
        assert_eq!(list.fixed[0].as_, FixedAs::T);
        assert_eq!(list.fixed[1].as_, FixedAs::M);
        assert_eq!(list.fixed[2].as_, FixedAs::Unkeyable);
        assert_eq!(counter_of(&counters, "verify.ownership.made"), Some(3));
        assert_eq!(counter_of(&counters, "verify.ownership.fixed"), Some(3));
        assert_eq!(counter_of(&counters, "verify.ownership.lists"), Some(1));
        assert_eq!(counter_of(&counters, "verify.ownership.bytes"), Some(bytes.len() as u64));
        assert_eq!(counter_of(&counters, "verify.ownership.clipped"), Some(0));
        assert_eq!(counter_of(&counters, "verify.ownership.unkeyable"), Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `spec/landed/migrate/WP-1152.md` §2: an entity with a key of `existing` is `made` where the
    /// reader's comparison has its old key as `removed` and its new one as `added`, and only there.
    #[test]
    fn wp1152_what_comes_to_an_existing_key_is_made_there() {
        let (was, now, other) = (Digest([1; 32]), Digest([2; 32]), Digest([3; 32]));
        let (removed, added) = ((FindingKind::Removed, was), (FindingKind::Added, now));
        let listed = |moved, one_sided: &[(FindingKind, Digest)]| {
            let entry = slip_digest::Fixed {
                key: now,
                as_: slip_digest::FixedAs::M,
                file: b"/s/m.cpp".to_vec(),
                line: 2,
                column: 29,
                name: "acme::k()".to_owned(),
                through: Vec::new(),
                moved,
                entity: slip_digest::DeclId::new(1),
            };
            let (mut made, mut fixed) = (Vec::new(), vec![entry]);
            moved_onto_existing(&one_sided.iter().copied().collect(), &mut made, &mut fixed);
            assert_eq!(made.len() + fixed.len(), 1);
            made.pop()
        };
        let made = listed(Some((was, 4)), &[removed, added]).unwrap();
        assert_eq!((made.key, made.post, made.rule), (was, Some(now), 4));
        assert_eq!((&*made.file, made.line, made.column), (&b"/s/m.cpp"[..], 2, 29));
        // It was there before, or the reader had both, or something else went or came.
        for one_sided in [
            &[][..],
            &[removed],
            &[added],
            &[removed, (FindingKind::Added, other)],
            &[(FindingKind::Removed, other), added],
            &[(FindingKind::Changed, was), (FindingKind::Changed, now)],
        ] {
            assert_eq!(listed(Some((was, 4)), one_sided), None, "{one_sided:?}");
        }
        // An entity of a file that is not owned.
        assert_eq!(listed(None, &[removed, added]), None);
    }

    // WP-150 stage 2 fix round 1 (SF1 #11; SF2): exact 4096-byte `Fixed.name`
    // is not clipped (`verify.ownership.clipped == 0`); names > 4096 bytes
    // (including multi-byte UTF-8 straddling byte 4096) are clipped cleanly at
    // a UTF-8 char boundary and counted in `verify.ownership.clipped`.
    #[test]
    fn wp150_stage2_publish_name_clipping() {
        use slip_model::formats::MESSAGE_MAX;

        let (dir, store) = test_store("clip");
        let mut published = HashSet::new();
        let entry = |k, as_, line, name: String| slip_digest::Fixed {
            key: Digest([k; 32]),
            as_,
            file: b"/s/clip.h".to_vec(),
            line,
            column: 1,
            name,
            through: Vec::new(),
            moved: None,
            entity: slip_digest::DeclId::new(1),
        };

        let exact_4096 = "a".repeat(MESSAGE_MAX);
        let (exact_ids, exact_counters) = publish_ownership_lists(
            &store,
            &[],
            &[entry(0x01, slip_digest::FixedAs::T, 1, exact_4096.clone())],
            &mut published,
        )
        .unwrap();
        let exact_list =
            OwnershipList::from_bytes(&store.read_blob(&exact_ids[0]).unwrap().unwrap()).unwrap();
        assert_eq!(exact_list.fixed[0].name, exact_4096, "exact 4096-byte name must not clip");
        assert_eq!(counter_of(&exact_counters, "verify.ownership.clipped"), Some(0));

        let over_ascii = "b".repeat(MESSAGE_MAX + 1);
        let mut over_utf8 = "x".repeat(MESSAGE_MAX - 1);
        over_utf8.push('é');
        assert_eq!(over_utf8.len(), MESSAGE_MAX + 1);

        let clip_fixed = vec![
            entry(0x01, slip_digest::FixedAs::T, 1, exact_4096.clone()),
            entry(0x02, slip_digest::FixedAs::T, 2, over_ascii),
            entry(0x03, slip_digest::FixedAs::M, 3, over_utf8),
        ];
        let (clip_ids, clip_counters) =
            publish_ownership_lists(&store, &[], &clip_fixed, &mut published).unwrap();
        let clip_list =
            OwnershipList::from_bytes(&store.read_blob(&clip_ids[0]).unwrap().unwrap()).unwrap();
        assert_eq!(clip_list.fixed[0].name, exact_4096);
        assert_eq!(clip_list.fixed[1].name, "b".repeat(MESSAGE_MAX));
        assert_eq!(clip_list.fixed[2].name, "x".repeat(MESSAGE_MAX - 1));
        assert_eq!(counter_of(&clip_counters, "verify.ownership.fixed"), Some(3));
        assert_eq!(counter_of(&clip_counters, "verify.ownership.clipped"), Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // WP-150 stage 2 fix round 1 (SF1 #8): a failed `publish_blob` must NOT
    // insert the blob id into `published`, so a retry after the failure clears
    // actually writes the blob to disk. Uses a regular-file collision at
    // `<store>/blobs` so `publish_blob` fails reliably even when running as root.
    #[test]
    fn wp150_stage2_failed_publish_blob_does_not_cache() {
        let (dir, store) = test_store("fail-publish");
        let blobs_entry = store.root().join("blobs");
        std::fs::write(&blobs_entry, b"not a directory").unwrap();

        let fixed = vec![slip_digest::Fixed {
            key: Digest([0x55; 32]),
            as_: slip_digest::FixedAs::T,
            file: b"/s/d.h".to_vec(),
            line: 1,
            column: 1,
            name: "old::hook(int)".to_owned(),
            through: Vec::new(),
            moved: None,
            entity: slip_digest::DeclId::new(1),
        }];
        let mut published = HashSet::new();
        let err = publish_ownership_lists(&store, &[], &fixed, &mut published).unwrap_err();
        assert!(err.contains("cannot publish ownership list"), "{err}");
        assert!(published.is_empty(), "failed publish_blob must not record id in cache");

        // Restore `blobs/` and retry with the same `published` set: must now publish.
        std::fs::remove_file(&blobs_entry).unwrap();
        let (ids, _) = publish_ownership_lists(&store, &[], &fixed, &mut published).unwrap();
        assert_eq!(ids.len(), 1);
        assert!(published.contains(&ids[0]));
        assert!(store.blob_path(&ids[0]).exists(), "retry must publish blob to disk");
        assert!(store.read_blob(&ids[0]).unwrap().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------------------------------------------------------------------
    // WP-342: the tier as the job wires it (`spec/verify.md` §4 step 5):
    // every cause of `all_causes` reaches R3, every group of G reaches R4,
    // and section 49 goes out only beside a mismatch of its keys.

    mod tier {
        use slip_digest::{Cause, OutcomeKey};
        use slip_model::digests::{Group, GroupClass, SCHEME, Unit, tu_digest};
        use slip_model::keys::KeyKind;
        use slip_model::verdict::{
            Finding, FindingCause, FindingKind, NotWaived, Verdict, VerdictKind,
        };
        use slip_model::{Counter, Digest};
        use slip_verify::outcome::{self, Refused};

        use super::super::{
            TierSide, causes_section, finding_causes, key_facts_of, not_waived_of, tier_counters,
            tier_of,
        };

        const UNACC: Cause = Cause::Unaccounted("substitution/unaccounted");
        const DIVERGED: Cause = Cause::Unaccounted("substitution/diverged");
        const OUTCOME: Cause = Cause::Unaccounted("substitution/outcome");

        fn d(b: u8) -> Digest {
            Digest([b; 32])
        }

        fn finding(key: u8) -> Finding {
            Finding {
                kind: FindingKind::DerivedIndeterminate,
                key: Some(d(key)),
                file: b"/s/a.h".to_vec(),
                pre: Some(d(200)),
                post: Some(d(200)),
                name: String::new(),
                location: None,
            }
        }

        #[test]
        fn wp492_only_one_candidate_with_an_exact_post_answer_matches() {
            use super::super::{Directives, cleared_nominations};
            use slip_digest::{DirectiveOccurrence, NominationWitnesses as Witness};
            use slip_model::verdict::DirectiveSite;
            let site = DirectiveSite { file: b"/s/a.h".to_vec(), line: 1, column: 1 };
            let same = Some(vec![DirectiveOccurrence { whole: d(1), moved_parent: false, site }]);
            let pre = Directives::from([(d(1), same.clone())]);
            let post = Directives::from([(d(2), same.clone()), (d(3), same)]);
            let findings = [
                Finding { kind: FindingKind::Removed, ..finding(1) },
                Finding { kind: FindingKind::Added, ..finding(2) },
                Finding { kind: FindingKind::Added, ..finding(3) },
            ];
            let pair =
                |answers: &[_]| cleared_nominations(&findings[..2], &pre, &post, answers).clear;
            assert_eq!(pair(&[(d(2), Witness::Clear)]).len(), 1);
            assert!(pair(&[]).is_empty());
            assert!(pair(&[(d(1), Witness::Clear)]).is_empty());
            assert!(pair(&[(d(2), Witness::Unknown(vec![]))]).is_empty());
            assert!(pair(&[(d(1), Witness::Clear), (d(2), Witness::Witnessed(1))]).is_empty());
            let both = [(d(2), Witness::Clear), (d(3), Witness::Clear)];
            assert!(cleared_nominations(&findings, &pre, &post, &both).clear.is_empty());
        }

        /// [`super::super::fresh_keys`] where the tier refuses every other finding.
        fn keys_of(
            findings: &[Finding],
            open: &outcome::Undecided<'_>,
            pre: &[outcome::KeyFacts],
            post: &[outcome::KeyFacts],
        ) -> u64 {
            let refuses = |_: &[Finding], _: &[_], _: &[_]| Some(Err(Refused::NoKey));
            super::super::fresh_keys(findings, Some(open), (pre, post), &[], true, refuses).keys
        }

        /// Section 71's `keys`: the findings, when each is a key that is
        /// undecided and equal for substitutions alone, or the tier accepts
        /// the others; else 0.
        #[test]
        fn wp948_keys_count_only_a_reader_that_substitutions_alone_refuse() {
            let keys = |causes: &[Cause]| {
                let (all, outcome_keys) = walk(3, causes);
                key_facts_of(&all, &outcome_keys)
            };
            let (alone, mixed) = (keys(&[UNACC, OUTCOME]), keys(&[UNACC, Cause::UndeclaredLocal]));
            let all = [finding(1), finding(2), finding(3)];
            let open = |equal| outcome::Undecided { equal, differing: vec![] };
            assert_eq!(keys_of(&all, &open(3), &alone, &alone), 3);
            // A finding of unequal digests beside the equal ones.
            let differs = Finding { post: Some(d(201)), ..finding(3) };
            let some = [finding(1), finding(2), differs.clone()];
            let listed = outcome::Undecided { equal: 2, differing: vec![&differs] };
            assert_eq!(keys_of(&some, &listed, &alone, &alone), 0);
            // Each guard by itself.
            assert_eq!(keys_of(&some, &open(3), &alone, &alone), 0, "the digests");
            assert_eq!(keys_of(&all, &open(2), &alone, &alone), 0, "the count");
            let listed = outcome::Undecided { equal: 3, differing: vec![&differs] };
            assert_eq!(keys_of(&all, &listed, &alone, &alone), 0, "the list");
            // Another cause, in either image or in both.
            for (pre, post) in [(&mixed, &alone), (&alone, &mixed), (&mixed, &mixed)] {
                assert_eq!(keys_of(&all, &open(3), pre, post), 0, "the causes");
            }
            // A kind of finding that has no cause, a key without a record,
            // and one without a cause.
            let added = Finding { kind: FindingKind::Added, ..finding(3) };
            let some = [finding(1), finding(2), added];
            assert_eq!(keys_of(&some, &open(3), &alone, &alone), 0, "the kind");
            assert_eq!(keys_of(&all, &open(3), &alone[..2], &alone), 0);
            assert_eq!(keys_of(&all, &open(3), &alone, &alone[..2]), 0);
            assert_eq!(keys_of(&all, &open(3), &keys(&[]), &keys(&[])), 0);
        }

        /// `spec/landed/verify/WP-1066.md` §2: the join of the two
        /// acceptances, with each part empty, both there, and a key that differs.
        #[test]
        fn wp1066_the_join_of_the_keys_and_of_what_the_tier_accepts() {
            use super::super::{FreshKeys, fresh_keys};
            use slip_model::fresh_name::{FreshCondition, FreshState};
            use slip_model::verdict::ByOutcome;
            let (all, outcome_keys) = walk(3, &[UNACC, OUTCOME]);
            let mut facts = key_facts_of(&all, &outcome_keys);
            // The third key is the tier's: a cause of another class.
            facts[2].causes = vec!["unaccounted ParamData/flags-default-arg-pending".to_owned()];
            let other = finding(3);
            let both = [finding(1), other.clone(), finding(2)];
            let open = |equal| outcome::Undecided { equal, differing: vec![] };
            let accepts = |findings: &[Finding]| {
                Some(Ok(ByOutcome {
                    keys: findings.len() as u64,
                    waived: vec![],
                    templates: vec![],
                    templates_more: 0,
                    nominations: vec![],
                }))
            };
            let never = |_: &[Finding], _: &[_], _: &[_]| -> Option<Result<ByOutcome, Refused>> {
                panic!("the tier is asked about no finding")
            };
            let images = (&facts[..], &facts[..]);
            let decided = |keys, beside| FreshKeys { keys, beside, ..FreshKeys::none() };
            let stopped = |why: &str, stop: Option<&Finding>| FreshKeys {
                others: FreshCondition::bare(FreshState::Fails, why, ""),
                stop: stop.cloned(),
                ..FreshKeys::none()
            };

            // Both: the tier has the others, and the facts without the keys'.
            let asked = |findings: &[Finding], pre: &[outcome::KeyFacts], post: &[_]| {
                assert_eq!(findings, std::slice::from_ref(&other));
                assert_eq!((pre, post), (&facts[2..], &facts[2..]));
                accepts(findings)
            };
            let got = fresh_keys(&both, Some(&open(3)), images, &[], true, asked);
            assert_eq!(got, decided(2, 1));
            // Only keys, and only others: nobody asks the tier.
            let keys = [finding(1), finding(2)];
            let two = (&facts[..2], &facts[..2]);
            assert_eq!(fresh_keys(&keys, Some(&open(2)), two, &[], true, never), decided(2, 0));
            let one = std::slice::from_ref(&other);
            assert_eq!(
                fresh_keys(one, Some(&open(1)), images, &[], true, never),
                FreshKeys::none()
            );

            // The tier refuses one of the others: it is named, with the rule.
            let refuses = |_: &[Finding], _: &[_], _: &[_]| Some(Err(Refused::Units { key: d(3) }));
            let got = fresh_keys(&both, Some(&open(3)), images, &[], true, refuses);
            let why = format!("the tier does not accept it: {}", Refused::Units { key: d(3) });
            assert_eq!(got, stopped(&why, Some(&other)));
            // The tier accepts them, and a key differs, or the records have a gap.
            let differs = outcome::Undecided { equal: 2, differing: vec![&other] };
            let yes = |findings: &[Finding], _: &[_], _: &[_]| accepts(findings);
            let got = fresh_keys(&both, Some(&differs), images, &[], true, yes);
            assert_eq!(got, stopped("its key differs between the images", Some(&other)));
            let gap = stopped("the records of the reader are not whole", None);
            assert_eq!(fresh_keys(&both, None, images, &[], true, yes), gap);
            assert_eq!(fresh_keys(&both, Some(&open(2)), images, &[], true, yes), gap);

            // No rename request: as before this rule, and no finding is named.
            let none = FreshKeys::none();
            assert_eq!(fresh_keys(&both, Some(&open(3)), images, &[], false, never), none);
            assert_eq!(fresh_keys(&keys, None, two, &[], false, never), none);
            assert_eq!(fresh_keys(&keys, Some(&open(2)), two, &[], false, never), decided(2, 0));
        }

        /// `spec/landed/verify/WP-1066.md` §2, condition 3: the findings of a cleared
        /// nomination, two of a using-directive's and one of an alias's, are beside the
        /// keys, and [`undecided`](outcome::undecided) does not count them.
        #[test]
        fn wp1081_the_join_beside_a_cleared_nomination() {
            use super::super::{FreshKeys, fresh_keys};
            use slip_model::verdict::{ByOutcome, ClearedNomination};
            let (all, outcome_keys) = walk(2, &[UNACC, OUTCOME]);
            let facts = key_facts_of(&all, &outcome_keys);
            let images = (&facts[..], &facts[..]);
            let of = |kind, key| Finding { kind, pre: None, post: None, ..finding(key) };
            let pair = |removed, added| ClearedNomination {
                removed: d(removed),
                added: d(added),
                sites: vec![],
            };
            let directive = [of(FindingKind::Removed, 11), of(FindingKind::Added, 12)];
            let alias = [Finding { post: Some(d(201)), ..of(FindingKind::Changed, 13) }];
            let open = |equal| outcome::Undecided { equal, differing: vec![] };
            for (sides, pairs) in [(&directive[..], [pair(11, 12)]), (&alias[..], [pair(13, 13)])] {
                let findings = [sides, &[finding(1), finding(2)]].concat();
                let asked = |others: &[Finding], pre: &[outcome::KeyFacts], post: &[_]| {
                    assert_eq!((others, pre, post), (sides, &facts[..0], &facts[..0]));
                    Some(Ok(ByOutcome {
                        keys: others.len() as u64,
                        waived: vec![],
                        templates: vec![],
                        templates_more: 0,
                        nominations: pairs.to_vec(),
                    }))
                };
                let got = fresh_keys(&findings, Some(&open(2)), images, &pairs, true, asked);
                let beside = sides.len() as u64;
                assert_eq!(got, FreshKeys { keys: 2, beside, ..FreshKeys::none() });
                // A key that `undecided` does not list is still a gap beside them.
                let got = fresh_keys(&findings, Some(&open(1)), images, &pairs, true, asked);
                assert_eq!((got.keys, got.others.is_held()), (0, false));
            }
        }

        #[test]
        fn wp948_n1_fails_on_a_failed_spelling_check() {
            use super::super::with_spelling_checks;
            use slip_model::fresh_name::{FreshCondition, FreshState};
            use slip_model::spellings::{Failed, Spellings};
            let of = |s: Option<&Spellings>| with_spelling_checks(FreshCondition::holds(), s, "B");
            let passed = Spellings { seen: 2, held: vec![], failed: vec![], incomplete: vec![] };
            assert!(of(None).is_held());
            assert!(of(Some(&passed)).is_held());
            let failed = Spellings {
                failed: vec![Failed { index: 1, found: None, name: String::new() }],
                ..passed.clone()
            };
            let incomplete = Spellings { incomplete: vec![1], ..passed };
            for s in [failed, incomplete] {
                let c = of(Some(&s));
                assert_eq!(c.state, FreshState::Fails);
                assert_eq!(c.why, "a spelling check of the rename did not pass");
                // An earlier reason stays.
                let first = FreshCondition::bare(FreshState::Fails, "first", "B");
                assert_eq!(with_spelling_checks(first.clone(), Some(&s), "B"), first);
            }
        }

        /// The walk's record of keys `1..=n`, each a substitution unit
        /// with `causes`.
        fn walk(n: u8, causes: &[Cause]) -> (Vec<(Digest, Vec<Cause>)>, Vec<OutcomeKey>) {
            let all = (1..=n).map(|k| (d(k), causes.to_vec())).collect();
            let keys = (1..=n)
                .map(|k| OutcomeKey {
                    pending_defaults: vec![],
                    key: d(k),
                    kinds: vec![KeyKind::Substitution],
                    subst_kind: "default_arg",
                    template: format!("t{k}"),
                    choices: vec![Some(1)],
                })
                .collect();
            (all, keys)
        }

        fn group(file: &str, units: &[(u8, u8)]) -> Group {
            let mut list: Vec<Unit> = units
                .iter()
                .map(|&(k, dg)| Unit { key: d(k), digest: d(dg), flags: Unit::INDETERMINATE })
                .collect();
            list.sort_by_key(|u| (u.key, u.digest));
            Group {
                class: GroupClass::Derived,
                file: file.as_bytes().to_vec(),
                count: list.len() as u64,
                indeterminate: list.len() as u64,
                digest: d(0),
                units: Some(list),
            }
        }

        fn digests(groups: Vec<Group>) -> slip_model::digests::Digests {
            slip_model::digests::Digests {
                scheme: SCHEME,
                tu: tu_digest(&groups),
                groups,
                alt: None,
            }
        }

        fn preconditions() -> Vec<Counter> {
            outcome::PRECONDITIONS
                .iter()
                .map(|n| Counter { name: (*n).to_owned(), value: 0 })
                .collect()
        }

        /// G: the derived groups of `/s/a.h` and `/s/b.h`, ascending.
        fn g() -> Vec<(GroupClass, Vec<u8>)> {
            vec![
                (GroupClass::Derived, b"/s/a.h".to_vec()),
                (GroupClass::Derived, b"/s/b.h".to_vec()),
            ]
        }

        /// The tier of findings on keys 1 and 2, whose walks record
        /// `pre_causes` and `post_causes`, over `pre` and `post` groups.
        fn run(
            pre_causes: &[Cause],
            post_causes: &[Cause],
            pre: Vec<Group>,
            post: Vec<Group>,
        ) -> Option<Result<slip_model::verdict::ByOutcome, Refused>> {
            let (pre_all, pre_keys) = walk(2, pre_causes);
            let (post_all, post_keys) = walk(2, post_causes);
            let pre_facts = key_facts_of(&pre_all, &pre_keys);
            let post_facts = key_facts_of(&post_all, &post_keys);
            let (pre_d, post_d) = (digests(pre), digests(post));
            let c = preconditions();
            tier_of(
                &[finding(1), finding(2)],
                &g(),
                TierSide { digests: &pre_d, keys: &pre_facts, counters: &c },
                TierSide { digests: &post_d, keys: &post_facts, counters: &c },
                0,
                &[],
                &[],
            )
        }

        fn same() -> Vec<Group> {
            vec![group("/s/a.h", &[(1, 10), (2, 20)]), group("/s/b.h", &[(1, 11)])]
        }

        fn mismatch(total: u64) -> Verdict {
            Verdict {
                kind: VerdictKind::Mismatch,
                pre: d(0x10),
                rules: d(0x20),
                reason: String::new(),
                only_pre: 0,
                only_post: 0,
                used: Vec::new(),
                total,
                findings: vec![finding(1), finding(2)],
            }
        }

        /// WP-1027: two causes that are equal after the cut are one name of the
        /// `causes` section, and both findings point at it.
        #[test]
        fn wp1027_causes_that_are_equal_after_the_cut_are_one_name() {
            let long = "c".repeat(slip_model::formats::MESSAGE_MAX);
            let fact = |key, end: &str| outcome::KeyFacts {
                key: d(key),
                pending_defaults: Vec::new(),
                kinds: vec![KeyKind::Function],
                causes: vec![format!("{long}{end}")],
                subst_kind: String::new(),
                template: String::new(),
                choices: Vec::new(),
            };
            let causes =
                finding_causes(&[finding(1), finding(2)], &[], &[fact(1, "a"), fact(2, "b")]);
            let section = causes_section(&mismatch(2), &causes, Vec::new()).unwrap();
            assert!(section.names == [long], "{} names", section.names.len());
            let at = |finding| FindingCause { finding, cause: 0 };
            assert_eq!(section.findings, [at(0), at(1)]);
        }

        #[test]
        fn wp342_waivable_keys_reach_the_tier_and_its_counter() {
            let b = run(&[UNACC], &[UNACC, DIVERGED], same(), same()).unwrap().unwrap();
            assert_eq!(b.keys, 2);
            let mut counters = Vec::new();
            let section = tier_counters(Some(Ok(b.clone())), &mismatch(2), &mut counters);
            assert_eq!(section, Some(b));
            assert_eq!(counters, vec![Counter { name: "verify.outcome.waived".into(), value: 2 }]);
            // No finding: no tier, the observer is `verified`.
            let (all, keys) = walk(0, &[]);
            let facts = key_facts_of(&all, &keys);
            let (dg, c) = (digests(same()), preconditions());
            let side = || TierSide { digests: &dg, keys: &facts, counters: &c };
            assert!(tier_of(&[], &g(), side(), side(), 0, &[], &[]).is_none());
        }

        /// Every cause of a key reaches R3, not only its first (design
        /// §S1, WP-341): a waivable first cause followed by one that is
        /// not keeps the observer out, in either image.
        #[test]
        fn wp342_every_cause_of_all_causes_reaches_r3() {
            let (all, keys) = walk(1, &[UNACC, OUTCOME]);
            let facts = key_facts_of(&all, &keys);
            assert_eq!(
                facts[0].causes,
                vec![
                    "unaccounted substitution/unaccounted".to_owned(),
                    "unaccounted substitution/outcome".to_owned()
                ]
            );
            let later = [UNACC, DIVERGED, OUTCOME];
            for post in [false, true] {
                let (p, q): (&[Cause], &[Cause]) =
                    if post { (&[UNACC], &later) } else { (&later, &[UNACC]) };
                let r = run(p, q, same(), same()).unwrap();
                assert_eq!(
                    r,
                    Err(Refused::Cause {
                        key: d(1),
                        post,
                        cause: "unaccounted substitution/outcome".into()
                    })
                );
                let mut counters = Vec::new();
                assert_eq!(tier_counters(Some(r), &mismatch(2), &mut counters), None);
                assert_eq!(
                    counters,
                    vec![Counter { name: "verify.outcome.refused.r3".into(), value: 1 }]
                );
            }
        }

        /// R4 reads every group of G in each image: units equal in the
        /// first group and different in the second, or present in one
        /// image only, keep the observer out. A group outside G is not
        /// read.
        #[test]
        fn wp342_every_group_of_g_reaches_r4() {
            let other = vec![group("/s/a.h", &[(1, 10), (2, 20)]), group("/s/b.h", &[(1, 12)])];
            assert_eq!(
                run(&[UNACC], &[UNACC], same(), other),
                Some(Err(Refused::Units { key: d(1) }))
            );
            let one_side = vec![group("/s/a.h", &[(1, 10), (2, 20)]), group("/s/b.h", &[])];
            assert_eq!(
                run(&[UNACC], &[UNACC], one_side, same()),
                Some(Err(Refused::Units { key: d(1) }))
            );
            let mut outside = same();
            outside.push(group("/s/c.h", &[(1, 99)]));
            assert!(run(&[UNACC], &[UNACC], same(), outside).unwrap().is_ok());
        }

        /// Section 49 goes out only beside a mismatch of its keys: a
        /// section of other keys than the verdict's total, or beside
        /// another verdict, gives neither the section nor a counter.
        /// WP-279: each listed indeterminate finding whose key a walk has
        /// gets its key's cause (the post walk's first, else the pre
        /// walk's), named once; a finding no walk has, or of another kind,
        /// gets none; no section beside another verdict or when empty.
        #[test]
        fn wp279_the_causes_section_names_each_listed_findings_cause() {
            let (pre_all, pre_keys) = walk(2, &[UNACC]);
            let (post_all, post_keys) = walk(1, &[DIVERGED, UNACC]);
            let pre = key_facts_of(&pre_all, &pre_keys);
            let post = key_facts_of(&post_all, &post_keys);
            let mut v = mismatch(4);
            v.findings.push(finding(3));
            v.findings.push(Finding { kind: FindingKind::DerivedChanged, ..finding(1) });
            let causes = finding_causes(&v.findings, &pre, &post);
            let diverged = "unaccounted substitution/diverged".to_owned();
            let unacc = "unaccounted substitution/unaccounted".to_owned();
            assert_eq!(
                causes.iter().map(|(k, c)| (*k, c.clone())).collect::<Vec<_>>(),
                vec![(d(1), diverged.clone()), (d(2), unacc.clone())]
            );
            let s = causes_section(&v, &causes, Vec::new()).unwrap();
            assert_eq!(s.names, vec![diverged, unacc]);
            assert_eq!(
                s.findings,
                vec![FindingCause { finding: 0, cause: 0 }, FindingCause { finding: 1, cause: 1 }]
            );
            assert!(s.not_waived.is_empty());
            let mut verified = mismatch(0);
            verified.kind = VerdictKind::Verified;
            assert_eq!(causes_section(&verified, &causes, Vec::new()), None);
            assert_eq!(causes_section(&v, &std::collections::BTreeMap::new(), Vec::new()), None);
        }

        /// WP-279: `not_waived` over the job's images is empty when the
        /// tier waives, and names R3's cause when it refuses by it.
        #[test]
        fn wp279_not_waived_follows_the_tier() {
            let census = |pre_causes: &[Cause], post_causes: &[Cause]| {
                let (pre_all, pre_keys) = walk(2, pre_causes);
                let (post_all, post_keys) = walk(2, post_causes);
                let pre_facts = key_facts_of(&pre_all, &pre_keys);
                let post_facts = key_facts_of(&post_all, &post_keys);
                let (pre_d, post_d) = (digests(same()), digests(same()));
                let c = preconditions();
                not_waived_of(
                    &[finding(1), finding(2)],
                    &g(),
                    TierSide { digests: &pre_d, keys: &pre_facts, counters: &c },
                    TierSide { digests: &post_d, keys: &post_facts, counters: &c },
                    0,
                    &[],
                    &[],
                )
            };
            assert!(run(&[UNACC], &[UNACC], same(), same()).unwrap().is_ok());
            assert_eq!(census(&[UNACC], &[UNACC]), Vec::new());
            assert_eq!(
                run(&[UNACC], &[UNACC, OUTCOME], same(), same()).unwrap().unwrap_err().rule(),
                "r3"
            );
            assert_eq!(
                census(&[UNACC], &[UNACC, OUTCOME]),
                vec![NotWaived {
                    rule: "r3".into(),
                    cause: "unaccounted substitution/outcome".into(),
                    kind: "default_arg".into(),
                    keys: 2,
                }]
            );
        }

        #[test]
        fn wp342_the_section_needs_a_mismatch_of_its_keys() {
            let b = run(&[UNACC], &[UNACC], same(), same()).unwrap().unwrap();
            for total in [1, 3] {
                let mut counters = Vec::new();
                assert_eq!(
                    tier_counters(Some(Ok(b.clone())), &mismatch(total), &mut counters),
                    None
                );
                assert!(counters.is_empty(), "{total}: {counters:?}");
            }
            let mut verified = mismatch(0);
            verified.kind = VerdictKind::Verified;
            verified.findings.clear();
            let mut counters = Vec::new();
            assert_eq!(tier_counters(Some(Ok(b)), &verified, &mut counters), None);
            assert_eq!(
                tier_counters(Some(Err(Refused::NoFinding)), &verified, &mut counters),
                None
            );
            assert!(counters.is_empty(), "{counters:?}");
            assert_eq!(tier_counters(None, &mismatch(2), &mut counters), None);
            assert!(counters.is_empty(), "{counters:?}");
        }
    }

    /// WP-255: a dropped nomination's findings are cleared only when Kiln's
    /// answer for its post-image directives is exact with no witness; witnesses
    /// and an inexact answer (counted by reason) are not, and a key the walk did
    /// not answer counts nowhere.
    #[test]
    fn wp255_nomination_witness_counters() {
        use slip_model::migrate::DirectiveWitnessGap;
        let answers = [
            (Digest([1; 32]), NominationWitnesses::Clear),
            (Digest([2; 32]), NominationWitnesses::Witnessed(3)),
            (
                Digest([3; 32]),
                NominationWitnesses::Unknown(vec![
                    DirectiveWitnessGap::DependentName,
                    DirectiveWitnessGap::UnrecordedCandidates,
                ]),
            ),
        ];
        // A removed and added pair counts both findings; key 4 has no answer.
        let dropped = [(1u8, 2), (1, 1), (2, 2), (3, 1), (4, 2)].map(|(n, f)| (Digest([n; 32]), f));
        let got: Vec<(String, u64)> = nomination_witness_counters(&dropped, &answers, 0)
            .into_iter()
            .map(|c| (c.name, c.value))
            .collect();
        assert_eq!(
            got,
            [
                ("verify.findings.nomination_gap.dependent_name".to_owned(), 1),
                ("verify.findings.nomination_gap.unrecorded_candidates".to_owned(), 1),
                ("verify.findings.nominations_clear".to_owned(), 3),
                ("verify.findings.nominations_witnessed".to_owned(), 2),
            ]
        );
        // The aliases that the comparison accepted count as clear, one finding each.
        let clear = |dropped, aliases| {
            let got = nomination_witness_counters(dropped, &answers, aliases);
            let row = got.iter().find(|c| c.name == "verify.findings.nominations_clear");
            row.map(|c| c.value)
        };
        assert_eq!((clear(&dropped, 2), clear(&[], 2), clear(&[], 0)), (Some(5), Some(2), None));
    }

    // ---------------------------------------------------------------------
    // WP-287: section 67 as the job makes it (`spec/verify.md` §4 step 5
    // "Blame").

    mod blame {
        use slip_model::verdict::{BlameClass, Finding, FindingKind, FindingName, VerdictKind};
        use slip_model::{Digest, verdict::Verdict};
        use slip_verify::compare::{HOLDER_DIFFERS, OUTER_UNPROVEN};

        use super::super::blame_section;
        use crate::locate::{NO_PAIR, UNTRACED};

        fn d(b: u8) -> Digest {
            Digest([b; 32])
        }

        fn finding(kind: FindingKind, key: u8, pair: bool) -> Finding {
            Finding {
                kind,
                key: Some(d(key)),
                file: b"/s/a.h".to_vec(),
                pre: Some(d(0x50)),
                post: pair.then_some(d(0x51)),
                name: String::new(),
                location: None,
            }
        }

        fn mismatch(findings: Vec<Finding>, total: u64) -> Verdict {
            Verdict {
                kind: VerdictKind::Mismatch,
                pre: d(0x10),
                rules: d(0x20),
                reason: String::new(),
                only_pre: 0,
                only_post: 0,
                used: Vec::new(),
                total,
                findings,
            }
        }

        /// The classes count every determinate finding, listed or not;
        /// an attempt left unproven is classed by its reason, every other
        /// finding by its field; only listed findings get a field or a
        /// reason; an indeterminate finding gets neither.
        #[test]
        fn wp287_the_blame_section_classes_every_determinate_finding() {
            use FindingKind::*;
            use slip_verify::compare::Unproven;
            let all = [
                finding(Changed, 1, true),
                finding(Indeterminate, 2, true),
                finding(DerivedChanged, 3, true),
                finding(DerivedChanged, 4, false),
                finding(Removed, 5, false),
                finding(DerivedChanged, 6, true),
            ];
            let determinate: Vec<Finding> =
                all.iter().filter(|f| f.kind != Indeterminate).cloned().collect();
            let unproven = [
                (d(3), Unproven { reason: HOLDER_DIFFERS, holder: Some(d(8)), outer: None }),
                (d(6), Unproven { reason: OUTER_UNPROVEN, holder: None, outer: Some(d(9)) }),
            ];
            // `limit` 4: findings 0 to 3 are listed.
            let v = mismatch(all[..4].to_vec(), 6);
            let b = blame_section(&v, &determinate, &unproven, None, None).unwrap();
            assert_eq!(b.names, [HOLDER_DIFFERS, NO_PAIR, UNTRACED]);
            assert_eq!(
                b.fields,
                [
                    FindingName { finding: 0, name: 2 },
                    FindingName { finding: 2, name: 2 },
                    FindingName { finding: 3, name: 1 },
                ]
            );
            assert_eq!(b.reasons, [FindingName { finding: 2, name: 0 }]);
            assert_eq!(
                b.attempts,
                [slip_model::verdict::AttemptBlame { finding: 2, holder: Some(d(8)), outer: None }]
            );
            let class = |c: &str, keys| BlameClass { class: c.to_owned(), keys };
            assert_eq!(
                b.classes,
                [
                    class("changed untraced", 1),
                    class("derived_changed holder/differs", 1),
                    class("derived_changed no_pair", 1),
                    class("derived_changed outer/unproven", 1),
                    class("removed no_pair", 1),
                ]
            );
            // Not beside another verdict, nor without a determinate finding.
            let mut other = v.clone();
            other.kind = VerdictKind::Verified;
            assert_eq!(blame_section(&other, &determinate, &unproven, None, None), None);
            assert_eq!(blame_section(&v, &[], &unproven, None, None), None);
        }
    }
}
