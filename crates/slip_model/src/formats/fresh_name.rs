//! Section 71 (`fresh_name`, ignorable) of a verify shard
//! (`spec/landed/verify/WP-948.md`).
//!
//! ```text
//! FreshName := keys: uv, beside: uv             beside 0 when keys is 0
//!              was: str, now: str               two names, not empty, not equal
//!              n1, n2, n3, records, others: Condition
//!                                               others holds when keys is not 0
//!              skipped_group: uv, unexpanded_body: uv, dropped_argument: uv
//!              stringized: uv, pasted: uv, feature_test: uv
//! Condition := state: uv                        0 holds, 1 fails, 2 unknown
//!              why: str, name: str              why empty exactly when it holds
//!              file: bytes, line: uv, column: uv
//!                                               line and column 0 exactly when file is empty
//! ```
//!
//! Present only beside a `mismatch` verdict. A reader that predates it skips
//! it and refuses the observer as before: the section can only release.

use crate::fresh_name::{FreshCondition, FreshName, FreshState};
use crate::json::Value;
use crate::verdict::{Verdict, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_bytes, json_uv, malformed, object, read_bytes, read_record,
    read_str, read_uv,
};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 71;

/// The path of the section.
pub(super) const PATH: &str = "sections.fresh_name";

/// Section 72 (`fresh_names`, ignorable; `spec/landed/edits/WP-1005.md` §4):
/// a list, not empty, of sections 71, one for each rename of a batch that
/// has an edit or a fact in the reader, by the new name, no two equal in it.
/// `keys`, `beside` and `others` are the same in all of them.
pub(super) const BATCH_ID: u64 = 72;

/// The path of section 72.
pub(super) const BATCH_PATH: &str = "sections.fresh_names";

/// What is wrong with section 72, if anything is.
pub(super) fn batch_violation(
    list: &[FreshName],
    phase: Phase,
    status: Status,
    verdict: Option<&Verdict>,
) -> Option<&'static str> {
    if list.is_empty() {
        return Some("a fresh_names section is empty");
    }
    let findings = |f: &FreshName| (f.keys, f.beside, f.others.clone());
    if list.windows(2).any(|w| w[0].now >= w[1].now || findings(&w[0]) != findings(&w[1])) {
        return Some("fresh_names is not strictly ascending by the new name, or of other keys");
    }
    list.iter().find_map(|f| violation(f, phase, status, verdict))
}

pub(super) fn encode_batch(e: &mut Encoder, list: &[FreshName]) {
    e.count(list.len());
    for f in list {
        encode(e, f);
    }
}

/// Section 72 and the offset it starts at.
pub(super) fn decode_batch(d: &mut Decoder<'_>) -> Result<(Vec<FreshName>, usize)> {
    let start = d.offset();
    Ok((dec_list(d, None, |d| Ok(decode(d)?.0))?, start))
}

/// What is wrong with the section, if anything is.
pub(super) fn violation(
    f: &FreshName,
    phase: Phase,
    status: Status,
    verdict: Option<&Verdict>,
) -> Option<&'static str> {
    if phase != Phase::Verify {
        return Some("a fresh_name section in a shard whose phase is not verify");
    }
    if status != Status::Ok {
        return Some("a fresh_name section in a shard whose status is not ok");
    }
    if verdict.is_none_or(|v| v.kind != VerdictKind::Mismatch) {
        return Some("a fresh_name section without a mismatch verdict");
    }
    f.fault()
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, f: &FreshName) {
    e.uv(f.keys);
    e.uv(f.beside);
    e.str(&f.was);
    e.str(&f.now);
    for (_, c) in f.conditions() {
        e.uv(c.state.code());
        e.str(&c.why);
        e.str(&c.name);
        e.bytes(&c.file);
        e.uv(c.line);
        e.uv(c.column);
    }
    e.uv(f.skipped_group);
    e.uv(f.unexpanded_body);
    e.uv(f.dropped_argument);
    e.uv(f.stringized);
    e.uv(f.pasted);
    e.uv(f.feature_test);
}

/// The section and the offset it starts at.
pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(FreshName, usize)> {
    let start = d.offset();
    let (keys, beside) = (d.uv()?, d.uv()?);
    let was = d.str()?.to_owned();
    let now = d.str()?.to_owned();
    let mut condition = || -> Result<FreshCondition> {
        let at = d.offset();
        let code = d.uv()?;
        let state = FreshState::ALL
            .into_iter()
            .find(|s| s.code() == code)
            .ok_or_else(|| malformed(at, "unlisted state of a condition"))?;
        Ok(FreshCondition {
            state,
            why: d.str()?.to_owned(),
            name: d.str()?.to_owned(),
            file: d.bytes()?.to_vec(),
            line: d.uv()?,
            column: d.uv()?,
        })
    };
    let (n1, n2, n3, records) = (condition()?, condition()?, condition()?, condition()?);
    let others = condition()?;
    let (skipped_group, unexpanded_body, dropped_argument) = (d.uv()?, d.uv()?, d.uv()?);
    let (stringized, pasted, feature_test) = (d.uv()?, d.uv()?, d.uv()?);
    let f = FreshName {
        keys,
        beside,
        was,
        now,
        n1,
        n2,
        n3,
        records,
        others,
        skipped_group,
        unexpanded_body,
        dropped_argument,
        stringized,
        pasted,
        feature_test,
    };
    Ok((f, start))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(f: &FreshName) -> Value {
    let mut fields = vec![
        ("keys", json_uv(f.keys)),
        ("beside", json_uv(f.beside)),
        ("was", Value::Str(f.was.clone())),
        ("now", Value::Str(f.now.clone())),
    ];
    for (word, c) in f.conditions() {
        let condition = object(vec![
            ("state", Value::Str(c.state.name().to_owned())),
            ("why", Value::Str(c.why.clone())),
            ("name", Value::Str(c.name.clone())),
            ("file", json_bytes(&c.file)),
            ("line", json_uv(c.line)),
            ("column", json_uv(c.column)),
        ]);
        fields.push((word, condition));
    }
    fields.push(("skipped_group", json_uv(f.skipped_group)));
    fields.push(("unexpanded_body", json_uv(f.unexpanded_body)));
    fields.push(("dropped_argument", json_uv(f.dropped_argument)));
    fields.push(("stringized", json_uv(f.stringized)));
    fields.push(("pasted", json_uv(f.pasted)));
    fields.push(("feature_test", json_uv(f.feature_test)));
    object(fields)
}

fn read_condition(v: &Value, at: &At<'_>) -> JResult<FreshCondition> {
    let [state, why, name, file, line, column] =
        read_record(v, at, ["state", "why", "name", "file", "line", "column"])?;
    let word = read_str(state, &at.key("state"))?;
    let state = FreshState::ALL
        .into_iter()
        .find(|s| s.name() == word)
        .ok_or_else(|| at.key("state").error("expected holds, fails or unknown"))?;
    Ok(FreshCondition {
        state,
        why: read_str(why, &at.key("why"))?.to_owned(),
        name: read_str(name, &at.key("name"))?.to_owned(),
        file: read_bytes(file, &at.key("file"))?,
        line: read_uv(line, &at.key("line"))?,
        column: read_uv(column, &at.key("column"))?,
    })
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<FreshName> {
    let [
        keys,
        beside,
        was,
        now,
        n1,
        n2,
        n3,
        records,
        others,
        skipped,
        body,
        dropped,
        stringized,
        pasted,
        feature_test,
    ] = read_record(
        v,
        at,
        [
            "keys",
            "beside",
            "was",
            "now",
            "n1",
            "n2",
            "n3",
            "records",
            "others",
            "skipped_group",
            "unexpanded_body",
            "dropped_argument",
            "stringized",
            "pasted",
            "feature_test",
        ],
    )?;
    Ok(FreshName {
        keys: read_uv(keys, &at.key("keys"))?,
        beside: read_uv(beside, &at.key("beside"))?,
        was: read_str(was, &at.key("was"))?.to_owned(),
        now: read_str(now, &at.key("now"))?.to_owned(),
        n1: read_condition(n1, &at.key("n1"))?,
        n2: read_condition(n2, &at.key("n2"))?,
        n3: read_condition(n3, &at.key("n3"))?,
        records: read_condition(records, &at.key("records"))?,
        others: read_condition(others, &at.key("others"))?,
        skipped_group: read_uv(skipped, &at.key("skipped_group"))?,
        unexpanded_body: read_uv(body, &at.key("unexpanded_body"))?,
        dropped_argument: read_uv(dropped, &at.key("dropped_argument"))?,
        stringized: read_uv(stringized, &at.key("stringized"))?,
        pasted: read_uv(pasted, &at.key("pasted"))?,
        feature_test: read_uv(feature_test, &at.key("feature_test"))?,
    })
}
