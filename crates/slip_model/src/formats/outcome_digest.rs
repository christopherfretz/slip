//! Section 59 (`outcome_digest`) of a verify shard (`spec/model.md` §8.16;
//! WP-953): the front end's comparison of what the unit resolved to in the
//! source and in the image.
//!
//! Present only when `phase == Verify` and the run asked for it.

use crate::json::Value;
use crate::outcome_digest::{
    Components, LISTED_MAX, OutcomeDigest, OutcomeRow, RowCounts, RowKind, RowVerdict, UnitVerdict,
};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_enum,
    json_opt, json_uv, malformed, object, read_bool, read_bytes, read_enum, read_list, read_opt,
    read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 59 (`spec/model.md` §8).
pub(super) const ID: u64 = 59;

impl Enumeration for UnitVerdict {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (UnitVerdict::Equal, 0, "equal"),
        (UnitVerdict::EqualInCore, 1, "equal_in_core"),
        (UnitVerdict::Different, 2, "different"),
        (UnitVerdict::Unknown, 3, "unknown"),
    ];
    const UNLISTED: &'static str = "unlisted UnitVerdict value";
    const EXPECTED: &'static str =
        "expected one of \"equal\", \"equal_in_core\", \"different\", \"unknown\"";
}

impl Enumeration for RowVerdict {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (RowVerdict::Equal, 0, "equal"),
        (RowVerdict::EqualInCore, 1, "equal_in_core"),
        (RowVerdict::Different, 2, "different"),
        (RowVerdict::Unknown, 3, "unknown"),
        (RowVerdict::Added, 4, "added"),
        (RowVerdict::Removed, 5, "removed"),
    ];
    const UNLISTED: &'static str = "unlisted RowVerdict value";
    const EXPECTED: &'static str = "expected one of \"equal\", \"equal_in_core\", \"different\", \
         \"unknown\", \"added\", \"removed\"";
}

impl Enumeration for RowKind {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (RowKind::Function, 1, "function"),
        (RowKind::Variable, 2, "variable"),
        (RowKind::MemberInitializer, 3, "member-initializer"),
        (RowKind::Class, 4, "class"),
        (RowKind::Enumeration, 5, "enumeration"),
        (RowKind::Declared, 6, "declared"),
    ];
    const UNLISTED: &'static str = "unlisted RowKind value";
    const EXPECTED: &'static str = "expected one of \"function\", \"variable\", \
         \"member-initializer\", \"class\", \"enumeration\", \"declared\"";
}

impl RowVerdict {
    /// Its name in the JSON of a run.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

impl RowKind {
    /// The front end's name of it.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

/// Where a section 59 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Reason(usize),
    Row(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.outcome_digest";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Reason(i) => format!("{S}.reasons[{i}]"),
            Loc::Row(i) => format!("{S}.rows[{i}]"),
        }
    }
}

/// Section 59's invariants (`spec/model.md` §8.16), with the phase and the
/// status of the shard.
pub(super) fn violation(
    x: &OutcomeDigest,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if let Some(what) = section_violation(x, phase, status) {
        return Some((Loc::Section, what));
    }
    for (i, (why, n)) in x.reasons.iter().enumerate() {
        let what = if why.is_empty() || why.len() > MESSAGE_MAX {
            "a reason of an outcome digest is empty or longer than 4096 bytes"
        } else if *n == 0 {
            "a reason of an outcome digest has no row"
        } else if i > 0 && x.reasons[i - 1].0 >= *why {
            "the reasons of an outcome digest are not strictly ascending"
        } else {
            continue;
        };
        return Some((Loc::Reason(i), what));
    }
    x.rows.iter().enumerate().find_map(|(i, r)| Some((Loc::Row(i), row_violation(r)?)))
}

fn section_violation(x: &OutcomeDigest, phase: Phase, status: Status) -> Option<&'static str> {
    if phase != Phase::Verify {
        return Some("an outcome_digest section in a shard whose phase is not verify");
    }
    if status == Status::Failed {
        return Some("an outcome_digest section in a shard whose status is failed");
    }
    if status != Status::Ok && x.unit != UnitVerdict::Unknown {
        return Some("an outcome digest is known in a shard whose status is not ok");
    }
    if x.reason.len() > MESSAGE_MAX {
        return Some("the reason of an outcome digest is longer than 4096 bytes");
    }
    let Some(unequal) = x.live.unequal() else {
        return Some("the counts of an outcome digest do not fit");
    };
    // An `equal` accepts a reader, so nothing beside it may say otherwise.
    let holds = match x.unit {
        UnitVerdict::Equal => unequal == 0 && x.reason.is_empty(),
        UnitVerdict::EqualInCore => unequal == x.live.equal_in_core,
        UnitVerdict::Different => true,
        UnitVerdict::Unknown => x.live.different == 0 && x.live.added == 0 && x.live.removed == 0,
    };
    if !holds {
        return Some("the verdict of an outcome digest is not that of its rows");
    }
    let known = x.reasons.iter().try_fold(0u64, |all, (_, n)| all.checked_add(*n));
    if known != Some(x.live.unknown) {
        return Some("the reasons of an outcome digest are not those of its unknown rows");
    }
    let listed = usize::try_from(unequal).unwrap_or(usize::MAX).min(LISTED_MAX);
    (x.rows.len() != listed && !x.lists_all())
        .then_some("an outcome digest does not list its first 50 rows")
}

fn row_violation(r: &OutcomeRow) -> Option<&'static str> {
    if r.name.len() > MESSAGE_MAX || r.reason.len() > MESSAGE_MAX {
        Some("a text of an outcome row is longer than 4096 bytes")
    } else if r.verdict == RowVerdict::Equal {
        Some("a listed outcome row is equal")
    } else if r.components.any() != (r.verdict == RowVerdict::EqualInCore) {
        Some("an outcome row has components exactly if it is equal in core")
    } else if r.reason.is_empty() == (r.verdict == RowVerdict::Unknown) {
        Some("an outcome row has a reason exactly if it is unknown")
    } else {
        None
    }
}

pub(super) fn encode(e: &mut Encoder, x: &OutcomeDigest) {
    enc_enum(e, x.unit);
    e.str(&x.reason);
    for counts in [&x.live, &x.not_live] {
        for n in fields(counts) {
            e.uv(n);
        }
    }
    e.count(x.reasons.len());
    for (why, n) in &x.reasons {
        e.str(why).uv(*n);
    }
    e.count(x.rows.len());
    for r in &x.rows {
        enc_enum(e, r.kind);
        enc_enum(e, r.verdict);
        let Components { position, name_text, spelled_text } = r.components;
        e.bool(position).bool(name_text).bool(spelled_text);
        e.str(&r.reason).str(&r.name).bytes(&r.file).uv(r.offset);
        e.bool(r.key.is_some());
        if let Some(key) = r.key {
            e.uv(high(key)).uv(low(key));
        }
    }
}

fn fields(c: &RowCounts) -> [u64; 6] {
    let RowCounts { equal, equal_in_core, different, unknown, added, removed } = *c;
    [equal, equal_in_core, different, unknown, added, removed]
}

fn counts([equal, equal_in_core, different, unknown, added, removed]: [u64; 6]) -> RowCounts {
    RowCounts { equal, equal_in_core, different, unknown, added, removed }
}

#[allow(clippy::cast_possible_truncation, reason = "the half that is asked for")]
fn low(key: u128) -> u64 {
    key as u64
}

fn high(key: u128) -> u64 {
    low(key >> 64)
}

/// File offsets of what a section 59 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    reasons: Vec<usize>,
    rows: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Reason(i) => self.reasons[i],
            Loc::Row(i) => self.rows[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(OutcomeDigest, Offsets)> {
    let mut at = Offsets { section: d.offset(), ..Offsets::default() };
    let x = OutcomeDigest {
        unit: dec_enum(d)?,
        reason: d.str()?.to_owned(),
        live: decode_counts(d)?,
        not_live: decode_counts(d)?,
        reasons: dec_list(d, Some(&mut at.reasons), |d| Ok((d.str()?.to_owned(), d.uv()?)))?,
        rows: dec_list(d, Some(&mut at.rows), |d| {
            Ok(OutcomeRow {
                kind: dec_enum(d)?,
                verdict: dec_enum(d)?,
                components: Components {
                    position: decode_bool(d)?,
                    name_text: decode_bool(d)?,
                    spelled_text: decode_bool(d)?,
                },
                reason: d.str()?.to_owned(),
                name: d.str()?.to_owned(),
                file: d.bytes()?.to_vec(),
                offset: d.uv()?,
                key: dec_opt(d, |d| Ok((u128::from(d.uv()?) << 64) | u128::from(d.uv()?)))?,
            })
        })?,
    };
    Ok((x, at))
}

fn decode_counts(d: &mut Decoder<'_>) -> Result<RowCounts> {
    Ok(counts([d.uv()?, d.uv()?, d.uv()?, d.uv()?, d.uv()?, d.uv()?]))
}

fn decode_bool(d: &mut Decoder<'_>) -> Result<bool> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(malformed(at, "bool is not 0 or 1")),
    }
}

pub(super) fn render(x: &OutcomeDigest) -> Value {
    let why = |(why, n): &(String, u64)| {
        object(vec![("reason", Value::Str(why.clone())), ("rows", json_uv(*n))])
    };
    object(vec![
        ("unit", json_enum(x.unit)),
        ("reason", Value::Str(x.reason.clone())),
        ("live", render_counts(&x.live)),
        ("not_live", render_counts(&x.not_live)),
        ("reasons", Value::Array(x.reasons.iter().map(why).collect())),
        ("rows", Value::Array(x.rows.iter().map(render_row).collect())),
    ])
}

fn render_counts(c: &RowCounts) -> Value {
    object(RowVerdict::TABLE.iter().zip(fields(c)).map(|(v, n)| (v.2, json_uv(n))).collect())
}

fn render_row(r: &OutcomeRow) -> Value {
    object(vec![
        ("kind", json_enum(r.kind)),
        ("verdict", json_enum(r.verdict)),
        ("position", Value::Bool(r.components.position)),
        ("name_text", Value::Bool(r.components.name_text)),
        ("spelled_text", Value::Bool(r.components.spelled_text)),
        ("reason", Value::Str(r.reason.clone())),
        ("name", Value::Str(r.name.clone())),
        ("file", json_bytes(&r.file)),
        ("offset", json_uv(r.offset)),
        ("key", json_opt(r.key.as_ref(), |key| Value::Str(format!("{key:032x}")))),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<OutcomeDigest> {
    let [unit, reason, live, not_live, reasons, rows] =
        read_record(v, at, ["unit", "reason", "live", "not_live", "reasons", "rows"])?;
    Ok(OutcomeDigest {
        unit: read_enum(unit, &at.key("unit"))?,
        reason: read_str(reason, &at.key("reason"))?.to_owned(),
        live: read_counts(live, &at.key("live"))?,
        not_live: read_counts(not_live, &at.key("not_live"))?,
        reasons: read_list(reasons, &at.key("reasons"), |v, at| {
            let [why, n] = read_record(v, at, ["reason", "rows"])?;
            Ok((read_str(why, &at.key("reason"))?.to_owned(), read_uv(n, &at.key("rows"))?))
        })?,
        rows: read_list(rows, &at.key("rows"), read_row)?,
    })
}

fn read_counts(v: &Value, at: &At<'_>) -> JResult<RowCounts> {
    let names: [&'static str; 6] = std::array::from_fn(|i| RowVerdict::TABLE[i].2);
    let read = read_record(v, at, names)?;
    let mut out = [0; 6];
    for ((n, v), name) in out.iter_mut().zip(read).zip(names) {
        *n = read_uv(v, &at.key(name))?;
    }
    Ok(counts(out))
}

fn read_row(v: &Value, at: &At<'_>) -> JResult<OutcomeRow> {
    let names = [
        "kind",
        "verdict",
        "position",
        "name_text",
        "spelled_text",
        "reason",
        "name",
        "file",
        "offset",
        "key",
    ];
    let [kind, verdict, position, name_text, spelled_text, reason, name, file, offset, key] =
        read_record(v, at, names)?;
    Ok(OutcomeRow {
        kind: read_enum(kind, &at.key("kind"))?,
        verdict: read_enum(verdict, &at.key("verdict"))?,
        components: Components {
            position: read_bool(position, &at.key("position"))?,
            name_text: read_bool(name_text, &at.key("name_text"))?,
            spelled_text: read_bool(spelled_text, &at.key("spelled_text"))?,
        },
        reason: read_str(reason, &at.key("reason"))?.to_owned(),
        name: read_str(name, &at.key("name"))?.to_owned(),
        file: read_bytes(file, &at.key("file"))?,
        offset: read_uv(offset, &at.key("offset"))?,
        key: read_opt(key, &at.key("key"), read_key)?,
    })
}

/// 32 lower-case hexadecimal digits.
fn read_key(v: &Value, at: &At<'_>) -> JResult<u128> {
    let text = read_str(v, at)?;
    let digits = text.len() == 32 && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
    digits
        .then(|| u128::from_str_radix(text, 16).ok())
        .flatten()
        .ok_or_else(|| at.error("not a row key: expected 32 lower-case hexadecimal digits"))
}
