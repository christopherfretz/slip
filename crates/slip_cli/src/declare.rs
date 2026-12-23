//! Declared changes by name (`spec/verify.md` §2.3), the pure part of
//! `slip declare`: the text ([`read`]), which parses it needs ([`needs`]),
//! names resolved to keys and `relocate` lines turned into rules
//! ([`resolve`]), and the `Declared` ([`finish`]). Work package WP-055;
//! [`main`], the command (`spec/exec.md` §8.8), and the in-process parses
//! it shares with `slip units` are WP-053's; the `kept` line, the checks of
//! a `relocate` line against the run's files and the later lines, and the
//! rules of undefined friends are WP-111's.
//!
//! Every function is over records (`slip_digest::records`), not parses, so
//! that the resolution is tested on records written by hand. A name
//! resolves only when every unit of that name (and kind) has one `KeyId`:
//! nothing is chosen among candidates.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use slip_digest::records::{Facts, Record};
use slip_digest::{ReadOnly, ReadOnlyFiles};
use slip_exec::store::{Access, Store};
use slip_model::declared::{Declared, ExistingLocal, ExistingOpening};
use slip_model::formats::content_id;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::{Ownership, is_canonical};
use slip_model::unit_ref::{self, Resolution};
use slip_model::{Digest, Observer, Phase, Plan};

use crate::args::{DeclareArgs, ImageArgs};
use crate::commands::{self, Failure};
use crate::enumerate::EnumeratedRun;
use crate::image::{Image, Side};
use crate::status;

pub(crate) mod cover_records;

/// An entity as a line names it: `[<kind>] <text>`, `<text>` or
/// `@<hex>` (design 224r §2: the one unit id of the line's image set that
/// starts with the 16 to 64 lowercase hex digits; `kind` is then `None` and
/// `text` is `@<hex>` as written).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    pub kind: Option<KeyKind>,
    /// A unit's name as `spec/verify.md` §6.1 renders it, taken literally.
    pub text: String,
}

impl Entity {
    /// The hex digits of an `@<hex>` entity.
    fn key_prefix(&self) -> Option<&str> {
        self.text.strip_prefix('@')
    }
}

/// One line of the text that is not ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// `relocate <entity> => <parent> :: <name>`. `parent` is `None` for
    /// the global namespace; `name` is `None` for `=`, the name it has.
    Relocate {
        entity: Entity,
        parent: Option<Entity>,
        name: Option<String>,
    },
    Changed(Entity),
    Created(Entity),
    Removed(Entity),
    /// `kept <entity>` (`spec/verify.md` §2.3, §9.2; WP-220 fix round 2):
    /// a pre-image entity that stays where it is, resolved in the
    /// pre-images with no rules.
    Kept(Entity),
    /// `stayer <entity>` (`spec/verify.md` §2.3, WP-220 fix round 4): a
    /// pre-image unit a plan says stays, resolved as `kept` is; its
    /// [`cover`] is written into `kept`, whatever its kind.
    Stayer(Entity),
    /// `placed <entity>` (WP-220 fix round 2): a post-image entity that
    /// lives in the namespace the rules leave, on purpose; resolved as
    /// `created` is, and its key written in both `created` and `kept`.
    Placed(Entity),
    /// `existing <entity>` (`spec/verify.md` §2.3, WP-144): an owned entity
    /// or whole namespace that was already in the target namespace before
    /// the edit.
    Existing(Entity),
    /// `enumerate` (`spec/verify.md` §2.3, WP-172): enumerate owned entities
    /// from the store's round-0 map shards.
    Enumerate,
    /// `members <entity>` (`spec/verify.md` §2.3, WP-172): a namespace not
    /// listed whole by `enumerate`; its members are listed instead.
    Members(Entity),
    /// `unlisted <entity>` (`spec/verify.md` §2.3, WP-172): an entity, or a
    /// namespace with all it holds, that `enumerate` does not list.
    Unlisted(Entity),
}

/// The errors of `spec/verify.md` §2.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Syntax,
    NoUnit,
    Ambiguous,
    Fallback,
    NotRenamable,
    Duplicate,
    /// A `relocate` line whose rule `spec/verify.md` §2.1 refuses
    /// (`Rule::refusal`).
    Refused,
    /// A `relocate` line whose entity is a dependency entity and not a
    /// namespace (`spec/verify.md` §2.1: no rule renames it).
    DependencyEntity,
    /// A `relocate` line that relocates the new parent of a line above
    /// it, or a namespace or class enclosing that parent.
    Order,
}

impl ErrorKind {
    /// Its name in messages.
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::Syntax => "syntax",
            ErrorKind::NoUnit => "no unit",
            ErrorKind::Ambiguous => "ambiguous",
            ErrorKind::Fallback => "fallback key",
            ErrorKind::NotRenamable => "not renamable",
            ErrorKind::Duplicate => "duplicate",
            ErrorKind::Refused => "refused",
            ErrorKind::DependencyEntity => "dependency entity",
            ErrorKind::Order => "order",
        }
    }
}

/// An error and the line (from 1) it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    pub line: u64,
    pub kind: ErrorKind,
    pub detail: String,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}: {}", self.line, self.kind.name(), self.detail)
    }
}

impl std::error::Error for LineError {}

fn error(line: u64, kind: ErrorKind, detail: impl Into<String>) -> LineError {
    LineError { line, kind, detail: detail.into() }
}

// ---------------------------------------------------------------------------
// The text

/// A blank of §2.3: a space or a tab.
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn trim_blanks(s: &str) -> &str {
    s.trim_matches(is_blank)
}

/// Whether `s` is an identifier of §2.3: `[A-Za-z_][A-Za-z0-9_]*`.
fn is_identifier(s: &str) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// `[<kind>] <text>` or `<text>`, already trimmed; `Err` is the detail of
/// a `Syntax` error.
fn entity(s: &str) -> Result<Entity, String> {
    let (kind, text) = match s.strip_prefix('[') {
        Some(rest) => {
            let Some((name, text)) = rest.split_once(']') else {
                return Err(format!("`[` without `]` in `{s}`"));
            };
            let kind = KeyKind::ALL
                .into_iter()
                .find(|k| k.name() == name)
                .ok_or_else(|| format!("unknown kind `[{name}]`"))?;
            (Some(kind), trim_blanks(text))
        }
        None => (None, s),
    };
    if text.is_empty() {
        return Err("a missing entity".to_owned());
    }
    if let Some(hex) = text.strip_prefix('@') {
        if kind.is_some() {
            return Err(format!("a key `{text}` takes no kind"));
        }
        if !(16..=64).contains(&hex.len())
            || !hex.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(format!("`{text}` is not `@` and 16 to 64 lowercase hex digits"));
        }
    }
    Ok(Entity { kind, text: text.to_owned() })
}

/// One line, `text` without its end of line; `Ok(None)` if it is ignored.
fn line(text: &str) -> Result<Option<Line>, String> {
    let text = text.trim_start_matches(is_blank);
    if text.is_empty() || text.starts_with('#') {
        return Ok(None);
    }
    let (keyword, rest) = match text.find(is_blank) {
        Some(i) => (&text[..i], trim_blanks(&text[i..])),
        None => (text, ""),
    };
    let one = |f: fn(Entity) -> Line| -> Result<Option<Line>, String> {
        if rest.is_empty() {
            return Err(format!("a missing entity after `{keyword}`"));
        }
        Ok(Some(f(entity(rest)?)))
    };
    match keyword {
        "changed" => one(Line::Changed),
        "created" => one(Line::Created),
        "removed" => one(Line::Removed),
        "kept" => one(Line::Kept),
        "stayer" => one(Line::Stayer),
        "placed" => one(Line::Placed),
        "existing" => one(Line::Existing),
        "enumerate" => {
            if !rest.is_empty() {
                return Err("`enumerate` takes no arguments".to_owned());
            }
            Ok(Some(Line::Enumerate))
        }
        "members" => one(Line::Members),
        "unlisted" => one(Line::Unlisted),
        "existing_opening" | "existing_openings" => Err(format!(
            "`{keyword}` cannot be written by hand; use `enumerate` to populate existing namespace openings from map shards"
        )),
        "relocate" => {
            if rest.is_empty() {
                return Err("a missing entity after `relocate`".to_owned());
            }
            let Some((left, right)) = rest.split_once(" => ") else {
                return Err("`relocate` without ` => `".to_owned());
            };
            let entity = entity(trim_blanks(left))?;
            let Some((parent, name)) = right.rsplit_once("::") else {
                return Err("`relocate` without `::` after ` => `".to_owned());
            };
            let (parent, name) = (trim_blanks(parent), trim_blanks(name));
            let name = if name == "=" {
                None
            } else if is_identifier(name) {
                Some(name.to_owned())
            } else {
                return Err(format!("`{name}` is neither an identifier nor `=`"));
            };
            let parent = if parent.is_empty() { None } else { Some(self::entity(parent)?) };
            Ok(Some(Line::Relocate { entity, parent, name }))
        }
        _ => Err(format!("unknown keyword `{keyword}`")),
    }
}

/// The lines of `text` that are not ignored, with their numbers (from 1);
/// `Err` is the first `Syntax` error. A byte order mark at the start is
/// skipped. Lines end at `\n`; a `\r` before it is the end of line too.
pub fn read(text: &str) -> Result<Vec<(u64, Line)>, LineError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    for (i, raw) in text.split('\n').enumerate() {
        let n = i as u64 + 1;
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(l) = line(raw).map_err(|e| error(n, ErrorKind::Syntax, e))? {
            out.push((n, l));
        }
    }
    let has_enumerate = out.iter().any(|(_, l)| matches!(l, Line::Enumerate));
    if !has_enumerate
        && let Some((n, l)) =
            out.iter().find(|(_, l)| matches!(l, Line::Members(_) | Line::Unlisted(_)))
    {
        let word = match l {
            Line::Members(_) => "members",
            Line::Unlisted(_) => "unlisted",
            _ => unreachable!(),
        };
        return Err(error(*n, ErrorKind::Syntax, format!("{word} without enumerate")));
    }
    Ok(out)
}

/// Which post-image parses the table of §2.3 asks for: `post`, the
/// post-images' records with no rules (a `relocate` with a non-empty
/// parent); `post_mapped`, under the rules the file gives (a `created` or
/// `placed` line). A `kept` or `stayer` line needs the pre-images only
/// (WP-220 fix rounds 2 and 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Needs {
    pub post: bool,
    pub post_mapped: bool,
}

pub fn needs(lines: &[(u64, Line)]) -> Needs {
    let post = lines.iter().any(|(_, l)| matches!(l, Line::Relocate { parent: Some(_), .. }));
    let post_mapped = lines.iter().any(|(_, l)| matches!(l, Line::Created(_) | Line::Placed(_)));
    Needs { post, post_mapped }
}

// ---------------------------------------------------------------------------
// Resolution

/// What the lines `relocate`, `changed`, `removed` and `existing` give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub rules: RuleTable,
    /// Sorted, no two equal.
    pub changed: Vec<Digest>,
    pub removed: Vec<Digest>,
    /// Program-wide entities and whole namespaces from `existing` lines,
    /// sorted, no two equal (WP-144).
    pub existing: Vec<Digest>,
    /// Local entities from `existing` lines, strictly ascending by
    /// `(key, file)` (WP-144).
    pub existing_local: Vec<ExistingLocal>,
    /// Empty pre-existing owned namespace openings enumerated from map shards
    /// (WP-223); strictly ascending by `(key, file)`. Populated by `enumerate`
    /// only, never by hand-written lines.
    pub existing_openings: Vec<ExistingOpening>,
    /// Whether an `enumerate` line was given (WP-172).
    pub enumerate: bool,
    /// Namespaces from `members` lines, sorted, no two equal (WP-172).
    pub members: Vec<Digest>,
    /// Entities or namespaces from `unlisted` lines, sorted, no two equal (WP-172).
    pub unlisted: Vec<Digest>,
    /// The `relocate` lines, ascending, that are accepted and write no
    /// rule: an entity with C language linkage moved without a new name,
    /// which changes no key (`spec/verify.md` §2.3).
    pub unwritten: Vec<u64>,
    /// The keys of the `kept` lines and the covers of the `stayer` lines,
    /// sorted, no two equal (WP-220 fix rounds 2 and 4: resolved in the
    /// pre-images with no rules).
    pub kept: Vec<Digest>,
    /// The keys of the `stayer` lines, in file order (WP-220 fix round 4):
    /// [`uncovered`] checks each against the container's `kept`.
    pub stayers: Vec<Digest>,
    /// The exemption lines bound so far, in file order (§8.8's output).
    pub bound: Vec<Bound>,
}

/// One exemption line and the unit it bound (`spec/exec.md` §8.8, WP-220
/// fix round 2): printed as `<word> <key, 16 hex> [<kind>] <name>
/// pre|post`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub line: u64,
    pub word: &'static str,
    pub key: Digest,
    pub kind: KeyKind,
    /// The bound unit's display name.
    pub name: String,
    /// Bound in the post-images (`created`, `placed`), else the pre-images.
    pub post: bool,
    /// A `stayer` line's cover and how it covers (WP-220 fix round 4).
    pub cover: Option<(Digest, Cover)>,
}

impl fmt::Display for Bound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut key = self.key.to_string();
        key.truncate(16);
        let side = if self.post { "post" } else { "pre" };
        write!(f, "{} {key} [{}] {} {side}", self.word, self.kind.name(), self.name)?;
        if let Some((c, how)) = self.cover {
            let mut c = c.to_string();
            c.truncate(16);
            write!(f, " => {c} {}", how.name())?;
        }
        Ok(())
    }
}

/// How many unit names a `NoUnit` message lists.
const SUGGESTIONS: usize = 8;

/// The part of `text` a person is likeliest to have right: what follows
/// its last `::` outside parentheses, up to its parameter or argument list.
fn last_component(text: &str) -> &str {
    let mut depth = 0i64;
    let mut start = 0;
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b':' if depth == 0 && b.get(i + 1) == Some(&b':') => {
                start = i + 2;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = &text[start..];
    let cut = tail.find(['(', '<']).map_or(tail, |j| &tail[..j]);
    let cut = cut.trim();
    if cut.is_empty() { tail } else { cut }
}

/// Records indexed once per call: by name (for resolution) and by id (for
/// the chain of parents). Built from records in any order.
struct Index<'r> {
    all: &'r [Record],
    by_name: HashMap<&'r str, Vec<&'r Record>>,
    /// The `Key` of each id that some record of it has.
    keys: HashMap<Digest, &'r Key>,
}

impl<'r> Index<'r> {
    fn new(all: &'r [Record]) -> Index<'r> {
        let mut by_name: HashMap<&str, Vec<&Record>> = HashMap::new();
        let mut keys = HashMap::new();
        for r in all {
            by_name.entry(r.name.as_str()).or_default().push(r);
            if let Some(k) = &r.key {
                keys.entry(r.id).or_insert(k);
            }
        }
        Index { all, by_name, keys }
    }

    fn cover(&self, id: Digest) -> (Digest, Cover) {
        cover(id, self.keys.len(), |id| self.keys.get(&id).map(|key| (key.kind, key.parent)))
    }
}

/// All records `e` resolves to in `records` (§2.3): at least one unit of
/// that name (and kind, if given), every such unit having one `KeyId`, and
/// none having a fallback key.
fn resolve_all_in<'r>(
    e: &Entity,
    index: &Index<'r>,
    set: &str,
) -> Result<Vec<&'r Record>, (ErrorKind, String)> {
    if let Some(hex) = e.key_prefix() {
        return resolve_unit_ref_in(hex, index, set);
    }
    let matching: Vec<&Record> = index
        .by_name
        .get(e.text.as_str())
        .into_iter()
        .flatten()
        .copied()
        .filter(|r| e.kind.is_none_or(|k| r.kind == k))
        .collect();
    let shown = match e.kind {
        Some(k) => format!("[{}] {}", k.name(), e.text),
        None => e.text.clone(),
    };
    if matching.is_empty() {
        let part = last_component(&e.text);
        let near: BTreeSet<&str> =
            index.all.iter().map(|r| r.name.as_str()).filter(|n| n.contains(part)).collect();
        let detail = if near.is_empty() {
            format!("no unit of the {set} is named `{shown}`, and no unit's name contains `{part}`")
        } else {
            let list: Vec<String> =
                near.iter().take(SUGGESTIONS).map(|n| format!("`{n}`")).collect();
            let more = if near.len() > SUGGESTIONS { ", …" } else { "" };
            format!(
                "no unit of the {set} is named `{shown}`; units whose name contains `{part}`: {}{more}",
                list.join(", ")
            )
        };
        return Err((ErrorKind::NoUnit, detail));
    }
    let ids: BTreeSet<Digest> = matching.iter().map(|r| r.id).collect();
    if ids.len() > 1 {
        // One kind per key (the least name), the list sorted.
        let mut kinds: Vec<&str> = ids
            .iter()
            .filter_map(|id| matching.iter().filter(|r| r.id == *id).map(|r| r.kind.name()).min())
            .collect();
        kinds.sort_unstable();
        return Err((
            ErrorKind::Ambiguous,
            format!(
                "units named `{shown}` in the {set} have {} keys, of the kinds {}",
                ids.len(),
                kinds.join(", ")
            ),
        ));
    }
    if matching.iter().any(|r| r.key.is_none()) {
        return Err((
            ErrorKind::Fallback,
            format!("the unit `{shown}` of the {set} has a fallback key: no key to name"),
        ));
    }
    Ok(matching)
}

/// The unit id record `r` answers to (`spec/model.md` §3.1, design 224r
/// §2), with the file it hashes for a TU-local unit: `Record::unit_id`,
/// which `slip_digest`'s one function gives (the fold's). None for a
/// TU-local unit declared in no file. `slip units` prints a line per
/// distinct id, and a line's `@<hex>` resolves among them.
pub(crate) fn unit_ids(r: &Record) -> Option<(Digest, Option<&[u8]>)> {
    r.unit_id.map(|id| (id, r.unit_file.as_deref()))
}

fn unit_fallback(hex: &str, set: &str) -> (ErrorKind, String) {
    (
        ErrorKind::Fallback,
        format!("the unit `@{hex}` of the {set} has a fallback key: no key to name"),
    )
}

fn unit_missing(hex: &str, set: &str) -> (ErrorKind, String) {
    (ErrorKind::NoUnit, format!("no unit of the {set} has a unit id `@{hex}…`"))
}

/// All records of the one unit id of `index` that starts with `hex`
/// (`@<hex>`, design 224r §2, through `unit_ref::resolve`, the resolver of
/// the fold's policy): none is `NoUnit` (with a hint when `hex` starts the
/// raw `KeyId` of TU-local units: their unit ids and files; it never binds
/// them), two or more unit ids `Ambiguous` (listed in full), a fallback key
/// `Fallback`. The line then carries the records' `KeyId`.
fn resolve_unit_ref_in<'r>(
    hex: &str,
    index: &Index<'r>,
    set: &str,
) -> Result<Vec<&'r Record>, (ErrorKind, String)> {
    let mut by_id: BTreeMap<Digest, Vec<&'r Record>> = BTreeMap::new();
    for r in index.all {
        if let Some((id, _)) = unit_ids(r) {
            by_id.entry(id).or_default().push(r);
        }
    }
    match unit_ref::resolve(hex, by_id.keys()) {
        Resolution::One(id) => {
            let matching = by_id.remove(&id).unwrap_or_default();
            if matching.iter().any(|r| r.key.is_none()) {
                return Err(unit_fallback(hex, set));
            }
            Ok(matching)
        }
        Resolution::Many(ids) => {
            let list: Vec<String> = ids.iter().map(|id| format!("@{id}")).collect();
            Err((
                ErrorKind::Ambiguous,
                format!(
                    "{} unit ids of the {set} start with `@{hex}`: {}",
                    ids.len(),
                    list.join(", ")
                ),
            ))
        }
        Resolution::None => {
            let mut hint: BTreeSet<String> = BTreeSet::new();
            for r in index.all.iter().filter(|r| r.tu_local && unit_ref::matches_prefix(&r.id, hex))
            {
                if let Some((id, file)) = unit_ids(r) {
                    let file = String::from_utf8_lossy(file.unwrap_or_default());
                    hint.insert(format!("@{id} ({file})"));
                }
            }
            let (kind, detail) = unit_missing(hex, set);
            if hint.is_empty() {
                return Err((kind, detail));
            }
            let list: Vec<String> = hint.into_iter().collect();
            Err((
                kind,
                format!(
                    "{detail}; it starts the KeyId of TU-local units, which a unit id names: {}",
                    list.join(", ")
                ),
            ))
        }
    }
}

/// The record `e` resolves to in `records` (§2.3): every unit of that name
/// (and kind, if given) has one `KeyId`, and the unit has a `Key`.
fn resolve_in<'r>(
    e: &Entity,
    index: &Index<'r>,
    set: &str,
) -> Result<&'r Record, (ErrorKind, String)> {
    Ok(resolve_all_in(e, index, set)?[0])
}

/// How far a chain of parents is followed (an AST is far shallower).
const PARENT_LIMIT: usize = 4096;

/// `m(p)` of §2.3: `root`, `c_linkage`, `builtin` are themselves; for
/// `unit(id)`, the `Key` of that id in `post`, its parent mapped, then the
/// rules `above` applied as `RuleTable::map` does, and `unit` of the id
/// of the result. A parent whose `Key` the records do not hold (no record
/// of that id, or a fallback key), and everything above it, is kept as it
/// is: a rule built on it does not match, which verification reports.
///
/// `probes` receives the key of each level as it is looked up in `above`
/// (its own parent already mapped): a rule of a later line that matches
/// one of them would have changed `m(p)` (`ErrorKind::Order`).
fn map_parent(p: Parent, post: &Index<'_>, above: &RuleTable, probes: &mut Vec<Key>) -> Parent {
    // The chain of keys from `p` up to the first parent that is not a unit
    // with a known key.
    let mut chain: Vec<&Key> = Vec::new();
    let mut top = p;
    while let Parent::Unit(id) = top {
        if chain.len() >= PARENT_LIMIT {
            break;
        }
        let Some(k) = post.keys.get(&id) else { break };
        top = k.parent;
        chain.push(k);
    }
    if chain.is_empty() {
        return p;
    }
    // Map from the top down.
    let mut mapped = top;
    for k in chain.into_iter().rev() {
        let probe = Key { parent: mapped, ..k.clone() };
        probes.push(probe.clone());
        let k = above.map(probe);
        mapped = Parent::Unit(k.id());
    }
    mapped
}

/// The record of an exemption line (§2.3), with the `Duplicate` check of
/// its list.
fn exemption<'r>(
    n: u64,
    e: &Entity,
    index: &Index<'r>,
    set: &str,
    list: &mut BTreeSet<Digest>,
    word: &str,
) -> Result<&'r Record, LineError> {
    let r = resolve_in(e, index, set).map_err(|(k, d)| error(n, k, d))?;
    if !list.insert(r.id) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("a second `{word}` line for `{}`", e.text),
        ));
    }
    Ok(r)
}

/// The [`Bound`] of line `n`'s record `r`.
fn bound(n: u64, word: &'static str, r: &Record, post: bool) -> Bound {
    Bound { line: n, word, key: r.id, kind: r.kind, name: r.name.clone(), post, cover: None }
}

/// How a `stayer` line's key is covered (`spec/verify.md` §2.3, WP-220 fix
/// round 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// The key's parent is a namespace or the root: the key covers itself.
    Own,
    /// The key follows an owner: the nearest unit of its parent chain whose
    /// own parent is a namespace or the root covers it.
    Owner,
    /// Anything else (a namespace; C language linkage or a builtin on the
    /// chain; a link with no record; a chain longer than the records): the
    /// key covers itself, and verify finds it `unfit`.
    Unfit,
}

impl Cover {
    /// Its name on standard output.
    pub fn name(self) -> &'static str {
        match self {
            Cover::Own => "own",
            Cover::Owner => "owner",
            Cover::Unfit => "unfit",
        }
    }
}

/// `cover(K)` of `spec/verify.md` §2.3 (WP-220 fix round 4, design 220r2
/// §2): the key that proves the pre-image unit of key `id` stays, from the
/// `Key` records of `index` (the pre-images) and nothing else. Total: it
/// never says "nothing". A key with no record of its own covers itself
/// (`Unfit`).
fn cover(
    id: Digest,
    keys: usize,
    get: impl Fn(Digest) -> Option<(KeyKind, Parent)>,
) -> (Digest, Cover) {
    let unfit = (id, Cover::Unfit);
    let Some((kind, mut parent)) = get(id) else { return unfit };
    if kind == KeyKind::Namespace {
        return unfit;
    }
    let mut at_id = id;
    // A chain is at most as long as there are records.
    for _ in 0..=keys {
        let next = match parent {
            Parent::Root => None,
            Parent::CLinkage | Parent::Builtin => return unfit,
            Parent::Unit(p) => {
                let Some((kind, pp)) = get(p) else { return unfit };
                (kind != KeyKind::Namespace).then_some((p, pp))
            }
        };
        let Some(up) = next else {
            return if at_id == id { (id, Cover::Own) } else { (at_id, Cover::Owner) };
        };
        (at_id, parent) = up;
    }
    unfit
}

/// The `stayer` keys of `stayers` whose cover (in the pre-images' records
/// `pre`) is not in `kept` (WP-220 fix round 4, design 220r2 §2, check 1):
/// `slip declare` writes no container while this is not empty.
pub fn uncovered(stayers: &[Digest], kept: &[Digest], pre: &[Record]) -> Vec<Digest> {
    let index = Index::new(pre);
    stayers.iter().copied().filter(|&k| kept.binary_search(&index.cover(k).0).is_err()).collect()
}

/// Check 1 as `slip declare` runs it, after the container is built and
/// before anything is written (WP-220 fix round 4, design 220r2 §2): one
/// `stayer <key16> is covered by no kept key` line on `err` per stayer of
/// `stayers` whose cover is not in the container's `kept`, and the usage
/// status (2), or `None` when every cover is kept. Through `main` the
/// result is `None` by construction (each stayer's cover enters `kept` in
/// the resolve arm that binds the line, from the same records): a
/// fail-closed safeguard, tested directly (review 220e MF1).
pub fn check_covered(
    stayers: &[Digest],
    kept: &[Digest],
    pre: &[Record],
    err: &mut dyn Write,
) -> Option<u8> {
    let missing = uncovered(stayers, kept, pre);
    if !missing.is_empty() {
        for k in &missing {
            let mut k = k.to_string();
            k.truncate(16);
            let _ = writeln!(err, "slip: declare: stayer {k} is covered by no kept key");
        }
        return Some(status::USAGE);
    }
    None
}

/// Why the unit of key `k` cannot be named by a `kept` or `placed` line
/// (`spec/verify.md` §2.3, WP-220 fix round 2): verify proves where a kept
/// key is only for an entity keyed directly under a namespace or the root
/// (§9.2 `unfit`). `index` holds the records of its parents; a parent with
/// no record fails closed.
fn unkeepable(k: &Key, index: &Index<'_>) -> Option<&'static str> {
    if k.kind == KeyKind::Namespace {
        return Some("a namespace is not kept: name its members");
    }
    match k.parent {
        Parent::Root => None,
        Parent::Unit(p) => match index.keys.get(&p) {
            None => Some("the record of its parent is missing: whether it stays cannot be checked"),
            Some(pk) if pk.kind != KeyKind::Namespace => Some(
                "it follows its class or template (its key's parent is not a namespace): name that",
            ),
            Some(_) => None,
        },
        Parent::CLinkage => {
            Some("its key holds no namespace (C language linkage): staying cannot be checked")
        }
        Parent::Builtin => Some("a builtin is not kept"),
    }
}

/// The index of the rule of `rules` that produces key `id`
/// (`H(to_parent, kind, to_name, disc)`, `spec/verify.md` §2.1).
fn produced_by(rules: &RuleTable, id: Digest) -> Option<usize> {
    rules.rules().iter().position(|r| {
        Key { kind: r.kind, parent: r.to_parent, name: r.to_name.clone(), disc: r.disc }.id() == id
    })
}

/// The checks of a key a `kept` or `placed` line gives (`word`, the
/// line's entity `text`) against the run's rules and `removed` list
/// (WP-220 fix round 2; the `Declared` reader refuses the same, §2 row
/// 3a).
fn kept_against(
    n: u64,
    word: &str,
    text: &str,
    id: Digest,
    rules: &RuleTable,
    removed: &[Digest],
) -> Result<(), LineError> {
    if removed.binary_search(&id).is_ok() {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!("`{text}` is both `{word}` and `removed`: a kept entity is in every image"),
        ));
    }
    if let Some(i) = produced_by(rules, id) {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!(
                "`{text}` is the key rule {i} produces (the entity a `relocate` line moves): it cannot also stay"
            ),
        ));
    }
    if rules.rules().is_empty() {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!("`{word}` without a rule: nothing could move `{text}`"),
        ));
    }
    Ok(())
}

/// The hint a `NoUnit` error of a `kept` line gets when a unit of the
/// post-images (`post`, any rules) has its name (WP-220 fix round 2): a
/// `kept` line names a pre-image entity; an entity the edit adds is
/// `placed`.
pub fn with_placed_hint(e: LineError, lines: &[(u64, Line)], post: &[Record]) -> LineError {
    if e.kind != ErrorKind::NoUnit {
        return e;
    }
    let Some((_, Line::Kept(ent))) = lines.iter().find(|(n, _)| *n == e.line) else {
        return e;
    };
    if ent.key_prefix().is_some() || !named(ent, &Index::new(post)) {
        return e;
    }
    let detail = format!(
        "{}; a unit of the post-images has this name: write `placed` if the edit adds it",
        e.detail
    );
    LineError { detail, ..e }
}

/// [`resolve_with`] with no [`Facts`]: no entity is known to be a
/// dependency entity, and no friend declaration to be undefined. For
/// records written by hand; the command gives the facts of its images.
pub fn resolve(
    lines: &[(u64, Line)],
    pre: &[Record],
    post: &[Record],
) -> Result<Resolved, LineError> {
    resolve_with(lines, pre, post, &Facts::default())
}

/// The friend declarations of the pre-images that the function of `r`
/// (key `k`) needs a second rule for (`docs/wp/WP-071.md` "Added after the
/// review of WP-103"): undefined friend declarations ([`Facts`]) of the
/// same kind and name, in a class whose nearest enclosing namespace is the
/// function's parent, whose name is that class's `::friend ` and the
/// function's name as its record gives it, qualified (`n::A::friend
/// n::f(int)`; before WP-111's review the unqualified name was matched, so
/// a function in a namespace got no friend rule). Sorted by id, each once.
fn undefined_friends<'r>(r: &Record, k: &Key, pre: &Index<'r>, facts: &Facts) -> Vec<&'r Record> {
    if facts.undefined_friends.is_empty() {
        return Vec::new();
    }
    let suffix = format!("::friend {}", r.name);
    let mut out: Vec<&Record> = pre
        .all
        .iter()
        .filter(|f| facts.undefined_friends.contains(&f.id) && f.name.ends_with(&suffix))
        .filter(|f| {
            let Some(fk) = &f.key else { return false };
            if fk.kind != k.kind || fk.name != k.name || fk.parent == k.parent {
                return false;
            }
            // Up the classes around the friend to the first parent that is
            // no class.
            let mut p = fk.parent;
            for _ in 0..PARENT_LIMIT {
                if p == k.parent {
                    return true;
                }
                let Parent::Unit(id) = p else { return false };
                let Some(c) = pre.keys.get(&id) else { return false };
                if c.kind == KeyKind::Namespace {
                    return false;
                }
                p = c.parent;
            }
            false
        })
        .collect();
    out.sort_by_key(|f| f.id);
    out.dedup_by_key(|f| f.id);
    out
}

/// A `relocate` line's checks of its entity (`r`, with `Key` `k`) and its
/// new name: `DependencyEntity` (§2.1 rule 1: no rule renames a dependency
/// entity; a namespace's rule applies in the owned view) and
/// `NotRenamable`.
fn relocated_name(
    n: u64,
    entity: &Entity,
    name: Option<&str>,
    id: Digest,
    k: &Key,
    facts: &Facts,
) -> Result<Name, LineError> {
    if k.kind != KeyKind::Namespace && facts.c_linkage_rebuilt.contains(&id) {
        return Err(error(
            n,
            ErrorKind::DependencyEntity,
            format!(
                "`{}` is a dependency entity: it has C language linkage and is declared in a rebuilt file (a C-linkage declaration in a rebuilt file lies in a read-only file): no rule renames it",
                entity.text
            ),
        ));
    }
    if k.kind != KeyKind::Namespace && facts.dependency.contains(&id) {
        return Err(error(
            n,
            ErrorKind::DependencyEntity,
            format!(
                "`{}` is a dependency entity (a declaration of it is in a read-only file, or it is a specialisation or an implicit member of one): no rule renames it",
                entity.text
            ),
        ));
    }
    match name {
        None => Ok(k.name.clone()),
        Some(_) if !matches!(k.name, Name::Identifier(_)) => Err(error(
            n,
            ErrorKind::NotRenamable,
            format!(
                "`{}` has a name of the form `{}`, not an identifier: it can be relocated with `=` only",
                entity.text,
                k.name.form()
            ),
        )),
        Some(id) => Ok(Name::Identifier(id.as_bytes().to_vec())),
    }
}

/// The checks of one rule a `relocate` line gives (`of` names it in the
/// message): `NotRenamable` for a name no reader accepts (it comes from no
/// walk, but is an error, not a panic); `Refused` for a rule §2.1 refuses
/// (the walk keys nothing under a table that holds one); `Order` when it
/// matches a probe of a line above (`looked`).
fn rule_checks(
    n: u64,
    rule: &Rule,
    of: &str,
    looked: &[(u64, String, Vec<Key>)],
) -> Result<(), LineError> {
    if let Err(what) = rule.name.validate().and_then(|()| rule.to_name.validate()) {
        return Err(error(
            n,
            ErrorKind::NotRenamable,
            format!("the rule of {of} cannot be in a rule table: {what}"),
        ));
    }
    if let Some(what) = rule.refusal() {
        return Err(error(n, ErrorKind::Refused, format!("the rule of {of} is refused: {what}")));
    }
    let hit = |q: &Key| {
        (q.parent, q.kind, &q.name, q.disc) == (rule.parent, rule.kind, &rule.name, rule.disc)
    };
    if let Some((above, text, _)) = looked.iter().find(|(_, _, levels)| levels.iter().any(hit)) {
        return Err(error(
            n,
            ErrorKind::Order,
            format!(
                "the rule of {of} relocates {text}, or a namespace or class around it, which line {above} resolved as a new parent without it: this line must come before line {above}"
            ),
        ));
    }
    Ok(())
}

/// A line's rule `main` and, when it renames, one for each undefined friend
/// declaration of the function (`friends`), which keeps its class: the
/// class's chain is mapped as a new parent is, its levels added to
/// `probes`.
fn with_friends(
    main: Rule,
    friends: &[&Record],
    post: &Index<'_>,
    table: &RuleTable,
    probes: &mut Vec<Key>,
) -> Vec<Rule> {
    let mut given = Vec::new();
    if main.name != main.to_name {
        for f in friends {
            let Some(fk) = &f.key else { continue };
            given.push(Rule {
                parent: map_parent(fk.parent, post, table, probes),
                kind: fk.kind,
                name: main.name.clone(),
                disc: fk.disc,
                to_parent: fk.parent,
                to_name: fk.name.clone(),
            });
        }
    }
    given.insert(0, main);
    given
}

/// The lines `relocate`, `changed` and `removed`, in file order: names
/// resolved in `pre` (an entity) and `post` (a non-empty parent), both the
/// records of the images with no rules, in any order; `facts`, those of the
/// pre-images under the run's files. The first error in file order.
///
/// A `relocate` line whose entity is a dependency entity (not a
/// namespace) is `DependencyEntity`; one whose rule matches a level of the
/// new parent of a line above it, as that line looked it up, is `Order`.
/// An entity with C language linkage keeps the parent `c_linkage` in its
/// rule, whatever the line's parent, which is resolved like any other. A line
/// whose entity is a function with undefined friend declarations in class
/// templates (`facts`) gives, beside its rule, a rule for each of them when
/// the name changes; a later line that gives one of these rules again is
/// accepted, and one that gives another rule with its match is `Duplicate`.
///
/// The `Duplicate` checks of §2.3 for `rule`, of line `n` (`friend`: a
/// friend declaration's): `false` for a friend's rule given already, an
/// error for one whose match another rule has or whose produced key
/// another rule produces (`spec/verify.md` §2.1 "One way to each key");
/// otherwise its match and key are recorded.
fn admitted(
    n: u64,
    rule: &Rule,
    friend: bool,
    of: &str,
    rules: &[Rule],
    matches: &mut BTreeSet<(Parent, KeyKind, Name, Option<Digest>)>,
    produced: &mut BTreeMap<(Parent, KeyKind, Name, Option<Digest>), u64>,
) -> Result<bool, LineError> {
    if !matches.insert((rule.parent, rule.kind, rule.name.clone(), rule.disc)) {
        if friend && rules.contains(rule) {
            return Ok(false);
        }
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("the rule of {of} matches what the rule of an earlier `relocate` line matches"),
        ));
    }
    let to = (rule.to_parent, rule.kind, rule.to_name.clone(), rule.disc);
    if let Some(&m) = produced.get(&to) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!(
                "the rule of {of} produces the key the rule of line {m} produces: two entities of the post-image cannot both be this one of the pre-image (a namespace split in two is declared per member or per nested namespace)"
            ),
        ));
    }
    produced.insert(to, n);
    Ok(true)
}

/// Whether namespace `k` (from the pre-images) is matched by a rule in
/// `table` (mapping its parent chain through `table` as a post-image
/// namespace's parent is mapped) or encloses (or equals) a rule's target
/// parent chain (`target_parents`, where moved entities arrive;
/// `spec/verify.md` §2.3, WP-144). A rule whose matched entity merely lies
/// under `k` and moves elsewhere does not land in `k` and is accepted.
fn namespace_matched_by_rule(
    k: &Key,
    pre: &Index<'_>,
    post: &Index<'_>,
    table: &RuleTable,
    target_parents: &[Parent],
) -> bool {
    if table.is_empty() {
        return false;
    }
    let mut probes = Vec::new();
    let mapped_parent = map_parent(k.parent, pre, table, &mut probes);
    let probe = Key { parent: mapped_parent, ..k.clone() };
    if table.map_traced(probe).1.is_some() {
        return true;
    }
    let k_id = k.id();
    let under = |mut p: Parent| -> bool {
        for _ in 0..PARENT_LIMIT {
            let Parent::Unit(id) = p else { return false };
            if id == k_id {
                return true;
            }
            let Some(pk) = post.keys.get(&id) else {
                return false;
            };
            p = pk.parent;
        }
        false
    };
    target_parents.iter().copied().any(under)
}

/// Checks every `existing` namespace recorded so far against `table`,
/// returning `Refused` at the earliest offending line if a `relocate`
/// line's rule matches it or targets a parent under it.
fn check_existing_namespaces(
    existing_ns: &[(u64, String, Key)],
    pre: &Index<'_>,
    post: &Index<'_>,
    table: &RuleTable,
    target_parents: &[Parent],
) -> Result<(), LineError> {
    for (n, text, k) in existing_ns {
        if namespace_matched_by_rule(k, pre, post, table, target_parents) {
            return Err(error(
                *n,
                ErrorKind::Refused,
                format!(
                    "namespace `{text}` is matched by a `relocate` rule or encloses a rule's target and cannot be listed whole in `existing`"
                ),
            ));
        }
    }
    Ok(())
}

/// Keeps the earliest error in file order (§2.3).
fn record_err(first: &mut Option<LineError>, e: LineError) {
    if first.as_ref().is_none_or(|cur| e.line < cur.line) {
        *first = Some(e);
    }
}

/// State accumulated across `existing` lines in [`resolve_with`].
#[derive(Default)]
struct ExistingState {
    first: Option<u64>,
    keys: BTreeSet<Digest>,
    local: BTreeSet<ExistingLocal>,
    local_keys: BTreeSet<Digest>,
    namespaces: Vec<(u64, String, Key)>,
    given_names: HashMap<Digest, String>,
}

/// Extra resolution metadata used only by the `slip declare` command when
/// `enumerate` is present (`given` display names for `--existing-list`, and
/// enclosing namespaces of non-namespace `unlisted` entities).
#[derive(Default)]
struct EnumerateMeta {
    given_names: HashMap<Digest, String>,
    unlisted_parents: BTreeSet<Digest>,
}

/// Validates and inserts a local `existing` entity's `(key, file)` entries
/// across all matching pre-image records (`spec/verify.md` §2.3, WP-144).
fn record_existing_local(
    n: u64,
    e: &Entity,
    id: Digest,
    matching: &[&Record],
    out: &mut ExistingState,
) -> Result<(), LineError> {
    if matching.iter().any(|r| !r.local) {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!(
                "`{}` is local in some pre-images and program-wide in others: it cannot be listed in `existing`",
                e.text
            ),
        ));
    }
    if matching.iter().any(|r| r.files.is_empty()) {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!(
                "the local entity `{}` has a declaration in no file: it cannot be listed in `existing`",
                e.text
            ),
        ));
    }
    let mut files = BTreeSet::new();
    for r in matching {
        for f in &r.files {
            if !is_canonical(f) {
                return Err(error(
                    n,
                    ErrorKind::Refused,
                    format!(
                        "the local entity `{}` lies in `{}`, which is not a canonical absolute path",
                        e.text,
                        String::from_utf8_lossy(f)
                    ),
                ));
            }
            files.insert(f.clone());
        }
    }
    if !out.local_keys.insert(id) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("a second `existing` line for `{}`", e.text),
        ));
    }
    for file in files {
        out.local.insert(ExistingLocal { key: id, file });
    }
    Ok(())
}

/// Resolves one `existing <entity>` line in `pre` (`spec/verify.md` §2.3,
/// WP-144), checking `Refused` (unnamed namespace, non-namespace parent such
/// as a class member or a parent with no pre-image record, mixed local/program-wide across units, local files
/// missing or non-canonical), `DependencyEntity`, and `Duplicate`.
/// Target-namespace conflict against `relocate` rules is checked in
/// [`finish_existing`] once all rules are known so the earliest failing line
/// is reported.
fn resolve_existing(
    n: u64,
    e: &Entity,
    pre: &Index<'_>,
    facts: &Facts,
    out: &mut ExistingState,
) -> Result<(), LineError> {
    out.first.get_or_insert(n);
    let matching = resolve_all_in(e, pre, "pre-images").map_err(|(k, d)| error(n, k, d))?;
    let first = matching[0];
    let Some(k) = first.key.clone() else {
        unreachable!("resolve_all_in gives records with a Key")
    };
    if k.kind == KeyKind::Namespace && k.name == Name::Anonymous {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!("an unnamed namespace (`{}`) cannot be listed whole in `existing`", e.text),
        ));
    }
    if facts.c_linkage_rebuilt.contains(&first.id) {
        return Err(error(
            n,
            ErrorKind::DependencyEntity,
            format!(
                "`{}` is a dependency entity: it has C language linkage and is declared in a rebuilt file (a C-linkage declaration in a rebuilt file lies in a read-only file): it needs no `existing` line",
                e.text
            ),
        ));
    }
    if k.kind != KeyKind::Namespace && facts.dependency.contains(&first.id) {
        return Err(error(
            n,
            ErrorKind::DependencyEntity,
            format!(
                "`{}` is a dependency entity (a declaration of it is in a read-only file, or it is a specialisation or an implicit member of one): it needs no `existing` line",
                e.text
            ),
        ));
    }
    if k.kind != KeyKind::Namespace {
        match k.parent {
            Parent::Unit(pid) => {
                if pre.keys.get(&pid).is_none_or(|pk| pk.kind != KeyKind::Namespace) {
                    return Err(error(
                        n,
                        ErrorKind::Refused,
                        format!(
                            "`{}` is not a direct member of a namespace (it follows its enclosing entity's key): list the enclosing namespace member in `existing` instead",
                            e.text
                        ),
                    ));
                }
            }
            Parent::Root | Parent::CLinkage | Parent::Builtin => {
                let why = match k.parent {
                    Parent::Root if k.kind == KeyKind::Order => "is the order unit, not an entity",
                    Parent::Root if k.kind == KeyKind::Effects => {
                        "is the effects unit, not an entity"
                    }
                    Parent::Root => "is at global scope (not in a namespace)",
                    Parent::CLinkage => {
                        "has C language linkage (its key's parent is C linkage, not a namespace)"
                    }
                    Parent::Builtin => "is a builtin (not in a namespace)",
                    Parent::Unit(_) => unreachable!(),
                };
                return Err(error(
                    n,
                    ErrorKind::Refused,
                    format!(
                        "`{}` {why}: it is never mapped by a namespace rule and cannot be listed in `existing`",
                        e.text
                    ),
                ));
            }
        }
    }
    if k.kind == KeyKind::Namespace {
        if !out.keys.insert(first.id) {
            return Err(error(
                n,
                ErrorKind::Duplicate,
                format!("a second `existing` line for `{}`", e.text),
            ));
        }
        out.given_names.entry(first.id).or_insert_with(|| first.name.clone());
        out.namespaces.push((n, e.text.clone(), k));
    } else if matching.iter().any(|r| r.local) {
        record_existing_local(n, e, first.id, &matching, out)?;
        out.given_names.entry(first.id).or_insert_with(|| first.name.clone());
    } else if !out.keys.insert(first.id) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("a second `existing` line for `{}`", e.text),
        ));
    } else {
        out.given_names.entry(first.id).or_insert_with(|| first.name.clone());
    }
    Ok(())
}

/// Resolves one `members <entity>` line in `pre` (`spec/verify.md` §2.3,
/// WP-172): must name a namespace; duplicates are `Duplicate`.
fn resolve_members(
    n: u64,
    e: &Entity,
    pre: &Index<'_>,
    members: &mut BTreeSet<Digest>,
    entries: &mut Vec<(u64, String, Digest, Key)>,
) -> Result<(), LineError> {
    let r = resolve_in(e, pre, "pre-images").map_err(|(k, d)| error(n, k, d))?;
    let Some(k) = r.key.as_ref() else { unreachable!("resolve_in gives a record with a Key") };
    if k.kind != KeyKind::Namespace {
        return Err(error(
            n,
            ErrorKind::Refused,
            format!("`{}` is not a namespace: `members` applies to namespaces only", e.text),
        ));
    }
    if !members.insert(r.id) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("a second `members` line for `{}`", e.text),
        ));
    }
    entries.push((n, e.text.clone(), r.id, k.clone()));
    Ok(())
}

/// Resolves one `unlisted <entity>` line in `pre` (`spec/verify.md` §2.3,
/// WP-172): a namespace or direct member of a namespace; non-namespace members
/// (such as class members, enumerators, entities whose parent has no pre-image
/// record, global-scope, C-linkage, or builtin entities) are `Refused` (WP-172 Stage 2 S1 F5); duplicates are `Duplicate`.
/// Records the enclosing namespace of any non-namespace entity so enumeration
/// expands that namespace instead of listing it whole.
fn resolve_unlisted(
    n: u64,
    e: &Entity,
    pre: &Index<'_>,
    unlisted: &mut BTreeSet<Digest>,
    unlisted_parents: &mut BTreeSet<Digest>,
    entries: &mut Vec<(u64, String, Digest, Key)>,
) -> Result<(), LineError> {
    let r = resolve_in(e, pre, "pre-images").map_err(|(k, d)| error(n, k, d))?;
    let Some(k) = r.key.as_ref() else { unreachable!("resolve_in gives a record with a Key") };
    if k.kind != KeyKind::Namespace {
        match k.parent {
            Parent::Unit(pid) => {
                if pre.keys.get(&pid).is_none_or(|pk| pk.kind != KeyKind::Namespace) {
                    return Err(error(
                        n,
                        ErrorKind::Refused,
                        format!(
                            "`{}` is not a direct member of a namespace (it follows its enclosing entity's key): `unlisted` applies to namespaces and direct namespace members only",
                            e.text
                        ),
                    ));
                }
            }
            Parent::Root | Parent::CLinkage | Parent::Builtin => {
                let why = match k.parent {
                    Parent::Root if k.kind == KeyKind::Order => "is the order unit, not an entity",
                    Parent::Root if k.kind == KeyKind::Effects => {
                        "is the effects unit, not an entity"
                    }
                    Parent::Root => "is at global scope (not in a namespace)",
                    Parent::CLinkage => {
                        "has C language linkage (its key's parent is C linkage, not a namespace)"
                    }
                    Parent::Builtin => "is a builtin (not in a namespace)",
                    Parent::Unit(_) => unreachable!(),
                };
                return Err(error(
                    n,
                    ErrorKind::Refused,
                    format!(
                        "`{}` {why}: it is never enumerated and cannot be named in `unlisted`",
                        e.text
                    ),
                ));
            }
        }
    }
    if !unlisted.insert(r.id) {
        return Err(error(
            n,
            ErrorKind::Duplicate,
            format!("a second `unlisted` line for `{}`", e.text),
        ));
    }
    if k.kind != KeyKind::Namespace
        && let Parent::Unit(pid) = k.parent
    {
        unlisted_parents.insert(pid);
    }
    entries.push((n, e.text.clone(), r.id, k.clone()));
    Ok(())
}

/// Finds the nearest enclosing hand-written whole `existing` namespace of `k`
/// in `pre`, if any.
fn enclosing_existing_ns<'a>(
    k: &Key,
    pre: &Index<'_>,
    existing_ns: &HashMap<Digest, &'a str>,
) -> Option<&'a str> {
    let mut cur = k.parent;
    for _ in 0..4096 {
        let Parent::Unit(pid) = cur else {
            return None;
        };
        if let Some(&ns_text) = existing_ns.get(&pid) {
            return Some(ns_text);
        }
        cur = pre.keys.get(&pid)?.parent;
    }
    None
}

/// Checks that no `unlisted` or `members` line contradicts a hand-written
/// `existing` entry (WP-172 Stage 2 S1: F3 & F4).
fn finish_amendments(
    existing: &ExistingState,
    pre: &Index<'_>,
    unlisted_entries: &[(u64, String, Digest, Key)],
    members_entries: &[(u64, String, Digest, Key)],
    first_err: &mut Option<LineError>,
) {
    if existing.keys.is_empty() && existing.local_keys.is_empty() {
        return;
    }
    let existing_ns: HashMap<Digest, &str> =
        existing.namespaces.iter().map(|(_, text, k)| (k.id(), text.as_str())).collect();
    for (n, text, id, k) in unlisted_entries {
        if existing.keys.contains(id) || existing.local_keys.contains(id) {
            record_err(
                first_err,
                error(
                    *n,
                    ErrorKind::Refused,
                    format!("`{text}` is listed by both `existing` and `unlisted`"),
                ),
            );
        } else if let Some(ns_text) = enclosing_existing_ns(k, pre, &existing_ns) {
            record_err(
                first_err,
                error(
                    *n,
                    ErrorKind::Refused,
                    format!(
                        "`{text}` is under hand-written whole `existing` namespace `{ns_text}`: `unlisted` cannot exclude an entry under an `existing` namespace (use `members {ns_text}` instead of `existing {ns_text}`)"
                    ),
                ),
            );
        }
    }
    for (n, text, id, k) in members_entries {
        if let Some(&ns_text) = existing_ns.get(id) {
            record_err(
                first_err,
                error(
                    *n,
                    ErrorKind::Refused,
                    format!(
                        "`{text}` is listed whole by `existing {ns_text}` and cannot also be named in `members`"
                    ),
                ),
            );
        } else if let Some(ns_text) = enclosing_existing_ns(k, pre, &existing_ns) {
            record_err(
                first_err,
                error(
                    *n,
                    ErrorKind::Refused,
                    format!(
                        "`{text}` is under hand-written whole `existing` namespace `{ns_text}`: `members` has no effect under an `existing` namespace"
                    ),
                ),
            );
        }
    }
}

fn build_table(rules: &[Rule], n: u64) -> Result<RuleTable, LineError> {
    RuleTable::new(rules.to_vec()).map_err(|e| {
        error(n, ErrorKind::NotRenamable, format!("the rules cannot be a rule table: {e}"))
    })
}

/// Final `existing` checks after all `relocate` lines have been read:
/// at least one namespace rule must exist (unless a namespace `relocate`
/// line itself failed earlier), and no `relocate` rule may match or target
/// a parent under a listed namespace.
fn finish_existing(
    existing: &ExistingState,
    pre: &Index<'_>,
    post: &Index<'_>,
    table: &RuleTable,
    target_parents: &[Parent],
    relocate_ns_failed: bool,
) -> Result<(), LineError> {
    let Some(first_n) = existing.first else {
        return Ok(());
    };
    if !relocate_ns_failed && !table.rules().iter().any(|r| r.kind == KeyKind::Namespace) {
        return Err(error(first_n, ErrorKind::Refused, "existing without a namespace rule"));
    }
    check_existing_namespaces(&existing.namespaces, pre, post, table, target_parents)
}

/// `RuleTable` has no insertion, so the table a `relocate` line's parent is
/// mapped by is built again from the rules above it, and only when that
/// line has a parent and a rule was added since.
pub fn resolve_with(
    lines: &[(u64, Line)],
    pre: &[Record],
    post: &[Record],
    facts: &Facts,
) -> Result<Resolved, LineError> {
    resolve_with_meta(lines, pre, post, facts).map(|(r, _)| r)
}

#[allow(clippy::too_many_lines, reason = "file-order error tracking across line kinds")]
fn resolve_with_meta(
    lines: &[(u64, Line)],
    pre: &[Record],
    post: &[Record],
    facts: &Facts,
) -> Result<(Resolved, EnumerateMeta), LineError> {
    let (pre, post) = (Index::new(pre), Index::new(post));
    let (mut rules, mut unwritten, mut looked) = (Vec::new(), Vec::new(), Vec::new());
    let (mut matches, mut produced) = (BTreeSet::new(), BTreeMap::new());
    let mut friend_rules: HashSet<Rule> = HashSet::new();
    let (mut table, mut stale) = (RuleTable::empty(), false);
    let (mut changed, mut removed) = (BTreeSet::new(), BTreeSet::new());
    let mut existing = ExistingState::default();
    let mut enumerate_line: Option<u64> = None;
    let mut members: BTreeSet<Digest> = BTreeSet::new();
    let mut members_entries: Vec<(u64, String, Digest, Key)> = Vec::new();
    let mut unlisted: BTreeSet<Digest> = BTreeSet::new();
    let mut unlisted_parents: BTreeSet<Digest> = BTreeSet::new();
    let mut unlisted_entries: Vec<(u64, String, Digest, Key)> = Vec::new();
    let mut target_parents: Vec<Parent> = Vec::new();
    let mut first_err: Option<LineError> = None;
    let mut relocate_ns_failed = false;
    let (mut kept, mut kept_lines, mut bound_lines) = (BTreeSet::new(), Vec::new(), Vec::new());
    let (mut covers, mut covers_lines, mut stayers) = (BTreeSet::new(), Vec::new(), Vec::new());
    for &(n, ref l) in lines {
        match l {
            Line::Relocate { entity, parent, name } => {
                let r = match resolve_in(entity, &pre, "pre-images") {
                    Ok(r) => r,
                    Err((k, d)) => {
                        record_err(&mut first_err, error(n, k, d));
                        relocate_ns_failed = true;
                        continue;
                    }
                };
                let k = r.key.clone().expect("resolve_in gives a record with a Key");
                let is_ns = k.kind == KeyKind::Namespace;
                let new_name = match relocated_name(n, entity, name.as_deref(), r.id, &k, facts) {
                    Ok(v) => v,
                    Err(e) => {
                        record_err(&mut first_err, e);
                        relocate_ns_failed |= is_ns;
                        continue;
                    }
                };
                let friends = undefined_friends(r, &k, &pre, facts);
                if stale && (parent.is_some() || (!friends.is_empty() && new_name != k.name)) {
                    match build_table(&rules, n) {
                        Ok(t) => {
                            table = t;
                            stale = false;
                        }
                        Err(e) => {
                            record_err(&mut first_err, e);
                            relocate_ns_failed |= is_ns;
                            continue;
                        }
                    }
                }
                let mut probes = Vec::new();
                let c_linkage = k.parent == Parent::CLinkage;
                let p = match parent
                    .as_ref()
                    .map(|p| resolve_in(p, &post, "post-images"))
                    .transpose()
                {
                    Ok(p) => p,
                    Err((k, d)) => {
                        record_err(&mut first_err, error(n, k, d));
                        relocate_ns_failed |= is_ns;
                        continue;
                    }
                };
                let raw_parent = match p {
                    _ if c_linkage => Parent::CLinkage,
                    None => Parent::Root,
                    Some(r) => Parent::Unit(r.id),
                };
                let new_parent = match p {
                    _ if c_linkage => Parent::CLinkage,
                    None => Parent::Root,
                    Some(r) => map_parent(Parent::Unit(r.id), &post, &table, &mut probes),
                };
                let main = Rule {
                    parent: new_parent,
                    kind: k.kind,
                    name: new_name,
                    disc: k.disc,
                    to_parent: k.parent,
                    to_name: k.name.clone(),
                };
                if c_linkage && main.name == main.to_name {
                    unwritten.push(n);
                    continue;
                }
                let mut line_failed = false;
                for (i, rule) in
                    with_friends(main, &friends, &post, &table, &mut probes).into_iter().enumerate()
                {
                    let of = if i == 0 {
                        format!("`{}`", entity.text)
                    } else {
                        format!("`{}`'s undefined friend declaration", entity.text)
                    };
                    if let Err(e) = rule_checks(n, &rule, &of, &looked) {
                        record_err(&mut first_err, e);
                        line_failed = true;
                        break;
                    }
                    if friend_rules.contains(&rule) {
                        continue;
                    }
                    match admitted(n, &rule, i > 0, &of, &rules, &mut matches, &mut produced) {
                        Ok(false) => continue,
                        Ok(true) => {}
                        Err(e) => {
                            record_err(&mut first_err, e);
                            line_failed = true;
                            break;
                        }
                    }
                    if i > 0 {
                        friend_rules.insert(rule.clone());
                    }
                    rules.push(rule);
                    stale = true;
                }
                if line_failed {
                    relocate_ns_failed |= is_ns;
                    continue;
                }
                if !c_linkage && raw_parent != Parent::Root {
                    target_parents.push(raw_parent);
                }
                if !probes.is_empty() {
                    let what = match parent {
                        Some(p) => format!("`{}`", p.text),
                        None => format!("the class of a friend declaration of `{}`", entity.text),
                    };
                    looked.push((n, what, probes));
                }
            }
            Line::Changed(e) => {
                match exemption(n, e, &pre, "pre-images", &mut changed, "changed") {
                    Ok(r) => bound_lines.push(bound(n, "changed", r, false)),
                    Err(e) => record_err(&mut first_err, e),
                }
            }
            Line::Removed(e) => {
                match exemption(n, e, &pre, "pre-images", &mut removed, "removed") {
                    Ok(r) => bound_lines.push(bound(n, "removed", r, false)),
                    Err(e) => record_err(&mut first_err, e),
                }
            }
            // WP-220 fix round 2: in the pre-images, with no rules.
            Line::Kept(e) => match exemption(n, e, &pre, "pre-images", &mut kept, "kept") {
                Ok(r) => {
                    let k = r.key.as_ref().expect("resolve_in gives a record with a Key");
                    if let Some(why) = unkeepable(k, &pre) {
                        record_err(
                            &mut first_err,
                            error(
                                n,
                                ErrorKind::Refused,
                                format!("`{}` cannot be kept: {why}", e.text),
                            ),
                        );
                    } else {
                        kept_lines.push((n, e.text.clone(), r.id));
                        bound_lines.push(bound(n, "kept", r, false));
                    }
                }
                Err(e) => record_err(&mut first_err, e),
            },
            // WP-220 fix round 4: resolved as `kept` is; its cover is kept,
            // whatever its kind (verify says `unfit` where it cannot prove it).
            Line::Stayer(e) => match resolve_in(e, &pre, "pre-images") {
                Ok(r) => {
                    let (c, how) = pre.cover(r.id);
                    let text = if c == r.id {
                        e.text.clone()
                    } else {
                        let owner = pre.all.iter().find(|o| o.id == c).map_or("?", |o| &o.name);
                        format!("{} (covered by `{owner}`)", e.text)
                    };
                    covers_lines.push((n, text, c));
                    covers.insert(c);
                    stayers.push(r.id);
                    bound_lines
                        .push(Bound { cover: Some((c, how)), ..bound(n, "stayer", r, false) });
                }
                Err((k, d)) => record_err(&mut first_err, error(n, k, d)),
            },
            Line::Existing(e) => {
                if let Err(e) = resolve_existing(n, e, &pre, facts, &mut existing) {
                    record_err(&mut first_err, e);
                }
            }
            Line::Enumerate => {
                if enumerate_line.is_some() {
                    record_err(
                        &mut first_err,
                        error(n, ErrorKind::Duplicate, "a second `enumerate` line"),
                    );
                } else {
                    enumerate_line = Some(n);
                }
            }
            Line::Members(e) => {
                if let Err(e) = resolve_members(n, e, &pre, &mut members, &mut members_entries) {
                    record_err(&mut first_err, e);
                }
            }
            Line::Unlisted(e) => {
                if let Err(e) = resolve_unlisted(
                    n,
                    e,
                    &pre,
                    &mut unlisted,
                    &mut unlisted_parents,
                    &mut unlisted_entries,
                ) {
                    record_err(&mut first_err, e);
                }
            }
            Line::Created(_) | Line::Placed(_) => {}
        }
    }
    if stale {
        match build_table(&rules, lines.last().map_or(0, |(n, _)| *n)) {
            Ok(t) => table = t,
            Err(e) => record_err(&mut first_err, e),
        }
    }
    let removed: Vec<Digest> = removed.into_iter().collect();
    for (n, text, id) in &kept_lines {
        if let Err(e) = kept_against(*n, "kept", text, *id, &table, &removed) {
            record_err(&mut first_err, e);
        }
    }
    for (n, text, id) in &covers_lines {
        if let Err(e) = kept_against(*n, "stayer", text, *id, &table, &removed) {
            record_err(&mut first_err, e);
        }
    }
    if let Err(e) =
        finish_existing(&existing, &pre, &post, &table, &target_parents, relocate_ns_failed)
    {
        record_err(&mut first_err, e);
    }
    finish_amendments(&existing, &pre, &unlisted_entries, &members_entries, &mut first_err);
    if let Some(en) = enumerate_line
        && !relocate_ns_failed
        && !table.rules().iter().any(|r| r.kind == KeyKind::Namespace)
    {
        record_err(
            &mut first_err,
            error(en, ErrorKind::Refused, "enumerate without a namespace rule"),
        );
    }
    if let Some(e) = first_err {
        return Err(e);
    }
    let meta = EnumerateMeta { given_names: existing.given_names, unlisted_parents };
    let resolved = Resolved {
        rules: table,
        changed: changed.into_iter().collect(),
        removed,
        existing: existing.keys.into_iter().collect(),
        existing_local: existing.local.into_iter().collect(),
        existing_openings: Vec::new(),
        enumerate: enumerate_line.is_some(),
        members: members.into_iter().collect(),
        unlisted: unlisted.into_iter().collect(),
        unwritten,
        kept: kept.union(&covers).copied().collect(),
        stayers,
        bound: bound_lines,
    };
    Ok((resolved, meta))
}

/// `post_mapped`: the post-images' records under `resolved.rules` (and its
/// `existing` lists), in any order.
///
/// The `created` and `placed` lines, in file order, resolved in
/// `post_mapped`, and the `Declared` of the file, with the `kept` keys
/// `resolved` holds. A `placed` key is written in `created` and in `kept`
/// (WP-220 fix round 2); it is refused as a `kept` key is, and a key both
/// `placed` and `created`, or `placed` and `kept`, is `Duplicate`. The
/// lines bound are added to `resolved.bound` ([`finish_bound`] returns
/// them, in file order).
pub fn finish(
    lines: &[(u64, Line)],
    resolved: Resolved,
    post_mapped: &[Record],
) -> Result<Declared, LineError> {
    finish_bound(lines, resolved, post_mapped).map(|(d, _)| d)
}

/// [`finish`] and the lines bound, in file order.
pub fn finish_bound(
    lines: &[(u64, Line)],
    resolved: Resolved,
    post_mapped: &[Record],
) -> Result<(Declared, Vec<Bound>), LineError> {
    let index = Index::new(post_mapped);
    let (mut created, mut placed) = (BTreeSet::new(), BTreeSet::new());
    let mut kept: BTreeSet<Digest> = resolved.kept.iter().copied().collect();
    let mut bound_lines = resolved.bound.clone();
    for (n, l) in lines {
        match l {
            Line::Created(e) => {
                let r = resolve_in(e, &index, "post-images").map_err(|(k, d)| error(*n, k, d))?;
                if placed.contains(&r.id) {
                    return Err(error(
                        *n,
                        ErrorKind::Duplicate,
                        format!("`{}` is `placed` already: `placed` writes `created` too", e.text),
                    ));
                }
                exemption(*n, e, &index, "post-images", &mut created, "created")?;
                bound_lines.push(bound(*n, "created", r, true));
            }
            Line::Placed(e) => {
                let r = exemption(*n, e, &index, "post-images", &mut placed, "placed")?;
                let k = r.key.as_ref().expect("resolve_in gives a record with a Key");
                if let Some(why) = unkeepable(k, &index) {
                    return Err(error(
                        *n,
                        ErrorKind::Refused,
                        format!("`{}` cannot be placed: {why}", e.text),
                    ));
                }
                kept_against(*n, "placed", &e.text, r.id, &resolved.rules, &resolved.removed)?;
                if !created.insert(r.id) {
                    return Err(error(
                        *n,
                        ErrorKind::Duplicate,
                        format!("`{}` is `created` already: `placed` writes `created` too", e.text),
                    ));
                }
                if !kept.insert(r.id) {
                    return Err(error(
                        *n,
                        ErrorKind::Duplicate,
                        format!("`{}` is `kept` already: `placed` writes `kept` too", e.text),
                    ));
                }
                bound_lines.push(bound(*n, "placed", r, true));
            }
            _ => {}
        }
    }
    bound_lines.sort_by_key(|b| b.line);
    let Resolved { rules, changed, removed, existing, existing_local, existing_openings, .. } =
        resolved;
    match Declared::new(rules.rules().to_vec(), changed, created.into_iter().collect(), removed)
        .and_then(|d| d.with_kept(kept.into_iter().collect()))
        .and_then(|d| d.with_existing(existing, existing_local))
        .and_then(|d| d.with_existing_openings(existing_openings))
    {
        Ok(d) => Ok((d, bound_lines)),
        Err(e) => {
            unreachable!(
                "the lists of resolved lines are sorted, without duplicates and checked: {e}"
            )
        }
    }
}

/// Whether some unit of `index` has `e`'s name (and kind, if given).
fn named(e: &Entity, index: &Index<'_>) -> bool {
    index
        .by_name
        .get(e.text.as_str())
        .is_some_and(|rs| rs.iter().any(|r| e.kind.is_none_or(|k| r.kind == k)))
}

// ---------------------------------------------------------------------------
// The command (spec/exec.md §8.8), and what `slip units` shares with it

/// The most observers `declare` and `units` parse (§8.8): each is parsed
/// in this process, one after another.
pub(crate) const MAX_SELECTED: usize = 64;

/// What `declare` and `units` work over: the store (opened shared), the
/// plan, its selected observers and the image, every path made absolute.
pub(crate) struct InProcess {
    /// Kept open (shared) while the command runs.
    pub(crate) store: Store,
    pub(crate) plan: Plan,
    pub(crate) plan_id: Digest,
    pub(crate) observers: Vec<Observer>,
    pub(crate) image: Image,
}

impl InProcess {
    /// §8.8: the store opened shared, the plan resolved as for `parse`, the
    /// image made as for `verify`, and the selection, which must keep from
    /// 1 to [`MAX_SELECTED`] observers. `command` names the command in the
    /// input errors.
    pub(crate) fn open(
        command: &str,
        plan: &OsString,
        image: &ImageArgs,
        store: &Path,
        only: &[Vec<u8>],
        limit: Option<u64>,
    ) -> commands::Result<InProcess> {
        Self::open_with_overlay(command, plan, image, None, store, only, limit)
    }

    pub(crate) fn open_with_overlay(
        command: &str,
        plan: &OsString,
        image: &ImageArgs,
        overlay: Option<Digest>,
        store: &Path,
        only: &[Vec<u8>],
        limit: Option<u64>,
    ) -> commands::Result<InProcess> {
        let store = commands::open_store(&absolute(store)?, Access::Shared)?;
        // A plan given as a file is read here, before any parse changes the
        // current directory.
        let (plan, plan_id) = commands::load_plan_for_kiln(&store, plan)?;
        let image = match overlay {
            Some(ov_id) => Image::from_post(&store, &slip_exec::worker::PostImage::Overlay(ov_id))
                .map_err(|e| Failure::Input(format!("{command}: {e}")))?,
            None => {
                Image::from_args(image).map_err(|e| Failure::Input(format!("{command}: {e}")))?
            }
        };
        let observers = commands::select(&plan.observers, only, limit);
        if observers.is_empty() || observers.len() > MAX_SELECTED {
            return Err(Failure::Input(format!(
                "{command}: the selection keeps {} of the plan's {} observer(s); {command} \
                 parses every one in this process and needs from 1 to {MAX_SELECTED}",
                observers.len(),
                plan.observers.len()
            )));
        }
        Ok(InProcess { store, plan, plan_id, observers, image })
    }

    /// The unit records (`slip_digest::records`) of `side` of `o` under
    /// `rules`, with the run's files `files` (`spec/verify.md` §2.1: each
    /// buffer decided by the subject path of its real path, as the verify
    /// job decides it; `None` makes every file read-only; not read when
    /// `rules` is empty); `None`, after the warning of §8.8 on `err`, when
    /// that image does not parse `ok`. A failure of the parse itself, or of
    /// the records, is an input error naming the main file: no record is
    /// guessed, and none is left out silently.
    #[allow(clippy::too_many_arguments, reason = "no default for existing lists at call sites")]
    pub(crate) fn records(
        &self,
        command: &str,
        o: &Observer,
        side: Side,
        rules: &RuleTable,
        files: Option<&Ownership>,
        existing: &[Digest],
        existing_local: &[ExistingLocal],
        existing_openings: &[ExistingOpening],
        err: &mut dyn Write,
    ) -> commands::Result<Option<Vec<Record>>> {
        let walk = |input: &slip_digest::Input<'_>| {
            if rules.rules().is_empty() {
                return slip_digest::records::records(
                    input,
                    rules,
                    ReadOnly::EVERY_FILE,
                    existing,
                    existing_local,
                    existing_openings,
                );
            }
            let read_only = ReadOnlyFiles::new(files, input.sm, input.subject_path);
            slip_digest::records::records(
                input,
                rules,
                ReadOnly::files(&read_only),
                existing,
                existing_local,
                existing_openings,
            )
        };
        self.walk(command, o, side, walk, err)
    }

    /// What `walk` gives for `side` of `o`, parsed and guarded as
    /// [`InProcess::records`] says; `None`, after the warning, when the
    /// image does not parse `ok`.
    pub(crate) fn walk<T: Send>(
        &self,
        command: &str,
        o: &Observer,
        side: Side,
        walk: impl FnOnce(&slip_digest::Input<'_>) -> Result<T, String> + Send,
        err: &mut dyn Write,
    ) -> commands::Result<Option<T>> {
        let main = String::from_utf8_lossy(&o.main.path).into_owned();
        let fail = |e: String| Failure::Input(format!("{command}: {main}: {e}"));
        // The guards of the post-image parse (`spec/verify.md` §5.3: G1,
        // L1, G4, G5, G6) on a post-image of the tree form, as the verify
        // job checks them: without them the parse need not be the real
        // post-image's, and a file's subject path need not be a real path
        // (ownership decided on it can give a wrong rule parent or a wrong
        // `created` key). A failure is an input error: no record is
        // guessed. O2 holds by construction here (`spec/exec.md` §8.8).
        let (shard, records) = if side == Side::Post && !self.image.is_identity() {
            let (shard, looked) =
                self.image.parse_looking_pp(o, side, Phase::Map, 0, true, walk).map_err(fail)?;
            if let Some((_, lookups)) = &looked {
                let inputs = shard.inputs.as_deref().unwrap_or_default();
                let mut resolver = self.image.resolver();
                if let Some(reason) = crate::verify_job::post_parse_guards(
                    &self.image,
                    &mut resolver,
                    &o.command,
                    inputs,
                    lookups,
                ) {
                    return Err(fail(reason));
                }
            }
            (shard, looked.map(|(records, _)| records))
        } else {
            self.image.parse_pp(o, side, Phase::Map, 0, true, walk).map_err(fail)?
        };
        match records {
            Some(Ok(records)) => Ok(Some(records)),
            Some(Err(e)) => Err(fail(e)),
            None => {
                let which = match side {
                    Side::Pre => "pre",
                    Side::Post => "post",
                };
                let _ = write!(err, "slip: warning: {command}: ");
                let _ = err.write_all(&o.main.path);
                let _ = writeln!(err, ": the {which}-image is {}", shard.outcome.status.name());
                Ok(None)
            }
        }
    }
}

/// `path` made absolute against the current directory.
pub(crate) fn absolute(path: &Path) -> commands::Result<PathBuf> {
    std::path::absolute(path).map_err(|e| Failure::Input(format!("{}: {e}", path.display())))
}

/// Records of several observers as one set (§8.8): a record given by more
/// than one observer once, in the order first seen.
#[derive(Default)]
pub(crate) struct Merged {
    seen: HashSet<Record>,
    pub(crate) records: Vec<Record>,
}

impl Merged {
    pub(crate) fn add(&mut self, records: Vec<Record>) {
        for r in records {
            if !self.seen.contains(&r) {
                self.seen.insert(r.clone());
                self.records.push(r);
            }
        }
    }
}

/// `slip declare` (`spec/exec.md` §8.8).
pub fn main(args: &DeclareArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let result = declare(args, out, err);
    commands::finish(result, out, err)
}

/// §8.8's note for a `relocate` line that writes no rule (§2.3, an entity
/// with C language linkage moved and not renamed).
const UNWRITTEN: &str = "the entity has C language linkage and keeps its name: the move changes no key, and the line writes no rule";

/// WP-053 review F2: an `--owned` entry that covers no file a pre-image
/// read (`--owned <post tree>`, say) makes no file owned through it: a
/// warning per entry.
fn warn_uncovered(files: &Ownership, read: &BTreeSet<Vec<u8>>, err: &mut dyn Write) {
    for entry in &files.owned {
        if !read.iter().any(|p| slip_model::transform::covers(entry, p)) {
            let _ = write!(err, "slip: warning: declare: --owned ");
            let _ = err.write_all(entry);
            let _ = writeln!(err, " covers no file the selected observers' pre-images read");
        }
    }
    // WP-118 R7.3: the same for a `--rebuilt` entry.
    for entry in &files.rebuilt {
        if !read.iter().any(|p| slip_model::transform::covers(entry, p)) {
            let _ = write!(err, "slip: warning: declare: --rebuilt ");
            let _ = err.write_all(entry);
            let _ = writeln!(err, " covers no file of the selected observers");
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "command orchestration across parse, enumerate, and write"
)]
fn declare(a: &DeclareArgs, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    let from = absolute(&a.from)?;
    let target = absolute(&a.out)?;
    let existing_list_target = a.existing_list.as_deref().map(absolute).transpose()?;
    let bytes =
        std::fs::read(&from).map_err(|e| Failure::Input(format!("{}: {e}", a.from.display())))?;
    let text = std::str::from_utf8(&bytes).map_err(|e| {
        Failure::Input(format!("{}: the text is not UTF-8 ({e})", a.from.display()))
    })?;
    let line_error = |e: &LineError, err: &mut dyn Write| {
        let _ =
            writeln!(err, "slip: {}:{}: {}: {}", a.from.display(), e.line, e.kind.name(), e.detail);
        status::FINDINGS
    };
    let lines = match read(text) {
        Ok(lines) => lines,
        Err(e) => return Ok(line_error(&e, err)),
    };
    let has_enumerate = lines.iter().any(|(_, l)| matches!(l, Line::Enumerate));
    if a.existing_list.is_some() && !has_enumerate {
        return Err(Failure::Usage("`--existing-list` needs an `enumerate` line".to_owned()));
    }
    if a.members_only && !has_enumerate {
        return Err(Failure::Usage("`--members-only` needs an `enumerate` line".to_owned()));
    }
    // The run's files (`spec/verify.md` §2.1, §2.3): a rule renames owned
    // entities only, so a `relocate` line needs them, and there is no
    // default (knowing less never accepts more; "the roots" by default
    // would make a dependency's entity renamable by accident). Checked
    // before anything is parsed.
    if a.owned.is_empty() && lines.iter().any(|(_, l)| matches!(l, Line::Relocate { .. })) {
        return Err(Failure::Usage("a relocate line needs the run's files: --owned".to_owned()));
    }
    let files = commands::ownership(&a.owned, &a.readonly, &a.rebuilt)?;
    let run = InProcess::open_with_overlay(
        "declare", &a.plan, &a.image, a.overlay, &a.store, &a.only, a.limit,
    )?;
    let need = needs(&lines);

    // The images with no rules: every pre-image; the post-images when a
    // `relocate` names a parent.
    let none = RuleTable::empty();
    let (mut pre, mut post) = (Merged::default(), Merged::default());
    let mut post_ok = vec![false; run.observers.len()];
    // With a `relocate` or `existing` line, the pre-images' facts under the
    // run's files (`DependencyEntity`, the rules of undefined friends); with
    // the run's files, the subject paths every pre-image read (the warning
    // below).
    let needs_facts =
        lines.iter().any(|(_, l)| matches!(l, Line::Relocate { .. } | Line::Existing(_)));
    let mut facts = Facts::default();
    let mut read: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (i, o) in run.observers.iter().enumerate() {
        let walk = |input: &slip_digest::Input<'_>| {
            let records =
                slip_digest::records::records(input, &none, ReadOnly::EVERY_FILE, &[], &[], &[])?;
            let mut paths = Vec::new();
            let mut facts = None;
            if let Some(files) = files.as_ref() {
                paths = input.sm.file_ids().map(|f| (input.subject_path)(f)).collect();
                if needs_facts {
                    let ro = ReadOnlyFiles::new(Some(files), input.sm, input.subject_path);
                    facts = Some(slip_digest::records::facts(input, ReadOnly::files(&ro)));
                }
            }
            Ok((records, paths, facts))
        };
        if let Some((r, paths, f)) = run.walk("declare", o, Side::Pre, walk, err)? {
            pre.add(r);
            read.extend(paths.into_iter().filter(|p| !p.is_empty()));
            if let Some(f) = f {
                facts.merge(f);
            }
        }
        if need.post
            && let Some(r) =
                run.records("declare", o, Side::Post, &none, None, &[], &[], &[], err)?
        {
            post.add(r);
            post_ok[i] = true;
        }
    }
    if let Some(files) = files.as_ref() {
        warn_uncovered(files, &read, err);
    }
    let (mut resolved, meta) = match resolve_with_meta(&lines, &pre.records, &post.records, &facts)
    {
        Ok(r) => r,
        Err(e) => {
            // A `kept` line no pre-image unit is named by: if a post-image
            // unit is, the message says `placed` (WP-220 fix round 2). The
            // post-images are parsed for the hint only on this path.
            let kept_line =
                |n: u64| lines.iter().any(|(m, l)| *m == n && matches!(l, Line::Kept(_)));
            if e.kind == ErrorKind::NoUnit && kept_line(e.line) {
                let mut hint = Merged::default();
                if need.post {
                    hint.records.clone_from(&post.records);
                } else {
                    for o in &run.observers {
                        let r =
                            run.records("declare", o, Side::Post, &none, None, &[], &[], &[], err)?;
                        if let Some(r) = r {
                            hint.add(r);
                        }
                    }
                }
                return Ok(line_error(&with_placed_hint(e, &lines, &hint.records), err));
            }
            return Ok(line_error(&e, err));
        }
    };
    for n in &resolved.unwritten {
        let _ = writeln!(err, "slip: note: {}:{n}: {UNWRITTEN}", a.from.display());
    }

    // WP-172: when `enumerate` is present, read every observer's round-0 map
    // shard from the store and enumerate existing entries BEFORE resolving
    // `created` / `kept` in `post_mapped`. On any error nothing is written.
    let enumerated_run: Option<EnumeratedRun> = if resolved.enumerate {
        let Some(ref own) = files else {
            unreachable!("enumerate requires a namespace rule, which requires --owned");
        };
        // The parents of `unlisted` entities are passed apart from the
        // `members` lines: they keep their namespace from being listed whole
        // (W5) but, unlike an explicit `members` line, never override a
        // produced space (WP-172 Stage 2 follow-ups round 2, S2).
        let unlisted_parents: Vec<Digest> = meta.unlisted_parents.iter().copied().collect();
        let erun = crate::enumerate::run(
            &run.store,
            &run.plan,
            &run.plan_id,
            own,
            &resolved.rules,
            &resolved.existing,
            &resolved.existing_local,
            &resolved.members,
            &resolved.unlisted,
            &unlisted_parents,
            a.members_only,
            a.jobs,
        )?;
        resolved.existing.clone_from(&erun.result.existing);
        resolved.existing_local.clone_from(&erun.result.existing_local);
        resolved.existing_openings.clone_from(&erun.result.existing_openings);
        Some(erun)
    } else {
        None
    };

    // The post-images under the rules (and `existing` lists) the file gives,
    // for `created` and `placed` lines.
    let mut mapped = Merged::default();
    if need.post_mapped {
        for (i, o) in run.observers.iter().enumerate() {
            // A post-image that did not parse has been warned about once.
            if need.post && !post_ok[i] {
                continue;
            }
            let active_openings = if resolved.existing_openings.is_empty() {
                Vec::new()
            } else {
                // Round 0 is the pre shard of the `slip verify` this
                // `DECL` is for (`Post.pre` is 0 there, `verify_cmd`); in a
                // transform's run, reduce's derived `Declared` (`spec/edits.md`
                // §6.2) has none, while `check --declared` filters against the
                // run's own round (`params.pre = input.round`).
                let pre_shard = run
                    .store
                    .read_shard(&run.plan_id, Phase::Map, 0, &o.id)
                    .map_err(|e| commands::store_failure(run.store.root(), &e))?
                    .map(|bytes| slip_model::Shard::from_bytes(&bytes))
                    .transpose()
                    .map_err(|e| Failure::Input(format!("declare: map shard decode: {e}")))?;
                crate::verify_job::active_existing_openings(
                    &run.store,
                    pre_shard.as_ref(),
                    files.as_ref(),
                    &resolved.existing_openings,
                )
                .map_err(Failure::Input)?
            };
            if let Some(r) = run.records(
                "declare",
                o,
                Side::Post,
                &resolved.rules,
                files.as_ref(),
                &resolved.existing,
                &resolved.existing_local,
                &active_openings,
                err,
            )? {
                mapped.add(r);
            }
        }
    }
    let stayers = resolved.stayers.clone();
    let (declared, bound) = match finish_bound(&lines, resolved, &mapped.records) {
        Ok(d) => d,
        Err(e) => return Ok(line_error(&e, err)),
    };
    // WP-220 fix round 4 (design 220r2 §2, check 1): every stayer's cover is
    // in the container's `kept`, or no container is written.
    if let Some(code) = check_covered(&stayers, declared.kept(), &pre.records, err) {
        return Ok(code);
    }

    // `files` is present exactly when there is a rule (`spec/verify.md`
    // §2 rule 6: a second encoding of the empty table is refused). Without
    // a rule the options were checked above and are not written.
    let files = if declared.rules().rules().is_empty() { None } else { files };
    let declared = declared.with_files(files);
    let decl_bytes = declared.to_bytes();
    let decl_id = content_id(&decl_bytes)
        .unwrap_or_else(|e| unreachable!("a Declared encodes as a valid DECL: {e}"));

    if let (Some(list_path), Some(shown_list), Some(erun)) =
        (&existing_list_target, &a.existing_list, &enumerated_run)
    {
        let text = erun.format_review(&meta.given_names);
        write_beside(list_path, text.as_bytes())
            .map_err(|e| Failure::Input(format!("{}: {e}", shown_list.display())))?;
    }
    if let Some(erun) = &enumerated_run {
        let rec = erun.record();
        run.store
            .publish_existing(&decl_id, &rec.to_bytes())
            .map_err(|e| commands::store_failure(run.store.root(), &e))?;
    }
    write_declared(&declared, &decl_bytes, decl_id, enumerated_run.as_ref(), &target, &a.out, out)?;
    // One line per bound exemption line (§8.8, WP-220 fix round 2).
    for b in &bound {
        let _ = writeln!(out, "{b}");
    }
    Ok(status::OK)
}

/// Writes `declared` to `target` (named `shown` in errors) and prints the
/// summary lines of `spec/exec.md` §8.8 on `out`.
fn write_declared(
    declared: &Declared,
    bytes: &[u8],
    id: Digest,
    enumerated: Option<&EnumeratedRun>,
    target: &Path,
    shown: &Path,
    out: &mut dyn Write,
) -> commands::Result<()> {
    write_beside(target, bytes).map_err(|e| Failure::Input(format!("{}: {e}", shown.display())))?;
    let _ = writeln!(out, "declared {id}");
    let _ = writeln!(out, "rules {} {}", declared.rules_id(), declared.rules().rules().len());
    let _ = writeln!(out, "changed {}", declared.changed().len());
    let _ = writeln!(out, "created {}", declared.created().len());
    let _ = writeln!(out, "removed {}", declared.removed().len());
    let _ = writeln!(out, "kept {}", declared.kept().len());
    if !declared.existing().is_empty() || !declared.existing_local().is_empty() {
        let _ = writeln!(out, "existing {}", declared.existing().len());
        let _ = writeln!(out, "existing_local {}", declared.existing_local().len());
    }
    if !declared.existing_openings().is_empty() {
        let _ = writeln!(out, "existing_openings {}", declared.existing_openings().len());
    }
    if let Some(erun) = enumerated {
        let rec = erun.record();
        let _ = writeln!(
            out,
            "enumerated {} {} {} from {} lists of {} observers, {} without an ok map shard",
            rec.whole, rec.keys, rec.local, rec.lists, rec.observers, rec.skipped
        );
        // An explicit `members` line that overrode a produced space is said
        // on standard output too, never silently (round 2, S2).
        for line in erun.produced_members_lines() {
            let _ = writeln!(out, "{line}");
        }
    }
    Ok(())
}

/// `bytes` written to a file beside `path` and renamed over it: `path` is
/// the old file or the whole new one, never part of it.
fn write_beside(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = crate::verify_cmd::beside(path);
    let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}
