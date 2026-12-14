//! Declared changes, kind `DECL` (`spec/verify.md` §2). Work package
//! WP-022; the encodings, the JSON forms, the order of checks, offsets and
//! paths are `spec/landed/model/WP-022.md`. Version 2 (`kept`, `files`)
//! and its checks are WP-110's (`spec/verify.md` §2, "The reader's
//! checks"; `spec/landed/digest/WP-110.md`).

use crate::Digest;
use crate::declared::{
    Declared, ExistingLocal, ExistingOpening, Forwarder, Token, first_local_not_ascending,
    first_not_ascending, first_opening_not_ascending,
};
use crate::json::Value;
use crate::keys::{
    DUPLICATE_RULE, KEY_KINDS, Key, KeyKind, NAME_FORMS, Name, OPERATOR_ZERO, Parent, Rule,
    RuleTable, SAME_PRODUCED_RULE, SortError, TOO_DEEP, UNNAMED_BY_MAX, UNSORTED_RULES,
};
use crate::transform::{Ownership, is_canonical, is_file_path, is_plain};
use crate::wire::{Decoder, Encoder};

use super::common::{
    Enumeration, JResult, Result, dec_list, dec_opt, json_bytes, json_digest, json_enum, json_opt,
    json_uv, malformed, object, read_bytes, read_digest, read_enum, read_list, read_opt,
    read_record, read_uv,
};
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

/// The section id.
const DECLARED: u64 = 1;

impl Enumeration for KeyKind {
    const TABLE: &'static [(Self, u64, &'static str)] = &KEY_KINDS;
    const UNLISTED: &'static str = "unlisted KeyKind value";
    const EXPECTED: &'static str = "expected a KeyKind name of digest-kinds §3.1";
}

/// The exemption lists, in field order, with the message for each one
/// that is not strictly ascending.
const LISTS: [(&str, &str); 3] = [
    ("changed", "changed is not strictly ascending"),
    ("created", "created is not strictly ascending"),
    ("removed", "removed is not strictly ascending"),
];

const FIELDS: [&str; 4] = ["rules", "changed", "created", "removed"];
const FIELDS_V2: [&str; 6] = ["rules", "changed", "created", "removed", "kept", "files"];
const FIELDS_V4: [&str; 8] =
    ["rules", "changed", "created", "removed", "kept", "files", "existing", "existing_local"];
const FIELDS_V5: [&str; 9] = [
    "rules",
    "changed",
    "created",
    "removed",
    "kept",
    "files",
    "existing",
    "existing_local",
    "tokens",
];
const FIELDS_V6: [&str; 10] = [
    "rules",
    "changed",
    "created",
    "removed",
    "kept",
    "files",
    "existing",
    "existing_local",
    "tokens",
    "existing_openings",
];
const FIELDS_V7: [&str; 11] = [
    "rules",
    "changed",
    "created",
    "removed",
    "kept",
    "files",
    "existing",
    "existing_local",
    "tokens",
    "existing_openings",
    "forwarders",
];
const FORWARDER_FIELDS: [&str; 3] = ["scope", "qualifier", "name"];
const RULE_FIELDS: [&str; 6] = ["parent", "kind", "name", "disc", "to_parent", "to_name"];
const TOKEN_FIELDS: [&str; 5] = ["file", "lo", "hi", "was", "now"];

fn sort_what(e: SortError) -> &'static str {
    match e {
        SortError::Invalid(what) => what,
        SortError::Duplicate => DUPLICATE_RULE,
        SortError::Unsorted => UNSORTED_RULES,
        SortError::SameProduced { .. } => SAME_PRODUCED_RULE,
    }
}

/// Where a check of [`violation`] failed.
#[derive(Clone, Copy, Debug)]
enum Loc {
    /// The first rule.
    FirstRule,
    KeptAt(usize),
    /// The `files` field.
    Files,
    /// `files.owned`.
    Owned,
    OwnedAt(usize),
    ReadonlyAt(usize),
    /// `files.rebuilt` (version 3).
    Rebuilt,
    RebuiltAt(usize),
    /// `existing` (version 4).
    Existing,
    ExistingAt(usize),
    /// `existing_local` (version 4).
    ExistingLocal,
    ExistingLocalAt(usize),
    ExistingLocalFileAt(usize),
    /// `tokens` (version 5).
    Tokens,
    TokenAt(usize),
    /// `existing_openings` (version 6).
    ExistingOpenings,
    ExistingOpeningAt(usize),
    ExistingOpeningFileAt(usize),
    Forwarders,
    ForwarderAt(usize),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.declared";
        match self {
            Loc::FirstRule => format!("{S}.rules[0]"),
            Loc::KeptAt(i) => format!("{S}.kept[{i}]"),
            Loc::Files => format!("{S}.files"),
            Loc::Owned => format!("{S}.files.owned"),
            Loc::OwnedAt(i) => format!("{S}.files.owned[{i}]"),
            Loc::ReadonlyAt(i) => format!("{S}.files.readonly[{i}]"),
            Loc::Rebuilt => format!("{S}.files.rebuilt"),
            Loc::RebuiltAt(i) => format!("{S}.files.rebuilt[{i}]"),
            Loc::Existing => format!("{S}.existing"),
            Loc::ExistingAt(i) => format!("{S}.existing[{i}]"),
            Loc::ExistingLocal => format!("{S}.existing_local"),
            Loc::ExistingLocalAt(i) => format!("{S}.existing_local[{i}]"),
            Loc::ExistingLocalFileAt(i) => format!("{S}.existing_local[{i}].file"),
            Loc::Tokens => format!("{S}.tokens"),
            Loc::TokenAt(i) => format!("{S}.tokens[{i}]"),
            Loc::ExistingOpenings => format!("{S}.existing_openings"),
            Loc::ExistingOpeningAt(i) => format!("{S}.existing_openings[{i}]"),
            Loc::ExistingOpeningFileAt(i) => format!("{S}.existing_openings[{i}].file"),
            Loc::Forwarders => format!("{S}.forwarders"),
            Loc::ForwarderAt(i) => format!("{S}.forwarders[{i}]"),
        }
    }
}

pub(super) const KEPT_UNSORTED: &str = "kept is not strictly ascending";
pub(super) const KEPT_REMOVED: &str = "a kept key is also in removed";
pub(super) const KEPT_PRODUCED: &str = "a kept key is the key a rule produces";
pub(super) const KEPT_NO_RULE: &str = "kept without a rule";
pub(super) const OWNED_EMPTY: &str = "owned is empty";
pub(super) const NOT_CANONICAL: &str = "not a canonical absolute path";
pub(super) const OWNED_UNSORTED: &str = "owned is not strictly ascending";
pub(super) const READONLY_UNSORTED: &str = "readonly is not strictly ascending";
pub(super) const READONLY_OWNED: &str = "a readonly entry is also in owned";
pub(super) const EXISTING_UNSORTED: &str = "existing is not strictly ascending";
pub(super) const EXISTING_LOCAL_UNSORTED: &str = "existing_local is not strictly ascending";
pub(super) const V4_NO_EXISTING: &str = "a version 4 container has no existing entry";
pub(super) const V2_EXISTING: &str = "a version 2 container has an existing entry";
pub(super) const V3_EXISTING: &str = "a version 3 container has an existing entry";
pub(super) const EXISTING_NO_NS_RULE: &str = "existing without a namespace rule";
pub(super) const V1_RULE: &str = "a version 1 container has a rule";
pub(super) const RULES_NO_FILES: &str = "rules without files";
pub(super) const FILES_NO_RULES: &str = "files without a rule";
const TOKEN_LO_HI: &str = "lo is not below hi";
const TOKEN_WAS_PLAIN: &str = "was is not a plain identifier";
const TOKEN_NOW_PLAIN: &str = "now is not a plain identifier";
const TOKEN_NOW_LEN: &str = "now is not hi - lo bytes long";
const TOKEN_WAS_NOW: &str = "was is now";
const TOKENS_UNSORTED: &str = "tokens are not strictly ascending";
const TOKENS_OVERLAP: &str = "two tokens share a byte";
const V5_NO_TOKEN: &str = "a version 5 container without a token";
const V4_TOKEN: &str = "a container before version 5 has a token";
pub(super) const EXISTING_OPENINGS_UNSORTED: &str = "existing_openings is not strictly ascending";
pub(super) const V6_NO_EXISTING_OPENINGS: &str =
    "a version 6 container has no existing_openings entry";
pub(super) const V5_EXISTING_OPENINGS: &str =
    "a container before version 6 has an existing_openings entry";
pub(super) const EXISTING_OPENINGS_NO_NS_RULE: &str = "existing_openings without a namespace rule";

fn paths_not_ascending(list: &[Vec<u8>]) -> Option<usize> {
    (1..list.len()).find(|&i| list[i - 1] >= list[i])
}

/// The checks after the four lists of version 1 (theirs are the
/// constructors' and the readers'), in order (`spec/verify.md` §2, "The
/// reader's checks", rows 3 to 9): `kept`; `files`, as `Transform`'s
/// ownership (`spec/edits.md` §2.1); `existing` and `existing_local`
/// (WP-144); a rule in a version 1 container; `files` present exactly
/// when the rules are not empty; `tokens` (rows 7–9, WP-154).
fn violation(x: &Declared, version: u32) -> Option<(Loc, &'static str)> {
    if let Some(v) = kept_violation(x) {
        return Some(v);
    }
    if let Some(o) = x.files()
        && let Some(v) = ownership_violation(o)
    {
        return Some(v);
    }
    // Row 4's last rows (WP-118 R5.4): one encoding per value. At the list,
    // or at the `files` tag when there is no list to point at.
    // `a version 3 container has no rebuilt entry` stays version 3's alone
    // (WP-144/WP-154: versions 4 and 5 may have an empty `rebuilt`).
    let rebuilt = x.files().is_some_and(|o| !o.rebuilt.is_empty());
    if version == 3 && !rebuilt {
        let at = if x.files().is_some() { Loc::Rebuilt } else { Loc::Files };
        return Some((at, super::transform::V3_NO_REBUILT));
    }
    if version < 3 && rebuilt {
        return Some((Loc::RebuiltAt(0), super::transform::V2_REBUILT));
    }
    // WP-144: after row 4, before row 5. `a version 4 container has no
    // existing entry` stays version 4's alone (version 5 may have empty
    // `existing` and `existing_local` when `tokens` is non-empty).
    if let Some(i) = first_not_ascending(x.existing()) {
        return Some((Loc::ExistingAt(i), EXISTING_UNSORTED));
    }
    if let Some(i) = first_local_not_ascending(x.existing_local()) {
        return Some((Loc::ExistingLocalAt(i), EXISTING_LOCAL_UNSORTED));
    }
    if let Some(i) = x.existing_local().iter().position(|e| !is_canonical(&e.file)) {
        return Some((Loc::ExistingLocalFileAt(i), NOT_CANONICAL));
    }
    let has_existing = !x.existing().is_empty() || !x.existing_local().is_empty();
    if version == 4 && !has_existing {
        return Some((Loc::Existing, V4_NO_EXISTING));
    }
    if version < 4 && has_existing {
        let at = if x.existing().is_empty() { Loc::ExistingLocalAt(0) } else { Loc::ExistingAt(0) };
        let what = if version == 3 { V3_EXISTING } else { V2_EXISTING };
        return Some((at, what));
    }
    if has_existing && !x.rules().rules().iter().any(|r| r.kind == KeyKind::Namespace) {
        let at = if x.existing().is_empty() { Loc::ExistingLocal } else { Loc::Existing };
        return Some((at, EXISTING_NO_NS_RULE));
    }
    let rules = !x.rules().rules().is_empty();
    if version == 1 && rules {
        return Some((Loc::FirstRule, V1_RULE));
    }
    match (rules, x.files().is_some()) {
        (true, false) => return Some((Loc::Files, RULES_NO_FILES)),
        (false, true) => return Some((Loc::Files, FILES_NO_RULES)),
        _ => {}
    }
    // Rows 7–9 (WP-154 §5.1, version 5).
    let tokens = x.tokens();
    for (i, t) in tokens.iter().enumerate() {
        if !is_file_path(&t.file) {
            return Some((Loc::TokenAt(i), NOT_CANONICAL));
        }
        if t.lo >= t.hi {
            return Some((Loc::TokenAt(i), TOKEN_LO_HI));
        }
        if !is_plain(&t.was) {
            return Some((Loc::TokenAt(i), TOKEN_WAS_PLAIN));
        }
        if !is_plain(&t.now) {
            return Some((Loc::TokenAt(i), TOKEN_NOW_PLAIN));
        }
        if u64::try_from(t.now.len()) != Ok(t.hi - t.lo) {
            return Some((Loc::TokenAt(i), TOKEN_NOW_LEN));
        }
        if t.was == t.now {
            return Some((Loc::TokenAt(i), TOKEN_WAS_NOW));
        }
    }
    for i in 1..tokens.len() {
        let (prev, cur) = (&tokens[i - 1], &tokens[i]);
        if (&prev.file, prev.lo) >= (&cur.file, cur.lo) {
            return Some((Loc::TokenAt(i), TOKENS_UNSORTED));
        }
        if prev.file == cur.file && prev.hi > cur.lo {
            return Some((Loc::TokenAt(i), TOKENS_OVERLAP));
        }
    }
    if version == 5 && tokens.is_empty() {
        return Some((Loc::Tokens, V5_NO_TOKEN));
    }
    if version < 5 && !tokens.is_empty() {
        return Some((Loc::TokenAt(0), V4_TOKEN));
    }
    // Row 10 (WP-223, version 6): `existing_openings`.
    let openings = x.existing_openings();
    if let Some(i) = first_opening_not_ascending(openings) {
        return Some((Loc::ExistingOpeningAt(i), EXISTING_OPENINGS_UNSORTED));
    }
    if let Some(i) = openings.iter().position(|e| !is_file_path(&e.file)) {
        return Some((Loc::ExistingOpeningFileAt(i), NOT_CANONICAL));
    }
    if version == 6 && openings.is_empty() {
        return Some((Loc::ExistingOpenings, V6_NO_EXISTING_OPENINGS));
    }
    if version < 6 && !openings.is_empty() {
        return Some((Loc::ExistingOpeningAt(0), V5_EXISTING_OPENINGS));
    }
    if !openings.is_empty() && !x.rules().rules().iter().any(|r| r.kind == KeyKind::Namespace) {
        return Some((Loc::ExistingOpenings, EXISTING_OPENINGS_NO_NS_RULE));
    }
    forwarder_violation(x, version)
}

fn forwarder_violation(x: &Declared, version: u32) -> Option<(Loc, &'static str)> {
    let forwarders = x.forwarders();
    if version == 7 && forwarders.is_empty() {
        return Some((Loc::Forwarders, "a version 7 container has no forwarder"));
    }
    if version < 7 && !forwarders.is_empty() {
        return Some((Loc::ForwarderAt(0), "a container before version 7 has a forwarder"));
    }
    for (index, f) in forwarders.iter().enumerate() {
        let at = Loc::ForwarderAt(index);
        if index > 0 && forwarders[index - 1] >= *f {
            return Some((at, "forwarders are not strictly ascending"));
        }
        if f.scope == f.qualifier {
            return Some((at, "a forwarder's scope is its qualifier"));
        }
        match &f.name {
            Name::Identifier(bytes) | Name::LiteralOperator(bytes) if !bytes.is_empty() => {}
            Name::Operator(n) if *n > 0 => {}
            _ => return Some((at, "a forwarder must name a namespace-scope function")),
        }
    }
    if !forwarders.is_empty() && !x.rules().rules().iter().any(|r| r.kind == KeyKind::Namespace) {
        return Some((Loc::Forwarders, "forwarders without a namespace rule"));
    }
    None
}

/// Row 3 (`kept` strictly ascending), then row 3a (WP-220 fix round 2,
/// `spec/verify.md` §2): a kept key says its entity stays, keyed as it
/// was, so it cannot also be one the post-image may lack (`removed`), nor
/// the key a rule maps another key onto (the entity a rule moves cannot
/// stay). At the first kept key that is.
fn kept_violation(x: &Declared) -> Option<(Loc, &'static str)> {
    let kept = x.kept();
    if let Some(i) = first_not_ascending(kept) {
        return Some((Loc::KeptAt(i), KEPT_UNSORTED));
    }
    if kept.is_empty() {
        return None;
    }
    if let Some(i) = kept.iter().position(|k| x.removed().binary_search(k).is_ok()) {
        return Some((Loc::KeptAt(i), KEPT_REMOVED));
    }
    let produced: std::collections::BTreeSet<Digest> = x
        .rules()
        .rules()
        .iter()
        .map(|r| {
            Key { kind: r.kind, parent: r.to_parent, name: r.to_name.clone(), disc: r.disc }.id()
        })
        .collect();
    if let Some(i) = kept.iter().position(|k| produced.contains(k)) {
        return Some((Loc::KeptAt(i), KEPT_PRODUCED));
    }
    // With no rule nothing is mapped: every entity keeps its key, the
    // comparison alone checks it, and the walk counts nothing (no
    // `rule_use`). A second encoding of the empty claim is refused, as
    // `existing without a namespace rule` is.
    if x.rules().rules().is_empty() {
        return Some((Loc::KeptAt(0), KEPT_NO_RULE));
    }
    None
}

/// `Transform`'s checks of an ownership, in its order and with its
/// messages (`spec/landed/edits/WP-060.md` §3).
fn ownership_violation(o: &Ownership) -> Option<(Loc, &'static str)> {
    if o.owned.is_empty() {
        return Some((Loc::Owned, OWNED_EMPTY));
    }
    if let Some(i) = o.owned.iter().position(|e| !is_canonical(e)) {
        return Some((Loc::OwnedAt(i), NOT_CANONICAL));
    }
    if let Some(i) = paths_not_ascending(&o.owned) {
        return Some((Loc::OwnedAt(i), OWNED_UNSORTED));
    }
    if let Some(i) = o.readonly.iter().position(|e| !is_canonical(e)) {
        return Some((Loc::ReadonlyAt(i), NOT_CANONICAL));
    }
    if let Some(i) = paths_not_ascending(&o.readonly) {
        return Some((Loc::ReadonlyAt(i), READONLY_UNSORTED));
    }
    if let Some(i) = o.readonly.iter().position(|r| o.owned.binary_search(r).is_ok()) {
        return Some((Loc::ReadonlyAt(i), READONLY_OWNED));
    }
    if let Some((i, what)) = super::transform::rebuilt_violation(o) {
        return Some((Loc::RebuiltAt(i), what));
    }
    None
}

/// The version a value is written in: 7 when `forwarders` is not empty,
/// else 6 when `existing_openings` is
/// not empty (WP-223), else 5 when `tokens` is not empty (WP-154 §5.1),
/// else 4 when `existing` or `existing_local` is not empty (WP-144), else 3
/// when its files have a `rebuilt` entry (WP-118 R5.4), else 2.
pub(super) fn version_of(x: &Declared) -> u32 {
    if !x.forwarders().is_empty() {
        Declared::VERSION
    } else if !x.existing_openings().is_empty() {
        6
    } else if !x.tokens().is_empty() {
        5
    } else if !x.existing().is_empty() || !x.existing_local().is_empty() {
        4
    } else if x.files().is_some_and(|o| !o.rebuilt.is_empty()) {
        3
    } else {
        2
    }
}

/// The four lists are checked by the constructors; what is left is
/// [`violation`], as a value written now (version 2, 3, 4 or 5, by the
/// value) is read.
pub(super) fn check(x: &Declared) -> std::result::Result<(), (String, &'static str)> {
    violation(x, version_of(x)).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(x: &Declared, extras: &[Extra<'_>]) -> Vec<u8> {
    encode_as(x, extras, version_of(x))
}

/// The file in `version`'s layout: version 1 has no `kept` and no `files`
/// (a value read from a version 1 file has neither), so that `undump` of
/// a version 1 file's `dump` gives its bytes back; version 3 has
/// `rebuilt` after `readonly` (WP-118); version 4 adds `existing` and
/// `existing_local` after `files` (WP-144); version 5 adds `tokens` after
/// `existing_local` (WP-154).
pub(super) fn encode_as(x: &Declared, extras: &[Extra<'_>], version: u32) -> Vec<u8> {
    let mut e = Encoder::new();
    let rules = x.rules().rules();
    e.count(rules.len());
    for rule in rules {
        rule.encode(&mut e);
    }
    for list in [x.changed(), x.created(), x.removed()] {
        e.count(list.len());
        for key in list {
            e.digest(key);
        }
    }
    if version >= 2 {
        e.count(x.kept().len());
        for key in x.kept() {
            e.digest(key);
        }
        match x.files() {
            None => {
                e.u8(0);
            }
            Some(o) => {
                e.u8(1);
                let lists: &[&Vec<Vec<u8>>] = if version >= 3 {
                    &[&o.owned, &o.readonly, &o.rebuilt]
                } else {
                    &[&o.owned, &o.readonly]
                };
                for list in lists {
                    e.count(list.len());
                    for path in *list {
                        e.bytes(path);
                    }
                }
            }
        }
    }
    if version >= 4 {
        e.count(x.existing().len());
        for key in x.existing() {
            e.digest(key);
        }
        e.count(x.existing_local().len());
        for entry in x.existing_local() {
            e.digest(&entry.key).bytes(&entry.file);
        }
    }
    if version >= 5 {
        e.count(x.tokens().len());
        for t in x.tokens() {
            e.bytes(&t.file).uv(t.lo).uv(t.hi).bytes(&t.was).bytes(&t.now);
        }
    }
    if version >= 6 {
        e.count(x.existing_openings().len());
        for entry in x.existing_openings() {
            e.digest(&entry.key).bytes(&entry.file);
        }
    }
    if version >= 7 {
        e.count(x.forwarders().len());
        for f in x.forwarders() {
            f.encode(&mut e);
        }
    }
    seal(Declared::KIND, version, &[(DECLARED, e.as_bytes())], extras)
}

/// The declared changes, the unknown ignorable sections and the content id.
/// The section's fields are read first, then the order of each list is
/// checked in field order (`spec/model.md` §5.4 steps 3 and 4).
pub(super) fn decode(bytes: &[u8]) -> Result<(Declared, Vec<Extra<'_>>, Digest)> {
    decode_versioned(bytes).map(|(x, extras, id, _)| (x, extras, id))
}

/// [`decode`], with the file's version.
pub(super) fn decode_versioned(bytes: &[u8]) -> Result<(Declared, Vec<Extra<'_>>, Digest, u32)> {
    let opened = open(bytes, Declared::KIND, Declared::VERSION, [DECLARED])?;
    let [section] = opened.sections;
    let mut d = super::required(section, opened.end, "declared changes have no declared section")?;
    let mut rule_at = Vec::new();
    let rules = dec_list(&mut d, Some(&mut rule_at), Rule::decode)?;
    let mut list_at: [Vec<usize>; 3] = Default::default();
    let [a0, a1, a2] = &mut list_at;
    let changed = dec_list(&mut d, Some(a0), Decoder::digest)?;
    let created = dec_list(&mut d, Some(a1), Decoder::digest)?;
    let removed = dec_list(&mut d, Some(a2), Decoder::digest)?;
    let mut o = Offsets {
        files: opened.end,
        tokens: opened.end,
        existing_openings: opened.end,
        forwarders: opened.end,
        ..Offsets::default()
    };
    let (kept, files) = if opened.version >= 2 {
        let kept = dec_list(&mut d, Some(&mut o.kept_at), Decoder::digest)?;
        o.files = d.offset();
        let files = dec_opt(&mut d, |d| {
            o.owned = d.offset();
            let owned = dec_list(d, Some(&mut o.owned_at), |d| Ok(d.bytes()?.to_vec()))?;
            let readonly = dec_list(d, Some(&mut o.readonly_at), |d| Ok(d.bytes()?.to_vec()))?;
            o.rebuilt = d.offset();
            let rebuilt = if opened.version >= 3 {
                dec_list(d, Some(&mut o.rebuilt_at), |d| Ok(d.bytes()?.to_vec()))?
            } else {
                Vec::new()
            };
            Ok(Ownership { owned, readonly, rebuilt })
        })?;
        (kept, files)
    } else {
        (Vec::new(), None)
    };
    let (existing, existing_local) = if opened.version >= 4 {
        o.existing = d.offset();
        let existing = dec_list(&mut d, Some(&mut o.existing_at), Decoder::digest)?;
        o.existing_local = d.offset();
        let existing_local = dec_list(&mut d, Some(&mut o.existing_local_at), |d| {
            let key = d.digest()?;
            o.existing_local_file_at.push(d.offset());
            let file = d.bytes()?.to_vec();
            Ok(ExistingLocal { key, file })
        })?;
        (existing, existing_local)
    } else {
        (Vec::new(), Vec::new())
    };
    let tokens = if opened.version >= 5 {
        o.tokens = d.offset();
        dec_list(&mut d, Some(&mut o.token_at), |d| {
            Ok(Token {
                file: d.bytes()?.to_vec(),
                lo: d.uv()?,
                hi: d.uv()?,
                was: d.bytes()?.to_vec(),
                now: d.bytes()?.to_vec(),
            })
        })?
    } else {
        Vec::new()
    };
    let existing_openings = decode_openings(&mut d, &mut o, opened.version)?;
    let forwarders = if opened.version >= 7 {
        o.forwarders = d.offset();
        dec_list(&mut d, Some(&mut o.forwarder_at), |d| {
            Ok(Forwarder { scope: d.digest()?, qualifier: d.digest()?, name: Name::decode(d)? })
        })?
    } else {
        Vec::new()
    };
    d.finish()?;

    let rules =
        RuleTable::from_sorted(rules).map_err(|(i, e)| malformed(rule_at[i], sort_what(e)))?;
    for (k, list) in [&changed, &created, &removed].into_iter().enumerate() {
        if let Some(i) = first_not_ascending(list) {
            return Err(malformed(list_at[k][i], LISTS[k].1));
        }
    }
    o.first_rule = rule_at.first().copied().unwrap_or(opened.end);
    let x = Declared::from_checked(
        rules,
        [changed, created, removed, kept],
        files,
        existing,
        existing_local,
        tokens,
        existing_openings,
        forwarders,
    );
    if let Some((l, what)) = violation(&x, opened.version) {
        return Err(malformed(o.of(l), what));
    }
    Ok((x, opened.extras, opened.content_id, opened.version))
}

fn decode_openings(
    d: &mut Decoder<'_>,
    o: &mut Offsets,
    version: u32,
) -> Result<Vec<ExistingOpening>> {
    if version < 6 {
        return Ok(Vec::new());
    }
    o.existing_openings = d.offset();
    dec_list(d, Some(&mut o.existing_opening_at), |d| {
        let key = d.digest()?;
        o.existing_opening_file_at.push(d.offset());
        let file = d.bytes()?.to_vec();
        Ok(ExistingOpening { key, file })
    })
}

/// The offsets [`violation`]'s locations name in a binary file.
#[derive(Default)]
struct Offsets {
    first_rule: usize,
    kept_at: Vec<usize>,
    files: usize,
    owned: usize,
    owned_at: Vec<usize>,
    readonly_at: Vec<usize>,
    rebuilt: usize,
    rebuilt_at: Vec<usize>,
    existing: usize,
    existing_at: Vec<usize>,
    existing_local: usize,
    existing_local_at: Vec<usize>,
    existing_local_file_at: Vec<usize>,
    tokens: usize,
    token_at: Vec<usize>,
    existing_openings: usize,
    existing_opening_at: Vec<usize>,
    existing_opening_file_at: Vec<usize>,
    forwarders: usize,
    forwarder_at: Vec<usize>,
}

impl Offsets {
    fn of(&self, l: Loc) -> usize {
        match l {
            Loc::FirstRule => self.first_rule,
            Loc::KeptAt(i) => self.kept_at[i],
            Loc::Files => self.files,
            Loc::Owned => self.owned,
            Loc::OwnedAt(i) => self.owned_at[i],
            Loc::ReadonlyAt(i) => self.readonly_at[i],
            Loc::Rebuilt => self.rebuilt,
            Loc::RebuiltAt(i) => self.rebuilt_at[i],
            Loc::Existing => self.existing,
            Loc::ExistingAt(i) => self.existing_at[i],
            Loc::ExistingLocal => self.existing_local,
            Loc::ExistingLocalAt(i) => self.existing_local_at[i],
            Loc::ExistingLocalFileAt(i) => self.existing_local_file_at[i],
            Loc::Tokens => self.tokens,
            Loc::TokenAt(i) => self.token_at[i],
            Loc::ExistingOpenings => self.existing_openings,
            Loc::ExistingOpeningAt(i) => self.existing_opening_at[i],
            Loc::ExistingOpeningFileAt(i) => self.existing_opening_file_at[i],
            Loc::Forwarders => self.forwarders,
            Loc::ForwarderAt(i) => self.forwarder_at[i],
        }
    }
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 1] = [SectionName { id: DECLARED, name: "declared", required: true }];

/// `"root"`, `"c_linkage"`, `"builtin"` or `{ "unit": <digest> }`.
pub(super) fn json_parent(p: &Parent) -> Value {
    match p {
        Parent::Root => Value::Str("root".to_owned()),
        Parent::CLinkage => Value::Str("c_linkage".to_owned()),
        Parent::Builtin => Value::Str("builtin".to_owned()),
        Parent::Unit(id) => object(vec![("unit", json_digest(id))]),
    }
}

pub(super) fn read_parent(v: &Value, at: &At<'_>) -> JResult<Parent> {
    match v {
        Value::Str(s) => match s.as_str() {
            "root" => Ok(Parent::Root),
            "c_linkage" => Ok(Parent::CLinkage),
            "builtin" => Ok(Parent::Builtin),
            "unit" => Err(at.error("a unit parent is written {\"unit\": <digest>}")),
            _ => Err(at.error(
                "expected one of \"root\", \"c_linkage\", \"builtin\", {\"unit\": <digest>}",
            )),
        },
        Value::Object(_) => {
            let [id] = read_record(v, at, ["unit"])?;
            Ok(Parent::Unit(read_digest(id, &at.key("unit"))?))
        }
        _ => Err(at.error("wrong type: expected a string or an object")),
    }
}

/// A form without a value is its name as a string (`"constructor"`); a
/// form with one is a one-member object (`{ "identifier": "f" }`).
pub(super) fn json_name(n: &Name) -> Value {
    let value = match n {
        Name::Identifier(b) | Name::LiteralOperator(b) => json_bytes(b),
        Name::Conversion(t) => json_digest(t),
        Name::Operator(x)
        | Name::Local(x)
        | Name::UnnamedOrdinal(x)
        | Name::Property(x)
        | Name::Parameter(x)
        | Name::Substitution(x) => json_uv(*x),
        Name::UnnamedBy(inner) => json_name(inner),
        Name::Constructor
        | Name::Destructor
        | Name::DeductionGuide
        | Name::Anonymous
        | Name::Content
        | Name::Order
        | Name::Operands => return Value::Str(n.form().to_owned()),
    };
    object(vec![(n.form(), value)])
}

fn has_value(form: &str) -> bool {
    matches!(
        form,
        "identifier"
            | "operator"
            | "conversion"
            | "literal_operator"
            | "local"
            | "unnamed_by"
            | "unnamed_ordinal"
            | "property"
            | "parameter"
            | "substitution"
    )
}

const NAME_EXPECTED: &str = "expected a Name form of digest-kinds §3.2";

pub(super) fn read_name(v: &Value, at: &At<'_>) -> JResult<Name> {
    read_name_at(v, at, 0)
}

/// A name inside `wrappers` `unnamed_by`.
fn read_name_at(v: &Value, at: &At<'_>, wrappers: usize) -> JResult<Name> {
    match v {
        Value::Str(s) => match s.as_str() {
            "constructor" => Ok(Name::Constructor),
            "destructor" => Ok(Name::Destructor),
            "deduction_guide" => Ok(Name::DeductionGuide),
            "anonymous" => Ok(Name::Anonymous),
            "content" => Ok(Name::Content),
            "order" => Ok(Name::Order),
            "operands" => Ok(Name::Operands),
            form if has_value(form) => {
                Err(at.error(format!("the form {form} is written {{\"{form}\": <value>}}")))
            }
            _ => Err(at.error(NAME_EXPECTED)),
        },
        Value::Object(members) => {
            let [(form, value)] = members.as_slice() else {
                return Err(at.error("a Name with a value is an object with exactly one member"));
            };
            let here = at.key(form);
            if !NAME_FORMS.contains(&form.as_str()) {
                return Err(here.error(NAME_EXPECTED));
            }
            if !has_value(form) {
                return Err(here.error(format!("the form {form} has no value: write \"{form}\"")));
            }
            Ok(match form.as_str() {
                "identifier" => Name::Identifier(read_bytes(value, &here)?),
                "operator" => match read_uv(value, &here)? {
                    0 => return Err(here.error(OPERATOR_ZERO)),
                    n => Name::Operator(n),
                },
                "conversion" => Name::Conversion(read_digest(value, &here)?),
                "literal_operator" => Name::LiteralOperator(read_bytes(value, &here)?),
                "local" => Name::Local(read_uv(value, &here)?),
                "unnamed_by" => {
                    if wrappers == UNNAMED_BY_MAX {
                        return Err(at.error(TOO_DEEP));
                    }
                    Name::UnnamedBy(Box::new(read_name_at(value, &here, wrappers + 1)?))
                }
                "unnamed_ordinal" => Name::UnnamedOrdinal(read_uv(value, &here)?),
                "property" => Name::Property(read_uv(value, &here)?),
                "parameter" => Name::Parameter(read_uv(value, &here)?),
                "substitution" => Name::Substitution(read_uv(value, &here)?),
                _ => unreachable!("has_value lists every form with a value"),
            })
        }
        _ => Err(at.error("wrong type: expected a string or an object")),
    }
}

pub(super) fn json_rule(r: &Rule) -> Value {
    object(
        RULE_FIELDS
            .into_iter()
            .zip([
                json_parent(&r.parent),
                json_enum(r.kind),
                json_name(&r.name),
                json_opt(r.disc.as_ref(), json_digest),
                json_parent(&r.to_parent),
                json_name(&r.to_name),
            ])
            .collect(),
    )
}

pub(super) fn read_rule(v: &Value, at: &At<'_>) -> JResult<Rule> {
    let [parent, kind, name, disc, to_parent, to_name] = read_record(v, at, RULE_FIELDS)?;
    Ok(Rule {
        parent: read_parent(parent, &at.key(RULE_FIELDS[0]))?,
        kind: read_enum(kind, &at.key(RULE_FIELDS[1]))?,
        name: read_name(name, &at.key(RULE_FIELDS[2]))?,
        disc: read_opt(disc, &at.key(RULE_FIELDS[3]), read_digest)?,
        to_parent: read_parent(to_parent, &at.key(RULE_FIELDS[4]))?,
        to_name: read_name(to_name, &at.key(RULE_FIELDS[5]))?,
    })
}

fn json_keys(list: &[Digest]) -> Value {
    Value::Array(list.iter().map(json_digest).collect())
}

fn json_token(t: &Token) -> Value {
    object(
        TOKEN_FIELDS
            .into_iter()
            .zip([
                json_bytes(&t.file),
                json_uv(t.lo),
                json_uv(t.hi),
                json_bytes(&t.was),
                json_bytes(&t.now),
            ])
            .collect(),
    )
}

fn read_token(v: &Value, at: &At<'_>) -> JResult<Token> {
    let [file, lo, hi, was, now] = read_record(v, at, TOKEN_FIELDS)?;
    Ok(Token {
        file: read_bytes(file, &at.key("file"))?,
        lo: read_uv(lo, &at.key("lo"))?,
        hi: read_uv(hi, &at.key("hi"))?,
        was: read_bytes(was, &at.key("was"))?,
        now: read_bytes(now, &at.key("now"))?,
    })
}

fn json_forwarder(f: &Forwarder) -> Value {
    object(vec![
        ("scope", json_digest(&f.scope)),
        ("qualifier", json_digest(&f.qualifier)),
        ("name", json_name(&f.name)),
    ])
}

fn read_forwarder(v: &Value, at: &At<'_>) -> JResult<Forwarder> {
    let [scope, qualifier, name] = read_record(v, at, FORWARDER_FIELDS)?;
    Ok(Forwarder {
        scope: read_digest(scope, &at.key("scope"))?,
        qualifier: read_digest(qualifier, &at.key("qualifier"))?,
        name: read_name(name, &at.key("name"))?,
    })
}

pub(super) fn render(x: &Declared, extras: &[Extra<'_>]) -> Value {
    render_as(x, extras, version_of(x))
}

/// The rendering in `version`'s layout (see [`encode_as`]).
pub(super) fn render_as(x: &Declared, extras: &[Extra<'_>], version: u32) -> Value {
    let mut declared: Vec<(&str, Value)> = FIELDS_V2
        .into_iter()
        .zip([
            Value::Array(x.rules().rules().iter().map(json_rule).collect()),
            json_keys(x.changed()),
            json_keys(x.created()),
            json_keys(x.removed()),
            json_keys(x.kept()),
            json_opt(x.files(), |o| {
                let list = |l: &[Vec<u8>]| Value::Array(l.iter().map(|p| json_bytes(p)).collect());
                let mut files = vec![("owned", list(&o.owned)), ("readonly", list(&o.readonly))];
                if version >= 3 {
                    files.push(("rebuilt", list(&o.rebuilt)));
                }
                object(files)
            }),
        ])
        .collect();
    if version < 2 {
        declared.truncate(FIELDS.len());
    } else if version >= 4 {
        declared.push(("existing", json_keys(x.existing())));
        declared.push((
            "existing_local",
            Value::Array(
                x.existing_local()
                    .iter()
                    .map(|e| {
                        object(vec![("key", json_digest(&e.key)), ("file", json_bytes(&e.file))])
                    })
                    .collect(),
            ),
        ));
        if version >= 5 {
            declared.push(("tokens", Value::Array(x.tokens().iter().map(json_token).collect())));
        }
        if version >= 6 {
            declared.push((
                "existing_openings",
                Value::Array(
                    x.existing_openings()
                        .iter()
                        .map(|e| {
                            object(vec![
                                ("key", json_digest(&e.key)),
                                ("file", json_bytes(&e.file)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
    }
    if version >= 7 {
        declared.push((
            "forwarders",
            Value::Array(x.forwarders().iter().map(json_forwarder).collect()),
        ));
    }
    render_container(Declared::KIND, version, &NAMES, vec![("declared", object(declared))], extras)
}

/// The declared changes and the unknown ignorable sections of a JSON
/// rendering. The same checks as the binary reader, in the same order,
/// with the same messages, at JSON paths.
pub(super) fn read(v: &Value) -> JResult<(Declared, OwnedExtras)> {
    read_versioned(v).map(|(x, extras, _)| (x, extras))
}

/// [`read`], with the rendering's version.
#[allow(clippy::too_many_lines, reason = "one block per versioned field of spec/verify.md §2")]
pub(super) fn read_versioned(v: &Value) -> JResult<(Declared, OwnedExtras, u32)> {
    let s = read_container(v, Declared::KIND, Declared::VERSION, &NAMES)?;
    let [Some(section)] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("declared");
    let (rules, changed, created, removed, v2, v4, v5_tokens, v6_openings, v7) = if s.version >= 6 {
        let (fields, forwarders) = if s.version >= 7 {
            let [
                rules,
                changed,
                created,
                removed,
                kept,
                files,
                existing,
                existing_local,
                tokens,
                openings,
                forwarders,
            ] = read_record(section, &at, FIELDS_V7)?;
            (
                [
                    rules,
                    changed,
                    created,
                    removed,
                    kept,
                    files,
                    existing,
                    existing_local,
                    tokens,
                    openings,
                ],
                Some(forwarders),
            )
        } else {
            (read_record(section, &at, FIELDS_V6)?, None)
        };
        let [
            rules,
            changed,
            created,
            removed,
            kept,
            files,
            existing,
            existing_local,
            tokens,
            existing_openings,
        ] = fields;
        (
            rules,
            changed,
            created,
            removed,
            Some((kept, files)),
            Some((existing, existing_local)),
            Some(tokens),
            Some(existing_openings),
            forwarders,
        )
    } else if s.version >= 5 {
        let [rules, changed, created, removed, kept, files, existing, existing_local, tokens] =
            read_record(section, &at, FIELDS_V5)?;
        (
            rules,
            changed,
            created,
            removed,
            Some((kept, files)),
            Some((existing, existing_local)),
            Some(tokens),
            None,
            None,
        )
    } else if s.version >= 4 {
        let [rules, changed, created, removed, kept, files, existing, existing_local] =
            read_record(section, &at, FIELDS_V4)?;
        (
            rules,
            changed,
            created,
            removed,
            Some((kept, files)),
            Some((existing, existing_local)),
            None,
            None,
            None,
        )
    } else if s.version >= 2 {
        let [rules, changed, created, removed, kept, files] = read_record(section, &at, FIELDS_V2)?;
        (rules, changed, created, removed, Some((kept, files)), None, None, None, None)
    } else {
        let [rules, changed, created, removed] = read_record(section, &at, FIELDS)?;
        (rules, changed, created, removed, None, None, None, None, None)
    };
    let rules_at = at.key("rules");
    let rules = read_list(rules, &rules_at, read_rule)?;
    let lists_at = LISTS.map(|(name, _)| at.key(name));
    let changed = read_list(changed, &lists_at[0], read_digest)?;
    let created = read_list(created, &lists_at[1], read_digest)?;
    let removed = read_list(removed, &lists_at[2], read_digest)?;
    let (kept, files) = match v2 {
        None => (Vec::new(), None),
        Some((kept, files)) => {
            let kept = read_list(kept, &at.key("kept"), read_digest)?;
            let files = read_opt(files, &at.key("files"), |v, at| {
                let (owned, readonly, rebuilt) = if s.version >= 3 {
                    let [owned, readonly, rebuilt] =
                        read_record(v, at, ["owned", "readonly", "rebuilt"])?;
                    (owned, readonly, Some(rebuilt))
                } else {
                    let [owned, readonly] = read_record(v, at, ["owned", "readonly"])?;
                    (owned, readonly, None)
                };
                Ok(Ownership {
                    owned: read_list(owned, &at.key("owned"), read_bytes)?,
                    readonly: read_list(readonly, &at.key("readonly"), read_bytes)?,
                    rebuilt: match rebuilt {
                        Some(r) => read_list(r, &at.key("rebuilt"), read_bytes)?,
                        None => Vec::new(),
                    },
                })
            })?;
            (kept, files)
        }
    };
    let (existing, existing_local) = match v4 {
        None => (Vec::new(), Vec::new()),
        Some((existing, existing_local)) => {
            let existing = read_list(existing, &at.key("existing"), read_digest)?;
            let existing_local = read_list(existing_local, &at.key("existing_local"), |v, at| {
                let [key, file] = read_record(v, at, ["key", "file"])?;
                Ok(ExistingLocal {
                    key: read_digest(key, &at.key("key"))?,
                    file: read_bytes(file, &at.key("file"))?,
                })
            })?;
            (existing, existing_local)
        }
    };
    let tokens = match v5_tokens {
        None => Vec::new(),
        Some(t) => read_list(t, &at.key("tokens"), read_token)?,
    };
    let existing_openings = match v6_openings {
        None => Vec::new(),
        Some(o) => read_list(o, &at.key("existing_openings"), |v, at| {
            let [key, file] = read_record(v, at, ["key", "file"])?;
            Ok(ExistingOpening {
                key: read_digest(key, &at.key("key"))?,
                file: read_bytes(file, &at.key("file"))?,
            })
        })?,
    };
    let forwarders = v7
        .map(|f| read_list(f, &at.key("forwarders"), read_forwarder))
        .transpose()?
        .unwrap_or_default();

    let rules =
        RuleTable::from_sorted(rules).map_err(|(i, e)| rules_at.index(i).error(sort_what(e)))?;
    for (k, list) in [&changed, &created, &removed].into_iter().enumerate() {
        if let Some(i) = first_not_ascending(list) {
            return Err(lists_at[k].index(i).error(LISTS[k].1));
        }
    }
    let x = Declared::from_checked(
        rules,
        [changed, created, removed, kept],
        files,
        existing,
        existing_local,
        tokens,
        existing_openings,
        forwarders,
    );
    if let Some((l, what)) = violation(&x, s.version) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((x, s.extras, s.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn violation_refuses_existing_in_v2_and_v3() {
        let r = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        };
        let o = Ownership {
            owned: vec![b"/src".to_vec()],
            readonly: Vec::new(),
            rebuilt: vec![b"/src/gen".to_vec()],
        };
        let x = Declared::new(vec![r], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(o))
            .with_existing(vec![Digest([1; 32])], vec![])
            .unwrap();
        assert_eq!(
            violation(&x, 3).map(|(l, m)| (l.path(), m)),
            Some(("sections.declared.existing[0]".into(), V3_EXISTING))
        );
        let x2 = Declared::new(x.rules().rules().to_vec(), vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(Ownership {
                owned: vec![b"/src".to_vec()],
                readonly: Vec::new(),
                rebuilt: Vec::new(),
            }))
            .with_existing(vec![Digest([1; 32])], vec![])
            .unwrap();
        assert_eq!(
            violation(&x2, 2).map(|(l, m)| (l.path(), m)),
            Some(("sections.declared.existing[0]".into(), V2_EXISTING))
        );
    }

    #[test]
    fn violation_refuses_tokens_before_v5() {
        let tok = Token {
            file: b"/src/a.h".to_vec(),
            lo: 0,
            hi: 1,
            was: b"f".to_vec(),
            now: b"h".to_vec(),
        };
        let r = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        };
        let x2 = Declared::none().with_tokens(vec![tok.clone()]);
        let x3 = Declared::new(vec![r.clone()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(Ownership {
                owned: vec![b"/src".to_vec()],
                readonly: Vec::new(),
                rebuilt: vec![b"/src/gen".to_vec()],
            }))
            .with_tokens(vec![tok.clone()]);
        let x4 = Declared::new(vec![r], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(Ownership {
                owned: vec![b"/src".to_vec()],
                readonly: Vec::new(),
                rebuilt: Vec::new(),
            }))
            .with_existing(vec![Digest([1; 32])], vec![])
            .unwrap()
            .with_tokens(vec![tok]);
        for (v, x) in [(2u32, x2), (3, x3), (4, x4)] {
            assert_eq!(
                violation(&x, v).map(|(l, m)| (l.path(), m)),
                Some(("sections.declared.tokens[0]".into(), V4_TOKEN)),
                "v{v}"
            );
        }
    }

    #[test]
    fn violation_refuses_existing_openings_before_v6() {
        let r = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        };
        let o2 = Ownership { owned: vec![b"/src".to_vec()], readonly: vec![], rebuilt: vec![] };
        let o3 = Ownership {
            owned: vec![b"/src".to_vec()],
            readonly: vec![],
            rebuilt: vec![b"/src/gen".to_vec()],
        };
        let open = vec![ExistingOpening { key: Digest([1; 32]), file: b"/src/a.cpp".to_vec() }];
        let tok = Token {
            file: b"/src/a.h".to_vec(),
            lo: 0,
            hi: 1,
            was: b"f".to_vec(),
            now: b"h".to_vec(),
        };
        let x2 = Declared::new(vec![r.clone()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(o2.clone()))
            .with_existing_openings(open.clone())
            .unwrap();
        let x3 = Declared::new(vec![r.clone()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(o3))
            .with_existing_openings(open.clone())
            .unwrap();
        let x4 = Declared::new(vec![r.clone()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(o2.clone()))
            .with_existing(vec![Digest([2; 32])], vec![])
            .unwrap()
            .with_existing_openings(open.clone())
            .unwrap();
        let x5 = Declared::new(vec![r], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(o2))
            .with_tokens(vec![tok])
            .with_existing_openings(open)
            .unwrap();
        for (v, x) in [(2u32, x2), (3, x3), (4, x4), (5, x5)] {
            assert_eq!(
                violation(&x, v).map(|(l, m)| (l.path(), m)),
                Some(("sections.declared.existing_openings[0]".into(), V5_EXISTING_OPENINGS)),
                "v{v}"
            );
        }
    }
}
