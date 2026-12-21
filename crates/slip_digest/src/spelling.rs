//! Spelled entities in one observer (`spec/verify.md` §10.2, §10.6;
//! `docs/wp/WP-096.md`; what the spec leaves open is decided in
//! `spec/landed/verify/WP-096.md`).
//!
//! A spelled-entity piece says which entity a name is to denote and
//! leaves the text to Slip (`spec/api.md` §7.2); the native rename writes
//! one at every resolved reference it renames (`spec/edits.md` §9.3).
//! Where the piece's text landed in the post-image is an obligation
//! (§10.1). [`check_spellings`] answers, for one parse of the post-image,
//! whether the name there denotes the entity the obligation records.
//!
//! This is the trusted base. A wrong [`Spelling::Holds`] lets a broken
//! refactor through as verified; a wrong `Fails` or `NotSeen` is a false
//! alarm. So every doubt is `NotSeen` or `Fails` (for a head obligation's
//! member, `Incomplete` or `Fails`: WP-385):
//!
//! - **Nothing is computed a second way.** The written references are
//!   `slip_kiln::written::written_refs`, the name range of one is
//!   `slip_kiln::ranges::file_range_or_why_in` (Kiln's
//!   `PpRecord::written_range` and its place, tiers 0 to 2, WP-369), the
//!   origin of a referent is
//!   `slip_kiln::written::origin`, and the key of an origin is
//!   [`Keys::key_id`] under the run's rules ([`Keys::with_rules`]), so
//!   it is the key the walk of the same parse gives the entity. Whether a
//!   key collides (digest §3.4) is the walk's own marking
//!   (`units::mark_collisions`, `keys::mark_mapped_collisions`), run on
//!   the walk's own units.
//! - **Every recorded name takes part, whatever its role**, and a name
//!   Kiln records without a referent (dependent, or whose resolution
//!   failed) answers and fails: the question is what the name denotes,
//!   and an answer covers the names Kiln records at the range (§10.2
//!   rules 1 and 5; what it does not record is §10.7's named hole).
//! - **A reference whose name has no range takes no part**: Kiln gives
//!   none, `ranges` refuses one (an empty span, a directive line, a
//!   `<scratch space>` buffer), the file's text is not its bytes (Kiln
//!   replaced invalid UTF-8, `spec/edits.md` §2.3 `file_recoded`), or the
//!   buffer has no subject path.
//! - **A key that is not one entity's is no key**: a key that collides
//!   in the unit is treated as an indeterminate key, and fails.

use std::collections::{HashMap, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DefinitionCandidates, NamespaceRename, definition_candidate_row,
    definition_candidates, definition_candidates_after_move,
};
use slip_kiln::kiln::pp::{DefIx, DefSource, Definition, ExpIx, Origin, Written};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::ranges::{self, FileRange};
use slip_kiln::written::{self, WrittenRef};
use slip_model::Digest;
use slip_model::declared::{ExistingLocal, ExistingOpening};
use slip_model::hash::tagged_digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::overlay::SpellingRole;
use slip_model::wire::Encoder;

use crate::query::Keys;
use crate::relax_str::MarkableEdit;
use crate::{Cause, Detail, Input, Options, ReadOnly};

/// The written-reference role used by a scoped spelling obligation.
pub use slip_kiln::written::Role;

/// Proof required by a scoped D-1 spelling obligation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    Role(Role),
    DefinitionCandidates,
}

impl Requirement {
    pub fn wire(self) -> u8 {
        match self {
            Self::Role(role) => role as u8,
            Self::DefinitionCandidates => SpellingRole::DEFINITION_CANDIDATES,
        }
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        if value == SpellingRole::DEFINITION_CANDIDATES {
            Some(Self::DefinitionCandidates)
        } else {
            Role::ALL.get(usize::from(value)).copied().map(Self::Role)
        }
    }
}

enum DefinitionKey {
    Closed(Digest),
    Resolved,
}

/// Expected closed-set key for an original parse. The caller establishes
/// that the edit renames the whole namespace for this reader.
pub fn definition_set_key(
    unit: &Unit<'_>,
    id: WrittenRefId,
    rename: NamespaceRename<'_>,
) -> Option<Digest> {
    match definition_key(unit, id, Some(rename))? {
        DefinitionKey::Closed(key) => Some(key),
        DefinitionKey::Resolved => None,
    }
}

/// Expected closed-set key when only selected declarations move.
pub fn definition_set_key_after_move(
    movement: &DeclIdentityMove<'_>,
    id: WrittenRefId,
) -> Option<Digest> {
    let ast = movement.ast();
    let range = ast.written_refs.get(id).range;
    if definition_candidate_row(ast, range).ok()?? != id {
        return None;
    }
    match encode_definition_candidates(definition_candidates_after_move(movement, id).ok()?)? {
        DefinitionKey::Closed(key) => Some(key),
        DefinitionKey::Resolved => None,
    }
}

fn definition_key(
    unit: &Unit<'_>,
    id: WrittenRefId,
    rename: Option<NamespaceRename<'_>>,
) -> Option<DefinitionKey> {
    let ast = unit.ast();
    let range = ast.written_refs.get(id).range;
    if definition_candidate_row(ast, range).ok()?? != id {
        return None;
    }
    encode_definition_candidates(definition_candidates(ast, unit.sm(), id, rename).ok()?)
}

fn encode_definition_candidates(evidence: DefinitionCandidates) -> Option<DefinitionKey> {
    let candidates = match evidence {
        DefinitionCandidates::Closed(candidates) if !candidates.is_empty() => candidates,
        DefinitionCandidates::Resolved(_) => return Some(DefinitionKey::Resolved),
        _ => return None,
    };
    let mut tuples: Vec<_> =
        candidates.into_iter().map(|c| (c.how as u8, c.decl_key, c.found_key)).collect();
    tuples.sort_unstable();
    tuples.dedup();
    let mut encoded = Encoder::new();
    encoded.count(tuples.len());
    for (how, decl, found) in tuples {
        encoded.u8(how).bytes(&decl).bytes(&found);
    }
    Some(DefinitionKey::Closed(tagged_digest("definition-candidates-v1", &encoded.into_bytes())))
}

/// One obligation of `spec/verify.md` §10.1 as the check takes it: the
/// file by its subject path (digest §11), the bytes `[lo, hi)` of its
/// post-image where the text of one spelled piece landed, and the key id
/// the piece carries (in the pre-image's key space).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obligation {
    /// The subject path of the file.
    pub file: Vec<u8>,
    pub lo: u32,
    pub hi: u32,
    pub key: Digest,
}

/// What one observer says about one obligation (`spec/verify.md` §10.2
/// rule 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spelling {
    /// At least one name answers, and every answering name is a
    /// reference whose origin has the obligation's key.
    Holds,
    /// No name Kiln records answers.
    NotSeen,
    /// A head obligation's member this observer read and cannot decide
    /// (`spec/landed/verify/WP-385.md` §4 rule 5): the answers are not
    /// complete, so what they say proves nothing alone, and no other
    /// observer's hold may stand for this one. Never a spelled
    /// obligation's answer.
    Incomplete,
    /// Some answering reference's origin has another key, or none, or
    /// some answering name has no referent.
    Fails {
        /// The key, under the rules, of the origin of the first answering
        /// reference in unit order that does not have the obligation's
        /// key; `None` when it has none (it is not a unit, is keyed by
        /// content, its key is indeterminate or collides) or the name has
        /// no referent ([`UNRESOLVED_DEPENDENT`], [`UNRESOLVED_FAILED`]).
        found: Option<Digest>,
        /// That entity as a person would write it (`spec/verify.md`
        /// §6.1): for the report only.
        found_name: String,
    },
}

/// Checks the obligations whose file this unit read, in one parse of the
/// post-image (`spec/verify.md` §10.2). The result is parallel to
/// `obligations`.
///
/// `unit` and `input` are of the same parse: `input` is the digest's
/// view of `unit` (its `ast` and `sm` are `unit`'s) with the subject
/// paths of the run. If they are not (a caller's error), every answer is
/// [`Spelling::NotSeen`]. An obligation whose `file` is a path the unit
/// did not read, or whose `lo` is not below `hi`, is `NotSeen`: no
/// reference can answer it.
///
/// **The unit must have been parsed with
/// [`ParseOptions::written`](slip_kiln::ParseOptions::written)**, as the
/// verify job of a transform's run always does (`docs/wp/WP-074.md`).
/// Without the tables (`slip_kiln::written::recorded` is false) no
/// reference is known and every obligation is `NotSeen`, which over the
/// run is `unseen`: safe, with the wrong message.
///
/// Under a table [`RuleTable::refused`] refuses, no entity has a key
/// (`Keys::with_rules`): an obligation some reference answers fails with
/// `found` absent, one none answers is `NotSeen`. Never `Holds`.
///
/// `read_only` is the run's ownership, the walk's own
/// ([`Options::read_only`](crate::Options::read_only)): the read-only
/// files the verify job decides from `Declared.files` for the walk of the
/// same parse (`spec/verify.md` §2.1, §10.2 rule 4). Every key the check
/// computes, the collision marking's included, is computed under it, so
/// a name that denotes a dependency entity is compared under the
/// dependency's own key, never a mapped one. [`crate::ReadOnly::NO_FILE`]
/// is "every file owned"; [`crate::ReadOnly::EVERY_FILE`] maps nothing.
///
/// Runs on a thread of [`crate::STACK_SIZE`], as [`crate::digest`] does:
/// it computes keys, and runs the walk once over the unit (to know which
/// keys collide) when some obligation would hold.
#[allow(clippy::too_many_arguments, reason = "mirrors verify walk inputs plus obligations")]
pub fn check_spellings(
    unit: &Unit<'_>,
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
    obligations: &[Obligation],
) -> Vec<Spelling> {
    let walk = WalkInputs { rules, read_only, existing, existing_local, existing_openings };
    check_spellings_and_heads(unit, input, &walk, obligations, &[]).0
}

/// What the keys of [`check_spellings_and_heads`] are computed under: the
/// walk's own rules, ownership and existing declarations (the arguments
/// of [`check_spellings`]).
#[derive(Clone, Copy, Debug)]
pub struct WalkInputs<'a> {
    pub rules: &'a RuleTable,
    pub read_only: ReadOnly<'a>,
    pub existing: &'a [Digest],
    pub existing_local: &'a [ExistingLocal],
    pub existing_openings: &'a [ExistingOpening],
}

/// [`check_spellings`] and the head obligations of the same parse
/// (`spec/landed/verify/WP-385.md`; macro-viability design §3.4), sharing
/// one key memo and at most one walk. The second result is parallel to
/// `heads`, and each of its entries to the head's `members`. A member is
/// [`Spelling::Incomplete`] when this parse cannot answer every expansion
/// that must answer it (`Check::head`), or cannot be checked at all (the
/// unit and the input of two parses, no written-name tables): the caller
/// passes only heads whose file the unit read, so each member is one this
/// observer read. Spelled obligations are never `Incomplete`.
pub fn check_spellings_and_heads(
    unit: &Unit<'_>,
    input: &Input<'_>,
    walk: &WalkInputs<'_>,
    obligations: &[Obligation],
    heads: &[HeadObligation],
) -> (Vec<Spelling>, Vec<Vec<Spelling>>) {
    check_spellings_and_heads_with_requirements(unit, input, walk, obligations, heads, &[])
}

/// Check the required D-1 evidence, parallel to `obligations`. An empty
/// requirements slice uses the ordinary spelling check for every obligation.
pub fn check_spellings_and_heads_with_requirements(
    unit: &Unit<'_>,
    input: &Input<'_>,
    walk: &WalkInputs<'_>,
    obligations: &[Obligation],
    heads: &[HeadObligation],
    requirements: &[Option<Requirement>],
) -> (Vec<Spelling>, Vec<Vec<Spelling>>) {
    // Nothing can be checked: the spellings are not seen, and the head
    // members, which this observer read, are incomplete (WP-385 §4).
    let not_seen = || {
        (
            vec![Spelling::NotSeen; obligations.len()],
            heads.iter().map(|h| vec![Spelling::Incomplete; h.members.len()]).collect(),
        )
    };
    if obligations.is_empty() && heads.is_empty() {
        return (Vec::new(), Vec::new());
    }
    if !std::ptr::eq(unit.ast(), input.ast) || !std::ptr::eq(unit.sm(), input.sm) {
        debug_assert!(false, "check_spellings: the unit and the input are of two parses");
        return not_seen();
    }
    if !written::recorded(unit)
        || (!requirements.is_empty() && requirements.len() != obligations.len())
    {
        return not_seen();
    }
    let placed = if obligations.is_empty() { Vec::new() } else { placed_refs(unit, input) };
    let mut check = Check::new(unit, input, walk);
    let definitions = definition_rows(unit, obligations, requirements);
    let spellings = obligations
        .iter()
        .enumerate()
        .map(|(i, ob)| match requirements.get(i).copied().flatten() {
            Some(Requirement::DefinitionCandidates) => {
                check_definition(unit, input, ob, &definitions)
            }
            Some(Requirement::Role(role)) => check.one(&placed, ob, Some(role)),
            None => check.one(&placed, ob, None),
        })
        .collect();
    let heads = if heads.is_empty() {
        Vec::new()
    } else {
        let carried = carried_names(unit, input);
        let expected = expected_expansions(unit, input, heads);
        heads.iter().zip(&expected).map(|(h, e)| check.head(&carried, h, e.as_deref())).collect()
    };
    (spellings, heads)
}

type DefinitionRows = HashMap<(u32, u32), Vec<(WrittenRefId, FileRange)>>;

// Index only the requested offsets. Macro locations have no file offset
// until Kiln maps the whole expression name back to its argument.
fn definition_rows(
    unit: &Unit<'_>,
    obligations: &[Obligation],
    requirements: &[Option<Requirement>],
) -> DefinitionRows {
    let ends: HashSet<_> = obligations
        .iter()
        .zip(requirements)
        .filter_map(|(ob, requirement)| {
            (*requirement == Some(Requirement::DefinitionCandidates)).then_some(ob.hi)
        })
        .collect();
    let mut rows = DefinitionRows::new();
    if ends.is_empty() {
        return rows;
    }
    for (id, row) in unit.ast().written_refs.iter() {
        if row.role != Role::Expr
            || unit.sm().offset_of(row.range.hi).is_some_and(|(_, hi)| !ends.contains(&hi))
        {
            continue;
        }
        if let Some(range) = written::expression_name_span(unit, id)
            .and_then(|s| ranges::file_range_of_span_in(&unit.tokens(), s))
            && ends.contains(&range.hi)
            && (range.tier == ranges::Tier::MacroArgument
                || (range.tier == ranges::Tier::File
                    && unit.sm().offset_of(row.range.hi) == Some((range.file, range.hi))))
            && text_is_bytes(unit.sm(), range.file)
        {
            rows.entry((range.lo, range.hi)).or_default().push((id, range));
        }
    }
    rows
}

fn check_definition(
    unit: &Unit<'_>,
    input: &Input<'_>,
    ob: &Obligation,
    definitions: &DefinitionRows,
) -> Spelling {
    use slip_kiln::kiln::pp::{Fate, SpelledIn};
    let Some(rows) = definitions.get(&(ob.lo, ob.hi)) else { return Spelling::NotSeen };
    let mut matching = rows.iter().filter(|(_, range)| (input.subject_path)(range.file) == ob.file);
    let Some(&(first, range)) = matching.next() else { return Spelling::NotSeen };
    if range.tier == ranges::Tier::File {
        if matching.next().is_some() {
            return Spelling::NotSeen;
        }
        return check_definition_row(unit, first, ob);
    }
    // WP-527. The terminal token has one physical spelling. Match the
    // parser's locations one for one to the complete list of deliveries.
    let Some(pp) = unit.pp_record() else { return Spelling::NotSeen };
    let refs = &unit.ast().written_refs;
    let SpelledIn::Arg(token) = pp.spelled_in(unit.sm(), refs.get(first).range.lo) else {
        return Spelling::NotSeen;
    };
    let mut delivered = HashSet::new();
    for (_, fate) in pp.fates(unit.sm(), token) {
        match fate {
            Fate::Delivered { at } if delivered.insert(at) => (),
            Fate::Dropped { .. } => (),
            // A name here is off directive lines, and _Pragma consumes a string literal (Kiln fates.rs:75).
            _ => return Spelling::NotSeen,
        }
    }
    for (id, r) in std::iter::once((first, range)).chain(matching.copied()) {
        if r.tier != ranges::Tier::MacroArgument || !delivered.remove(&refs.get(id).range.lo) {
            return Spelling::NotSeen;
        }
        let answer = check_definition_row(unit, id, ob);
        if answer != Spelling::Holds {
            return answer;
        }
    }
    if delivered.is_empty() { Spelling::Holds } else { Spelling::NotSeen }
}

fn check_definition_row(unit: &Unit<'_>, id: WrittenRefId, ob: &Obligation) -> Spelling {
    match definition_key(unit, id, None) {
        Some(DefinitionKey::Closed(key)) if key == ob.key => Spelling::Holds,
        Some(DefinitionKey::Closed(key)) => Spelling::Fails {
            found: Some(key),
            found_name: "<different definition-time candidate set>".into(),
        },
        Some(DefinitionKey::Resolved) => {
            Spelling::Fails { found: None, found_name: "<resolved definition-time binding>".into() }
        }
        None => Spelling::NotSeen,
    }
}

/// A head obligation (`spec/landed/verify/WP-385.md`; macro-viability
/// design §3.4, `HeadObligation := file, hi, members`): an edit wrote the
/// namespace qualifier of names whose anchor (the first component naming
/// neither a namespace nor an alias) is not written beside it, but made
/// by `##` or delivered from a macro argument. `hi` is the end, in the
/// post-image, of the anchor's **carrier**: the replacement-list tokens
/// the anchor is made from or substituted for. Each member is an anchor's
/// spelling and the key, in the pre-image's key space, of the entity it
/// must denote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadObligation {
    /// The subject path of the file.
    pub file: Vec<u8>,
    pub hi: u32,
    /// `(ident, key)`, ascending by `ident`, no `ident` twice, none empty.
    pub members: Vec<(Vec<u8>, Digest)>,
}

/// A recorded name that takes part (§10.2 rule 1) and the places it is
/// carried from ([`carriers`]), for the head obligations.
struct Carried {
    /// The referent; `None` for a name without one.
    referent: Option<DeclId>,
    /// For a name without a referent: resolution failed.
    unresolved: bool,
    /// The name: its spelling is Kiln's text of this span.
    name: Span,
    carriers: Vec<Carrier>,
}

/// One place a name is written or carried from: the subject path and end
/// of the bytes, and what ties it to an expansion.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Carrier {
    path: Vec<u8>,
    hi: u32,
    tie: Tie,
}

/// What ties a carrier to one expansion (never its bytes: every expansion
/// of a definition has the same).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tie {
    /// The bytes are not in a replacement list (tier 0 or 1).
    NotABody,
    /// Body tokens of this expansion's definition, in this expansion, by
    /// Kiln's `PpRecord::origin`.
    Exp(ExpIx),
    /// Bytes in a replacement list whose expansion Kiln's record does not
    /// give: the name is of no expansion that can be counted.
    Unknown,
}

/// Every recorded name of the unit that takes part, in unit order (as
/// [`placed_refs`]), with its carriers; names with none are left out.
fn carried_names(unit: &Unit<'_>, input: &Input<'_>) -> Vec<Carried> {
    type Name = (Span, Option<DeclId>, bool);
    let sm = unit.sm();
    let mut names: Vec<Name> = written::written_refs(unit)
        .into_iter()
        .filter(|r| takes_part(r.role))
        .map(|r| (r.name, Some(r.referent), false))
        .collect();
    names.extend(
        written::dependent_names(unit)
            .into_iter()
            .filter(|d| takes_part(d.role))
            .map(|d| (d.name, None, d.unresolved)),
    );
    names.sort_by(|a, b| ranges::unit_order(sm, a.0.lo, b.0.lo));
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    let mut out = Vec::new();
    for (name, referent, unresolved) in names {
        let carriers = carriers(unit, input, &mut paths, name);
        if carriers.is_empty() {
            continue;
        }
        out.push(Carried { referent, unresolved, name, carriers });
    }
    out
}

/// The places the name `name` is written or carried from, each from Kiln's
/// record alone:
///
/// - its name range (`ranges`, Kiln's `PpRecord::written_range`), at any
///   tier; in a replacement list tied to the expansion its first token is
///   a body token of (as [`body_ref`]);
/// - for each argument hop of its first token (`Origin::Arg`), the body
///   token of the parameter it was substituted for (`use_tok`), tied to
///   that hop's expansion;
/// - at the end of the hops, the body tokens of the paste chain that made
///   it (`Origin::Made`'s `body`), or the body token it is a copy of
///   (`Origin::Body`), tied to that expansion.
///
/// Bytes are Kiln's `PpRecord::body_tokens` (KM-5). Nothing here decides a
/// token boundary or a paste: a name answers a head obligation through any
/// of its carriers, so a carrier more can only make it answer where it
/// would have been missed.
fn carriers(
    unit: &Unit<'_>,
    input: &Input<'_>,
    paths: &mut HashMap<FileId, Vec<u8>>,
    name: Span,
) -> Vec<Carrier> {
    let sm = unit.sm();
    let mut out = Vec::new();
    let mut push = |file: FileId, hi: u32, tie: Tie| {
        if !text_is_bytes(sm, file) {
            return;
        }
        let path = paths.entry(file).or_insert_with(|| (input.subject_path)(file));
        if path.is_empty() {
            return;
        }
        let c = Carrier { path: path.clone(), hi, tie };
        if !out.contains(&c) {
            out.push(c);
        }
    };
    if let Ok(fr) = ranges::file_range_or_why_in(&unit.tokens(), name) {
        let tie = if fr.tier == ranges::Tier::MacroBody {
            ranges::body_range(unit, name)
                .and_then(|b| body_exp(unit, name.lo, b.def))
                .map_or(Tie::Unknown, Tie::Exp)
        } else {
            Tie::NotABody
        };
        push(fr.file, fr.hi, tie);
    }
    let Some(pp) = unit.pp_record() else { return out };
    if !name.lo.is_macro() {
        return out;
    }
    let mut at = name.lo;
    for _ in 0..MAX_BODY_HOPS {
        match pp.origin(sm, at) {
            Origin::Arg { exp, use_tok, from, .. } => {
                let def = pp.exp(exp).def;
                if let Some(w) = pp.body_tokens(sm, def, use_tok, use_tok) {
                    push(w.file, w.hi, Tie::Exp(exp));
                }
                if from == at || !from.is_macro() {
                    break;
                }
                at = from;
            }
            Origin::Made { exp: Some(exp), body: Some((first, last)), .. } => {
                let def = pp.exp(exp).def;
                if let Some(w) = pp.body_tokens(sm, def, first, last) {
                    push(w.file, w.hi, Tie::Exp(exp));
                }
                break;
            }
            // Kiln gives a body token's copy a name range in the body too
            // (`written_range`), so this carrier coincides with the first;
            // it is the carrier when no range is given.
            Origin::Body { exp, tok } => {
                let def = pp.exp(exp).def;
                if let Some(w) = pp.body_tokens(sm, def, tok, tok) {
                    push(w.file, w.hi, Tie::Exp(exp));
                }
                break;
            }
            _ => break,
        }
    }
    out
}

/// The expansion of `def` whose body token the token at `start` is a copy
/// of, through its argument hops (as [`body_ref`]); `None` when Kiln's
/// record does not lead to one of `def`.
fn body_exp(unit: &Unit<'_>, start: Loc, def: DefIx) -> Option<ExpIx> {
    let pp = unit.pp_record()?;
    let sm = unit.sm();
    let mut at = start;
    for _ in 0..MAX_BODY_HOPS {
        match pp.origin(sm, at) {
            // Kiln: a replacement-list name range's first token is a copy of
            // that definition's body (`written_range`, `origin`); another
            // definition is no tie (`Tie::Unknown`, so not complete).
            Origin::Body { exp, .. } => return (pp.exp(exp).def == def).then_some(exp),
            Origin::Arg { from, .. } if from != at => at = from,
            _ => return None,
        }
    }
    None
}

/// Where Kiln's record says one definition's replacement list is written,
/// for the expected expansions of a head obligation
/// (`spec/landed/verify/WP-385.md` §4 rule 4).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Body {
    /// Kiln's `PpRecord::body_tokens` of the whole list: the bytes
    /// `[lo, hi)` of the file with subject path `path`.
    Bytes { path: Vec<u8>, lo: u32, hi: u32 },
    /// No byte of any source file: an empty list (no token, so no carrier
    /// and no `hi`), or a list Kiln records as written outside every
    /// source file (`DefSource::Builtin`, `Predefined`, `CommandLine`:
    /// `<built-in>` and the command line, never a subject file).
    Nowhere,
    /// A list Kiln gives no bytes for (`body_tokens` is `None`) although
    /// it may be written in a source file (`DefSource::File`,
    /// `ForcedInclude`, `Restored`): its file is the one Kiln's record
    /// places its `#` in (`Definition::hash`), by subject path; `None` when
    /// the record places it in no file that has one. It may hold any
    /// `hi` of that file, so a head there cannot be said complete.
    Unknown(Option<Vec<u8>>),
}

/// The [`Body`] of every definition of the unit's record, indexed by
/// `DefIx`; `None` when there is no record, or it does not cover the
/// whole unit (not of `Full` scope, or a gap: `PpRecord::is_complete`,
/// as `slip_kiln::readings` asks), so some definition or expansion may be
/// missing from it and nothing can be said complete.
fn def_bodies(unit: &Unit<'_>, input: &Input<'_>) -> Option<Vec<Body>> {
    let pp = unit.pp_record()?;
    if !pp.scope().is_full() || !pp.is_complete() {
        return None;
    }
    let sm = unit.sm();
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    let mut path_of =
        |file: FileId| paths.entry(file).or_insert_with(|| (input.subject_path)(file)).clone();
    let bodies = (0..pp.defs().len())
        .map(|i| {
            let def = DefIx::from_index(i);
            let d = pp.def(def);
            let n = d.def.body().len();
            let Some(last) = n.checked_sub(1) else { return Body::Nowhere };
            let whole = u32::try_from(last).ok().and_then(|last| pp.body_tokens(sm, def, 0, last));
            body(whole, sm, d, &mut path_of)
        })
        .collect();
    Some(bodies)
}

/// The [`Body`] of `d`, a definition with a token, from Kiln's answer
/// `whole` to `body_tokens` for its whole list. Without bytes (`None`) it
/// comes from its `DefSource` and the file of its `#`
/// (`Definition::hash`). `path_of` gives a file's subject path.
fn body(
    whole: Option<Written>,
    sm: &SourceManager,
    d: &Definition,
    path_of: &mut impl FnMut(FileId) -> Vec<u8>,
) -> Body {
    if let Some(w) = whole {
        return Body::Bytes { path: path_of(w.file), lo: w.lo, hi: w.hi };
    }
    match d.source {
        DefSource::Builtin | DefSource::Predefined | DefSource::CommandLine => Body::Nowhere,
        DefSource::File | DefSource::ForcedInclude | DefSource::Restored => {
            Body::Unknown(sm.offset_of(d.hash).map(|(f, _)| path_of(f)).filter(|p| !p.is_empty()))
        }
    }
}

/// For each head obligation, the definitions whose expansions must answer
/// it: every one whose replacement list holds the obligation's `hi` in its
/// file. A header read twice gives two definitions of the same bytes, and
/// both count: every candidate is expected, none is chosen. A definition
/// counted more only asks more expansions to answer. `None` (nothing can
/// be said complete) when `bodies` is, or when a definition Kiln gives no
/// bytes for may be in the obligation's file ([`Body::Unknown`]).
fn expected_defs(bodies: Option<&[Body]>, heads: &[HeadObligation]) -> Vec<Option<Vec<DefIx>>> {
    let Some(bodies) = bodies else { return vec![None; heads.len()] };
    heads
        .iter()
        .map(|head| {
            let mut defs = Vec::new();
            for (i, body) in bodies.iter().enumerate() {
                match body {
                    Body::Bytes { path, lo, hi } => {
                        if *path == head.file && *lo < head.hi && head.hi <= *hi {
                            defs.push(DefIx::from_index(i));
                        }
                    }
                    Body::Nowhere => {}
                    Body::Unknown(path) => {
                        if path.as_ref().is_none_or(|p| *p == head.file) {
                            return None;
                        }
                    }
                }
            }
            Some(defs)
        })
        .collect()
}

/// For each head obligation, every expansion that must answer it: the
/// expansions (`PpRecord::expansions_of`) of its [`expected_defs`]. `None`
/// when nothing can be said complete.
fn expected_expansions(
    unit: &Unit<'_>,
    input: &Input<'_>,
    heads: &[HeadObligation],
) -> Vec<Option<Vec<ExpIx>>> {
    let bodies = def_bodies(unit, input);
    expected_from(unit, &expected_defs(bodies.as_deref(), heads))
}

/// The expansions of each entry's definitions, sorted, without duplicates.
fn expected_from(unit: &Unit<'_>, defs: &[Option<Vec<DefIx>>]) -> Vec<Option<Vec<ExpIx>>> {
    defs.iter()
        .map(|ds| {
            let pp = unit.pp_record()?;
            let mut exps: Vec<ExpIx> =
                ds.as_ref()?.iter().flat_map(|&d| pp.expansions_of(d)).collect();
            exps.sort_unstable();
            exps.dedup();
            Some(exps)
        })
        .collect()
}

/// Checks which markable edits' pre-image ranges hold as claim kind 1 in the
/// step-4 pre-image parse (`m4-trusted-base-gaps.md` §4.2 S3, WP-188).
///
/// Returns the set of `claim_id`s that hold in `unit`: for each edit `m` with
/// non-empty pre range `[m.pre_lo, m.pre_hi)` in `m.file` and expected key `K`,
/// the claim holds iff:
/// - Kiln's written-reference table is recorded (`written::recorded(unit)`),
/// - there is at least one recorded resolved written reference in `m.file`
///   (with a clean load report) whose whole written range, qualifier included,
///   is **exact**ly `[m.pre_lo, m.pre_hi)`,
/// - no recorded name without a referent (dependent or unresolved) answers that
///   range (`lo >= pre_lo && hi == pre_hi`), and
/// - every resolved written reference with exact whole range `[m.pre_lo, m.pre_hi)`
///   has an origin whose unmapped, non-colliding pre-image key equals `m.key`;
/// - when that range is in a replacement list (a tier-2 range, Kiln's
///   `PpRecord::written_range` `Place::Body`; WP-369, macro-site design V2),
///   every such reference is one of that definition's, and **every expansion**
///   of the definition the unit's preprocessing record holds
///   (`PpRecord::expansions_of`) gives at least one of them: a reference whose
///   first token Kiln's record traces (`PpRecord::origin`, through argument
///   hops) to a body token of that expansion. An expansion whose copy of the
///   bytes no recorded reference names (`XSTR(NAME())`: only stringised,
///   design proof `mb3`; a use Kiln does not record) leaves the claim
///   unproved, and the literal strict.
pub fn check_pre_string_claims(
    unit: &Unit<'_>,
    input: &Input<'_>,
    edits: &[MarkableEdit],
) -> HashSet<u64> {
    let mut held = HashSet::new();
    if edits.is_empty() {
        return held;
    }
    if !std::ptr::eq(unit.ast(), input.ast) || !std::ptr::eq(unit.sm(), input.sm) {
        debug_assert!(false, "check_pre_string_claims: the unit and the input are of two parses");
        return held;
    }
    if !written::recorded(unit) {
        return held;
    }

    let sm = unit.sm();
    let ast = input.ast;
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();

    // Resolved written references with their exact whole written range
    // (qualifier and any leading `::` or `~` included), and for a range in a
    // replacement list, its definition and the expansion the reference is of.
    let mut resolved: Vec<Resolved> = Vec::new();
    for r in written::written_refs(unit) {
        if !takes_part(r.role) {
            continue;
        }
        let destructor = ast.decls.get(r.referent).kind() == DeclKind::CXXDestructor;
        let Some(fr) = whole_written_range(unit, &r, destructor) else { continue };
        if !text_is_bytes(sm, fr.file) {
            continue;
        }
        let path = paths.entry(fr.file).or_insert_with(|| (input.subject_path)(fr.file));
        if path.is_empty() {
            continue;
        }
        let body = (fr.tier == ranges::Tier::MacroBody)
            .then(|| body_ref(unit, &r, destructor))
            .map(|b| b.unwrap_or(BodyRef { def: None, exp: None }));
        resolved.push((path.clone(), fr.lo, fr.hi, r.referent, body));
    }

    // Dependent / unresolved names (names without a referent): fail closed if
    // any answers the pre range.
    let mut unresolved: Vec<(Vec<u8>, u32, u32)> = Vec::new();
    for d in written::dependent_names(unit) {
        if !takes_part(d.role) {
            continue;
        }
        let Ok(fr) = ranges::file_range_or_why_in(&unit.tokens(), d.name) else { continue };
        if !text_is_bytes(sm, fr.file) {
            continue;
        }
        let path = paths.entry(fr.file).or_insert_with(|| (input.subject_path)(fr.file));
        if path.is_empty() {
            continue;
        }
        unresolved.push((path.clone(), fr.lo, fr.hi));
    }

    let no_rules = RuleTable::empty();
    let mut check = Check {
        unit,
        input,
        keys: Keys::new(input),
        rules: &no_rules,
        read_only: ReadOnly::EVERY_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        origins: HashMap::new(),
        walk: None,
    };

    for m in edits {
        if m.pre_lo >= m.pre_hi || m.file.is_empty() {
            continue;
        }
        let (Ok(pre_lo), Ok(pre_hi)) = (u32::try_from(m.pre_lo), u32::try_from(m.pre_hi)) else {
            continue;
        };
        if unresolved.iter().any(|(p, lo, hi)| p == &m.file && *hi == pre_hi && *lo >= pre_lo) {
            continue;
        }
        let mut saw_any = false;
        let mut all_match = true;
        // Tier 2: the definition, and the expansions the references are of.
        let mut bodies: Vec<&BodyRef> = Vec::new();
        let mut in_file = false;
        for (p, lo, hi, referent, body) in &resolved {
            if p != &m.file || *lo != pre_lo || *hi != pre_hi {
                continue;
            }
            saw_any = true;
            match body {
                Some(b) => bodies.push(b),
                None => in_file = true,
            }
            let origin = written::origin(unit, *referent);
            if check.key(origin) != Some(m.key) {
                all_match = false;
                break;
            }
        }
        if saw_any && all_match && (bodies.is_empty() || every_expansion(unit, &bodies, in_file)) {
            held.insert(m.claim_id);
        }
    }
    held
}

/// The claims of `edits` whose range on `side` is exactly one name in this
/// parse (`m4-trusted-base-gaps.md` §4.2; WP-285): G-str's condition on the
/// mark without a namespace rule, on both sides.
///
/// A claim is in the set iff its range `[lo, hi)` on `side` is not empty,
/// at least one name Kiln records that takes part (§10.2 rule 1: a resolved
/// reference or a name without a referent) answers it (it is in the edit's
/// file, ends at `hi` and starts at or after `lo`, as [`check_spellings`]
/// reads an obligation), and **every** answering name's own range starts
/// at `lo`. So the mark is the name and nothing else: a qualifier, an
/// elaborated-type keyword (`struct`) or any other token before the name
/// inside the range keeps the claim out, and the literal strict.
///
/// It reads ranges only: what the name denotes is decided by the spelling
/// check (post) and [`check_pre_string_claims`] (pre), which the caller
/// also requires. Under a namespace rule the caller does not ask (the
/// rule's mapping is the qualifier's), so nothing changes there.
pub fn exact_name_claims(
    unit: &Unit<'_>,
    input: &Input<'_>,
    edits: &[MarkableEdit],
    side: crate::relax_str::RelaxSide,
) -> HashSet<u64> {
    let mut exact = HashSet::new();
    if edits.is_empty() {
        return exact;
    }
    if !std::ptr::eq(unit.ast(), input.ast) || !std::ptr::eq(unit.sm(), input.sm) {
        debug_assert!(false, "exact_name_claims: the unit and the input are of two parses");
        return exact;
    }
    if !written::recorded(unit) {
        return exact;
    }
    let placed = placed_refs(unit, input);
    for m in edits {
        let (lo, hi) = m.range(side);
        let (Ok(lo), Ok(hi)) = (u32::try_from(lo), u32::try_from(hi)) else { continue };
        if lo >= hi || m.file.is_empty() {
            continue;
        }
        let mut answering =
            placed.iter().filter(|p| p.path == m.file && p.hi == hi && p.lo >= lo).peekable();
        if answering.peek().is_none() {
            continue;
        }
        if answering.all(|p| p.lo == lo) {
            exact.insert(m.claim_id);
        }
    }
    exact
}

/// The claims of `edits` whose pre range is exactly the name of a
/// resolved reference written qualified (`::f`, `n::f`: Kiln's record of
/// the whole written name starts before the name), in this parse (WP-285).
///
/// [`check_pre_string_claims`] holds a claim only when its pre range is a
/// reference's whole written range, qualifier included (WP-188): a rename
/// edits the name alone, so a qualified reference inside a stringized
/// argument never holds, and the literal stays strict. The caller counts
/// the string sites such a claim marks (`verify.strings.qualified_name`),
/// so that this refusal has a reason of its own (`spec/verify.md` §7.4
/// `string_qualified_name`). It reads Kiln's ranges only, and decides
/// nothing: a claim it returns is never held by [`check_pre_string_claims`]
/// on account of that reference.
pub fn qualified_name_claims(
    unit: &Unit<'_>,
    input: &Input<'_>,
    edits: &[MarkableEdit],
) -> HashSet<u64> {
    let mut out = HashSet::new();
    if edits.is_empty() {
        return out;
    }
    if !std::ptr::eq(unit.ast(), input.ast) || !std::ptr::eq(unit.sm(), input.sm) {
        debug_assert!(false, "qualified_name_claims: the unit and the input are of two parses");
        return out;
    }
    if !written::recorded(unit) {
        return out;
    }
    let sm = unit.sm();
    let ast = input.ast;
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    // `(path, name lo, name hi)` of each reference written with more
    // before its name than the name.
    let mut qualified: Vec<(Vec<u8>, u32, u32)> = Vec::new();
    for r in written::written_refs(unit) {
        if !takes_part(r.role) {
            continue;
        }
        let destructor = ast.decls.get(r.referent).kind() == DeclKind::CXXDestructor;
        let Some(whole) = whole_written_range(unit, &r, destructor) else { continue };
        let Ok(name) = ranges::file_range_or_why_in(&unit.tokens(), r.name) else { continue };
        if whole.file != name.file || whole.lo >= name.lo || !text_is_bytes(sm, name.file) {
            continue;
        }
        let path = paths.entry(name.file).or_insert_with(|| (input.subject_path)(name.file));
        if path.is_empty() {
            continue;
        }
        qualified.push((path.clone(), name.lo, name.hi));
    }
    for m in edits {
        let (Ok(lo), Ok(hi)) = (u32::try_from(m.pre_lo), u32::try_from(m.pre_hi)) else {
            continue;
        };
        if lo < hi && qualified.iter().any(|(p, l, h)| p == &m.file && *l == lo && *h == hi) {
            out.insert(m.claim_id);
        }
    }
    out
}

/// A resolved reference of [`check_pre_string_claims`]: the path, the
/// bytes of its whole written range, its referent, and for a range in a
/// replacement list its [`BodyRef`].
type Resolved = (Vec<u8>, u32, u32, DeclId, Option<BodyRef>);

/// A reference whose whole written range is in a replacement list
/// ([`check_pre_string_claims`], WP-369): the definition Kiln's
/// `written_range` places the range in, and the expansion of it the
/// reference's first token is a body token of. `None` in either when Kiln's
/// record does not say.
struct BodyRef {
    def: Option<DefIx>,
    exp: Option<ExpIx>,
}

/// The [`BodyRef`] of the reference `r`, whose whole written range is a
/// tier-2 range: the definition from Kiln's `written_range`
/// (`ranges::body_range`), the expansion by following Kiln's
/// `PpRecord::origin` of the reference's first token through its argument
/// hops (`Origin::Arg`'s `from`) to the body token it is a copy of
/// (`Origin::Body`), which must be of an expansion of that definition.
fn body_ref(unit: &Unit<'_>, r: &WrittenRef, destructor: bool) -> Option<BodyRef> {
    let start = r.written_start(destructor)?;
    let def = ranges::body_range(unit, Span::new(start, r.name.hi))?.def;
    let pp = unit.pp_record()?;
    let sm = unit.sm();
    let mut at = start;
    // Every hop moves to an older entry; the bound only guards a malformed
    // table.
    for _ in 0..MAX_BODY_HOPS {
        match pp.origin(sm, at) {
            Origin::Body { exp, .. } => {
                let exp = (pp.exp(exp).def == def).then_some(exp);
                return Some(BodyRef { def: Some(def), exp });
            }
            Origin::Arg { from, .. } if from != at => at = from,
            _ => break,
        }
    }
    Some(BodyRef { def: Some(def), exp: None })
}

/// Bound on the argument hops [`body_ref`] follows.
const MAX_BODY_HOPS: usize = 4096;

/// Whether the references `bodies` (every reference with one exact tier-2
/// range) are of one definition and every expansion of it in the unit's
/// record gives at least one of them; `in_file`: some reference with that
/// range is not of a replacement list (never, for bytes of a `#define`;
/// refused all the same).
fn every_expansion(unit: &Unit<'_>, bodies: &[&BodyRef], in_file: bool) -> bool {
    let Some(pp) = unit.pp_record() else { return false };
    let Some(def) = bodies.first().and_then(|b| b.def) else { return false };
    if in_file || bodies.iter().any(|b| b.def != Some(def) || b.exp.is_none()) {
        return false;
    }
    let mut got: Vec<ExpIx> = bodies.iter().filter_map(|b| b.exp).collect();
    got.sort_unstable();
    got.dedup();
    let mut all: Vec<ExpIx> = pp.expansions_of(def).collect();
    all.sort_unstable();
    !all.is_empty() && got == all
}

/// Whole written range of `r`, qualifier (and any leading `::`, unlinked
/// `decltype(...)::` or unqualified destructor `~`) included
/// (`m4-trusted-base-gaps.md` §4.2, matching
/// `slip_script::kiln_subject::references::extent_span`): from Kiln's
/// record of the name's first token ([`WrittenRef::written_start`]), `None`
/// when Kiln recorded none.
fn whole_written_range(unit: &Unit<'_>, r: &WrittenRef, destructor: bool) -> Option<FileRange> {
    let start = r.written_start(destructor)?;
    ranges::file_range_or_why_in(&unit.tokens(), Span::new(start, r.name.hi)).ok()
}

/// `found_name` of a name Kiln records without a referent because it is
/// dependent (`REF_DEPENDENT`): what it denotes is decided per
/// instantiation, and Kiln does not say per instantiation.
pub const UNRESOLVED_DEPENDENT: &str = "<unresolved name: dependent>";

/// `found_name` of a name Kiln records without a referent because its
/// lookup or overload resolution failed (`REF_UNRESOLVED`).
pub const UNRESOLVED_FAILED: &str = "<unresolved name: resolution failed>";

/// A recorded name that takes part (§10.2 rules 1 and 2), with its range.
struct Placed {
    /// The subject path of the range's file.
    path: Vec<u8>,
    lo: u32,
    hi: u32,
    /// The referent; `None` for a name without one.
    referent: Option<DeclId>,
    /// For a name without a referent: resolution failed, rather than
    /// waiting for an instantiation.
    unresolved: bool,
    /// Its role.
    role: Role,
    /// The start of its name: Kiln's location, which tells the expansions
    /// of one replacement list apart where the bytes cannot (every
    /// expansion's copy of a body token has the one tier-2 range).
    name_lo: Loc,
    /// For a reference: Kiln's location of the first token of the whole
    /// written name (`WrittenRef::first`).
    first: Option<Loc>,
}

/// Whether a name of role `role` takes part (§10.2 rule 1): every role
/// does, because the check asks what the name denotes, whatever the
/// syntax around it (`spec/api.md` §6.5's roles are what a transform is
/// given, another question). Every role is listed, so that a role Kiln
/// adds does not compile until someone has looked at it here.
fn takes_part(role: Role) -> bool {
    match role {
        Role::Expr
        | Role::Member
        | Role::Nns
        | Role::Type
        | Role::Template
        | Role::Base
        | Role::MemInit
        | Role::UsingDecl
        | Role::UsingDirective
        | Role::NamespaceAlias
        | Role::Elaborated
        | Role::SpecTarget
        | Role::Concept
        | Role::Designator
        // The qualified declarator-id of a redeclaration (Kiln WP-1932).
        | Role::Redecl
        // A written label use (`goto l`, `&&l`, `asm goto`; Kiln WP-3688).
        // A label is a local entity (no key), so any spelled-entity obligation
        // pointing at a label use fails closed.
        | Role::Label => true,
        // Left out at the boundary (`slip_kiln::written::left_out`, WP-163):
        // an operator token and a ud-suffix (Kiln WP-2820 F1), which Kiln
        // did not record at `4a83f6e3c`; never given, so never reached here.
        Role::Operator | Role::UdSuffix => false,
    }
}

/// The recorded names of the unit that take part, with their ranges, in
/// unit order (`slip_kiln::ranges::unit_order` of their starts; among
/// equal ones the references in the table's order, then the names
/// without a referent in the table's order).
fn placed_refs(unit: &Unit<'_>, input: &Input<'_>) -> Vec<Placed> {
    type Name = (Span, Option<DeclId>, bool, Role, Option<Loc>);
    let sm = unit.sm();
    let mut names: Vec<Name> = written::written_refs(unit)
        .into_iter()
        .filter(|r| takes_part(r.role))
        .map(|r| (r.name, Some(r.referent), false, r.role, Some(r.first)))
        .collect();
    names.extend(
        written::dependent_names(unit)
            .into_iter()
            .filter(|d| takes_part(d.role))
            .map(|d| (d.name, None, d.unresolved, d.role, None)),
    );
    names.sort_by(|a, b| ranges::unit_order(sm, a.0.lo, b.0.lo));
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    let mut out = Vec::new();
    for (name, referent, unresolved, role, first) in names {
        let Ok(fr) = ranges::file_range_or_why_in(&unit.tokens(), name) else { continue };
        if !text_is_bytes(sm, fr.file) {
            continue;
        }
        let path = paths.entry(fr.file).or_insert_with(|| (input.subject_path)(fr.file));
        if path.is_empty() {
            continue;
        }
        out.push(Placed {
            path: path.clone(),
            lo: fr.lo,
            hi: fr.hi,
            referent,
            unresolved,
            role,
            name_lo: name.lo,
            first,
        });
    }
    out
}

/// Whether Kiln's text of `file` is its bytes, so that offsets in one are
/// offsets in the other (`spec/edits.md` §2.3, `file_recoded`).
fn text_is_bytes(sm: &SourceManager, file: FileId) -> bool {
    sm.load_report(file).is_clean()
}

/// The keys that collide in this unit (digest §3.4), as the walk marks
/// them.
struct Collisions {
    /// Keys of units the walk marks `Collision`.
    keys: HashSet<Digest>,
    /// Keys of units the walk writes (but the order unit).
    with_unit: HashSet<Digest>,
    /// The walk marked the order unit: some key that no unit has collides
    /// (`keys::mark_mapped_collisions`), which one is not said.
    unitless: bool,
    /// The names of the walk's units, by key (`spec/verify.md` §6.1).
    names: HashMap<Digest, String>,
}

impl Collisions {
    /// Whether `k` may be the key of two entities.
    fn collides(&self, k: &Digest) -> bool {
        self.keys.contains(k) || (self.unitless && !self.with_unit.contains(k))
    }
}

struct Check<'a, 'u> {
    unit: &'a Unit<'u>,
    input: &'a Input<'a>,
    keys: Keys<'a>,
    rules: &'a RuleTable,
    read_only: ReadOnly<'a>,
    existing: &'a [Digest],
    existing_local: &'a [ExistingLocal],
    existing_openings: &'a [ExistingOpening],
    /// The key of each origin asked for, memoised: `None` when it has
    /// none or its key is not one entity's.
    origins: HashMap<DeclId, Option<Digest>>,
    /// The walk's collisions and names, made on first need.
    walk: Option<Collisions>,
}

impl<'a, 'u> Check<'a, 'u> {
    /// A check of `unit` with the keys computed under `walk`.
    fn new(unit: &'a Unit<'u>, input: &'a Input<'a>, walk: &WalkInputs<'a>) -> Self {
        let WalkInputs { rules, read_only, existing, existing_local, existing_openings } = *walk;
        Check {
            unit,
            input,
            keys: Keys::with_rules(
                input,
                rules,
                read_only,
                existing,
                existing_local,
                existing_openings,
            ),
            rules,
            read_only,
            existing,
            existing_local,
            existing_openings,
            origins: HashMap::new(),
            walk: None,
        }
    }
}

impl Check<'_, '_> {
    fn one(&mut self, placed: &[Placed], ob: &Obligation, role: Option<Role>) -> Spelling {
        if ob.lo >= ob.hi || ob.file.is_empty() {
            return Spelling::NotSeen;
        }
        // §10.2 rule 3: in the file, ending at `hi`, starting at or after
        // `lo`; in unit order.
        let answering: Vec<&Placed> =
            placed.iter().filter(|p| p.path == ob.file && p.hi == ob.hi && p.lo >= ob.lo).collect();
        if answering.is_empty()
            || role.is_some_and(|role| !answering.iter().any(|p| p.role == role))
        {
            return Spelling::NotSeen;
        }
        // §10.2 rules 4 and 5: every answering name has a referent whose
        // origin has the key; the first that does not is what was found.
        for p in &answering {
            let Some(referent) = p.referent else {
                let found_name =
                    if p.unresolved { UNRESOLVED_FAILED } else { UNRESOLVED_DEPENDENT };
                return Spelling::Fails { found: None, found_name: found_name.to_owned() };
            };
            let origin = written::origin(self.unit, referent);
            if self.keys.ns_rules()
                && self.input.ast.decls.get(origin).kind() == DeclKind::Namespace
            {
                // A5 (WP-141): a piece that names a namespace.
                if let Err(found) = self.namespace(placed, p, origin, ob.key) {
                    let found_name = self.name(found.as_ref(), origin);
                    return Spelling::Fails { found, found_name };
                }
                continue;
            }
            let found = self.key(origin);
            if found != Some(ob.key) {
                let found_name = self.name(found.as_ref(), origin);
                return Spelling::Fails { found, found_name };
            }
        }
        Spelling::Holds
    }

    /// A5 (WP-141, `spec/digest.md` §3.4): whether the piece `p`, whose
    /// origin is namespace `ns`, has key `want`: at an R1 site (the
    /// qualifier of an unresolved name, of a concept-id, the scope of a
    /// using-declaration) the single key R1 writes there, never with
    /// `Ref::views`; at a using-directive's or alias's target a whole
    /// reading's key; at the qualifier of any other resolved name any view
    /// key of `ns` (nothing is written there; the next piece decides).
    /// `Err` with the key found (`None`: none, or not one) when not.
    fn namespace(
        &mut self,
        placed: &[Placed],
        p: &Placed,
        ns: DeclId,
        want: Digest,
    ) -> Result<(), Option<Digest>> {
        let ast = self.input.ast;
        let single = |c: &mut Self, k: Option<Digest>| match k {
            Some(k) if k == want && !c.walk().collides(&k) => Ok(()),
            Some(k) => Err(Some(k)),
            None => Err(None),
        };
        match p.role {
            Role::UsingDirective | Role::NamespaceAlias => {
                let Some(d) = self.referring_decl(p, ns)? else { return Err(None) };
                let k = self.keys.ns_whole_key(d);
                single(self, k)
            }
            Role::Nns => {
                // In the qualifier of a using-declaration (whose name
                // Kiln does not record, §10.7): R1 with its shadows.
                if let Some(u) = self.using_around(p)? {
                    let found: Vec<DeclId> = ast.using_shadows(u).collect();
                    let k = self.keys.ns_found_key(ns, &found);
                    return single(self, k);
                }
                // The name this piece qualifies: the nearest reference
                // after it whose written name starts at or before it, or
                // an unresolved name before that. Nearest in Kiln's
                // locations (unit order), never by bytes: at tier 2 every
                // expansion's names have the same bytes.
                let after = |x: &Placed| x.path == p.path && self.before(p.name_lo, x.name_lo);
                let next_ref = self.nearest(placed.iter().filter(|x| {
                    x.referent.is_some()
                        && after(x)
                        && x.first.is_some_and(|f| !self.before(p.name_lo, f))
                }));
                let next_dep = self.nearest(
                    placed
                        .iter()
                        .filter(|x| x.referent.is_none() && x.role == Role::Expr && after(x)),
                );
                if let Some(dep) = next_dep
                    && next_ref.is_none_or(|r| self.before(dep.name_lo, r.name_lo))
                {
                    let Some(found) = self.unresolved_found(dep.name_lo, ns) else {
                        return Err(None);
                    };
                    let k = self.keys.ns_found_key(ns, &found);
                    return single(self, k);
                }
                let Some(r) = next_ref else { return Err(None) };
                let Some(referent) = r.referent else { return Err(None) };
                match r.role {
                    Role::Concept => {
                        let k = self.keys.ns_found_key(ns, &[referent]);
                        single(self, k)
                    }
                    Role::UsingDecl => {
                        let Some(u) = self.using_of(r, referent)? else { return Err(None) };
                        let found: Vec<DeclId> = ast.using_shadows(u).collect();
                        let k = self.keys.ns_found_key(ns, &found);
                        single(self, k)
                    }
                    _ => {
                        let keys = self.keys.ns_view_keys(ns);
                        if keys.contains(&want) && !self.walk().collides(&want) {
                            Ok(())
                        } else {
                            Err(keys.first().copied())
                        }
                    }
                }
            }
            _ => {
                let k = self.key(ns);
                single(self, k)
            }
        }
    }

    /// One head obligation in this observer, member by member
    /// (`spec/landed/verify/WP-385.md`):
    ///
    /// - a name **answers** when one of its carriers is in the
    ///   obligation's file and ends at `hi`;
    /// - an answering name without a referent, or whose spelling is no
    ///   member's, fails the whole obligation (every member), with what the
    ///   first such name in unit order found;
    /// - otherwise a member **fails** when an answering name with its
    ///   spelling has an origin with another key, or none; it **holds**
    ///   when at least one answering name has its spelling and every one
    ///   has its key; else it is not seen;
    /// - a member holds only when the answers are **complete**: every
    ///   expansion in `expected` gives an answering name tied to it, and
    ///   every answering name in a replacement list is tied to one of
    ///   them. An expansion that gives none is one this observer cannot
    ///   see, and its anchor may be any member's, so the answers prove
    ///   nothing: every member that does not fail is
    ///   [`Spelling::Incomplete`], never held and never neutral, whether
    ///   or not a name answered it. An obligation no expansion and no name
    ///   answers is complete, and its members are not seen.
    fn head(
        &mut self,
        carried: &[Carried],
        ob: &HeadObligation,
        expected: Option<&[ExpIx]>,
    ) -> Vec<Spelling> {
        let mut out = vec![Spelling::NotSeen; ob.members.len()];
        if ob.file.is_empty() {
            // No file to place a carrier in: nothing can be said complete.
            return vec![Spelling::Incomplete; ob.members.len()];
        }
        let mut whole: Option<Spelling> = None;
        let mut ties: Vec<ExpIx> = Vec::new();
        let mut untied = false;
        for c in carried {
            let mut answers = false;
            for k in c.carriers.iter().filter(|k| k.path == ob.file && k.hi == ob.hi) {
                answers = true;
                match k.tie {
                    Tie::NotABody => {}
                    Tie::Exp(e) => ties.push(e),
                    Tie::Unknown => untied = true,
                }
            }
            if !answers {
                continue;
            }
            let Some(referent) = c.referent else {
                if whole.is_none() {
                    let found_name =
                        if c.unresolved { UNRESOLVED_FAILED } else { UNRESOLVED_DEPENDENT };
                    whole =
                        Some(Spelling::Fails { found: None, found_name: found_name.to_owned() });
                }
                continue;
            };
            let origin = written::origin(self.unit, referent);
            let found = self.key(origin);
            // The anchor's spelling as Kiln gives the row's span; compared
            // whole, nothing is built from it. A span with no text is no
            // member's.
            let ident = self.unit.sm().span_text(c.name).map(str::as_bytes);
            let Some(m) = ident.and_then(|t| {
                ob.members.binary_search_by(|(ident, _)| ident.as_slice().cmp(t)).ok()
            }) else {
                if whole.is_none() {
                    let found_name = self.name(found.as_ref(), origin);
                    whole = Some(Spelling::Fails { found, found_name });
                }
                continue;
            };
            match &out[m] {
                Spelling::Fails { .. } => {}
                _ if found != Some(ob.members[m].1) => {
                    let found_name = self.name(found.as_ref(), origin);
                    out[m] = Spelling::Fails { found, found_name };
                }
                _ => out[m] = Spelling::Holds,
            }
        }
        if let Some(fail) = whole {
            for s in &mut out {
                if !matches!(s, Spelling::Fails { .. }) {
                    *s = fail.clone();
                }
            }
            return out;
        }
        ties.sort_unstable();
        ties.dedup();
        // Fail-closed guards on Kiln's record: `untied`, a name in a
        // replacement list whose `origin` leads to no expansion of it; `None`,
        // no record, a record that does not cover the unit, or a definition
        // Kiln gives no bytes for that may be in the obligation's file
        // (`Body::Unknown`); a tie outside `want`, an expansion whose definition's
        // body does not hold `hi` (`body_tokens` of `exp(e).def`). Each
        // leaves the members incomplete, never held.
        let complete = !untied
            && expected.is_some_and(|want| {
                ties.iter().all(|e| want.binary_search(e).is_ok())
                    && want.iter().all(|e| ties.binary_search(e).is_ok())
            });
        if !complete {
            for s in &mut out {
                if !matches!(s, Spelling::Fails { .. }) {
                    *s = Spelling::Incomplete;
                }
            }
        }
        out
    }

    /// Whether `a` comes before `b` in the unit (Kiln's locations,
    /// `ranges::unit_order`).
    fn before(&self, a: Loc, b: Loc) -> bool {
        ranges::unit_order(self.unit.sm(), a, b) == std::cmp::Ordering::Less
    }

    /// Whether `at` is in `[lo, hi)` in unit order.
    fn within(&self, at: Loc, lo: Loc, hi: Loc) -> bool {
        lo.is_valid() && hi.is_valid() && !self.before(at, lo) && self.before(at, hi)
    }

    /// The placed name of `names` whose name comes first in unit order
    /// (the first in `names` among names at one location: one token).
    fn nearest<'p>(&self, names: impl Iterator<Item = &'p Placed>) -> Option<&'p Placed> {
        names.fold(None, |best: Option<&Placed>, x| match best {
            Some(b) if !self.before(x.name_lo, b.name_lo) => Some(b),
            _ => Some(x),
        })
    }

    /// The one declaration of `ds`, `Ok(None)` for none, `Err` when more
    /// than one: a lookup that finds two declarations does not choose
    /// (WP-369 review: a byte range is no identity).
    fn one_of(ds: impl Iterator<Item = DeclId>) -> Result<Option<DeclId>, Option<Digest>> {
        let mut ds = ds;
        let first = ds.next();
        if first.is_some() && ds.next().is_some() { Err(None) } else { Ok(first) }
    }

    /// The using-directive or namespace alias whose target piece is `p`:
    /// the one whose whole declaration (Kiln's extent, in Kiln's locations)
    /// holds the piece and whose target is `ns`. Tied to the piece's own
    /// expansion by location, never by bytes; `Err` when two hold it.
    fn referring_decl(&self, p: &Placed, ns: DeclId) -> Result<Option<DeclId>, Option<Digest>> {
        let ast = self.input.ast;
        let ns = self.keys.entity(ns);
        Self::one_of(ast.decls.ids().filter(|&d| {
            let k = ast.decls.get(d).kind();
            (k == DeclKind::UsingDirective || k == DeclKind::NamespaceAlias)
                && ast.using_target(d).is_some_and(|t| self.keys.entity(ast.resolve_alias(t)) == ns)
                && ast.decl_extent(d).is_some_and(|x| self.within(p.name_lo, x.full.lo, x.full.hi))
        }))
    }

    /// The using-declaration whose name is the reference `r` (to
    /// `referent`): the one whose declared name Kiln records at `r`'s own
    /// location and that has a shadow of `referent`; `Err` when two do.
    fn using_of(&self, r: &Placed, referent: DeclId) -> Result<Option<DeclId>, Option<Digest>> {
        let ast = self.input.ast;
        let target = self.keys.entity(ast.strip_shadow(referent));
        Self::one_of(ast.decls.ids().filter(|&d| {
            ast.decls.get(d).kind() == DeclKind::Using
                && ast.decl_extent(d).is_some_and(|x| x.name.lo == r.name_lo)
                && ast.using_shadows(d).any(|s| self.keys.entity(ast.strip_shadow(s)) == target)
        }))
    }

    /// The using-declaration whose written qualifier holds the piece `p`
    /// (by its extent `[qual, name.lo)` in Kiln's locations, so each
    /// expansion's piece finds its own expansion's declaration); `Err`
    /// when two do.
    fn using_around(&self, p: &Placed) -> Result<Option<DeclId>, Option<Digest>> {
        let ast = self.input.ast;
        Self::one_of(ast.decls.ids().filter(|&d| {
            ast.decls.get(d).kind() == DeclKind::Using
                && ast.decl_extent(d).is_some_and(|x| self.within(p.name_lo, x.qual, x.name.lo))
        }))
    }

    /// The found set of the qualified unresolved name whose name starts
    /// at `name_lo` and whose qualifier names namespace `ns`.
    fn unresolved_found(&self, name_lo: Loc, ns: DeclId) -> Option<Vec<DeclId>> {
        use slip_kiln::kiln::ast::ExprId;
        use slip_kiln::kiln::ast::expr::ExprKind;
        use slip_kiln::kiln::ast::types::Nns;
        let ast = self.input.ast;
        let ns = self.keys.entity(ns);
        for i in 1..=ast.exprs.len() {
            let e = ExprId::new(u32::try_from(i).ok()?);
            let n = ast.exprs.get(e);
            if n.kind() != ExprKind::UnresolvedLookupExpr || n.loc() != name_lo {
                continue;
            }
            let Some(&q) = ast.templates.expr_nns.get(e) else { continue };
            let level = match ast.types.nns_view(ast.types.canonical_nns(q)) {
                Nns::Namespace { prefix: _, ns: x }
                | Nns::NamespaceAlias { prefix: _, alias: _, ns: x } => {
                    self.keys.entity(ast.resolve_alias(x))
                }
                _ => continue,
            };
            if level == ns {
                return crate::ns_refs::found_list(ast, e);
            }
        }
        None
    }

    /// The key of `origin` under the rules, or `None` when it has none or
    /// it collides.
    fn key(&mut self, origin: DeclId) -> Option<Digest> {
        if let Some(&k) = self.origins.get(&origin) {
            return k;
        }
        let key = match self.keys.key_id(origin) {
            Ok(k) if !self.walk().collides(&k) => Some(k),
            Ok(_) | Err(_) => None,
        };
        self.origins.insert(origin, key);
        key
    }

    /// The walk's collisions and names, made on first use.
    fn walk(&mut self) -> &Collisions {
        let (input, rules, read_only, existing, existing_local, existing_openings) = (
            self.input,
            self.rules,
            self.read_only,
            self.existing,
            self.existing_local,
            self.existing_openings,
        );
        self.walk.get_or_insert_with(|| {
            collisions(input, rules, read_only, existing, existing_local, existing_openings)
        })
    }

    /// The name of the entity found (`spec/verify.md` §6.1): the walk's
    /// name of its key's unit, else the host's name of the entity
    /// (`display_name`), which is §6.1's qualified form without what
    /// needs the walk.
    fn name(&mut self, found: Option<&Digest>, origin: DeclId) -> String {
        if let Some(k) = found
            && let Some(n) = self.walk().names.get(k)
        {
            return n.clone();
        }
        let e = self.keys.entity(origin);
        let mut n = crate::display_name(self.input.ast, e);
        if n.len() > NAME_LIMIT {
            let mut cut = NAME_LIMIT;
            while !n.is_char_boundary(cut) {
                cut -= 1;
            }
            n.truncate(cut);
        }
        n
    }
}

/// A name is cut to this many bytes (`spec/verify.md` §6.1).
const NAME_LIMIT: usize = 4096;

/// The walk of `input` under `rules` and the run's ownership `read_only`
/// (the same the keys are computed under), for which keys collide and
/// the units' names.
///
/// A unit in a collision is the walk's own `collided` (WP-045), set
/// whatever cause the unit keeps first (`units::merge`), by
/// `units::mark_collisions`, `keys::mark_mapped_collisions` and
/// `units::mark_part_collisions`. Parts (a resolved or `default_argument`
/// unit, `owner` set) are left out: a part's key is of kind `Resolved` or
/// `DefaultArgument` and an origin's never is (`Keys::key_id` keys a
/// declaration by its own kind), so no obligation can have one; the unit
/// test `s3_4_part_keys_are_no_origins_keys` shows it.
///
/// A collision of a key no unit has marks the order unit's cause only
/// (it has no `collided`), and the order unit may already keep another
/// cause; so on a copy of the units the order unit's cause is put aside
/// and the mapped collisions are marked again (the units' other marks on
/// the copy are not read).
fn collisions(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
) -> Collisions {
    let options = Options {
        rules,
        read_only,
        existing,
        existing_local,
        existing_openings,
        detail: Detail::None,
        names: true,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
    };
    crate::walk::run_with(input, &options, |w, written, output| {
        let mut keys = HashSet::new();
        let mut with_unit = HashSet::new();
        for u in written {
            if u.kind == KeyKind::Order || u.owner().is_some() {
                continue;
            }
            with_unit.insert(u.key);
            if u.collided {
                keys.insert(u.key);
            }
        }
        let mut again: Vec<crate::units::Written> = written.to_vec();
        for u in again.iter_mut().filter(|u| u.kind == KeyKind::Order) {
            u.clear_causes();
        }
        crate::keys::mark_mapped_collisions(w, input, &mut again);
        let unitless =
            again.iter().any(|u| u.kind == KeyKind::Order && u.cause() == Some(Cause::Collision));
        let names = output.names.into_iter().collect();
        Collisions { keys, with_unit, unitless, names }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d1_spelling_requires_the_recorded_written_role() {
        let source = "namespace n { int f(); } int v = ::n::f();";
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", source)],
            main: "main.cpp",
            include: &[],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &|id| p.path(id).unwrap_or("").as_bytes().to_vec(),
                inclusions: Some(p.inclusions()),
            };
            let target =
                p.ast.decls.ids().find(|&d| crate::display_name(p.ast, d) == "n::f()").unwrap();
            let key = Keys::new(&input).key_id(target).unwrap();
            let lo = u32::try_from(source.find("::n::f").unwrap()).unwrap();
            let obligation = Obligation { file: b"main.cpp".to_vec(), lo, hi: lo + 6, key };
            let walk = WalkInputs {
                rules: &RuleTable::empty(),
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
            };
            let (answers, _) = check_spellings_and_heads_with_requirements(
                p.unit(),
                &input,
                &walk,
                &[obligation.clone(), obligation],
                &[],
                &[Some(Requirement::Role(Role::Expr)), Some(Requirement::Role(Role::Type))],
            );
            assert_eq!(answers, [Spelling::Holds, Spelling::NotSeen]);
        })
        .unwrap();
    }

    fn parse<T: Send>(source: &str, check: impl FnOnce(&Unit<'_>, &Input<'_>) -> T + Send) -> T {
        parse_with_errors(source, 0, check)
    }

    fn parse_with_errors<T: Send>(
        source: &str,
        expected_errors: u32,
        check: impl FnOnce(&Unit<'_>, &Input<'_>) -> T + Send,
    ) -> T {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", source)],
            main: "main.cpp",
            include: &[],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, expected_errors, "{}", p.diagnostics);
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &|id| p.path(id).unwrap_or("").as_bytes().to_vec(),
                    inclusions: Some(p.inclusions()),
                };
                check(p.unit(), &input)
            },
        )
        .unwrap()
    }

    fn single_delivery(body: &str, invocation: &str) -> Spelling {
        one_row(body, invocation, 0)
    }

    fn one_row(body: &str, invocation: &str, errors: u32) -> Spelling {
        let source = format!(
            "namespace acme {{ template<class T> int pick(T); template<class T> int pickZ(T); }}
int log(const char *);
#define BOTH(c) {body}
template<class T> int call(T x) {{ return BOTH({invocation}); }}"
        );
        parse_with_errors(&source, errors, |unit, input| {
            let lo = u32::try_from(source.rfind("acme::pick").unwrap()).unwrap();
            let hi = lo + 10;
            let (first, _) = unit
                .ast()
                .written_refs
                .iter()
                .find(|(_, row)| {
                    row.role == Role::Expr
                        && row.flags & slip_kiln::kiln::ast::written_refs::REF_DEPENDENT != 0
                })
                .unwrap();
            let Some(DefinitionKey::Closed(key)) = definition_key(unit, first, None) else {
                panic!("expected a closed definition set for {body}");
            };
            let ob = Obligation { file: b"main.cpp".to_vec(), lo, hi, key };
            let answers = definition_rows(
                unit,
                std::slice::from_ref(&ob),
                &[Some(Requirement::DefinitionCandidates)],
            );
            let rows = &answers[&(lo, hi)];
            assert_eq!(rows.len(), 1, "{body}");
            assert_eq!(check_definition_row(unit, rows[0].0, &ob), Spelling::Holds, "{body}");
            if errors != 0 {
                use slip_kiln::kiln::pp::{Fate, SpelledIn};
                let record = unit.pp_record().unwrap();
                let at = unit.ast().written_refs.get(rows[0].0).range.lo;
                let SpelledIn::Arg(token) = record.spelled_in(unit.sm(), at) else {
                    panic!("expected a macro argument");
                };
                assert!(record.fates(unit.sm(), token).any(|(_, fate)| fate == Fate::Unrecorded));
            }
            check_definition(unit, input, &ob, &answers)
        })
    }

    #[test]
    fn wp527_a_matching_delivery_cannot_cover_a_stringized_copy() {
        assert_eq!(single_delivery("(c)", "acme::pick(x)"), Spelling::Holds);
        assert_eq!(single_delivery("(log(#c), (c))", "acme::pick(x)"), Spelling::NotSeen);
    }

    #[test]
    fn wp527_a_matching_delivery_cannot_cover_a_pasted_copy() {
        // Paste the terminal token. Pasting a qualifier has its own
        // planner control and would leave this token delivered twice.
        assert_eq!(single_delivery("(c)(x)", "acme::pick"), Spelling::Holds);
        assert_eq!(single_delivery("((c)(x) + (c##Z)(x))", "acme::pick"), Spelling::NotSeen);
    }

    const INVOKED_DEFS: &str =
        "\n#define pick(...) 1\n#define DISCARD(...)\n#define EXPAND(...) DISCARD(__VA_ARGS__)";

    #[test]
    fn wp527_a_matching_delivery_cannot_cover_an_invoked_copy() {
        assert_eq!(
            single_delivery(&format!("(c)(x){INVOKED_DEFS}"), "acme::pick"),
            Spelling::Holds
        );
        assert_eq!(
            single_delivery(&format!("(c)(x) EXPAND(c()){INVOKED_DEFS}"), "acme::pick"),
            Spelling::NotSeen
        );
    }

    #[test]
    fn wp527_a_matching_delivery_cannot_cover_a_regrouped_copy() {
        // An invocation split across the replacement and the caller is
        // still exact. BOTH(acme::pick) x) expands to APPLY(acme::pick, x).
        assert_eq!(
            single_delivery("APPLY(c,\n#define APPLY(a,b) (a)(b)", "acme::pick) x"),
            Spelling::Holds
        );
        // The same name is also passed to IGNORE. With no parentheses
        // around the braced expression the comma splits the arguments.
        // Kiln diagnoses and regroups them, leaving that copy Unrecorded.
        let defs = "\n#define IGNORE(a)";
        assert_eq!(
            single_delivery(&format!("(c)(x) IGNORE((S{{c,0}})){defs}"), "acme::pick"),
            Spelling::Holds
        );
        assert_eq!(
            one_row(&format!("(c)(x) IGNORE(S{{c,0}}){defs}"), "acme::pick", 1),
            Spelling::NotSeen
        );
    }

    #[test]
    fn wp527_every_delivery_needs_its_own_definition_answer() {
        let original = "namespace acme { template<class T> int pick(T); }
namespace Other { template<class T> int pick(T); }
#define BOTH(c) do { (void)(c); { return (c); } } while(false)
template<class T> int call(T x) { BOTH(acme::pick(x)); }";
        let check = |source: &str| {
            parse(source, |unit, input| {
                let lo = u32::try_from(source.rfind("acme::pick").unwrap()).unwrap();
                let hi = lo + 10;
                let (first, _) = unit
                    .ast()
                    .written_refs
                    .iter()
                    .find(|(_, row)| {
                        row.role == Role::Expr
                            && row.flags & slip_kiln::kiln::ast::written_refs::REF_DEPENDENT != 0
                    })
                    .unwrap();
                let Some(DefinitionKey::Closed(key)) = definition_key(unit, first, None) else {
                    panic!("the first call must have a closed definition set");
                };
                let ob = Obligation { file: b"main.cpp".to_vec(), lo, hi, key };
                let mut answers = definition_rows(
                    unit,
                    std::slice::from_ref(&ob),
                    &[Some(Requirement::DefinitionCandidates)],
                );
                let verdict = check_definition(unit, input, &ob, &answers);
                let rows = answers.get_mut(&(lo, hi)).unwrap();
                assert_eq!(rows.len(), 2);
                rows.pop();
                assert_eq!(check_definition(unit, input, &ob, &answers), Spelling::NotSeen);
                let rows = answers.get_mut(&(lo, hi)).unwrap();
                rows.push(rows[0]);
                assert_eq!(check_definition(unit, input, &ob, &answers), Spelling::NotSeen);
                verdict
            })
        };
        assert_eq!(check(original), Spelling::Holds);
        let shadow = original.replace("return (c)", "namespace acme = Other; return (c)");
        assert!(matches!(check(&shadow), Spelling::Fails { found: Some(_), .. }));
    }

    #[test]
    fn d1_definition_candidates_require_the_exact_closed_answer() {
        let original = "namespace legacy { template<class T> int pick(T); int pick(int); }
template<class T> int call(T t) { return legacy::pick(t); }";
        let key = parse(original, |unit, _| {
            let (id, _) = unit
                .ast()
                .written_refs
                .iter()
                .find(|(_, row)| {
                    row.role == Role::Expr
                        && row.flags & slip_kiln::kiln::ast::written_refs::REF_DEPENDENT != 0
                })
                .unwrap();
            definition_set_key(unit, id, NamespaceRename { from: &["legacy"], to: &["acme"] })
                .unwrap()
        });
        let check = |source: &str, name: &str| {
            parse(source, |unit, input| {
                let lo = u32::try_from(source.rfind(name).unwrap()).unwrap();
                let hi = lo + u32::try_from(name.len()).unwrap();
                let full = Obligation { file: b"main.cpp".to_vec(), lo, hi, key };
                let suffix = Obligation { lo: hi - 4, ..full.clone() };
                let walk = WalkInputs {
                    rules: &RuleTable::empty(),
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                };
                let (answers, _) = check_spellings_and_heads_with_requirements(
                    unit,
                    input,
                    &walk,
                    &[full, suffix],
                    &[],
                    &[Some(Requirement::DefinitionCandidates); 2],
                );
                answers
            })
        };
        let moved = original.replace("legacy", "acme").replace("return acme", "return ::acme");
        assert_eq!(check(&moved, "::acme::pick"), [Spelling::Holds, Spelling::NotSeen]);
        let changed_set = moved.replace("int pick(int);", "int pick(int); int pick(long);");
        assert!(matches!(
            check(&changed_set, "::acme::pick").as_slice(),
            [Spelling::Fails { found: Some(_), .. }, Spelling::NotSeen]
        ));
        let using = moved
            .replace(
                "template<class T> int call",
                "namespace via { using ::acme::pick; }
template<class T> int call",
            )
            .replace("return ::acme", "return ::via");
        assert!(matches!(
            check(&using, "::via::pick").as_slice(),
            [Spelling::Fails { found: Some(_), .. }, Spelling::NotSeen]
        ));
        let resolved = moved.replace("template<class T> int pick(T); ", "");
        assert!(matches!(
            check(&resolved, "::acme::pick").as_slice(),
            [Spelling::Fails { found: None, .. }, Spelling::NotSeen]
        ));
        let adl = moved
            .replace(
                "template<class T> int call",
                "using namespace acme;
template<class T> int call",
            )
            .replace("return ::acme::", "return ");
        assert_eq!(check(&adl, "pick")[0], Spelling::NotSeen);
    }

    /// The whole written range of every resolved reference to the
    /// declaration displayed as `target`, as text (`-` for none).
    fn whole_ranges(src: &str, target: &str) -> Vec<String> {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let unit = p.unit();
            let mut out = Vec::new();
            for r in written::written_refs(unit) {
                if crate::display_name(p.ast, r.referent) != target {
                    continue;
                }
                let destructor = p.ast.decls.get(r.referent).kind() == DeclKind::CXXDestructor;
                out.push(whole_written_range(unit, &r, destructor).map_or_else(
                    || "-".to_owned(),
                    |fr| p.sm.text(fr.file)[fr.lo as usize..fr.hi as usize].to_owned(),
                ));
            }
            out
        })
        .expect("the snippet parses")
    }

    /// WP-216 task 1 (audit row 11): the start of the whole written range
    /// is Kiln's record of the leading token (`global_colon`, `tilde`,
    /// `specifier_lo`), not a search back along the line. The rows the
    /// byte reading answered differently: a leading `::` on the line
    /// before (no range), an unlinked `decltype(s)::` (no range), and
    /// `decltype(s)::` on the line before its name (`m` alone: too short).
    #[test]
    fn wp216_whole_written_range_starts_at_kilns_lead() {
        let src = "namespace a { int c; struct S { static int m; ~S(); }; }\n\
                   #define NS a\n\
                   int u1 = ::a::c;\n\
                   int u2 = ::\na::c;\n\
                   int u3 = ::NS::c;\n\
                   a::S s;\n\
                   int v1 = decltype(s)::m;\n\
                   int v2 = decltype(s)::\nm;\n\
                   int v3 = a::S::m;\n\
                   void d(a::S *p) { p->~S(); p->compl S(); p->a::S::~S(); }\n";
        assert_eq!(whole_ranges(src, "a::c"), ["::a::c", "::\na::c", "::NS::c"]);
        assert_eq!(whole_ranges(src, "a::S::m"), ["decltype(s)::m", "decltype(s)::\nm", "a::S::m"]);
        assert_eq!(whole_ranges(src, "a::S::~S()"), ["~S", "compl S", "a::S::~S"]);
    }

    /// The declaration each lookup finds for each placed name of role
    /// `role` written in the replacement list of `src`'s `#define` (one per
    /// expansion), in unit order.
    fn body_lookups(
        src: &str,
        role: Role,
        look: impl Fn(&Check<'_, '_>, &Placed) -> Result<Option<DeclId>, Option<Digest>>,
    ) -> Vec<Result<Option<DeclId>, Option<Digest>>> {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        let def = src.find("#define").expect("a #define") as u32;
        let end = def + src[def as usize..].find('\n').expect("one line") as u32;
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |_f: FileId| b"main.cpp".to_vec();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let no_rules = RuleTable::empty();
            let check = Check {
                unit: p.unit(),
                input: &input,
                keys: Keys::new(&input),
                rules: &no_rules,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                origins: HashMap::new(),
                walk: None,
            };
            let placed = placed_refs(p.unit(), &input);
            let pieces: Vec<&Placed> =
                placed.iter().filter(|x| x.role == role && x.lo >= def && x.hi <= end).collect();
            pieces.iter().map(|x| look(&check, x)).collect()
        })
        .expect("the snippet parses")
    }

    /// Each found declaration, two expansions: both found, and not one.
    fn two_own(found: &[Result<Option<DeclId>, Option<Digest>>]) {
        assert_eq!(found.len(), 2, "{found:?}");
        let (Ok(Some(a)), Ok(Some(b))) = (&found[0], &found[1]) else { panic!("{found:?}") };
        assert_ne!(a, b, "both expansions' pieces found one declaration");
    }

    /// WP-369 review round 1 (F1): `using_around` ties a qualifier piece in
    /// a replacement list to its own expansion's using-declaration, never
    /// the first one whose bytes hold it.
    #[test]
    #[allow(
        clippy::redundant_closure_for_method_calls,
        reason = "the method path fixes `Check`'s lifetimes"
    )]
    fn wp369_using_around_each_expansion_its_own_declaration() {
        let src = "namespace acme { int f(int); }\n#define U using acme::f;\n\
                   namespace x { U }\nnamespace y { U }\n";
        two_own(&body_lookups(src, Role::Nns, |c, p| c.using_around(p)));
    }

    /// F1: `using_of` ties a using-declaration's name in a replacement list
    /// to its own expansion's declaration (Kiln's location of the name).
    #[test]
    fn wp369_using_of_each_expansion_its_own_declaration() {
        let src = "namespace acme { int f(int); }\n#define U using acme::f;\n\
                   namespace x { U }\nnamespace y { U }\n";
        two_own(&body_lookups(src, Role::UsingDecl, |c, p| {
            c.using_of(p, p.referent.expect("a referent"))
        }));
    }

    /// F1: `referring_decl` ties a using-directive's target in a
    /// replacement list to its own expansion's directive.
    #[test]
    fn wp369_referring_decl_directive_each_expansion_its_own() {
        let src = "namespace acme { int f(int); }\n#define D using namespace acme;\n\
                   namespace x { D }\nnamespace y { D }\n";
        two_own(&body_lookups(src, Role::UsingDirective, |c, p| {
            c.referring_decl(p, p.referent.expect("a referent"))
        }));
    }

    /// F1: `referring_decl` ties a namespace alias's target in a
    /// replacement list to its own expansion's alias.
    #[test]
    fn wp369_referring_decl_alias_each_expansion_its_own() {
        let src = "namespace acme { int f(int); }\n#define A(n) namespace n = acme;\n\
                   A(p)\nA(q)\n";
        two_own(&body_lookups(src, Role::NamespaceAlias, |c, p| {
            c.referring_decl(p, p.referent.expect("a referent"))
        }));
    }

    // §10.2 rule 1: every role takes part.
    #[test]
    fn s10_2_rule1_every_role() {
        let all = [
            Role::Expr,
            Role::Member,
            Role::Nns,
            Role::Type,
            Role::Template,
            Role::Base,
            Role::MemInit,
            Role::UsingDecl,
            Role::UsingDirective,
            Role::NamespaceAlias,
            Role::Elaborated,
            Role::SpecTarget,
            Role::Concept,
            Role::Designator,
            Role::Redecl,
            Role::Label,
        ];
        assert!(all.iter().all(|&r| takes_part(r)));
        assert!(!takes_part(Role::Operator));
        assert!(!takes_part(Role::UdSuffix));
    }

    // Digest §3.4, §12: a part's key (a resolved or `default_argument`
    // unit) is the key of no declaration, so `collisions` may leave parts
    // out. Over a unit with default arguments, a default member
    // initialiser and resolved units, under no rule and under a rename.
    #[test]
    fn s3_4_part_keys_are_no_origins_keys() {
        let src = "namespace n { struct S { int m = 1; int f(int a = 2) { return a; } };\n\
                   int f(int); template <class T> int t(T x = T()) { return f(x); } }\n\
                   int u() { n::S s; return s.f() + n::t<int>() + s.m; }\n";
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |_: FileId| b"main.cpp".to_vec();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let none = RuleTable::empty();
            let mut keys = Keys::new(&input);
            let f = p
                .ast
                .decls
                .ids()
                .find(|&d| crate::display_name(p.ast, d) == "n::S::f(int)")
                .expect("S::f");
            let rename = keys.rename_rule(f, b"g").expect("a rule");
            let renamed = RuleTable::new(vec![rename]).expect("a table");
            for rules in [&none, &renamed] {
                let mut keys = Keys::with_rules(&input, rules, ReadOnly::NO_FILE, &[], &[], &[]);
                let origins: HashSet<Digest> =
                    p.ast.decls.ids().filter_map(|d| keys.key_id(d).ok()).collect();
                let options = Options {
                    rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::None,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    tokens: &[],
                    owned_lists: false,
                };
                let parts = crate::walk::run_with(&input, &options, |_, written, _| {
                    written
                        .iter()
                        .filter(|u| u.owner().is_some())
                        .map(|u| u.key)
                        .collect::<Vec<_>>()
                });
                assert!(parts.len() >= 3, "parts: {}", parts.len());
                assert!(parts.iter().all(|k| !origins.contains(k)));
            }
        })
        .expect("parses");
    }

    /// What a head obligation's definitions give when Kiln gives no bytes
    /// for some (`spec/landed/verify/WP-385.md` §4 rule 4, the follow-up).
    #[derive(Clone, Copy)]
    enum Strip {
        /// Kiln's bodies as they are.
        Nothing,
        /// Each definition of the file with this subject path made as Kiln
        /// would record it with no bytes ([`body`] of a `None` answer, the
        /// arm `def_bodies` takes, from its own record).
        File(&'static [u8]),
        /// Each definition of `defs.h` made one whose file Kiln does not
        /// place.
        Unplaced,
        /// A record that does not cover the unit (no bodies), which lost
        /// the expansions of `defs.h`'s definition.
        Record,
    }

    /// The head obligation at the end of `FEATURE_##E` in `defs.h` (member
    /// `FEATURE_AVX`), checked in one parse of `main.cpp`, which includes
    /// it and expands its definition twice, once in the argument of its
    /// own macro reached through a command-line one (`-D WRAP=HERE`). The
    /// bodies are Kiln's, with `strip` applied first, and every carrier
    /// tied to an expansion of a stripped definition dropped: with no
    /// bytes for a body, no answer of its expansions reaches the check.
    /// Without the rule those expansions would then be expected by no one
    /// and the head complete, so not seen (neutral over the run).
    fn head_with(strip: Strip) -> Vec<Spelling> {
        let files = [
            (
                "main.cpp",
                "namespace mason { namespace X86 { enum G { FEATURE_AVX }; } }\n\
                 #define HERE(x) x\n\
                 #include \"defs.h\"\n\
                 int a = F(AVX);\n\
                 int b = WRAP(F(AVX));\n",
            ),
            ("defs.h", "#define F(E) ::mason::X86::FEATURE_##E\n"),
        ];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra { defines: &["WRAP=HERE"], ..Default::default() };
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let unit = p.unit();
            let paths: Vec<Vec<u8>> =
                p.sm.file_ids()
                    .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                    .collect();
            let path_of = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path_of,
                inclusions: Some(p.inclusions()),
            };
            let avx = p
                .ast
                .decls
                .ids()
                .find(|&d| crate::display_name(p.ast, d) == "mason::X86::FEATURE_AVX")
                .expect("the enumerator");
            let key = Keys::new(&input).key_id(avx).expect("a key");
            let text = files[1].1;
            let hi = (text.find("FEATURE_##E").expect("the carrier") + "FEATURE_##E".len()) as u32;
            let head = HeadObligation {
                file: b"defs.h".to_vec(),
                hi,
                members: vec![(b"FEATURE_AVX".to_vec(), key)],
            };
            let pp = unit.pp_record().expect("a record");
            let mut bodies = def_bodies(unit, &input).expect("a record that covers the unit");
            // Every kind the rule tells apart is in this record: bytes in
            // each file, and a command-line definition with a token.
            let in_file = |b: &Body, f: &[u8]| matches!(b, Body::Bytes { path, .. } if path == f);
            assert!(bodies.iter().any(|b| in_file(b, b"defs.h")));
            assert!(bodies.iter().any(|b| in_file(b, b"main.cpp")));
            let wrap = (0..bodies.len())
                .map(DefIx::from_index)
                .find(|&d| pp.def(d).source == DefSource::CommandLine)
                .expect("the -D definition");
            assert_eq!(bodies[wrap.index()], Body::Nowhere, "-D: written in no source file");
            let file = match strip {
                Strip::Nothing => &b""[..],
                Strip::File(file) => file,
                Strip::Unplaced | Strip::Record => b"defs.h",
            };
            // The definitions Kiln gives no bytes for: no carrier from
            // their bodies, and none tied to their expansions, reaches the
            // check, so nothing answers those expansions.
            let gone: Vec<DefIx> = (0..bodies.len())
                .filter(|&i| in_file(&bodies[i], file))
                .map(DefIx::from_index)
                .collect();
            for &d in &gone {
                bodies[d.index()] = match strip {
                    Strip::Unplaced => Body::Unknown(None),
                    // The arm `def_bodies` takes when Kiln answers `None`.
                    _ => body(None, p.sm, pp.def(d), &mut { path_of }),
                };
            }
            if let Strip::File(file) = strip {
                assert!(!gone.is_empty());
                for &d in &gone {
                    assert_eq!(bodies[d.index()], Body::Unknown(Some(file.to_vec())), "its `#`");
                }
            }
            let bodies = match strip {
                Strip::Record => None,
                _ => Some(bodies.as_slice()),
            };
            let heads = [head];
            let expected = expected_from(unit, &expected_defs(bodies, &heads));
            let (rules, read_only) = (&RuleTable::empty(), ReadOnly::EVERY_FILE);
            let (existing, existing_local, existing_openings) = (&[], &[], &[]);
            let walk = WalkInputs { rules, read_only, existing, existing_local, existing_openings };
            let mut check = Check::new(unit, &input, &walk);
            let mut carried = carried_names(unit, &input);
            for c in &mut carried {
                c.carriers.retain(|k| match k.tie {
                    Tie::Exp(e) => !gone.contains(&pp.exp(e).def),
                    Tie::NotABody | Tie::Unknown => true,
                });
            }
            check.head(&carried, &heads[0], expected[0].as_deref())
        })
        .expect("the snippet parses")
    }

    /// WP-385 follow-up (`spec/landed/verify/WP-385.md` §4 rule 4): a
    /// definition with a token that Kiln gives no bytes for
    /// (`body_tokens` is `None`) may hold the head's `hi`, so a head in
    /// its file, or in any file when Kiln places it in none, is
    /// incomplete, never held: its expansions would otherwise drop out of
    /// the expected set and the head be complete with them unanswered,
    /// so not seen. One in another file and a command-line definition
    /// leave the head as it is.
    #[test]
    fn wp385_a_definition_with_no_bytes_makes_its_files_head_incomplete() {
        assert_eq!(head_with(Strip::Nothing), vec![Spelling::Holds], "Kiln's bodies");
        assert_eq!(
            head_with(Strip::File(b"defs.h")),
            vec![Spelling::Incomplete],
            "the head's file"
        );
        assert_eq!(head_with(Strip::Unplaced), vec![Spelling::Incomplete], "no file");
        assert_eq!(head_with(Strip::Record), vec![Spelling::Incomplete], "no whole record");
        assert_eq!(head_with(Strip::File(b"main.cpp")), vec![Spelling::Holds], "another file");
    }
}
