//! Section 53 (`start_up`) of a shard (`spec/landed/model/WP-674.md`).
//!
//! ```text
//! StartUp  := version: uv, then by it:
//!             1: answer: u8   0 list | 1 no answer
//!                0: starts: list<StartVar>, locals: list<StartVar>, why: opt<Unproven>
//!                1: reason: str                    1 to 4096 bytes
//!             another: the payload as it is
//! StartVar := key: opt<digest>, mapped: opt<digest>, name: str,
//!             instantiated: bool, init: uv         0 constant | 1 early | 2 runs
//! Unproven := why: uv, findings: uv                why 0 order_sensitive |
//!             1 one_image_only | 2 no_longer_constant; findings not 0
//! ```
//!
//! A critical section (id below 64): a reader that predates it refuses the
//! shard, so no older reader can take a unit as verified whose start-up is
//! not proven.

use crate::json::Value;
use crate::start_up::{StartInit, StartUp, StartVar, StartWhy, Starts, Unproven};
use crate::verdict::{FindingKind, Verdict, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest,
    json_enum, json_opt, json_uv, malformed, object, read_bool, read_bytes, read_digest, read_enum,
    read_list, read_opt, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 53;

impl Enumeration for StartInit {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (StartInit::Constant, 0, "constant"),
        (StartInit::Early, 1, "early"),
        (StartInit::Runs, 2, "runs"),
    ];
    const UNLISTED: &'static str = "unlisted StartInit value";
    const EXPECTED: &'static str = "expected one of \"constant\", \"early\", \"runs\"";
}

impl Enumeration for StartWhy {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (StartWhy::OrderSensitive, 0, "order_sensitive"),
        (StartWhy::OneImageOnly, 1, "one_image_only"),
        (StartWhy::NoLongerConstant, 2, "no_longer_constant"),
    ];
    const UNLISTED: &'static str = "unlisted StartWhy value";
    const EXPECTED: &'static str = "expected one of \"order_sensitive\", \"one_image_only\", \
         \"no_longer_constant\"";
}

impl StartWhy {
    /// Its name in the report, as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

/// Which list of [`Starts`].
#[derive(Clone, Copy, Debug)]
pub(super) enum Of {
    Starts,
    Locals,
}

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Version,
    Reason,
    Var(Of, usize),
    Why,
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.start_up";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Version => format!("{S}.version"),
            Loc::Reason => format!("{S}.reason"),
            Loc::Var(Of::Starts, i) => format!("{S}.starts[{i}]"),
            Loc::Var(Of::Locals, i) => format!("{S}.locals[{i}]"),
            Loc::Why => format!("{S}.why"),
        }
    }
}

fn listed(verdict: Option<&Verdict>) -> u64 {
    verdict
        .map_or(0, |v| v.findings.iter().filter(|f| f.kind == FindingKind::StartUp).count() as u64)
}

/// The first `start_up` finding `verdict` lists although `s` gives no reason
/// for one.
pub(super) fn unexplained(s: Option<&StartUp>, verdict: Option<&Verdict>) -> Option<usize> {
    if s.is_some_and(|s| s.findings() != 0) {
        return None;
    }
    verdict?.findings.iter().position(|f| f.kind == FindingKind::StartUp)
}

/// The first violation, in order: status `ok`; another version is not this
/// build's; `reason` 1 to 4096 bytes; each list: names at most 4096 bytes,
/// `mapped` in no map shard and in a verify shard exactly with `key`,
/// ascending; `why` only in a verify shard, with a `mismatch` verdict whose
/// `total` counts its findings, which are not 0 and at least those listed.
pub(super) fn violation(
    s: &StartUp,
    phase: Phase,
    status: Status,
    verdict: Option<&Verdict>,
) -> Option<(Loc, &'static str)> {
    if status != Status::Ok {
        return Some((Loc::Section, "a start_up section in a shard whose status is not ok"));
    }
    let list = match s {
        StartUp::Other { version, .. } => {
            return (*version == StartUp::VERSION)
                .then_some((Loc::Version, "a payload not read is of this build's version"));
        }
        StartUp::NoAnswer(reason) => {
            if reason.is_empty() {
                return Some((Loc::Reason, "no answer and no reason"));
            }
            return (reason.len() > MESSAGE_MAX).then_some((Loc::Reason, "longer than 4096 bytes"));
        }
        StartUp::List(list) => list,
    };
    for (of, vars) in [(Of::Starts, &list.starts), (Of::Locals, &list.locals)] {
        for (i, v) in vars.iter().enumerate() {
            if v.name.len() > MESSAGE_MAX {
                return Some((Loc::Var(of, i), "longer than 4096 bytes"));
            }
            if phase == Phase::Map && v.mapped.is_some() {
                return Some((Loc::Var(of, i), "a key under rules in a map shard"));
            }
            if phase == Phase::Verify && v.mapped.is_some() != v.key.is_some() {
                return Some((Loc::Var(of, i), "one key without the other"));
            }
            if i > 0 && vars[i - 1] > *v {
                return Some((Loc::Var(of, i), "variables are not ascending"));
            }
        }
    }
    let why = list.why?;
    if phase != Phase::Verify {
        return Some((Loc::Why, "why in a shard whose phase is not verify"));
    }
    if why.findings == 0 {
        return Some((Loc::Why, "why without a finding"));
    }
    match verdict {
        Some(v) if v.kind == VerdictKind::Mismatch && v.total >= why.findings => {}
        _ => return Some((Loc::Why, "findings that the verdict's total does not count")),
    }
    (why.findings < listed(verdict))
        .then_some((Loc::Why, "the verdict lists more start_up findings"))
}

// ---------------------------------------------------------------------------
// Binary

fn enc_vars(e: &mut Encoder, vars: &[StartVar]) {
    e.count(vars.len());
    for v in vars {
        for key in [&v.key, &v.mapped] {
            match key {
                None => e.u8(0),
                Some(k) => e.u8(1).digest(k),
            };
        }
        e.str(&v.name).bool(v.instantiated);
        enc_enum(e, v.init);
    }
}

pub(super) fn encode(e: &mut Encoder, s: &StartUp) {
    match s {
        StartUp::Other { version, payload } => {
            e.uv(*version);
            e.raw(payload);
        }
        StartUp::NoAnswer(reason) => {
            e.uv(StartUp::VERSION).u8(1).str(reason);
        }
        StartUp::List(list) => {
            e.uv(StartUp::VERSION).u8(0);
            enc_vars(e, &list.starts);
            enc_vars(e, &list.locals);
            match list.why {
                None => {
                    e.u8(0);
                }
                Some(u) => {
                    e.u8(1);
                    enc_enum(e, u.why);
                    e.uv(u.findings);
                }
            }
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    reason: usize,
    starts: Vec<usize>,
    locals: Vec<usize>,
    why: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section | Loc::Version => self.section,
            Loc::Reason => self.reason,
            Loc::Var(Of::Starts, i) => self.starts[i],
            Loc::Var(Of::Locals, i) => self.locals[i],
            Loc::Why => self.why,
        }
    }
}

fn dec_vars(d: &mut Decoder<'_>, offsets: &mut Vec<usize>) -> Result<Vec<StartVar>> {
    dec_list(d, Some(offsets), |d| {
        Ok(StartVar {
            key: dec_opt(d, Decoder::digest)?,
            mapped: dec_opt(d, Decoder::digest)?,
            name: d.str()?.to_owned(),
            instantiated: d.bool()?,
            init: dec_enum(d)?,
        })
    })
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(StartUp, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let version = d.uv()?;
    if version != StartUp::VERSION {
        let mut payload = Vec::with_capacity(d.remaining());
        while d.remaining() != 0 {
            payload.push(d.u8()?);
        }
        return Ok((StartUp::Other { version, payload }, o));
    }
    let at = d.offset();
    let s = match d.u8()? {
        0 => StartUp::List(Starts {
            starts: dec_vars(d, &mut o.starts)?,
            locals: dec_vars(d, &mut o.locals)?,
            why: {
                o.why = d.offset();
                dec_opt(d, |d| Ok(Unproven { why: dec_enum(d)?, findings: d.uv()? }))?
            },
        }),
        1 => {
            o.reason = d.offset();
            StartUp::NoAnswer(d.str()?.to_owned())
        }
        _ => return Err(malformed(at, "answer is not 0 or 1")),
    };
    Ok((s, o))
}

// ---------------------------------------------------------------------------
// JSON

fn json_vars(vars: &[StartVar]) -> Value {
    let row = |v: &StartVar| {
        object(vec![
            ("key", json_opt(v.key.as_ref(), json_digest)),
            ("mapped", json_opt(v.mapped.as_ref(), json_digest)),
            ("name", Value::Str(v.name.clone())),
            ("instantiated", Value::Bool(v.instantiated)),
            ("init", json_enum(v.init)),
        ])
    };
    Value::Array(vars.iter().map(row).collect())
}

/// `version`, then `starts`, `locals` and `why`, or `reason`, or `payload`.
pub(super) fn render(s: &StartUp) -> Value {
    let mut m = vec![("version", json_uv(StartUp::VERSION))];
    match s {
        StartUp::List(list) => {
            m.push(("starts", json_vars(&list.starts)));
            m.push(("locals", json_vars(&list.locals)));
            let why = |u: &Unproven| {
                object(vec![("why", json_enum(u.why)), ("findings", json_uv(u.findings))])
            };
            m.push(("why", json_opt(list.why.as_ref(), why)));
        }
        StartUp::NoAnswer(reason) => m.push(("reason", Value::Str(reason.clone()))),
        StartUp::Other { version, payload } => {
            m[0].1 = json_uv(*version);
            m.push(("payload", json_bytes(payload)));
        }
    }
    object(m)
}

fn read_vars(v: &Value, at: &At<'_>) -> JResult<Vec<StartVar>> {
    read_list(v, at, |v, at| {
        let [key, mapped, name, instantiated, init] =
            read_record(v, at, ["key", "mapped", "name", "instantiated", "init"])?;
        Ok(StartVar {
            key: read_opt(key, &at.key("key"), read_digest)?,
            mapped: read_opt(mapped, &at.key("mapped"), read_digest)?,
            name: read_str(name, &at.key("name"))?.to_owned(),
            instantiated: read_bool(instantiated, &at.key("instantiated"))?,
            init: read_enum(init, &at.key("init"))?,
        })
    })
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<StartUp> {
    if v.get("payload").is_some() {
        let [version, payload] = read_record(v, at, ["version", "payload"])?;
        return Ok(StartUp::Other {
            version: read_uv(version, &at.key("version"))?,
            payload: read_bytes(payload, &at.key("payload"))?,
        });
    }
    let ours = |version: &Value| match read_uv(version, &at.key("version"))? {
        StartUp::VERSION => Ok(()),
        _ => Err(at.key("version").error("another version has only a payload")),
    };
    if v.get("reason").is_some() {
        let [version, reason] = read_record(v, at, ["version", "reason"])?;
        ours(version)?;
        return Ok(StartUp::NoAnswer(read_str(reason, &at.key("reason"))?.to_owned()));
    }
    let [version, starts, locals, why] =
        read_record(v, at, ["version", "starts", "locals", "why"])?;
    ours(version)?;
    Ok(StartUp::List(Starts {
        starts: read_vars(starts, &at.key("starts"))?,
        locals: read_vars(locals, &at.key("locals"))?,
        why: read_opt(why, &at.key("why"), |v, at| {
            let [why, findings] = read_record(v, at, ["why", "findings"])?;
            Ok(Unproven {
                why: read_enum(why, &at.key("why"))?,
                findings: read_uv(findings, &at.key("findings"))?,
            })
        })?,
    }))
}
