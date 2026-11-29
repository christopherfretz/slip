//! The `token_use` section, id 36 of a verify shard (`spec/verify.md` §9.1,
//! `spec/landed/edits/WP-154.md` §5.5).

use crate::json::Value;
use crate::token_use::{
    EntrySeen, FailedRow, Gone, Home, Missing, MissingWhy, TokenSeen, TokenUse,
};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_digest, json_enum,
    json_opt, json_uv, object, read_bool, read_digest, read_enum, read_list, read_opt, read_record,
    read_str, read_uv,
};
use super::edits::enc_opt;

/// The section id (`spec/model.md` §8; assigned by WP-154 Stage 2).
pub(super) const ID: u64 = 36;

impl Enumeration for MissingWhy {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (MissingWhy::NoUnit, 1, "no_unit"),
        (MissingWhy::UnitNotMatched, 2, "unit_not_matched"),
        (MissingWhy::Ambiguous, 3, "ambiguous"),
        (MissingWhy::RowVanished, 4, "row_vanished"),
        (MissingWhy::NoRow, 5, "no_row"),
        (MissingWhy::Unseated, 6, "unseated"),
    ];
    const UNLISTED: &'static str = "unlisted MissingWhy value";
    const EXPECTED: &'static str = "expected one of \"no_unit\", \"unit_not_matched\", \
         \"ambiguous\", \"row_vanished\", \"no_row\", \"unseated\"";
}

impl MissingWhy {
    /// The name of WP-154 §5.5 (`no_unit`, …), as in JSON.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }
}

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Token(usize),
    Entries(usize),
    Vanished(usize, usize),
    VanishedAt(usize, usize, usize),
    Witnessed(usize, usize),
    Missing(usize, usize),
    MissingWhy(usize, usize),
    MissingSpec(usize, usize),
    MissingSpecName(usize, usize),
    MissingUnit(usize, usize),
    MissingUnitName(usize, usize),
    Home(usize, usize, usize),
    Failed(usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.token_use";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Token(i) => format!("{S}.tokens[{i}]"),
            Loc::Entries(i) => format!("{S}.tokens[{i}].entries"),
            Loc::Vanished(i, j) => format!("{S}.tokens[{i}].entries[{j}].vanished"),
            Loc::VanishedAt(i, j, k) => format!("{S}.tokens[{i}].entries[{j}].vanished[{k}]"),
            Loc::Witnessed(i, j) => format!("{S}.tokens[{i}].entries[{j}].witnessed"),
            Loc::Missing(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing"),
            Loc::MissingWhy(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing.why"),
            Loc::MissingSpec(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing.spec"),
            Loc::MissingSpecName(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing.spec_name"),
            Loc::MissingUnit(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing.unit"),
            Loc::MissingUnitName(i, j) => format!("{S}.tokens[{i}].entries[{j}].missing.unit_name"),
            Loc::Home(i, j, k) => format!("{S}.tokens[{i}].entries[{j}].homes[{k}]"),
            Loc::Failed(i, j) => format!("{S}.tokens[{i}].entries[{j}].failed"),
        }
    }
}

/// Checks every invariant of `token_use` (`spec/verify.md` §9.1, WP-154 §5.5).
pub(super) fn violation(t: &TokenUse, phase: Phase, status: Status) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::Section, "a token_use section in a shard whose phase is not verify"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a token_use section in a shard whose status is not ok"));
    }
    for (i, tok) in t.tokens.iter().enumerate() {
        if i > 0 && t.tokens[i - 1].token >= tok.token {
            return Some((Loc::Token(i), "tokens are not strictly ascending by token"));
        }
        if tok.entries.is_empty() {
            return Some((Loc::Entries(i), "a token has no entry"));
        }
        for (j, e) in tok.entries.iter().enumerate() {
            if let Some(v) = entry_violation(i, j, e) {
                return Some(v);
            }
        }
    }
    None
}

fn entry_violation(i: usize, j: usize, e: &EntrySeen) -> Option<(Loc, &'static str)> {
    if !e.known && !e.vanished.is_empty() {
        return Some((Loc::Vanished(i, j), "vanished is not empty when known is false"));
    }
    for k in 1..e.vanished.len() {
        if (&e.vanished[k - 1].spec, &e.vanished[k - 1].name)
            >= (&e.vanished[k].spec, &e.vanished[k].name)
        {
            return Some((Loc::VanishedAt(i, j, k), "vanished is not strictly ascending"));
        }
    }
    if e.witnessed > e.rows {
        return Some((Loc::Witnessed(i, j), "witnessed is more than rows"));
    }
    if let Some(v) = missing_violation(i, j, e) {
        return Some(v);
    }
    for k in 1..e.homes.len() {
        if (e.homes[k - 1].key, e.homes[k - 1].ordinal) >= (e.homes[k].key, e.homes[k].ordinal) {
            return Some((
                Loc::Home(i, j, k),
                "homes are not strictly ascending by (key, ordinal)",
            ));
        }
    }
    if e.failed.len() as u64 > e.rows {
        return Some((Loc::Failed(i, j), "failed has more entries than rows"));
    }
    None
}

/// Checks `missing` against the reason priority of WP-154 §5.5.
#[allow(clippy::too_many_lines, reason = "one branch per MissingWhy priority level of WP-154 §5.5")]
fn missing_violation(i: usize, j: usize, e: &EntrySeen) -> Option<(Loc, &'static str)> {
    if !e.vanished.is_empty() {
        let Some(m) = &e.missing else {
            return Some((Loc::Missing(i, j), "missing is absent for an outcome-only entry"));
        };
        if m.why != MissingWhy::RowVanished {
            return Some((Loc::MissingWhy(i, j), "missing.why must be row_vanished"));
        }
        if m.spec.is_none() {
            return Some((Loc::MissingSpec(i, j), "missing.spec is absent for row_vanished"));
        }
        if m.unit.is_some() {
            return Some((Loc::MissingUnit(i, j), "missing.unit is present for row_vanished"));
        }
        if !m.unit_name.is_empty() {
            return Some((
                Loc::MissingUnitName(i, j),
                "missing.unit_name is not empty for row_vanished",
            ));
        }
    } else if e.unrowed != 0 {
        let Some(m) = &e.missing else {
            return Some((Loc::Missing(i, j), "missing is absent for an outcome-only entry"));
        };
        if m.why != MissingWhy::NoRow {
            return Some((Loc::MissingWhy(i, j), "missing.why must be no_row"));
        }
        if m.spec.is_some() {
            return Some((Loc::MissingSpec(i, j), "missing.spec is present for no_row"));
        }
        if !m.spec_name.is_empty() {
            return Some((Loc::MissingSpecName(i, j), "missing.spec_name is not empty for no_row"));
        }
        if m.unit.is_none() {
            return Some((Loc::MissingUnit(i, j), "missing.unit is absent for no_row"));
        }
    } else if e.witnessed < e.rows {
        let Some(m) = &e.missing else {
            return Some((Loc::Missing(i, j), "missing is absent for an outcome-only entry"));
        };
        match m.why {
            MissingWhy::UnitNotMatched => {
                if m.unit.is_none() {
                    return Some((
                        Loc::MissingUnit(i, j),
                        "missing.unit is absent for unit_not_matched",
                    ));
                }
            }
            MissingWhy::NoUnit | MissingWhy::Ambiguous => {
                if m.unit.is_some() {
                    return Some((
                        Loc::MissingUnit(i, j),
                        "missing.unit is present for no_unit or ambiguous",
                    ));
                }
                if !m.unit_name.is_empty() {
                    return Some((
                        Loc::MissingUnitName(i, j),
                        "missing.unit_name is not empty for no_unit or ambiguous",
                    ));
                }
            }
            _ => {
                return Some((
                    Loc::MissingWhy(i, j),
                    "missing.why must be no_unit, unit_not_matched or ambiguous",
                ));
            }
        }
    } else if !e.known {
        let Some(m) = &e.missing else {
            return Some((Loc::Missing(i, j), "missing is absent for an outcome-only entry"));
        };
        if m.why != MissingWhy::Unseated {
            return Some((Loc::MissingWhy(i, j), "missing.why must be unseated"));
        }
        if m.spec.is_some() {
            return Some((Loc::MissingSpec(i, j), "missing.spec is present for unseated"));
        }
        if !m.spec_name.is_empty() {
            return Some((
                Loc::MissingSpecName(i, j),
                "missing.spec_name is not empty for unseated",
            ));
        }
        if m.unit.is_some() {
            return Some((Loc::MissingUnit(i, j), "missing.unit is present for unseated"));
        }
        if !m.unit_name.is_empty() {
            return Some((
                Loc::MissingUnitName(i, j),
                "missing.unit_name is not empty for unseated",
            ));
        }
    } else if e.missing.is_some() {
        return Some((
            Loc::Missing(i, j),
            "missing is present for an entry that is not outcome-only",
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, t: &TokenUse) {
    e.count(t.tokens.len());
    for tok in &t.tokens {
        e.uv(tok.token).count(tok.entries.len());
        for entry in &tok.entries {
            e.uv(entry.rows).bool(entry.known).count(entry.vanished.len());
            for g in &entry.vanished {
                e.digest(&g.spec).str(&g.name);
            }
            e.uv(entry.witnessed).uv(entry.unrowed);
            enc_opt(e, entry.missing.as_ref(), |e, m| {
                enc_opt(e, m.spec.as_ref(), |e, d| {
                    e.digest(d);
                });
                e.str(&m.spec_name);
                enc_enum(e, m.why);
                enc_opt(e, m.unit.as_ref(), |e, d| {
                    e.digest(d);
                });
                e.str(&m.unit_name);
            });
            e.str(&entry.context).count(entry.homes.len());
            for h in &entry.homes {
                e.digest(&h.key).digest(&h.digest).uv(h.ordinal);
            }
            e.count(entry.failed.len());
            for f in &entry.failed {
                enc_opt(e, f.spec.as_ref(), |e, d| {
                    e.digest(d);
                });
                e.str(&f.spec_name);
                enc_opt(e, f.found.as_ref(), |e, d| {
                    e.digest(d);
                });
                e.str(&f.name);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    tokens: Vec<TokenOffsets>,
}

#[derive(Debug, Default)]
struct TokenOffsets {
    start: usize,
    entries: usize,
    entry: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    vanished: usize,
    vanished_at: Vec<usize>,
    witnessed: usize,
    missing: usize,
    missing_spec: usize,
    missing_spec_name: usize,
    missing_why: usize,
    missing_unit: usize,
    missing_unit_name: usize,
    home: Vec<usize>,
    failed: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Token(i) => self.tokens[i].start,
            Loc::Entries(i) => self.tokens[i].entries,
            Loc::Vanished(i, j) => self.tokens[i].entry[j].vanished,
            Loc::VanishedAt(i, j, k) => self.tokens[i].entry[j].vanished_at[k],
            Loc::Witnessed(i, j) => self.tokens[i].entry[j].witnessed,
            Loc::Missing(i, j) => self.tokens[i].entry[j].missing,
            Loc::MissingSpec(i, j) => self.tokens[i].entry[j].missing_spec,
            Loc::MissingSpecName(i, j) => self.tokens[i].entry[j].missing_spec_name,
            Loc::MissingWhy(i, j) => self.tokens[i].entry[j].missing_why,
            Loc::MissingUnit(i, j) => self.tokens[i].entry[j].missing_unit,
            Loc::MissingUnitName(i, j) => self.tokens[i].entry[j].missing_unit_name,
            Loc::Home(i, j, k) => self.tokens[i].entry[j].home[k],
            Loc::Failed(i, j) => self.tokens[i].entry[j].failed,
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(TokenUse, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let tokens = dec_list(d, None, |d| {
        let mut to = TokenOffsets { start: d.offset(), ..TokenOffsets::default() };
        let token = d.uv()?;
        to.entries = d.offset();
        let entries = dec_list(d, None, |d| {
            let mut eo = EntryOffsets::default();
            let rows = d.uv()?;
            let known = d.bool()?;
            eo.vanished = d.offset();
            let vanished = dec_list(d, Some(&mut eo.vanished_at), |d| {
                Ok(Gone { spec: d.digest()?, name: d.str()?.to_owned() })
            })?;
            eo.witnessed = d.offset();
            let witnessed = d.uv()?;
            let unrowed = d.uv()?;
            eo.missing = d.offset();
            let missing = dec_opt(d, |d| {
                eo.missing_spec = d.offset();
                let spec = dec_opt(d, Decoder::digest)?;
                eo.missing_spec_name = d.offset();
                let spec_name = d.str()?.to_owned();
                eo.missing_why = d.offset();
                let why = dec_enum(d)?;
                eo.missing_unit = d.offset();
                let unit = dec_opt(d, Decoder::digest)?;
                eo.missing_unit_name = d.offset();
                let unit_name = d.str()?.to_owned();
                Ok(Missing { spec, spec_name, why, unit, unit_name })
            })?;
            let context = d.str()?.to_owned();
            let homes = dec_list(d, Some(&mut eo.home), |d| {
                Ok(Home { key: d.digest()?, digest: d.digest()?, ordinal: d.uv()? })
            })?;
            eo.failed = d.offset();
            let failed = dec_list(d, None, |d| {
                Ok(FailedRow {
                    spec: dec_opt(d, Decoder::digest)?,
                    spec_name: d.str()?.to_owned(),
                    found: dec_opt(d, Decoder::digest)?,
                    name: d.str()?.to_owned(),
                })
            })?;
            to.entry.push(eo);
            Ok(EntrySeen {
                rows,
                known,
                vanished,
                witnessed,
                unrowed,
                missing,
                context,
                homes,
                failed,
            })
        })?;
        o.tokens.push(to);
        Ok(TokenSeen { token, entries })
    })?;
    Ok((TokenUse { tokens }, o))
}

// ---------------------------------------------------------------------------
// JSON

const ENTRY_FIELDS: [&str; 9] =
    ["rows", "known", "vanished", "witnessed", "unrowed", "missing", "context", "homes", "failed"];
const GONE_FIELDS: [&str; 2] = ["spec", "name"];
const MISSING_FIELDS: [&str; 5] = ["spec", "spec_name", "why", "unit", "unit_name"];
const HOME_FIELDS: [&str; 3] = ["key", "digest", "ordinal"];
const FAILED_FIELDS: [&str; 4] = ["spec", "spec_name", "found", "name"];

pub(super) fn render(t: &TokenUse) -> Value {
    let tokens = t
        .tokens
        .iter()
        .map(|tok| {
            let entries = tok
                .entries
                .iter()
                .map(|e| {
                    let vanished = e
                        .vanished
                        .iter()
                        .map(|g| {
                            object(vec![
                                ("spec", json_digest(&g.spec)),
                                ("name", Value::Str(g.name.clone())),
                            ])
                        })
                        .collect();
                    let missing = json_opt(e.missing.as_ref(), |m| {
                        object(vec![
                            ("spec", json_opt(m.spec.as_ref(), json_digest)),
                            ("spec_name", Value::Str(m.spec_name.clone())),
                            ("why", json_enum(m.why)),
                            ("unit", json_opt(m.unit.as_ref(), json_digest)),
                            ("unit_name", Value::Str(m.unit_name.clone())),
                        ])
                    });
                    let homes = e
                        .homes
                        .iter()
                        .map(|h| {
                            object(vec![
                                ("key", json_digest(&h.key)),
                                ("digest", json_digest(&h.digest)),
                                ("ordinal", json_uv(h.ordinal)),
                            ])
                        })
                        .collect();
                    let failed = e
                        .failed
                        .iter()
                        .map(|f| {
                            object(vec![
                                ("spec", json_opt(f.spec.as_ref(), json_digest)),
                                ("spec_name", Value::Str(f.spec_name.clone())),
                                ("found", json_opt(f.found.as_ref(), json_digest)),
                                ("name", Value::Str(f.name.clone())),
                            ])
                        })
                        .collect();
                    object(vec![
                        ("rows", json_uv(e.rows)),
                        ("known", Value::Bool(e.known)),
                        ("vanished", Value::Array(vanished)),
                        ("witnessed", json_uv(e.witnessed)),
                        ("unrowed", json_uv(e.unrowed)),
                        ("missing", missing),
                        ("context", Value::Str(e.context.clone())),
                        ("homes", Value::Array(homes)),
                        ("failed", Value::Array(failed)),
                    ])
                })
                .collect();
            object(vec![("token", json_uv(tok.token)), ("entries", Value::Array(entries))])
        })
        .collect();
    object(vec![("tokens", Value::Array(tokens))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<TokenUse> {
    let [tokens] = read_record(v, at, ["tokens"])?;
    let tokens = read_list(tokens, &at.key("tokens"), |v, at| {
        let [token, entries] = read_record(v, at, ["token", "entries"])?;
        Ok(TokenSeen {
            token: read_uv(token, &at.key("token"))?,
            entries: read_list(entries, &at.key("entries"), |v, at| {
                let [rows, known, vanished, witnessed, unrowed, missing, context, homes, failed] =
                    read_record(v, at, ENTRY_FIELDS)?;
                Ok(EntrySeen {
                    rows: read_uv(rows, &at.key("rows"))?,
                    known: read_bool(known, &at.key("known"))?,
                    vanished: read_list(vanished, &at.key("vanished"), |v, at| {
                        let [spec, name] = read_record(v, at, GONE_FIELDS)?;
                        Ok(Gone {
                            spec: read_digest(spec, &at.key("spec"))?,
                            name: read_str(name, &at.key("name"))?.to_owned(),
                        })
                    })?,
                    witnessed: read_uv(witnessed, &at.key("witnessed"))?,
                    unrowed: read_uv(unrowed, &at.key("unrowed"))?,
                    missing: read_opt(missing, &at.key("missing"), |v, at| {
                        let [spec, spec_name, why, unit, unit_name] =
                            read_record(v, at, MISSING_FIELDS)?;
                        Ok(Missing {
                            spec: read_opt(spec, &at.key("spec"), read_digest)?,
                            spec_name: read_str(spec_name, &at.key("spec_name"))?.to_owned(),
                            why: read_enum(why, &at.key("why"))?,
                            unit: read_opt(unit, &at.key("unit"), read_digest)?,
                            unit_name: read_str(unit_name, &at.key("unit_name"))?.to_owned(),
                        })
                    })?,
                    context: read_str(context, &at.key("context"))?.to_owned(),
                    homes: read_list(homes, &at.key("homes"), |v, at| {
                        let [key, digest, ordinal] = read_record(v, at, HOME_FIELDS)?;
                        Ok(Home {
                            key: read_digest(key, &at.key("key"))?,
                            digest: read_digest(digest, &at.key("digest"))?,
                            ordinal: read_uv(ordinal, &at.key("ordinal"))?,
                        })
                    })?,
                    failed: read_list(failed, &at.key("failed"), |v, at| {
                        let [spec, spec_name, found, name] = read_record(v, at, FAILED_FIELDS)?;
                        Ok(FailedRow {
                            spec: read_opt(spec, &at.key("spec"), read_digest)?,
                            spec_name: read_str(spec_name, &at.key("spec_name"))?.to_owned(),
                            found: read_opt(found, &at.key("found"), read_digest)?,
                            name: read_str(name, &at.key("name"))?.to_owned(),
                        })
                    })?,
                })
            })?,
        })
    })?;
    Ok(TokenUse { tokens })
}
