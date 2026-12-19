//! Section 66 (`causes`, ignorable) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5 "Causes" and "What was not waived", §7.1).
//!
//! ```text
//! Causes     := names:      list<str>         strictly ascending, each 1 to 4096 bytes, each named
//!                                             by some entry of `findings`
//!               findings:   list<Cause>       strictly ascending by `finding`
//!               not_waived: list<NotWaived>   strictly ascending by (rule, cause, kind)
//! Cause      := finding: uv, cause: uv        an `indeterminate` or `derived_indeterminate`
//!                                             finding of the verdict with a key; an index of `names`
//! NotWaived  := rule: str, cause: str, kind: str, keys: uv
//!                                             rule one of `inputs`, `r1` to `r5`; each string 1 to
//!                                             4096 bytes; keys not 0
//! ```
//!
//! Present only beside a `mismatch` verdict, and not empty; `not_waived`
//! only without `by_outcome` (49). Informational: no verdict and no state
//! reads it, so the id is ignorable (`>= FIRST_IGNORABLE`) and an older
//! reader skips it.

use crate::json::Value;
use crate::verdict::{Causes, FindingCause, FindingKind, NotWaived, Verdict, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Shard, Status};

use super::common::{
    JResult, Result, dec_list, json_uv, object, read_list, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 66;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Name(usize),
    Finding(usize),
    NotWaived(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.causes";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Name(i) => format!("{S}.names[{i}]"),
            Loc::Finding(i) => format!("{S}.findings[{i}]"),
            Loc::NotWaived(i) => format!("{S}.not_waived[{i}]"),
        }
    }
}

/// The first violation, in order: phase `verify`; status `ok`; a
/// `mismatch` verdict; not empty; `not_waived` empty beside `by_outcome`;
/// `names` strictly ascending, each 1 to 4096 bytes; `findings` strictly
/// ascending, each an indeterminate finding of the verdict with a key and
/// an index of `names`; every name named; `not_waived` strictly ascending,
/// each rule known, each string 1 to 4096 bytes, `keys` not 0.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let c = s.causes.as_ref()?;
    if s.phase != Phase::Verify {
        return Some((Loc::Section, "a causes section in a shard whose phase is not verify"));
    }
    if s.outcome.status != Status::Ok {
        return Some((Loc::Section, "a causes section in a shard whose status is not ok"));
    }
    let Some(v) = s.verdict.as_ref().filter(|v| v.kind == VerdictKind::Mismatch) else {
        return Some((Loc::Section, "a causes section without a mismatch verdict"));
    };
    if c.findings.is_empty() && c.not_waived.is_empty() {
        return Some((Loc::Section, "an empty causes section"));
    }
    if !c.not_waived.is_empty() && s.by_outcome.is_some() {
        return Some((Loc::Section, "not_waived beside a by_outcome section"));
    }
    for (i, n) in c.names.iter().enumerate() {
        if n.is_empty() || n.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "empty or longer than 4096 bytes"));
        }
        if i > 0 && c.names[i - 1] >= *n {
            return Some((Loc::Name(i), "names are not strictly ascending"));
        }
    }
    if let Some(l) = findings_violation(c, v) {
        return Some(l);
    }
    let mut named = vec![false; c.names.len()];
    for f in &c.findings {
        if let Some(n) = usize::try_from(f.cause).ok().and_then(|at| named.get_mut(at)) {
            *n = true;
        }
    }
    if let Some(i) = named.iter().position(|n| !n) {
        return Some((Loc::Name(i), "a name no finding names"));
    }
    for (i, n) in c.not_waived.iter().enumerate() {
        if !Causes::RULES.contains(&n.rule.as_str()) {
            return Some((Loc::NotWaived(i), "an unknown rule"));
        }
        if n.cause.is_empty() || n.kind.is_empty() {
            return Some((Loc::NotWaived(i), "an empty cause or kind"));
        }
        if n.cause.len() > MESSAGE_MAX || n.kind.len() > MESSAGE_MAX {
            return Some((Loc::NotWaived(i), "longer than 4096 bytes"));
        }
        if n.keys == 0 {
            return Some((Loc::NotWaived(i), "keys is 0"));
        }
        let p = (i > 0).then(|| &c.not_waived[i - 1]);
        if p.is_some_and(|p| (&p.rule, &p.cause, &p.kind) >= (&n.rule, &n.cause, &n.kind)) {
            return Some((
                Loc::NotWaived(i),
                "not_waived is not strictly ascending by (rule, cause, kind)",
            ));
        }
    }
    None
}

fn findings_violation(c: &Causes, v: &Verdict) -> Option<(Loc, &'static str)> {
    for (i, f) in c.findings.iter().enumerate() {
        if i > 0 && c.findings[i - 1].finding >= f.finding {
            return Some((Loc::Finding(i), "findings are not strictly ascending"));
        }
        let Some(listed) = usize::try_from(f.finding).ok().and_then(|at| v.findings.get(at)) else {
            return Some((Loc::Finding(i), "not a finding of the verdict"));
        };
        let indeterminate =
            matches!(listed.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate);
        if !indeterminate || listed.key.is_none() {
            return Some((Loc::Finding(i), "not an indeterminate finding with a key"));
        }
        if usize::try_from(f.cause).ok().is_none_or(|at| at >= c.names.len()) {
            return Some((Loc::Finding(i), "cause is not an index of names"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, c: &Causes) {
    e.count(c.names.len());
    for n in &c.names {
        e.str(n);
    }
    e.count(c.findings.len());
    for f in &c.findings {
        e.uv(f.finding).uv(f.cause);
    }
    e.count(c.not_waived.len());
    for n in &c.not_waived {
        e.str(&n.rule).str(&n.cause).str(&n.kind).uv(n.keys);
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    names: Vec<usize>,
    findings: Vec<usize>,
    not_waived: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Name(i) => self.names[i],
            Loc::Finding(i) => self.findings[i],
            Loc::NotWaived(i) => self.not_waived[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Causes, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let names = dec_list(d, Some(&mut o.names), |d| Ok(d.str()?.to_owned()))?;
    let findings = dec_list(d, Some(&mut o.findings), |d| {
        Ok(FindingCause { finding: d.uv()?, cause: d.uv()? })
    })?;
    let not_waived = dec_list(d, Some(&mut o.not_waived), |d| {
        Ok(NotWaived {
            rule: d.str()?.to_owned(),
            cause: d.str()?.to_owned(),
            kind: d.str()?.to_owned(),
            keys: d.uv()?,
        })
    })?;
    Ok((Causes { names, findings, not_waived }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(c: &Causes) -> Value {
    let names = c.names.iter().map(|n| Value::Str(n.clone())).collect();
    let findings = c
        .findings
        .iter()
        .map(|f| object(vec![("finding", json_uv(f.finding)), ("cause", json_uv(f.cause))]))
        .collect();
    let not_waived = c
        .not_waived
        .iter()
        .map(|n| {
            object(vec![
                ("rule", Value::Str(n.rule.clone())),
                ("cause", Value::Str(n.cause.clone())),
                ("kind", Value::Str(n.kind.clone())),
                ("keys", json_uv(n.keys)),
            ])
        })
        .collect();
    object(vec![
        ("names", Value::Array(names)),
        ("findings", Value::Array(findings)),
        ("not_waived", Value::Array(not_waived)),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Causes> {
    let [names, findings, not_waived] = read_record(v, at, ["names", "findings", "not_waived"])?;
    Ok(Causes {
        names: read_list(names, &at.key("names"), |v, at| Ok(read_str(v, at)?.to_owned()))?,
        findings: read_list(findings, &at.key("findings"), |v, at| {
            let [finding, cause] = read_record(v, at, ["finding", "cause"])?;
            Ok(FindingCause {
                finding: read_uv(finding, &at.key("finding"))?,
                cause: read_uv(cause, &at.key("cause"))?,
            })
        })?,
        not_waived: read_list(not_waived, &at.key("not_waived"), |v, at| {
            let [rule, cause, kind, keys] = read_record(v, at, ["rule", "cause", "kind", "keys"])?;
            Ok(NotWaived {
                rule: read_str(rule, &at.key("rule"))?.to_owned(),
                cause: read_str(cause, &at.key("cause"))?.to_owned(),
                kind: read_str(kind, &at.key("kind"))?.to_owned(),
                keys: read_uv(keys, &at.key("keys"))?,
            })
        })?,
    })
}
