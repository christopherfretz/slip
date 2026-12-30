//! The shard, kind `SHRD` (`spec/model.md` §8), with the sections of M2
//! (`edits`, `binding`, `rule_use`, `spellings`; work package WP-060) and
//! `negatives` (work package WP-117) and `found` (work package WP-135).

use crate::edits::{InsertStance, Stance};
use crate::json::Value;
use crate::verdict::VerdictKind;
use crate::wire::Encoder;
use crate::{Counter, Digest, Outcome, Shard, Status};

use super::common::{
    JResult, Result, dec_enum, dec_file_ref, dec_list, enc_enum, enc_file_ref, json_digest,
    json_enum, json_file_ref, json_uv, malformed, object, read_digest, read_enum, read_file_ref,
    read_list, read_record, read_str, read_uv,
};
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, agreement, blame, by_outcome, causes,
    cmdline_skipped, consulted, differing_rows, digests, edits, existing_use, facts, found,
    free_in, fresh_name, insertions, line_edits, made_by, names, negatives, one_sided_derived,
    open, outcome_digest, owned_lists, ownership, ownership_pending, pins, read_container,
    read_only_cuts, rebuilt_use, relaxed, render_container, seal, spelling_answers, spellings,
    token_homes, token_use, uncovered, verdict, watched,
};

const HEADER: u64 = 1;
const OUTCOME: u64 = 2;
const INPUTS: u64 = 3;
const COUNTERS: u64 = 4;
const EDITS: u64 = edits::ID;
const VERDICT: u64 = verdict::ID;
const DIGESTS: u64 = digests::ID;
const SURPLUS: u64 = agreement::SURPLUS;
const BINDING: u64 = agreement::BINDING;
const RULE_USE: u64 = agreement::RULE_USE;
const SPELLINGS: u64 = spellings::ID;
const NAMES: u64 = names::ID;
const NEGATIVES: u64 = negatives::ID;
const FOUND: u64 = found::ID;
const REBUILT_USE: u64 = rebuilt_use::ID;
const EXISTING_USE: u64 = existing_use::ID;
const OWNERSHIP: u64 = ownership::ID;
const TOKEN_USE: u64 = token_use::ID;
const TOKEN_HOMES: u64 = token_homes::ID;
const WATCHED_ROWS: u64 = watched::ID;
const INSERTIONS: u64 = insertions::ID;
const FREE_IN: u64 = free_in::ID;
const LINE_EDITS: u64 = line_edits::ID;
const FRESH_NAMES: u64 = fresh_name::BATCH_ID;
const FACTS: u64 = facts::ID;
const CONSULTED: u64 = consulted::ID;
const RELAXED: u64 = relaxed::ID;
const OWNED_LISTS: u64 = owned_lists::ID;
const OWNERSHIP_PENDING: u64 = ownership_pending::ID;
const PINS: u64 = pins::SHARD_ID;
const CMDLINE_SKIPPED: u64 = cmdline_skipped::ID;
const READ_ONLY_CUTS: u64 = read_only_cuts::ID;
const MADE_BY: u64 = made_by::ID;
const CAUSES: u64 = causes::ID;
const BLAME: u64 = blame::ID;
const ONE_SIDED_DERIVED: u64 = one_sided_derived::ID;
const ATTEMPT_BLAME: u64 = 69;
const UNCOVERED: u64 = uncovered::ID;
const FRESH_NAME: u64 = fresh_name::ID;
const BY_OUTCOME: u64 = by_outcome::ID;
const INCOMPLETE: u64 = spellings::INCOMPLETE_ID;
/// Section 51 (critical): content id of the base image (`IMAG`) observed by a
/// pass `k > 1` map job (`spec/edits.md` §8, M4; WP-464).
const BASE_IMAGE: u64 = 51;
/// Content id of the observer's pending ownership evidence (WP-477).
const PENDING_SITES: u64 = 52;
const DIFFERING_ROWS: u64 = differing_rows::ID;
/// Content id of the front end's symbols of the parsed image (WP-713).
const SYMBOLS: u64 = 57;
const OUTCOME_DIGEST: u64 = outcome_digest::ID;
/// WP-985.
const SPELLING_ANSWERS: u64 = spelling_answers::ID;

use super::MESSAGE_MAX;

// ---------------------------------------------------------------------------
// Invariants

#[derive(Clone, Copy, Debug)]
enum Loc {
    Message,
    Inputs,
    Input(usize),
    CounterName(usize),
    Counter(usize),
    Digests(digests::Loc),
    Verdict(verdict::Loc),
    Edits(edits::Loc),
    Agreement(agreement::Loc),
    Spellings(spellings::Loc),
    Names(names::Loc),
    /// A shard with `digests` and no `names`: at the `digests` payload.
    NoNames,
    Negatives(negatives::Loc),
    Found(found::Loc),
    RebuiltUse(rebuilt_use::Loc),
    ExistingUse(existing_use::Loc),
    Ownership(ownership::Loc),
    TokenUse(token_use::Loc),
    TokenHomes(token_homes::Loc),
    WatchedRows(watched::Loc),
    Insertions(insertions::Loc),
    FreeIn(free_in::Loc),
    Facts(facts::Loc),
    Consulted(consulted::Loc),
    Relaxed(relaxed::Loc),
    OwnedLists(owned_lists::Loc),
    PendingSites,
    DifferingRows(differing_rows::Loc),
    Symbols,
    OutcomeDigest(outcome_digest::Loc),
    SpellingAnswers(spelling_answers::Loc),
    OwnershipPending(ownership_pending::Loc),
    Pins(pins::Loc),
    /// A migration shard (`consulted` present) with a `refuse` claim in `edits`
    /// and no `pins` section: at the `edits` payload.
    NoPins,
    CmdlineSkipped(cmdline_skipped::Loc),
    ReadOnlyCuts(read_only_cuts::Loc),
    MadeBy(made_by::Loc),
    ByOutcome(by_outcome::Loc),
    Causes(causes::Loc),
    FreshName,
    FreshNames,
    LineEdits(line_edits::Loc),
    Blame(blame::Loc),
    OneSidedDerived(one_sided_derived::Loc),
    Uncovered(uncovered::Loc),
    BaseImage,
}

impl Loc {
    fn path(self) -> String {
        match self {
            Loc::Message => "sections.outcome.message".to_owned(),
            Loc::Inputs => "sections.inputs".to_owned(),
            Loc::Input(i) => format!("sections.inputs[{i}]"),
            Loc::CounterName(i) => format!("sections.counters[{i}].name"),
            Loc::Counter(i) => format!("sections.counters[{i}]"),
            Loc::Digests(l) => l.path(),
            Loc::Verdict(l) => l.path(),
            Loc::Edits(l) => l.path(),
            Loc::Agreement(l) => l.path(),
            Loc::Spellings(l) => l.path(),
            Loc::Names(l) => l.path(),
            Loc::NoNames => "sections.names".to_owned(),
            Loc::Negatives(l) => l.path(),
            Loc::Found(l) => l.path(),
            Loc::RebuiltUse(l) => l.path(),
            Loc::ExistingUse(l) => l.path(),
            Loc::Ownership(l) => l.path(),
            Loc::TokenUse(l) => l.path(),
            Loc::TokenHomes(l) => l.path(),
            Loc::WatchedRows(l) => l.path(),
            Loc::Insertions(l) => l.path(),
            Loc::FreeIn(l) => l.path(),
            Loc::Facts(l) => l.path(),
            Loc::Consulted(l) => l.path(),
            Loc::Relaxed(l) => l.path(),
            Loc::OwnedLists(l) => l.path(),
            Loc::PendingSites => "sections.pending_sites".to_owned(),
            Loc::DifferingRows(l) => l.path(),
            Loc::Symbols => "sections.symbols".to_owned(),
            Loc::OutcomeDigest(l) => l.path(),
            Loc::SpellingAnswers(l) => l.path(),
            Loc::OwnershipPending(l) => l.path(),
            Loc::Pins(l) => l.path(),
            Loc::NoPins => "sections.pins".to_owned(),
            Loc::CmdlineSkipped(l) => l.path(),
            Loc::ReadOnlyCuts(l) => l.path(),
            Loc::MadeBy(l) => l.path(),
            Loc::ByOutcome(l) => l.path(),
            Loc::Causes(l) => l.path(),
            Loc::FreshNames => fresh_name::BATCH_PATH.to_owned(),
            Loc::LineEdits(l) => l.path(),
            Loc::FreshName => fresh_name::PATH.to_owned(),
            Loc::Blame(l) => l.path(),
            Loc::OneSidedDerived(l) => l.path(),
            Loc::Uncovered(l) => l.path(),
            Loc::BaseImage => "sections.base_image".to_owned(),
        }
    }
}

/// `[a-z0-9_]+(\.[a-z0-9_]+)*` (§8).
pub(super) fn is_counter_name(name: &str) -> bool {
    name.split('.').all(|word| {
        !word.is_empty()
            && word.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    })
}

/// The first violation of the shard's invariants, in section order.
#[allow(clippy::too_many_lines, reason = "one check per section of spec/model.md §8")]
fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let failed = s.outcome.status == Status::Failed;
    if s.outcome.status == Status::Ok && !s.outcome.message.is_empty() {
        return Some((Loc::Message, "message is not empty for status ok"));
    }
    if s.outcome.message.len() > MESSAGE_MAX {
        return Some((Loc::Message, "message is longer than 4096 bytes"));
    }
    if let Some(inputs) = &s.inputs {
        if failed {
            return Some((Loc::Inputs, "a failed shard has an inputs section"));
        }
        if let Some(i) = (1..inputs.len()).find(|&i| inputs[i - 1].path >= inputs[i].path) {
            return Some((Loc::Input(i), "inputs are not strictly ascending by path"));
        }
    }
    for (i, c) in s.counters.iter().enumerate() {
        if !is_counter_name(&c.name) {
            return Some((Loc::CounterName(i), "counter name is not [a-z0-9_]+(.[a-z0-9_]+)*"));
        }
        if i > 0 && s.counters[i - 1].name >= c.name {
            return Some((Loc::Counter(i), "counters are not strictly ascending by name"));
        }
    }
    if failed && !s.counters.is_empty() {
        return Some((Loc::Counter(0), "a failed shard has counters"));
    }
    if let Some(d) = &s.digests
        && let Some((l, what)) = digests::violation(d, s.outcome.status == Status::Ok)
    {
        return Some((Loc::Digests(l), what));
    }
    if let Some(v) = &s.verdict {
        let cx = verdict::Context {
            phase: s.phase,
            status: s.outcome.status,
            digests: s.digests.is_some(),
        };
        if let Some((l, what)) = verdict::violation(v, cx) {
            return Some((Loc::Verdict(l), what));
        }
    }
    // spec/model.md §8: the sections of M2, in the order of their ids.
    let (phase, status) = (s.phase, s.outcome.status);
    if let Some(x) = &s.surplus
        && let Some((l, what)) = agreement::surplus_violation(x, phase, status)
    {
        return Some((Loc::Agreement(l), what));
    }
    if s.binding.is_some()
        && let Some((l, what)) = agreement::binding_violation(phase, status)
    {
        return Some((Loc::Agreement(l), what));
    }
    if let Some(x) = &s.spellings
        && let Some((l, what)) = spellings::violation(x, phase, status)
    {
        return Some((Loc::Spellings(l), what));
    }
    // spec/model.md §8.7: `names` with `digests`, and only with it.
    match &s.names {
        None if s.digests.is_some() => {
            return Some((Loc::NoNames, "a shard with a digests section has no names section"));
        }
        None => {}
        Some(n) => {
            let compared = s
                .verdict
                .as_ref()
                .is_some_and(|v| matches!(v.kind, VerdictKind::Verified | VerdictKind::Mismatch));
            let cx = names::Context { phase, status, digests: s.digests.is_some(), compared };
            if let Some((l, what)) = names::violation(n, cx) {
                return Some((Loc::Names(l), what));
            }
        }
    }
    if let Some(r) = &s.rule_use
        && let Some((l, what)) = agreement::rule_use_violation(r, phase, status)
    {
        return Some((Loc::Agreement(l), what));
    }
    // WP-118: after `rule_use`'s (`spec/model.md` §8, the order of
    // invariants).
    if let Some(r) = &s.rebuilt_use
        && let Some((l, what)) = rebuilt_use::violation(r, phase, status)
    {
        return Some((Loc::RebuiltUse(l), what));
    }
    // WP-144: section 34 (`existing_use`), after `rebuilt_use`.
    if let Some(e) = &s.existing_use
        && let Some((l, what)) = existing_use::violation(e, phase, status)
    {
        return Some((Loc::ExistingUse(l), what));
    }
    if let Some(n) = &s.negatives
        && let Some((l, what)) = negatives::violation(n, phase, s.inputs.is_some())
    {
        return Some((Loc::Negatives(l), what));
    }
    if let Some(f) = &s.found
        && let Some((l, what)) = found::violation(f, phase, s.inputs.as_ref().map(Vec::len))
    {
        return Some((Loc::Found(l), what));
    }
    // `edits`, id 32 since WP-139.
    if let Some(e) = &s.edits
        && let Some((l, what)) = edits::violation(e, edits::Context { phase, status })
    {
        return Some((Loc::Edits(l), what));
    }
    // `ownership`, id 35 (WP-150).
    if let Some(o) = &s.ownership
        && let Some((l, what)) = ownership::violation(o, phase, status)
    {
        return Some((Loc::Ownership(l), what));
    }
    if let Some(t) = &s.token_use
        && let Some((l, what)) = token_use::violation(t, phase, status)
    {
        return Some((Loc::TokenUse(l), what));
    }
    // WP-294: section 39 (`token_homes`), after `token_use`.
    if let Some(t) = &s.token_homes
        && let Some((l, what)) = token_homes::violation(t, phase, status)
    {
        return Some((Loc::TokenHomes(l), what));
    }
    if let Some(w) = &s.watched_rows
        && let Some((l, what)) = watched::violation(w, phase, status)
    {
        return Some((Loc::WatchedRows(l), what));
    }
    // `insertions`, id 38 (WP-174).
    if let Some(e) = &s.edits
        && e.has_insertions()
        && let Some((l, what)) = insertions::violation(e)
    {
        return Some((Loc::Insertions(l), what));
    }
    // `free_in`, id 60 (WP-943).
    if let Some((l, what)) = s.edits.as_ref().and_then(free_in::violation) {
        return Some((Loc::FreeIn(l), what));
    }
    // WP-175: sections 40 (`facts`) and 41 (`consulted`).
    if let Some(f) = &s.facts
        && let Some((l, what)) = facts::violation(f, phase, status)
    {
        return Some((Loc::Facts(l), what));
    }
    if let Some(c) = &s.consulted
        && let Some((l, what)) = consulted::violation(c, phase, status)
    {
        return Some((Loc::Consulted(l), what));
    }
    // `relaxed`, id 58 (WP-187; 42, 45 and 54 are retired).
    if let Some(r) = &s.relaxed {
        let cx =
            relaxed::Context { phase, status, verdict_kind: s.verdict.as_ref().map(|v| v.kind) };
        if let Some((l, what)) = relaxed::violation(r, cx) {
            return Some((Loc::Relaxed(l), what));
        }
    }
    // `owned_lists`, id 43 (WP-172).
    if let Some(o) = &s.owned_lists
        && let Some((l, what)) = owned_lists::violation(o, phase, status)
    {
        return Some((Loc::OwnedLists(l), what));
    }
    // `by_outcome`, id 49 (WP-342).
    if let Some(b) = &s.by_outcome
        && let Some((l, what)) = by_outcome::violation(b, phase, status, s.verdict.as_ref())
    {
        return Some((Loc::ByOutcome(l), what));
    }
    // `ownership_pending`, id 44 (WP-180 fix round 4).
    if let Some(p) = &s.ownership_pending
        && let Some((l, what)) = ownership_pending::violation(p, phase, status)
    {
        return Some((Loc::OwnershipPending(l), what));
    }
    // `pins`, id 46 (WP-193).
    match &s.pins {
        Some(p) => {
            if let Some((l, what)) = pins::shard_violation(p, phase, status, s.edits.as_ref()) {
                return Some((Loc::Pins(l), what));
            }
        }
        None => {
            if s.consulted.is_some()
                && let Some(e) = &s.edits
                && e.failure.is_none()
                && (e.claims.iter().any(|c| c.stance == Stance::Refuse)
                    || e.insertions.iter().any(|c| c.stance == InsertStance::Refuse))
            {
                return Some((
                    Loc::NoPins,
                    "a migration shard with a refuse claim has no pins section",
                ));
            }
        }
    }
    // `cmdline_skipped`, id 47 (WP-180 limit (iii)).
    if let Some(c) = &s.cmdline_skipped
        && let Some((l, what)) = cmdline_skipped::violation(c, phase, status)
    {
        return Some((Loc::CmdlineSkipped(l), what));
    }
    // `base_image`, id 51 (critical; WP-464, spec/edits.md §8 M4).
    if s.base_image.is_some() && phase != crate::Phase::Map {
        return Some((Loc::BaseImage, "base_image is present for a verify shard"));
    }
    if s.pending_sites.is_some() && status != Status::Ok {
        return Some((
            Loc::PendingSites,
            "a pending_sites section in a shard whose status is not ok",
        ));
    }
    // `differing_rows`, id 56 (critical; WP-799).
    if let Some(rows) = &s.differing_rows
        && let Some((l, what)) =
            differing_rows::violation(rows, phase, status, s.verdict.as_ref().map(|v| v.kind))
    {
        return Some((Loc::DifferingRows(l), what));
    }
    if s.symbols.is_some() && status != Status::Ok {
        return Some((Loc::Symbols, "a symbols section in a shard whose status is not ok"));
    }
    // `outcome_digest`, id 59 (critical; WP-953).
    if let Some(x) = &s.outcome_digest
        && let Some((l, what)) = outcome_digest::violation(x, phase, status)
    {
        return Some((Loc::OutcomeDigest(l), what));
    }
    // `spelling_answers`, id 61 (critical; WP-985).
    if let Some(x) = &s.spelling_answers
        && let Some((l, what)) = spelling_answers::violation(x, phase, status)
    {
        return Some((Loc::SpellingAnswers(l), what));
    }
    // `read_only_cuts`, id 64 (ignorable): last.
    if let Some(c) = &s.read_only_cuts
        && let Some((l, what)) = read_only_cuts::violation(c, phase, status)
    {
        return Some((Loc::ReadOnlyCuts(l), what));
    }
    // `made_by`, id 65 (ignorable; design 254r2 §1.2).
    if let Some((l, what)) = made_by::violation(s) {
        return Some((Loc::MadeBy(l), what));
    }
    // `causes`, id 66 (ignorable; WP-279).
    if let Some((l, what)) = causes::violation(s) {
        return Some((Loc::Causes(l), what));
    }
    // `fresh_name`, id 71 (ignorable; WP-948).
    if let Some(f) = &s.fresh_name
        && let Some(what) = fresh_name::violation(f, phase, status, s.verdict.as_ref())
    {
        return Some((Loc::FreshName, what));
    }
    // `fresh_names`, id 72 (ignorable; WP-1005).
    if let Some(f) = &s.fresh_names
        && let Some(what) = fresh_name::batch_violation(f, phase, status, s.verdict.as_ref())
    {
        return Some((Loc::FreshNames, what));
    }
    // `line_edits`, id 62 (WP-1005).
    if let Some((l, what)) = line_edits::violation(s) {
        return Some((Loc::LineEdits(l), what));
    }
    // `blame`, id 67 (ignorable; WP-287).
    if let Some((l, what)) = blame::violation(s) {
        return Some((Loc::Blame(l), what));
    }
    // `one_sided_derived`, id 68 (ignorable): last.
    if let Some(o) = &s.one_sided_derived
        && let Some((l, what)) = one_sided_derived::violation(o, phase, status, s.verdict.as_ref())
    {
        return Some((Loc::OneSidedDerived(l), what));
    }
    // `uncovered`, id 70 (ignorable; WP-947).
    if let Some((l, what)) = uncovered::violation(s) {
        return Some((Loc::Uncovered(l), what));
    }
    None
}

pub(super) fn check(s: &Shard) -> std::result::Result<(), (String, &'static str)> {
    violation(s).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

/// The bytes of an optional section, encoded by `f` when present.
fn section<T>(x: Option<&T>, f: impl Fn(&mut Encoder, &T)) -> Option<Vec<u8>> {
    x.map(|x| {
        let mut e = Encoder::new();
        f(&mut e, x);
        e.into_bytes()
    })
}

/// A section that is one digest.
fn only_digest(e: &mut Encoder, d: &Digest) {
    e.digest(d);
}

pub(super) fn encode(s: &Shard, extras: &[Extra<'_>]) -> Vec<u8> {
    let mut header = Encoder::new();
    header.digest(&s.observer);
    enc_enum(&mut header, s.phase);
    header.uv(s.round);
    let mut outcome = Encoder::new();
    enc_enum(&mut outcome, s.outcome.status);
    outcome.uv(s.outcome.errors).uv(s.outcome.warnings).str(&s.outcome.message);
    let inputs = s.inputs.as_ref().map(|inputs| {
        let mut e = Encoder::new();
        e.count(inputs.len());
        for f in inputs {
            enc_file_ref(&mut e, f);
        }
        e.into_bytes()
    });
    let mut counters = Encoder::new();
    counters.count(s.counters.len());
    for c in &s.counters {
        counters.str(&c.name).uv(c.value);
    }
    let mut sections = vec![(HEADER, header.as_bytes()), (OUTCOME, outcome.as_bytes())];
    if let Some(inputs) = &inputs {
        sections.push((INPUTS, inputs));
    }
    sections.push((COUNTERS, counters.as_bytes()));
    // The optional sections, in the order of their ids: `digests` is id 22
    // since WP-143 (19 retired), after `verdict` (21); `surplus` is id 23;
    // `edits` is id 32 since WP-139 (17 retired), after `found`;
    // `rebuilt_use` is id 33 (WP-118), after `edits`.
    let optional = [
        (VERDICT, section(s.verdict.as_ref(), verdict::encode)),
        (DIGESTS, section(s.digests.as_ref(), digests::encode)),
        (SURPLUS, section(s.surplus.as_ref(), |e, x| agreement::encode_surplus(e, x))),
        (BINDING, section(s.binding.as_ref(), agreement::encode_binding)),
        (SPELLINGS, section(s.spellings.as_ref(), spellings::encode)),
        (NAMES, section(s.names.as_ref(), names::encode)),
        (NEGATIVES, section(s.negatives.as_ref(), |e, x| negatives::encode(e, x))),
        (FOUND, section(s.found.as_ref(), found::encode)),
        (EDITS, section(s.edits.as_ref(), edits::encode)),
        (REBUILT_USE, section(s.rebuilt_use.as_ref(), rebuilt_use::encode)),
        (EXISTING_USE, section(s.existing_use.as_ref(), existing_use::encode)),
        (OWNERSHIP, section(s.ownership.as_ref(), |e, x| ownership::encode(e, x))),
        (TOKEN_USE, section(s.token_use.as_ref(), token_use::encode)),
        (WATCHED_ROWS, section(s.watched_rows.as_ref(), watched::encode)),
        (INSERTIONS, section(s.edits.as_ref().filter(|e| e.has_insertions()), insertions::encode)),
        (TOKEN_HOMES, section(s.token_homes.as_ref(), token_homes::encode)),
        (FACTS, section(s.facts.as_ref(), facts::encode)),
        (CONSULTED, section(s.consulted.as_ref(), consulted::encode)),
        (OWNED_LISTS, section(s.owned_lists.as_ref(), owned_lists::encode)),
        (OWNERSHIP_PENDING, section(s.ownership_pending.as_ref(), ownership_pending::encode)),
        (PINS, section(s.pins.as_ref(), |e, x| pins::encode(e, x))),
        (
            CMDLINE_SKIPPED,
            section(s.cmdline_skipped.as_ref(), |e, x| cmdline_skipped::encode(e, x)),
        ),
        // `rule_use` is id 48 since WP-220 fix round 2 (29 retired), after
        // `cmdline_skipped`.
        (RULE_USE, section(s.rule_use.as_ref(), agreement::encode_rule_use)),
        (BY_OUTCOME, section(s.by_outcome.as_ref(), by_outcome::encode)),
        // `incomplete`, id 50 (WP-385): `spellings`' head members left
        // incomplete, only when there is one.
        (
            INCOMPLETE,
            section(
                s.spellings.as_ref().filter(|x| !x.incomplete.is_empty()),
                spellings::encode_incomplete,
            ),
        ),
        (BASE_IMAGE, section(s.base_image.as_ref(), only_digest)),
        (PENDING_SITES, section(s.pending_sites.as_ref(), only_digest)),
        (DIFFERING_ROWS, section(s.differing_rows.as_ref(), differing_rows::encode)),
        (SYMBOLS, section(s.symbols.as_ref(), only_digest)),
        (RELAXED, section(s.relaxed.as_ref(), |e, x| relaxed::encode(e, x))),
        (OUTCOME_DIGEST, section(s.outcome_digest.as_ref(), outcome_digest::encode)),
        (FREE_IN, section(s.edits.as_ref().and_then(|e| e.free_in.as_ref()), free_in::encode)),
        (SPELLING_ANSWERS, section(s.spelling_answers.as_ref(), spelling_answers::encode)),
        (LINE_EDITS, section(s.line_edits.as_ref(), |e, x| line_edits::encode(e, x))),
        (READ_ONLY_CUTS, section(s.read_only_cuts.as_ref(), read_only_cuts::encode)),
        (MADE_BY, section(s.made_by.as_ref(), made_by::encode)),
        (CAUSES, section(s.causes.as_ref(), causes::encode)),
        (BLAME, section(s.blame.as_ref(), blame::encode)),
        (ONE_SIDED_DERIVED, section(s.one_sided_derived.as_ref(), one_sided_derived::encode)),
        (
            ATTEMPT_BLAME,
            section(s.blame.as_ref().filter(|b| !b.attempts.is_empty()), blame::encode_attempts),
        ),
        (UNCOVERED, section(s.uncovered.as_ref(), |e, x| uncovered::encode(e, x))),
        (FRESH_NAME, section(s.fresh_name.as_ref(), fresh_name::encode)),
        (FRESH_NAMES, section(s.fresh_names.as_ref(), |e, x| fresh_name::encode_batch(e, x))),
    ];
    for (id, bytes) in &optional {
        if let Some(bytes) = bytes {
            sections.push((*id, bytes));
        }
    }
    seal(Shard::KIND, Shard::VERSION, &sections, extras)
}

/// The first version this reader reads (`model.md` §8): a version-1
/// shard predates the `names` section (WP-112), and one without it is
/// not "a shard without notes"; a store written before is parsed again.
const FIRST_READ: u32 = 2;

/// Why a `free_in` section (60) without the section it completes is refused.
const NO_EDITS_FREE_IN: &str = "a free_in section in a shard with no edits section";

/// Why a shard older than [`FIRST_READ`] is refused.
const OLDER: &str = "shard version older than this reader reads (it predates the names \
                     section; parse again)";

/// The shard, its unknown ignorable sections and its content id.
#[allow(clippy::too_many_lines, reason = "one block per section of spec/model.md §8")]
pub(super) fn decode(bytes: &[u8]) -> Result<(Shard, Vec<Extra<'_>>, Digest)> {
    let opened = open(
        bytes,
        Shard::KIND,
        Shard::VERSION,
        [
            HEADER,
            OUTCOME,
            INPUTS,
            COUNTERS,
            VERDICT,
            DIGESTS,
            SURPLUS,
            BINDING,
            SPELLINGS,
            NAMES,
            NEGATIVES,
            FOUND,
            EDITS,
            REBUILT_USE,
            EXISTING_USE,
            OWNERSHIP,
            TOKEN_USE,
            WATCHED_ROWS,
            INSERTIONS,
            TOKEN_HOMES,
            FACTS,
            CONSULTED,
            OWNED_LISTS,
            OWNERSHIP_PENDING,
            PINS,
            CMDLINE_SKIPPED,
            RULE_USE,
            BY_OUTCOME,
            INCOMPLETE,
            BASE_IMAGE,
            PENDING_SITES,
            DIFFERING_ROWS,
            SYMBOLS,
            RELAXED,
            OUTCOME_DIGEST,
            FREE_IN,
            SPELLING_ANSWERS,
            LINE_EDITS,
            READ_ONLY_CUTS,
            MADE_BY,
            CAUSES,
            BLAME,
            ONE_SIDED_DERIVED,
            ATTEMPT_BLAME,
            UNCOVERED,
            FRESH_NAME,
            FRESH_NAMES,
        ],
    )?;
    if opened.version < FIRST_READ {
        return Err(crate::wire::Error::new(crate::wire::ErrorKind::UnsupportedVersion, 12, OLDER));
    }
    let end = opened.end;
    let [
        header,
        outcome,
        inputs,
        counters,
        verdict,
        digests,
        surplus,
        binding,
        spellings,
        names,
        negatives,
        found,
        edits,
        rebuilt_use,
        existing_use,
        ownership,
        token_use,
        watched_rows,
        insertions_sec,
        token_homes,
        facts,
        consulted,
        owned_lists,
        ownership_pending,
        pins_sec,
        cmdline_skipped,
        rule_use,
        by_outcome_sec,
        incomplete_sec,
        base_image_sec,
        pending_sites_sec,
        differing_rows_sec,
        symbols_sec,
        relaxed,
        outcome_digest_sec,
        free_in_sec,
        spelling_answers_sec,
        line_edits_sec,
        read_only_cuts,
        made_by,
        causes_sec,
        blame_sec,
        one_sided_derived_sec,
        attempt_blame_sec,
        uncovered_sec,
        fresh_name_sec,
        fresh_batch_sec,
    ] = opened.sections;

    let mut d = super::required(header, end, "shard has no header section")?;
    let observer = d.digest()?;
    let phase = dec_enum(&mut d)?;
    let round = d.uv()?;
    d.finish()?;

    let mut d = super::required(outcome, end, "shard has no outcome section")?;
    let status = dec_enum(&mut d)?;
    let errors = d.uv()?;
    let warnings = d.uv()?;
    let message_at = d.offset();
    let message = d.str()?.to_owned();
    d.finish()?;

    let mut inputs_at = end;
    let mut input_offsets = Vec::new();
    let inputs = match inputs {
        None => None,
        Some(mut d) => {
            inputs_at = d.offset();
            let list = dec_list(&mut d, Some(&mut input_offsets), dec_file_ref)?;
            d.finish()?;
            Some(list)
        }
    };

    let mut d = super::required(counters, end, "shard has no counters section")?;
    let mut counter_offsets = Vec::new();
    let counters = dec_list(&mut d, Some(&mut counter_offsets), |d| {
        Ok(Counter { name: d.str()?.to_owned(), value: d.uv()? })
    })?;
    d.finish()?;

    let (mut edits, edits_at) = match edits {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = edits::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let insertions_at = match insertions_sec {
        None => None,
        Some(mut d) => {
            let (claims, groups, at) = insertions::decode(&mut d)?;
            d.finish()?;
            if claims.is_empty() && groups.is_empty() {
                return Err(malformed(at.section, "an insertions section is empty"));
            }
            let Some(e) = edits.as_mut() else {
                return Err(malformed(
                    at.section,
                    "an insertions section in a shard with no edits section",
                ));
            };
            e.insertions = claims;
            e.insert_groups = groups;
            Some(at)
        }
    };
    let free_in_at = match free_in_sec {
        None => None,
        Some(mut d) => {
            let (f, at) = free_in::decode(&mut d)?;
            d.finish()?;
            let Some(e) = edits.as_mut() else {
                return Err(malformed(at.section, NO_EDITS_FREE_IN));
            };
            e.free_in = Some(f);
            Some(at)
        }
    };
    let (digests, digests_at) = match digests {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = digests::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (verdict, verdict_at) = match verdict {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = verdict::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (surplus, surplus_at) = match surplus {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = agreement::decode_surplus(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (binding, binding_at) = match binding {
        None => (None, 0),
        Some(mut d) => {
            let (v, at) = agreement::decode_binding(&mut d)?;
            d.finish()?;
            (Some(v), at)
        }
    };
    let (mut spellings, mut spellings_at) = match spellings {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = spellings::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    // `incomplete`, id 50 (WP-385): part of `spellings`, never empty.
    if let Some(mut d) = incomplete_sec {
        let (Some(x), Some(o)) = (spellings.as_mut(), spellings_at.as_mut()) else {
            return Err(malformed(
                d.offset(),
                "an incomplete section in a shard with no spellings section",
            ));
        };
        let at = spellings::decode_incomplete(&mut d, x, o)?;
        d.finish()?;
        if x.incomplete.is_empty() {
            return Err(malformed(at, "an incomplete section is empty"));
        }
    }
    let (names, names_at) = match names {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = names::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (negatives, negatives_at) = match negatives {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = negatives::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (rule_use, rule_use_at) = match rule_use {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = agreement::decode_rule_use(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (found, found_at) = match found {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = found::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (rebuilt_use, rebuilt_use_at) = match rebuilt_use {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = rebuilt_use::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (existing_use, existing_use_at) = match existing_use {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = existing_use::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (ownership, ownership_at) = match ownership {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = ownership::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (token_use, token_use_at) = match token_use {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = token_use::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (token_homes, token_homes_at) = match token_homes {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = token_homes::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (watched_rows, watched_rows_at) = match watched_rows {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = watched::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (facts, facts_at) = match facts {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = facts::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (consulted, consulted_at) = match consulted {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = consulted::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (relaxed, relaxed_at) = match relaxed {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = relaxed::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (owned_lists, owned_lists_at) = match owned_lists {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = owned_lists::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (pending_sites, pending_sites_at) = match pending_sites_sec {
        None => (None, 0),
        Some(mut d) => {
            let at = d.offset();
            let id = d.digest()?;
            d.finish()?;
            (Some(id), at)
        }
    };
    let (symbols, symbols_at) = match symbols_sec {
        None => (None, 0),
        Some(mut d) => {
            let at = d.offset();
            let id = d.digest()?;
            d.finish()?;
            (Some(id), at)
        }
    };
    let (outcome_digest, outcome_digest_at) = match outcome_digest_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = outcome_digest::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (spelling_answers, spelling_answers_at) = match spelling_answers_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = spelling_answers::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (differing_rows, differing_rows_at) = match differing_rows_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = differing_rows::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (ownership_pending, ownership_pending_at) = match ownership_pending {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = ownership_pending::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (pins, pins_at) = match pins_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = pins::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (cmdline_skipped, cmdline_skipped_at) = match cmdline_skipped {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = cmdline_skipped::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (read_only_cuts, read_only_cuts_at) = match read_only_cuts {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = read_only_cuts::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (made_by, made_by_at) = match made_by {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = made_by::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (by_outcome, by_outcome_at) = match by_outcome_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = by_outcome::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (fresh_name, fresh_name_at) = match fresh_name_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = fresh_name::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (fresh_names, fresh_batch_at) = match fresh_batch_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = fresh_name::decode_batch(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (line_edits, line_edits_at) = match line_edits_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = line_edits::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (causes, causes_at) = match causes_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = causes::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (mut blame, mut blame_at) = match blame_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = blame::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    if let Some(mut d) = attempt_blame_sec {
        let at = d.offset();
        let (Some(b), Some(o)) = (blame.as_mut(), blame_at.as_mut()) else {
            return Err(malformed(at, "attempt_blame without blame"));
        };
        blame::decode_attempts(&mut d, b, o)?;
        d.finish()?;
        if b.attempts.is_empty() {
            return Err(malformed(at, "empty attempt_blame section"));
        }
    }
    let (base_image, base_image_at) = match base_image_sec {
        None => (None, 0),
        Some(mut d) => {
            let at = d.offset();
            let id = d.digest()?;
            d.finish()?;
            (Some(id), at)
        }
    };
    let (one_sided_derived, one_sided_derived_at) = match one_sided_derived_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = one_sided_derived::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };
    let (uncovered, uncovered_at) = match uncovered_sec {
        None => (None, None),
        Some(mut d) => {
            let (v, at) = uncovered::decode(&mut d)?;
            d.finish()?;
            (Some(v), Some(at))
        }
    };

    let shard = Shard {
        observer,
        phase,
        round,
        outcome: Outcome { status, errors, warnings, message },
        inputs,
        counters,
        digests,
        verdict,
        edits,
        binding,
        rule_use,
        spellings,
        names,
        negatives,
        found,
        rebuilt_use,
        surplus,
        existing_use,
        ownership,
        token_use,
        token_homes,
        watched_rows,
        facts,
        consulted,
        relaxed,
        owned_lists,
        ownership_pending,
        pending_sites,
        differing_rows,
        symbols,
        outcome_digest,
        spelling_answers,
        pins,
        cmdline_skipped,
        read_only_cuts,
        made_by,
        by_outcome,
        causes,
        blame,
        one_sided_derived,
        uncovered,
        fresh_name,
        fresh_names,
        line_edits,
        base_image,
    };
    if let Some((l, what)) = violation(&shard) {
        let at = match l {
            Loc::Message => message_at,
            Loc::Inputs => inputs_at,
            Loc::Input(i) => input_offsets[i],
            Loc::CounterName(i) | Loc::Counter(i) => counter_offsets[i],
            Loc::Digests(l) => digests_at
                .as_ref()
                .map_or_else(|| unreachable!("a digests violation without digests"), |o| o.of(l)),
            Loc::Verdict(l) => verdict_at
                .as_ref()
                .map_or_else(|| unreachable!("a verdict violation without verdict"), |o| o.of(l)),
            Loc::Edits(l) => edits_at
                .as_ref()
                .map_or_else(|| unreachable!("an edits violation without edits"), |o| o.of(l)),
            Loc::Agreement(agreement::Loc::Binding) => binding_at,
            Loc::Agreement(l @ (agreement::Loc::Surplus | agreement::Loc::SurplusEntry(_))) => {
                surplus_at.as_ref().map_or_else(
                    || unreachable!("a surplus violation without surplus"),
                    |o| o.of(l),
                )
            }
            Loc::Agreement(l) => rule_use_at
                .as_ref()
                .map_or_else(|| unreachable!("a rule_use violation without rule_use"), |o| o.of(l)),
            Loc::Spellings(l) => spellings_at.as_ref().map_or_else(
                || unreachable!("a spellings violation without spellings"),
                |o| o.of(l),
            ),
            Loc::Names(l) => names_at
                .as_ref()
                .map_or_else(|| unreachable!("a names violation without names"), |o| o.of(l)),
            Loc::NoNames => digests_at.as_ref().map_or_else(
                || unreachable!("no names section without digests"),
                |o| o.of(digests::Loc::Section),
            ),
            Loc::Negatives(l) => negatives_at.as_ref().map_or_else(
                || unreachable!("a negatives violation without negatives"),
                |o| o.of(l),
            ),
            Loc::Found(l) => found_at
                .as_ref()
                .map_or_else(|| unreachable!("a found violation without found"), |o| o.of(l)),
            Loc::RebuiltUse(l) => rebuilt_use_at.as_ref().map_or_else(
                || unreachable!("a rebuilt_use violation without rebuilt_use"),
                |o| o.of(l),
            ),
            Loc::ExistingUse(l) => existing_use_at.as_ref().map_or_else(
                || unreachable!("an existing_use violation without existing_use"),
                |o| o.of(l),
            ),
            Loc::Ownership(l) => ownership_at.as_ref().map_or_else(
                || unreachable!("an ownership violation without ownership"),
                |o| o.of(l),
            ),
            Loc::TokenUse(l) => token_use_at.as_ref().map_or_else(
                || unreachable!("a token_use violation without token_use"),
                |o| o.of(l),
            ),
            Loc::TokenHomes(l) => token_homes_at.as_ref().map_or_else(
                || unreachable!("a token_homes violation without token_homes"),
                |o| o.of(l),
            ),
            Loc::WatchedRows(l) => watched_rows_at.as_ref().map_or_else(
                || unreachable!("a watched_rows violation without watched_rows"),
                |o| o.of(l),
            ),
            Loc::Insertions(l) => insertions_at.as_ref().map_or_else(
                || unreachable!("an insertions violation without insertions"),
                |o| o.of(l),
            ),
            Loc::FreeIn(l) => free_in_at
                .as_ref()
                .map_or_else(|| unreachable!("a free_in violation without free_in"), |o| o.of(l)),
            Loc::Facts(l) => facts_at
                .as_ref()
                .map_or_else(|| unreachable!("a facts violation without facts"), |o| o.of(l)),
            Loc::Consulted(l) => consulted_at.as_ref().map_or_else(
                || unreachable!("a consulted violation without consulted"),
                |o| o.of(l),
            ),
            Loc::Relaxed(l) => relaxed_at
                .as_ref()
                .map_or_else(|| unreachable!("a relaxed violation without relaxed"), |o| o.of(l)),
            Loc::OwnedLists(l) => owned_lists_at.as_ref().map_or_else(
                || unreachable!("an owned_lists violation without owned_lists"),
                |o| o.of(l),
            ),
            Loc::PendingSites => pending_sites_at,
            Loc::DifferingRows(l) => differing_rows_at.as_ref().map_or_else(
                || unreachable!("a differing_rows violation without differing_rows"),
                |o| o.of(l),
            ),
            Loc::Symbols => symbols_at,
            Loc::OutcomeDigest(l) => outcome_digest_at.as_ref().map_or_else(
                || unreachable!("an outcome_digest violation without outcome_digest"),
                |o| o.of(l),
            ),
            Loc::SpellingAnswers(l) => spelling_answers_at.as_ref().map_or_else(
                || unreachable!("a spelling_answers violation without spelling_answers"),
                |o| o.of(l),
            ),
            Loc::OwnershipPending(l) => ownership_pending_at.as_ref().map_or_else(
                || unreachable!("an ownership_pending violation without ownership_pending"),
                |o| o.of(l),
            ),
            Loc::Pins(l) => pins_at
                .as_ref()
                .map_or_else(|| unreachable!("a pins violation without pins"), |o| o.of(l)),
            Loc::NoPins => edits_at.as_ref().map_or_else(
                || unreachable!("no pins section without edits"),
                |o| o.of(edits::Loc::Section),
            ),
            Loc::CmdlineSkipped(l) => cmdline_skipped_at.as_ref().map_or_else(
                || unreachable!("a cmdline_skipped violation without cmdline_skipped"),
                |o| o.of(l),
            ),
            Loc::ReadOnlyCuts(l) => read_only_cuts_at.as_ref().map_or_else(
                || unreachable!("a read_only_cuts violation without read_only_cuts"),
                |o| o.of(l),
            ),
            Loc::MadeBy(l) => made_by_at
                .as_ref()
                .map_or_else(|| unreachable!("a made_by violation without made_by"), |o| o.of(l)),
            Loc::ByOutcome(l) => by_outcome_at.as_ref().map_or_else(
                || unreachable!("a by_outcome violation without by_outcome"),
                |o| o.of(l),
            ),
            Loc::FreshName => fresh_name_at
                .unwrap_or_else(|| unreachable!("a fresh_name violation without fresh_name")),
            Loc::FreshNames => fresh_batch_at
                .unwrap_or_else(|| unreachable!("a fresh_names violation without fresh_names")),
            Loc::LineEdits(l) => line_edits_at.as_ref().map_or_else(
                || unreachable!("a line_edits violation without line_edits"),
                |o| o.of(l),
            ),
            Loc::Causes(l) => causes_at
                .as_ref()
                .map_or_else(|| unreachable!("a causes violation without causes"), |o| o.of(l)),
            Loc::Blame(l) => blame_at
                .as_ref()
                .map_or_else(|| unreachable!("a blame violation without blame"), |o| o.of(l)),
            Loc::OneSidedDerived(l) => one_sided_derived_at.as_ref().map_or_else(
                || unreachable!("a one_sided_derived violation without one_sided_derived"),
                |o| o.of(l),
            ),
            Loc::Uncovered(l) => uncovered_at.as_ref().map_or_else(
                || unreachable!("an uncovered violation without uncovered"),
                |o| o.of(l),
            ),
            Loc::BaseImage => base_image_at,
        };
        return Err(malformed(at, what));
    }
    Ok((shard, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const SECTION_NAMES: [SectionName; 47] = [
    SectionName { id: HEADER, name: "header", required: true },
    SectionName { id: OUTCOME, name: "outcome", required: true },
    SectionName { id: INPUTS, name: "inputs", required: false },
    SectionName { id: COUNTERS, name: "counters", required: true },
    SectionName { id: VERDICT, name: "verdict", required: false },
    SectionName { id: DIGESTS, name: "digests", required: false },
    SectionName { id: SURPLUS, name: "surplus", required: false },
    SectionName { id: BINDING, name: "binding", required: false },
    SectionName { id: SPELLINGS, name: "spellings", required: false },
    SectionName { id: NAMES, name: "names", required: false },
    SectionName { id: NEGATIVES, name: "negatives", required: false },
    SectionName { id: FOUND, name: "found", required: false },
    SectionName { id: EDITS, name: "edits", required: false },
    SectionName { id: REBUILT_USE, name: "rebuilt_use", required: false },
    SectionName { id: EXISTING_USE, name: "existing_use", required: false },
    SectionName { id: OWNERSHIP, name: "ownership", required: false },
    SectionName { id: TOKEN_USE, name: "token_use", required: false },
    SectionName { id: TOKEN_HOMES, name: "token_homes", required: false },
    SectionName { id: WATCHED_ROWS, name: "watched_rows", required: false },
    SectionName { id: INSERTIONS, name: "insertions", required: false },
    SectionName { id: FACTS, name: "facts", required: false },
    SectionName { id: CONSULTED, name: "consulted", required: false },
    SectionName { id: OWNED_LISTS, name: "owned_lists", required: false },
    SectionName { id: OWNERSHIP_PENDING, name: "ownership_pending", required: false },
    SectionName { id: PINS, name: "pins", required: false },
    SectionName { id: CMDLINE_SKIPPED, name: "cmdline_skipped", required: false },
    SectionName { id: RULE_USE, name: "rule_use", required: false },
    SectionName { id: BY_OUTCOME, name: "by_outcome", required: false },
    SectionName { id: INCOMPLETE, name: "incomplete", required: false },
    SectionName { id: BASE_IMAGE, name: "base_image", required: false },
    SectionName { id: PENDING_SITES, name: "pending_sites", required: false },
    SectionName { id: DIFFERING_ROWS, name: "differing_rows", required: false },
    SectionName { id: SYMBOLS, name: "symbols", required: false },
    SectionName { id: RELAXED, name: "relaxed", required: false },
    SectionName { id: OUTCOME_DIGEST, name: "outcome_digest", required: false },
    SectionName { id: FREE_IN, name: "free_in", required: false },
    SectionName { id: SPELLING_ANSWERS, name: "spelling_answers", required: false },
    SectionName { id: LINE_EDITS, name: "line_edits", required: false },
    SectionName { id: READ_ONLY_CUTS, name: "read_only_cuts", required: false },
    SectionName { id: MADE_BY, name: "made_by", required: false },
    SectionName { id: CAUSES, name: "causes", required: false },
    SectionName { id: BLAME, name: "blame", required: false },
    SectionName { id: ONE_SIDED_DERIVED, name: "one_sided_derived", required: false },
    SectionName { id: ATTEMPT_BLAME, name: "attempt_blame", required: false },
    SectionName { id: UNCOVERED, name: "uncovered", required: false },
    SectionName { id: FRESH_NAME, name: "fresh_name", required: false },
    SectionName { id: FRESH_NAMES, name: "fresh_names", required: false },
];

#[allow(
    clippy::too_many_lines,
    reason = "one entry per section; `pins` (46) beside `read_only_cuts` (64) since the main merge"
)]
pub(super) fn render(s: &Shard, extras: &[Extra<'_>]) -> Value {
    let mut sections = vec![
        (
            "header",
            object(vec![
                ("observer", json_digest(&s.observer)),
                ("phase", json_enum(s.phase)),
                ("round", json_uv(s.round)),
            ]),
        ),
        (
            "outcome",
            object(vec![
                ("status", json_enum(s.outcome.status)),
                ("errors", json_uv(s.outcome.errors)),
                ("warnings", json_uv(s.outcome.warnings)),
                ("message", Value::Str(s.outcome.message.clone())),
            ]),
        ),
    ];
    if let Some(inputs) = &s.inputs {
        sections.push(("inputs", Value::Array(inputs.iter().map(json_file_ref).collect())));
    }
    let counters = s
        .counters
        .iter()
        .map(|c| object(vec![("name", Value::Str(c.name.clone())), ("value", json_uv(c.value))]))
        .collect();
    sections.push(("counters", Value::Array(counters)));
    if let Some(v) = &s.verdict {
        sections.push(("verdict", verdict::render(v)));
    }
    if let Some(d) = &s.digests {
        sections.push(("digests", digests::render(d)));
    }
    if let Some(x) = &s.surplus {
        sections.push(("surplus", agreement::render_surplus(x)));
    }
    if let Some(b) = &s.binding {
        sections.push(("binding", agreement::render_binding(b)));
    }
    if let Some(x) = &s.spellings {
        sections.push(("spellings", spellings::render(x)));
    }
    if let Some(x) = &s.names {
        sections.push(("names", names::render(x)));
    }
    if let Some(x) = &s.negatives {
        sections.push(("negatives", negatives::render(x)));
    }
    if let Some(x) = &s.found {
        sections.push(("found", found::render(x)));
    }
    if let Some(x) = &s.edits {
        sections.push(("edits", edits::render(x)));
    }
    if let Some(x) = &s.rebuilt_use {
        sections.push(("rebuilt_use", rebuilt_use::render(x)));
    }
    if let Some(x) = &s.existing_use {
        sections.push(("existing_use", existing_use::render(x)));
    }
    if let Some(x) = &s.ownership {
        sections.push(("ownership", ownership::render(x)));
    }
    if let Some(x) = &s.token_use {
        sections.push(("token_use", token_use::render(x)));
    }
    if let Some(x) = &s.token_homes {
        sections.push(("token_homes", token_homes::render(x)));
    }
    if let Some(x) = &s.watched_rows {
        sections.push(("watched_rows", watched::render(x)));
    }
    if let Some(x) = &s.edits
        && x.has_insertions()
    {
        sections.push(("insertions", insertions::render(x)));
    }
    if let Some(x) = &s.facts {
        sections.push(("facts", facts::render(x)));
    }
    if let Some(x) = &s.consulted {
        sections.push(("consulted", consulted::render(x)));
    }
    if let Some(x) = &s.owned_lists {
        sections.push(("owned_lists", owned_lists::render(x)));
    }
    if let Some(x) = &s.ownership_pending {
        sections.push(("ownership_pending", ownership_pending::render(x)));
    }
    if let Some(x) = &s.pins {
        sections.push(("pins", pins::render(x)));
    }
    if let Some(x) = &s.cmdline_skipped {
        sections.push(("cmdline_skipped", cmdline_skipped::render(x)));
    }
    if let Some(r) = &s.rule_use {
        sections.push(("rule_use", agreement::render_rule_use(r)));
    }
    if let Some(x) = &s.by_outcome {
        sections.push(("by_outcome", by_outcome::render(x)));
    }
    if let Some(x) = s.spellings.as_ref().filter(|x| !x.incomplete.is_empty()) {
        sections.push(("incomplete", spellings::render_incomplete(x)));
    }
    if let Some(id) = &s.base_image {
        sections.push(("base_image", json_digest(id)));
    }
    if let Some(id) = &s.pending_sites {
        sections.push(("pending_sites", json_digest(id)));
    }
    if let Some(rows) = &s.differing_rows {
        sections.push(("differing_rows", differing_rows::render(rows)));
    }
    if let Some(id) = &s.symbols {
        sections.push(("symbols", json_digest(id)));
    }
    if let Some(x) = &s.relaxed {
        sections.push(("relaxed", relaxed::render(x)));
    }
    if let Some(x) = &s.outcome_digest {
        sections.push(("outcome_digest", outcome_digest::render(x)));
    }
    if let Some(x) = s.edits.as_ref().and_then(|e| e.free_in.as_ref()) {
        sections.push(("free_in", free_in::render(x)));
    }
    if let Some(x) = &s.spelling_answers {
        sections.push(("spelling_answers", spelling_answers::render(x)));
    }
    if let Some(x) = &s.line_edits {
        sections.push(("line_edits", line_edits::render(x)));
    }
    if let Some(x) = &s.read_only_cuts {
        sections.push(("read_only_cuts", read_only_cuts::render(x)));
    }
    if let Some(x) = &s.made_by {
        sections.push(("made_by", made_by::render(x)));
    }
    if let Some(x) = &s.causes {
        sections.push(("causes", causes::render(x)));
    }
    if let Some(x) = &s.blame {
        sections.push(("blame", blame::render(x)));
    }
    if let Some(x) = &s.one_sided_derived {
        sections.push(("one_sided_derived", one_sided_derived::render(x)));
    }
    if let Some(b) = s.blame.as_ref().filter(|b| !b.attempts.is_empty()) {
        sections.push(("attempt_blame", blame::render_attempts(b)));
    }
    if let Some(x) = &s.uncovered {
        sections.push(("uncovered", uncovered::render(x)));
    }
    if let Some(x) = &s.fresh_name {
        sections.push(("fresh_name", fresh_name::render(x)));
    }
    if let Some(x) = &s.fresh_names {
        let list = x.iter().map(fresh_name::render).collect();
        sections.push(("fresh_names", Value::Array(list)));
    }
    render_container(Shard::KIND, Shard::VERSION, &SECTION_NAMES, sections, extras)
}

/// The shard and the unknown ignorable sections of a JSON rendering.
#[allow(clippy::too_many_lines, reason = "one block per section of spec/model.md §8")]
pub(super) fn read(v: &Value) -> JResult<(Shard, OwnedExtras)> {
    let s = read_container(v, Shard::KIND, Shard::VERSION, &SECTION_NAMES)?;
    if s.version < FIRST_READ {
        return Err(At::Root.key("version").error(OLDER));
    }
    let [
        Some(header),
        Some(outcome),
        inputs,
        Some(counters),
        verdict,
        digests,
        surplus,
        binding,
        spellings,
        names,
        negatives,
        found,
        edits,
        rebuilt_use,
        existing_use,
        ownership,
        token_use,
        token_homes,
        watched_rows,
        insertions_sec,
        facts,
        consulted,
        owned_lists,
        ownership_pending,
        pins_sec,
        cmdline_skipped,
        rule_use,
        by_outcome_sec,
        incomplete_sec,
        base_image_sec,
        pending_sites_sec,
        differing_rows_sec,
        symbols_sec,
        relaxed,
        outcome_digest_sec,
        free_in_sec,
        spelling_answers_sec,
        line_edits_sec,
        read_only_cuts,
        made_by,
        causes_sec,
        blame_sec,
        one_sided_derived_sec,
        attempt_blame_sec,
        uncovered_sec,
        fresh_name_sec,
        fresh_batch_sec,
    ] = s.known
    else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");

    let at = sections.key("header");
    let [observer, phase, round] = read_record(header, &at, ["observer", "phase", "round"])?;
    let observer = read_digest(observer, &at.key("observer"))?;
    let phase = read_enum(phase, &at.key("phase"))?;
    let round = read_uv(round, &at.key("round"))?;

    let at = sections.key("outcome");
    let [status, errors, warnings, message] =
        read_record(outcome, &at, ["status", "errors", "warnings", "message"])?;
    let outcome = Outcome {
        status: read_enum(status, &at.key("status"))?,
        errors: read_uv(errors, &at.key("errors"))?,
        warnings: read_uv(warnings, &at.key("warnings"))?,
        message: read_str(message, &at.key("message"))?.to_owned(),
    };

    let inputs =
        inputs.map(|v| read_list(v, &sections.key("inputs"), read_file_ref)).transpose()?;
    let counters = read_list(counters, &sections.key("counters"), |v, at| {
        let [name, value] = read_record(v, at, ["name", "value"])?;
        Ok(Counter {
            name: read_str(name, &at.key("name"))?.to_owned(),
            value: read_uv(value, &at.key("value"))?,
        })
    })?;

    let mut edits = edits.map(|v| edits::read(v, &sections.key("edits"))).transpose()?;
    if let Some(v) = insertions_sec {
        let at_ins = sections.key("insertions");
        let (claims, groups) = insertions::read(v, &at_ins)?;
        if claims.is_empty() && groups.is_empty() {
            return Err(at_ins.error("an insertions section is empty"));
        }
        let Some(e) = edits.as_mut() else {
            return Err(at_ins.error("an insertions section in a shard with no edits section"));
        };
        e.insertions = claims;
        e.insert_groups = groups;
    }
    if let Some(v) = free_in_sec {
        let at = sections.key("free_in");
        let f = free_in::read(v, &at)?;
        let Some(e) = edits.as_mut() else {
            return Err(at.error(NO_EDITS_FREE_IN));
        };
        e.free_in = Some(f);
    }
    let digests = digests.map(|v| digests::read(v, &sections.key("digests"))).transpose()?;
    let verdict = verdict.map(|v| verdict::read(v, &sections.key("verdict"))).transpose()?;
    let surplus =
        surplus.map(|v| agreement::read_surplus(v, &sections.key("surplus"))).transpose()?;
    let binding =
        binding.map(|v| agreement::read_binding(v, &sections.key("binding"))).transpose()?;
    let rule_use =
        rule_use.map(|v| agreement::read_rule_use(v, &sections.key("rule_use"))).transpose()?;
    let mut spellings =
        spellings.map(|v| spellings::read(v, &sections.key("spellings"))).transpose()?;
    // `incomplete`, id 50 (WP-385): part of `spellings`, never empty.
    if let Some(v) = incomplete_sec {
        let at = sections.key("incomplete");
        let list = spellings::read_incomplete(v, &at)?;
        let Some(x) = spellings.as_mut() else {
            return Err(at.error("an incomplete section in a shard with no spellings section"));
        };
        if list.is_empty() {
            return Err(at.error("an incomplete section is empty"));
        }
        x.incomplete = list;
    }
    let names = names.map(|v| names::read(v, &sections.key("names"))).transpose()?;
    let negatives =
        negatives.map(|v| negatives::read(v, &sections.key("negatives"))).transpose()?;
    let found = found.map(|v| found::read(v, &sections.key("found"))).transpose()?;
    let rebuilt_use =
        rebuilt_use.map(|v| rebuilt_use::read(v, &sections.key("rebuilt_use"))).transpose()?;
    let existing_use =
        existing_use.map(|v| existing_use::read(v, &sections.key("existing_use"))).transpose()?;
    let ownership =
        ownership.map(|v| ownership::read(v, &sections.key("ownership"))).transpose()?;
    let token_use =
        token_use.map(|v| token_use::read(v, &sections.key("token_use"))).transpose()?;
    let token_homes =
        token_homes.map(|v| token_homes::read(v, &sections.key("token_homes"))).transpose()?;
    let watched_rows =
        watched_rows.map(|v| watched::read(v, &sections.key("watched_rows"))).transpose()?;
    let facts = facts.map(|v| facts::read(v, &sections.key("facts"))).transpose()?;
    let consulted =
        consulted.map(|v| consulted::read(v, &sections.key("consulted"))).transpose()?;
    let relaxed = relaxed.map(|v| relaxed::read(v, &sections.key("relaxed"))).transpose()?;
    let owned_lists =
        owned_lists.map(|v| owned_lists::read(v, &sections.key("owned_lists"))).transpose()?;
    let pending_sites =
        pending_sites_sec.map(|v| read_digest(v, &sections.key("pending_sites"))).transpose()?;
    let differing_rows = differing_rows_sec
        .map(|v| differing_rows::read(v, &sections.key("differing_rows")))
        .transpose()?;
    let symbols = symbols_sec.map(|v| read_digest(v, &sections.key("symbols"))).transpose()?;
    let outcome_digest = outcome_digest_sec
        .map(|v| outcome_digest::read(v, &sections.key("outcome_digest")))
        .transpose()?;
    let spelling_answers = spelling_answers_sec
        .map(|v| spelling_answers::read(v, &sections.key("spelling_answers")))
        .transpose()?;
    let ownership_pending = ownership_pending
        .map(|v| ownership_pending::read(v, &sections.key("ownership_pending")))
        .transpose()?;
    let pins = pins_sec.map(|v| pins::read(v, &sections.key("pins"))).transpose()?;
    let cmdline_skipped = cmdline_skipped
        .map(|v| cmdline_skipped::read(v, &sections.key("cmdline_skipped")))
        .transpose()?;
    let read_only_cuts = read_only_cuts
        .map(|v| read_only_cuts::read(v, &sections.key("read_only_cuts")))
        .transpose()?;
    let made_by = made_by.map(|v| made_by::read(v, &sections.key("made_by"))).transpose()?;
    let by_outcome =
        by_outcome_sec.map(|v| by_outcome::read(v, &sections.key("by_outcome"))).transpose()?;
    let fresh_name =
        fresh_name_sec.map(|v| fresh_name::read(v, &sections.key("fresh_name"))).transpose()?;
    let fresh_names = fresh_batch_sec
        .map(|v| read_list(v, &sections.key("fresh_names"), fresh_name::read))
        .transpose()?;
    let line_edits =
        line_edits_sec.map(|v| line_edits::read(v, &sections.key("line_edits"))).transpose()?;
    let causes = causes_sec.map(|v| causes::read(v, &sections.key("causes"))).transpose()?;
    let mut blame = blame_sec.map(|v| blame::read(v, &sections.key("blame"))).transpose()?;
    if let Some(v) = attempt_blame_sec {
        let at = sections.key("attempt_blame");
        let Some(b) = blame.as_mut() else {
            return Err(at.error("attempt_blame without blame"));
        };
        b.attempts = blame::read_attempts(v, &at)?;
        if b.attempts.is_empty() {
            return Err(at.error("empty attempt_blame section"));
        }
    }
    let base_image =
        base_image_sec.map(|v| read_digest(v, &sections.key("base_image"))).transpose()?;
    let one_sided_derived = one_sided_derived_sec
        .map(|v| one_sided_derived::read(v, &sections.key("one_sided_derived")))
        .transpose()?;
    let uncovered =
        uncovered_sec.map(|v| uncovered::read(v, &sections.key("uncovered"))).transpose()?;

    let shard = Shard {
        observer,
        phase,
        round,
        outcome,
        inputs,
        counters,
        digests,
        verdict,
        edits,
        binding,
        rule_use,
        spellings,
        names,
        negatives,
        found,
        rebuilt_use,
        surplus,
        existing_use,
        ownership,
        token_use,
        token_homes,
        watched_rows,
        facts,
        consulted,
        relaxed,
        owned_lists,
        ownership_pending,
        pending_sites,
        differing_rows,
        symbols,
        outcome_digest,
        spelling_answers,
        pins,
        cmdline_skipped,
        read_only_cuts,
        made_by,
        by_outcome,
        causes,
        blame,
        one_sided_derived,
        uncovered,
        fresh_name,
        fresh_names,
        line_edits,
        base_image,
    };
    if let Some((l, what)) = violation(&shard) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((shard, s.extras))
}
