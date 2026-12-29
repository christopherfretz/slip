//! WP-945. The causes for which a judged run published nothing, for the one who
//! chooses the next step (`spec/landed/migrate/WP-945.md`). The readers that one
//! cause refused are one item. It is made of what the judge recorded: no message
//! is read, and nothing here changes a verdict or what is published.
use super::holds::{Place, RowId, original};
use super::*;
use crate::migrate_run::issues::{self, Issue, Source};
use crate::migrate_run::one_pass::Share;
use crate::migrate_run::second::Decided;
use crate::verify_diagnostics::Diagnostic;
use slip_model::hash::tagged_digest;
use slip_model::verdict::{Finding, FindingKind};
use slip_model::wire::Encoder;
use slip_reduce::ladder::Piece;
use slip_verify::run::Report;
use slip_verify::spelling::Outcome;
use std::cmp::Reverse;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

mod resolutions;
use resolutions::{Cause, Names, Resolution, Rules, Side};

/// The field of the control's report that names the list.
pub(super) const FIELD: &str = "conflicts";
const JSON: &str = "conflicts.json";
const TEXT: &str = "conflicts.txt";
/// How many readers of an item are named, and how many of the entities that are
/// only around it.
const NAMED: usize = 5;
const AROUND: usize = 12;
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
    key: Option<Digest>,
    /// Its places before the edits and the units that differ.
    evidence: Vec<u8>,
    /// Both images have the same open cause and the same digest here, so nothing
    /// differs and nothing is certified.
    equal: bool,
}

impl About {
    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn error(number: usize, d: &Diagnostic, image: &Overlay) -> Self {
        let mut row = Encoder::new();
        row.str(&d.id).count(d.sites.len());
        for site in &d.sites {
            let buffer = Content { size: site.file.size, content: site.file.content };
            row.u8(site.kind as u8).bytes(&site.file.path);
            for offset in [site.lo, site.hi] {
                let at = original(image, &site.file.path, buffer, offset.into());
                row.bool(at.is_some()).uv(at.unwrap_or_default());
            }
        }
        // The same choice as `Place::of_error`.
        let first = |kind| d.sites.iter().find(|s| s.kind == kind);
        let at = first(crate::verify_diagnostics::Kind::Subject)
            .or_else(|| first(crate::verify_diagnostics::Kind::Caret));
        Self {
            number,
            kind: if d.id.is_empty() { "error".into() } else { d.id.clone() },
            message: d.message.clone(),
            image: at.map(|s| (s.file.path.clone(), s.lo.into())),
            evidence: row.into_bytes(),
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
        let open = matches!(f.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate);
        let same = marks.is_some_and(|m| !m.pre.what.is_empty() && m.pre.what == m.post.what);
        if let Some((mark, at)) = source {
            let at = original(image, &mark.file, at.buffer, at.offset);
            row.bytes(&mark.file).uv(at.unwrap_or_default());
        }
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
            evidence: row.into_bytes(),
            equal: open && same && f.pre == f.post,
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

/// Where a cause is, before the edits.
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
    /// The two entities that compete for the name, where a record names both.
    rivals: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    /// The entity whose text is at the place.
    here: Option<Digest>,
    evidence: Vec<u8>,
    /// Its number among the errors of a reader that did not parse.
    error: Option<usize>,
    /// [`About::equal`].
    equal: bool,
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
            rivals: BTreeSet::new(),
            enclosing: BTreeSet::new(),
            near: BTreeSet::new(),
            here: None,
            evidence: Vec::new(),
            error: None,
            equal: false,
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
        row.count(self.subjects.len());
        for key in &self.subjects {
            row.digest(key);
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
    rivals: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    evidence: BTreeSet<Vec<u8>>,
    /// Every row is only not certified.
    equal: bool,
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
                rivals: BTreeSet::new(),
                enclosing: BTreeSet::new(),
                near: BTreeSet::new(),
                evidence: BTreeSet::new(),
                equal: rows.iter().all(|row| row.equal),
                id,
            };
            for row in rows {
                item.subjects.extend(row.subjects);
                item.rivals.extend(row.rivals);
                item.enclosing.extend(row.enclosing);
                item.near.extend(row.near);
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
    /// The entities that a finding places in an owned file.
    here: BTreeSet<Digest>,
}

impl Texts<'_> {
    /// None if the file cannot be read.
    fn of(&mut self, path: &[u8], image: bool) -> Option<&[u8]> {
        let (basis, overlay) = (self.basis, self.image);
        let text = self.read.entry((path.to_vec(), image)).or_insert_with(|| {
            let changed = overlay.find(path).filter(|_| image).map(|i| &overlay.files[i]);
            if let Some(file) = changed {
                return basis.store.read_blob(&file.post.content).ok().flatten();
            }
            let disk = &DiskFiles as &dyn slip_apply::Files;
            basis.pass.map_or(disk, |p| p).read(path).ok()
        });
        text.as_deref()
    }

    /// The text that a rung writes at a site. None if a file cannot be read.
    fn spelling(&mut self, at: &Site, rung: &Rung) -> Option<String> {
        let mut out = Vec::new();
        let mut copy = |path: &[u8], lo: u64, hi: u64| {
            let range = usize::try_from(lo).ok()?..usize::try_from(hi).ok()?;
            Some(self.of(path, false)?.get(range)?.to_vec())
        };
        match rung {
            Rung::Base => {
                let (path, lo, hi, _) = coordinates(at);
                out = copy(path, lo, hi)?;
            }
            Rung::Write { pieces, .. } => {
                for piece in pieces {
                    match piece {
                        Piece::Copy(range) => out.extend(copy(&range.path, range.lo, range.hi)?),
                        Piece::Literal(text)
                        | Piece::Spelled { text, .. }
                        | Piece::Identifier { text, .. }
                        | Piece::Dependent { text, .. } => out.extend(text),
                    }
                }
            }
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    /// Line and column of an offset, from 1. None if the file cannot be read.
    fn line(&mut self, path: &[u8], offset: u64, image: bool) -> Option<(u64, u64)> {
        let text = self.of(path, image)?;
        let before = text.get(..usize::try_from(offset).ok()?)?;
        let start = before.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let line = before.split(|b| *b == b'\n').count();
        Some((line as u64, (before.len() - start) as u64 + 1))
    }
}

/// What the judge recorded, by reader.
#[derive(Default)]
struct Index<'a> {
    /// The ladder sites that each row names.
    sites: BTreeMap<Digest, BTreeMap<Digest, Vec<&'a Site>>>,
    /// The entities around what rejects the reader.
    near: BTreeMap<Digest, BTreeSet<Digest>>,
    found: BTreeMap<Digest, Vec<&'a Found>>,
    /// The ladder site of each name in `found`, by its place before the edits.
    names: BTreeMap<(&'a [u8], u64), &'a Site>,
}

impl<'a> Index<'a> {
    fn new(m: &'a Measured, ladders: &'a Ladders) -> Self {
        let mut out = Self::default();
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

/// The spellings that the search judged at each place where one was refuted, in
/// that order, with the kinds of the rows that name the place.
pub(super) type Tried = BTreeMap<Site, Vec<(Rung, BTreeSet<String>)>>;

/// Take what one judged image refutes.
pub(super) fn refuted(tried: &mut Tried, m: &Measured) {
    let sites: BTreeSet<_> = m.failures.iter().chain(m.requests.keys()).collect();
    if sites.is_empty() {
        return;
    }
    let found: BTreeSet<_> = m.found.iter().map(|f| (&f.path[..], f.at)).collect();
    for at in sites {
        let Some(ladder) = m.frame.ladders.sites.get(at) else { continue };
        let mut kinds = BTreeSet::new();
        for (reader, asked) in m.requests.get(at).into_iter().flatten() {
            for row in asked {
                kinds.extend(m.rows.kind(*reader, *row).map(ToOwned::to_owned));
            }
        }
        let (path, lo, hi, _) = coordinates(at);
        if found.range((path, lo)..=(path, hi)).any(|(_, offset)| covers(at, path, *offset)) {
            kinds.insert("denotes_other".into());
        }
        if kinds.is_empty() {
            kinds.insert("not_confirmed".into());
        }
        let rungs = tried.entry(at.clone()).or_default();
        match rungs.iter_mut().find(|(rung, _)| rung == ladder.chosen()) {
            Some((_, all)) => all.append(&mut kinds),
            None => rungs.push((ladder.chosen().clone(), kinds)),
        }
    }
}

/// The image that was not published, and what it was judged by.
pub(super) struct Judged<'a> {
    pub m: &'a Measured,
    pub tried: &'a Tried,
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
}

fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}

fn or_null(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| Value::Str(text.into()))
}

/// The place of a row, and the one in the image if it differs.
fn place(row: &Row, texts: &mut Texts<'_>) -> Value {
    let line = |at: Option<(u64, u64)>| {
        let number = |n: Option<u64>| n.map_or(Value::Null, json_u64);
        [("line", number(at.map(|at| at.0))), ("column", number(at.map(|at| at.1)))]
    };
    let (path, at) = match &row.at {
        Some(At::Offset(path, lo)) => (path, texts.line(path, *lo, false)),
        Some(At::Line(path, line, column)) => (path, Some((*line, *column))),
        Some(At::File(path)) => (path, None),
        _ => return Value::Null,
    };
    let mut fields = vec![("file", text(path))];
    fields.extend(line(at));
    if let Some((file, lo)) = &row.image {
        let there = texts.line(file, *lo, true);
        if file != path || there != at {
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
    fn unit(&self, key: Digest) -> Digest {
        self.p.survey.unit(key).unwrap_or(key)
    }

    fn enclosing(&self, path: &[u8], at: u64) -> BTreeSet<Digest> {
        self.p.survey.enclosing(path, at, self.image.1)
    }

    /// Whether the records show that a name was bound to another entity of the
    /// same name: one of the two does not move, and the name that verify looked
    /// up is that of `before`.
    fn collides(&self, found: &Found) -> bool {
        let [before, after] = [found.before, found.after].map(|key| self.unit(key));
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
                row.at = Some(At::Offset(f.path.clone(), lo));
                row.image = Some((f.path.clone(), f.image));
                let label = self.table.label(&f.before);
                let before = label.map_or_else(|| f.before.to_string(), ToOwned::to_owned);
                row.message = format!("the name of {before} is bound to {}", self.found_name(f));
                row.subjects = BTreeSet::from([self.unit(f.before), f.after]);
                row.rivals = BTreeSet::from([f.before, f.after]);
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
                    row.evidence.extend(about.into_iter().flat_map(|about| &about.evidence));
                    told = true;
                }
            }
            if !told {
                out.push(self.row(reader, reason, detail, (is, about), sites, &near));
            }
        }
        out.extend(bound.into_iter().map(|(_, _, row)| row));
        out
    }

    fn row(
        &self,
        reader: Digest,
        reason: &'static str,
        detail: &Value,
        (is, about): (Option<&RowId>, Option<&About>),
        sites: &[&Site],
        near: &BTreeSet<Digest>,
    ) -> Row {
        let mut row = Row::new(Some(reader), Class::Proof, reason);
        row.message = detail.as_str().map_or(reason.into(), |more| format!("{reason}: {more}"));
        if let Some(about) = about {
            row.kind.clone_from(&about.kind);
            row.message.clone_from(&about.message);
            row.image.clone_from(&about.image);
            row.evidence.clone_from(&about.evidence);
            row.equal = about.equal;
        }
        let ladders = &self.p.ladders.sites;
        row.subjects = sites
            .iter()
            .filter_map(|at| ladders.get(at))
            .flat_map(|l| &l.subjects)
            .copied()
            .collect();
        row.at = match is.and_then(|is| is.place.as_ref()) {
            Some(Place::At(path, lo)) => Some(At::Offset(path.clone(), *lo)),
            Some(Place::Key(key)) => {
                row.enclosing.insert(self.unit(*key));
                let line = about.and_then(|about| about.line.clone());
                Some(
                    line.map_or(At::Key(*key), |(path, line, column)| At::Line(path, line, column)),
                )
            }
            None => None,
        };
        if let Some(At::Offset(path, lo)) = &row.at {
            row.enclosing.extend(self.enclosing(path, *lo));
        }
        if let Some(key) = about.and_then(|about| about.key) {
            row.here = Some(self.unit(key));
            row.enclosing.extend(row.here);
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
            row.class = Class::Proof;
            row.kind = "compiled".into();
            row.message = refusal.text();
            let file = refusal.unlisted.first().cloned().map(At::File);
            row.at = refusal.first.clone().map(At::Symbol).or(file);
            row.near.extend(&refusal.movers);
            let mut differs = Encoder::new();
            differs.str(refusal.first.as_deref().unwrap_or_default());
            differs.count(refusal.nameless.len());
            for name in &refusal.nameless {
                differs.str(name);
            }
            for path in &refusal.unlisted {
                differs.bytes(path);
            }
            row.evidence = differs.into_bytes();
        }
        // The first error alone has what is around its reader's errors.
        if row.error.is_none_or(|number| number == 0) {
            row.near.extend(near);
        }
        row
    }

    fn found_name(&self, f: &Found) -> String {
        if f.name.is_empty() { self.name(&f.after).unwrap_or_default() } else { f.name.clone() }
    }

    fn name(&self, key: &Digest) -> Option<String> {
        let resident = || self.table.resident(key).map(|(_, name)| name);
        if let Some(name) = self.table.label(key).or_else(resident) {
            return Some(name.into());
        }
        let found = self.m.found.iter().filter(|f| f.after == *key && !f.name.is_empty());
        found.map(|f| f.name.clone()).min()
    }

    /// What holds back the image and no reader's item has.
    fn others(&self, items: &[Item], unparsed: bool) -> Vec<Row> {
        let image = self.image.0;
        let has = |key: &Digest| {
            let key = self.unit(*key);
            let named = |i: &Item| i.subjects.contains(&key) || i.enclosing.contains(&key);
            items.iter().any(named)
        };
        let at = |file: usize, lo: u64| {
            let path = image.files.get(file)?.path.clone();
            Some((At::Offset(path.clone(), blame::before(image, &path, lo)), (path, lo)))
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
            if unseen && unparsed || key.as_ref().is_some_and(has) {
                continue;
            }
            let class = match (&place, key) {
                (None, None) => Class::Unattributed,
                _ => Class::Proof,
            };
            let mut row = Row::new(None, class, issue.cause);
            row.message = issue_text(issue);
            row.subjects.extend(key.map(|key| self.unit(key)));
            (row.at, row.image) = place.unzip();
            out.push(row);
        }
        if items.is_empty() && out.is_empty() {
            let open = self.p.checked_slots.iter().filter(|(_, a)| **a != SiteAnswer::Confirmed);
            for (site, answer) in open {
                let (path, lo, ..) = coordinates(site);
                let mut row = Row::new(None, Class::Proof, "slot");
                row.message = format!("{answer:?}");
                row.at = Some(At::Offset(path.to_vec(), lo));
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

    fn kind(&self, key: &Digest) -> Option<slip_model::keys::KeyKind> {
        self.table.kind(key).or_else(|| self.table.resident(key).map(|(kind, _)| kind))
    }

    /// `here` are the entities that a finding places in an owned file.
    fn is_owned(&self, key: &Digest, here: &BTreeSet<Digest>) -> bool {
        let listed = self.image.1.contains(key) || self.owned.contains(key);
        listed || here.contains(key) || self.table.resident(key).is_some()
    }

    /// The entities that the resolutions of an item are about: its subjects, and
    /// where none of them moves, the movers around the place too.
    fn sides(&self, item: &Item, names: &Names, here: &BTreeSet<Digest>) -> Vec<Side> {
        let moves = |key: &&Digest| self.image.1.contains(key);
        let around = item.enclosing.iter().filter(moves);
        let around = around.filter(|_| !item.subjects.iter().any(|key| moves(&key)));
        let side = |key: &Digest| {
            let own = self.table.names.get(key).map(|(_, name)| resolutions::path_of(name));
            let label = self.name(key);
            let resident = || names.resident(key, label.as_deref()?);
            Side {
                key: *key,
                path: own.unwrap_or_else(resident),
                kind: self.kind(key),
                moves: moves(&key),
                rival: item.rivals.contains(key),
                owned: self.is_owned(key, here),
                label,
            }
        };
        item.subjects.iter().chain(around).map(side).collect()
    }

    /// The spellings that the search judged at the place of an item.
    fn tried(&self, item: &Item, texts: &mut Texts<'_>) -> Vec<(String, Vec<String>)> {
        let Some(At::Offset(path, lo)) = &item.row.at else { return Vec::new() };
        let mut out = Vec::new();
        for (at, rungs) in self.tried.iter().filter(|(at, _)| covers(at, path, *lo)) {
            for (rung, kinds) in rungs {
                let text = texts.spelling(at, rung).unwrap_or_else(|| "?".into());
                out.push((text, kinds.iter().cloned().collect()));
            }
        }
        out
    }

    fn entity(&self, key: &Digest, role: &str, here: &BTreeSet<Digest>) -> Value {
        let resident = self.table.resident(key);
        let kind = self.kind(key);
        let moves = self.image.1.contains(key);
        let owned = self.is_owned(key, here);
        let side = if moves {
            "moves"
        } else if resident.is_some() {
            "destination"
        } else if owned {
            "stays"
        } else {
            "read_only"
        };
        json_obj(vec![
            ("name", or_null(self.name(key).as_deref())),
            ("kind", or_null(kind.map(slip_model::keys::KeyKind::name))),
            ("key", Value::Str(key.to_string())),
            ("role", Value::Str(role.into())),
            ("side", Value::Str(side.into())),
            // No record says that an entity is not owned.
            ("owned", if owned { Value::Bool(true) } else { Value::Null }),
        ])
    }

    /// The item, and what can be done about it.
    fn item(
        &self,
        item: &Item,
        name: &dyn Fn(&Digest) -> String,
        texts: &mut Texts<'_>,
        rules: &Rules<'_>,
    ) -> (Value, Vec<Resolution>) {
        let place = place(&item.row, texts);
        let mut named: Vec<_> = item.readers.iter().map(name).collect();
        named.sort();
        named.truncate(NAMED);
        let witness = item.witness.as_ref().map(name);
        let readers = json_obj(vec![
            ("count", json_u64(item.readers.len() as u64)),
            ("first", Value::Array(named.into_iter().map(Value::Str).collect())),
            ("witness", or_null(witness.as_deref())),
        ]);
        let around = item.enclosing.iter().map(|key| (key, "enclosing"));
        let around = around.chain(item.near.iter().map(|key| (key, "near")));
        let listed = item.subjects.iter().map(|key| (key, "subject"));
        let entities = listed
            .chain(around.take(AROUND))
            .map(|(key, role)| self.entity(key, role, &texts.here))
            .collect();
        let omitted = (item.enclosing.len() + item.near.len()).saturating_sub(AROUND);
        let mut evidence = Encoder::new();
        for row in &item.evidence {
            evidence.bytes(row);
        }
        let evidence = tagged_digest("slip.control.evidence.v1", evidence.as_bytes()).to_string();
        let tried = self.tried(item, texts);
        let class = item.row.class.name();
        let resolutions = rules.of(&Cause {
            id: &item.id,
            class,
            sides: self.sides(item, rules.names, &texts.here),
            evidence: &evidence,
            equal: item.equal,
        });
        let symbol = match &item.row.at {
            Some(At::Symbol(name)) => Some(name.as_str()),
            _ => None,
        };
        let mut fields = vec![
            ("id", Value::Str(item.id.clone())),
            ("class", Value::Str(class.into())),
            ("kind", Value::Str(item.row.kind.clone())),
            ("label", Value::Str(item.row.class.label().into())),
            ("state", Value::Str("open".into())),
            ("order", json_u64(if item.after.is_some() { 2 } else { 1 })),
        ];
        fields.extend(item.after.clone().map(|id| ("after", Value::Str(id))));
        let report = resolutions::to_file(class).then(|| {
            let at = item.row.at.is_some().then_some(&place);
            report(item, at, witness.as_deref(), &tried)
        });
        let tried = tried.into_iter().map(|(text, kinds)| {
            let kinds = kinds.into_iter().map(Value::Str).collect();
            json_obj(vec![("spelling", Value::Str(text)), ("refuted_by", Value::Array(kinds))])
        });
        let tried = tried.collect();
        fields.extend([
            ("blocks", Value::Str(if item.not_parsed { "not_parsed" } else { "refused" }.into())),
            ("readers", readers),
            ("place", place),
            ("symbol", or_null(symbol)),
            ("message", Value::Str(item.row.message.clone())),
            ("entities", Value::Array(entities)),
            ("entities_omitted", json_u64(omitted as u64)),
            ("evidence", Value::Str(evidence)),
            ("tried", Value::Array(tried)),
            ("resolutions", Value::Array(resolutions.iter().map(Resolution::json).collect())),
        ]);
        fields.extend(report.map(|text| ("report", Value::Str(text))));
        (json_obj(fields), resolutions)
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

    /// The list, and the lines that it proposes for the steps file, of which
    /// `given` has some already.
    fn list(&self, given: &str) -> Result<(Value, String)> {
        let tracks = self.basis.tracks.iter();
        let mains: BTreeMap<_, _> = tracks
            .map(|t| (t.observer, String::from_utf8_lossy(&t.main_path).into_owned()))
            .collect();
        let name = |id: &Digest| mains.get(id).cloned().unwrap_or_else(|| id.to_string());
        let verdict = &self.m.verdict;
        let mut refused = self.refused.clone();
        refused.extend(verdict.missing.iter().chain(&verdict.no_pre_image));
        refused.extend(verdict.unaccepted.iter().chain(self.m.unread.keys()));
        let index = Index::new(self.m, &self.p.ladders);
        let mut rows: Vec<_> = refused.iter().flat_map(|id| self.rows(*id, &index)).collect();
        add_silent(&mut rows, &refused, &|id| self.m.unread.contains_key(id));
        let files = &self.basis.request.1.ownership;
        let here = rows.iter().filter_map(|row| match &row.at {
            Some(At::Offset(path, _) | At::Line(path, ..)) if files.is_owned(path) => row.here,
            _ => None,
        });
        let here = here.collect();
        let mut items = group(rows.clone(), &name);
        let others = self.others(&items, items.iter().any(|item| item.not_parsed));
        if !others.is_empty() {
            rows.extend(others);
            items = group(rows, &name);
        }
        let mut texts =
            Texts { basis: self.basis, image: self.image.0, read: BTreeMap::new(), here };
        let names = Names::read(&self.p.survey, self.basis.store, files)?;
        let args = self.basis.args;
        let from = args.from.to_string_lossy();
        let cxx20 =
            |o: &slip_model::Observer| slip_kiln::cxx20_or_later(&o.command).unwrap_or(false);
        let rules = Rules {
            args,
            names: &names,
            root: from.rsplit("::").next().unwrap_or_default().trim(),
            cxx20: self.basis.selected.iter().any(cxx20),
        };
        let mut fields = self.header(&refused, &items);
        let (values, found): (Vec<_>, Vec<_>) =
            items.iter().map(|item| self.item(item, &name, &mut texts, &rules)).unzip();
        let roots = items.iter().zip(&found).filter(|(item, _)| item.after.is_none());
        let mut lines = resolutions::proposed(roots.map(|(_, found)| &found[..]), given);
        for line in &mut lines {
            line.push('\n');
        }
        fields.push(("tool_gaps", resolutions::gaps(found.iter().flatten(), rules.cxx20)));
        fields.push(("items", Value::Array(values)));
        Ok((json_obj(fields), lines.concat()))
    }

    /// Write the list, if the run keeps its rounds, and say where it is.
    pub fn write(&self) -> Result<Option<Value>> {
        let Some(dir) = &self.basis.args.rounds_dir else { return Ok(None) };
        let given = self.basis.given;
        let (list, proposed) = self.list(given)?;
        let next = resolutions::next(given, &proposed);
        let policy = self.basis.args.policy.as_deref();
        for (name, lines) in [(resolutions::PROPOSED, &proposed), (resolutions::NEXT, &next)] {
            let path = dir.join(name);
            // The file that was given keeps its lines, whichever of the two it is.
            let lines = if is_file(&path, policy) { &next } else { lines };
            crate::migrate_run::write_file_atomic(&path, lines.as_bytes())?;
        }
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

fn issue_text(issue: &Issue) -> String {
    match issue.evidence.get("why").and_then(Value::as_str) {
        Some(why) => format!("{}: {why}", issue.cause),
        None => issue.cause.into(),
    }
}

/// What to file with the owner of the tool about an item.
fn report(
    item: &Item,
    place: Option<&Value>,
    witness: Option<&str>,
    tried: &[(String, Vec<String>)],
) -> String {
    let mut out = format!("class: {}\nkind: {}", item.row.class.name(), item.row.kind);
    let at = |key: &str| place.and_then(|at| at.get(key));
    if let Some(file) = at("file").and_then(Value::as_str) {
        let _ = write!(out, "\nplace: {file}");
        for n in ["line", "column"].iter().filter_map(|key| at(key)?.as_u64()) {
            let _ = write!(out, ":{n}");
        }
    }
    let _ = write!(out, "\nwitness: {}", witness.unwrap_or("the image, no reader"));
    let _ = write!(out, "\nsaid: {}", item.row.message);
    for (text, kinds) in tried {
        let _ = write!(out, "\ntried: `{text}`, refuted by {}", kinds.join(", "));
    }
    if tried.is_empty() {
        out.push_str("\ntried: no spelling at this place");
    }
    out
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
    let _ = writeln!(
        out,
        "{} owned, {} proposed, {} declared to stay\n{} reader(s): {} accepted, {} not parsed, {} refused, {} without a verdict\n{} conflict(s), {} gap(s)",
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
        lines.push(word(item, "message"));
        let entities = item.get("entities").and_then(Value::as_array).unwrap_or_default();
        let room = LINES - lines.len();
        // The steps come before what is only near, and leave two lines at least.
        let steps = steps(item, room - 2);
        let room = room - steps.len();
        let shown = if entities.len() > room { room - 1 } else { entities.len() };
        let near = |e: &&Value| e.get("role").and_then(Value::as_str) == Some("near");
        let first = entities[..shown].iter().take_while(|e| !near(e)).count();
        for (n, entity) in entities[..shown].iter().enumerate() {
            if n == first {
                lines.extend(steps.iter().cloned());
            }
            let name = if entity.get("name").and_then(Value::as_str).is_some() {
                word(entity, "name")
            } else {
                word(entity, "key")
            };
            lines.push(format!("{} {name}: {}", word(entity, "role"), word(entity, "side")));
        }
        if first == shown {
            lines.extend(steps);
        }
        if shown < entities.len() {
            lines.push(format!("and {} more", entities.len() - shown));
        }
        let _ = writeln!(out, "\n{}", lines.join("\n  "));
    }
    out
}

/// The resolutions of an item in at most `room` lines.
fn steps(item: &Value, room: usize) -> Vec<String> {
    let all = item.get("resolutions").and_then(Value::as_array).unwrap_or_default();
    let shown = if all.len() > room { room - 1 } else { all.len() };
    let said = |step: &Value| {
        let text = |key: &str| step.get(key).and_then(Value::as_str);
        let what = text("line").or_else(|| text("effect")).unwrap_or("?");
        let mut line = format!("> {what}");
        if step.get("workaround").is_some() {
            line.push_str(" (workaround)");
        }
        if let Some(id) = text("needs") {
            let _ = write!(line, " (needs {id})");
        }
        line
    };
    let mut lines: Vec<_> = all[..shown].iter().map(said).collect();
    if shown < all.len() {
        lines.push(format!("> and {} more", all.len() - shown));
    }
    lines
}

/// Whether `path` is the policy file, by whatever name that was given.
fn is_file(path: &Path, policy: Option<&Path>) -> bool {
    let id = |path| std::fs::metadata(path).ok().map(|of| (of.dev(), of.ino()));
    policy.and_then(id).is_some_and(|policy| id(path) == Some(policy))
}

/// A list of an earlier run is not one of this run. The file given as `--policy`
/// is input: it stays, with the text `given` that the run read.
pub(in super::super::super) fn clear(dir: &Path, policy: Option<&Path>, given: &str) -> Result<()> {
    for name in [JSON, TEXT, resolutions::PROPOSED, resolutions::NEXT] {
        let path = dir.join(name);
        if is_file(&path, policy) {
            // A list of this run's earlier plan can have added lines to it.
            if std::fs::read(&path).is_ok_and(|text| text != given.as_bytes()) {
                crate::migrate_run::write_file_atomic(&path, given.as_bytes())?;
            }
            continue;
        }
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
