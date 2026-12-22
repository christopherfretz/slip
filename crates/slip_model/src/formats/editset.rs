//! The edit set, kind `EDTS` (`spec/edits.md` §6). Work package WP-061;
//! the invariants are §6.1, the order of checks, the messages and the JSON
//! form `spec/landed/edits/WP-061.md` §2 and §3.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::edits::{FailureKind, GroupMember, InsertStance, Piece, PinSite, Place, Reason, Stance};
use crate::editset::{
    Cause, Edit, EditSet, Exempt, FIRST_MAX, Failed, InsertEdit, InsertRefusal, InsertSite,
    Refusal, Reported, SCHEME, Seen, SetInsertions, SetState, UnresolvedReason, cross,
};
use crate::json::Value;
use crate::keys::{DUPLICATE_RULE, RuleTable, SAME_PRODUCED_RULE, SortError, UNSORTED_RULES};
use crate::transform::{is_canonical, is_file_path};
use crate::wire::{Decoder, Encoder, Error, ErrorKind};
use crate::{Counter, Digest};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_file_ref, dec_list, dec_opt, enc_enum,
    enc_file_ref, json_bytes, json_digest, json_enum, json_file_ref, json_opt, json_uv, malformed,
    read_bool, read_bytes, read_digest, read_enum, read_file_ref, read_list, read_opt, read_record,
    read_str, read_uv,
};
use super::declared::{json_rule, read_rule};
use super::edits::{
    SubjectField, ascending, dec_failure, dec_instance, dec_macro, dec_piece, dec_place,
    dec_report, dec_subject, enc_failure, enc_instance, enc_macro, enc_opt, enc_piece, enc_place,
    enc_report, enc_subject, json_digests, json_failure, json_instance, json_macro, json_piece,
    json_place, json_report, json_subject, piece_violation, read_failure, read_instance,
    read_macro, read_piece, read_place, read_report, read_subject, record, rule_names,
    subject_violation, tier_violation, within,
};
use super::flat;
use super::insertions::{
    dec_group_member, dec_rank, dec_site, dec_token, enc_group_member, enc_site, enc_token,
    insert_tier_violation, json_group_member, json_site, json_token, offset_within,
    read_group_member, read_rank, read_site, read_token, token_violation,
};
use super::pins;
use super::residue;
use super::shard::is_counter_name;
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

/// The section ids (`spec/edits.md` §6, §8 M4).
const SET: u64 = 1;
const INSERTIONS: u64 = 2;
const PINS: u64 = pins::EDITSET_ID;
const RESIDUE: u64 = residue::EDITSET_ID;
const FLAT: u64 = flat::ID;

impl Enumeration for SetState {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(SetState::Accepted, 0, "accepted"), (SetState::Refused, 1, "refused")];
    const UNLISTED: &'static str = "unlisted SetState value";
    const EXPECTED: &'static str = "expected one of \"accepted\", \"refused\"";
}

impl Enumeration for Cause {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (Cause::NoObserver, 0, "no_observer"),
        (Cause::NoSubject, 1, "no_subject"),
        (Cause::SubjectReadOnly, 2, "subject_read_only"),
        (Cause::SubjectUnsupported, 3, "subject_unsupported"),
        (Cause::SubjectUnreachable, 4, "subject_unreachable"),
        (Cause::NameTaken, 5, "name_taken"),
        (Cause::MixedFollower, 6, "mixed_follower"),
        (Cause::MixedSet, 7, "mixed_set"),
        (Cause::SiteRefused, 8, "site_refused"),
        (Cause::Contested, 9, "contested"),
        (Cause::Divergent, 10, "divergent"),
        (Cause::Overlap, 11, "overlap"),
        (Cause::FileDiffers, 12, "file_differs"),
        (Cause::Cyclic, 13, "cyclic"),
        (Cause::Buried, 14, "buried"),
        (Cause::RuleConflict, 15, "rule_conflict"),
        (Cause::NoEdit, 16, "no_edit"),
        (Cause::WithGroup, 17, "with_group"),
        (Cause::HeaderUnits, 18, "header_units"),
    ];
    const UNLISTED: &'static str = "unlisted Cause value";
    const EXPECTED: &'static str = "expected a Cause of spec/edits.md §6";
}

impl SetState {
    /// Every value, in code order.
    pub const ALL: [SetState; 2] = [SetState::Accepted, SetState::Refused];

    /// The name of `spec/edits.md` §6 (`accepted`, `refused`), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl Cause {
    /// The name of `spec/edits.md` §6 (`no_observer`, …), as in JSON and
    /// in the output (§10.5).
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

// ---------------------------------------------------------------------------
// Invariants (spec/edits.md §6.1, in the table's order)

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
enum Loc {
    Scheme,
    State,
    File(usize),
    Subject(usize),
    SubjectRule(usize),
    SubjectOf(usize),
    SubjectFlags(usize),
    Rule(usize),
    Edit(usize),
    Piece(usize, usize),
    EditSubjects(usize),
    EditTiers(usize),
    EditNotes(usize),
    EditFirst(usize),
    Group(usize),
    Changed(usize),
    ChangedInForce(usize),
    ChangedFirst(usize),
    Kept(usize),
    Unresolved(usize),
    Refusal(usize),
    RefusalFile(usize),
    RefusalReason(usize),
    RefusalSubject(usize),
    RefusalDisplay(usize),
    RefusalMacro(usize),
    RefusalOther(usize),
    RefusalObservers(usize),
    RefusalFirst(usize),
    Report(usize),
    ReportFirst(usize),
    Failure(usize),
    FailureFirst(usize),
    FailureSubject(usize),
    CounterName(usize),
    Counter(usize),
    Instance(usize),
    InstanceSubjects(usize),
    InstanceFirst(usize),
    UnresolvedReasons,
    UnresolvedReason(usize),
    UnresolvedReasonReason(usize),
    UnresolvedReasonFirst(usize),
    InsertEdit(usize),
    InsertToken(usize),
    InsertPieces(usize),
    InsertPiece(usize, usize),
    InsertSubjects(usize),
    InsertTiers(usize),
    InsertNotes(usize),
    InsertObservers(usize),
    InsertVotes(usize),
    InsertFirst(usize),
    InsertGroup(usize),
    InsertKept(usize),
    InsertUnresolved(usize),
    InsertRefusal(usize),
    InsertRefusalCause(usize),
    InsertRefusalReason(usize),
    InsertRefusalDisplay(usize),
    InsertRefusalOther(usize),
    InsertRefusalOtherInsert(usize),
    InsertRefusalFirst(usize),
    Pins(pins::Loc),
    Residue(usize),
    Flat(flat::Loc),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.set";
        const I: &str = "sections.insertions";
        match self {
            Loc::Scheme => format!("{S}.scheme"),
            Loc::State => format!("{S}.state"),
            Loc::File(i) => format!("{S}.files[{i}]"),
            Loc::Subject(i) => format!("{S}.subjects[{i}]"),
            Loc::SubjectRule(i) => format!("{S}.subjects[{i}].rule"),
            Loc::SubjectOf(i) => format!("{S}.subjects[{i}].of"),
            Loc::SubjectFlags(i) => format!("{S}.subjects[{i}].flags"),
            Loc::Rule(i) => format!("{S}.rules[{i}]"),
            Loc::Edit(i) => format!("{S}.edits[{i}]"),
            Loc::Piece(i, j) => format!("{S}.edits[{i}].pieces[{j}]"),
            Loc::EditSubjects(i) => format!("{S}.edits[{i}].subjects"),
            Loc::EditTiers(i) => format!("{S}.edits[{i}].tiers"),
            Loc::EditNotes(i) => format!("{S}.edits[{i}].notes"),
            Loc::EditFirst(i) => format!("{S}.edits[{i}].first"),
            Loc::Group(i) => format!("{S}.groups[{i}]"),
            Loc::Changed(i) => format!("{S}.changed[{i}]"),
            Loc::ChangedInForce(i) => format!("{S}.changed[{i}].in_force"),
            Loc::ChangedFirst(i) => format!("{S}.changed[{i}].first"),
            Loc::Kept(i) => format!("{S}.kept[{i}]"),
            Loc::Unresolved(i) => format!("{S}.unresolved[{i}]"),
            Loc::Refusal(i) => format!("{S}.refusals[{i}]"),
            Loc::RefusalFile(i) => format!("{S}.refusals[{i}].file"),
            Loc::RefusalReason(i) => format!("{S}.refusals[{i}].reason"),
            Loc::RefusalSubject(i) => format!("{S}.refusals[{i}].subject"),
            Loc::RefusalDisplay(i) => format!("{S}.refusals[{i}].display"),
            Loc::RefusalMacro(i) => format!("{S}.refusals[{i}].macro"),
            Loc::RefusalOther(i) => format!("{S}.refusals[{i}].other"),
            Loc::RefusalObservers(i) => format!("{S}.refusals[{i}].observers"),
            Loc::RefusalFirst(i) => format!("{S}.refusals[{i}].first"),
            Loc::Report(i) => format!("{S}.reports[{i}]"),
            Loc::ReportFirst(i) => format!("{S}.reports[{i}].first"),
            Loc::Failure(i) => format!("{S}.failures[{i}]"),
            Loc::FailureFirst(i) => format!("{S}.failures[{i}].first"),
            Loc::FailureSubject(i) => format!("{S}.failures[{i}].failure.refusal.subject"),
            Loc::CounterName(i) => format!("{S}.counters[{i}].name"),
            Loc::Counter(i) => format!("{S}.counters[{i}]"),
            Loc::Instance(i) => format!("{S}.instances[{i}]"),
            Loc::InstanceSubjects(i) => format!("{S}.instances[{i}].instance.subjects"),
            Loc::InstanceFirst(i) => format!("{S}.instances[{i}].first"),
            Loc::UnresolvedReasons => format!("{S}.unresolved_reasons"),
            Loc::UnresolvedReason(i) => format!("{S}.unresolved_reasons[{i}]"),
            Loc::UnresolvedReasonReason(i) => format!("{S}.unresolved_reasons[{i}].reason"),
            Loc::UnresolvedReasonFirst(i) => format!("{S}.unresolved_reasons[{i}].first"),
            Loc::InsertEdit(i) => format!("{I}.edits[{i}]"),
            Loc::InsertToken(i) => format!("{I}.edits[{i}].token"),
            Loc::InsertPieces(i) => format!("{I}.edits[{i}].pieces"),
            Loc::InsertPiece(i, j) => format!("{I}.edits[{i}].pieces[{j}]"),
            Loc::InsertSubjects(i) => format!("{I}.edits[{i}].subjects"),
            Loc::InsertTiers(i) => format!("{I}.edits[{i}].tiers"),
            Loc::InsertNotes(i) => format!("{I}.edits[{i}].notes"),
            Loc::InsertObservers(i) => format!("{I}.edits[{i}].observers"),
            Loc::InsertVotes(i) => format!("{I}.edits[{i}].votes"),
            Loc::InsertFirst(i) => format!("{I}.edits[{i}].first"),
            Loc::InsertGroup(i) => format!("{I}.groups[{i}]"),
            Loc::InsertKept(i) => format!("{I}.kept[{i}]"),
            Loc::InsertUnresolved(i) => format!("{I}.unresolved[{i}]"),
            Loc::InsertRefusal(i) => format!("{I}.refusals[{i}]"),
            Loc::InsertRefusalCause(i) => format!("{I}.refusals[{i}].cause"),
            Loc::InsertRefusalReason(i) => format!("{I}.refusals[{i}].reason"),
            Loc::InsertRefusalDisplay(i) => format!("{I}.refusals[{i}].display"),
            Loc::InsertRefusalOther(i) => format!("{I}.refusals[{i}].other"),
            Loc::InsertRefusalOtherInsert(i) => format!("{I}.refusals[{i}].other_insert"),
            Loc::InsertRefusalFirst(i) => format!("{I}.refusals[{i}].first"),
            Loc::Pins(l) => l.path(),
            Loc::Residue(i) => format!("sections.residue[{i}]"),
            Loc::Flat(l) => l.path(),
        }
    }
}

type Violation = Option<(Loc, &'static str)>;

const NOT_CANONICAL: &str = "not a canonical absolute path";

/// Why `path`, which is not [`is_file_path`], cannot name a file.
pub(super) fn path_what(path: &[u8]) -> &'static str {
    if is_canonical(path) { "the root / is not a file" } else { NOT_CANONICAL }
}

fn sort_what(e: SortError) -> &'static str {
    match e {
        SortError::Invalid(what) => what,
        SortError::Duplicate => DUPLICATE_RULE,
        SortError::Unsorted => UNSORTED_RULES,
        SortError::SameProduced { .. } => SAME_PRODUCED_RULE,
    }
}

/// The version an edit set is written in (WP-154 §5.2): 4 when
/// `unresolved_reasons` is non-empty, else 3.
fn version_of(x: &EditSet) -> u32 {
    if x.unresolved_reasons.is_empty() { 3 } else { EditSet::VERSION }
}

/// The first violation of §6.1, rows in order (`spec/landed/edits/WP-061.md`
/// §2): within a row, its lists in field order, each element in turn,
/// every rule of the row for that element before the next element.
fn violation(x: &EditSet, version: u32) -> Violation {
    // What a reader rejects while decoding, for a value built in memory.
    for (i, s) in x.subjects.iter().enumerate() {
        if let Some(Err(what)) = s.rule.as_ref().map(rule_names) {
            return Some((Loc::SubjectRule(i), what));
        }
    }
    for (i, r) in x.rules.iter().enumerate() {
        if let Err(what) = rule_names(r) {
            return Some((Loc::Rule(i), what));
        }
    }
    if x.scheme != SCHEME {
        return Some((Loc::Scheme, "unknown edit set scheme"));
    }
    if let Some(i) = x.files.iter().position(|f| !is_file_path(&f.path)) {
        return Some((Loc::File(i), path_what(&x.files[i].path)));
    }
    if let Some(i) = (1..x.files.len()).find(|&i| x.files[i - 1].path >= x.files[i].path) {
        return Some((Loc::File(i), "files are not strictly ascending by path"));
    }
    if let Some((field, i, what)) = subject_violation(&x.subjects) {
        let l = match field {
            SubjectField::Record => Loc::Subject(i),
            SubjectField::Of => Loc::SubjectOf(i),
            SubjectField::Flags => Loc::SubjectFlags(i),
        };
        return Some((l, what));
    }
    if let Err((i, e)) = RuleTable::from_sorted(x.rules.clone()) {
        return Some((Loc::Rule(i), sort_what(e)));
    }
    if x.state == SetState::Refused {
        if !x.edits.is_empty() {
            return Some((Loc::Edit(0), "a refused edit set has edits"));
        }
        if !x.groups.is_empty() {
            return Some((Loc::Group(0), "a refused edit set has groups"));
        }
        if !x.insertions.edits.is_empty() {
            return Some((Loc::InsertEdit(0), "a refused edit set has insertion edits"));
        }
        if !x.insertions.groups.is_empty() {
            return Some((Loc::InsertGroup(0), "a refused edit set has insertion groups"));
        }
    }
    geometry_violation(&x.edits, &x.insertions.edits, x.is_flat())
        .map(|(i, what)| (Loc::Edit(i), what))
        .or_else(|| edit_violation(x))
        .or_else(|| group_violation(x))
        .or_else(|| place_violation(x))
        .or_else(|| named_violation(x))
        .or_else(|| in_force_violation(x))
        .or_else(|| first_violation(x))
        .or_else(|| order_violation(x))
        .or_else(|| {
            for (i, r) in x.refusals.iter().enumerate() {
                if r.cause == Cause::SiteRefused && r.reason == Reason::OutcomeOnly {
                    return Some((
                        Loc::RefusalReason(i),
                        "reason outcome_only is not a refusal reason",
                    ));
                }
                if (r.reason == Reason::None) == (r.cause == Cause::SiteRefused) {
                    return Some((
                        Loc::RefusalReason(i),
                        "reason is none for site_refused or not none for another cause",
                    ));
                }
            }
            None
        })
        .or_else(|| refusal_violation(x))
        .or_else(|| counter_violation(&x.counters))
        .or_else(|| state_violation(x))
        .or_else(|| instance_violation(x))
        .or_else(|| unresolved_reason_violation(x, version))
        .or_else(|| insertions_violation(x))
        .or_else(|| pins::editset_violation(x).map(|(l, what)| (Loc::Pins(l), what)))
        .or_else(|| residue_violation(x))
        .or_else(|| flat::violation(x).map(|(l, what)| (Loc::Flat(l), what)))
}

/// Row 20 (WP-154 §5.2): `unresolved_reasons`, carried in version 4 exactly
/// when non-empty.
fn unresolved_reason_violation(x: &EditSet, version: u32) -> Violation {
    if version >= 4 && x.unresolved_reasons.is_empty() {
        return Some((Loc::UnresolvedReasons, "a version 4 edit set has no unresolved reason"));
    }
    if version < 4 && !x.unresolved_reasons.is_empty() {
        return Some((Loc::UnresolvedReason(0), "a version 3 edit set has an unresolved reason"));
    }
    for (i, r) in x.unresolved_reasons.iter().enumerate() {
        if i > 0 {
            let p = &x.unresolved_reasons[i - 1];
            if (&p.place, p.reason, &p.text) >= (&r.place, r.reason, &r.text) {
                return Some((
                    Loc::UnresolvedReason(i),
                    "unresolved_reasons is not strictly ascending",
                ));
            }
        }
        if x.unresolved.binary_search(&r.place).is_err() {
            return Some((
                Loc::UnresolvedReason(i),
                "an unresolved_reason's place is not in unresolved",
            ));
        }
        if r.reason != Reason::OutcomeOnly {
            return Some((
                Loc::UnresolvedReasonReason(i),
                "an unresolved_reason's reason must be outcome_only",
            ));
        }
        if let Some(what) = first_what(&r.first, r.observers) {
            return Some((Loc::UnresolvedReasonFirst(i), what));
        }
    }
    None
}

/// Section 2 (`insertions`, WP-174) invariants.
#[allow(clippy::too_many_lines, reason = "one block per insertion list invariant")]
fn insertions_violation(x: &EditSet) -> Violation {
    let ins = &x.insertions;
    for (i, e) in ins.edits.iter().enumerate() {
        if i > 0 {
            let p = &ins.edits[i - 1];
            if (p.file, p.at, p.side, p.rank) >= (e.file, e.at, e.side, e.rank) {
                return Some((
                    Loc::InsertEdit(i),
                    "insertion edits are not strictly ascending by (file, at, side, rank)",
                ));
            }
        }
        if !offset_within(&x.files, e.file, e.at) {
            return Some((Loc::InsertEdit(i), "an insertion edit's offset is not within its file"));
        }
        if let Some(what) = token_violation(&x.files, e.file, e.at, e.side, e.token) {
            return Some((Loc::InsertToken(i), what));
        }
        if e.pieces.is_empty() {
            return Some((Loc::InsertPieces(i), "an insertion edit has no pieces"));
        }
        if let Some((j, what)) = piece_violation(&x.files, &e.pieces) {
            return Some((Loc::InsertPiece(i, j), what));
        }
        if e.subjects.is_empty() {
            return Some((Loc::InsertSubjects(i), "an insertion edit has no subjects"));
        }
        if ascending(&e.subjects).is_some() {
            return Some((
                Loc::InsertSubjects(i),
                "an insertion edit's subjects are not strictly ascending",
            ));
        }
        if ascending(&e.notes).is_some() {
            return Some((
                Loc::InsertNotes(i),
                "an insertion edit's notes are not strictly ascending",
            ));
        }
        if e.notes.len() > FIRST_MAX {
            return Some((Loc::InsertNotes(i), "notes has more than 8 entries"));
        }
        if let Some(what) =
            insert_tier_violation(e.tiers, InsertStance::Insert, e.macro_site.is_some())
        {
            return Some((Loc::InsertTiers(i), what));
        }
        if e.observers == 0 {
            return Some((Loc::InsertObservers(i), "observers is 0"));
        }
        if e.votes == 0 {
            return Some((Loc::InsertVotes(i), "votes is 0"));
        }
        if e.votes < e.observers {
            return Some((Loc::InsertVotes(i), "votes is less than observers"));
        }
        if let Some(what) = first_what(&e.first, e.observers) {
            return Some((Loc::InsertFirst(i), what));
        }
    }
    let mut grouped: BTreeSet<GroupMember> =
        x.groups.iter().flat_map(|g| g.iter().map(|&m| GroupMember::Replace(m))).collect();
    for (i, g) in ins.groups.iter().enumerate() {
        let what = if g.len() < 2 {
            Some("an insertion group has fewer than two members")
        } else if ascending(g).is_some() {
            Some("an insertion group's members are not strictly ascending")
        } else if !g.iter().any(|m| matches!(m, GroupMember::Insert(_))) {
            Some("an insertion group has no insertion member")
        } else if g.iter().any(|&m| match m {
            GroupMember::Replace(idx) => {
                usize::try_from(idx).ok().is_none_or(|k| k >= x.edits.len())
            }
            GroupMember::Insert(idx) => {
                usize::try_from(idx).ok().is_none_or(|k| k >= ins.edits.len())
            }
        }) {
            Some("an insertion group member is not the index of an edit")
        } else if g.iter().any(|m| grouped.contains(m)) {
            Some("an edit is in two groups")
        } else if i > 0 && ins.groups[i - 1] >= *g {
            Some("insertion groups are not strictly ascending")
        } else {
            None
        };
        if let Some(what) = what {
            return Some((Loc::InsertGroup(i), what));
        }
        grouped.extend(g.iter().copied());
    }
    for (i, s) in ins.kept.iter().enumerate() {
        if i > 0 && ins.kept[i - 1] >= *s {
            return Some((Loc::InsertKept(i), "kept insertion sites are not strictly ascending"));
        }
        if !offset_within(&x.files, s.file, s.at) {
            return Some((Loc::InsertKept(i), "a kept insertion site is not within its file"));
        }
    }
    for (i, s) in ins.unresolved.iter().enumerate() {
        if i > 0 && ins.unresolved[i - 1] >= *s {
            return Some((
                Loc::InsertUnresolved(i),
                "unresolved insertion sites are not strictly ascending",
            ));
        }
        if !offset_within(&x.files, s.file, s.at) {
            return Some((
                Loc::InsertUnresolved(i),
                "an unresolved insertion site is not within its file",
            ));
        }
    }
    for (i, r) in ins.refusals.iter().enumerate() {
        if i > 0 && ins.refusals[i - 1].cmp_key(r) != Ordering::Less {
            return Some((
                Loc::InsertRefusal(i),
                "insertion refusals are not strictly ascending by (cause, file, at, side, rank, subject)",
            ));
        }
        if !r.cause.is_of_site() {
            return Some((
                Loc::InsertRefusalCause(i),
                "an insertion refusal's cause is not a site cause",
            ));
        }
        if !offset_within(&x.files, r.file, r.at) {
            return Some((
                Loc::InsertRefusal(i),
                "an insertion refusal's offset is not within its file",
            ));
        }
        if r.cause == Cause::SiteRefused && r.reason == Reason::OutcomeOnly {
            return Some((
                Loc::InsertRefusalReason(i),
                "reason outcome_only is not a refusal reason",
            ));
        }
        if (r.reason == Reason::None) == (r.cause == Cause::SiteRefused) {
            return Some((
                Loc::InsertRefusalReason(i),
                "reason is none for site_refused or not none for another cause",
            ));
        }
        if r.subject.is_none() && r.display.is_some() {
            return Some((
                Loc::InsertRefusalDisplay(i),
                "a refusal without a subject has a display",
            ));
        }
        if let (Some(id), Some(disp)) = (r.subject, r.display.as_deref())
            && x.subjects
                .binary_search_by_key(&id, |s| s.id)
                .ok()
                .is_some_and(|j| x.subjects[j].display != disp)
        {
            return Some((
                Loc::InsertRefusalDisplay(i),
                "a refusal's display differs from its subject's display",
            ));
        }
        if r.other.is_some() && r.other_insert.is_some() {
            return Some((
                Loc::InsertRefusalOtherInsert(i),
                "an insertion refusal has both other and other_insert",
            ));
        }
        if let Some(p) = &r.other {
            if !within(&x.files, p) {
                return Some((
                    Loc::InsertRefusalOther(i),
                    "an insertion refusal's other range is not within its file",
                ));
            }
            if !matches!(
                r.cause,
                Cause::Contested | Cause::Overlap | Cause::Buried | Cause::WithGroup
            ) {
                return Some((
                    Loc::InsertRefusalOther(i),
                    "other is present for a cause other than contested, overlap, buried or with_group",
                ));
            }
        }
        if let Some(s) = &r.other_insert {
            if !offset_within(&x.files, s.file, s.at) {
                return Some((
                    Loc::InsertRefusalOtherInsert(i),
                    "an insertion refusal's other_insert site is not within its file",
                ));
            }
            if r.cause != Cause::WithGroup {
                return Some((
                    Loc::InsertRefusalOtherInsert(i),
                    "other_insert is present for a cause other than with_group",
                ));
            }
        }
        if let Some(what) = first_what(&r.first, r.observers) {
            return Some((Loc::InsertRefusalFirst(i), what));
        }
    }
    None
}

/// Row 19 (WP-139), for each instance in turn: strictly ascending by the
/// instance; its place the range of an edit or of a refusal of a site;
/// its `subjects` strictly ascending; `first` as row 14 says.
fn instance_violation(x: &EditSet) -> Violation {
    let sites: BTreeSet<(u64, u64, u64)> =
        x.refusals.iter().filter_map(|r| Some((r.file?, r.lo, r.hi))).collect();
    for (i, s) in x.instances.iter().enumerate() {
        let p = &s.instance.place;
        if i > 0 && x.instances[i - 1].instance >= s.instance {
            return Some((Loc::Instance(i), "instances are not strictly ascending"));
        }
        if !x.edited_instance(p) && !sites.contains(&(p.file, p.lo, p.hi)) {
            return Some((
                Loc::Instance(i),
                "an instance's place is the range of no edit and of no refusal of a site",
            ));
        }
        if ascending(&s.instance.subjects).is_some() {
            return Some((
                Loc::InstanceSubjects(i),
                "an instance's subjects are not strictly ascending",
            ));
        }
        if let Some(what) = first_what(&s.first, s.observers) {
            return Some((Loc::InstanceFirst(i), what));
        }
    }
    None
}

/// Row 7 for every edit in turn: strictly ascending by `(file,
/// lo, hi)`; `lo < hi` (or `lo <= hi` with non-empty `pieces` for a flat edit
/// set, never meeting a replace edit's endpoint); crosses no earlier edit of
/// its file; crosses no range an edit copies. `O((E + C) log C)` for `E`
/// edits and `C` copies.
fn geometry_violation(
    edits: &[Edit],
    insertions: &[InsertEdit],
    is_flat: bool,
) -> Option<(usize, &'static str)> {
    let copies = Copies::new(edits, insertions);
    let mut replace_ends: BTreeSet<(u64, u64)> = BTreeSet::new();
    if is_flat {
        for e in edits {
            if e.lo < e.hi {
                replace_ends.insert((e.file, e.lo));
                replace_ends.insert((e.file, e.hi));
            }
        }
    }
    // The edits of the current file with a `lo` below the current one that
    // contain the current `lo`, outermost first (a chain: the edits before
    // the first violation are disjoint or nested), and those with the
    // current `lo`, in list order.
    let mut open: Vec<(u64, u64)> = Vec::new();
    let mut group: Vec<(u64, u64)> = Vec::new();
    let mut at: Option<(u64, u64)> = None;
    for (i, e) in edits.iter().enumerate() {
        let r = (e.lo, e.hi);
        if i > 0 {
            let p = &edits[i - 1];
            if (p.file, p.lo, p.hi) >= (e.file, e.lo, e.hi) {
                return Some((i, "edits are not strictly ascending by (file, lo, hi)"));
            }
        }
        if !is_flat {
            if e.lo >= e.hi {
                return Some((i, "an edit's range is empty"));
            }
        } else if e.lo > e.hi {
            return Some((i, "an edit's range is inverted"));
        } else if e.lo == e.hi {
            if e.pieces.is_empty() {
                return Some((i, "a zero-width flat edit has no pieces"));
            }
            if replace_ends.contains(&(e.file, e.lo)) {
                return Some((
                    i,
                    "a zero-width flat edit meets a replace edit; merge into one flat edit",
                ));
            }
        }
        match at {
            Some((file, lo)) if file == e.file && lo == e.lo => {}
            Some((file, _)) if file == e.file => {
                // Edits of one `lo` are nested: the last is outermost.
                open.extend(group.drain(..).rev());
                while open.last().is_some_and(|t| t.1 <= e.lo) {
                    open.pop();
                }
            }
            _ => {
                open.clear();
                group.clear();
            }
        }
        at = Some((e.file, e.lo));
        if open.last().is_some_and(|&t| cross(t, r)) {
            return Some((i, "an edit crosses another edit"));
        }
        if e.lo < e.hi {
            group.push(r);
        }
        if e.lo < e.hi && copies.crossed_by(e.file, r) {
            return Some((i, "an edit crosses a range an edit copies"));
        }
    }
    if is_flat {
        return flat_geometry(edits);
    }
    None
}

/// The byte stage already expanded every carried edit. A flat set has
/// exactly one root edit per overlay span (§8.7, N).
fn flat_geometry(edits: &[Edit]) -> Option<(usize, &'static str)> {
    for (i, pair) in edits.windows(2).enumerate() {
        let [a, b] = pair else { unreachable!() };
        if a.file == b.file {
            if a.hi > b.lo {
                return Some((i + 1, "flat edits must be roots"));
            }
            if a.hi == b.lo && a.pieces.is_empty() && b.pieces.is_empty() {
                return Some((i + 1, "touching flat deletions must form one edit"));
            }
        }
    }
    for (i, edit) in edits.iter().enumerate() {
        for piece in &edit.pieces {
            let Piece::Copy(c) = piece else { continue };
            // The first possible carried root must start in [lo, hi).
            // An edit equal to or containing the source carries nothing.
            let n = edits.partition_point(|e| (e.file, e.lo) < (c.file, c.lo));
            if let Some(e) = edits.get(n)
                && e.file == c.file
                && e.lo < c.hi
                && e.hi <= c.hi
                && (e.lo, e.hi) != (c.lo, c.hi)
            {
                return Some((i, "a flat copy must not carry another edit"));
            }
        }
    }
    None
}

/// The non-empty ranges the edits copy, for the question "does this range
/// cross one of them".
struct Copies {
    /// `(file, lo, hi)` by `(file, lo)`, and a tree of the greatest `hi`.
    by_lo: Vec<(u64, u64, u64)>,
    max_hi: Tree,
    /// `(file, hi, lo)` by `(file, hi)`, and a tree of the least `lo`.
    by_hi: Vec<(u64, u64, u64)>,
    min_lo: Tree,
}

impl Copies {
    fn new(edits: &[Edit], insertions: &[InsertEdit]) -> Copies {
        let mut by_lo: Vec<(u64, u64, u64)> = edits
            .iter()
            .flat_map(|e| e.pieces.iter())
            .chain(insertions.iter().flat_map(|e| e.pieces.iter()))
            .filter_map(|p| match p {
                Piece::Copy(c) if c.lo < c.hi => Some((c.file, c.lo, c.hi)),
                _ => None,
            })
            .collect();
        let mut by_hi: Vec<(u64, u64, u64)> =
            by_lo.iter().map(|&(f, lo, hi)| (f, hi, lo)).collect();
        by_lo.sort_unstable();
        by_hi.sort_unstable();
        let max_hi = Tree::new(by_lo.iter().map(|c| c.2), 0, u64::max);
        let min_lo = Tree::new(by_hi.iter().map(|c| c.2), u64::MAX, u64::min);
        Copies { by_lo, max_hi, by_hi, min_lo }
    }

    /// Some copied range of `file` crosses `r`, a non-empty range: one
    /// starts inside `r` and ends after it, or ends inside it and starts
    /// before it.
    fn crossed_by(&self, file: u64, r: (u64, u64)) -> bool {
        let inside = |list: &[(u64, u64, u64)]| {
            let a = list.partition_point(|c| (c.0, c.1) <= (file, r.0));
            let b = list.partition_point(|c| (c.0, c.1) < (file, r.1));
            (a, b.max(a))
        };
        let (a, b) = inside(&self.by_lo);
        let starts_inside = self.max_hi.query(a, b) > r.1;
        let (a, b) = inside(&self.by_hi);
        let ends_inside = self.min_lo.query(a, b) < r.0;
        starts_inside || ends_inside
    }
}

/// A segment tree over a fixed list, answering `fold` over an index range.
struct Tree {
    n: usize,
    nodes: Vec<u64>,
    identity: u64,
    fold: fn(u64, u64) -> u64,
}

impl Tree {
    fn new(
        values: impl ExactSizeIterator<Item = u64>,
        identity: u64,
        fold: fn(u64, u64) -> u64,
    ) -> Tree {
        let n = values.len();
        let mut nodes = vec![identity; 2 * n];
        for (i, v) in values.enumerate() {
            nodes[n + i] = v;
        }
        for i in (1..n).rev() {
            nodes[i] = fold(nodes[2 * i], nodes[2 * i + 1]);
        }
        Tree { n, nodes, identity, fold }
    }

    /// `fold` over the values at indices `a..b`; the identity if empty.
    fn query(&self, a: usize, b: usize) -> u64 {
        let (mut a, mut b) = (a + self.n, b + self.n);
        let mut acc = self.identity;
        while a < b {
            if a & 1 == 1 {
                acc = (self.fold)(acc, self.nodes[a]);
                a += 1;
            }
            if b & 1 == 1 {
                b -= 1;
                acc = (self.fold)(acc, self.nodes[b]);
            }
            a /= 2;
            b /= 2;
        }
        acc
    }
}

/// Row 8 (the piece rules of §4.7), then row 9 (an edit's `subjects` and
/// `notes` strictly ascending, the tier rules of a replace claim), each
/// over every edit.
fn edit_violation(x: &EditSet) -> Violation {
    for (i, e) in x.edits.iter().enumerate() {
        if let Some((j, what)) = piece_violation(&x.files, &e.pieces) {
            return Some((Loc::Piece(i, j), what));
        }
    }
    for (i, e) in x.edits.iter().enumerate() {
        if ascending(&e.subjects).is_some() {
            return Some((Loc::EditSubjects(i), "an edit's subjects are not strictly ascending"));
        }
        if ascending(&e.notes).is_some() {
            return Some((Loc::EditNotes(i), "an edit's notes are not strictly ascending"));
        }
        if let Some(what) = tier_violation(e.tiers, Stance::Replace, e.macro_site.is_some()) {
            return Some((Loc::EditTiers(i), what));
        }
    }
    None
}

/// Row 10: the group rules of §4.7, over `edits`.
fn group_violation(x: &EditSet) -> Violation {
    let mut grouped = BTreeSet::new();
    for (i, g) in x.groups.iter().enumerate() {
        let what = if g.len() < 2 {
            Some("a group has fewer than two members")
        } else if ascending(g).is_some() {
            Some("a group's members are not strictly ascending")
        } else if g.iter().any(|&m| usize::try_from(m).ok().is_none_or(|m| m >= x.edits.len())) {
            Some("a group member is not the index of an edit")
        } else if g.iter().any(|m| grouped.contains(m)) {
            Some("an edit is in two groups")
        } else if i > 0 && x.groups[i - 1] >= *g {
            Some("groups are not strictly ascending")
        } else {
            None
        };
        if let Some(what) = what {
            return Some((Loc::Group(i), what));
        }
        grouped.extend(g.iter().copied());
    }
    None
}

/// Row 11: every place within its file's size, in field order.
fn place_violation(x: &EditSet) -> Violation {
    let f = &x.files;
    for (i, e) in x.edits.iter().enumerate() {
        if !within(f, &Place { file: e.file, lo: e.lo, hi: e.hi }) {
            return Some((Loc::Edit(i), "an edit's range is not within its file"));
        }
    }
    for (i, c) in x.changed.iter().enumerate() {
        if !within(f, &c.place) || (!x.is_flat() && c.place.lo == c.place.hi) {
            return Some((
                Loc::Changed(i),
                "a changed entry's place is empty or not within its file",
            ));
        }
    }
    if let Some(i) = x.kept.iter().position(|p| !within(f, p)) {
        return Some((Loc::Kept(i), "a kept range is not within its file"));
    }
    if let Some(i) = x.unresolved.iter().position(|p| !within(f, p)) {
        return Some((Loc::Unresolved(i), "an unresolved range is not within its file"));
    }
    for (i, r) in x.refusals.iter().enumerate() {
        let what = match r.file {
            None if r.lo != 0 || r.hi != 0 => Some("a refusal that is not of a site has a range"),
            Some(file) if !within(f, &Place { file, lo: r.lo, hi: r.hi }) => {
                Some("a refusal's range is not within its file")
            }
            _ if r.other.as_ref().is_some_and(|p| !within(f, p)) => {
                Some("a refusal's other range is not within its file")
            }
            _ => None,
        };
        if let Some(what) = what {
            return Some((Loc::Refusal(i), what));
        }
    }
    if let Some(i) =
        x.reports.iter().position(|r| r.report.place.as_ref().is_some_and(|p| !within(f, p)))
    {
        return Some((Loc::Report(i), "a report's place is not within its file"));
    }
    let outside = |x: &Failed| {
        x.failure.refusal.as_ref().and_then(|r| r.subject.as_ref()).is_some_and(|p| !within(f, p))
    };
    if let Some(i) = x.failures.iter().position(outside) {
        return Some((Loc::FailureSubject(i), "the refusal's subject is not within its file"));
    }
    None
}

/// Row 12: every file is named by a record: an edit, a copy piece, a
/// `changed`, `kept` or `unresolved` place, a refusal's `file` or `other`,
/// a report's place, a failure's `refusal.subject`.
fn named_violation(x: &EditSet) -> Violation {
    let mut named = vec![false; x.files.len()];
    let mut name = |f: u64| {
        if let Some(n) = usize::try_from(f).ok().and_then(|i| named.get_mut(i)) {
            *n = true;
        }
    };
    for e in &x.edits {
        name(e.file);
        for p in &e.pieces {
            if let Piece::Copy(c) = p {
                name(c.file);
            }
        }
    }
    for c in &x.changed {
        name(c.place.file);
    }
    for p in x.kept.iter().chain(&x.unresolved) {
        name(p.file);
    }
    for r in &x.refusals {
        if let Some(f) = r.file {
            name(f);
        }
        if let Some(p) = &r.other {
            name(p.file);
        }
    }
    for p in x.reports.iter().filter_map(|r| r.report.place.as_ref()) {
        name(p.file);
    }
    for f in &x.failures {
        if let Some(p) = f.failure.refusal.as_ref().and_then(|r| r.subject.as_ref()) {
            name(p.file);
        }
    }
    for e in &x.insertions.edits {
        name(e.file);
        for p in &e.pieces {
            if let Piece::Copy(c) = p {
                name(c.file);
            }
        }
    }
    for s in x.insertions.kept.iter().chain(&x.insertions.unresolved) {
        name(s.file);
    }
    for r in &x.insertions.refusals {
        name(r.file);
        if let Some(p) = &r.other {
            name(p.file);
        }
        if let Some(s) = &r.other_insert {
            name(s.file);
        }
    }
    if let Some(flat) = &x.flat {
        for p in flat.provenance.iter().chain(&flat.cancelled) {
            for o in &p.origins {
                name(o.file);
            }
        }
    }
    named.iter().position(|n| !n).map(|i| (Loc::File(i), "no record names the file"))
}

/// Row 13: a `changed` entry is in force iff an edit shares a byte with
/// its place (§6.2). `O(log E)` each: the edits of a file below the
/// place's `hi`, and the greatest `hi` among them.
fn in_force_violation(x: &EditSet) -> Violation {
    let e = &x.edits;
    // The greatest `hi` of the non-empty edits of one file up to each index.
    let mut reach: Vec<u64> = Vec::with_capacity(e.len());
    for i in 0..e.len() {
        let before = if i > 0 && e[i - 1].file == e[i].file { reach[i - 1] } else { 0 };
        let hi = if e[i].lo < e[i].hi { e[i].hi } else { 0 };
        reach.push(before.max(hi));
    }
    // A projected point has no byte to share, even inside a wider edit.
    let touched = |p: &Place| {
        let n = e.partition_point(|t| (t.file, t.lo) < (p.file, p.hi));
        p.lo < p.hi && n > 0 && e[n - 1].file == p.file && reach[n - 1] > p.lo
    };
    x.changed.iter().position(|c| c.in_force != touched(&c.place)).map(|i| {
        (Loc::ChangedInForce(i), "in_force is not whether an edit shares a byte with the place")
    })
}

fn first_what(first: &[Digest], observers: u64) -> Option<&'static str> {
    if first.len() > FIRST_MAX {
        Some("first has more than 8 entries")
    } else if first.len() as u64 > observers {
        Some("first has more entries than observers")
    } else {
        None
    }
}

/// A list's location and the `(first, observers)` of its records.
type FirstLists<'a> = (&'a dyn Fn(usize) -> Loc, Vec<(&'a [Digest], u64)>);

/// Row 14: `first` at most 8 entries and at most `observers`, an edit's
/// `notes` at most 8, in field order.
fn first_violation(x: &EditSet) -> Violation {
    for (i, e) in x.edits.iter().enumerate() {
        if e.notes.len() > FIRST_MAX {
            return Some((Loc::EditNotes(i), "notes has more than 8 entries"));
        }
        if let Some(what) = first_what(&e.first, e.observers) {
            return Some((Loc::EditFirst(i), what));
        }
    }
    let lists: [FirstLists<'_>; 4] = [
        (&Loc::ChangedFirst, x.changed.iter().map(|c| (c.first.as_slice(), c.observers)).collect()),
        (
            &Loc::RefusalFirst,
            x.refusals.iter().map(|c| (c.first.as_slice(), c.observers)).collect(),
        ),
        (&Loc::ReportFirst, x.reports.iter().map(|c| (c.first.as_slice(), c.observers)).collect()),
        (
            &Loc::FailureFirst,
            x.failures.iter().map(|c| (c.first.as_slice(), c.observers)).collect(),
        ),
    ];
    for (loc, list) in lists {
        for (i, (first, observers)) in list.into_iter().enumerate() {
            if let Some(what) = first_what(first, observers) {
                return Some((loc(i), what));
            }
        }
    }
    None
}

fn exempt_key(e: &Exempt) -> (&Digest, &Place, &[u8]) {
    (&e.key, &e.place, &e.reason)
}

/// The sort key of a failure: `(kind, message, place)`, a place as
/// `(file, line, column)`.
type FailureKey<'a> = (FailureKind, &'a [u8], Option<(&'a [u8], u64, u64)>);

/// `(kind, message, place)`, an absent place first (§6).
fn failure_cmp(a: &Failed, b: &Failed) -> Ordering {
    fn key(f: &Failed) -> FailureKey<'_> {
        let x = &f.failure;
        (
            x.kind,
            x.message.as_bytes(),
            x.place.as_ref().map(|p| (p.file.as_slice(), p.line, p.column)),
        )
    }
    key(a).cmp(&key(b))
}

/// The first `i > 0` with `list[i - 1]` not below `list[i]` by `cmp`.
fn first_unsorted<T>(list: &[T], cmp: impl Fn(&T, &T) -> Ordering) -> Option<usize> {
    (1..list.len()).find(|&i| cmp(&list[i - 1], &list[i]) != Ordering::Less)
}

/// Row 15: `changed`, `kept`, `unresolved`, `refusals`, `reports`,
/// `failures` strictly ascending in their keys.
fn order_violation(x: &EditSet) -> Violation {
    if let Some(i) = first_unsorted(&x.changed, |a, b| exempt_key(a).cmp(&exempt_key(b))) {
        return Some((
            Loc::Changed(i),
            "changed is not strictly ascending by (key, place, reason)",
        ));
    }
    if let Some(i) = ascending(&x.kept) {
        return Some((Loc::Kept(i), "kept is not strictly ascending"));
    }
    if let Some(i) = ascending(&x.unresolved) {
        return Some((Loc::Unresolved(i), "unresolved is not strictly ascending"));
    }
    if let Some(i) = first_unsorted(&x.refusals, Refusal::cmp_key) {
        return Some((
            Loc::Refusal(i),
            "refusals are not strictly ascending by (cause, file, lo, hi, subject)",
        ));
    }
    if let Some(i) = first_unsorted(&x.reports, |a, b| a.report.cmp(&b.report)) {
        return Some((Loc::Report(i), "reports are not strictly ascending"));
    }
    if let Some(i) = first_unsorted(&x.failures, failure_cmp) {
        return Some((
            Loc::Failure(i),
            "failures are not strictly ascending by (kind, message, place)",
        ));
    }
    None
}

/// Row 17: a refusal's fields against its cause, for each refusal in turn
/// (§6): `file` present iff of a site; a refusal of a subject but
/// `no_subject` has a `subject`, and `no_subject`, `no_observer`, `no_edit`
/// and `rule_conflict` have none, nor has `header_units` (G1, WP-174 I0);
/// no `macro` but of a site; `other` only
/// for `contested`, `overlap`, `buried` and `with_group`; `observers` 0 for the four
/// without a subject (row 14 then makes `first` empty); a `no_edit`
/// refusal only in a set with no edit, and beside no refusal that needs a
/// `replace` claim (§5.5: "with `no_edit` if no observer claimed a
/// `replace`").
fn refusal_violation(x: &EditSet) -> Violation {
    let of_replace = |c: Cause| {
        matches!(
            c,
            Cause::Contested
                | Cause::Divergent
                | Cause::Overlap
                | Cause::FileDiffers
                | Cause::Cyclic
                | Cause::Buried
                | Cause::WithGroup
        )
    };
    for (i, r) in x.refusals.iter().enumerate() {
        let c = r.cause;
        let alone =
            matches!(c, Cause::NoSubject | Cause::NoObserver | Cause::NoEdit | Cause::RuleConflict);
        let found = if r.file.is_some() != c.is_of_site() {
            Some((
                Loc::RefusalFile(i),
                "file is absent for a refusal of a site or present for another cause",
            ))
        } else if c.is_of_subject() && !alone && r.subject.is_none() {
            Some((Loc::RefusalSubject(i), "a refusal of a subject has no subject"))
        } else if alone && r.subject.is_some() {
            Some((
                Loc::RefusalSubject(i),
                "a no_subject, no_observer, no_edit or rule_conflict refusal has a subject",
            ))
        } else if c == Cause::HeaderUnits && r.subject.is_some() {
            Some((Loc::RefusalSubject(i), "a header_units refusal has a subject"))
        } else if r.subject.is_none() && r.display.is_some() {
            Some((Loc::RefusalDisplay(i), "a refusal without a subject has a display"))
        } else if let (Some(id), Some(disp)) = (r.subject, r.display.as_deref())
            && x.subjects
                .binary_search_by_key(&id, |s| s.id)
                .ok()
                .is_some_and(|j| x.subjects[j].display != disp)
        {
            Some((Loc::RefusalDisplay(i), "a refusal's display differs from its subject's display"))
        } else if !c.is_of_site() && r.macro_site.is_some() {
            Some((Loc::RefusalMacro(i), "a refusal that is not of a site has a macro"))
        } else if r.other.is_some()
            && !matches!(c, Cause::Contested | Cause::Overlap | Cause::Buried | Cause::WithGroup)
        {
            Some((
                Loc::RefusalOther(i),
                "other is present for a cause other than contested, overlap, buried or with_group",
            ))
        } else if alone && r.observers != 0 {
            Some((
                Loc::RefusalObservers(i),
                "a no_subject, no_observer, no_edit or rule_conflict refusal has observers",
            ))
        } else if c == Cause::NoEdit && x.has_edits() {
            Some((Loc::Refusal(i), "a no_edit refusal is in a set with an edit"))
        } else if c == Cause::NoEdit
            && (x.refusals.iter().any(|r| of_replace(r.cause))
                || x.insertions.refusals.iter().any(|r| of_replace(r.cause)))
        {
            Some((
                Loc::Refusal(i),
                "a no_edit refusal is beside a contested, divergent, overlap, file_differs, cyclic, buried or with_group refusal",
            ))
        } else {
            None
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Row 18: the counter rules of `spec/model.md` §8.1, for each counter in turn.
fn counter_violation(counters: &[Counter]) -> Violation {
    for (i, c) in counters.iter().enumerate() {
        if !is_counter_name(&c.name) {
            return Some((Loc::CounterName(i), "counter name is not [a-z0-9_]+(.[a-z0-9_]+)*"));
        }
        if i > 0 && counters[i - 1].name >= c.name {
            return Some((Loc::Counter(i), "counters are not strictly ascending by name"));
        }
    }
    None
}

/// Row 19: an accepted non-flat set has an edit or admitted residue.
/// F(0) and a fully cancelled flat image can be empty (§8.7).
/// No accepted set has a refusal of a subject,
/// `no_observer` or `rule_conflict`; a refused set has a refusal (§5.5:
/// "with the refusals that explain it, or with `no_edit`"); a set with a
/// `header_units` refusal is refused (G1, WP-174 I0).
fn state_violation(x: &EditSet) -> Violation {
    let forces = |r: &Refusal| {
        r.cause.is_of_subject() || matches!(r.cause, Cause::NoObserver | Cause::RuleConflict)
    };
    let what = match x.state {
        SetState::Accepted
            if (!x.is_flat() && !x.has_edits() && x.residue.is_empty())
                || x.refusals.iter().any(forces) =>
        {
            "an edit set with no edit, or with a refusal of a subject, no_observer or \
             rule_conflict, is not refused"
        }
        SetState::Refused if !x.has_refusals() => "a refused edit set has no refusal",
        SetState::Accepted if x.refusals.iter().any(|r| r.cause == Cause::HeaderUnits) => {
            "an edit set with a header_units refusal is not refused"
        }
        _ => return None,
    };
    Some((Loc::State, what))
}

pub(super) fn check(x: &EditSet) -> std::result::Result<(), (String, &'static str)> {
    violation(x, version_of(x)).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

fn residue_violation(x: &EditSet) -> Violation {
    if x.residue.is_empty() {
        return None;
    }
    if x.state != SetState::Accepted {
        return Some((Loc::Residue(0), "a refused edit set has residue"));
    }
    if let Some((i, what)) = residue::violation(&x.residue, |path| {
        x.file_index(path).map(|file| x.files[file as usize].size)
    }) {
        return Some((Loc::Residue(i), what));
    }
    let mut sites = BTreeSet::new();
    let mut record = |cause: Cause, place: Place, pin_site: PinSite| {
        if cause.is_residue_eligible() && x.pins_of(pin_site).is_none_or(<[_]>::is_empty) {
            sites.insert(place);
            true
        } else {
            false
        }
    };
    for (i, r) in x.refusals.iter().enumerate() {
        let place = r.file.map(|file| Place { file, lo: r.lo, hi: r.hi });
        if !place.is_some_and(|p| record(r.cause, p, PinSite::Range(p))) {
            return Some((Loc::Refusal(i), "residue cannot admit this refusal"));
        }
    }
    for (i, r) in x.insertions.refusals.iter().enumerate() {
        let site = InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank };
        let place = Place { file: r.file, lo: r.at, hi: r.at };
        if !record(r.cause, place, PinSite::Insert(site)) {
            return Some((Loc::InsertRefusal(i), "residue cannot admit this refusal"));
        }
    }
    for (i, r) in x.residue.iter().enumerate() {
        let file = x.file_index(&r.path).expect("residue files checked above");
        if !sites.remove(&Place { file, lo: r.lo, hi: r.hi }) {
            return Some((Loc::Residue(i), "a residue site has no matching refusal"));
        }
    }
    if !sites.is_empty() {
        return Some((Loc::Residue(0), "a refusal has no matching residue site"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

fn enc_digests(e: &mut Encoder, list: &[Digest]) {
    e.count(list.len());
    for d in list {
        e.digest(d);
    }
}

fn enc_bytes_list(e: &mut Encoder, list: &[Vec<u8>]) {
    e.count(list.len());
    for b in list {
        e.bytes(b);
    }
}

#[allow(clippy::too_many_lines, reason = "one statement per field of spec/edits.md §6")]
pub(super) fn encode(x: &EditSet, extras: &[Extra<'_>]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.uv(x.scheme).digest(&x.plan).uv(x.round).digest(&x.transform).digest(&x.basis);
    enc_enum(&mut e, x.state);
    e.count(x.files.len());
    for f in &x.files {
        enc_file_ref(&mut e, f);
    }
    e.count(x.subjects.len());
    for s in &x.subjects {
        enc_subject(&mut e, s);
    }
    e.count(x.rules.len());
    for r in &x.rules {
        r.encode(&mut e);
    }
    e.count(x.edits.len());
    for t in &x.edits {
        e.uv(t.file).uv(t.lo).uv(t.hi).count(t.pieces.len());
        for p in &t.pieces {
            enc_piece(&mut e, p);
        }
        enc_digests(&mut e, &t.subjects);
        e.uv(t.tiers);
        enc_macro(&mut e, t.macro_site.as_ref());
        enc_bytes_list(&mut e, &t.notes);
        e.uv(t.observers).uv(t.votes);
        enc_digests(&mut e, &t.first);
    }
    e.count(x.groups.len());
    for g in &x.groups {
        e.count(g.len());
        for &m in g {
            e.uv(m);
        }
    }
    e.count(x.changed.len());
    for c in &x.changed {
        e.digest(&c.key);
        enc_place(&mut e, &c.place);
        e.bytes(&c.reason).bool(c.in_force).uv(c.observers);
        enc_digests(&mut e, &c.first);
    }
    for list in [&x.kept, &x.unresolved] {
        e.count(list.len());
        for p in list {
            enc_place(&mut e, p);
        }
    }
    e.count(x.refusals.len());
    for r in &x.refusals {
        enc_enum(&mut e, r.cause);
        enc_opt(&mut e, r.file.as_ref(), |e, f| {
            e.uv(*f);
        });
        e.uv(r.lo).uv(r.hi);
        enc_enum(&mut e, r.reason);
        enc_opt(&mut e, r.subject.as_ref(), |e, k| {
            e.digest(k);
        });
        enc_opt(&mut e, r.display.as_ref(), |e, s| {
            e.str(s);
        });
        enc_macro(&mut e, r.macro_site.as_ref());
        enc_opt(&mut e, r.other.as_ref(), enc_place);
        e.uv(r.observers);
        enc_digests(&mut e, &r.first);
    }
    e.count(x.reports.len());
    for r in &x.reports {
        enc_report(&mut e, &r.report);
        e.uv(r.observers);
        enc_digests(&mut e, &r.first);
    }
    e.count(x.failures.len());
    for f in &x.failures {
        enc_failure(&mut e, &f.failure);
        e.uv(f.observers);
        enc_digests(&mut e, &f.first);
    }
    enc_digests(&mut e, &x.unparsed);
    e.count(x.counters.len());
    for c in &x.counters {
        e.str(&c.name).uv(c.value);
    }
    e.count(x.instances.len());
    for s in &x.instances {
        enc_instance(&mut e, &s.instance);
        e.uv(s.observers);
        enc_digests(&mut e, &s.first);
    }
    let version = version_of(x);
    if version >= 4 {
        e.count(x.unresolved_reasons.len());
        for r in &x.unresolved_reasons {
            enc_place(&mut e, &r.place);
            enc_enum(&mut e, r.reason);
            e.str(&r.text).uv(r.observers);
            enc_digests(&mut e, &r.first);
        }
    }
    let mut ie = Encoder::new();
    let mut pe = Encoder::new();
    let mut re = Encoder::new();
    let mut fe = Encoder::new();
    let mut sections: Vec<(u64, &[u8])> = vec![(SET, e.as_bytes())];
    if !x.insertions.is_empty() {
        enc_insertions(&mut ie, &x.insertions);
        sections.push((INSERTIONS, ie.as_bytes()));
    }
    if !x.pins.is_empty() {
        pins::encode(&mut pe, &x.pins);
        sections.push((PINS, pe.as_bytes()));
    }
    if !x.residue.is_empty() {
        residue::encode(&mut re, &x.residue);
        sections.push((RESIDUE, re.as_bytes()));
    }
    if let Some(f) = &x.flat {
        flat::encode(&mut fe, f);
        sections.push((FLAT, fe.as_bytes()));
    }
    seal(EditSet::KIND, version, &sections, extras)
}

fn enc_insertions(e: &mut Encoder, ins: &SetInsertions) {
    e.count(ins.edits.len());
    for t in &ins.edits {
        e.uv(t.file).uv(t.at);
        enc_enum(e, t.side);
        e.uv(u64::from(t.rank));
        enc_token(e, &t.token);
        e.count(t.pieces.len());
        for p in &t.pieces {
            enc_piece(e, p);
        }
        enc_digests(e, &t.subjects);
        e.uv(t.tiers);
        enc_macro(e, t.macro_site.as_ref());
        enc_bytes_list(e, &t.notes);
        e.uv(t.observers).uv(t.votes);
        enc_digests(e, &t.first);
    }
    e.count(ins.groups.len());
    for g in &ins.groups {
        e.count(g.len());
        for &m in g {
            enc_group_member(e, m);
        }
    }
    for list in [&ins.kept, &ins.unresolved] {
        e.count(list.len());
        for s in list {
            enc_site(e, s);
        }
    }
    e.count(ins.refusals.len());
    for r in &ins.refusals {
        enc_enum(e, r.cause);
        e.uv(r.file).uv(r.at);
        enc_enum(e, r.side);
        e.uv(u64::from(r.rank));
        enc_enum(e, r.reason);
        enc_opt(e, r.subject.as_ref(), |e, k| {
            e.digest(k);
        });
        enc_opt(e, r.display.as_ref(), |e, s| {
            e.str(s);
        });
        enc_macro(e, r.macro_site.as_ref());
        enc_opt(e, r.other.as_ref(), enc_place);
        enc_opt(e, r.other_insert.as_ref(), enc_site);
        e.uv(r.observers);
        enc_digests(e, &r.first);
    }
}

/// File offsets of the fields an invariant can name.
#[derive(Debug, Default)]
struct Offsets {
    scheme: usize,
    state: usize,
    file: Vec<usize>,
    subject: Vec<[usize; 4]>,
    rule: Vec<usize>,
    edit: Vec<EditOffsets>,
    group: Vec<usize>,
    changed: Vec<[usize; 3]>,
    kept: Vec<usize>,
    unresolved: Vec<usize>,
    refusal: Vec<RefusalOffsets>,
    report: Vec<[usize; 2]>,
    failure: Vec<[usize; 3]>,
    counter: Vec<usize>,
    instance: Vec<[usize; 3]>,
    unresolved_reasons: usize,
    unresolved_reason: Vec<[usize; 3]>,
    insert_edit: Vec<InsertEditOffsets>,
    insert_group: Vec<usize>,
    insert_kept: Vec<usize>,
    insert_unresolved: Vec<usize>,
    insert_refusal: Vec<InsertRefusalOffsets>,
    pins: Option<pins::Offsets>,
    residue: Vec<usize>,
    flat: Option<flat::Offsets>,
}

#[derive(Debug, Default)]
struct InsertEditOffsets {
    start: usize,
    token: usize,
    pieces: usize,
    piece: Vec<usize>,
    subjects: usize,
    tiers: usize,
    notes: usize,
    observers: usize,
    votes: usize,
    first: usize,
}

#[derive(Debug, Default)]
struct InsertRefusalOffsets {
    start: usize,
    cause: usize,
    reason: usize,
    display: usize,
    other: usize,
    other_insert: usize,
    first: usize,
}

#[derive(Debug, Default)]
struct RefusalOffsets {
    start: usize,
    file: usize,
    reason: usize,
    subject: usize,
    display: usize,
    macro_site: usize,
    other: usize,
    observers: usize,
    first: usize,
}

#[derive(Debug, Default)]
struct EditOffsets {
    start: usize,
    piece: Vec<usize>,
    subjects: usize,
    tiers: usize,
    notes: usize,
    first: usize,
}

impl Offsets {
    fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Scheme => self.scheme,
            Loc::State => self.state,
            Loc::File(i) => self.file[i],
            Loc::Subject(i) => self.subject[i][0],
            Loc::SubjectRule(i) => self.subject[i][1],
            Loc::SubjectOf(i) => self.subject[i][2],
            Loc::SubjectFlags(i) => self.subject[i][3],
            Loc::Rule(i) => self.rule[i],
            Loc::Edit(i) => self.edit[i].start,
            Loc::Piece(i, j) => self.edit[i].piece[j],
            Loc::EditSubjects(i) => self.edit[i].subjects,
            Loc::EditTiers(i) => self.edit[i].tiers,
            Loc::EditNotes(i) => self.edit[i].notes,
            Loc::EditFirst(i) => self.edit[i].first,
            Loc::Group(i) => self.group[i],
            Loc::Changed(i) => self.changed[i][0],
            Loc::ChangedInForce(i) => self.changed[i][2],
            Loc::ChangedFirst(i) => self.changed[i][1],
            Loc::Kept(i) => self.kept[i],
            Loc::Unresolved(i) => self.unresolved[i],
            Loc::Refusal(i) => self.refusal[i].start,
            Loc::RefusalFile(i) => self.refusal[i].file,
            Loc::RefusalReason(i) => self.refusal[i].reason,
            Loc::RefusalSubject(i) => self.refusal[i].subject,
            Loc::RefusalDisplay(i) => self.refusal[i].display,
            Loc::RefusalMacro(i) => self.refusal[i].macro_site,
            Loc::RefusalOther(i) => self.refusal[i].other,
            Loc::RefusalObservers(i) => self.refusal[i].observers,
            Loc::RefusalFirst(i) => self.refusal[i].first,
            Loc::Report(i) => self.report[i][0],
            Loc::ReportFirst(i) => self.report[i][1],
            Loc::Failure(i) => self.failure[i][0],
            Loc::FailureFirst(i) => self.failure[i][1],
            Loc::FailureSubject(i) => self.failure[i][2],
            Loc::CounterName(i) | Loc::Counter(i) => self.counter[i],
            Loc::Instance(i) => self.instance[i][0],
            Loc::InstanceSubjects(i) => self.instance[i][1],
            Loc::InstanceFirst(i) => self.instance[i][2],
            Loc::UnresolvedReasons => self.unresolved_reasons,
            Loc::UnresolvedReason(i) => self.unresolved_reason[i][0],
            Loc::UnresolvedReasonReason(i) => self.unresolved_reason[i][1],
            Loc::UnresolvedReasonFirst(i) => self.unresolved_reason[i][2],
            Loc::InsertEdit(i) => self.insert_edit[i].start,
            Loc::InsertToken(i) => self.insert_edit[i].token,
            Loc::InsertPieces(i) => self.insert_edit[i].pieces,
            Loc::InsertPiece(i, j) => self.insert_edit[i].piece[j],
            Loc::InsertSubjects(i) => self.insert_edit[i].subjects,
            Loc::InsertTiers(i) => self.insert_edit[i].tiers,
            Loc::InsertNotes(i) => self.insert_edit[i].notes,
            Loc::InsertObservers(i) => self.insert_edit[i].observers,
            Loc::InsertVotes(i) => self.insert_edit[i].votes,
            Loc::InsertFirst(i) => self.insert_edit[i].first,
            Loc::InsertGroup(i) => self.insert_group[i],
            Loc::InsertKept(i) => self.insert_kept[i],
            Loc::InsertUnresolved(i) => self.insert_unresolved[i],
            Loc::InsertRefusal(i) => self.insert_refusal[i].start,
            Loc::InsertRefusalCause(i) => self.insert_refusal[i].cause,
            Loc::InsertRefusalReason(i) => self.insert_refusal[i].reason,
            Loc::InsertRefusalDisplay(i) => self.insert_refusal[i].display,
            Loc::InsertRefusalOther(i) => self.insert_refusal[i].other,
            Loc::InsertRefusalOtherInsert(i) => self.insert_refusal[i].other_insert,
            Loc::InsertRefusalFirst(i) => self.insert_refusal[i].first,
            Loc::Pins(l) => self
                .pins
                .as_ref()
                .map_or_else(|| unreachable!("a pins violation without pins"), |o| o.of(l)),
            Loc::Residue(i) => self.residue[i],
            Loc::Flat(l) => self
                .flat
                .as_ref()
                .map_or_else(|| unreachable!("a flat violation without flat"), |o| o.of(l)),
        }
    }
}

fn dec_digests(d: &mut Decoder<'_>) -> Result<Vec<Digest>> {
    dec_list(d, None, Decoder::digest)
}

/// `observers: uv, first: list<digest>`, recording the offset of `first`.
fn dec_counts(d: &mut Decoder<'_>, first_at: &mut usize) -> Result<(u64, Vec<Digest>)> {
    let observers = d.uv()?;
    *first_at = d.offset();
    Ok((observers, dec_digests(d)?))
}

/// The first version read: version 3 (`docs/wp/WP-160.md`) added
/// `Refusal.display`, and no reader of older versions is kept before a
/// release (`spec/edits.md` §6).
const SINCE: u32 = 3;

/// The message of a version this reader no longer reads.
const OLD_VERSION: &str = "container version older than supported";

/// The edit set, its unknown ignorable sections and its content id.
#[allow(clippy::too_many_lines, reason = "one statement per field of spec/edits.md §6")]
pub(super) fn decode(bytes: &[u8]) -> Result<(EditSet, Vec<Extra<'_>>, Digest)> {
    let opened =
        open(bytes, EditSet::KIND, EditSet::VERSION, [SET, INSERTIONS, PINS, RESIDUE, FLAT])?;
    if opened.version < SINCE {
        return Err(Error::new(ErrorKind::UnsupportedVersion, 12, OLD_VERSION));
    }
    let [section, ins_section, pins_section, residue_section, flat_section] = opened.sections;
    let mut section = super::required(section, opened.end, "edit set has no set section")?;
    let d = &mut section;
    let mut o = Offsets { scheme: d.offset(), ..Offsets::default() };
    let scheme = d.uv()?;
    let plan = d.digest()?;
    let round = d.uv()?;
    let transform = d.digest()?;
    let basis = d.digest()?;
    o.state = d.offset();
    let state = dec_enum(d)?;
    let files = dec_list(d, Some(&mut o.file), dec_file_ref)?;
    let subjects = dec_list(d, None, |d| {
        let (s, at) = dec_subject(d)?;
        o.subject.push(at);
        Ok(s)
    })?;
    let rules = dec_list(d, Some(&mut o.rule), crate::keys::Rule::decode)?;
    let edits = dec_list(d, None, |d| {
        let mut eo = EditOffsets { start: d.offset(), ..EditOffsets::default() };
        let file = d.uv()?;
        let lo = d.uv()?;
        let hi = d.uv()?;
        let pieces = dec_list(d, Some(&mut eo.piece), dec_piece)?;
        eo.subjects = d.offset();
        let subjects = dec_digests(d)?;
        eo.tiers = d.offset();
        let tiers = d.uv()?;
        let macro_site = dec_macro(d)?;
        eo.notes = d.offset();
        let notes = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        let observers = d.uv()?;
        let votes = d.uv()?;
        eo.first = d.offset();
        let first = dec_digests(d)?;
        o.edit.push(eo);
        Ok(Edit {
            file,
            lo,
            hi,
            pieces,
            subjects,
            tiers,
            macro_site,
            notes,
            observers,
            votes,
            first,
        })
    })?;
    let groups = dec_list(d, Some(&mut o.group), |d| dec_list(d, None, Decoder::uv))?;
    let changed = dec_list(d, None, |d| {
        let start = d.offset();
        let key = d.digest()?;
        let place = dec_place(d)?;
        let reason = d.bytes()?.to_vec();
        let in_force_at = d.offset();
        let in_force = d.bool()?;
        let mut first_at = 0;
        let (observers, first) = dec_counts(d, &mut first_at)?;
        o.changed.push([start, first_at, in_force_at]);
        Ok(Exempt { key, place, reason, in_force, observers, first })
    })?;
    let kept = dec_list(d, Some(&mut o.kept), dec_place)?;
    let unresolved = dec_list(d, Some(&mut o.unresolved), dec_place)?;
    let refusals = dec_list(d, None, |d| {
        let mut ro = RefusalOffsets { start: d.offset(), ..RefusalOffsets::default() };
        let cause = dec_enum(d)?;
        ro.file = d.offset();
        let file = dec_opt(d, Decoder::uv)?;
        let lo = d.uv()?;
        let hi = d.uv()?;
        ro.reason = d.offset();
        let reason = dec_enum(d)?;
        ro.subject = d.offset();
        let subject = dec_opt(d, Decoder::digest)?;
        ro.display = d.offset();
        let display = dec_opt(d, |d| Ok(d.str()?.to_owned()))?;
        ro.macro_site = d.offset();
        let macro_site = dec_macro(d)?;
        ro.other = d.offset();
        let other = dec_opt(d, dec_place)?;
        ro.observers = d.offset();
        let (observers, first) = dec_counts(d, &mut ro.first)?;
        o.refusal.push(ro);
        Ok(Refusal {
            cause,
            file,
            lo,
            hi,
            reason,
            subject,
            display,
            macro_site,
            other,
            observers,
            first,
        })
    })?;
    let reports = dec_list(d, None, |d| {
        let start = d.offset();
        let report = dec_report(d)?;
        let mut first_at = 0;
        let (observers, first) = dec_counts(d, &mut first_at)?;
        o.report.push([start, first_at]);
        Ok(Reported { report, observers, first })
    })?;
    let failures = dec_list(d, None, |d| {
        let start = d.offset();
        let (failure, subject_at) = dec_failure(d)?;
        let mut first_at = 0;
        let (observers, first) = dec_counts(d, &mut first_at)?;
        o.failure.push([start, first_at, subject_at]);
        Ok(Failed { failure, observers, first })
    })?;
    let unparsed = dec_digests(d)?;
    let counters = dec_list(d, Some(&mut o.counter), |d| {
        Ok(Counter { name: d.str()?.to_owned(), value: d.uv()? })
    })?;
    let instances = dec_list(d, None, |d| {
        let start = d.offset();
        let (instance, subjects_at) = dec_instance(d)?;
        let mut first_at = 0;
        let (observers, first) = dec_counts(d, &mut first_at)?;
        o.instance.push([start, subjects_at, first_at]);
        Ok(Seen { instance, observers, first })
    })?;
    o.unresolved_reasons = d.offset();
    let unresolved_reasons = if opened.version >= 4 {
        dec_list(d, None, |d| {
            let start = d.offset();
            let place = dec_place(d)?;
            let reason_at = d.offset();
            let reason = dec_enum(d)?;
            let text = d.str()?.to_owned();
            let mut first_at = 0;
            let (observers, first) = dec_counts(d, &mut first_at)?;
            o.unresolved_reason.push([start, reason_at, first_at]);
            Ok(UnresolvedReason { place, reason, text, observers, first })
        })?
    } else {
        Vec::new()
    };
    section.finish()?;
    let insertions = match ins_section {
        None => SetInsertions::default(),
        Some(mut id) => {
            let start = id.offset();
            let ins = dec_insertions(&mut id, &mut o)?;
            id.finish()?;
            if ins.is_empty() {
                return Err(malformed(start, "an insertions section is empty"));
            }
            ins
        }
    };
    let pins = match pins_section {
        None => Vec::new(),
        Some(mut pd) => {
            let start = pd.offset();
            let (entries, po) = pins::decode(&mut pd)?;
            pd.finish()?;
            if entries.is_empty() {
                return Err(malformed(start, "a pins section is empty"));
            }
            o.pins = Some(po);
            entries
        }
    };
    let flat = match flat_section {
        None => None,
        Some(mut fd) => {
            let (f, fo) = flat::decode(&mut fd)?;
            fd.finish()?;
            o.flat = Some(fo);
            Some(f)
        }
    };
    let x = EditSet {
        scheme,
        plan,
        round,
        transform,
        basis,
        state,
        files,
        subjects,
        rules,
        edits,
        groups,
        changed,
        kept,
        unresolved,
        refusals,
        reports,
        failures,
        unparsed,
        counters,
        instances,
        unresolved_reasons,
        insertions,
        pins,
        residue: residue::decode(residue_section, &mut o.residue)?,
        flat,
    };
    if let Some((l, what)) = violation(&x, opened.version) {
        return Err(malformed(o.of(l), what));
    }
    Ok((x, opened.extras, opened.content_id))
}

fn dec_insertions(d: &mut Decoder<'_>, o: &mut Offsets) -> Result<SetInsertions> {
    let edits = dec_list(d, None, |d| {
        let mut eo = InsertEditOffsets { start: d.offset(), ..InsertEditOffsets::default() };
        let file = d.uv()?;
        let at = d.uv()?;
        let side = dec_enum(d)?;
        let rank = dec_rank(d)?;
        eo.token = d.offset();
        let token = dec_token(d)?;
        eo.pieces = d.offset();
        let pieces = dec_list(d, Some(&mut eo.piece), dec_piece)?;
        eo.subjects = d.offset();
        let subjects = dec_digests(d)?;
        eo.tiers = d.offset();
        let tiers = d.uv()?;
        let macro_site = dec_macro(d)?;
        eo.notes = d.offset();
        let notes = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        eo.observers = d.offset();
        let observers = d.uv()?;
        eo.votes = d.offset();
        let votes = d.uv()?;
        eo.first = d.offset();
        let first = dec_digests(d)?;
        o.insert_edit.push(eo);
        Ok(InsertEdit {
            file,
            at,
            side,
            rank,
            token,
            pieces,
            subjects,
            tiers,
            macro_site,
            notes,
            observers,
            votes,
            first,
        })
    })?;
    let groups = dec_list(d, Some(&mut o.insert_group), |d| dec_list(d, None, dec_group_member))?;
    let kept = dec_list(d, Some(&mut o.insert_kept), dec_site)?;
    let unresolved = dec_list(d, Some(&mut o.insert_unresolved), dec_site)?;
    let refusals = dec_list(d, None, |d| {
        let mut ro = InsertRefusalOffsets { start: d.offset(), ..InsertRefusalOffsets::default() };
        ro.cause = d.offset();
        let cause = dec_enum(d)?;
        let file = d.uv()?;
        let at = d.uv()?;
        let side = dec_enum(d)?;
        let rank = dec_rank(d)?;
        ro.reason = d.offset();
        let reason = dec_enum(d)?;
        let subject = dec_opt(d, Decoder::digest)?;
        ro.display = d.offset();
        let display = dec_opt(d, |d| Ok(d.str()?.to_owned()))?;
        let macro_site = dec_macro(d)?;
        ro.other = d.offset();
        let other = dec_opt(d, dec_place)?;
        ro.other_insert = d.offset();
        let other_insert = dec_opt(d, dec_site)?;
        let (observers, first) = dec_counts(d, &mut ro.first)?;
        o.insert_refusal.push(ro);
        Ok(InsertRefusal {
            cause,
            file,
            at,
            side,
            rank,
            reason,
            subject,
            display,
            macro_site,
            other,
            other_insert,
            observers,
            first,
        })
    })?;
    Ok(SetInsertions { edits, groups, kept, unresolved, refusals })
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 5] = [
    SectionName { id: SET, name: "set", required: true },
    SectionName { id: INSERTIONS, name: "insertions", required: false },
    SectionName { id: PINS, name: "pins", required: false },
    SectionName { id: RESIDUE, name: "residue", required: false },
    SectionName { id: FLAT, name: "flat", required: false },
];

const FIELDS: [&str; 20] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "basis",
    "state",
    "files",
    "subjects",
    "rules",
    "edits",
    "groups",
    "changed",
    "kept",
    "unresolved",
    "refusals",
    "reports",
    "failures",
    "unparsed",
    "counters",
    "instances",
];
const FIELDS_V4: [&str; 21] = [
    "scheme",
    "plan",
    "round",
    "transform",
    "basis",
    "state",
    "files",
    "subjects",
    "rules",
    "edits",
    "groups",
    "changed",
    "kept",
    "unresolved",
    "refusals",
    "reports",
    "failures",
    "unparsed",
    "counters",
    "instances",
    "unresolved_reasons",
];
const UNRESOLVED_REASON: [&str; 5] = ["place", "reason", "text", "observers", "first"];
const EDIT: [&str; 11] = [
    "file",
    "lo",
    "hi",
    "pieces",
    "subjects",
    "tiers",
    "macro",
    "notes",
    "observers",
    "votes",
    "first",
];
const EXEMPT: [&str; 6] = ["key", "place", "reason", "in_force", "observers", "first"];
const REFUSAL: [&str; 11] = [
    "cause",
    "file",
    "lo",
    "hi",
    "reason",
    "subject",
    "display",
    "macro",
    "other",
    "observers",
    "first",
];
const REPORTED: [&str; 3] = ["report", "observers", "first"];
const FAILED: [&str; 3] = ["failure", "observers", "first"];
const COUNTER: [&str; 2] = ["name", "value"];
const SEEN: [&str; 3] = ["instance", "observers", "first"];
const INS_FIELDS: [&str; 5] = ["edits", "groups", "kept", "unresolved", "refusals"];
const INS_EDIT: [&str; 13] = [
    "file",
    "at",
    "side",
    "rank",
    "token",
    "pieces",
    "subjects",
    "tiers",
    "macro",
    "notes",
    "observers",
    "votes",
    "first",
];
const INS_REFUSAL: [&str; 13] = [
    "cause",
    "file",
    "at",
    "side",
    "rank",
    "reason",
    "subject",
    "display",
    "macro",
    "other",
    "other_insert",
    "observers",
    "first",
];

fn json_list<T>(list: &[T], f: impl Fn(&T) -> Value) -> Value {
    Value::Array(list.iter().map(f).collect())
}

#[allow(clippy::too_many_lines, reason = "one member per field of spec/edits.md §6")]
pub(super) fn render(x: &EditSet, extras: &[Extra<'_>]) -> Value {
    let edits = json_list(&x.edits, |t| {
        record(
            EDIT,
            [
                json_uv(t.file),
                json_uv(t.lo),
                json_uv(t.hi),
                json_list(&t.pieces, json_piece),
                json_digests(&t.subjects),
                json_uv(t.tiers),
                json_macro(t.macro_site.as_ref()),
                json_list(&t.notes, |n| json_bytes(n)),
                json_uv(t.observers),
                json_uv(t.votes),
                json_digests(&t.first),
            ],
        )
    });
    let changed = json_list(&x.changed, |c| {
        record(
            EXEMPT,
            [
                json_digest(&c.key),
                json_place(&c.place),
                json_bytes(&c.reason),
                Value::Bool(c.in_force),
                json_uv(c.observers),
                json_digests(&c.first),
            ],
        )
    });
    let refusals = json_list(&x.refusals, |r| {
        record(
            REFUSAL,
            [
                json_enum(r.cause),
                json_opt(r.file.as_ref(), |&f| json_uv(f)),
                json_uv(r.lo),
                json_uv(r.hi),
                json_enum(r.reason),
                json_opt(r.subject.as_ref(), json_digest),
                json_opt(r.display.as_ref(), |s| Value::Str(s.clone())),
                json_macro(r.macro_site.as_ref()),
                json_opt(r.other.as_ref(), json_place),
                json_uv(r.observers),
                json_digests(&r.first),
            ],
        )
    });
    let reports = json_list(&x.reports, |r| {
        record(REPORTED, [json_report(&r.report), json_uv(r.observers), json_digests(&r.first)])
    });
    let failures = json_list(&x.failures, |f| {
        record(FAILED, [json_failure(&f.failure), json_uv(f.observers), json_digests(&f.first)])
    });
    let version = version_of(x);
    let mut members: Vec<(&str, Value)> = FIELDS
        .into_iter()
        .zip([
            json_uv(x.scheme),
            json_digest(&x.plan),
            json_uv(x.round),
            json_digest(&x.transform),
            json_digest(&x.basis),
            json_enum(x.state),
            json_list(&x.files, json_file_ref),
            json_list(&x.subjects, json_subject),
            json_list(&x.rules, json_rule),
            edits,
            json_list(&x.groups, |g| json_list(g, |&m| json_uv(m))),
            changed,
            json_list(&x.kept, json_place),
            json_list(&x.unresolved, json_place),
            refusals,
            reports,
            failures,
            json_digests(&x.unparsed),
            json_list(&x.counters, |c| {
                record(COUNTER, [Value::Str(c.name.clone()), json_uv(c.value)])
            }),
            json_list(&x.instances, |s| {
                record(
                    SEEN,
                    [json_instance(&s.instance), json_uv(s.observers), json_digests(&s.first)],
                )
            }),
        ])
        .collect();
    if version >= 4 {
        members.push((
            "unresolved_reasons",
            json_list(&x.unresolved_reasons, |r| {
                record(
                    UNRESOLVED_REASON,
                    [
                        json_place(&r.place),
                        json_enum(r.reason),
                        Value::Str(r.text.clone()),
                        json_uv(r.observers),
                        json_digests(&r.first),
                    ],
                )
            }),
        ));
    }
    let set = super::common::object(members);
    let mut sections = vec![("set", set)];
    if !x.insertions.is_empty() {
        sections.push(("insertions", render_insertions(&x.insertions)));
    }
    if !x.pins.is_empty() {
        sections.push(("pins", pins::render(&x.pins)));
    }
    if !x.residue.is_empty() {
        sections.push(("residue", residue::render(&x.residue)));
    }
    if let Some(f) = &x.flat {
        sections.push(("flat", flat::render(f)));
    }
    render_container(EditSet::KIND, version, &NAMES, sections, extras)
}

fn render_insertions(ins: &SetInsertions) -> Value {
    let edits = json_list(&ins.edits, |t| {
        record(
            INS_EDIT,
            [
                json_uv(t.file),
                json_uv(t.at),
                json_enum(t.side),
                json_uv(u64::from(t.rank)),
                json_token(&t.token),
                json_list(&t.pieces, json_piece),
                json_digests(&t.subjects),
                json_uv(t.tiers),
                json_macro(t.macro_site.as_ref()),
                json_list(&t.notes, |n| json_bytes(n)),
                json_uv(t.observers),
                json_uv(t.votes),
                json_digests(&t.first),
            ],
        )
    });
    let groups = json_list(&ins.groups, |g| json_list(g, json_group_member));
    let refusals = json_list(&ins.refusals, |r| {
        record(
            INS_REFUSAL,
            [
                json_enum(r.cause),
                json_uv(r.file),
                json_uv(r.at),
                json_enum(r.side),
                json_uv(u64::from(r.rank)),
                json_enum(r.reason),
                json_opt(r.subject.as_ref(), json_digest),
                json_opt(r.display.as_ref(), |s| Value::Str(s.clone())),
                json_macro(r.macro_site.as_ref()),
                json_opt(r.other.as_ref(), json_place),
                json_opt(r.other_insert.as_ref(), json_site),
                json_uv(r.observers),
                json_digests(&r.first),
            ],
        )
    });
    record(
        INS_FIELDS,
        [
            edits,
            groups,
            json_list(&ins.kept, json_site),
            json_list(&ins.unresolved, json_site),
            refusals,
        ],
    )
}

/// The edit set and the unknown ignorable sections of a JSON rendering.
#[allow(clippy::too_many_lines, reason = "one member per field of spec/edits.md §6")]
pub(super) fn read(v: &Value) -> JResult<(EditSet, OwnedExtras)> {
    let s = read_container(v, EditSet::KIND, EditSet::VERSION, &NAMES)?;
    if s.version < SINCE {
        let have = s.version;
        return Err(At::Root.key("version").error(format!(
            "unsupported version {have}; this reader supports {SINCE} to {}",
            EditSet::VERSION
        )));
    }
    let [Some(section), ins_section, pins_section, residue_section, flat_section] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("set");
    let (
        [
            scheme,
            plan,
            round,
            transform,
            basis,
            state,
            files,
            subjects,
            rules,
            edits,
            groups,
            changed,
            kept,
            unresolved,
            refusals,
            reports,
            failures,
            unparsed,
            counters,
            instances,
        ],
        unresolved_reasons_v,
    ) = if s.version >= 4 {
        let [
            scheme,
            plan,
            round,
            transform,
            basis,
            state,
            files,
            subjects,
            rules,
            edits,
            groups,
            changed,
            kept,
            unresolved,
            refusals,
            reports,
            failures,
            unparsed,
            counters,
            instances,
            unresolved_reasons,
        ] = read_record(section, &at, FIELDS_V4)?;
        (
            [
                scheme, plan, round, transform, basis, state, files, subjects, rules, edits,
                groups, changed, kept, unresolved, refusals, reports, failures, unparsed, counters,
                instances,
            ],
            Some(unresolved_reasons),
        )
    } else {
        (read_record(section, &at, FIELDS)?, None)
    };
    let x = EditSet {
        scheme: read_uv(scheme, &at.key("scheme"))?,
        plan: read_digest(plan, &at.key("plan"))?,
        round: read_uv(round, &at.key("round"))?,
        transform: read_digest(transform, &at.key("transform"))?,
        basis: read_digest(basis, &at.key("basis"))?,
        state: read_enum(state, &at.key("state"))?,
        files: read_list(files, &at.key("files"), read_file_ref)?,
        subjects: read_list(subjects, &at.key("subjects"), read_subject)?,
        rules: read_list(rules, &at.key("rules"), read_rule)?,
        edits: read_list(edits, &at.key("edits"), |v, at| {
            let [file, lo, hi, pieces, subjects, tiers, macro_site, notes, observers, votes, first] =
                read_record(v, at, EDIT)?;
            Ok(Edit {
                file: read_uv(file, &at.key("file"))?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                pieces: read_list(pieces, &at.key("pieces"), read_piece)?,
                subjects: read_list(subjects, &at.key("subjects"), read_digest)?,
                tiers: read_uv(tiers, &at.key("tiers"))?,
                macro_site: read_macro(macro_site, &at.key("macro"))?,
                notes: read_list(notes, &at.key("notes"), read_bytes)?,
                observers: read_uv(observers, &at.key("observers"))?,
                votes: read_uv(votes, &at.key("votes"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        groups: read_list(groups, &at.key("groups"), |v, at| read_list(v, at, read_uv))?,
        changed: read_list(changed, &at.key("changed"), |v, at| {
            let [key, place, reason, in_force, observers, first] = read_record(v, at, EXEMPT)?;
            Ok(Exempt {
                key: read_digest(key, &at.key("key"))?,
                place: read_place(place, &at.key("place"))?,
                reason: read_bytes(reason, &at.key("reason"))?,
                in_force: read_bool(in_force, &at.key("in_force"))?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        kept: read_list(kept, &at.key("kept"), read_place)?,
        unresolved: read_list(unresolved, &at.key("unresolved"), read_place)?,
        refusals: read_list(refusals, &at.key("refusals"), |v, at| {
            let [
                cause,
                file,
                lo,
                hi,
                reason,
                subject,
                display,
                macro_site,
                other,
                observers,
                first,
            ] = read_record(v, at, REFUSAL)?;
            Ok(Refusal {
                cause: read_enum(cause, &at.key("cause"))?,
                file: read_opt(file, &at.key("file"), read_uv)?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                reason: read_enum(reason, &at.key("reason"))?,
                subject: read_opt(subject, &at.key("subject"), read_digest)?,
                display: read_opt(display, &at.key("display"), |v, at| {
                    read_str(v, at).map(str::to_owned)
                })?,
                macro_site: read_macro(macro_site, &at.key("macro"))?,
                other: read_opt(other, &at.key("other"), read_place)?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        reports: read_list(reports, &at.key("reports"), |v, at| {
            let [report, observers, first] = read_record(v, at, REPORTED)?;
            Ok(Reported {
                report: read_report(report, &at.key("report"))?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        failures: read_list(failures, &at.key("failures"), |v, at| {
            let [failure, observers, first] = read_record(v, at, FAILED)?;
            Ok(Failed {
                failure: read_failure(failure, &at.key("failure"))?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        unparsed: read_list(unparsed, &at.key("unparsed"), read_digest)?,
        counters: read_list(counters, &at.key("counters"), |v, at| {
            let [name, value] = read_record(v, at, COUNTER)?;
            Ok(Counter {
                name: read_str(name, &at.key("name"))?.to_owned(),
                value: read_uv(value, &at.key("value"))?,
            })
        })?,
        instances: read_list(instances, &at.key("instances"), |v, at| {
            let [instance, observers, first] = read_record(v, at, SEEN)?;
            Ok(Seen {
                instance: read_instance(instance, &at.key("instance"))?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        unresolved_reasons: match unresolved_reasons_v {
            None => Vec::new(),
            Some(ur) => read_list(ur, &at.key("unresolved_reasons"), |v, at| {
                let [place, reason, text, observers, first] =
                    read_record(v, at, UNRESOLVED_REASON)?;
                Ok(UnresolvedReason {
                    place: read_place(place, &at.key("place"))?,
                    reason: read_enum(reason, &at.key("reason"))?,
                    text: read_str(text, &at.key("text"))?.to_owned(),
                    observers: read_uv(observers, &at.key("observers"))?,
                    first: read_list(first, &at.key("first"), read_digest)?,
                })
            })?,
        },
        insertions: match ins_section {
            None => SetInsertions::default(),
            Some(v) => {
                let at_ins = sections.key("insertions");
                let ins = read_insertions(v, &at_ins)?;
                if ins.is_empty() {
                    return Err(at_ins.error("an insertions section is empty"));
                }
                ins
            }
        },
        pins: match pins_section {
            None => Vec::new(),
            Some(v) => {
                let at_pins = sections.key("pins");
                let entries = pins::read(v, &at_pins)?;
                if entries.is_empty() {
                    return Err(at_pins.error("a pins section is empty"));
                }
                entries
            }
        },
        residue: residue::read(residue_section, &sections.key("residue"))?,
        flat: flat_section.map(|v| flat::read(v, &sections.key("flat"))).transpose()?,
    };
    if let Some((l, what)) = violation(&x, s.version) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((x, s.extras))
}

fn read_insertions(v: &Value, at: &At<'_>) -> JResult<SetInsertions> {
    let [edits, groups, kept, unresolved, refusals] = read_record(v, at, INS_FIELDS)?;
    Ok(SetInsertions {
        edits: read_list(edits, &at.key("edits"), |v, at| {
            let [
                file,
                offset,
                side,
                rank,
                token,
                pieces,
                subjects,
                tiers,
                macro_site,
                notes,
                observers,
                votes,
                first,
            ] = read_record(v, at, INS_EDIT)?;
            Ok(InsertEdit {
                file: read_uv(file, &at.key("file"))?,
                at: read_uv(offset, &at.key("at"))?,
                side: read_enum(side, &at.key("side"))?,
                rank: read_rank(rank, &at.key("rank"))?,
                token: read_token(token, &at.key("token"))?,
                pieces: read_list(pieces, &at.key("pieces"), read_piece)?,
                subjects: read_list(subjects, &at.key("subjects"), read_digest)?,
                tiers: read_uv(tiers, &at.key("tiers"))?,
                macro_site: read_macro(macro_site, &at.key("macro"))?,
                notes: read_list(notes, &at.key("notes"), read_bytes)?,
                observers: read_uv(observers, &at.key("observers"))?,
                votes: read_uv(votes, &at.key("votes"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
        groups: read_list(groups, &at.key("groups"), |v, at| read_list(v, at, read_group_member))?,
        kept: read_list(kept, &at.key("kept"), read_site)?,
        unresolved: read_list(unresolved, &at.key("unresolved"), read_site)?,
        refusals: read_list(refusals, &at.key("refusals"), |v, at| {
            let [
                cause,
                file,
                offset,
                side,
                rank,
                reason,
                subject,
                display,
                macro_site,
                other,
                other_insert,
                observers,
                first,
            ] = read_record(v, at, INS_REFUSAL)?;
            Ok(InsertRefusal {
                cause: read_enum(cause, &at.key("cause"))?,
                file: read_uv(file, &at.key("file"))?,
                at: read_uv(offset, &at.key("at"))?,
                side: read_enum(side, &at.key("side"))?,
                rank: read_rank(rank, &at.key("rank"))?,
                reason: read_enum(reason, &at.key("reason"))?,
                subject: read_opt(subject, &at.key("subject"), read_digest)?,
                display: read_opt(display, &at.key("display"), |v, at| {
                    read_str(v, at).map(str::to_owned)
                })?,
                macro_site: read_macro(macro_site, &at.key("macro"))?,
                other: read_opt(other, &at.key("other"), read_place)?,
                other_insert: read_opt(other_insert, &at.key("other_insert"), read_site)?,
                observers: read_uv(observers, &at.key("observers"))?,
                first: read_list(first, &at.key("first"), read_digest)?,
            })
        })?,
    })
}
