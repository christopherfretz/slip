//! The result, kind `RSLT` (`spec/edits.md` §8.5), with its residue
//! (§8.4). Work package WP-061; the order of checks, the messages and the
//! JSON form are `spec/landed/edits/WP-061.md` §4.

use crate::Digest;
use crate::json::Value;
use crate::ownership::Pending;
use crate::result::{
    Category, FailedSpelling, FailedTokenRow, Limit, LimitKind, Residue, RunReason, RunVerdict,
    SCHEME, Spellings, Stale, State, Tally, TokenSummary, Tokens, TransformResult,
    UnparsedObserver, UnwitnessedPattern, Why, Withheld, residue_reasons,
};
use crate::transform::is_file_path;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest,
    json_enum, json_opt, json_uv, malformed, read_bool, read_bytes, read_digest, read_enum,
    read_list, read_opt, read_record, read_str, read_uv,
};
use super::edits::{ascending, enc_opt, record};
use super::{
    At, Extra, JsonFormError, MESSAGE_MAX, OwnedExtras, SectionName, open, read_container,
    render_container, seal,
};

/// The section id (§8.5).
const RESULT: u64 = 1;

impl Enumeration for Category {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (Category::Dependent, 0, "dependent"),
        (Category::NotCompiled, 1, "not_compiled"),
        (Category::NotPlanned, 2, "not_planned"),
        (Category::Mention, 3, "mention"),
    ];
    const UNLISTED: &'static str = "unlisted Category value";
    const EXPECTED: &'static str =
        "expected one of \"dependent\", \"not_compiled\", \"not_planned\", \"mention\"";
}

impl Enumeration for RunVerdict {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (RunVerdict::Verified, 0, "verified"),
        (RunVerdict::NotVerified, 1, "not_verified"),
        (RunVerdict::Incomplete, 2, "incomplete"),
    ];
    const UNLISTED: &'static str = "unlisted RunVerdict value";
    const EXPECTED: &'static str = "expected one of \"verified\", \"not_verified\", \"incomplete\"";
}

impl Enumeration for Why {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(Why::DenotesOther, 0, "denotes_other"), (Why::Unseen, 1, "unseen")];
    const UNLISTED: &'static str = "unlisted why value";
    const EXPECTED: &'static str = "expected one of \"denotes_other\", \"unseen\"";
}

impl Enumeration for State {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (State::Verified, 0, "verified"),
        (State::VerifiedWithResidue, 1, "verified_with_residue"),
        (State::NotVerified, 2, "not_verified"),
        (State::Incomplete, 3, "incomplete"),
        (State::Refused, 4, "refused"),
        (State::VerifiedByOutcome, 5, "verified_by_outcome"),
    ];
    const UNLISTED: &'static str = "unlisted State value";
    const EXPECTED: &'static str = "expected one of \"verified\", \"verified_with_residue\", \
         \"not_verified\", \"incomplete\", \"refused\", \"verified_by_outcome\"";
}

impl Enumeration for RunReason {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (RunReason::NoObserver, 0, "no_observer"),
        (RunReason::Partial, 1, "partial"),
        (RunReason::Stale, 2, "stale"),
        (RunReason::Spelling, 3, "spelling"),
        (RunReason::KeptRejected, 4, "kept_rejected"),
        (RunReason::OwnershipConflict, 5, "ownership_conflict"),
        (RunReason::OwnershipPending, 6, "ownership_pending"),
        (RunReason::PatternPremiseIncomplete, 7, "pattern_premise_incomplete"),
        (RunReason::PatternResidue, 8, "pattern_residue"),
        (RunReason::Unparsed, 9, "unparsed"),
    ];
    const UNLISTED: &'static str = "unlisted RunReason value";
    const EXPECTED: &'static str = "expected one of \"no_observer\", \"partial\", \"stale\", \
         \"spelling\", \"kept_rejected\", \"ownership_conflict\", \"ownership_pending\", \
         \"pattern_premise_incomplete\", \"pattern_residue\", \"unparsed\"";
}

impl Enumeration for Withheld {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (Withheld::NotNamed, 0, "not_named"),
        (Withheld::MapFailed, 1, "map_failed"),
        (Withheld::TreeImage, 2, "tree_image"),
        (Withheld::MainEdited, 3, "main_edited"),
        (Withheld::NoIdentity, 4, "no_identity"),
        (Withheld::UncoveredEdit, 5, "uncovered_edit"),
    ];
    const UNLISTED: &'static str = "unlisted Withheld value";
    const EXPECTED: &'static str = "expected one of \"not_named\", \"map_failed\", \
         \"tree_image\", \"main_edited\", \"no_identity\", \"uncovered_edit\"";
}

impl Withheld {
    /// The name of `spec/verify.md` §7.4, as in JSON and in the output.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl Enumeration for LimitKind {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(LimitKind::OpenConfiguration, 0, "open_configuration")];
    const UNLISTED: &'static str = "unlisted LimitKind value";
    const EXPECTED: &'static str = "expected \"open_configuration\"";
}

impl LimitKind {
    /// Every value, in code order.
    pub const ALL: [LimitKind; 1] = [LimitKind::OpenConfiguration];

    /// The name of `spec/verify.md` §7.4 (`open_configuration`), as in
    /// JSON and in the output.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl Category {
    /// Every value, in code order.
    pub const ALL: [Category; 4] =
        [Category::Dependent, Category::NotCompiled, Category::NotPlanned, Category::Mention];

    /// The name of `spec/edits.md` §8.4 (`dependent`, …), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl RunVerdict {
    /// Every value, in code order.
    pub const ALL: [RunVerdict; 3] =
        [RunVerdict::Verified, RunVerdict::NotVerified, RunVerdict::Incomplete];

    /// The name of `spec/verify.md` §7 (`verified`, …), as in JSON and in
    /// the output.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl Why {
    /// Every value, in code order.
    pub const ALL: [Why; 2] = [Why::DenotesOther, Why::Unseen];

    /// The name of `spec/edits.md` §8.5 (`denotes_other`, `unseen`), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl State {
    /// Every value, in code order.
    pub const ALL: [State; 6] = [
        State::Verified,
        State::VerifiedWithResidue,
        State::NotVerified,
        State::Incomplete,
        State::Refused,
        State::VerifiedByOutcome,
    ];

    /// The name of `spec/edits.md` §8.5 (`verified`, …), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl RunReason {
    /// Every value, in code order.
    pub const ALL: [RunReason; 10] = [
        RunReason::NoObserver,
        RunReason::Partial,
        RunReason::Stale,
        RunReason::Spelling,
        RunReason::KeptRejected,
        RunReason::OwnershipConflict,
        RunReason::OwnershipPending,
        RunReason::PatternPremiseIncomplete,
        RunReason::PatternResidue,
        RunReason::Unparsed,
    ];

    /// The name of `spec/verify.md` §7.4 (`no_observer`, …), as in JSON
    /// and in the output.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

// ---------------------------------------------------------------------------
// Invariants (§8.5, in the order of its sentence)

#[derive(Clone, Copy, Debug)]
enum Loc {
    MapCoverage,
    Scheme,
    Declared,
    Overlay,
    State,
    Verdict,
    Tally(usize),
    Agreement(usize),
    Unused(usize),
    Obligations,
    Failed(usize),
    FailedObservers(usize),
    FailedFirst(usize),
    FailedFound(usize),
    Residue(usize),
    ResidueFile(usize),
    ResidueLo(usize),
    ResidueLine(usize),
    ResidueColumn(usize),
    ResidueReasons(usize),
    Exempt(usize),
    Tokens,
    Token(usize),
    TokenReason(usize),
    TokenFailed(usize),
    TokenFailedObservers(usize),
    UnwitnessedPatterns,
    UnwitnessedPattern(usize),
    UnwitnessedPatternName(usize),
    ByOutcome,
    RunReasons(usize),
    Limit(usize),
    LimitCause(usize, usize),
    LimitLine(usize),
}

const TALLY: [&str; 11] = [
    "selected",
    "unparsed",
    "failed_runs",
    "error_reports",
    "verified",
    "unchanged",
    "mismatch",
    "not_parsed",
    "unverifiable",
    "never_parsed",
    "failed",
];

/// The index in [`TALLY`] of the first field a refused result must have 0 in.
const TALLY_ZERO: usize = 4;

fn tally_fields(t: &Tally) -> [u64; 11] {
    [
        t.selected,
        t.unparsed,
        t.failed_runs,
        t.error_reports,
        t.verified,
        t.unchanged,
        t.mismatch,
        t.not_parsed,
        t.unverifiable,
        t.never_parsed,
        t.failed,
    ]
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.result";
        match self {
            Loc::MapCoverage => format!("{S}.unparsed_observers"),
            Loc::Scheme => format!("{S}.scheme"),
            Loc::Declared => format!("{S}.declared"),
            Loc::Overlay => format!("{S}.overlay"),
            Loc::State => format!("{S}.state"),
            Loc::Verdict => format!("{S}.verdict"),
            Loc::Tally(i) => format!("{S}.tally.{}", TALLY[i]),
            Loc::Agreement(i) => format!("{S}.agreement[{i}]"),
            Loc::Unused(i) => format!("{S}.unused[{i}]"),
            Loc::Obligations => format!("{S}.spellings.obligations"),
            Loc::Failed(i) => format!("{S}.spellings.failed[{i}]"),
            Loc::FailedObservers(i) => format!("{S}.spellings.failed[{i}].observers"),
            Loc::FailedFirst(i) => format!("{S}.spellings.failed[{i}].first"),
            Loc::FailedFound(i) => format!("{S}.spellings.failed[{i}].found"),
            Loc::Residue(i) => format!("{S}.residue[{i}]"),
            Loc::ResidueFile(i) => format!("{S}.residue[{i}].file"),
            Loc::ResidueLo(i) => format!("{S}.residue[{i}].lo"),
            Loc::ResidueLine(i) => format!("{S}.residue[{i}].line"),
            Loc::ResidueColumn(i) => format!("{S}.residue[{i}].column"),
            Loc::ResidueReasons(i) => format!("{S}.residue[{i}].reasons"),
            Loc::Exempt(i) => format!("{S}.exempt[{i}]"),
            Loc::Tokens => format!("{S}.tokens"),
            Loc::Token(i) => format!("{S}.tokens.tokens[{i}]"),
            Loc::TokenReason(i) => format!("{S}.tokens.tokens[{i}].reason"),
            Loc::TokenFailed(i) => format!("{S}.tokens.failed[{i}]"),
            Loc::TokenFailedObservers(i) => format!("{S}.tokens.failed[{i}].observers"),
            Loc::UnwitnessedPatterns => format!("{S}.unwitnessed_patterns"),
            Loc::UnwitnessedPattern(i) => format!("{S}.unwitnessed_patterns[{i}]"),
            Loc::UnwitnessedPatternName(i) => format!("{S}.unwitnessed_patterns[{i}].name"),
            Loc::ByOutcome => format!("{S}.tally.by_outcome"),
            Loc::RunReasons(i) => format!("{S}.run_reasons[{i}]"),
            Loc::Limit(i) => format!("{S}.limits[{i}]"),
            Loc::LimitCause(i, j) => format!("{S}.limits[{i}].causes[{j}]"),
            Loc::LimitLine(i) => format!("{S}.limits[{i}].line"),
        }
    }
}

fn needs_v4(x: &TransformResult) -> bool {
    !x.unwitnessed_patterns.is_empty()
}

fn needs_v3(x: &TransformResult) -> bool {
    !x.tokens.is_empty() || x.residue.iter().any(|r| r.reasons != 0)
}

/// Version 5 (WP-284): only a `verified_by_outcome` result, so every
/// result of another state keeps its bytes and content id.
fn needs_v5(x: &TransformResult) -> bool {
    x.state == State::VerifiedByOutcome
}

/// Version 6 (WP-290): only a result with a limit, so every result
/// without one keeps its bytes and content id.
fn needs_v6(x: &TransformResult) -> bool {
    !x.limits.is_empty()
}

fn needs_v7(x: &TransformResult) -> bool {
    !x.unparsed_observers.is_empty()
        || !x.allowance_unused.is_empty()
        || !x.unverified_by_unparsed.is_empty()
        || x.run_reasons.contains(&RunReason::Unparsed)
}

fn version_of(x: &TransformResult) -> u32 {
    if needs_v7(x) {
        7
    } else if needs_v6(x) {
        6
    } else if needs_v5(x) {
        5
    } else if needs_v4(x) {
        4
    } else if needs_v3(x) {
        3
    } else {
        2
    }
}

/// The first violation: `scheme`, then the invariants of §8.5 in its order
/// (`spec/landed/edits/WP-061.md` §4, rows 6a, 8a, 13 and 14 from
/// `spec/landed/verify/WP-070.md` §1, and tokens/residue reasons from WP-154).
#[allow(clippy::too_many_lines, reason = "one statement per invariant of spec/edits.md §8.5")]
fn violation(x: &TransformResult, version: u32) -> Option<(Loc, &'static str)> {
    if x.scheme != SCHEME {
        return Some((Loc::Scheme, "unknown result scheme"));
    }
    if let Some(i) = (1..x.agreement.len()).find(|&i| {
        (x.agreement[i - 1].rule, x.agreement[i - 1].observer)
            >= (x.agreement[i].rule, x.agreement[i].observer)
    }) {
        return Some((
            Loc::Agreement(i),
            "agreement is not strictly ascending by (rule, observer)",
        ));
    }
    if let Some(i) = ascending(&x.unused) {
        return Some((Loc::Unused(i), "unused is not strictly ascending"));
    }
    if let Some(i) = ascending(&x.exempt) {
        return Some((Loc::Exempt(i), "exempt is not strictly ascending"));
    }
    let f = &x.spellings.failed;
    if let Some(i) = (1..f.len()).find(|&i| f[i - 1].obligation >= f[i].obligation) {
        return Some((Loc::Failed(i), "failed spellings are not strictly ascending by obligation"));
    }
    let len = u64::try_from(f.len()).ok();
    if len.and_then(|n| x.spellings.passed.checked_add(n)) != Some(x.spellings.obligations) {
        return Some((
            Loc::Obligations,
            "passed and the failed spellings do not add up to obligations",
        ));
    }
    // Row 6a: what `why` alone decides of a failed spelling (§8.5): an
    // `unseen` obligation was checked by no observer, a `denotes_other`
    // one failed in at least one, the first of which is named.
    for (i, s) in f.iter().enumerate() {
        let unseen = s.why == Why::Unseen;
        if (s.observers == 0) != unseen {
            return Some((
                Loc::FailedObservers(i),
                "observers is not 0 for unseen or is 0 for denotes_other",
            ));
        }
        if s.first.is_none() != unseen {
            return Some((
                Loc::FailedFirst(i),
                "first is present for unseen or absent for denotes_other",
            ));
        }
        if unseen && s.found.is_some() {
            return Some((Loc::FailedFound(i), "found is present for unseen"));
        }
    }
    let r = &x.residue;
    if let Some(i) = r.iter().position(|e| !is_file_path(&e.file)) {
        return Some((Loc::ResidueFile(i), super::editset::path_what(&r[i].file)));
    }
    if let Some(i) = (1..r.len()).find(|&i| (&r[i - 1].file, r[i - 1].lo) >= (&r[i].file, r[i].lo))
    {
        return Some((Loc::Residue(i), "residue is not strictly ascending by (file, lo)"));
    }
    // Row 8a: a residue entry is a token or a mention, never empty; line
    // and column are 1-based (§8.4).
    for (i, e) in r.iter().enumerate() {
        if e.lo >= e.hi {
            return Some((Loc::ResidueLo(i), "a residue's range is empty"));
        }
        if e.line == 0 {
            return Some((Loc::ResidueLine(i), "a residue's line is 0: lines are 1-based"));
        }
        if e.column == 0 {
            return Some((Loc::ResidueColumn(i), "a residue's column is 0: columns are 1-based"));
        }
        if e.reasons & !residue_reasons::ALL != 0 {
            return Some((Loc::ResidueReasons(i), "residue reasons has a bit above 1 set"));
        }
        if e.reasons != 0 && e.category != Category::Dependent {
            return Some((
                Loc::ResidueReasons(i),
                "residue reasons is non-zero for a category other than dependent",
            ));
        }
    }
    let refused = x.state == State::Refused;
    if x.overlay.is_none() != refused {
        return Some((
            Loc::Overlay,
            "overlay is absent for a state other than refused or present for refused",
        ));
    }
    if x.declared.is_none() != refused {
        return Some((
            Loc::Declared,
            "declared is absent for a state other than refused or present for refused",
        ));
    }
    if refused {
        if x.verdict.is_some() {
            return Some((Loc::Verdict, "a refused result has a verdict"));
        }
        if let Some(i) = (TALLY_ZERO..TALLY.len()).find(|&i| tally_fields(&x.tally)[i] != 0) {
            return Some((Loc::Tally(i), "a refused result has a count of observers verified"));
        }
    }
    // Rows 13 and 14: the tally adds up (§8.5). The seven states are those
    // of the observers the verify phase selected, which are the run's
    // selected observers less the unparsed ones; with no verdict there was
    // no finished verify phase and no state.
    let t = tally_fields(&x.tally);
    let Some(parsed) = x.tally.selected.checked_sub(x.tally.unparsed) else {
        return Some((Loc::Tally(1), "unparsed is more than selected"));
    };
    if x.verdict.is_some() {
        let sum = t[TALLY_ZERO..].iter().try_fold(0u64, |a, &v| a.checked_add(v));
        if sum != Some(parsed) {
            return Some((
                Loc::Tally(TALLY_ZERO),
                "the states of the tally do not add up to selected less unparsed",
            ));
        }
    } else if let Some(i) = (TALLY_ZERO..TALLY.len()).find(|&i| t[i] != 0) {
        return Some((
            Loc::Tally(i),
            "a result without a verdict has a count of observers verified",
        ));
    }
    verdict_violation(x).or_else(|| tokens_violation(x, version))
}

fn tokens_violation(x: &TransformResult, version: u32) -> Option<(Loc, &'static str)> {
    let ts = &x.tokens.tokens;
    // Row 4 retains the by-outcome state even with row 5's residue.
    // Multiple post-image landings can share one listed source edit.
    let labelled = x.state == State::VerifiedByOutcome
        && x.residue.iter().any(|r| r.reasons == residue_reasons::NOT_INSTANTIATED);
    for (i, t) in ts.iter().enumerate() {
        if i > 0 && ts[i - 1].token >= t.token {
            return Some((Loc::Token(i), "tokens are not strictly ascending by token"));
        }
        let Some(good) = t.vouched.checked_add(t.covered).filter(|&s| s <= t.read) else {
            return Some((Loc::Token(i), "vouched and covered exceed read"));
        };
        let unvouched = t.read - good;
        if t.not_instantiated > unvouched
            || t.outcome_only > unvouched
            || t.not_instantiated.saturating_add(t.outcome_only) < unvouched
        {
            return Some((
                Loc::Token(i),
                "not_instantiated and outcome_only do not match unvouched observers",
            ));
        }
        if (t.outcome_only == 0) != t.reason.is_empty() {
            return Some((
                Loc::TokenReason(i),
                "reason is present without outcome_only or absent with it",
            ));
        }
        if unvouched != 0
            && (x.state == State::Verified
                || (x.state == State::VerifiedByOutcome && (!labelled || t.outcome_only != 0)))
        {
            return Some((
                Loc::Token(i),
                "a verified result has a token that is not vouched or covered",
            ));
        }
    }
    let fr = &x.tokens.failed;
    for (i, f) in fr.iter().enumerate() {
        if i > 0 {
            let p = &fr[i - 1];
            if (p.token, p.spec, &p.spec_name, p.found, &p.name)
                >= (f.token, f.spec, &f.spec_name, f.found, &f.name)
            {
                return Some((Loc::TokenFailed(i), "failed token rows are not strictly ascending"));
            }
        }
        if f.observers == 0 {
            return Some((Loc::TokenFailedObservers(i), "failed token row observers is 0"));
        }
        if ts.binary_search_by_key(&f.token, |t| t.token).is_err() {
            return Some((Loc::TokenFailed(i), "failed token row names a token with no summary"));
        }
    }
    if version == 3 && !needs_v3(x) {
        return Some((Loc::Tokens, "a version 3 result has no token and no residue reason"));
    }
    if version < 3 && needs_v3(x) {
        return Some((Loc::Tokens, "a version 2 result has a token or residue reason"));
    }
    let up = &x.unwitnessed_patterns;
    for (i, u) in up.iter().enumerate() {
        if i > 0 {
            let p = &up[i - 1];
            if (p.key, p.index, &p.file, &p.name) >= (u.key, u.index, &u.file, &u.name) {
                return Some((
                    Loc::UnwitnessedPattern(i),
                    "unwitnessed patterns are not strictly ascending by (key, index, file, name)",
                ));
            }
        }
        if u.name.len() > MESSAGE_MAX {
            return Some((
                Loc::UnwitnessedPatternName(i),
                "unwitnessed pattern name is longer than 4096 bytes",
            ));
        }
    }
    if version == 4 && !needs_v4(x) {
        return Some((Loc::UnwitnessedPatterns, "a version 4 result has no unwitnessed pattern"));
    }
    if version < 4 && needs_v4(x) {
        return Some((
            Loc::UnwitnessedPatterns,
            "a version below 4 result has an unwitnessed pattern",
        ));
    }
    by_outcome_violation(x, version)
}

/// What version 5 adds (`spec/edits.md` §8.5, WP-284): `tally.by_outcome`
/// counts `mismatch` observers, and only a `verified_by_outcome` result
/// has one; `run_reasons` is strictly ascending; a result of a lower
/// version has neither, and only a `verified_by_outcome` result is of
/// version 5.
fn by_outcome_violation(x: &TransformResult, version: u32) -> Option<(Loc, &'static str)> {
    let rr = &x.run_reasons;
    if let Some(i) = (1..rr.len()).find(|&i| rr[i - 1] >= rr[i]) {
        return Some((Loc::RunReasons(i), "run reasons are not strictly ascending"));
    }
    if x.tally.by_outcome > x.tally.mismatch {
        return Some((Loc::ByOutcome, "by_outcome is more than mismatch"));
    }
    if x.tally.by_outcome != 0 && x.state != State::VerifiedByOutcome {
        return Some((Loc::ByOutcome, "a result not verified by outcome has a by_outcome count"));
    }
    if version < 5 && !rr.is_empty() {
        return Some((Loc::RunReasons(0), "a version below 5 result has a run reason"));
    }
    if version == 5 && !needs_v5(x) {
        return Some((Loc::State, "a version 5 result is not verified by outcome"));
    }
    if version < 5 && needs_v5(x) {
        return Some((Loc::State, "a version below 5 result is verified by outcome"));
    }
    if !needs_v5(x) && !rr.is_empty() {
        return Some((Loc::RunReasons(0), "a result not verified by outcome has a run reason"));
    }
    limits_violation(x, version).or_else(|| coverage_violation(x, version))
}

fn coverage_violation(x: &TransformResult, version: u32) -> Option<(Loc, &'static str)> {
    if (version >= 7) != needs_v7(x) {
        return Some((Loc::MapCoverage, "map coverage does not match the version"));
    }
    if version < 7 {
        return None;
    }
    let rows = &x.unparsed_observers;
    if rows.len() as u64 != x.tally.unparsed {
        return Some((Loc::MapCoverage, "unparsed count differs from named observers"));
    }
    let mut ids = std::collections::BTreeSet::new();
    if rows.iter().any(|r| {
        !ids.insert(r.observer)
            || !is_file_path(&r.main)
            || r.diagnostic.is_empty()
            || r.diagnostic.len() > MESSAGE_MAX
    }) {
        return Some((Loc::MapCoverage, "invalid or repeated unparsed observer"));
    }
    let allowed = rows.iter().all(UnparsedObserver::allowed)
        && (!rows.is_empty() || !x.allowance_unused.is_empty());
    if x.allow_unparsed != allowed {
        return Some((Loc::MapCoverage, "allowance does not match named observers"));
    }
    for paths in [&x.allowance_unused, &x.unverified_by_unparsed] {
        if ascending(paths).is_some() || paths.iter().any(|p| !is_file_path(p)) {
            return Some((
                Loc::MapCoverage,
                "map coverage paths must be ordered, unique file paths",
            ));
        }
    }
    if rows.is_empty() && !x.unverified_by_unparsed.is_empty() {
        return Some((Loc::MapCoverage, "unverified file without an unparsed observer"));
    }
    if !x.unverified_by_unparsed.is_empty() && rows.iter().any(UnparsedObserver::allowed) {
        return Some((Loc::MapCoverage, "an allowance is usable beside an unverified edit"));
    }
    if x.unverified_by_unparsed.is_empty()
        && rows
            .iter()
            .any(|r| matches!(r.withheld, Some(Withheld::MainEdited | Withheld::UncoveredEdit)))
    {
        return Some((Loc::MapCoverage, "an allowance withheld for an edit names no edited file"));
    }
    None
}

/// What version 6 adds (`spec/edits.md` §8.5, WP-290): `limits`, strictly
/// ascending by `(kind, observer)`, each with the invariants of section 44
/// (`spec/model.md` §8: at least one cause, each 1 to 4096 bytes, strictly
/// ascending; `line` 0 exactly when `column` is 0); a result of a lower
/// version, or without a verdict (no run report), has none, and only a
/// result with one is of version 6.
fn limits_violation(x: &TransformResult, version: u32) -> Option<(Loc, &'static str)> {
    let l = &x.limits;
    if version < 6 && !l.is_empty() {
        return Some((Loc::Limit(0), "a version below 6 result has a limit"));
    }
    if version == 6 && l.is_empty() {
        return Some((Loc::Limit(0), "a version 6 result has no limit"));
    }
    if x.verdict.is_none() && !l.is_empty() {
        return Some((Loc::Limit(0), "a result without a verdict has a limit"));
    }
    if let Some(i) =
        (1..l.len()).find(|&i| (l[i - 1].kind, l[i - 1].observer) >= (l[i].kind, l[i].observer))
    {
        return Some((Loc::Limit(i), "limits are not strictly ascending by kind and observer"));
    }
    for (i, e) in l.iter().enumerate() {
        let p = &e.pending;
        if p.causes.is_empty() {
            return Some((Loc::Limit(i), "a limit with no cause"));
        }
        if let Some(j) = p.causes.iter().position(String::is_empty) {
            return Some((Loc::LimitCause(i, j), "an empty cause"));
        }
        if let Some(j) = p.causes.iter().position(|c| c.len() > MESSAGE_MAX) {
            return Some((Loc::LimitCause(i, j), "longer than 4096 bytes"));
        }
        if let Some(j) = (1..p.causes.len()).find(|&j| p.causes[j - 1] >= p.causes[j]) {
            return Some((Loc::LimitCause(i, j), "causes are not strictly ascending"));
        }
        if (p.line == 0) != (p.column == 0) {
            return Some((
                Loc::LimitLine(i),
                "line is 0 and column is not, or column is 0 and line is not",
            ));
        }
    }
    None
}

/// Rows 15 to 17 (`spec/landed/verify/WP-070.md` §1): what the file alone
/// decides of the verdict and the state (§8.5, `verify.md` §9.2, §9.3).
fn verdict_violation(x: &TransformResult) -> Option<(Loc, &'static str)> {
    // Row 15: a stale pair is one with `direct` or `kept_via` not 0
    // (verify.md §9.2).
    if let Some(i) = x.agreement.iter().position(|s| s.direct == 0 && s.kept_via == 0) {
        return Some((Loc::Agreement(i), "a stale pair has direct and kept_via both 0"));
    }
    // Row 16: the verdict `verified` has no stale pair, no failed
    // obligation and no failed token row (verify.md §9.3, WP-154 §5.5).
    if x.verdict == Some(RunVerdict::Verified) {
        if !x.agreement.is_empty() {
            return Some((Loc::Agreement(0), "a verified verdict has a stale pair"));
        }
        if !x.spellings.failed.is_empty() {
            return Some((Loc::Failed(0), "a verified verdict has a failed spelling"));
        }
        if !x.tokens.failed.is_empty() {
            return Some((Loc::TokenFailed(0), "a verified verdict has a failed token row"));
        }
    }
    // Row 17: the state against the verdict (rows 2 to 5 of §8.5).
    let unparsed_bars = x.tally.unparsed != 0 && !x.allow_unparsed;
    let barred = unparsed_bars;
    let verified = x.verdict == Some(RunVerdict::Verified);
    let contradicts = match x.state {
        State::Verified | State::VerifiedWithResidue => !verified || barred,
        State::VerifiedByOutcome => x.verdict != Some(RunVerdict::NotVerified) || barred,
        State::NotVerified => x.verdict != Some(RunVerdict::NotVerified),
        State::Incomplete => x.verdict == Some(RunVerdict::NotVerified) || (verified && !barred),
        State::Refused => false,
    };
    if contradicts {
        return Some((Loc::State, "the state is not the one the verdict and the tally give"));
    }
    let residue = x.residue.iter().any(|r| r.category != Category::Mention)
        || !x.unwitnessed_patterns.is_empty();
    if x.state == State::Verified
        && (residue || x.tally.failed_runs != 0 || x.tally.error_reports != 0)
    {
        return Some((Loc::State, "a verified result has residue, a failed run or an error"));
    }
    None
}

pub(super) fn check(x: &TransformResult) -> std::result::Result<(), (String, &'static str)> {
    violation(x, version_of(x)).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(x: &TransformResult, extras: &[Extra<'_>]) -> Vec<u8> {
    let version = version_of(x);
    let mut e = Encoder::new();
    e.uv(x.scheme).digest(&x.plan).uv(x.round).digest(&x.transform).digest(&x.edits);
    enc_opt(&mut e, x.declared.as_ref(), |e, d| {
        e.digest(d);
    });
    enc_opt(&mut e, x.overlay.as_ref(), |e, d| {
        e.digest(d);
    });
    enc_enum(&mut e, x.state);
    e.bool(x.partial).bool(x.allow_unparsed);
    enc_opt(&mut e, x.verdict.as_ref(), |e, v| enc_enum(e, *v));
    for v in tally_fields(&x.tally) {
        e.uv(v);
    }
    e.count(x.agreement.len());
    for s in &x.agreement {
        e.uv(s.rule).digest(&s.observer).uv(s.direct).uv(s.kept_via);
    }
    e.count(x.unused.len());
    for &u in &x.unused {
        e.uv(u);
    }
    let s = &x.spellings;
    e.uv(s.obligations).uv(s.passed).count(s.failed.len());
    for f in &s.failed {
        e.uv(f.obligation);
        enc_enum(&mut e, f.why);
        e.uv(f.observers);
        enc_opt(&mut e, f.first.as_ref(), |e, d| {
            e.digest(d);
        });
        enc_opt(&mut e, f.found.as_ref(), |e, d| {
            e.digest(d);
        });
        e.str(&f.name);
    }
    e.count(x.residue.len());
    for r in &x.residue {
        enc_enum(&mut e, r.category);
        e.bytes(&r.file).uv(r.lo).uv(r.hi).uv(r.line).uv(r.column);
        if version >= 3 {
            e.uv(r.reasons);
        }
    }
    e.count(x.exempt.len());
    for k in &x.exempt {
        e.digest(k);
    }
    if version >= 3 {
        e.count(x.tokens.tokens.len());
        for t in &x.tokens.tokens {
            e.uv(t.token)
                .uv(t.read)
                .uv(t.vouched)
                .uv(t.covered)
                .uv(t.not_instantiated)
                .uv(t.outcome_only)
                .str(&t.reason);
        }
        e.count(x.tokens.failed.len());
        for f in &x.tokens.failed {
            e.uv(f.token);
            enc_opt(&mut e, f.spec.as_ref(), |e, d| {
                e.digest(d);
            });
            e.str(&f.spec_name);
            enc_opt(&mut e, f.found.as_ref(), |e, d| {
                e.digest(d);
            });
            e.str(&f.name).uv(f.observers).digest(&f.first);
        }
    }
    if version >= 4 {
        e.count(x.unwitnessed_patterns.len());
        for u in &x.unwitnessed_patterns {
            e.digest(&u.key).bytes(&u.file).str(&u.name).uv(u.index);
        }
    }
    if version >= 5 {
        e.uv(x.tally.by_outcome).count(x.run_reasons.len());
        for &r in &x.run_reasons {
            enc_enum(&mut e, r);
        }
    }
    encode_limits(&mut e, x, version);
    seal(TransformResult::KIND, version, &[(RESULT, e.as_bytes())], extras)
}

fn encode_limits(e: &mut Encoder, x: &TransformResult, version: u32) {
    if version >= 6 {
        e.count(x.limits.len());
        for l in &x.limits {
            enc_enum(e, l.kind);
            e.digest(&l.observer).count(l.pending.causes.len());
            for c in &l.pending.causes {
                e.str(c);
            }
            e.bytes(&l.pending.file).uv(l.pending.line).uv(l.pending.column);
        }
    }
    if version >= 7 {
        e.count(x.unparsed_observers.len());
        for row in &x.unparsed_observers {
            e.digest(&row.observer).bytes(&row.main).str(&row.diagnostic);
            enc_opt(e, row.withheld.as_ref(), |e, why| enc_enum(e, *why));
        }
        for paths in [&x.allowance_unused, &x.unverified_by_unparsed] {
            e.count(paths.len());
            for path in paths {
                e.bytes(path);
            }
        }
    }
}

#[derive(Default)]
struct Offsets {
    coverage_at: usize,
    scheme: usize,
    declared: usize,
    overlay: usize,
    state: usize,
    verdict: usize,
    tally: Vec<usize>,
    agreement: Vec<usize>,
    unused: Vec<usize>,
    obligations: usize,
    failed: Vec<usize>,
    /// Per failed spelling: `observers`, `first`, `found`.
    failed_fields: Vec<[usize; 3]>,
    /// Per residue entry: its start, `file`, `lo`, `line`, `column`, `reasons`.
    residue: Vec<[usize; 6]>,
    exempt: Vec<usize>,
    tokens: usize,
    token: Vec<[usize; 2]>,
    token_failed: Vec<[usize; 2]>,
    unwitnessed_patterns: usize,
    unwitnessed_pattern: Vec<[usize; 2]>,
    by_outcome: usize,
    run_reasons: Vec<usize>,
    /// Where `limits` starts (where it would, below version 6).
    limits_at: usize,
    /// Per limit: its start, then per cause its start, and `line`.
    limits: Vec<(usize, Vec<usize>, usize)>,
}

impl Offsets {
    fn of(&self, l: Loc) -> usize {
        match l {
            Loc::MapCoverage => self.coverage_at,
            Loc::Scheme => self.scheme,
            Loc::Declared => self.declared,
            Loc::Overlay => self.overlay,
            Loc::State => self.state,
            Loc::Verdict => self.verdict,
            Loc::Tally(i) => self.tally[i],
            Loc::Agreement(i) => self.agreement[i],
            Loc::Unused(i) => self.unused[i],
            Loc::Obligations => self.obligations,
            Loc::Failed(i) => self.failed[i],
            Loc::FailedObservers(i) => self.failed_fields[i][0],
            Loc::FailedFirst(i) => self.failed_fields[i][1],
            Loc::FailedFound(i) => self.failed_fields[i][2],
            Loc::Residue(i) => self.residue[i][0],
            Loc::ResidueFile(i) => self.residue[i][1],
            Loc::ResidueLo(i) => self.residue[i][2],
            Loc::ResidueLine(i) => self.residue[i][3],
            Loc::ResidueColumn(i) => self.residue[i][4],
            Loc::ResidueReasons(i) => self.residue[i][5],
            Loc::Exempt(i) => self.exempt[i],
            Loc::Tokens => self.tokens,
            Loc::Token(i) => self.token[i][0],
            Loc::TokenReason(i) => self.token[i][1],
            Loc::TokenFailed(i) => self.token_failed[i][0],
            Loc::TokenFailedObservers(i) => self.token_failed[i][1],
            Loc::UnwitnessedPatterns => self.unwitnessed_patterns,
            Loc::UnwitnessedPattern(i) => self.unwitnessed_pattern[i][0],
            Loc::UnwitnessedPatternName(i) => self.unwitnessed_pattern[i][1],
            Loc::ByOutcome => self.by_outcome,
            // A version below 5 has no list: its first element is where
            // it would start.
            Loc::RunReasons(i) => self.run_reasons.get(i).copied().unwrap_or(self.by_outcome),
            Loc::Limit(i) => self.limits.get(i).map_or(self.limits_at, |l| l.0),
            Loc::LimitCause(i, j) => self.limits[i].1[j],
            Loc::LimitLine(i) => self.limits[i].2,
        }
    }
}

fn dec_opt_digest(d: &mut Decoder<'_>) -> Result<Option<Digest>> {
    dec_opt(d, Decoder::digest)
}

/// The first version read: version 2 (WP-111) added `kept_via` to a
/// stale pair and dropped `unchecked`, and no reader of version 1 is kept
/// before a release (`spec/edits.md` §8.5).
const SINCE: u32 = 2;

/// The message of a version this reader no longer reads.
const OLD_VERSION: &str = "container version older than supported";

/// The result, its unknown ignorable sections and its content id.
#[allow(clippy::too_many_lines, reason = "one statement per field of spec/edits.md §8.5")]
pub(super) fn decode(bytes: &[u8]) -> Result<(TransformResult, Vec<Extra<'_>>, Digest)> {
    let opened = open(bytes, TransformResult::KIND, TransformResult::VERSION, [RESULT])?;
    if opened.version < SINCE {
        return Err(Error::new(ErrorKind::UnsupportedVersion, 12, OLD_VERSION));
    }
    let [section] = opened.sections;
    let mut section = super::required(section, opened.end, "result has no result section")?;
    let d = &mut section;
    let mut o = Offsets { scheme: d.offset(), ..Offsets::default() };
    let scheme = d.uv()?;
    let plan = d.digest()?;
    let round = d.uv()?;
    let transform = d.digest()?;
    let edits = d.digest()?;
    o.declared = d.offset();
    let declared = dec_opt_digest(d)?;
    o.overlay = d.offset();
    let overlay = dec_opt_digest(d)?;
    o.state = d.offset();
    let state = dec_enum(d)?;
    let partial = d.bool()?;
    let allow_unparsed = d.bool()?;
    o.verdict = d.offset();
    let verdict = dec_opt(d, dec_enum)?;
    let mut t = [0u64; 11];
    for v in &mut t {
        o.tally.push(d.offset());
        *v = d.uv()?;
    }
    let [
        selected,
        unparsed,
        failed_runs,
        error_reports,
        verified,
        unchanged,
        mismatch,
        not_parsed,
        unverifiable,
        never_parsed,
        failed,
    ] = t;
    let tally = Tally {
        selected,
        unparsed,
        failed_runs,
        error_reports,
        verified,
        unchanged,
        mismatch,
        not_parsed,
        unverifiable,
        never_parsed,
        failed,
        by_outcome: 0,
    };
    let agreement = dec_list(d, Some(&mut o.agreement), |d| {
        Ok(Stale { rule: d.uv()?, observer: d.digest()?, direct: d.uv()?, kept_via: d.uv()? })
    })?;
    let unused = dec_list(d, Some(&mut o.unused), Decoder::uv)?;
    o.obligations = d.offset();
    let obligations = d.uv()?;
    let passed = d.uv()?;
    let mut failed_fields = Vec::new();
    let failed = dec_list(d, Some(&mut o.failed), |d| {
        let obligation = d.uv()?;
        let why = dec_enum(d)?;
        let at_observers = d.offset();
        let observers = d.uv()?;
        let at_first = d.offset();
        let first = dec_opt_digest(d)?;
        let at_found = d.offset();
        let found = dec_opt_digest(d)?;
        failed_fields.push([at_observers, at_first, at_found]);
        Ok(FailedSpelling { obligation, why, observers, first, found, name: d.str()?.to_owned() })
    })?;
    o.failed_fields = failed_fields;
    let residue = dec_list(d, None, |d| {
        let start = d.offset();
        let category = dec_enum(d)?;
        let file_at = d.offset();
        let file = d.bytes()?.to_vec();
        let lo_at = d.offset();
        let lo = d.uv()?;
        let hi = d.uv()?;
        let line_at = d.offset();
        let line = d.uv()?;
        let column_at = d.offset();
        let column = d.uv()?;
        let reasons_at = d.offset();
        let reasons = if opened.version >= 3 { d.uv()? } else { 0 };
        o.residue.push([start, file_at, lo_at, line_at, column_at, reasons_at]);
        Ok(Residue { category, file, lo, hi, line, column, reasons })
    })?;
    let exempt = dec_list(d, Some(&mut o.exempt), Decoder::digest)?;
    o.tokens = d.offset();
    let tokens = if opened.version >= 3 {
        let tokens = dec_list(d, None, |d| {
            let start = d.offset();
            let token = d.uv()?;
            let read = d.uv()?;
            let vouched = d.uv()?;
            let covered = d.uv()?;
            let not_instantiated = d.uv()?;
            let outcome_only = d.uv()?;
            let reason_at = d.offset();
            let reason = d.str()?.to_owned();
            o.token.push([start, reason_at]);
            Ok(TokenSummary {
                token,
                read,
                vouched,
                covered,
                not_instantiated,
                outcome_only,
                reason,
            })
        })?;
        let failed = dec_list(d, None, |d| {
            let start = d.offset();
            let token = d.uv()?;
            let spec = dec_opt_digest(d)?;
            let spec_name = d.str()?.to_owned();
            let found = dec_opt_digest(d)?;
            let name = d.str()?.to_owned();
            let obs_at = d.offset();
            let observers = d.uv()?;
            let first = d.digest()?;
            o.token_failed.push([start, obs_at]);
            Ok(FailedTokenRow { token, spec, spec_name, found, name, observers, first })
        })?;
        Tokens { tokens, failed }
    } else {
        Tokens::default()
    };
    o.unwitnessed_patterns = d.offset();
    let unwitnessed_patterns = if opened.version >= 4 {
        dec_list(d, None, |d| {
            let start = d.offset();
            let key = d.digest()?;
            let file = d.bytes()?.to_vec();
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            let index = d.uv()?;
            o.unwitnessed_pattern.push([start, name_at]);
            Ok(UnwitnessedPattern { key, file, name, index })
        })?
    } else {
        Vec::new()
    };
    o.by_outcome = d.offset();
    let (by_outcome, run_reasons) = if opened.version >= 5 {
        let n = d.uv()?;
        (n, dec_list(d, Some(&mut o.run_reasons), dec_enum)?)
    } else {
        (0, Vec::new())
    };
    o.limits_at = d.offset();
    let limits = if opened.version >= 6 {
        dec_list(d, None, |d| {
            let start = d.offset();
            let kind = dec_enum(d)?;
            let observer = d.digest()?;
            let mut causes_at = Vec::new();
            let causes = dec_list(d, Some(&mut causes_at), |d| d.str().map(str::to_owned))?;
            let file = d.bytes()?.to_vec();
            let line_at = d.offset();
            let line = d.uv()?;
            let column = d.uv()?;
            o.limits.push((start, causes_at, line_at));
            Ok(Limit { kind, observer, pending: Pending { causes, file, line, column } })
        })?
    } else {
        Vec::new()
    };
    o.coverage_at = d.offset();
    let (unparsed_observers, allowance_unused, unverified_by_unparsed) = if opened.version >= 7 {
        let rows = dec_list(d, None, |d| {
            Ok(UnparsedObserver {
                observer: d.digest()?,
                main: d.bytes()?.to_vec(),
                diagnostic: d.str()?.to_owned(),
                withheld: dec_opt(d, dec_enum)?,
            })
        })?;
        let unused = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        let unverified = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        (rows, unused, unverified)
    } else {
        Default::default()
    };
    section.finish()?;
    let x = TransformResult {
        unparsed_observers,
        allowance_unused,
        unverified_by_unparsed,
        scheme,
        plan,
        round,
        transform,
        edits,
        declared,
        overlay,
        state,
        partial,
        allow_unparsed,
        verdict,
        tally,
        agreement,
        unused,
        spellings: Spellings { obligations, passed, failed },
        residue,
        exempt,
        tokens,
        unwitnessed_patterns,
        run_reasons,
        limits,
    };
    let x = TransformResult { tally: Tally { by_outcome, ..x.tally }, ..x };
    if let Some((l, what)) = violation(&x, opened.version) {
        return Err(malformed(o.of(l), what));
    }
    Ok((x, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 1] = [SectionName { id: RESULT, name: "result", required: true }];

const FIELDS: [&str; 17] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
];
const FIELDS_V3: [&str; 18] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
    "tokens",
];
const FIELDS_V4: [&str; 19] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
    "tokens",
    "unwitnessed_patterns",
];
const FIELDS_V5: [&str; 20] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
    "tokens",
    "unwitnessed_patterns",
    "run_reasons",
];
const FIELDS_V6: [&str; 21] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
    "tokens",
    "unwitnessed_patterns",
    "run_reasons",
    "limits",
];
const FIELDS_V7: [&str; 25] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "edits",
    "declared",
    "overlay",
    "state",
    "partial",
    "allow_unparsed",
    "verdict",
    "tally",
    "agreement",
    "unused",
    "spellings",
    "residue",
    "exempt",
    "tokens",
    "unwitnessed_patterns",
    "run_reasons",
    "limits",
    "unparsed_observers",
    "unparsed_allowed",
    "allowance_unused",
    "unverified_by_unparsed",
];
const MAP_ROW: [&str; 5] = ["observer", "main", "diagnostic", "state", "reason"];
const LIMIT: [&str; 6] = ["limit", "observer", "causes", "file", "line", "column"];
/// The tally of version 5: [`TALLY`] and `by_outcome`.
const TALLY_V5: [&str; 12] = [
    "selected",
    "unparsed",
    "failed_runs",
    "error_reports",
    "verified",
    "unchanged",
    "mismatch",
    "not_parsed",
    "unverifiable",
    "never_parsed",
    "failed",
    "by_outcome",
];
const UNWITNESSED_PATTERN: [&str; 4] = ["key", "file", "name", "index"];
const STALE: [&str; 4] = ["rule", "observer", "direct", "kept_via"];
const SPELLINGS: [&str; 3] = ["obligations", "passed", "failed"];
const FAILED: [&str; 6] = ["obligation", "why", "observers", "first", "found", "name"];
const RESIDUE: [&str; 6] = ["category", "file", "lo", "hi", "line", "column"];
const RESIDUE_V3: [&str; 7] = ["category", "file", "lo", "hi", "line", "column", "reasons"];
const TOKENS_FIELDS: [&str; 2] = ["tokens", "failed"];
const TOKEN_SUMMARY: [&str; 7] =
    ["token", "read", "vouched", "covered", "not_instantiated", "outcome_only", "reason"];
const FAILED_TOKEN_ROW: [&str; 7] =
    ["token", "spec", "spec_name", "found", "name", "observers", "first"];

#[allow(clippy::too_many_lines, reason = "one block per field of spec/edits.md §8.5")]
pub(super) fn render(x: &TransformResult, extras: &[Extra<'_>]) -> Value {
    let version = version_of(x);
    let s = &x.spellings;
    let failed = s
        .failed
        .iter()
        .map(|f| {
            record(
                FAILED,
                [
                    json_uv(f.obligation),
                    json_enum(f.why),
                    json_uv(f.observers),
                    json_opt(f.first.as_ref(), json_digest),
                    json_opt(f.found.as_ref(), json_digest),
                    Value::Str(f.name.clone()),
                ],
            )
        })
        .collect();
    let residue = Value::Array(
        x.residue
            .iter()
            .map(|r| {
                let mut fields = vec![
                    ("category", json_enum(r.category)),
                    ("file", json_bytes(&r.file)),
                    ("lo", json_uv(r.lo)),
                    ("hi", json_uv(r.hi)),
                    ("line", json_uv(r.line)),
                    ("column", json_uv(r.column)),
                ];
                if version >= 3 {
                    fields.push(("reasons", json_uv(r.reasons)));
                }
                super::common::object(fields)
            })
            .collect(),
    );
    let mut members: Vec<(&str, Value)> = FIELDS
        .into_iter()
        .zip([
            json_uv(x.scheme),
            json_digest(&x.plan),
            json_uv(x.round),
            json_digest(&x.transform),
            json_digest(&x.edits),
            json_opt(x.declared.as_ref(), json_digest),
            json_opt(x.overlay.as_ref(), json_digest),
            json_enum(x.state),
            Value::Bool(x.partial),
            Value::Bool(x.allow_unparsed),
            json_opt(x.verdict.as_ref(), |&v| json_enum(v)),
            if version >= 5 {
                let t = tally_fields(&x.tally);
                let mut v5 = [0u64; 12];
                v5[..11].copy_from_slice(&t);
                v5[11] = x.tally.by_outcome;
                record(TALLY_V5, v5.map(json_uv))
            } else {
                record(TALLY, tally_fields(&x.tally).map(json_uv))
            },
            Value::Array(
                x.agreement
                    .iter()
                    .map(|a| {
                        record(
                            STALE,
                            [
                                json_uv(a.rule),
                                json_digest(&a.observer),
                                json_uv(a.direct),
                                json_uv(a.kept_via),
                            ],
                        )
                    })
                    .collect(),
            ),
            Value::Array(x.unused.iter().map(|&u| json_uv(u)).collect()),
            record(SPELLINGS, [json_uv(s.obligations), json_uv(s.passed), Value::Array(failed)]),
            residue,
            Value::Array(x.exempt.iter().map(json_digest).collect()),
        ])
        .collect();
    if version >= 3 {
        let token_summaries = x
            .tokens
            .tokens
            .iter()
            .map(|t| {
                record(
                    TOKEN_SUMMARY,
                    [
                        json_uv(t.token),
                        json_uv(t.read),
                        json_uv(t.vouched),
                        json_uv(t.covered),
                        json_uv(t.not_instantiated),
                        json_uv(t.outcome_only),
                        Value::Str(t.reason.clone()),
                    ],
                )
            })
            .collect();
        let failed_rows = x
            .tokens
            .failed
            .iter()
            .map(|f| {
                record(
                    FAILED_TOKEN_ROW,
                    [
                        json_uv(f.token),
                        json_opt(f.spec.as_ref(), json_digest),
                        Value::Str(f.spec_name.clone()),
                        json_opt(f.found.as_ref(), json_digest),
                        Value::Str(f.name.clone()),
                        json_uv(f.observers),
                        json_digest(&f.first),
                    ],
                )
            })
            .collect();
        members.push((
            "tokens",
            record(TOKENS_FIELDS, [Value::Array(token_summaries), Value::Array(failed_rows)]),
        ));
    }
    if version >= 4 {
        let up = x
            .unwitnessed_patterns
            .iter()
            .map(|u| {
                record(
                    UNWITNESSED_PATTERN,
                    [
                        json_digest(&u.key),
                        json_bytes(&u.file),
                        Value::Str(u.name.clone()),
                        json_uv(u.index),
                    ],
                )
            })
            .collect();
        members.push(("unwitnessed_patterns", Value::Array(up)));
    }
    if version >= 5 {
        let rr = x.run_reasons.iter().map(|&r| json_enum(r)).collect();
        members.push(("run_reasons", Value::Array(rr)));
    }
    if version >= 6 {
        let limits = x
            .limits
            .iter()
            .map(|l| {
                record(
                    LIMIT,
                    [
                        json_enum(l.kind),
                        json_digest(&l.observer),
                        Value::Array(
                            l.pending.causes.iter().map(|c| Value::Str(c.clone())).collect(),
                        ),
                        json_bytes(&l.pending.file),
                        json_uv(l.pending.line),
                        json_uv(l.pending.column),
                    ],
                )
            })
            .collect();
        members.push(("limits", Value::Array(limits)));
    }
    if version >= 7 {
        let rows = x
            .unparsed_observers
            .iter()
            .map(|row| {
                let state = if row.allowed() { "unparsed_allowed" } else { "unparsed" };
                record(
                    MAP_ROW,
                    [
                        json_digest(&row.observer),
                        json_bytes(&row.main),
                        Value::Str(row.diagnostic.clone()),
                        Value::Str(state.into()),
                        json_opt(row.withheld.as_ref(), |&why| json_enum(why)),
                    ],
                )
            })
            .collect();
        members.push(("unparsed_observers", Value::Array(rows)));
        let paths = x
            .unparsed_observers
            .iter()
            .filter(|row| row.allowed())
            .map(|row| json_bytes(&row.main))
            .collect();
        members.push(("unparsed_allowed", Value::Array(paths)));
        for (name, paths) in [
            ("allowance_unused", &x.allowance_unused),
            ("unverified_by_unparsed", &x.unverified_by_unparsed),
        ] {
            members.push((name, Value::Array(paths.iter().map(|path| json_bytes(path)).collect())));
        }
    }
    let result = super::common::object(members);
    render_container(TransformResult::KIND, version, &NAMES, vec![("result", result)], extras)
}

/// The result and the unknown ignorable sections of a JSON rendering.
#[allow(clippy::too_many_lines, reason = "one statement per field of spec/edits.md §8.5")]
pub(super) fn read(v: &Value) -> JResult<(TransformResult, OwnedExtras)> {
    let s = read_container(v, TransformResult::KIND, TransformResult::VERSION, &NAMES)?;
    if s.version < SINCE {
        let have = s.version;
        return Err(At::Root.key("version").error(format!(
            "unsupported version {have}; this reader supports {SINCE} to {}",
            TransformResult::VERSION
        )));
    }
    let [Some(section)] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("result");
    let mut unparsed_observers = Vec::new();
    let mut allowance_unused = Vec::new();
    let mut unverified_by_unparsed = Vec::new();
    let (
        [
            scheme,
            plan,
            round,
            transform,
            edits,
            declared,
            overlay,
            state,
            partial,
            allow_unparsed,
            verdict,
            tally,
            agreement,
            unused,
            spellings,
            residue,
            exempt,
        ],
        tokens_v,
        unwitnessed_v,
        run_reasons_v,
        limits_v,
    ) = if s.version >= 6 {
        let [
            scheme,
            plan,
            round,
            transform,
            edits,
            declared,
            overlay,
            state,
            partial,
            allow_unparsed,
            verdict,
            tally,
            agreement,
            unused,
            spellings,
            residue,
            exempt,
            tokens,
            unwitnessed,
            run_reasons,
            limits,
        ] = if s.version >= 7 {
            let [fields @ .., rows, allowed, unused_paths, unverified] =
                read_record(section, &at, FIELDS_V7)?;
            unparsed_observers = read_list(rows, &at.key("unparsed_observers"), |v, at| {
                let [observer, main, diagnostic, state, reason] = read_record(v, at, MAP_ROW)?;
                let withheld = read_opt(reason, &at.key("reason"), read_enum)?;
                match (read_str(state, &at.key("state"))?, withheld) {
                    ("unparsed_allowed", None) | ("unparsed", Some(_)) => {}
                    _ => return Err(at.key("state").error("the state does not match the reason")),
                }
                Ok(UnparsedObserver {
                    observer: read_digest(observer, &at.key("observer"))?,
                    main: read_bytes(main, &at.key("main"))?,
                    diagnostic: read_str(diagnostic, &at.key("diagnostic"))?.to_owned(),
                    withheld,
                })
            })?;
            let paths = read_list(allowed, &at.key("unparsed_allowed"), read_bytes)?;
            if !paths
                .iter()
                .eq(unparsed_observers.iter().filter(|row| row.allowed()).map(|row| &row.main))
            {
                return Err(at
                    .key("unparsed_allowed")
                    .error("allowance list does not match observer rows"));
            }
            allowance_unused = read_list(unused_paths, &at.key("allowance_unused"), read_bytes)?;
            unverified_by_unparsed =
                read_list(unverified, &at.key("unverified_by_unparsed"), read_bytes)?;
            fields
        } else {
            read_record(section, &at, FIELDS_V6)?
        };
        (
            [
                scheme,
                plan,
                round,
                transform,
                edits,
                declared,
                overlay,
                state,
                partial,
                allow_unparsed,
                verdict,
                tally,
                agreement,
                unused,
                spellings,
                residue,
                exempt,
            ],
            Some(tokens),
            Some(unwitnessed),
            Some(run_reasons),
            Some(limits),
        )
    } else if s.version >= 5 {
        let [
            scheme,
            plan,
            round,
            transform,
            edits,
            declared,
            overlay,
            state,
            partial,
            allow_unparsed,
            verdict,
            tally,
            agreement,
            unused,
            spellings,
            residue,
            exempt,
            tokens,
            unwitnessed,
            run_reasons,
        ] = read_record(section, &at, FIELDS_V5)?;
        (
            [
                scheme,
                plan,
                round,
                transform,
                edits,
                declared,
                overlay,
                state,
                partial,
                allow_unparsed,
                verdict,
                tally,
                agreement,
                unused,
                spellings,
                residue,
                exempt,
            ],
            Some(tokens),
            Some(unwitnessed),
            Some(run_reasons),
            None,
        )
    } else if s.version >= 4 {
        let [
            scheme,
            plan,
            round,
            transform,
            edits,
            declared,
            overlay,
            state,
            partial,
            allow_unparsed,
            verdict,
            tally,
            agreement,
            unused,
            spellings,
            residue,
            exempt,
            tokens,
            unwitnessed,
        ] = read_record(section, &at, FIELDS_V4)?;
        (
            [
                scheme,
                plan,
                round,
                transform,
                edits,
                declared,
                overlay,
                state,
                partial,
                allow_unparsed,
                verdict,
                tally,
                agreement,
                unused,
                spellings,
                residue,
                exempt,
            ],
            Some(tokens),
            Some(unwitnessed),
            None,
            None,
        )
    } else if s.version >= 3 {
        let [
            scheme,
            plan,
            round,
            transform,
            edits,
            declared,
            overlay,
            state,
            partial,
            allow_unparsed,
            verdict,
            tally,
            agreement,
            unused,
            spellings,
            residue,
            exempt,
            tokens,
        ] = read_record(section, &at, FIELDS_V3)?;
        (
            [
                scheme,
                plan,
                round,
                transform,
                edits,
                declared,
                overlay,
                state,
                partial,
                allow_unparsed,
                verdict,
                tally,
                agreement,
                unused,
                spellings,
                residue,
                exempt,
            ],
            Some(tokens),
            None,
            None,
            None,
        )
    } else {
        (read_record(section, &at, FIELDS)?, None, None, None, None)
    };
    let tally_at = at.key("tally");
    let mut t = [0u64; 11];
    let mut by_outcome = 0;
    if s.version >= 5 {
        let members = read_record(tally, &tally_at, TALLY_V5)?;
        for (i, v) in members.into_iter().enumerate() {
            let n = read_uv(v, &tally_at.key(TALLY_V5[i]))?;
            if i < 11 {
                t[i] = n;
            } else {
                by_outcome = n;
            }
        }
    } else {
        let members = read_record(tally, &tally_at, TALLY)?;
        for (i, v) in members.into_iter().enumerate() {
            t[i] = read_uv(v, &tally_at.key(TALLY[i]))?;
        }
    }
    let [
        selected,
        unparsed,
        failed_runs,
        error_reports,
        verified,
        unchanged,
        mismatch,
        not_parsed,
        unverifiable,
        never_parsed,
        failed,
    ] = t;
    let sp_at = at.key("spellings");
    let [obligations, passed, failed_list] = read_record(spellings, &sp_at, SPELLINGS)?;
    let x = TransformResult {
        scheme: read_uv(scheme, &at.key("scheme"))?,
        plan: read_digest(plan, &at.key("plan"))?,
        round: read_uv(round, &at.key("round"))?,
        transform: read_digest(transform, &at.key("transform"))?,
        edits: read_digest(edits, &at.key("edits"))?,
        declared: read_opt(declared, &at.key("declared"), read_digest)?,
        overlay: read_opt(overlay, &at.key("overlay"), read_digest)?,
        state: read_enum(state, &at.key("state"))?,
        partial: read_bool(partial, &at.key("partial"))?,
        allow_unparsed: read_bool(allow_unparsed, &at.key("allow_unparsed"))?,
        unparsed_observers,
        allowance_unused,
        unverified_by_unparsed,
        verdict: read_opt(verdict, &at.key("verdict"), read_enum)?,
        tally: Tally {
            selected,
            unparsed,
            failed_runs,
            error_reports,
            verified,
            unchanged,
            mismatch,
            not_parsed,
            unverifiable,
            never_parsed,
            failed,
            by_outcome,
        },
        agreement: read_list(agreement, &at.key("agreement"), |v, at| {
            let [rule, observer, direct, kept_via] = read_record(v, at, STALE)?;
            Ok(Stale {
                rule: read_uv(rule, &at.key("rule"))?,
                observer: read_digest(observer, &at.key("observer"))?,
                direct: read_uv(direct, &at.key("direct"))?,
                kept_via: read_uv(kept_via, &at.key("kept_via"))?,
            })
        })?,
        unused: read_list(unused, &at.key("unused"), read_uv)?,
        spellings: Spellings {
            obligations: read_uv(obligations, &sp_at.key("obligations"))?,
            passed: read_uv(passed, &sp_at.key("passed"))?,
            failed: read_list(failed_list, &sp_at.key("failed"), |v, at| {
                let [obligation, why, observers, first, found, name] = read_record(v, at, FAILED)?;
                Ok(FailedSpelling {
                    obligation: read_uv(obligation, &at.key("obligation"))?,
                    why: read_enum(why, &at.key("why"))?,
                    observers: read_uv(observers, &at.key("observers"))?,
                    first: read_opt(first, &at.key("first"), read_digest)?,
                    found: read_opt(found, &at.key("found"), read_digest)?,
                    name: read_str(name, &at.key("name"))?.to_owned(),
                })
            })?,
        },
        residue: read_list(residue, &at.key("residue"), |v, at| {
            let ([category, file, lo, hi, line, column], reasons) = if s.version >= 3 {
                let [category, file, lo, hi, line, column, reasons] =
                    read_record(v, at, RESIDUE_V3)?;
                ([category, file, lo, hi, line, column], Some(reasons))
            } else {
                (read_record(v, at, RESIDUE)?, None)
            };
            Ok(Residue {
                category: read_enum(category, &at.key("category"))?,
                file: read_bytes(file, &at.key("file"))?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                line: read_uv(line, &at.key("line"))?,
                column: read_uv(column, &at.key("column"))?,
                reasons: match reasons {
                    Some(r) => read_uv(r, &at.key("reasons"))?,
                    None => 0,
                },
            })
        })?,
        exempt: read_list(exempt, &at.key("exempt"), read_digest)?,
        tokens: match tokens_v {
            None => Tokens::default(),
            Some(tv) => {
                let tok_at = at.key("tokens");
                let [tokens, failed] = read_record(tv, &tok_at, TOKENS_FIELDS)?;
                Tokens {
                    tokens: read_list(tokens, &tok_at.key("tokens"), |v, at| {
                        let [token, read, vouched, covered, not_instantiated, outcome_only, reason] =
                            read_record(v, at, TOKEN_SUMMARY)?;
                        Ok(TokenSummary {
                            token: read_uv(token, &at.key("token"))?,
                            read: read_uv(read, &at.key("read"))?,
                            vouched: read_uv(vouched, &at.key("vouched"))?,
                            covered: read_uv(covered, &at.key("covered"))?,
                            not_instantiated: read_uv(
                                not_instantiated,
                                &at.key("not_instantiated"),
                            )?,
                            outcome_only: read_uv(outcome_only, &at.key("outcome_only"))?,
                            reason: read_str(reason, &at.key("reason"))?.to_owned(),
                        })
                    })?,
                    failed: read_list(failed, &tok_at.key("failed"), |v, at| {
                        let [token, spec, spec_name, found, name, observers, first] =
                            read_record(v, at, FAILED_TOKEN_ROW)?;
                        Ok(FailedTokenRow {
                            token: read_uv(token, &at.key("token"))?,
                            spec: read_opt(spec, &at.key("spec"), read_digest)?,
                            spec_name: read_str(spec_name, &at.key("spec_name"))?.to_owned(),
                            found: read_opt(found, &at.key("found"), read_digest)?,
                            name: read_str(name, &at.key("name"))?.to_owned(),
                            observers: read_uv(observers, &at.key("observers"))?,
                            first: read_digest(first, &at.key("first"))?,
                        })
                    })?,
                }
            }
        },
        unwitnessed_patterns: match unwitnessed_v {
            None => Vec::new(),
            Some(uv_val) => read_list(uv_val, &at.key("unwitnessed_patterns"), |v, at| {
                let [key, file, name, index] = read_record(v, at, UNWITNESSED_PATTERN)?;
                Ok(UnwitnessedPattern {
                    key: read_digest(key, &at.key("key"))?,
                    file: read_bytes(file, &at.key("file"))?,
                    name: read_str(name, &at.key("name"))?.to_owned(),
                    index: read_uv(index, &at.key("index"))?,
                })
            })?,
        },
        run_reasons: match run_reasons_v {
            None => Vec::new(),
            Some(rv) => read_list(rv, &at.key("run_reasons"), read_enum)?,
        },
        limits: match limits_v {
            None => Vec::new(),
            Some(lv) => read_list(lv, &at.key("limits"), |v, at| {
                let [kind, observer, causes, file, line, column] = read_record(v, at, LIMIT)?;
                Ok(Limit {
                    kind: read_enum(kind, &at.key("limit"))?,
                    observer: read_digest(observer, &at.key("observer"))?,
                    pending: Pending {
                        causes: read_list(causes, &at.key("causes"), |v, at| {
                            read_str(v, at).map(str::to_owned)
                        })?,
                        file: read_bytes(file, &at.key("file"))?,
                        line: read_uv(line, &at.key("line"))?,
                        column: read_uv(column, &at.key("column"))?,
                    },
                })
            })?,
        },
    };
    if let Some((l, what)) = violation(&x, s.version) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((x, s.extras))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-154 FR1 (SF1 / X02): `needs_v3` and the encoder/renderer must emit
    /// version 3 (not silently drop `failed` at version 2) even when
    /// `tokens.tokens` is empty and only `tokens.failed` is non-empty, and the
    /// reader rejects that malformed container at `sections.result.tokens.failed[0]`.
    #[test]
    fn needs_v3_and_encode_preserve_failed_rows_without_summaries() {
        let d = |b: u8| Digest([b; 32]);
        let x = TransformResult {
            unparsed_observers: Vec::new(),
            allowance_unused: Vec::new(),
            unverified_by_unparsed: Vec::new(),
            scheme: SCHEME,
            plan: d(1),
            round: 1,
            transform: d(2),
            edits: d(3),
            declared: Some(d(4)),
            overlay: Some(d(5)),
            state: State::NotVerified,
            partial: false,
            allow_unparsed: false,
            verdict: Some(RunVerdict::NotVerified),
            tally: Tally { selected: 1, mismatch: 1, ..Tally::default() },
            agreement: Vec::new(),
            unused: Vec::new(),
            spellings: Spellings::default(),
            residue: Vec::new(),
            exempt: Vec::new(),
            tokens: Tokens {
                tokens: Vec::new(),
                failed: vec![FailedTokenRow {
                    token: 0,
                    spec: Some(d(0x41)),
                    spec_name: "call<X>".to_owned(),
                    found: Some(d(0x42)),
                    name: "X::h".to_owned(),
                    observers: 1,
                    first: d(0xa0),
                }],
            },
            unwitnessed_patterns: Vec::new(),
            run_reasons: Vec::new(),
            limits: Vec::new(),
        };
        assert!(needs_v3(&x), "non-empty tokens.failed requires version 3");
        assert_eq!(version_of(&x), 3);
        let bytes = encode(&x, &[]);
        assert_eq!(&bytes[12..16], &3u32.to_le_bytes());
        let err = decode(&bytes).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Malformed);
        assert_eq!(err.what, "failed token row names a token with no summary");

        let json = render(&x, &[]);
        assert_eq!(json.get("version"), Some(&Value::Int(3)));
        let jerr = read(&json).unwrap_err();
        assert_eq!(
            (jerr.path.as_str(), jerr.message.as_str()),
            ("sections.result.tokens.failed[0]", "failed token row names a token with no summary")
        );
    }
}
