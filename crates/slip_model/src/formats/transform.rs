//! The transform request, kind `TRFM` (`spec/edits.md` §3, §2.1). Work
//! package WP-060; the order of checks, offsets and paths are
//! `spec/landed/edits/WP-060.md` §3, the JSON form its §2.

use crate::Digest;
use crate::json::Value;
use crate::transform::{
    BatchClash, Dependent, Ownership, Rename, Script, TargetKind, Transform, TransformKind,
    batch_clash, is_canonical, is_identifier, is_keyword,
};
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest,
    json_enum, json_opt, json_uv, malformed, object, read_bool, read_bytes, read_digest, read_enum,
    read_list, read_opt, read_record, read_uv,
};
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

/// The section id (`spec/edits.md` §3).
const TRANSFORM: u64 = 1;

impl Enumeration for TransformKind {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(TransformKind::Rename, 1, "rename"), (TransformKind::Script, 2, "script")];
    const UNLISTED: &'static str = "unlisted TransformKind value";
    const EXPECTED: &'static str = "expected one of \"rename\", \"script\"";
}

impl Enumeration for TargetKind {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (TargetKind::Any, 0, "any"),
        (TargetKind::Function, 1, "function"),
        (TargetKind::Variable, 2, "variable"),
        (TargetKind::Class, 3, "class"),
        (TargetKind::AnyWithClass, 4, "any_with_class"),
        (TargetKind::Namespace, 5, "namespace"),
    ];
    const UNLISTED: &'static str = "unlisted TargetKind value";
    const EXPECTED: &'static str = "expected one of \"any\", \"function\", \"variable\", \
                                    \"class\", \"any_with_class\", \"namespace\"";
}

impl Enumeration for Dependent {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (Dependent::Offer, 0, "offer"),
        (Dependent::Refuse, 1, "refuse"),
        (Dependent::Leave, 2, "leave"),
    ];
    const UNLISTED: &'static str = "unlisted Dependent value";
    const EXPECTED: &'static str = "expected one of \"offer\", \"refuse\", \"leave\"";
}

impl Dependent {
    /// The name of `spec/edits.md` §3 (`offer`, `refuse`, `leave`), as the command
    /// line spells it.
    pub fn name(self) -> &'static str {
        Enumeration::name(self)
    }

    /// The value the command line's `--dependent <name>` names.
    pub fn from_name(name: &str) -> Option<Dependent> {
        Self::TABLE.iter().find(|(_, _, n)| *n == name).map(|(v, _, _)| *v)
    }
}

/// The first version read: version 2 (`docs/wp/WP-139.md`) added
/// `dependent` to `Rename`, and no reader of version 1 is kept before a
/// release (`spec/edits.md` §3): a version-1 request read as `offer` would
/// be a second encoding of one value, with another content id.
const SINCE: u32 = 2;

/// The version that added `ownership.rebuilt` (WP-118 R5.4).
const SINCE_REBUILT: u32 = 3;

/// The version that added the rename's `free_in` (WP-943).
const SINCE_FREE_IN: u32 = 4;

/// The version that added `batch` (WP-1005).
const SINCE_BATCH: u32 = 5;

/// The message of a version this reader no longer reads.
const OLD_VERSION: &str = "container version older than supported";

/// The version a request is written in (`spec/edits.md` §3, WP-118 R5.4):
/// 3 exactly when `ownership.rebuilt` is not empty, so that a request that
/// declares nothing rebuilt has the bytes and the id it had; and 4, for the
/// same reason, exactly when the rename's `free_in` is not empty (WP-943).
/// Version 4 has the list `rebuilt` too, empty or not. And 5 exactly when
/// `batch` is not empty (WP-1005), with every list of the others.
fn version_of(t: &Transform) -> u32 {
    if !t.batch.is_empty() {
        SINCE_BATCH
    } else if t.rename.as_ref().is_some_and(|r| !r.free_in.is_empty()) {
        SINCE_FREE_IN
    } else if t.ownership.rebuilt.is_empty() {
        SINCE
    } else {
        SINCE_REBUILT
    }
}

// ---------------------------------------------------------------------------
// Invariants

#[derive(Clone, Copy, Debug)]
enum Loc {
    Owned,
    OwnedAt(usize),
    ReadonlyAt(usize),
    /// `ownership.rebuilt` (version 3).
    Rebuilt,
    RebuiltAt(usize),
    Indivisible,
    Rename,
    Target,
    TargetAt(usize),
    NewName,
    /// `rename.free_in` (version 4).
    FreeIn,
    FreeInAt(usize),
    Script,
    /// `batch` (version 5).
    Batch,
    BatchAt(usize),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.transform";
        match self {
            Loc::Owned => format!("{S}.ownership.owned"),
            Loc::OwnedAt(i) => format!("{S}.ownership.owned[{i}]"),
            Loc::ReadonlyAt(i) => format!("{S}.ownership.readonly[{i}]"),
            Loc::Rebuilt => format!("{S}.ownership.rebuilt"),
            Loc::RebuiltAt(i) => format!("{S}.ownership.rebuilt[{i}]"),
            Loc::Indivisible => format!("{S}.indivisible"),
            Loc::Rename => format!("{S}.rename"),
            Loc::Target => format!("{S}.rename.target"),
            Loc::TargetAt(i) => format!("{S}.rename.target[{i}]"),
            Loc::NewName => format!("{S}.rename.new_name"),
            Loc::FreeIn => format!("{S}.rename.free_in"),
            Loc::FreeInAt(i) => format!("{S}.rename.free_in[{i}]"),
            Loc::Script => format!("{S}.script"),
            Loc::Batch => format!("{S}.batch"),
            Loc::BatchAt(i) => format!("{S}.batch[{i}]"),
        }
    }
}

const NOT_CANONICAL: &str = "not a canonical absolute path";

fn first_not_ascending(list: &[Vec<u8>]) -> Option<usize> {
    (1..list.len()).find(|&i| list[i - 1] >= list[i])
}

/// The first violation, in field order (`spec/landed/edits/WP-060.md` §3;
/// the rows of `rebuilt` after those of `readonly`, WP-118 R5.3), for a
/// container of `version`.
fn violation(t: &Transform, version: u32) -> Option<(Loc, &'static str)> {
    let o = &t.ownership;
    if o.owned.is_empty() {
        return Some((Loc::Owned, "owned is empty"));
    }
    if let Some(i) = o.owned.iter().position(|e| !is_canonical(e)) {
        return Some((Loc::OwnedAt(i), NOT_CANONICAL));
    }
    if let Some(i) = first_not_ascending(&o.owned) {
        return Some((Loc::OwnedAt(i), "owned is not strictly ascending"));
    }
    if let Some(i) = o.readonly.iter().position(|e| !is_canonical(e)) {
        return Some((Loc::ReadonlyAt(i), NOT_CANONICAL));
    }
    if let Some(i) = first_not_ascending(&o.readonly) {
        return Some((Loc::ReadonlyAt(i), "readonly is not strictly ascending"));
    }
    if let Some(i) = o.readonly.iter().position(|r| o.owned.binary_search(r).is_ok()) {
        return Some((Loc::ReadonlyAt(i), "a readonly entry is also in owned"));
    }
    if let Some((i, what)) = rebuilt_violation(o) {
        return Some((Loc::RebuiltAt(i), what));
    }
    if version == SINCE_REBUILT && o.rebuilt.is_empty() {
        return Some((Loc::Rebuilt, V3_NO_REBUILT));
    }
    if version < SINCE_REBUILT && !o.rebuilt.is_empty() {
        return Some((Loc::RebuiltAt(0), V2_REBUILT));
    }
    let rename = t.kind == TransformKind::Rename;
    if rename && !t.indivisible {
        return Some((Loc::Indivisible, "a rename is not indivisible"));
    }
    if version >= SINCE_BATCH || !t.batch.is_empty() {
        return batch_violation(t, version);
    }
    match (&t.rename, rename) {
        (None, true) => return Some((Loc::Rename, "a rename request has no rename")),
        (Some(_), false) => return Some((Loc::Rename, "a script request has a rename")),
        _ => {}
    }
    if let Some(r) = &t.rename {
        if r.target.is_empty() {
            return Some((Loc::Target, "the target has no component"));
        }
        for (i, c) in r.target.iter().enumerate() {
            if let Some(what) = name_violation(c) {
                return Some((Loc::TargetAt(i), what));
            }
        }
        if let Some(what) = name_violation(&r.new_name) {
            return Some((Loc::NewName, what));
        }
        if r.target.last() == Some(&r.new_name) {
            return Some((Loc::NewName, "the new name is the target's last component"));
        }
        if let Some(v) = free_in_violation(&r.free_in, version) {
            return Some(v);
        }
    }
    if version >= SINCE_FREE_IN && t.rename.is_none() {
        return Some((Loc::Rename, V4_NO_FREE_IN));
    }
    match (&t.script, t.kind == TransformKind::Script) {
        (None, true) => Some((Loc::Script, "a script request has no script")),
        (Some(_), false) => Some((Loc::Script, "a rename request has a script")),
        _ => None,
    }
}

/// The rows of a version 5 request (WP-1005), in order: fewer than two
/// renames; another kind, or a `rename` or a `script` beside them; then for
/// each rename the rows of a single one; two that clash.
fn batch_violation(t: &Transform, version: u32) -> Option<(Loc, &'static str)> {
    if version < SINCE_BATCH {
        return Some((Loc::Batch, "a container before version 5 has a batch"));
    }
    if t.batch.len() < 2 {
        return Some((Loc::Batch, "a batch has fewer than two renames"));
    }
    if t.kind != TransformKind::Rename || t.rename.is_some() || t.script.is_some() {
        return Some((Loc::Batch, "a batch beside another kind, a rename or a script"));
    }
    for (i, r) in t.batch.iter().enumerate() {
        let names = r.target.iter().chain([&r.new_name]).chain(r.free_in.iter().flatten());
        let what = if r.target.is_empty() {
            Some("the target has no component")
        } else if let Some(what) = names.into_iter().find_map(|c| name_violation(c)) {
            Some(what)
        } else if r.target.last() == Some(&r.new_name) {
            Some("the new name is the target's last component")
        } else if r.free_in.iter().any(Vec::is_empty) {
            Some("the namespace has no component")
        } else if r.free_in.windows(2).any(|w| w[0] >= w[1]) {
            Some("free_in is not strictly ascending")
        } else {
            None
        };
        if let Some(what) = what {
            return Some((Loc::BatchAt(i), what));
        }
    }
    batch_clash(&t.batch).map(|clash| match clash {
        BatchClash::Target(_, j) => (Loc::BatchAt(j), "a target is given twice"),
        BatchClash::NewName(_, j) => (Loc::BatchAt(j), "a new name is given twice"),
        BatchClash::Chain(_, j) => {
            (Loc::BatchAt(j), "the new name is the last component of a target of the batch")
        }
    })
}

/// The rows of `free_in` (WP-943), in order: empty in version 4, or not
/// empty before it; an entry without a component; a component that is no
/// name; not strictly ascending.
fn free_in_violation(list: &[Vec<Vec<u8>>], version: u32) -> Option<(Loc, &'static str)> {
    if version >= SINCE_FREE_IN && list.is_empty() {
        return Some((Loc::FreeIn, V4_NO_FREE_IN));
    }
    if version < SINCE_FREE_IN && !list.is_empty() {
        return Some((Loc::FreeIn, V3_FREE_IN));
    }
    for (i, name) in list.iter().enumerate() {
        if name.is_empty() {
            return Some((Loc::FreeInAt(i), "the namespace has no component"));
        }
        if let Some(what) = name.iter().find_map(|c| name_violation(c)) {
            return Some((Loc::FreeInAt(i), what));
        }
    }
    (1..list.len())
        .find(|&i| list[i - 1] >= list[i])
        .map(|i| (Loc::FreeInAt(i), "free_in is not strictly ascending"))
}

/// A version 4 container with no `free_in` entry: a second encoding of a
/// version 2 or 3 value (WP-943).
const V4_NO_FREE_IN: &str = "a version 4 container has no free_in entry";
/// A value written before version 4 with a `free_in` entry (only a value
/// in memory can be one; no reader makes it).
const V3_FREE_IN: &str = "a container before version 4 has a free_in entry";

/// A version 3 container whose `rebuilt` list is empty: a second encoding
/// of a version 2 value (WP-118 R5.4).
pub(super) const V3_NO_REBUILT: &str = "a version 3 container has no rebuilt entry";
/// A value written as version 2 with a rebuilt entry (only a value in
/// memory can be one; no reader makes it).
pub(super) const V2_REBUILT: &str = "a version 2 container has a rebuilt entry";

/// The rows of `rebuilt` (WP-118 R5.3), in order, with the index of the
/// entry: not canonical; not strictly ascending; `/`; also in `owned`;
/// also in `readonly`. Shared with `DECL`'s `files` and standalone
/// `Ownership` blobs.
pub(super) fn rebuilt_violation(o: &Ownership) -> Option<(usize, &'static str)> {
    let r = &o.rebuilt;
    if let Some(i) = r.iter().position(|e| !is_canonical(e)) {
        return Some((i, NOT_CANONICAL));
    }
    if let Some(i) = first_not_ascending(r) {
        return Some((i, "rebuilt is not strictly ascending"));
    }
    if let Some(i) = r.iter().position(|e| e.as_slice() == b"/") {
        return Some((i, "a rebuilt entry is /"));
    }
    if let Some(i) = r.iter().position(|e| o.owned.binary_search(e).is_ok()) {
        return Some((i, "a rebuilt entry is also in owned"));
    }
    if let Some(i) = r.iter().position(|e| o.readonly.binary_search(e).is_ok()) {
        return Some((i, "a rebuilt entry is also in readonly"));
    }
    None
}

#[derive(Clone, Copy, Debug)]
enum OwnLoc {
    Owned,
    OwnedAt(usize),
    ReadonlyAt(usize),
    RebuiltAt(usize),
}

impl OwnLoc {
    fn path(self) -> String {
        match self {
            OwnLoc::Owned => "owned".to_owned(),
            OwnLoc::OwnedAt(i) => format!("owned[{i}]"),
            OwnLoc::ReadonlyAt(i) => format!("readonly[{i}]"),
            OwnLoc::RebuiltAt(i) => format!("rebuilt[{i}]"),
        }
    }
}

fn own_violation(o: &Ownership) -> Option<(OwnLoc, &'static str)> {
    if o.owned.is_empty() {
        return Some((OwnLoc::Owned, "owned is empty"));
    }
    if let Some(i) = o.owned.iter().position(|e| !is_canonical(e)) {
        return Some((OwnLoc::OwnedAt(i), NOT_CANONICAL));
    }
    if let Some(i) = first_not_ascending(&o.owned) {
        return Some((OwnLoc::OwnedAt(i), "owned is not strictly ascending"));
    }
    if let Some(i) = o.readonly.iter().position(|e| !is_canonical(e)) {
        return Some((OwnLoc::ReadonlyAt(i), NOT_CANONICAL));
    }
    if let Some(i) = first_not_ascending(&o.readonly) {
        return Some((OwnLoc::ReadonlyAt(i), "readonly is not strictly ascending"));
    }
    if let Some(i) = o.readonly.iter().position(|r| o.owned.binary_search(r).is_ok()) {
        return Some((OwnLoc::ReadonlyAt(i), "a readonly entry is also in owned"));
    }
    if let Some((i, what)) = rebuilt_violation(o) {
        return Some((OwnLoc::RebuiltAt(i), what));
    }
    None
}

impl Ownership {
    /// Encodes this ownership record in its version 3 form (`owned`,
    /// `readonly`, `rebuilt`, always with all three lists so one value has
    /// one content id; `spec/edits.md` §2.1, `spec/exec.md` §5.2, WP-172).
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(
            self.validate().is_ok(),
            "Ownership::to_bytes of an invalid value: {:?}",
            self.validate()
        );
        let mut e = Encoder::new();
        enc_list(&mut e, &self.owned);
        enc_list(&mut e, &self.readonly);
        enc_list(&mut e, &self.rebuilt);
        e.into_bytes()
    }

    /// Decodes a standalone `Ownership` blob (version 3 form: `owned`,
    /// `readonly`, `rebuilt`), checking every rule of `spec/edits.md` §2.1.
    pub fn from_bytes(bytes: &[u8]) -> Result<Ownership> {
        let mut d = Decoder::new(bytes);
        let owned_at_head = d.offset();
        let mut owned_at = Vec::new();
        let mut readonly_at = Vec::new();
        let mut rebuilt_at = Vec::new();
        let owned = dec_bytes_list(&mut d, &mut owned_at)?;
        let readonly = dec_bytes_list(&mut d, &mut readonly_at)?;
        let rebuilt = dec_bytes_list(&mut d, &mut rebuilt_at)?;
        d.finish()?;
        let o = Ownership { owned, readonly, rebuilt };
        if let Some((l, what)) = own_violation(&o) {
            let at = match l {
                OwnLoc::Owned => owned_at_head,
                OwnLoc::OwnedAt(i) => owned_at[i],
                OwnLoc::ReadonlyAt(i) => readonly_at[i],
                OwnLoc::RebuiltAt(i) => rebuilt_at[i],
            };
            return Err(malformed(at, what));
        }
        Ok(o)
    }

    /// Checks the invariants of `spec/edits.md` §2.1 for a value in memory.
    pub fn validate(&self) -> std::result::Result<(), String> {
        own_violation(self).map_or(Ok(()), |(l, what)| Err(format!("{}: {what}", l.path())))
    }
}

fn name_violation(name: &[u8]) -> Option<&'static str> {
    if !is_identifier(name) {
        Some("not an identifier [A-Za-z_][A-Za-z0-9_]*")
    } else if is_keyword(name) {
        Some("a keyword of C++")
    } else {
        None
    }
}

pub(super) fn check(t: &Transform) -> std::result::Result<(), (String, &'static str)> {
    violation(t, version_of(t)).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

fn enc_list(e: &mut Encoder, list: &[Vec<u8>]) {
    e.count(list.len());
    for b in list {
        e.bytes(b);
    }
}

fn enc_rename(e: &mut Encoder, r: &Rename, version: u32) {
    enc_list(e, &r.target);
    enc_enum(e, r.kind);
    e.bytes(&r.new_name);
    enc_enum(e, r.dependent);
    if version >= SINCE_FREE_IN {
        e.count(r.free_in.len());
        for name in &r.free_in {
            enc_list(e, name);
        }
    }
}

pub(super) fn encode(t: &Transform, extras: &[Extra<'_>]) -> Vec<u8> {
    let mut e = Encoder::new();
    enc_enum(&mut e, t.kind);
    enc_list(&mut e, &t.ownership.owned);
    enc_list(&mut e, &t.ownership.readonly);
    let version = version_of(t);
    if version >= SINCE_REBUILT {
        enc_list(&mut e, &t.ownership.rebuilt);
    }
    e.bool(t.indivisible);
    match &t.rename {
        None => {
            e.u8(0);
        }
        Some(r) => {
            e.u8(1);
            enc_rename(&mut e, r, version);
        }
    }
    match &t.script {
        None => {
            e.u8(0);
        }
        Some(s) => {
            e.u8(1).digest(&s.id).bytes(&s.file);
            enc_list(&mut e, &s.options);
            e.uv(s.steps).uv(s.bytes).uv(s.depth);
        }
    }
    if version >= SINCE_BATCH {
        e.count(t.batch.len());
        for r in &t.batch {
            enc_rename(&mut e, r, version);
        }
    }
    seal(Transform::KIND, version, &[(TRANSFORM, e.as_bytes())], extras)
}

#[derive(Default)]
struct Offsets {
    owned: usize,
    owned_at: Vec<usize>,
    readonly_at: Vec<usize>,
    rebuilt: usize,
    rebuilt_at: Vec<usize>,
    indivisible: usize,
    rename: usize,
    target: usize,
    target_at: Vec<usize>,
    new_name: usize,
    free_in: usize,
    free_in_at: Vec<usize>,
    script: usize,
    batch: usize,
    batch_at: Vec<usize>,
}

impl Offsets {
    fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Owned => self.owned,
            Loc::OwnedAt(i) => self.owned_at[i],
            Loc::ReadonlyAt(i) => self.readonly_at[i],
            Loc::Rebuilt => self.rebuilt,
            Loc::RebuiltAt(i) => self.rebuilt_at[i],
            Loc::Indivisible => self.indivisible,
            Loc::Rename => self.rename,
            Loc::Target => self.target,
            Loc::TargetAt(i) => self.target_at[i],
            Loc::NewName => self.new_name,
            Loc::FreeIn => self.free_in,
            Loc::FreeInAt(i) => self.free_in_at[i],
            Loc::Script => self.script,
            Loc::Batch => self.batch,
            Loc::BatchAt(i) => self.batch_at[i],
        }
    }
}

fn dec_bytes_list(d: &mut Decoder<'_>, offsets: &mut Vec<usize>) -> Result<Vec<Vec<u8>>> {
    dec_list(d, Some(offsets), |d| Ok(d.bytes()?.to_vec()))
}

/// The request, its unknown ignorable sections and its content id.
pub(super) fn decode(bytes: &[u8]) -> Result<(Transform, Vec<Extra<'_>>, Digest)> {
    let opened = open(bytes, Transform::KIND, Transform::VERSION, [TRANSFORM])?;
    if opened.version < SINCE {
        return Err(Error::new(ErrorKind::UnsupportedVersion, 12, OLD_VERSION));
    }
    let [section] = opened.sections;
    let mut d = super::required(section, opened.end, "transform request has no transform section")?;
    let mut o = Offsets::default();
    let kind = dec_enum(&mut d)?;
    o.owned = d.offset();
    let owned = dec_bytes_list(&mut d, &mut o.owned_at)?;
    let readonly = dec_bytes_list(&mut d, &mut o.readonly_at)?;
    o.rebuilt = d.offset();
    let rebuilt = if opened.version >= SINCE_REBUILT {
        dec_bytes_list(&mut d, &mut o.rebuilt_at)?
    } else {
        Vec::new()
    };
    o.indivisible = d.offset();
    let indivisible = d.bool()?;
    o.rename = d.offset();
    let rename = dec_opt(&mut d, |d| {
        o.target = d.offset();
        let target = dec_bytes_list(d, &mut o.target_at)?;
        let kind = dec_enum(d)?;
        o.new_name = d.offset();
        let new_name = d.bytes()?.to_vec();
        let dependent = dec_enum(d)?;
        o.free_in = d.offset();
        let free_in = if opened.version >= SINCE_FREE_IN {
            dec_list(d, Some(&mut o.free_in_at), |d| {
                dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))
            })?
        } else {
            Vec::new()
        };
        Ok(Rename { target, kind, new_name, dependent, free_in })
    })?;
    o.script = d.offset();
    let script = dec_opt(&mut d, |d| {
        let id = d.digest()?;
        let file = d.bytes()?.to_vec();
        let options = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        Ok(Script { id, file, options, steps: d.uv()?, bytes: d.uv()?, depth: d.uv()? })
    })?;
    o.batch = d.offset();
    let batch = if opened.version >= SINCE_BATCH {
        dec_list(&mut d, Some(&mut o.batch_at), |d| {
            let target = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
            let kind = dec_enum(d)?;
            let new_name = d.bytes()?.to_vec();
            let dependent = dec_enum(d)?;
            let free_in = dec_list(d, None, |d| dec_list(d, None, |d| Ok(d.bytes()?.to_vec())))?;
            Ok(Rename { target, kind, new_name, dependent, free_in })
        })?
    } else {
        Vec::new()
    };
    d.finish()?;
    let ownership = Ownership { owned, readonly, rebuilt };
    let t = Transform { kind, ownership, indivisible, rename, batch, script };
    if let Some((l, what)) = violation(&t, opened.version) {
        return Err(malformed(o.of(l), what));
    }
    Ok((t, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 1] = [SectionName { id: TRANSFORM, name: "transform", required: true }];

fn json_list(list: &[Vec<u8>]) -> Value {
    Value::Array(list.iter().map(|b| json_bytes(b)).collect())
}

fn render_rename(r: &Rename, version: u32) -> Value {
    let mut members = vec![
        ("target", json_list(&r.target)),
        ("kind", json_enum(r.kind)),
        ("new_name", json_bytes(&r.new_name)),
        ("dependent", json_enum(r.dependent)),
    ];
    if version >= SINCE_FREE_IN {
        let names = r.free_in.iter().map(|n| json_list(n)).collect();
        members.push(("free_in", Value::Array(names)));
    }
    object(members)
}

fn read_rename(v: &Value, at: &At<'_>, has_free_in: bool) -> JResult<Rename> {
    let (target, kind, new_name, dependent, free_in) = if has_free_in {
        let [target, kind, new_name, dependent, free_in] =
            read_record(v, at, ["target", "kind", "new_name", "dependent", "free_in"])?;
        (target, kind, new_name, dependent, Some(free_in))
    } else {
        let [target, kind, new_name, dependent] =
            read_record(v, at, ["target", "kind", "new_name", "dependent"])?;
        (target, kind, new_name, dependent, None)
    };
    Ok(Rename {
        target: read_list(target, &at.key("target"), read_bytes)?,
        kind: read_enum(kind, &at.key("kind"))?,
        new_name: read_bytes(new_name, &at.key("new_name"))?,
        dependent: read_enum(dependent, &at.key("dependent"))?,
        free_in: match free_in {
            Some(v) => read_list(v, &at.key("free_in"), |n, at| read_list(n, at, read_bytes))?,
            None => Vec::new(),
        },
    })
}

pub(super) fn render(t: &Transform, extras: &[Extra<'_>]) -> Value {
    let version = version_of(t);
    let mut ownership = vec![
        ("owned", json_list(&t.ownership.owned)),
        ("readonly", json_list(&t.ownership.readonly)),
    ];
    if version >= SINCE_REBUILT {
        ownership.push(("rebuilt", json_list(&t.ownership.rebuilt)));
    }
    let mut transform = vec![
        ("kind", json_enum(t.kind)),
        ("ownership", object(ownership)),
        ("indivisible", Value::Bool(t.indivisible)),
        ("rename", json_opt(t.rename.as_ref(), |r| render_rename(r, version))),
        (
            "script",
            json_opt(t.script.as_ref(), |s| {
                object(vec![
                    ("id", json_digest(&s.id)),
                    ("file", json_bytes(&s.file)),
                    ("options", json_list(&s.options)),
                    ("steps", json_uv(s.steps)),
                    ("bytes", json_uv(s.bytes)),
                    ("depth", json_uv(s.depth)),
                ])
            }),
        ),
    ];
    if version >= SINCE_BATCH {
        let batch = t.batch.iter().map(|r| render_rename(r, version)).collect();
        transform.push(("batch", Value::Array(batch)));
    }
    let transform = object(transform);
    render_container(Transform::KIND, version, &NAMES, vec![("transform", transform)], extras)
}

/// The request and the unknown ignorable sections of a JSON rendering.
pub(super) fn read(v: &Value) -> JResult<(Transform, OwnedExtras)> {
    let s = read_container(v, Transform::KIND, Transform::VERSION, &NAMES)?;
    if s.version < SINCE {
        let have = s.version;
        return Err(At::Root.key("version").error(format!(
            "unsupported version {have}; this reader supports {SINCE} to {}",
            Transform::VERSION
        )));
    }
    let [Some(section)] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("transform");
    let (kind, ownership, indivisible, rename, script, batch) = if s.version >= SINCE_BATCH {
        let [kind, ownership, indivisible, rename, script, batch] = read_record(
            section,
            &at,
            ["kind", "ownership", "indivisible", "rename", "script", "batch"],
        )?;
        (kind, ownership, indivisible, rename, script, Some(batch))
    } else {
        let [kind, ownership, indivisible, rename, script] =
            read_record(section, &at, ["kind", "ownership", "indivisible", "rename", "script"])?;
        (kind, ownership, indivisible, rename, script, None)
    };
    let kind = read_enum(kind, &at.key("kind"))?;
    let o_at = at.key("ownership");
    let (owned, readonly, rebuilt) = if s.version >= SINCE_REBUILT {
        let [owned, readonly, rebuilt] =
            read_record(ownership, &o_at, ["owned", "readonly", "rebuilt"])?;
        (owned, readonly, Some(rebuilt))
    } else {
        let [owned, readonly] = read_record(ownership, &o_at, ["owned", "readonly"])?;
        (owned, readonly, None)
    };
    let ownership = Ownership {
        owned: read_list(owned, &o_at.key("owned"), read_bytes)?,
        readonly: read_list(readonly, &o_at.key("readonly"), read_bytes)?,
        rebuilt: match rebuilt {
            Some(v) => read_list(v, &o_at.key("rebuilt"), read_bytes)?,
            None => Vec::new(),
        },
    };
    let indivisible = read_bool(indivisible, &at.key("indivisible"))?;
    let rename = read_opt(rename, &at.key("rename"), |v, at| {
        read_rename(v, at, s.version >= SINCE_FREE_IN)
    })?;
    let script = read_opt(script, &at.key("script"), |v, at| {
        let [id, file, options, steps, bytes, depth] =
            read_record(v, at, ["id", "file", "options", "steps", "bytes", "depth"])?;
        Ok(Script {
            id: read_digest(id, &at.key("id"))?,
            file: read_bytes(file, &at.key("file"))?,
            options: read_list(options, &at.key("options"), read_bytes)?,
            steps: read_uv(steps, &at.key("steps"))?,
            bytes: read_uv(bytes, &at.key("bytes"))?,
            depth: read_uv(depth, &at.key("depth"))?,
        })
    })?;
    let batch = match batch {
        Some(v) => {
            read_list(v, &at.key("batch"), |v, at| read_rename(v, at, s.version >= SINCE_FREE_IN))?
        }
        None => Vec::new(),
    };
    let t = Transform { kind, ownership, indivisible, rename, batch, script };
    if let Some((l, what)) = violation(&t, s.version) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((t, s.extras))
}
