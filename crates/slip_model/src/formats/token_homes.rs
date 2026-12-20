//! The `token_homes` section, id 39 of a verify shard (`spec/model.md`
//! §8.14; work package WP-294).
//!
//! ```text
//! TokenHomes := token:   uv                 index into Declared.tokens
//!               entries: list<EntryHomes>   at least one
//! EntryHomes := rows:     uv
//!               complete: bool
//!               homes:    list<Home>        strictly ascending by (key, digest, ordinal)
//! Home       := key: digest, digest: digest, ordinal: uv
//! ```
//!
//! The section is a list of `TokenHomes`, strictly ascending by `token` and
//! not empty. A token index out of range for the run's `Declared` cannot
//! be seen here: the fold of `slip_verify::run` checks it.

use crate::json::Value;
use crate::token_homes::{EntryHomes, TokenHomes};
use crate::token_use::Home;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_digest, json_uv, object, read_bool, read_digest, read_list,
    read_record, read_uv,
};

/// The section id (`spec/model.md` §8; one of the two unassigned critical
/// ids, so that a reader that predates it refuses a shard that has it).
pub(super) const ID: u64 = 39;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Token(usize),
    Entries(usize),
    Home(usize, usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.token_homes";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Token(i) => format!("{S}[{i}]"),
            Loc::Entries(i) => format!("{S}[{i}].entries"),
            Loc::Home(i, j, k) => format!("{S}[{i}].entries[{j}].homes[{k}]"),
        }
    }
}

/// The first violation, in order: phase `verify`; status `ok`; not empty;
/// tokens strictly ascending by `token`; each with an entry; each entry's
/// homes strictly ascending by `(key, digest, ordinal)`.
pub(super) fn violation(
    t: &[TokenHomes],
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::Section, "a token_homes section in a shard whose phase is not verify"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a token_homes section in a shard whose status is not ok"));
    }
    if t.is_empty() {
        return Some((Loc::Section, "an empty token_homes"));
    }
    for (i, tok) in t.iter().enumerate() {
        if i > 0 && t[i - 1].token >= tok.token {
            return Some((Loc::Token(i), "tokens are not strictly ascending by token"));
        }
        if tok.entries.is_empty() {
            return Some((Loc::Entries(i), "a token has no entry"));
        }
        for (j, e) in tok.entries.iter().enumerate() {
            let h = &e.homes;
            if let Some(k) = (1..h.len()).find(|&k| {
                (h[k - 1].key, h[k - 1].digest, h[k - 1].ordinal)
                    >= (h[k].key, h[k].digest, h[k].ordinal)
            }) {
                return Some((
                    Loc::Home(i, j, k),
                    "homes are not strictly ascending by (key, digest, ordinal)",
                ));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, t: &Vec<TokenHomes>) {
    e.count(t.len());
    for tok in t {
        e.uv(tok.token).count(tok.entries.len());
        for entry in &tok.entries {
            e.uv(entry.rows).bool(entry.complete).count(entry.homes.len());
            for h in &entry.homes {
                e.digest(&h.key).digest(&h.digest).uv(h.ordinal);
            }
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
    tokens: Vec<usize>,
    entries: Vec<usize>,
    homes: Vec<Vec<Vec<usize>>>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Token(i) => self.tokens[i],
            Loc::Entries(i) => self.entries[i],
            Loc::Home(i, j, k) => self.homes[i][j][k],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<TokenHomes>, Offsets)> {
    let section = d.offset();
    let (mut tokens_at, mut entries_at, mut all_homes_at) = (Vec::new(), Vec::new(), Vec::new());
    let tokens = dec_list(d, Some(&mut tokens_at), |d| {
        let token = d.uv()?;
        entries_at.push(d.offset());
        let mut homes_at = Vec::new();
        let entries = dec_list(d, None, |d| {
            let rows = d.uv()?;
            let complete = d.bool()?;
            let mut at = Vec::new();
            let homes = dec_list(d, Some(&mut at), |d| {
                Ok(Home { key: d.digest()?, digest: d.digest()?, ordinal: d.uv()? })
            })?;
            homes_at.push(at);
            Ok(EntryHomes { rows, complete, homes })
        })?;
        all_homes_at.push(homes_at);
        Ok(TokenHomes { token, entries })
    })?;
    let o = Offsets { section, tokens: tokens_at, entries: entries_at, homes: all_homes_at };
    Ok((tokens, o))
}

// ---------------------------------------------------------------------------
// JSON

const ENTRY_FIELDS: [&str; 3] = ["rows", "complete", "homes"];
const HOME_FIELDS: [&str; 3] = ["key", "digest", "ordinal"];

pub(super) fn render(t: &[TokenHomes]) -> Value {
    let tokens = t
        .iter()
        .map(|tok| {
            let entries = tok
                .entries
                .iter()
                .map(|e| {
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
                    object(vec![
                        ("rows", json_uv(e.rows)),
                        ("complete", Value::Bool(e.complete)),
                        ("homes", Value::Array(homes)),
                    ])
                })
                .collect();
            object(vec![("token", json_uv(tok.token)), ("entries", Value::Array(entries))])
        })
        .collect();
    Value::Array(tokens)
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<TokenHomes>> {
    read_list(v, at, |v, at| {
        let [token, entries] = read_record(v, at, ["token", "entries"])?;
        Ok(TokenHomes {
            token: read_uv(token, &at.key("token"))?,
            entries: read_list(entries, &at.key("entries"), |v, at| {
                let [rows, complete, homes] = read_record(v, at, ENTRY_FIELDS)?;
                Ok(EntryHomes {
                    rows: read_uv(rows, &at.key("rows"))?,
                    complete: read_bool(complete, &at.key("complete"))?,
                    homes: read_list(homes, &at.key("homes"), |v, at| {
                        let [key, digest, ordinal] = read_record(v, at, HOME_FIELDS)?;
                        Ok(Home {
                            key: read_digest(key, &at.key("key"))?,
                            digest: read_digest(digest, &at.key("digest"))?,
                            ordinal: read_uv(ordinal, &at.key("ordinal"))?,
                        })
                    })?,
                })
            })?,
        })
    })
}
