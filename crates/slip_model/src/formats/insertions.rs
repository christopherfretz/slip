//! The `insertions` section, id 38 of a map shard (`spec/edits.md` §4.2,
//! `spec/model.md` §8; WP-174), and shared insertion codecs/validators used
//! by section 2 of `EDTS`.

use std::collections::BTreeSet;

use crate::FileRef;
use crate::edits::{
    Edits, GroupMember, InsertClaim, InsertStance, Reason, Side, Stance, TokenRange, tiers,
};
use crate::editset::InsertSite;
use crate::json::Value;
use crate::wire::{Decoder, Encoder};

use super::At;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_enum,
    json_opt, json_uv, malformed, object, read_bytes, read_digest, read_enum, read_list, read_opt,
    read_record, read_uv,
};
use super::edits::{
    ascending, dec_macro, dec_piece, enc_macro, enc_opt, enc_piece, json_digests, json_macro,
    json_piece, piece_violation, read_macro, read_piece, record,
};

/// The section id in a map shard (`spec/model.md` §8).
pub(super) const ID: u64 = 38;

impl Enumeration for Side {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(Side::After, 0, "after"), (Side::Before, 1, "before")];
    const UNLISTED: &'static str = "unlisted Side value";
    const EXPECTED: &'static str = "expected one of \"after\", \"before\"";
}

impl Enumeration for InsertStance {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (InsertStance::Insert, 0, "insert"),
        (InsertStance::Keep, 1, "keep"),
        (InsertStance::Refuse, 2, "refuse"),
        (InsertStance::Unresolved, 3, "unresolved"),
    ];
    const UNLISTED: &'static str = "unlisted InsertStance value";
    const EXPECTED: &'static str =
        "expected one of \"insert\", \"keep\", \"refuse\", \"unresolved\"";
}

impl Side {
    /// The name of `spec/edits.md` §4.2 (`after`, `before`), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl InsertStance {
    /// The name of `spec/edits.md` §4.2 (`insert`, `keep`, `refuse`, `unresolved`).
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

// ---------------------------------------------------------------------------
// Shared invariant helpers

/// Whether `(file, at)` names an offset within one of `files` (`0 <= at <= size`).
pub(super) fn offset_within(files: &[FileRef], file: u64, at: u64) -> bool {
    usize::try_from(file).ok().and_then(|i| files.get(i)).is_some_and(|f| at <= f.size)
}

/// Validates a bound token range against its file, insertion offset and side.
pub(super) fn token_violation(
    files: &[FileRef],
    file: u64,
    at: u64,
    side: Side,
    tok: TokenRange,
) -> Option<&'static str> {
    let f = usize::try_from(file).ok().and_then(|i| files.get(i))?;
    if tok.lo >= tok.hi || tok.hi > f.size {
        return Some("an insertion's bound token is empty or not within its file");
    }
    match side {
        Side::Before if at > tok.lo => Some("a before insertion's offset is past its bound token"),
        Side::After if tok.hi > at => Some("an after insertion's offset is before its bound token"),
        _ => None,
    }
}

/// Tier rules for an insertion claim (§4.2, §4.7): tier 0 alone for `Insert`,
/// `Keep` and `Unresolved`; any valid tier bitset for `Refuse`; no macro when
/// tier 0 alone.
pub(super) fn insert_tier_violation(
    t: u64,
    stance: InsertStance,
    has_macro: bool,
) -> Option<&'static str> {
    if t == 0 {
        Some("tiers is 0")
    } else if t & !tiers::ALL != 0 {
        Some("tiers has a bit above 4 set")
    } else if t != tiers::T0 && stance != InsertStance::Refuse {
        Some("tiers has a bit above 0 for an insertion claim that is not a refuse")
    } else if t == tiers::T0 && has_macro {
        Some("an insertion claim of tier 0 alone has a macro")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Shard section 38 invariants (§4.7)

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Claim(usize),
    Token(usize),
    Pieces(usize),
    Piece(usize, usize),
    Reason(usize),
    Subjects(usize),
    Notes(usize),
    Tiers(usize),
    Votes(usize),
    Group(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.insertions";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Claim(i) => format!("{S}.claims[{i}]"),
            Loc::Token(i) => format!("{S}.claims[{i}].token"),
            Loc::Pieces(i) => format!("{S}.claims[{i}].pieces"),
            Loc::Piece(i, j) => format!("{S}.claims[{i}].pieces[{j}]"),
            Loc::Reason(i) => format!("{S}.claims[{i}].reason"),
            Loc::Subjects(i) => format!("{S}.claims[{i}].subjects"),
            Loc::Notes(i) => format!("{S}.claims[{i}].notes"),
            Loc::Tiers(i) => format!("{S}.claims[{i}].tiers"),
            Loc::Votes(i) => format!("{S}.claims[{i}].votes"),
            Loc::Group(i) => format!("{S}.groups[{i}]"),
        }
    }
}

/// Validates `e.insertions` and `e.insert_groups` against `e` (called when
/// `e.has_insertions()`).
pub(super) fn violation(e: &Edits) -> Option<(Loc, &'static str)> {
    if e.failure.is_some() {
        return Some((Loc::Section, "a failed run has an insertions section"));
    }
    for (i, c) in e.insertions.iter().enumerate() {
        if let Some(v) = claim_violation(e, i, c) {
            return Some(v);
        }
    }
    let mut grouped: BTreeSet<GroupMember> =
        e.groups.iter().flat_map(|g| g.iter().map(|&m| GroupMember::Replace(m))).collect();
    for (i, g) in e.insert_groups.iter().enumerate() {
        let what = if g.len() < 2 {
            Some("an insertion group has fewer than two members")
        } else if ascending(g).is_some() {
            Some("an insertion group's members are not strictly ascending")
        } else if !g.iter().any(|m| matches!(m, GroupMember::Insert(_))) {
            Some("an insertion group has no insertion member")
        } else if g.iter().any(|&m| match m {
            GroupMember::Replace(idx) => usize::try_from(idx)
                .ok()
                .and_then(|k| e.claims.get(k))
                .is_none_or(|c| c.stance != Stance::Replace),
            GroupMember::Insert(idx) => usize::try_from(idx)
                .ok()
                .and_then(|k| e.insertions.get(k))
                .is_none_or(|c| c.stance != InsertStance::Insert),
        }) {
            Some("an insertion group member is not the index of a replace or insert claim")
        } else if g.iter().any(|m| grouped.contains(m)) {
            Some("a claim is in two groups")
        } else if i > 0 && e.insert_groups[i - 1] >= *g {
            Some("insertion groups are not strictly ascending")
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

fn claim_violation(e: &Edits, i: usize, c: &InsertClaim) -> Option<(Loc, &'static str)> {
    let is_insert = c.stance == InsertStance::Insert;
    if !offset_within(&e.files, c.file, c.at) {
        return Some((Loc::Claim(i), "an insertion claim's offset is not within its file"));
    }
    match (is_insert, c.token) {
        (true, None) => return Some((Loc::Token(i), "an insert claim has no bound token")),
        (false, Some(_)) => {
            return Some((
                Loc::Token(i),
                "an insertion claim that is not an insert has a bound token",
            ));
        }
        (true, Some(tok)) => {
            if let Some(what) = token_violation(&e.files, c.file, c.at, c.side, tok) {
                return Some((Loc::Token(i), what));
            }
        }
        (false, None) => {}
    }
    if is_insert && c.pieces.is_empty() {
        return Some((Loc::Pieces(i), "an insert claim has no pieces"));
    }
    if !is_insert && !c.pieces.is_empty() {
        return Some((Loc::Pieces(i), "an insertion claim that is not an insert has pieces"));
    }
    if let Some((j, what)) = piece_violation(&e.files, &c.pieces) {
        return Some((Loc::Piece(i, j), what));
    }
    if c.stance == InsertStance::Refuse && c.reason == Reason::OutcomeOnly {
        return Some((Loc::Reason(i), "reason outcome_only is not a refusal reason"));
    }
    if (c.reason == Reason::None) == (c.stance == InsertStance::Refuse) {
        return Some((
            Loc::Reason(i),
            "reason is none for a refuse insertion claim or not none for another",
        ));
    }
    if is_insert && c.subjects.is_empty() {
        return Some((Loc::Subjects(i), "an insert claim has no subjects"));
    }
    if ascending(&c.subjects).is_some() {
        return Some((
            Loc::Subjects(i),
            "an insertion claim's subjects are not strictly ascending",
        ));
    }
    if ascending(&c.notes).is_some() {
        return Some((Loc::Notes(i), "an insertion claim's notes are not strictly ascending"));
    }
    if let Some(what) = insert_tier_violation(c.tiers, c.stance, c.macro_site.is_some()) {
        return Some((Loc::Tiers(i), what));
    }
    if c.votes == 0 {
        return Some((Loc::Votes(i), "votes is 0"));
    }
    if i > 0 && e.insertions[i - 1].cmp_key(c).is_ge() {
        return Some((
            Loc::Claim(i),
            "insertion claims are not strictly ascending in the sort key",
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn enc_token(e: &mut Encoder, t: &TokenRange) {
    e.uv(t.lo).uv(t.hi);
}

pub(super) fn dec_token(d: &mut Decoder<'_>) -> Result<TokenRange> {
    Ok(TokenRange { lo: d.uv()?, hi: d.uv()? })
}

pub(super) fn dec_rank(d: &mut Decoder<'_>) -> Result<u32> {
    let at = d.offset();
    let v = d.uv()?;
    u32::try_from(v).map_err(|_| malformed(at, "rank exceeds u32::MAX"))
}

pub(super) fn enc_site(e: &mut Encoder, s: &InsertSite) {
    e.uv(s.file).uv(s.at);
    enc_enum(e, s.side);
    e.uv(u64::from(s.rank));
}

pub(super) fn dec_site(d: &mut Decoder<'_>) -> Result<InsertSite> {
    let file = d.uv()?;
    let at = d.uv()?;
    let side = dec_enum(d)?;
    let rank = dec_rank(d)?;
    Ok(InsertSite { file, at, side, rank })
}

pub(super) fn enc_group_member(e: &mut Encoder, m: GroupMember) {
    match m {
        GroupMember::Replace(i) => {
            e.uv(0).uv(i);
        }
        GroupMember::Insert(i) => {
            e.uv(1).uv(i);
        }
    }
}

pub(super) fn dec_group_member(d: &mut Decoder<'_>) -> Result<GroupMember> {
    let at = d.offset();
    match d.uv()? {
        0 => Ok(GroupMember::Replace(d.uv()?)),
        1 => Ok(GroupMember::Insert(d.uv()?)),
        _ => Err(malformed(at, "unlisted GroupMember value")),
    }
}

pub(super) fn encode(e: &mut Encoder, x: &Edits) {
    e.count(x.insertions.len());
    for c in &x.insertions {
        e.uv(c.file).uv(c.at);
        enc_enum(e, c.side);
        e.uv(u64::from(c.rank));
        enc_enum(e, c.stance);
        enc_opt(e, c.token.as_ref(), enc_token);
        e.count(c.pieces.len());
        for p in &c.pieces {
            enc_piece(e, p);
        }
        e.count(c.subjects.len());
        for k in &c.subjects {
            e.digest(k);
        }
        enc_enum(e, c.reason);
        e.uv(c.tiers);
        enc_macro(e, c.macro_site.as_ref());
        e.uv(c.votes).count(c.notes.len());
        for n in &c.notes {
            e.bytes(n);
        }
    }
    e.count(x.insert_groups.len());
    for g in &x.insert_groups {
        e.count(g.len());
        for &m in g {
            enc_group_member(e, m);
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Offsets {
    pub(super) section: usize,
    claim: Vec<ClaimOffsets>,
    group: Vec<usize>,
}

#[derive(Debug, Default)]
struct ClaimOffsets {
    start: usize,
    token: usize,
    pieces: usize,
    piece: Vec<usize>,
    reason: usize,
    subjects: usize,
    notes: usize,
    tiers: usize,
    votes: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        let c = |i: usize| &self.claim[i];
        match l {
            Loc::Section => self.section,
            Loc::Claim(i) => c(i).start,
            Loc::Token(i) => c(i).token,
            Loc::Pieces(i) => c(i).pieces,
            Loc::Piece(i, j) => c(i).piece[j],
            Loc::Reason(i) => c(i).reason,
            Loc::Subjects(i) => c(i).subjects,
            Loc::Notes(i) => c(i).notes,
            Loc::Tiers(i) => c(i).tiers,
            Loc::Votes(i) => c(i).votes,
            Loc::Group(i) => self.group[i],
        }
    }
}

pub(super) fn decode(
    d: &mut Decoder<'_>,
) -> Result<(Vec<InsertClaim>, Vec<Vec<GroupMember>>, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let claims = dec_list(d, None, |d| {
        let mut co = ClaimOffsets { start: d.offset(), ..ClaimOffsets::default() };
        let file = d.uv()?;
        let at = d.uv()?;
        let side = dec_enum(d)?;
        let rank = dec_rank(d)?;
        let stance = dec_enum(d)?;
        co.token = d.offset();
        let token = dec_opt(d, dec_token)?;
        co.pieces = d.offset();
        let pieces = dec_list(d, Some(&mut co.piece), dec_piece)?;
        co.subjects = d.offset();
        let subjects = dec_list(d, None, Decoder::digest)?;
        co.reason = d.offset();
        let reason = dec_enum(d)?;
        co.tiers = d.offset();
        let tiers = d.uv()?;
        let macro_site = dec_macro(d)?;
        co.votes = d.offset();
        let votes = d.uv()?;
        co.notes = d.offset();
        let notes = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        o.claim.push(co);
        Ok(InsertClaim {
            file,
            at,
            side,
            rank,
            stance,
            token,
            pieces,
            subjects,
            reason,
            tiers,
            macro_site,
            votes,
            notes,
        })
    })?;
    let groups = dec_list(d, Some(&mut o.group), |d| dec_list(d, None, dec_group_member))?;
    Ok((claims, groups, o))
}

// ---------------------------------------------------------------------------
// JSON

const FIELDS: [&str; 2] = ["claims", "groups"];
const TOKEN: [&str; 2] = ["lo", "hi"];
const SITE: [&str; 4] = ["file", "at", "side", "rank"];
const CLAIM: [&str; 13] = [
    "file", "at", "side", "rank", "stance", "token", "pieces", "subjects", "reason", "tiers",
    "macro", "votes", "notes",
];

pub(super) fn json_token(t: &TokenRange) -> Value {
    record(TOKEN, [json_uv(t.lo), json_uv(t.hi)])
}

pub(super) fn read_token(v: &Value, at: &At<'_>) -> JResult<TokenRange> {
    let [lo, hi] = read_record(v, at, TOKEN)?;
    Ok(TokenRange { lo: read_uv(lo, &at.key("lo"))?, hi: read_uv(hi, &at.key("hi"))? })
}

pub(super) fn read_rank(v: &Value, at: &At<'_>) -> JResult<u32> {
    let n = read_uv(v, at)?;
    u32::try_from(n).map_err(|_| at.error("rank exceeds u32::MAX"))
}

pub(super) fn json_site(s: &InsertSite) -> Value {
    record(SITE, [json_uv(s.file), json_uv(s.at), json_enum(s.side), json_uv(u64::from(s.rank))])
}

pub(super) fn read_site(v: &Value, at: &At<'_>) -> JResult<InsertSite> {
    let [file, offset, side, rank] = read_record(v, at, SITE)?;
    Ok(InsertSite {
        file: read_uv(file, &at.key("file"))?,
        at: read_uv(offset, &at.key("at"))?,
        side: read_enum(side, &at.key("side"))?,
        rank: read_rank(rank, &at.key("rank"))?,
    })
}

pub(super) fn json_group_member(m: &GroupMember) -> Value {
    match *m {
        GroupMember::Replace(i) => object(vec![("replace", json_uv(i))]),
        GroupMember::Insert(i) => object(vec![("insert", json_uv(i))]),
    }
}

const MEMBER_EXPECTED: &str = "a GroupMember is an object with one member, replace or insert";

pub(super) fn read_group_member(v: &Value, at: &At<'_>) -> JResult<GroupMember> {
    let Some([(form, value)]) = v.as_object() else {
        return Err(at.error(MEMBER_EXPECTED));
    };
    let here = at.key(form);
    match form.as_str() {
        "replace" => Ok(GroupMember::Replace(read_uv(value, &here)?)),
        "insert" => Ok(GroupMember::Insert(read_uv(value, &here)?)),
        _ => Err(here.error(MEMBER_EXPECTED)),
    }
}

pub(super) fn render(x: &Edits) -> Value {
    let claims = x
        .insertions
        .iter()
        .map(|c| {
            record(
                CLAIM,
                [
                    json_uv(c.file),
                    json_uv(c.at),
                    json_enum(c.side),
                    json_uv(u64::from(c.rank)),
                    json_enum(c.stance),
                    json_opt(c.token.as_ref(), json_token),
                    Value::Array(c.pieces.iter().map(json_piece).collect()),
                    json_digests(&c.subjects),
                    json_enum(c.reason),
                    json_uv(c.tiers),
                    json_macro(c.macro_site.as_ref()),
                    json_uv(c.votes),
                    Value::Array(c.notes.iter().map(|n| json_bytes(n)).collect()),
                ],
            )
        })
        .collect();
    let groups = x
        .insert_groups
        .iter()
        .map(|g| Value::Array(g.iter().map(json_group_member).collect()))
        .collect();
    record(FIELDS, [Value::Array(claims), Value::Array(groups)])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<(Vec<InsertClaim>, Vec<Vec<GroupMember>>)> {
    let [claims, groups] = read_record(v, at, FIELDS)?;
    let claims = read_list(claims, &at.key("claims"), |v, at| {
        let [
            file,
            offset,
            side,
            rank,
            stance,
            token,
            pieces,
            subjects,
            reason,
            tiers,
            macro_site,
            votes,
            notes,
        ] = read_record(v, at, CLAIM)?;
        Ok(InsertClaim {
            file: read_uv(file, &at.key("file"))?,
            at: read_uv(offset, &at.key("at"))?,
            side: read_enum(side, &at.key("side"))?,
            rank: read_rank(rank, &at.key("rank"))?,
            stance: read_enum(stance, &at.key("stance"))?,
            token: read_opt(token, &at.key("token"), read_token)?,
            pieces: read_list(pieces, &at.key("pieces"), read_piece)?,
            subjects: read_list(subjects, &at.key("subjects"), read_digest)?,
            reason: read_enum(reason, &at.key("reason"))?,
            tiers: read_uv(tiers, &at.key("tiers"))?,
            macro_site: read_macro(macro_site, &at.key("macro"))?,
            votes: read_uv(votes, &at.key("votes"))?,
            notes: read_list(notes, &at.key("notes"), read_bytes)?,
        })
    })?;
    let groups = read_list(groups, &at.key("groups"), |v, at| read_list(v, at, read_group_member))?;
    Ok((claims, groups))
}
