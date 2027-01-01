//! The overlay, kind `OVLY` (`spec/edits.md` §7.1, `spec/verify.md` §10.1).
//! Work package WP-061 (version 1) and WP-188 (version 2: per-file edit
//! `spans`); the order of checks, the messages and the JSON form are
//! `spec/landed/edits/WP-061.md` §3 and `spec/edits.md` §7.1. The head
//! obligations are WP-385's critical section `heads`, present only when
//! there is one (`spec/landed/verify/WP-385.md`): an overlay without one is
//! byte for byte what it was, and a reader that predates them rejects an
//! overlay with one (an unknown critical section) rather than dropping it.

use crate::Digest;
use crate::json::Value;
use crate::overlay::{
    Content, HeadMember, HeadObligation, Obligation, Overlay, OverlayFile, OverlaySpan,
    SpellingRole,
};
use crate::transform::is_file_path;
use crate::wire::{Decoder, Encoder};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, json_uv, malformed, read_bool, read_bytes,
    read_digest, read_list, read_record, read_uv,
};
use super::edits::record;
use super::residue;
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

pub(super) mod one_reader;

/// The section id (§7.1).
const OVERLAY: u64 = 1;
/// The head obligations (WP-385): critical, written only when not empty.
const HEADS: u64 = 2;
/// Accepted migration residue: critical, written only when not empty.
const RESIDUE: u64 = residue::OVERLAY_ID;
/// D-1 role requirements must not be dropped by an older reader.
const SPELLING_ROLES: u64 = 4;

/// The version an overlay is written in: version 2 iff any file carries
/// `spans`, else version 1 (preserving version 1 bytes and content ids).
fn version_of(x: &Overlay) -> u32 {
    if x.has_spans() { Overlay::VERSION } else { 1 }
}

#[derive(Clone, Copy, Debug)]
enum Loc {
    Files,
    File(usize),
    Span(usize, usize),
    Spelling(usize),
    Head(usize),
    Member(usize, usize),
    Residue(usize),
    SpellingRole(usize),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.overlay";
        match self {
            Loc::Files => format!("{S}.files"),
            Loc::File(i) => format!("{S}.files[{i}]"),
            Loc::Span(i, j) => format!("{S}.files[{i}].spans[{j}]"),
            Loc::Spelling(i) => format!("{S}.spellings[{i}]"),
            Loc::Head(i) => format!("sections.heads[{i}]"),
            Loc::Member(i, j) => format!("sections.heads[{i}].members[{j}]"),
            Loc::Residue(i) => format!("sections.residue[{i}]"),
            Loc::SpellingRole(i) => format!("sections.spelling_roles[{i}]"),
        }
    }
}

/// The first violation, each rule over its whole list before the next:
/// `files` not empty, canonical paths of files, strictly ascending by path;
/// version/spans rules (`OVLY` v2: spans in bounds, non-empty in at least one
/// coordinate, strictly ascending and disjoint in both coordinates);
/// `spellings` strictly ascending, each `file` an index of `files`,
/// `lo < hi <= post.size`; `heads` strictly ascending by `(file, hi)`, each
/// `file` an index of `files`, `0 < hi <= post.size`, its members not
/// empty, each `ident` not empty, strictly ascending by `(ident, key)`.
fn violation(x: &Overlay, version: u32) -> Option<(Loc, &'static str)> {
    if x.files.is_empty() {
        return Some((Loc::Files, "an overlay has no file"));
    }
    if let Some(i) = x.files.iter().position(|f| !is_file_path(&f.path)) {
        return Some((Loc::File(i), super::editset::path_what(&x.files[i].path)));
    }
    if let Some(i) = (1..x.files.len()).find(|&i| x.files[i - 1].path >= x.files[i].path) {
        return Some((Loc::File(i), "files are not strictly ascending by path"));
    }
    if version == 1
        && let Some(i) = x.files.iter().position(|f| !f.spans.is_empty())
    {
        return Some((Loc::Span(i, 0), "a version 1 container has a span"));
    }
    if version >= 2 && !x.has_spans() {
        return Some((Loc::Files, "a version 2 container has no span"));
    }
    for (i, f) in x.files.iter().enumerate() {
        for (j, s) in f.spans.iter().enumerate() {
            if s.pre_lo > s.pre_hi || s.pre_hi > f.pre.size {
                return Some((Loc::Span(i, j), "a span's pre range is inverted or past pre.size"));
            }
            if s.post_lo > s.post_hi || s.post_hi > f.post.size {
                return Some((
                    Loc::Span(i, j),
                    "a span's post range is inverted or past post.size",
                ));
            }
            if s.pre_lo == s.pre_hi && s.post_lo == s.post_hi {
                return Some((Loc::Span(i, j), "a span is empty in both coordinates"));
            }
            if j > 0 {
                let prev = f.spans[j - 1];
                let pre_ok =
                    prev.pre_hi <= s.pre_lo && (prev.pre_lo, prev.pre_hi) < (s.pre_lo, s.pre_hi);
                let post_ok = prev.post_hi <= s.post_lo
                    && (prev.post_lo, prev.post_hi) < (s.post_lo, s.post_hi);
                if !pre_ok || !post_ok {
                    return Some((
                        Loc::Span(i, j),
                        "spans are not strictly ascending and disjoint in both coordinates",
                    ));
                }
            }
        }
    }
    let s = &x.spellings;
    if let Some(i) = (1..s.len()).find(|&i| s[i - 1] >= s[i]) {
        return Some((
            Loc::Spelling(i),
            "spellings are not strictly ascending by (file, lo, hi, key)",
        ));
    }
    let size = |o: &Obligation| {
        usize::try_from(o.file).ok().and_then(|i| x.files.get(i)).map(|f| f.post.size)
    };
    if let Some(i) = s.iter().position(|o| size(o).is_none()) {
        return Some((Loc::Spelling(i), "an obligation's file is not the index of a file"));
    }
    if let Some(i) = s.iter().position(|o| !(o.lo < o.hi && size(o).is_some_and(|n| o.hi <= n))) {
        return Some((
            Loc::Spelling(i),
            "an obligation's range is empty or not within its post-image",
        ));
    }
    let h = &x.heads;
    if let Some(i) = (1..h.len()).find(|&i| (h[i - 1].file, h[i - 1].hi) >= (h[i].file, h[i].hi)) {
        return Some((Loc::Head(i), "heads are not strictly ascending by (file, hi)"));
    }
    let post = |o: &HeadObligation| {
        usize::try_from(o.file).ok().and_then(|i| x.files.get(i)).map(|f| f.post.size)
    };
    if let Some(i) = h.iter().position(|o| post(o).is_none()) {
        return Some((Loc::Head(i), "a head obligation's file is not the index of a file"));
    }
    if let Some(i) = h.iter().position(|o| !(0 < o.hi && post(o).is_some_and(|n| o.hi <= n))) {
        return Some((Loc::Head(i), "a head obligation's end is not within its post-image"));
    }
    if let Some(i) = h.iter().position(|o| o.members.is_empty()) {
        return Some((Loc::Head(i), "a head obligation has no member"));
    }
    for (i, o) in h.iter().enumerate() {
        if let Some(j) = o.members.iter().position(|m| m.ident.is_empty()) {
            return Some((Loc::Member(i, j), "a member's identifier is empty"));
        }
        let m = &o.members;
        if let Some(j) = (1..m.len()).find(|&j| m[j - 1] >= m[j]) {
            return Some((Loc::Member(i, j), "members are not strictly ascending by (ident, key)"));
        }
    }
    role_violation(x).or_else(|| {
        residue::violation(&x.residue, |path| x.find(path).map(|i| x.files[i].pre.size))
            .map(|(i, what)| (Loc::Residue(i), what))
    })
}

fn role_violation(x: &Overlay) -> Option<(Loc, &'static str)> {
    let mut rows = RoleRows::default();
    x.spelling_roles
        .iter()
        .enumerate()
        .find_map(|(i, role)| rows.violation(x, role).map(|what| (Loc::SpellingRole(i), what)))
}

/// The rules of the rows of `spelling_roles`, row by row in their order. Of the rows before
/// it holds the last one only, so a row need not be kept to be checked.
#[derive(Default)]
struct RoleRows {
    last: Option<SpellingRole>,
}

impl RoleRows {
    fn violation(&mut self, x: &Overlay, role: &SpellingRole) -> Option<&'static str> {
        let last = self.last.replace(*role);
        let Some(spelling) = x.spellings.get(role.spelling as usize) else {
            return Some("a role names no ordinary spelling");
        };
        if role.role == SpellingRole::DEFINITION_CANDIDATES && !role.candidate_only {
            return Some("a definition set is a candidate-only obligation");
        }
        // The readers of one place follow each other: its range is looked up once.
        let place = |r: &SpellingRole| (r.spelling, r.pre_lo, r.pre_hi);
        if last.as_ref().map(place) != Some(place(role)) {
            let file = &x.files[spelling.file as usize];
            if role.pre_lo >= role.pre_hi || role.pre_hi > file.pre.size {
                return Some("a role has no pre-image range");
            }
            let range = (spelling.lo, spelling.hi);
            let at = file.spans.partition_point(|s| s.pre_hi <= role.pre_lo);
            let replaced = file.spans.get(at).is_some_and(|s| {
                (s.pre_lo, s.pre_hi) == (role.pre_lo, role.pre_hi)
                    && (s.post_lo, s.post_hi) == range
            });
            let kept = (!file.spans.is_empty() || file.pre == file.post)
                && file.kept_post_range(role.pre_lo, role.pre_hi) == Some(range);
            if !replaced && !kept {
                return Some("a role's range does not land at its spelling");
            }
        }
        if last.is_some_and(|l| (l.spelling, l.observer) >= (role.spelling, role.observer)) {
            return Some("roles are not strictly ascending by spelling and observer");
        }
        None
    }
}

pub(super) fn check(x: &Overlay) -> std::result::Result<(), (String, &'static str)> {
    violation(x, version_of(x)).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(x: &Overlay, extras: &[Extra<'_>]) -> Vec<u8> {
    encode_as(x, extras, version_of(x))
}

pub(super) fn encode_as(x: &Overlay, extras: &[Extra<'_>], version: u32) -> Vec<u8> {
    let mut e = Encoder::new();
    e.digest(&x.edits).count(x.files.len());
    for f in &x.files {
        e.bytes(&f.path)
            .uv(f.pre.size)
            .digest(&f.pre.content)
            .uv(f.post.size)
            .digest(&f.post.content);
        if version >= 2 {
            e.count(f.spans.len());
            for s in &f.spans {
                e.uv(s.pre_lo).uv(s.pre_hi).uv(s.post_lo).uv(s.post_hi);
            }
        }
    }
    e.count(x.spellings.len());
    for o in &x.spellings {
        e.uv(o.file).uv(o.lo).uv(o.hi).digest(&o.key);
    }
    let mut h = Encoder::new();
    let mut re = Encoder::new();
    let mut roles = Encoder::new();
    let mut sections = vec![(OVERLAY, e.as_bytes())];
    if !x.heads.is_empty() {
        h.count(x.heads.len());
        for o in &x.heads {
            h.uv(o.file).uv(o.hi).count(o.members.len());
            for m in &o.members {
                h.bytes(&m.ident).digest(&m.key);
            }
        }
        sections.push((HEADS, h.as_bytes()));
    }
    if !x.residue.is_empty() {
        residue::encode(&mut re, &x.residue);
        sections.push((RESIDUE, re.as_bytes()));
    }
    if !x.spelling_roles.is_empty() {
        roles.count(x.spelling_roles.len());
        for r in &x.spelling_roles {
            roles
                .uv(r.spelling)
                .digest(&r.observer)
                .u8(r.role)
                .uv(r.pre_lo)
                .uv(r.pre_hi)
                .bool(r.candidate_only);
        }
        sections.push((SPELLING_ROLES, roles.as_bytes()));
    }
    seal(Overlay::KIND, version, &sections, extras)
}

fn dec_content(d: &mut Decoder<'_>) -> Result<Content> {
    Ok(Content { size: d.uv()?, content: d.digest()? })
}

/// Where each part of a file is, for the errors.
#[derive(Default)]
struct Offsets {
    files_at: usize,
    files: Vec<usize>,
    spans: Vec<Vec<usize>>,
    spellings: Vec<usize>,
    heads_at: usize,
    heads: Vec<usize>,
    members: Vec<Vec<usize>>,
    residue: Vec<usize>,
    roles: Vec<usize>,
}

impl Offsets {
    fn of(&self, at: Loc) -> usize {
        match at {
            Loc::Files => self.files_at,
            Loc::File(i) => self.files[i],
            Loc::Span(i, j) => self.spans[i][j],
            Loc::Spelling(i) => self.spellings[i],
            Loc::Head(i) => self.heads.get(i).copied().unwrap_or(self.heads_at),
            Loc::Member(i, j) => self.members[i][j],
            Loc::Residue(i) => self.residue[i],
            Loc::SpellingRole(i) => self.roles[i],
        }
    }
}

/// Everything but the roles, from the sections `OVERLAY`, `HEADS` and `RESIDUE`. The rules
/// of [`violation`] are not checked yet.
fn decode_parts(
    version: u32,
    end: usize,
    [section, heads_section, residue_section]: [Option<Decoder<'_>>; 3],
) -> Result<(Overlay, Offsets)> {
    let mut d = super::required(section, end, "overlay has no overlay section")?;
    let edits = d.digest()?;
    let mut at = Offsets { files_at: d.offset(), heads_at: end, ..Offsets::default() };
    let files = dec_list(&mut d, Some(&mut at.files), |d| {
        let path = d.bytes()?.to_vec();
        let pre = dec_content(d)?;
        let post = dec_content(d)?;
        let mut s_offs = Vec::new();
        let spans = if version >= 2 {
            dec_list(d, Some(&mut s_offs), |d| {
                Ok(OverlaySpan {
                    pre_lo: d.uv()?,
                    pre_hi: d.uv()?,
                    post_lo: d.uv()?,
                    post_hi: d.uv()?,
                })
            })?
        } else {
            Vec::new()
        };
        at.spans.push(s_offs);
        Ok(OverlayFile { path, pre, post, spans })
    })?;
    let spellings = dec_list(&mut d, Some(&mut at.spellings), |d| {
        Ok(Obligation { file: d.uv()?, lo: d.uv()?, hi: d.uv()?, key: d.digest()? })
    })?;
    d.finish()?;
    let heads = match heads_section {
        None => Vec::new(),
        Some(mut d) => {
            at.heads_at = d.offset();
            let heads = dec_list(&mut d, Some(&mut at.heads), |d| {
                let (file, hi) = (d.uv()?, d.uv()?);
                let mut m_offs = Vec::new();
                let members = dec_list(d, Some(&mut m_offs), |d| {
                    Ok(HeadMember { ident: d.bytes()?.to_vec(), key: d.digest()? })
                })?;
                at.members.push(m_offs);
                Ok(HeadObligation { file, hi, members })
            })?;
            d.finish()?;
            if heads.is_empty() {
                return Err(malformed(at.heads_at, "a heads section has no head obligation"));
            }
            heads
        }
    };
    let residue = residue::decode(residue_section, &mut at.residue)?;
    Ok((Overlay { edits, files, spellings, heads, spelling_roles: Vec::new(), residue }, at))
}

fn dec_role(d: &mut Decoder<'_>) -> Result<SpellingRole> {
    Ok(SpellingRole {
        spelling: d.uv()?,
        observer: d.digest()?,
        role: d.u8()?,
        pre_lo: d.uv()?,
        pre_hi: d.uv()?,
        candidate_only: d.bool()?,
    })
}

const NO_ROLE: &str = "a spelling_roles section has no role";

/// The overlay, its unknown ignorable sections, its content id, and its container version.
pub(super) fn decode_versioned(bytes: &[u8]) -> Result<(Overlay, Vec<Extra<'_>>, Digest, u32)> {
    let opened =
        open(bytes, Overlay::KIND, Overlay::VERSION, [OVERLAY, HEADS, RESIDUE, SPELLING_ROLES])?;
    let version = opened.version;
    let [section, heads, residue, roles] = opened.sections;
    let (mut x, mut at) = decode_parts(version, opened.end, [section, heads, residue])?;
    if let Some(mut d) = roles {
        let start = d.offset();
        x.spelling_roles = dec_list(&mut d, Some(&mut at.roles), dec_role)?;
        d.finish()?;
        if x.spelling_roles.is_empty() {
            return Err(malformed(start, NO_ROLE));
        }
    }
    if let Some((l, what)) = violation(&x, version) {
        return Err(malformed(at.of(l), what));
    }
    Ok((x, opened.extras, opened.content_id, version))
}

/// The overlay, its unknown ignorable sections and its content id.
pub(super) fn decode(bytes: &[u8]) -> Result<(Overlay, Vec<Extra<'_>>, Digest)> {
    let (x, extras, id, _) = decode_versioned(bytes)?;
    Ok((x, extras, id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 4] = [
    SectionName { id: OVERLAY, name: "overlay", required: true },
    SectionName { id: HEADS, name: "heads", required: false },
    SectionName { id: RESIDUE, name: "residue", required: false },
    SectionName { id: SPELLING_ROLES, name: "spelling_roles", required: false },
];
const FIELDS: [&str; 3] = ["edits", "files", "spellings"];
const FILE_V1: [&str; 3] = ["path", "pre", "post"];
const FILE_V2: [&str; 4] = ["path", "pre", "post", "spans"];
const CONTENT: [&str; 2] = ["size", "content"];
const SPAN: [&str; 4] = ["pre_lo", "pre_hi", "post_lo", "post_hi"];
const OBLIGATION: [&str; 4] = ["file", "lo", "hi", "key"];
const HEAD: [&str; 3] = ["file", "hi", "members"];
const MEMBER: [&str; 2] = ["ident", "key"];
const ROLE: [&str; 6] = ["spelling", "observer", "role", "pre_lo", "pre_hi", "candidate_only"];

fn json_content(c: &Content) -> Value {
    record(CONTENT, [json_uv(c.size), json_digest(&c.content)])
}

fn json_span(s: &OverlaySpan) -> Value {
    record(SPAN, [json_uv(s.pre_lo), json_uv(s.pre_hi), json_uv(s.post_lo), json_uv(s.post_hi)])
}

pub(super) fn render(x: &Overlay, extras: &[Extra<'_>]) -> Value {
    render_as(x, extras, version_of(x))
}

pub(super) fn render_as(x: &Overlay, extras: &[Extra<'_>], version: u32) -> Value {
    let files = x
        .files
        .iter()
        .map(|f| {
            if version >= 2 {
                let spans = f.spans.iter().map(json_span).collect();
                record(
                    FILE_V2,
                    [
                        json_bytes(&f.path),
                        json_content(&f.pre),
                        json_content(&f.post),
                        Value::Array(spans),
                    ],
                )
            } else {
                record(FILE_V1, [json_bytes(&f.path), json_content(&f.pre), json_content(&f.post)])
            }
        })
        .collect();
    let spellings = x
        .spellings
        .iter()
        .map(|o| {
            record(OBLIGATION, [json_uv(o.file), json_uv(o.lo), json_uv(o.hi), json_digest(&o.key)])
        })
        .collect();
    let overlay =
        record(FIELDS, [json_digest(&x.edits), Value::Array(files), Value::Array(spellings)]);
    let mut known = vec![("overlay", overlay)];
    if !x.heads.is_empty() {
        let heads = x
            .heads
            .iter()
            .map(|o| {
                let members = o
                    .members
                    .iter()
                    .map(|m| record(MEMBER, [json_bytes(&m.ident), json_digest(&m.key)]))
                    .collect();
                record(HEAD, [json_uv(o.file), json_uv(o.hi), Value::Array(members)])
            })
            .collect();
        known.push(("heads", Value::Array(heads)));
    }
    if !x.residue.is_empty() {
        known.push(("residue", residue::render(&x.residue)));
    }
    if !x.spelling_roles.is_empty() {
        let roles = x
            .spelling_roles
            .iter()
            .map(|r| {
                record(
                    ROLE,
                    [
                        json_uv(r.spelling),
                        json_digest(&r.observer),
                        json_uv(u64::from(r.role)),
                        json_uv(r.pre_lo),
                        json_uv(r.pre_hi),
                        Value::Bool(r.candidate_only),
                    ],
                )
            })
            .collect();
        known.push(("spelling_roles", Value::Array(roles)));
    }
    render_container(Overlay::KIND, version, &NAMES, known, extras)
}

fn read_content(v: &Value, at: &At<'_>) -> JResult<Content> {
    let [size, content] = read_record(v, at, CONTENT)?;
    Ok(Content {
        size: read_uv(size, &at.key("size"))?,
        content: read_digest(content, &at.key("content"))?,
    })
}

fn read_span(v: &Value, at: &At<'_>) -> JResult<OverlaySpan> {
    let [pre_lo, pre_hi, post_lo, post_hi] = read_record(v, at, SPAN)?;
    Ok(OverlaySpan {
        pre_lo: read_uv(pre_lo, &at.key("pre_lo"))?,
        pre_hi: read_uv(pre_hi, &at.key("pre_hi"))?,
        post_lo: read_uv(post_lo, &at.key("post_lo"))?,
        post_hi: read_uv(post_hi, &at.key("post_hi"))?,
    })
}

/// The overlay, its unknown ignorable sections, and container version from JSON.
pub(super) fn read_versioned(v: &Value) -> JResult<(Overlay, OwnedExtras, u32)> {
    let s = read_container(v, Overlay::KIND, Overlay::VERSION, &NAMES)?;
    let version = s.version;
    let [Some(section), heads, residue, roles] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("overlay");
    let [edits, files, spellings] = read_record(section, &at, FIELDS)?;
    let x = Overlay {
        edits: read_digest(edits, &at.key("edits"))?,
        files: read_list(files, &at.key("files"), |v, at| {
            if version >= 2 {
                let [path, pre, post, spans] = read_record(v, at, FILE_V2)?;
                Ok(OverlayFile {
                    path: read_bytes(path, &at.key("path"))?,
                    pre: read_content(pre, &at.key("pre"))?,
                    post: read_content(post, &at.key("post"))?,
                    spans: read_list(spans, &at.key("spans"), read_span)?,
                })
            } else {
                let [path, pre, post] = read_record(v, at, FILE_V1)?;
                Ok(OverlayFile {
                    path: read_bytes(path, &at.key("path"))?,
                    pre: read_content(pre, &at.key("pre"))?,
                    post: read_content(post, &at.key("post"))?,
                    spans: Vec::new(),
                })
            }
        })?,
        spellings: read_list(spellings, &at.key("spellings"), |v, at| {
            let [file, lo, hi, key] = read_record(v, at, OBLIGATION)?;
            Ok(Obligation {
                file: read_uv(file, &at.key("file"))?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                key: read_digest(key, &at.key("key"))?,
            })
        })?,
        heads: match heads {
            None => Vec::new(),
            Some(v) => read_heads(v, &sections.key("heads"))?,
        },
        spelling_roles: match roles {
            None => Vec::new(),
            Some(v) => {
                let at = sections.key("spelling_roles");
                let roles = read_list(v, &at, |v, at| {
                    let [spelling, observer, role, pre_lo, pre_hi, candidate_only] =
                        read_record(v, at, ROLE)?;
                    let role_at = at.key("role");
                    let role = u8::try_from(read_uv(role, &role_at)?)
                        .map_err(|_| role_at.error("role exceeds u8"))?;
                    Ok(SpellingRole {
                        spelling: read_uv(spelling, &at.key("spelling"))?,
                        observer: read_digest(observer, &at.key("observer"))?,
                        role,
                        pre_lo: read_uv(pre_lo, &at.key("pre_lo"))?,
                        pre_hi: read_uv(pre_hi, &at.key("pre_hi"))?,
                        candidate_only: read_bool(candidate_only, &at.key("candidate_only"))?,
                    })
                })?;
                if roles.is_empty() {
                    return Err(at.error("a spelling_roles section has no role"));
                }
                roles
            }
        },
        residue: residue::read(residue, &sections.key("residue"))?,
    };
    if let Some((l, what)) = violation(&x, version) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((x, s.extras, version))
}

/// The `heads` section: not empty when present (an overlay without head
/// obligations has no such section).
fn read_heads(v: &Value, at: &At<'_>) -> JResult<Vec<HeadObligation>> {
    let heads = read_list(v, at, |v, at| {
        let [file, hi, members] = read_record(v, at, HEAD)?;
        Ok(HeadObligation {
            file: read_uv(file, &at.key("file"))?,
            hi: read_uv(hi, &at.key("hi"))?,
            members: read_list(members, &at.key("members"), |v, at| {
                let [ident, key] = read_record(v, at, MEMBER)?;
                Ok(HeadMember {
                    ident: read_bytes(ident, &at.key("ident"))?,
                    key: read_digest(key, &at.key("key"))?,
                })
            })?,
        })
    })?;
    if heads.is_empty() {
        return Err(at.error("a heads section has no head obligation"));
    }
    Ok(heads)
}

/// The overlay and the unknown ignorable sections of a JSON rendering.
pub(super) fn read(v: &Value) -> JResult<(Overlay, OwnedExtras)> {
    let (x, extras, _) = read_versioned(v)?;
    Ok((x, extras))
}
