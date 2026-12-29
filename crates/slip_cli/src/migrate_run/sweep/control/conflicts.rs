//! WP-945. The causes for which a judged run published nothing, for the one who
//! chooses the next step (`spec/landed/migrate/WP-945.md`). The readers that one
//! cause refused are one item. It is made of what the judge recorded: no message
//! is read, and nothing here changes a verdict or what is published.
use super::holds::{Place, RowId, original};
use super::*;
use crate::migrate_run::UnitTrack;
use crate::migrate_run::issues::{self, Issue, Source};
use crate::migrate_run::one_pass::Share;
use crate::migrate_run::second::{Decided, Refusal};
use crate::transform::lines::shown_path;
use crate::verify_diagnostics::{Diagnostic, Kind};
use slip_model::hash::tagged_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{PolicyKind, local_unit_key};
use slip_model::verdict::{Finding, FindingKind};
use slip_model::wire::Encoder;
use slip_verify::run::Report;
use slip_verify::spelling::Outcome;
use std::cmp::Reverse;
use std::path::Path;

/// The field of the control's report that names the list.
pub(super) const FIELD: &str = "conflicts";
const JSON: &str = "conflicts.json";
const TEXT: &str = "conflicts.txt";
/// How many readers of an item are named, and how many of the entities that are
/// only around it.
const NAMED: usize = 5;
const AROUND: usize = 12;
/// What is said of an item whose readers can have several causes.
const NOT_APART: &str = "not told apart";
/// How many lines an item has in the text at most.
const LINES: usize = 12;

/// What an error or a finding says of itself. Its reader is not in it.
#[derive(Clone, Debug, Default)]
pub(super) struct About {
    /// Its number among those of its reader. The first error is 0.
    number: usize,
    /// The front end's name of the error, or verify's kind of the finding.
    kind: String,
    message: String,
    /// Where it is in the image.
    image: Option<(Vec<u8>, u64)>,
    /// The line and column before the edits, where no offset is recorded.
    line: Option<(Vec<u8>, u64, u64)>,
    /// Before the edits. For an error without a subject and a caret, the place that
    /// stands for them: the use of a macro, else the declaration that it names.
    instead: Option<(Vec<u8>, u64)>,
    /// For an error in the body of a macro: the use of the macro.
    used: Option<(Vec<u8>, u64)>,
    /// The declaration that the error names beside its own place.
    declared: Option<(Vec<u8>, u64)>,
    key: Option<Digest>,
    /// The name that verify has for the key.
    name: String,
    /// The kind of the key, where all of its entity is in one image alone.
    whole: Option<KeyKind>,
    /// What the key is made from, if a record can say it.
    from: Option<MadeOf>,
    /// Its places before the edits and the units that differ: a file each, which
    /// can be empty, and what is recorded there.
    evidence: Vec<(Vec<u8>, Vec<u8>)>,
}

impl About {
    pub fn error(number: usize, d: &Diagnostic, image: &Overlay) -> Self {
        let before = |site: &crate::verify_diagnostics::Site, offset: u32| {
            let buffer = Content { size: site.file.size, content: site.file.content };
            original(image, &site.file.path, buffer, offset.into())
        };
        let mut row = Encoder::new();
        row.str(&d.id).count(d.sites.len());
        let mut evidence = vec![(Vec::new(), row.into_bytes())];
        for site in &d.sites {
            let mut row = Encoder::new();
            row.u8(site.kind as u8);
            for offset in [site.lo, site.hi] {
                let at = before(site, offset);
                row.bool(at.is_some()).uv(at.unwrap_or_default());
            }
            evidence.push((site.file.path.clone(), row.into_bytes()));
        }
        // The same choice as `Place::of_error`, in the body of a macro too.
        let first = |kind| d.sites.iter().find(|s| s.kind == kind);
        let own = first(Kind::Subject).or_else(|| first(Kind::Caret));
        let of_use = first(Kind::Expansion);
        let place = |s: &crate::verify_diagnostics::Site| {
            before(s, s.lo).map(|lo| (s.file.path.clone(), lo))
        };
        // An argument is written in the use itself.
        let in_body = |own: &crate::verify_diagnostics::Site| {
            of_use.filter(|of| own.file != of.file || !(of.lo..of.hi).contains(&own.lo))
        };
        let used = own.and_then(in_body);
        // An error of a declaration has that one too, at its own place: the other is
        // what it clashes with. An error of a call has its candidates, and those can
        // differ from reader to reader, so they tell only the uses of a macro apart.
        let is_own = |site: &&crate::verify_diagnostics::Site| {
            own.is_some_and(|own| own.file == site.file && own.lo == site.lo)
        };
        let named = || d.sites.iter().filter(|s| s.kind == Kind::Declaration);
        let tells = own.is_none() || used.is_some() || named().any(|site| is_own(&site));
        let of_name = named().find(|site| tells && !is_own(site));
        let at = own.or(of_use).or(of_name);
        Self {
            number,
            kind: if d.id.is_empty() { "error".into() } else { d.id.clone() },
            message: d.message.clone(),
            image: at.map(|s| (s.file.path.clone(), s.lo.into())),
            instead: at.filter(|_| own.is_none()).and_then(place),
            used: used.and_then(place),
            declared: of_name.and_then(place),
            evidence,
            ..Self::default()
        }
    }

    pub fn finding(number: usize, f: &Finding, image: &Overlay) -> Self {
        let mut row = Encoder::new();
        row.u8(f.kind as u8);
        for key in [f.key, f.pre, f.post] {
            row.bool(key.is_some()).digest(&key.unwrap_or(Digest([0; 32])));
        }
        let marks = f.location.as_ref();
        let post = marks.map(|at| &at.post).filter(|mark| !mark.file.is_empty());
        let pre = marks.map(|at| &at.pre).filter(|mark| !mark.file.is_empty() && mark.line > 0);
        let source = post.and_then(|mark| Some((mark, mark.source?)));
        let mut evidence = vec![(Vec::new(), row.into_bytes())];
        if let Some((mark, at)) = source {
            let at = original(image, &mark.file, at.buffer, at.offset);
            let mut row = Encoder::new();
            row.uv(at.unwrap_or_default());
            evidence.push((mark.file.clone(), row.into_bytes()));
        }
        // The node of an entity that one image does not have is the entity, by the
        // name of its kind.
        let mark = match f.kind {
            FindingKind::Removed => marks.map(|at| &at.pre),
            FindingKind::Added => marks.map(|at| &at.post),
            _ => None,
        };
        let named = |mark: &slip_model::verdict::Site| {
            KeyKind::ALL.into_iter().find(|kind| kind.name() == mark.node)
        };
        let whole = mark.and_then(named);
        let from = match (f.kind, whole) {
            (
                FindingKind::DerivedChanged
                | FindingKind::DerivedIndeterminate
                | FindingKind::DerivedOnlyPre
                | FindingKind::DerivedOnlyPost,
                _,
            ) => Some(MadeOf::Text),
            // One of the image alone names what the image has there.
            (FindingKind::Removed, Some(KeyKind::UsingDeclaration | KeyKind::UsingShadow)) => {
                Some(MadeOf::Name)
            }
            _ => None,
        };
        let what = match (f.name.is_empty(), marks) {
            (false, _) => f.name.clone(),
            (true, Some(at)) => at.pre.node.clone(),
            (true, None) => String::new(),
        };
        Self {
            number,
            kind: format!("{:?}", f.kind),
            message: format!("{:?}: {what}", f.kind),
            image: source.map(|(mark, at)| (mark.file.clone(), at.offset)),
            line: pre.map(|mark| (mark.file.clone(), mark.line, mark.column)),
            key: f.key,
            name: f.name.clone(),
            whole,
            from,
            evidence,
            ..Self::default()
        }
    }

    fn evidence(&self, root: &Root) -> Vec<u8> {
        let mut row = Encoder::new();
        for (path, said) in &self.evidence {
            row.bytes(root.shown(path)).bytes(said);
        }
        row.into_bytes()
    }
}

/// Where the record is of what an entity is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MadeOf {
    /// The text of an instantiation is that of its template.
    Text,
    /// A using-declaration has the name of what it declares.
    Name,
}

/// The directory of `--relative-to`. A path in it is kept without it, so that
/// nothing of the list but the paths it prints depends on where the tree is.
#[derive(Debug, Default)]
pub(super) struct Root(Option<Vec<u8>>);

impl Root {
    /// A directory that cannot be read is none: only a patch needs it.
    pub fn of(args: &crate::args::MigrateRunArgs) -> Self {
        use std::os::unix::ffi::OsStrExt as _;
        let dir = args.relative_to.as_deref().and_then(|dir| slip_spelling::real_path(dir).ok());
        Self(dir.map(|dir| dir.as_os_str().as_bytes().to_vec()))
    }

    fn shown<'p>(&self, path: &'p [u8]) -> &'p [u8] {
        shown_path(path, self.0.as_deref())
    }

    /// The path of which `shown` is what [`Self::shown`] gives.
    fn whole(&self, shown: &[u8]) -> Vec<u8> {
        match &self.0 {
            Some(dir) if !shown.starts_with(b"/") => {
                [dir.strip_suffix(b"/").unwrap_or(dir), shown].join(&b'/')
            }
            _ => shown.to_vec(),
        }
    }
}

/// A name of the image that a reader found bound to another entity than it named
/// before: what a failed spelling of verify says.
#[derive(Clone, Debug)]
pub(super) struct Found {
    reader: Digest,
    path: Vec<u8>,
    /// Before the edits, and in the image.
    at: u64,
    image: u64,
    before: Digest,
    after: Digest,
    /// `after` as verify writes it, for the report only.
    name: String,
}

pub(super) fn found(report: &Report, image: &Overlay) -> Vec<Found> {
    let mut out = Vec::new();
    for (index, readers) in report.migration_refuted_bindings() {
        let Ok(index) = usize::try_from(index) else { continue };
        let Some(asked) = image.spellings.get(index) else { continue };
        let Some(file) = usize::try_from(asked.file).ok().and_then(|i| image.files.get(i)) else {
            continue;
        };
        let said = match report.spellings().get(index) {
            Some(Outcome::DenotesOther { found, name, .. }) => Some((*found, name)),
            _ => None,
        };
        for (reader, after) in readers {
            let name = said.filter(|(found, _)| *found == Some(after)).map(|(_, name)| name);
            out.push(Found {
                reader,
                path: file.path.clone(),
                at: blame::before(image, &file.path, asked.lo),
                image: asked.lo,
                before: asked.key,
                after,
                name: name.cloned().unwrap_or_default(),
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Class {
    Spelling,
    Binding,
    Proof,
    Unattributed,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Spelling => "spelling",
            Self::Binding => "collision/binding",
            Self::Proof => "proof",
            Self::Unattributed => "unattributed",
        }
    }

    /// Only a record that names both entities shows a conflict.
    fn label(self) -> &'static str {
        if self == Self::Binding { "conflict" } else { "gap" }
    }
}

/// Where a cause is, before the edits. The paths are those of [`Root::shown`].
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum At {
    Offset(Vec<u8>, u64),
    Line(Vec<u8>, u64, u64),
    /// Of a finding that has no place.
    Key(Digest),
    /// The first symbol that the compiled comparison finds different.
    Symbol(String),
    /// A changed file that the compiler reads and the front end does not.
    File(Vec<u8>),
}

impl At {
    fn encode(&self, row: &mut Encoder) {
        match self {
            Self::Offset(path, lo) => row.u8(1).bytes(path).uv(*lo),
            Self::Line(path, line, column) => row.u8(2).bytes(path).uv(*line).uv(*column),
            Self::Key(key) => row.u8(3).digest(key),
            Self::Symbol(name) => row.u8(4).str(name),
            Self::File(path) => row.u8(5).bytes(path),
        };
    }
}

/// What a reason says of an entity beside its key.
#[derive(Clone, Debug, Default)]
struct Told {
    name: String,
    kind: Option<KeyKind>,
    /// It is in a file that the run does not own.
    read_only: bool,
    /// The entities of the plan that it is made from.
    of: BTreeSet<Digest>,
}

/// One reason against one reader.
#[derive(Clone, Debug)]
struct Row {
    /// None is a reason against the image that no reader has.
    reader: Option<Digest>,
    class: Class,
    kind: String,
    at: Option<At>,
    /// Where it is in the image.
    image: Option<(Vec<u8>, u64)>,
    message: String,
    subjects: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    /// The declaration that an error names.
    declared: Option<At>,
    /// The use of the macro that has the place in its body.
    used: Option<At>,
    /// The key of a subject with no path but that in the root, where it has one.
    local: BTreeMap<Digest, Digest>,
    /// An entity that the plan may not list, with what the reason says of it.
    told: Option<(Digest, Told)>,
    /// For a refusal whose cause is not known: what was said of this reader.
    said: Option<String>,
    evidence: Vec<u8>,
    /// Its number among the errors of a reader that did not parse.
    error: Option<usize>,
}

impl Row {
    fn new(reader: Option<Digest>, class: Class, kind: &str) -> Self {
        Self {
            reader,
            class,
            kind: kind.into(),
            at: None,
            image: None,
            message: String::new(),
            subjects: BTreeSet::new(),
            enclosing: BTreeSet::new(),
            near: BTreeSet::new(),
            declared: None,
            used: None,
            local: BTreeMap::new(),
            told: None,
            said: None,
            evidence: Vec::new(),
            error: None,
        }
    }

    /// The same for each reader and in each plan, as long as the text before the
    /// place is.
    fn id(&self) -> String {
        let mut row = Encoder::new();
        row.str(self.class.name()).str(&self.kind).bool(self.at.is_some());
        if let Some(at) = &self.at {
            at.encode(&mut row);
        }
        let subjects = self.subjects.iter().map(|key| self.local.get(key).unwrap_or(key));
        let subjects: BTreeSet<_> = subjects.collect();
        row.count(subjects.len());
        for key in subjects {
            row.digest(key);
        }
        if let Some(at) = &self.declared {
            at.encode(&mut row);
        }
        let mut id = tagged_digest("slip.control.conflict.v1", row.as_bytes()).to_string();
        id.truncate(16);
        id
    }
}

/// One cause, with what each of its readers says.
#[derive(Debug)]
struct Item {
    id: String,
    /// None if it is a root, else the root that came before it in its witness.
    after: Option<String>,
    not_parsed: bool,
    readers: BTreeSet<Digest>,
    witness: Option<Digest>,
    /// The row of the witness.
    row: Row,
    subjects: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    /// Where the macro is used that has the place in its body.
    uses: BTreeSet<At>,
    evidence: BTreeSet<Vec<u8>>,
    /// What was said of each reader, where the causes are not told apart.
    said: BTreeMap<Digest, String>,
}

/// A row for each refused reader that has none. No refused reader is dropped.
fn add_silent(rows: &mut Vec<Row>, refused: &BTreeSet<Digest>, unread: &dyn Fn(&Digest) -> bool) {
    let told: BTreeSet<_> = rows.iter().filter_map(|row| row.reader).collect();
    for reader in refused.difference(&told) {
        let kind = if unread(reader) { "definition_recheck" } else { "no_answer" };
        rows.push(Row::new(Some(*reader), Class::Unattributed, kind));
    }
}

/// One item for each cause, in the order of the list. `name` orders the readers.
/// Neither the order of the rows nor the reader they come from decides anything.
fn group(rows: Vec<Row>, name: &dyn Fn(&Digest) -> String) -> Vec<Item> {
    let mut of = BTreeMap::<Digest, usize>::new();
    let mut roots = BTreeMap::<Digest, (usize, String)>::new();
    let rows: Vec<_> = rows.into_iter().map(|row| (row.id(), row)).collect();
    for (id, row) in &rows {
        let Some(reader) = row.reader else { continue };
        *of.entry(reader).or_default() += 1;
        if let Some(number) = row.error {
            let first = roots.entry(reader).or_insert_with(|| (number, id.clone()));
            if number < first.0 {
                *first = (number, id.clone());
            }
        }
    }
    let mut causes = BTreeMap::<String, Vec<Row>>::new();
    for (id, row) in rows {
        causes.entry(id).or_default().push(row);
    }
    let mut items: Vec<_> = causes
        .into_iter()
        .map(|(id, mut rows)| {
            let of_reader = |row: &Row| {
                let reader = row.reader.as_ref();
                let first = (row.error, row.image.clone(), row.message.clone());
                (reader.map(|r| (of[r], name(r), *r)), first)
            };
            rows.sort_by_cached_key(of_reader);
            let root = |row: &Row| row.reader.and_then(|r| roots.get(&r)).map(|(_, id)| id);
            let is_root = rows.iter().any(|row| root(row).is_none_or(|root| *root == id));
            let after = if is_root { None } else { root(&rows[0]).cloned() };
            let mut item = Item {
                after,
                not_parsed: rows.iter().any(|row| root(row).is_some()),
                readers: rows.iter().filter_map(|row| row.reader).collect(),
                witness: rows[0].reader,
                row: rows[0].clone(),
                subjects: BTreeSet::new(),
                enclosing: BTreeSet::new(),
                near: BTreeSet::new(),
                uses: BTreeSet::new(),
                evidence: BTreeSet::new(),
                said: BTreeMap::new(),
                id,
            };
            for row in rows {
                item.said.extend(row.reader.zip(row.said));
                item.subjects.extend(row.subjects);
                item.enclosing.extend(row.enclosing);
                item.near.extend(row.near);
                item.uses.extend(row.used);
                item.evidence.insert(row.evidence);
            }
            item.enclosing.retain(|key| !item.subjects.contains(key));
            item.near.retain(|k| !item.subjects.contains(k) && !item.enclosing.contains(k));
            item
        })
        .collect();
    items.sort_by(|a, b| {
        let key = |i: &Item| (i.after.is_some(), Reverse(i.readers.len()), i.row.class);
        let place = |i: &Item| (i.row.at.clone(), i.id.clone());
        key(a).cmp(&key(b)).then_with(|| place(a).cmp(&place(b)))
    });
    items
}

/// The files before the edits and in the image, each read once.
struct Texts<'a> {
    basis: &'a Basis<'a>,
    image: &'a Overlay,
    read: BTreeMap<(Vec<u8>, bool), Option<Vec<u8>>>,
}

impl Texts<'_> {
    /// Line and column of an offset, from 1. None if the file cannot be read.
    fn line(&mut self, path: &[u8], offset: u64, image: bool) -> Option<(u64, u64)> {
        let (basis, overlay) = (self.basis, self.image);
        let text = self.read.entry((path.to_vec(), image)).or_insert_with(|| {
            let changed = overlay.find(path).filter(|_| image).map(|i| &overlay.files[i]);
            if let Some(file) = changed {
                return basis.store.read_blob(&file.post.content).ok().flatten();
            }
            let disk = &DiskFiles as &dyn slip_apply::Files;
            basis.pass.map_or(disk, |p| p).read(path).ok()
        });
        let before = text.as_ref()?.get(..usize::try_from(offset).ok()?)?;
        let start = before.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let line = before.split(|b| *b == b'\n').count();
        Some((line as u64, (before.len() - start) as u64 + 1))
    }
}

/// What the judge recorded, by reader.
#[derive(Default)]
struct Index<'a> {
    /// The main file of each reader.
    mains: BTreeMap<Digest, &'a [u8]>,
    /// The ladder sites that each row names.
    sites: BTreeMap<Digest, BTreeMap<Digest, Vec<&'a Site>>>,
    /// The entities around what rejects the reader.
    near: BTreeMap<Digest, BTreeSet<Digest>>,
    found: BTreeMap<Digest, Vec<&'a Found>>,
    /// The ladder site of each name in `found`, by its place before the edits.
    names: BTreeMap<(&'a [u8], u64), &'a Site>,
}

impl<'a> Index<'a> {
    fn new(m: &'a Measured, ladders: &'a Ladders, tracks: &'a [UnitTrack]) -> Self {
        let mains = tracks.iter().map(|t| (t.observer, &t.main_path[..])).collect();
        let mut out = Self { mains, ..Self::default() };
        for (at, readers) in &m.requests {
            for (reader, rows) in readers {
                let sites = out.sites.entry(Digest(*reader)).or_default();
                for row in rows {
                    sites.entry(Digest(*row)).or_default().push(at);
                }
            }
        }
        for (key, readers) in &m.rows.near {
            for reader in readers {
                out.near.entry(*reader).or_default().insert(*key);
            }
        }
        let mut places = BTreeSet::new();
        for found in &m.found {
            out.found.entry(found.reader).or_default().push(found);
            places.insert((&found.path[..], found.at));
        }
        for site in ladders.sites.keys() {
            let (path, lo, hi, _) = coordinates(site);
            for place in places.range((path, lo)..=(path, hi)) {
                if covers(site, path, place.1) {
                    out.names.entry(*place).or_insert(site);
                }
            }
        }
        out
    }
}

/// The image that was not published, and what it was judged by.
pub(super) struct Judged<'a> {
    pub m: &'a Measured,
    /// The readers that did not accept it.
    pub refused: BTreeSet<Digest>,
    pub image: (&'a Overlay, &'a BTreeSet<Digest>),
    pub proposed: &'a BTreeSet<Digest>,
    pub plan: &'a FoldOutput,
    pub owned: &'a BTreeSet<Digest>,
    pub decided: Decided,
    pub table: &'a Physical,
    pub p: &'a Projection,
    pub basis: &'a Basis<'a>,
    pub root: Root,
}

fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}

fn or_null(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| Value::Str(text.into()))
}

/// The place `at`, and the one in the image if it differs.
fn place(
    at: Option<&At>,
    image: Option<&(Vec<u8>, u64)>,
    root: &Root,
    texts: &mut Texts<'_>,
) -> Value {
    let line = |at: Option<(u64, u64)>| {
        let number = |n: Option<u64>| n.map_or(Value::Null, json_u64);
        [("line", number(at.map(|at| at.0))), ("column", number(at.map(|at| at.1)))]
    };
    let path = match at {
        Some(At::Offset(path, _) | At::Line(path, ..) | At::File(path)) => root.whole(path),
        _ => return Value::Null,
    };
    let at = match at {
        Some(At::Offset(_, lo)) => texts.line(&path, *lo, false),
        Some(At::Line(_, line, column)) => Some((*line, *column)),
        _ => None,
    };
    let mut fields = vec![("file", text(&path))];
    fields.extend(line(at));
    if let Some((file, lo)) = image {
        let there = texts.line(file, *lo, true);
        if *file != path || there != at {
            let mut image = vec![("file", text(file))];
            image.extend(line(there));
            fields.push(("image", json_obj(image)));
        }
    }
    json_obj(fields)
}

fn covers(site: &Site, path: &[u8], at: u64) -> bool {
    let (file, lo, hi, _) = coordinates(site);
    file == path && (lo == at || (lo..hi).contains(&at))
}

impl Judged<'_> {
    fn listed_unit(&self, unit: &Digest) -> bool {
        self.image.1.contains(unit) || self.owned.contains(unit)
    }

    /// The units that a key can stand for. Verify has no file in the key of an entity
    /// that is local to one, and the plan has: such a key can be of several files.
    fn candidates(&self, key: Digest) -> BTreeSet<Digest> {
        let mut out = BTreeSet::new();
        for unit in self.p.survey.units(key) {
            let whole = self.listed_unit(&unit) || self.table.local(&unit).is_some();
            let before = out.len();
            if !whole {
                out.extend(self.table.locals(&unit));
            }
            if out.len() == before {
                out.insert(unit);
            }
        }
        out
    }

    /// The unit that a key of `reader` stands for. An entity that is local to a file
    /// is in one that the reader reads. None if that leaves none or several.
    fn resolve(&self, reader: Option<Digest>, key: Digest) -> Option<Digest> {
        let mut all = self.candidates(key);
        let track = self.basis.tracks.iter().find(|track| Some(track.observer) == reader);
        all.retain(|unit| {
            let file = self.table.local(unit).map(|(_, file)| file);
            file.zip(track).is_none_or(|(file, track)| track.inputs.contains(file))
        });
        let only = all.pop_first();
        only.filter(|_| all.is_empty())
    }

    /// The unit of a key, and the key itself where the records do not tell the unit.
    fn unit_of(&self, reader: Option<Digest>, key: Digest) -> Digest {
        self.resolve(reader, key).unwrap_or(key)
    }

    /// Whether `key` is what [`Self::unit_of`] leaves of an entity that is local to a
    /// file, and that nothing tells from those of other files.
    fn is_apart(&self, key: &Digest) -> bool {
        let all = self.candidates(*key);
        !all.contains(key) && all.iter().any(|unit| self.table.local(unit).is_some())
    }

    fn at(&self, path: &[u8], lo: u64) -> At {
        At::Offset(self.root.shown(path).to_vec(), lo)
    }

    fn enclosing(&self, path: &[u8], at: u64) -> BTreeSet<Digest> {
        self.p.survey.enclosing(path, at, self.image.1)
    }

    /// Whether the records show that a name was bound to another entity of the
    /// same name: both are known, one of the two does not move, and the name that
    /// verify looked up is that of `before`.
    fn collides(&self, found: &Found) -> bool {
        let known = |key, name: &str| {
            let unit = self.resolve(Some(found.reader), key)?;
            let named = !name.is_empty() || self.name(&unit).is_some();
            (named || self.listed(&unit).is_some()).then_some(unit)
        };
        let units = [known(found.before, ""), known(found.after, &found.name)];
        let [Some(before), Some(after)] = units else { return false };
        let names = [found.before, found.after].map(|key| self.table.names.get(&key));
        let same = match names {
            [Some((_, a)), Some((_, b))] => a.name == b.name,
            _ => true,
        };
        let moves = |key| self.image.1.contains(key);
        before != after && same && !(moves(&before) && moves(&after))
    }

    /// The reasons that the judge recorded against one reader.
    fn rows(&self, reader: Digest, index: &Index<'_>) -> Vec<Row> {
        let m = self.m;
        let near = index.near.get(&reader).cloned().unwrap_or_default();
        // An error keeps the reader from all that it would say of its names.
        let parsed = !m.rows.of(reader).any(|(_, reason, ..)| reason == "diagnostic");
        let founds = index.found.get(&reader).into_iter().flatten().filter(|_| parsed);
        let mut bound: Vec<_> = founds
            .map(|f| {
                let site = index.names.get(&(&f.path[..], f.at)).copied();
                let lo = site.map_or(f.at, |at| coordinates(at).1);
                let class = if self.collides(f) { Class::Binding } else { Class::Proof };
                let mut row = Row::new(Some(reader), class, "denotes_other");
                row.at = Some(self.at(&f.path, lo));
                row.image = Some((f.path.clone(), f.image));
                let [before, after] =
                    [f.before, f.after].map(|key| self.unit_of(Some(reader), key));
                let bound = Some(f.name.clone()).filter(|name| !name.is_empty());
                row.message = format!(
                    "the name of {} is bound to {}",
                    self.words_of(&before, None),
                    self.words_of(&after, bound)
                );
                row.subjects = BTreeSet::from([before, after]);
                // Found, and not listed: no record says that the run owns it.
                let told = Told { name: f.name.clone(), read_only: true, ..Told::default() };
                row.told = Some((after, told));
                row.enclosing = self.enclosing(&f.path, lo);
                row.near.clone_from(&near);
                (f, site, row)
            })
            .collect();
        let mut out = Vec::new();
        for (key, reason, detail, is, about) in m.rows.of(reader) {
            let sites = index.sites.get(&reader).and_then(|rows| rows.get(&key));
            let sites = sites.map_or(&[][..], Vec::as_slice);
            let place = is.and_then(|is| is.place.as_ref());
            let mut told = false;
            for (f, site, row) in &mut bound {
                let same = matches!(place, Some(Place::At(path, at))
                    if *path == f.path && *at == f.at || site.is_some_and(|s| covers(s, path, *at)));
                if same || sites.iter().any(|at| covers(at, &f.path, f.at)) {
                    row.evidence.extend(about.into_iter().flat_map(|a| a.evidence(&self.root)));
                    told = true;
                }
            }
            if !told {
                out.push(self.row(reader, (reason, detail), (is, about), sites, &near, index));
            }
        }
        out.extend(bound.into_iter().map(|(_, _, row)| row));
        out
    }

    fn row(
        &self,
        reader: Digest,
        (reason, detail): (&'static str, &Value),
        (is, about): (Option<&RowId>, Option<&About>),
        sites: &[&Site],
        near: &BTreeSet<Digest>,
        index: &Index<'_>,
    ) -> Row {
        let mut row = Row::new(Some(reader), Class::Proof, reason);
        row.message = detail.as_str().map_or(reason.into(), |more| format!("{reason}: {more}"));
        if let Some(about) = about {
            row.kind.clone_from(&about.kind);
            row.message.clone_from(&about.message);
            row.image.clone_from(&about.image);
            row.evidence = about.evidence(&self.root);
        }
        let ladders = &self.p.ladders.sites;
        row.subjects = sites
            .iter()
            .filter_map(|at| ladders.get(at))
            .flat_map(|l| &l.subjects)
            .copied()
            .collect();
        let mut place = match is.and_then(|is| is.place.as_ref()) {
            Some(Place::At(path, lo)) => Some((path.clone(), *lo)),
            _ => None,
        };
        if let Some(about) = about {
            // The entity of a declaration has no key here, so its place stands for it.
            let declared = about.declared.as_ref();
            row.declared = declared.map(|(path, lo)| self.at(path, *lo));
            row.used = about.used.as_ref().map(|(path, lo)| self.at(path, *lo));
            place = about.instead.clone().or(place);
        }
        let line = about.and_then(|about| about.line.as_ref());
        if let Some((path, lo)) = &place {
            row.at = Some(self.at(path, *lo));
            row.enclosing.extend(self.enclosing(path, *lo));
        } else if let Some(Place::Key(key)) = is.and_then(|is| is.place.as_ref()) {
            row.at = Some(line.map_or(At::Key(*key), |(path, line, column)| {
                At::Line(self.root.shown(path).to_vec(), *line, *column)
            }));
            row.enclosing.insert(self.unit_of(Some(reader), *key));
        }
        if let Some(about) = about
            && let Some(key) = about.key
        {
            let file = place.as_ref().map(|(path, _)| path).or(line.map(|(path, ..)| path));
            let key = self.unit_of(Some(reader), key);
            let files = &self.basis.request.1.ownership;
            // A namespace has more places than the one of its finding.
            let read_only = about.whole != Some(KeyKind::Namespace)
                && file.is_some_and(|path| !files.is_owned(path));
            let of = match (about.from, &place) {
                (Some(MadeOf::Text), Some((path, lo))) => {
                    self.p.survey.enclosing(path, *lo, self.owned)
                }
                (Some(MadeOf::Name), _) => row.subjects.clone(),
                _ => BTreeSet::new(),
            };
            let told = Told { name: about.name.clone(), kind: about.whole, read_only, of };
            row.told = Some((key, told));
            row.enclosing.insert(key);
        }
        if reason == issues::SPLIT {
            row.subjects.append(&mut row.enclosing);
        }
        // Not what is around the reader: that is of the plan, and the class is in
        // the id.
        let nothing = row.at.is_none() && row.subjects.is_empty() && row.enclosing.is_empty();
        if nothing || matches!(reason, "no_verdict" | "map_failed") {
            row.class = Class::Unattributed;
        }
        let refusal = self.m.verdict.emitted.get(&reader);
        if reason == "diagnostic" {
            row.error = about.map(|about| about.number);
            if !nothing {
                row.class = Class::Spelling;
            }
        } else if let Some(refusal) = refusal.filter(|_| reason == "unverified" && about.is_none())
        {
            self.compiled(&mut row, refusal, index.mains.get(&reader).copied());
        }
        // The first error alone has what is around its reader's errors.
        if row.error.is_none_or(|number| number == 0) {
            row.near.extend(near);
        }
        row
    }

    /// What a refusal of the compiled comparison says. Without a symbol and a
    /// file nothing in it is a cause: the words of a compiler are not read.
    fn compiled(&self, row: &mut Row, refusal: &Refusal, main: Option<&[u8]>) {
        row.class = Class::Proof;
        row.message = refusal.text();
        let file = refusal.unlisted.first().map(|path| At::File(self.root.shown(path).to_vec()));
        row.at = refusal.first.clone().map(At::Symbol).or(file);
        row.near.extend(&refusal.movers);
        let mut differs = Encoder::new();
        row.kind = match (&refusal.rejected, &row.at) {
            (None, Some(_)) => "compiled",
            (Some(_), _) => "compiled/image_rejected",
            (None, None) => "compiled/not_compared",
        }
        .into();
        if row.kind == "compiled" {
            differs.str(refusal.first.as_deref().unwrap_or_default());
            differs.count(refusal.nameless.len());
            for name in &refusal.nameless {
                differs.str(name);
            }
            for path in &refusal.unlisted {
                differs.bytes(self.root.shown(path));
            }
        } else {
            row.at = None;
            row.subjects.clear();
            // Not what was said: those are words, and they can change from run to run.
            differs.bytes(main.map_or(&[][..], |main| self.root.shown(main)));
            row.said = Some(refusal.rejected.as_ref().unwrap_or(&refusal.why).clone());
        }
        row.evidence = differs.into_bytes();
    }

    /// What a message calls an entity: never by its key.
    fn words_of(&self, key: &Digest, name: Option<String>) -> String {
        let name = name.or_else(|| self.name(key));
        in_words(self.is_apart(key), name.as_deref())
    }

    fn name(&self, key: &Digest) -> Option<String> {
        let resident = || self.table.resident(key).map(|(_, name)| name);
        if let Some(name) = self.table.label(key).or_else(resident) {
            return Some(name.into());
        }
        let found = self.m.found.iter().filter(|f| f.after == *key && !f.name.is_empty());
        found.map(|f| f.name.clone()).min().or_else(|| {
            // Entities of several files with one key have one name.
            let all = self.table.locals(key).map(|unit| self.table.label(&unit));
            let names: BTreeSet<_> = all.collect();
            names.first().copied().flatten().filter(|_| names.len() == 1).map(Into::into)
        })
    }

    /// What holds back the image and no reader's item has.
    fn others(&self, items: &[Item], unparsed: bool) -> Vec<Row> {
        let image = self.image.0;
        // A key that can be of several files is that of an item at the same place.
        let has = |key: Digest, at: Option<&At>| {
            let unit = self.unit_of(None, key);
            let all = self.candidates(key);
            let named = |i: &Item| {
                i.subjects.contains(&unit)
                    || i.enclosing.contains(&unit)
                    || at.is_some() && i.row.at.as_ref() == at && !all.is_disjoint(&i.subjects)
            };
            items.iter().any(named)
        };
        let at = |file: usize, lo: u64| {
            let path = image.files.get(file)?.path.clone();
            Some((self.at(&path, blame::before(image, &path, lo)), (path, lo)))
        };
        let mut out = Vec::new();
        for issue in &self.m.verdict.issues {
            // An unparsed reader sees no name. Its error is the cause.
            let unseen = issue.evidence.get("why").and_then(Value::as_str) == Some("unseen");
            let (place, key) = match &issue.source {
                Source::Made { key, .. } | Source::Unit(key) => (None, Some(*key)),
                Source::Spelling { file, lo, key, .. } => (at(*file, *lo), Some(*key)),
                Source::Pending { file, lo, .. } => (at(*file, *lo), None),
                Source::Missing => (None, issue.entity),
            };
            let shown = place.as_ref().map(|(at, _)| at);
            if unseen && unparsed || key.is_some_and(|key| has(key, shown)) {
                continue;
            }
            let class = match (&place, key) {
                (None, None) => Class::Unattributed,
                _ => Class::Proof,
            };
            let mut row = Row::new(None, class, issue.cause);
            row.message = issue_text(issue);
            row.subjects.extend(key.map(|key| self.unit_of(None, key)));
            (row.at, row.image) = place.unzip();
            out.push(row);
        }
        if items.is_empty() && out.is_empty() {
            let open = self.p.checked_slots.iter().filter(|(_, a)| **a != SiteAnswer::Confirmed);
            for (site, answer) in open {
                let (path, lo, ..) = coordinates(site);
                let mut row = Row::new(None, Class::Proof, "slot");
                row.message = format!("{answer:?}");
                row.at = Some(self.at(path, lo));
                row.subjects = self
                    .p
                    .ladders
                    .sites
                    .get(site)
                    .map_or_else(BTreeSet::new, |l| l.subjects.clone());
                out.push(row);
            }
        }
        if items.is_empty() && out.is_empty() {
            out.push(Row::new(None, Class::Unattributed, "not_publishable"));
        }
        out
    }

    /// Whether the plan or the image lists an entity, and on which side.
    fn listed(&self, key: &Digest) -> Option<&'static str> {
        let stays = || {
            let lines = self.plan.bindings.iter().filter(|b| b.entry.kind == PolicyKind::Stay);
            self.owned.contains(key) || lines.flat_map(|b| &b.units).any(|unit| unit == key)
        };
        if self.image.1.contains(key) {
            Some("moves")
        } else if self.table.resident(key).is_some() {
            Some("destination")
        } else {
            stays().then_some("stays")
        }
    }

    /// The side of an entity, and whether it is known to be owned. What no list
    /// has is on the side of what it is made from, if a record says so.
    fn side(&self, key: &Digest, told: Option<&Told>) -> (&'static str, bool) {
        if let Some(side) = self.listed(key) {
            return (side, true);
        }
        // The key is that of several units, and nothing tells which of them this is.
        if !self.candidates(*key).contains(key) {
            return ("unknown", false);
        }
        let files = &self.basis.request.1.ownership;
        if self.table.local(key).is_some_and(|(_, file)| !files.is_owned(file)) {
            return ("read_only", false);
        }
        let Some(told) = told else { return ("unknown", false) };
        if told.read_only {
            return ("read_only", false);
        }
        let of: BTreeSet<_> = told.of.iter().map(|key| self.listed(key)).collect();
        match of.into_iter().collect::<Vec<_>>()[..] {
            [Some(side)] => (side, true),
            _ => ("unknown", false),
        }
    }

    fn entity(&self, key: &Digest, role: &str, told: &BTreeMap<Digest, Told>) -> Value {
        let resident = self.table.resident(key);
        let told = told.get(key);
        let kind = self.table.kind(key).or(resident.map(|(kind, _)| kind));
        let kind = kind.or(told.and_then(|told| told.kind));
        let (side, owned) = self.side(key, told);
        let own = || told.map(|told| told.name.clone()).filter(|name| !name.is_empty());
        // The key of the plan for an entity that is local to a file has the whole
        // path in it. That of verify is without it.
        let local = self.table.local(key);
        let name = self.name(key).or_else(own);
        let apart = self.is_apart(key);
        let key = local.map_or(key, |(raw, _)| raw);
        let mut fields = vec![
            ("name", or_null(name.as_deref())),
            ("kind", or_null(kind.map(KeyKind::name))),
            ("key", Value::Str(key.to_string())),
            ("role", Value::Str(role.into())),
            ("side", Value::Str(side.into())),
            // No record says that an entity is not owned.
            ("owned", if owned { Value::Bool(true) } else { Value::Null }),
        ];
        fields.extend(local.map(|(_, file)| ("local_to", text(file))));
        fields.extend(apart.then_some(("local_to", Value::Null)));
        json_obj(fields)
    }

    fn item(
        &self,
        item: &Item,
        name: &dyn Fn(&Digest) -> String,
        told: &BTreeMap<Digest, Told>,
        texts: &mut Texts<'_>,
    ) -> Value {
        let at = place(item.row.at.as_ref(), item.row.image.as_ref(), &self.root, texts);
        let declared = item.row.declared.as_ref();
        let declared = declared.map(|at| place(Some(at), None, &self.root, texts));
        let mut named: Vec<_> = item.readers.iter().map(|id| (name(id), *id)).collect();
        named.sort();
        named.truncate(NAMED);
        let witness = item.witness.as_ref().map(name);
        let first = named.iter().map(|(main, _)| Value::Str(main.clone())).collect();
        let mut readers = vec![
            ("count", json_u64(item.readers.len() as u64)),
            ("first", Value::Array(first)),
            ("witness", or_null(witness.as_deref())),
        ];
        let bucket = !item.said.is_empty();
        if bucket {
            let more = item.witness.filter(|id| named.iter().all(|(_, other)| other != id));
            named.extend(more.map(|id| (name(&id), id)));
            let said = named.into_iter().map(|(main, id)| {
                let line = item.said.get(&id).map(String::as_str);
                json_obj(vec![("reader", Value::Str(main)), ("first_error", or_null(line))])
            });
            readers.push(("named", Value::Array(said.collect())));
        }
        let in_order = |keys: &BTreeSet<Digest>, role: &'static str| {
            let mut keys: Vec<_> = keys.iter().copied().collect();
            keys.sort_by_cached_key(|key| self.without_root(key));
            keys.into_iter().map(move |key| (key, role))
        };
        let around = in_order(&item.enclosing, "enclosing").chain(in_order(&item.near, "near"));
        let listed = in_order(&item.subjects, "subject");
        let entities =
            listed.chain(around.take(AROUND)).map(|(key, role)| self.entity(&key, role, told));
        let omitted = (item.enclosing.len() + item.near.len()).saturating_sub(AROUND);
        let mut evidence = Encoder::new();
        for row in &item.evidence {
            evidence.bytes(row);
        }
        if bucket {
            // Two commands can have one main file.
            evidence.count(item.readers.len());
        }
        let evidence = tagged_digest("slip.control.evidence.v1", evidence.as_bytes());
        let symbol = match &item.row.at {
            Some(At::Symbol(name)) => Some(name.as_str()),
            _ => None,
        };
        let mut fields = vec![
            ("id", Value::Str(item.id.clone())),
            ("class", Value::Str(item.row.class.name().into())),
            ("kind", Value::Str(item.row.kind.clone())),
            ("label", Value::Str(item.row.class.label().into())),
            ("state", Value::Str("open".into())),
            ("order", json_u64(if item.after.is_some() { 2 } else { 1 })),
        ];
        fields.extend(item.after.clone().map(|id| ("after", Value::Str(id))));
        fields.extend([
            ("blocks", Value::Str(if item.not_parsed { "not_parsed" } else { "refused" }.into())),
            ("readers", json_obj(readers)),
            ("place", at),
        ]);
        fields.extend(declared.map(|at| ("declaration", at)));
        if !item.uses.is_empty() {
            let first = item.uses.iter().take(NAMED);
            let first = first.map(|at| place(Some(at), None, &self.root, texts)).collect();
            fields.push(("uses", json_u64(item.uses.len() as u64)));
            fields.push(("used_at", Value::Array(first)));
        }
        fields.push(("symbol", or_null(symbol)));
        fields.push(if bucket {
            ("causes", Value::Str(NOT_APART.into()))
        } else {
            ("message", Value::Str(item.row.message.clone()))
        });
        fields.extend([
            ("entities", Value::Array(entities.collect())),
            ("entities_omitted", json_u64(omitted as u64)),
            ("evidence", Value::Str(evidence.to_string())),
            ("resolutions", Value::Array(Vec::new())),
        ]);
        json_obj(fields)
    }

    fn header(&self, refused: &BTreeSet<Digest>, items: &[Item]) -> Vec<(&'static str, Value)> {
        let count = |n: usize| json_u64(n as u64);
        let has = |id: &Digest, class: Option<Class>| {
            let mine = |i: &Item| {
                i.readers.contains(id) && class.map_or(i.not_parsed, |class| i.row.class == class)
            };
            items.iter().any(mine)
        };
        let unparsed = refused.iter().filter(|id| has(id, None)).count();
        let silent =
            |id: &&Digest| !has(id, None) && self.m.rows.of(**id).all(|row| row.1 == "no_verdict");
        let silent = refused.iter().filter(silent).count();
        let total = self.basis.selected.len();
        let readers = json_obj(vec![
            ("total", count(total)),
            ("accepted", count(total.saturating_sub(refused.len()))),
            ("not_parsed", count(unparsed)),
            ("refused", count(refused.len() - unparsed - silent)),
            ("no_verdict", count(silent)),
        ]);
        let classes = [Class::Spelling, Class::Binding, Class::Proof, Class::Unattributed];
        let of = |class| items.iter().filter(|i| i.row.class == class).count();
        let labels = |label| items.iter().filter(|i| i.row.class.label() == label).count();
        let mut fields = vec![
            ("version", json_u64(1)),
            ("owned", count(self.owned.len())),
            ("proposed", count(self.proposed.len())),
            ("declared_stays", count(Share::of(self.plan).declared)),
            ("readers", readers),
            ("classes", json_obj(classes.map(|c| (c.name(), count(of(c)))).to_vec())),
            ("conflict", count(labels("conflict"))),
            ("gap", count(labels("gap"))),
        ];
        fields.extend(self.decided.counts().map(|(name, n)| (name, count(n))));
        fields
    }

    fn list(&self) -> Value {
        let tracks = self.basis.tracks.iter();
        let mains: BTreeMap<_, _> = tracks
            .map(|t| (t.observer, String::from_utf8_lossy(&t.main_path).into_owned()))
            .collect();
        let name = |id: &Digest| mains.get(id).cloned().unwrap_or_else(|| id.to_string());
        let verdict = &self.m.verdict;
        let mut refused = self.refused.clone();
        refused.extend(verdict.missing.iter().chain(&verdict.no_pre_image));
        refused.extend(verdict.unaccepted.iter().chain(self.m.unread.keys()));
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        let mut rows: Vec<_> = refused.iter().flat_map(|id| self.rows(*id, &index)).collect();
        add_silent(&mut rows, &refused, &|id| self.m.unread.contains_key(id));
        let told = all_told(&rows);
        let locals = |rows: &mut [Row]| rows.iter_mut().for_each(|row| self.name_locals(row));
        locals(&mut rows);
        let mut items = group(rows.clone(), &name);
        let mut others = self.others(&items, items.iter().any(|item| item.not_parsed));
        locals(&mut others);
        if !others.is_empty() {
            rows.extend(others);
            items = group(rows, &name);
        }
        let mut texts = Texts { basis: self.basis, image: self.image.0, read: BTreeMap::new() };
        let mut fields = self.header(&refused, &items);
        let items = items.iter().map(|item| self.item(item, &name, &told, &mut texts)).collect();
        fields.push(("items", Value::Array(items)));
        json_obj(fields)
    }

    /// The key of an entity that is local to a file has the whole path in it. This is
    /// the key with the path in the root.
    fn without_root(&self, key: &Digest) -> Digest {
        let local = self.table.local(key);
        local.map_or(*key, |(raw, file)| local_unit_key(raw, self.root.shown(file)))
    }

    fn name_locals(&self, row: &mut Row) {
        row.local = row.subjects.iter().map(|key| (*key, self.without_root(key))).collect();
    }

    /// Write the list, if the run keeps its rounds, and say where it is.
    pub fn write(&self) -> Result<Option<Value>> {
        let Some(dir) = &self.basis.args.rounds_dir else { return Ok(None) };
        let list = self.list();
        let path = dir.join(JSON);
        let json = slip_model::json::write_pretty(&list)
            .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
        crate::migrate_run::write_file_atomic(&dir.join(TEXT), words(&list).as_bytes())?;
        crate::migrate_run::write_file_atomic(&path, json.as_bytes())?;
        let items = list.get("items").and_then(Value::as_array).map_or(0, <[Value]>::len);
        Ok(Some(json_obj(vec![
            ("file", Value::Str(path.display().to_string())),
            ("items", json_u64(items as u64)),
        ])))
    }
}

/// What the rows say of each entity. Where they differ, the less is said.
fn all_told(rows: &[Row]) -> BTreeMap<Digest, Told> {
    let mut all = BTreeMap::<Digest, Told>::new();
    for (key, told) in rows.iter().filter_map(|row| row.told.as_ref()) {
        let seen = all.entry(*key).or_insert_with(|| told.clone());
        seen.read_only &= told.read_only;
        seen.of.extend(&told.of);
        seen.kind = seen.kind.or(told.kind);
        if seen.name.is_empty() || !told.name.is_empty() && told.name < seen.name {
            seen.name.clone_from(&told.name);
        }
    }
    all
}

/// An entity in words, also where no record has its name.
fn in_words(local: bool, name: Option<&str>) -> String {
    match (local, name) {
        (false, Some(name)) => name.into(),
        (true, Some(name)) => format!("a file-local entity {name}"),
        (true, None) => "a file-local entity".into(),
        (false, None) => "an entity without a name".into(),
    }
}

fn issue_text(issue: &Issue) -> String {
    match issue.evidence.get("why").and_then(Value::as_str) {
        Some(why) => format!("{}: {why}", issue.cause),
        None => issue.cause.into(),
    }
}

/// The list in words: the header, then each item in at most [`LINES`] lines.
fn words(list: &Value) -> String {
    let word = |v: &Value, key: &str| match v.get(key) {
        Some(Value::Str(text)) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(other) => other.as_u64().map_or_else(|| "?".into(), |n| n.to_string()),
        None => "?".into(),
    };
    let none = Value::Null;
    let of = |v: &Value, key: &str| v.get(key).cloned().unwrap_or(Value::Null);
    let place =
        |at: &Value| format!("{}:{}:{}", word(at, "file"), word(at, "line"), word(at, "column"));
    let mut out = String::new();
    let readers = of(list, "readers");
    let counts = |of: &[(String, Value)]| {
        let named = of.iter().filter_map(|(name, n)| Some(format!("{} {name}", n.as_u64()?)));
        named.collect::<Vec<_>>().join(", ")
    };
    let fields = |v: &Value| match v {
        Value::Object(fields) => fields.clone(),
        _ => Vec::new(),
    };
    let classes = fields(&of(list, "classes"));
    let mut decided = fields(list);
    decided.retain(|(name, _)| name.starts_with("decided_by_") || name == "not_decided");
    let _ = writeln!(
        out,
        "{} owned, {} proposed, {} declared to stay\n{} reader(s): {} accepted, {} not parsed, {} refused, {} without a verdict\n{} conflict(s), {} gap(s)\n{}\n{}",
        word(list, "owned"),
        word(list, "proposed"),
        word(list, "declared_stays"),
        word(&readers, "total"),
        word(&readers, "accepted"),
        word(&readers, "not_parsed"),
        word(&readers, "refused"),
        word(&readers, "no_verdict"),
        word(list, "conflict"),
        word(list, "gap"),
        counts(&classes),
        counts(&decided),
    );
    for item in list.get("items").and_then(Value::as_array).unwrap_or_default() {
        let mut lines = vec![format!(
            "{} {} {} ({})",
            word(item, "id"),
            word(item, "label"),
            word(item, "class"),
            word(item, "kind")
        )];
        let readers = of(item, "readers");
        let blocks = word(item, "blocks");
        let count = word(&readers, "count");
        lines.push(match readers.get("witness") {
            Some(Value::Str(main)) => format!("{blocks}: {count} reader(s), as {main}"),
            _ => format!("{blocks}: the image, no reader"),
        });
        if item.get("after").is_some() {
            lines.push(format!("after {}", word(item, "after")));
        }
        let at = item.get("place").unwrap_or(&none);
        if at.get("file").is_some() {
            lines.push(format!("at {}", place(at)));
        }
        if let Some(image) = at.get("image") {
            lines.push(format!("in the image {}", place(image)));
        }
        if let Some(at) = item.get("declaration") {
            lines.push(format!("declared at {}", place(at)));
        }
        if let Some(count) = item.get("uses").and_then(Value::as_u64) {
            let first = item.get("used_at").and_then(Value::as_array).unwrap_or_default();
            let first: Vec<_> = first.iter().map(place).collect();
            let places = if count == 1 { "place" } else { "places" };
            lines.push(format!("used at {count} {places}: {}", first.join(", ")));
        }
        if item.get("causes").is_some() {
            lines.push(format!("causes {}", word(item, "causes")));
            let named = readers.get("named").and_then(Value::as_array).unwrap_or_default();
            let said = named.iter().map(|r| (word(r, "reader"), word(r, "first_error")));
            lines.extend(said.map(|(main, said)| format!("{main}: {said}")));
        } else {
            lines.push(word(item, "message"));
        }
        let entities = item.get("entities").and_then(Value::as_array).unwrap_or_default();
        let omitted = item.get("entities_omitted").and_then(Value::as_u64).unwrap_or_default();
        let room = LINES - lines.len();
        let all = entities.len() <= room && omitted == 0;
        let shown = if all { entities.len() } else { entities.len().min(room - 1) };
        for entity in &entities[..shown] {
            let name = entity.get("name").and_then(Value::as_str).map(|_| word(entity, "name"));
            let name = in_words(entity.get("local_to") == Some(&Value::Null), name.as_deref());
            lines.push(format!("{} {name}: {}", word(entity, "role"), word(entity, "side")));
        }
        if !all {
            lines.push(format!("and {} more", (entities.len() - shown) as u64 + omitted));
        }
        let _ = writeln!(out, "\n{}", lines.join("\n  "));
    }
    out
}

/// A list of an earlier run is not one of this run.
pub(in super::super::super) fn clear(dir: &Path) -> Result<()> {
    for name in [JSON, TEXT] {
        let path = dir.join(name);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(Failure::Input(format!("{}: {e}", path.display())));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The line that ends the output of a run with a list.
pub(in super::super::super) fn line(out: &mut dyn Write, ladders: &Value) {
    let Some(list) = ladders.get("judged_control").and_then(|control| control.get(FIELD)) else {
        return;
    };
    let items = list.get("items").and_then(Value::as_u64).unwrap_or_default();
    let file = list.get("file").and_then(Value::as_str).unwrap_or_default();
    let _ = writeln!(out, "{items} cause(s) in {file}");
}

#[cfg(test)]
mod tests;
