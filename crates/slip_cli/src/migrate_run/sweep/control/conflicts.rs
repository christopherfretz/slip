//! WP-945. The causes for which a judged run published nothing, for the one who
//! chooses the next step (`spec/landed/migrate/WP-945.md`). The readers that one
//! cause refused are one item. It is made of what the judge recorded: no message
//! is read, and nothing here changes a verdict or what is published.
use super::holds::{Place, RowId, original};
use super::proposals::Form;
use super::unwritten::Holding;
use super::*;
use crate::migrate_run::UnitTrack;
use crate::migrate_run::issues::{self, Issue, Source};
use crate::migrate_run::judge::JUDGED_AGAIN;
use crate::migrate_run::one_pass::{MACRO_SPLIT, NOT_WRITTEN, Share};
use crate::migrate_run::readings::Wanted;
use crate::migrate_run::second::{
    Decided, DigestKind, Digested, Overruled, RECORDS_ACCEPT, Refusal, SymbolList, TextClass,
    TextRows, digest_row_json,
};
use crate::migrate_run::waive;
use crate::transform::lines::shown_path;
use crate::verify_diagnostics::{Diagnostic, Kind};
use slip_kiln::diagnostics::Declared;
use slip_model::hash::tagged_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{ClassWaiver, MigrateRule, PolicyKind, WaiverStep, local_unit_key};
use slip_model::outcome_digest::{OutcomeRow, RowVerdict};
use slip_model::verdict::{Finding, FindingKind};
use slip_model::wire::Encoder;
use slip_reduce::ladder::Piece;
use slip_refactor::declared_twice::beside_namespace;
use slip_refactor::relocate::blocks::Part;
use slip_verify::run::{FOUND_DIFFERS_COUNTER, Report};
use slip_verify::spelling::Outcome;
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

mod digest;
mod macro_locals;
mod overrule;
mod resolutions;
pub(super) mod slots;
mod spaces;
mod stays;
pub(super) mod worse;
use macro_locals::is_of_kept;
pub(super) use macro_locals::splits;
pub use overrule::can_publish;
use overrule::{Spoken, UnderEqual};
use resolutions::{Cause, Names, RERUN, Resolution, Rules, Side};
use spaces::Spaces;
pub(super) use stays::SPREADS;

/// The field of the control's report that names the list.
pub(super) const FIELD: &str = "conflicts";
const JSON: &str = "conflicts.json";
const TEXT: &str = "conflicts.txt";
/// How the name of the list of one judgment begins (WP-1091). Its number follows.
const JUDGMENT: &str = "conflicts.judgment-";
/// The field of such a list with that number.
pub(super) const OF_JUDGMENT: &str = "of_judgment";
/// How many readers of an item are named, and how many of the entities that are
/// only around it.
const NAMED: usize = 5;

/// How many of the declarations that hold an opening an item names.
const HOLDERS: usize = 8;
const AROUND: usize = 12;
/// The class of what the plan was made without (WP-992).
const PLAN: &str = "plan";
/// The class of a stay that others follow (WP-1068).
const STAY: &str = "stay";
/// What such an item says of the lines of the steps file that ask for what only its reader
/// may declare.
const UNCHECKED: &str = "the lines of the steps file could not be checked for this reader";
/// What an item of the class `plan` says in place of a step (WP-999).
const NO_STEP: &str = "no step lifts a plan gap: it is a defect of the tool; \
                       report it with the unit's name and the item's place";
/// The same for a lookup that the extract cannot answer (WP-1007).
const NO_STEP_FOR_LOOKUP: &str = "no step lifts a plan gap: qualify the name at the item's place \
                                  by hand, as in `::f(x)`, then run again; report it with the \
                                  item's words";
/// The same for a unit that the front end did not parse (WP-1028).
const NO_STEP_FOR_UNPARSED: &str = "no step lifts a plan gap: fix the source by hand, or take \
                                    the unit out of the compilation database, then run again; \
                                    if the code's own compiler accepts the unit, report the \
                                    item's words";
/// The same for a reader without a verdict (WP-1072).
const NO_STEP_FOR_NO_VERDICT: &str = "no step gives a reader its verdict: the other readers are \
                                      judged without it, and nothing is published until it \
                                      has one; run again, and report the item's words if it \
                                      stays";
/// Verify compared nothing for the reader of such a row.
const NO_VERDICT: &str = "no_verdict";
/// What is said of an item whose readers can have several causes.
const NOT_APART: &str = "not told apart";
/// The class of the readers in which nothing differs but strings that the compiler
/// makes from names (`spec/landed/migrate/WP-963.md`).
const NAME_TEXT: &str = "change/name_text";
/// How many of the accepted readers the line `waive-class name-text` accepts.
const BY_LINE: &str = "waived_name_text";
/// The kind of the item for a place of a macro where two readings want different text
/// (`spec/landed/migrate/WP-1055.md`).
const READ_TWO_WAYS: &str = "place_read_two_ways";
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
    /// What the front end declares at the places of an error that names a
    /// declaration, where it refuses one of two of one name.
    twice: Vec<Declared>,
    /// Both images have the same open cause and the same digest here, so nothing
    /// differs and nothing is certified.
    equal: bool,
    /// What tells the row of a finding from every other.
    row: Option<Digest>,
    /// Verify could not decide it.
    open: bool,
    /// It has the digest of a unit, so its evidence tells when that changes.
    digest: bool,
}

impl About {
    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn error(number: usize, d: &Diagnostic, twice: &[Declared], image: &Overlay) -> Self {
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
        let names = d.sites.iter().any(|s| s.kind == Kind::Declaration);
        let marks = [Kind::Subject, Kind::Declaration, Kind::Caret];
        let at_mark = |row: &&Declared| {
            let (path, offset) = &row.written;
            let mut sites = d.sites.iter().filter(|s| marks.contains(&s.kind));
            sites.any(|s| s.file.path == *path && u64::from(s.lo) == *offset)
        };
        let mut twice: Vec<_> = twice.iter().filter(|_| names).filter(at_mark).cloned().collect();
        // A macro writes the declarations of all its expansions at one place. Those
        // that the error is of have the key of what its own expansion wrote.
        let expansion = d.sites.iter().find(|s| s.kind == Kind::Expansion);
        if let Some(own) = expansion {
            let of = |row: &&Declared| {
                own.file.path == row.expanded.0 && u64::from(own.lo) == row.expanded.1
            };
            let keys: BTreeSet<_> = twice.iter().filter(of).map(|row| row.key).collect();
            // A namespace and what it lands beside have two keys (WP-997).
            let spaces = beside_namespace(&twice);
            twice.retain(|row| spaces || keys.is_empty() || keys.contains(&row.key));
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
        let others = || d.sites.iter().filter(|s| s.kind == Kind::Declaration);
        let tells = own.is_none() || used.is_some() || others().any(|site| is_own(&site));
        let of_name = others().find(|site| tells && !is_own(site));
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
            twice,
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
        for mark in marks.into_iter().flat_map(|at| [&at.pre, &at.post]) {
            row.str(&mark.node).str(&mark.what);
        }
        let mut evidence = vec![(Vec::new(), row.into_bytes())];
        let open = matches!(f.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate);
        let same = marks.is_some_and(|m| !m.pre.what.is_empty() && m.pre.what == m.post.what);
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
            equal: open && same && f.pre == f.post,
            open,
            row: Some(rows::finding(f, image)),
            digest: f.pre.is_some() || f.post.is_some(),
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

    /// `text` with each path in the directory as [`Self::shown`] has it.
    fn without(&self, text: &str) -> String {
        let dir = self.0.as_deref().and_then(|dir| std::str::from_utf8(dir).ok());
        dir.filter(|dir| *dir != "/")
            .map_or(text.into(), |dir| text.replace(&format!("{dir}/"), ""))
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

impl Found {
    pub fn is_at(&self, site: &Site) -> bool {
        covers(site, &self.path, self.at)
    }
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
    Declaration,
    Binding,
    Proof,
    NameText,
    Unattributed,
    /// WP-992: a unit that the plan was made without.
    Plan,
    /// WP-1068: a stay that others follow.
    Stay,
}

/// The classes that each list counts. One with an item of [`Class::NameText`], of
/// [`Class::Plan`] or of [`Class::Stay`] counts that too.
const CLASSES: [Class; 5] =
    [Class::Spelling, Class::Declaration, Class::Binding, Class::Proof, Class::Unattributed];

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Spelling => "spelling",
            Self::Declaration => "collision/declaration",
            Self::Binding => "collision/binding",
            Self::Proof => "proof",
            Self::NameText => NAME_TEXT,
            Self::Unattributed => "unattributed",
            Self::Plan => PLAN,
            Self::Stay => STAY,
        }
    }

    /// Only a record that names both entities shows a conflict. A name's text is one
    /// too: the program changes, and someone has to accept that.
    fn label(self) -> &'static str {
        match self {
            Self::Declaration | Self::Binding | Self::NameText => "conflict",
            Self::Spelling | Self::Proof | Self::Unattributed | Self::Plan | Self::Stay => "gap",
        }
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
    /// No table has its key. The one that it has here is of its name and its file.
    keyless: bool,
}

/// The entity whose key a mover gets. No table of the plan has one that is not
/// owned, so it comes with what the judge recorded of it.
#[derive(Clone, Debug)]
struct Met {
    name: String,
    kind: Option<KeyKind>,
    /// It is written in a file that the run does not own, or no list has it.
    read_only: bool,
    /// [`Told::keyless`].
    keyless: bool,
}

/// Two declarations that get one name.
struct Collision {
    movers: BTreeSet<Digest>,
    met: BTreeMap<Digest, Met>,
    /// The first mover's name, before the edits and in the image.
    at: At,
    image: Option<(Vec<u8>, u64)>,
    /// The declaration that the mover meets, if it is not the one that the error names
    /// beside its own.
    other: Option<At>,
}

/// One reason against one reader.
#[derive(Clone, Debug)]
struct Row {
    /// None is a reason against the image that no reader has.
    reader: Option<Digest>,
    class: Class,
    kind: String,
    at: Option<At>,
    /// The sites that the search takes it to.
    sites: BTreeSet<Site>,
    /// Where it is in the image.
    image: Option<(Vec<u8>, u64)>,
    message: String,
    subjects: BTreeSet<Digest>,
    /// What the subjects collide with. It has their key in the image, so the id
    /// does not need it.
    met: BTreeMap<Digest, Met>,
    /// The two entities that compete for the name, where a record names both.
    rivals: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    /// WP-1134: the units that move and hold a note of the error. They are not in the id, and
    /// their steps come last.
    noted: BTreeSet<Digest>,
    /// The declaration that an error names.
    declared: Option<At>,
    /// The use of the macro that has the place in its body.
    used: Option<At>,
    /// Of a directive that names another namespace: those that it names in the source.
    nominees: BTreeSet<String>,
    /// The key of a subject with no path but that in the root, where it has one.
    local: BTreeMap<Digest, Digest>,
    /// An entity that the plan may not list, with what the reason says of it.
    told: Option<(Digest, Told)>,
    /// For a refusal whose cause is not known: what was said of this reader.
    said: Option<String>,
    evidence: Vec<u8>,
    /// Its number among the errors of a reader that did not parse.
    error: Option<usize>,
    /// What the outcome digest says of its reader (WP-953).
    digest: Vec<OutcomeRow>,
    /// Why the unit has no digest, if that is what refuses the reader.
    no_digest: Option<String>,
    /// The key that the rule gives a mover, and the one that it has in the image,
    /// where they differ.
    keys: Option<[Digest; 2]>,
    /// How many symbols the compiled comparison found to differ.
    symbols_differing: Option<u64>,
    /// What holds an opening that is not written, with the file of it (WP-1054).
    holders: Option<(Vec<u8>, Vec<Holding>)>,
    /// [`About::equal`].
    equal: bool,
    /// What a waiver has to know of it. None if it is no finding with a digest.
    record: Option<waive::Row>,
    /// The place whose readings want different text. All else that its reader says
    /// comes after it.
    clash: Option<Site>,
    /// The kind and the entity of a finding of verify's records.
    finding: Option<digest::Finding>,
    /// The cause of a reader that the digest refuses, where the digest judges (WP-1084).
    cause: Option<digest::OfDigest>,
    /// The open places of a file, if the row is of these (WP-1133).
    open: Option<slots::Places>,
}

impl Row {
    fn new(reader: Option<Digest>, class: Class, kind: &str) -> Self {
        Self {
            reader,
            class,
            kind: kind.into(),
            at: None,
            sites: BTreeSet::new(),
            image: None,
            message: String::new(),
            subjects: BTreeSet::new(),
            met: BTreeMap::new(),
            rivals: BTreeSet::new(),
            enclosing: BTreeSet::new(),
            near: BTreeSet::new(),
            noted: BTreeSet::new(),
            declared: None,
            used: None,
            nominees: BTreeSet::new(),
            local: BTreeMap::new(),
            told: None,
            said: None,
            evidence: Vec::new(),
            error: None,
            digest: Vec::new(),
            no_digest: None,
            keys: None,
            symbols_differing: None,
            finding: None,
            cause: None,
            holders: None,
            equal: false,
            record: None,
            clash: None,
            open: None,
        }
    }

    /// The first symbol that differs, and how many do.
    fn symbol_fields(&self) -> impl Iterator<Item = (&'static str, Value)> + use<> {
        let symbol = match &self.at {
            Some(At::Symbol(name)) => Some(name.as_str()),
            _ => None,
        };
        let differing = self.symbols_differing.map(|n| ("symbols_differing", json_u64(n)));
        std::iter::once(("symbol", or_null(symbol))).chain(differing)
    }

    /// The same for each reader and in each plan, as long as the text before the
    /// place is. But two commands can have one main file, and each that the plan was
    /// made without is a cause of its own (WP-992), as is each without a verdict (WP-1072).
    fn id(&self) -> String {
        if let Some(cause) = &self.cause {
            return cause.id(self);
        }
        if let Some(open) = &self.open {
            return open.id(self);
        }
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
        if let Some(why) = &self.no_digest {
            row.str(why);
        }
        // The movers tell collisions apart, whichever of the two an error names.
        if let Some(at) = self.declared.as_ref().filter(|_| self.class != Class::Declaration) {
            at.encode(&mut row);
        }
        let own = self.class == Class::Plan || self.kind == NO_VERDICT;
        if let Some(reader) = self.reader.as_ref().filter(|_| own) {
            row.digest(reader);
        }
        id_of(&row)
    }
}

impl Row {
    /// What stays can cure an error that no spelling of its name does (WP-1126). At a kept
    /// name that has one the units of the notes are its subjects, else they are beside them.
    fn take_notes(&mut self, notes: &blame::Notes) {
        let of = if notes.of_name { &mut self.subjects } else { &mut self.noted };
        of.extend(&notes.movers);
    }

    /// The item is of a unit that the tool cannot judge, whatever single entity stays.
    fn stuck(&self) -> bool {
        self.kind == NO_VERDICT
            || self.open.is_some()
            || self.cause.as_ref().is_some_and(|cause| cause.of_source)
    }

    /// What of the tool has no answer, if nothing can be done about the item.
    fn gap(&self) -> &'static str {
        match self.class {
            _ if self.kind == NO_VERDICT => GAP_OF_NO_VERDICT,
            _ if self.cause.as_ref().is_some_and(|cause| cause.refused_move) => "front end",
            _ if DigestKind::is_name(&self.kind) => "digest",
            Class::Plan => "front end",
            Class::Spelling | Class::Stay => "spelling",
            _ => "proof",
        }
    }
}

fn id_of(row: &Encoder) -> String {
    let mut id = tagged_digest("slip.control.conflict.v1", row.as_bytes()).to_string();
    id.truncate(16);
    id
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
    met: BTreeMap<Digest, Met>,
    rivals: BTreeSet<Digest>,
    enclosing: BTreeSet<Digest>,
    near: BTreeSet<Digest>,
    noted: BTreeSet<Digest>,
    /// Where the macro is used that has the place in its body.
    uses: BTreeSet<At>,
    evidence: BTreeSet<Vec<u8>>,
    /// What was said of each reader, where the causes are not told apart.
    said: BTreeMap<Digest, String>,
    /// Every row is only not certified.
    equal: bool,
    /// How many rows each reader has in it.
    rows: BTreeMap<Digest, u64>,
    records: BTreeSet<Option<waive::Row>>,
    /// What its readers say of a cause of the digest.
    digest: Option<digest::Evidence>,
}

impl Item {
    /// Takes a unit that it has as a subject or as what it collides with out of the others, and
    /// one around the place or of the notes out of those near it.
    fn each_once(&mut self) {
        let named = |key: &Digest| self.subjects.contains(key) || self.met.contains_key(key);
        self.enclosing.retain(|key| !named(key));
        self.noted.retain(|key| !named(key));
        let beside = |key: &Digest| self.enclosing.contains(key) || self.noted.contains(key);
        self.near.retain(|key| !named(key) && !beside(key));
    }

    /// The field of an item for a refused reader, if a line of the steps file was
    /// `unchecked` for it (WP-1007).
    fn unchecked(&self, unchecked: bool) -> Option<(&'static str, Value)> {
        let of_reader = self.row.class == Class::Plan && !self.readers.is_empty();
        (unchecked && of_reader).then(|| ("steps_file", Value::Str(UNCHECKED.into())))
    }

    fn evidence(&self) -> String {
        let mut evidence = Encoder::new();
        for row in &self.evidence {
            evidence.bytes(row);
        }
        if !self.said.is_empty() {
            // Two commands can have one main file.
            evidence.count(self.readers.len());
        }
        tagged_digest("slip.control.evidence.v1", evidence.as_bytes()).to_string()
    }

    /// Whether the list offers a `waive` line for it.
    fn only_uncertified(&self) -> bool {
        resolutions::only_uncertified(self.row.class.name(), self.equal)
    }

    /// Why no line of the steps file accepts it.
    fn never(&self) -> Option<&'static str> {
        match self.row.class {
            Class::Plan => Some("the plan was made without the unit"),
            Class::Stay => Some("the item is of the plan, and no reader is refused for it"),
            _ if self.not_parsed => Some("a reader of the item does not parse"),
            _ if self.readers.is_empty() => Some("the item is of the image and of no reader"),
            Class::Spelling => Some("the image does not parse at the place"),
            Class::Declaration => Some("two declarations have one name"),
            Class::Binding => Some("a name is bound to another entity"),
            Class::NameText => Some("the line `waive-class name-text` is for the item"),
            Class::Unattributed => Some("the item has no place, or a reader without a verdict"),
            Class::Proof if self.row.at.is_none() => Some("the item has no place and no symbol"),
            Class::Proof => None,
        }
    }
}

/// What the list of a closed world leaves out (WP-974): the items whose rows are equal
/// on both sides and only not certified. The compiled comparison settles these rows once
/// nothing else refuses their readers.
#[derive(Debug, Default)]
struct LeftOut {
    items: BTreeSet<String>,
    /// How many rows of each reader are in them.
    rows: BTreeMap<Digest, u64>,
}

impl LeftOut {
    /// An item stays, whole, if one of its readers is in no item of another kind: each
    /// refused reader is in the list.
    fn of(items: &[Item]) -> Self {
        let others = items.iter().filter(|item| !item.only_uncertified());
        let told: BTreeSet<_> = others.flat_map(|item| &item.readers).collect();
        let mut out = Self::default();
        for item in items.iter().filter(|item| item.only_uncertified()) {
            if item.readers.iter().all(|reader| told.contains(reader)) {
                out.items.insert(item.id.clone());
                for (reader, n) in &item.rows {
                    *out.rows.entry(*reader).or_default() += n;
                }
            }
        }
        out
    }

    fn lists(&self, item: &Item) -> bool {
        !self.items.contains(&item.id)
    }

    fn json(&self) -> Value {
        json_obj(vec![
            ("rows", json_u64(self.rows.values().sum())),
            ("readers", json_u64(self.rows.len() as u64)),
        ])
    }
}

/// A row for each refused reader that has none. No refused reader is dropped.
fn add_silent(rows: &mut Vec<Row>, refused: &BTreeSet<Digest>, unread: &dyn Fn(&Digest) -> bool) {
    let told: BTreeSet<_> = rows.iter().filter_map(|row| row.reader).collect();
    for reader in refused.difference(&told) {
        let kind = if unread(reader) { "definition_recheck" } else { "no_answer" };
        rows.push(Row::new(Some(*reader), Class::Unattributed, kind));
    }
}

/// Whether a reader of `rows` has an item of its own of the two declarations that `row`, a reason
/// against the image, says become one (`spec/landed/migrate/WP-1154.md` §1). Where the digest
/// judges, such a row of a reader is there only after [`Judged::under_digest`], so
/// [`Judged::reasons`] did not see it.
fn has_own_item(row: &Row, rows: &[Row]) -> bool {
    let of_pair = |own: &Row| own.class == Class::Declaration && own.rivals == row.rivals;
    row.class == Class::Declaration && rows.iter().any(of_pair)
}

/// One item for each cause, in the order of the list. `name` orders the readers.
/// Neither the order of the rows nor the reader they come from decides anything.
fn group(rows: Vec<Row>, name: &dyn Fn(&Digest) -> String) -> Vec<Item> {
    let mut of = BTreeMap::<Digest, usize>::new();
    let mut roots = BTreeMap::<Digest, (Option<usize>, String)>::new();
    let mut not_parsed = BTreeSet::new();
    let rows: Vec<_> = rows.into_iter().map(|row| (row.id(), row)).collect();
    for (id, row) in &rows {
        let Some(reader) = row.reader else { continue };
        *of.entry(reader).or_default() += 1;
        not_parsed.extend(row.error.map(|_| reader));
        if row.error.is_some() || row.clash.is_some() {
            // A clash has no number, so it is before each error.
            let first = roots.entry(reader).or_insert_with(|| (row.error, id.clone()));
            if row.error < first.0 {
                *first = (row.error, id.clone());
            }
        }
    }
    // Where a reader has an item of the digest too, a name that finds another entity is first.
    let digest: BTreeSet<_> = rows
        .iter()
        .filter(|(_, row)| row.cause.is_some())
        .filter_map(|(_, row)| row.reader)
        .collect();
    let mut bindings = BTreeSet::new();
    for (id, row) in rows.iter().filter(|(_, row)| row.kind == DENOTES_OTHER) {
        if let Some(reader) = row.reader.filter(|reader| digest.contains(reader)) {
            bindings.insert(id.clone());
            roots.entry(reader).or_insert_with(|| (None, id.clone()));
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
            let is_root = |row: &Row| {
                let beside = |root: &String| bindings.contains(root) && bindings.contains(&id);
                row.clash.is_some() || root(row).is_none_or(|root| *root == id || beside(root))
            };
            let is_root = rows.iter().any(is_root);
            let after = if is_root { None } else { root(&rows[0]).cloned() };
            let mut item = Item {
                after,
                not_parsed: rows.iter().any(|r| r.reader.is_some_and(|r| not_parsed.contains(&r))),
                readers: rows.iter().filter_map(|row| row.reader).collect(),
                witness: rows[0].reader,
                row: rows[0].clone(),
                subjects: BTreeSet::new(),
                met: BTreeMap::new(),
                rivals: BTreeSet::new(),
                enclosing: BTreeSet::new(),
                near: BTreeSet::new(),
                noted: BTreeSet::new(),
                uses: BTreeSet::new(),
                evidence: BTreeSet::new(),
                said: BTreeMap::new(),
                equal: rows.iter().all(|row| row.equal),
                rows: BTreeMap::new(),
                records: BTreeSet::new(),
                digest: digest::Evidence::of(&rows),
                id,
            };
            if item.digest.is_some() {
                // One cause can have any number of entities. The item is of its witness's, and
                // names what differs in the others (WP-1092).
                item.rows = rows.iter().filter_map(|row| Some((row.reader?, 1))).collect();
                let others = rows.iter().filter_map(|row| row.cause.as_ref());
                item.subjects = others.flat_map(digest::OfDigest::movers).collect();
                rows.truncate(1);
            }
            for row in rows {
                if let Some(reader) = row.reader.filter(|_| item.digest.is_none()) {
                    *item.rows.entry(reader).or_default() += 1;
                }
                item.said.extend(row.reader.zip(row.said));
                item.subjects.extend(row.subjects);
                for (key, met) in row.met {
                    item.met.entry(key).or_insert(met);
                }
                item.rivals.extend(row.rivals);
                item.enclosing.extend(row.enclosing);
                item.near.extend(row.near);
                item.noted.extend(row.noted);
                item.uses.extend(row.used);
                item.evidence.insert(row.evidence);
                item.records.insert(row.record);
            }
            item.each_once();
            item
        })
        .collect();
    in_order(&mut items);
    items
}

/// The roots first, and the most readers. Open places come after each other root: what they
/// wait for can be one of these.
fn in_order(items: &mut [Item]) {
    items.sort_by(|a, b| {
        let key = |i: &Item| {
            (i.after.is_some(), Reverse(i.readers.len()), i.row.open.is_some(), i.row.class)
        };
        let place = |i: &Item| (i.row.at.clone(), i.id.clone());
        key(a).cmp(&key(b)).then_with(|| place(a).cmp(&place(b)))
    });
}

/// The files before the edits and in the image, each read once.
struct Texts<'a> {
    basis: &'a Basis<'a>,
    image: &'a Overlay,
    read: BTreeMap<(Vec<u8>, bool), Option<Vec<u8>>>,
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

/// The kind of an item at a using-directive that names another namespace in the image.
const DIRECTIVE: &str = "using_directive";

/// The spellings that the search judged at each place where one was refuted, in
/// that order. That of a directive has its companion.
pub(super) type Tried = BTreeMap<Site, Vec<(Form, Refuted)>>;

/// The kinds of the rows that name the place of a spelling, and the readers that have one.
#[derive(Clone, Debug, Default)]
pub(super) struct Refuted {
    kinds: BTreeSet<String>,
    readers: BTreeSet<Digest>,
}

impl Refuted {
    /// The first of the readers by name.
    fn first(&self, name: &dyn Fn(&Digest) -> String) -> Vec<String> {
        let mut names: Vec<_> = self.readers.iter().map(name).collect();
        names.sort();
        names.truncate(NAMED);
        names
    }

    /// The entry of `tried` for the text `spelling`.
    fn json(self, spelling: String, name: &dyn Fn(&Digest) -> String) -> Value {
        let first = self.first(name).into_iter().map(Value::Str).collect();
        let readers = json_obj(vec![
            ("count", json_u64(self.readers.len() as u64)),
            ("first", Value::Array(first)),
        ]);
        json_obj(vec![
            ("spelling", Value::Str(spelling)),
            ("refuted_by", Value::Array(self.kinds.into_iter().map(Value::Str).collect())),
            ("readers", readers),
        ])
    }
}

/// An image that differs from the one before it in what a directive says (WP-1045).
pub(super) struct Turned {
    forms: BTreeMap<Site, Form>,
    /// The kinds of the rows of each reader that it refuses.
    kinds: BTreeMap<Digest, BTreeSet<String>>,
}

impl Turned {
    pub fn new(forms: BTreeMap<Site, Form>) -> Self {
        Self { forms, kinds: BTreeMap::new() }
    }

    pub fn says(&mut self, m: &Measured) {
        for (reader, kind) in m.rows.kinds().filter(|(id, _)| !m.overruled.contains(id)) {
            self.kinds.entry(Digest(reader)).or_default().insert(kind.into());
        }
    }
}

/// Take the directives whose step alone lost a reader. Such a step is undone, and what the
/// reader says is at the names that it no longer finds, not at the directive.
pub(super) fn lost(
    tried: &mut Tried,
    turned: &BTreeMap<protocol::Digest, Turned>,
    steps: &BTreeMap<Delta, (Site, Rung)>,
    generations: &[protocol::Generation],
) {
    for trial in generations.iter().flat_map(|generation| &generation.trials) {
        let Some(image) = trial.image.and_then(|id| turned.get(&id.overlay)) else { continue };
        for (reader, unit) in &trial.exact {
            let reader = Digest(*reader);
            for (at, _) in unit.iter().filter_map(|delta| steps.get(delta)) {
                let Some(form) = image.forms.get(at) else { continue };
                let kinds = image.kinds.get(&reader).cloned().unwrap_or_default();
                add_refuted(tried, at, form, Refuted { kinds, readers: BTreeSet::from([reader]) });
            }
        }
    }
}

fn add_refuted(tried: &mut Tried, at: &Site, form: &Form, mut by: Refuted) {
    let forms = tried.entry(at.clone()).or_default();
    match forms.iter_mut().find(|(other, _)| other == form) {
        Some((_, all)) => {
            all.kinds.append(&mut by.kinds);
            all.readers.append(&mut by.readers);
        }
        None => forms.push((form.clone(), by)),
    }
}

/// Take what one judged image refutes.
pub(super) fn refuted(tried: &mut Tried, m: &Measured, table: &Physical) {
    let sites: BTreeSet<_> = m.failures.iter().chain(m.requests.keys()).collect();
    if sites.is_empty() {
        return;
    }
    let found: BTreeSet<_> = m.found.iter().map(|f| (&f.path[..], f.at, f.reader)).collect();
    for at in sites {
        let Some(ladder) = m.frame.sites.get(at) else { continue };
        let mut by = Refuted::default();
        for (reader, asked) in m.requests.get(at).into_iter().flatten() {
            // Its digest accepts the text (WP-1045).
            if m.overruled.contains(reader) {
                continue;
            }
            by.readers.insert(Digest(*reader));
            for row in asked {
                by.kinds.extend(m.rows.kind(*reader, *row).map(ToOwned::to_owned));
            }
        }
        let (path, lo, hi, _) = coordinates(at);
        for (file, offset, reader) in found.range((path, lo, Digest([0; 32]))..) {
            // The files after this one have places in the range too.
            if *file != path || *offset > hi {
                break;
            }
            if covers(at, path, *offset) {
                by.kinds.insert("denotes_other".into());
                by.readers.insert(*reader);
            }
        }
        if by.kinds.is_empty() {
            // A directive has no binding answer: the readers that name it accept it (WP-1045).
            let answers = m.failures.contains(at) && !directive(table, at);
            if m.requests.contains_key(at) && !answers {
                continue;
            }
            by.kinds.insert("not_confirmed".into());
        }
        let form = proposals::form(table, |at| m.frame.sites.get(at), at);
        add_refuted(tried, at, &form.unwrap_or_else(|| (ladder.chosen().clone(), None)), by);
    }
}

/// The image that was not published, and what it was judged by.
pub(super) struct Judged<'a> {
    pub m: &'a Measured,
    pub tried: &'a Tried,
    /// What the search has left where it is not in `tried` (WP-1122).
    pub untried: &'a late::Untried,
    /// What came of the front end's texts, with `--spelling-query use`.
    pub front_end: Option<&'a front_end::FrontEnd>,
    /// The readers that did not accept it.
    pub refused: BTreeSet<Digest>,
    pub image: (&'a Overlay, &'a BTreeSet<Digest>),
    pub proposed: &'a BTreeSet<Digest>,
    pub plan: &'a FoldOutput,
    pub owned: &'a BTreeSet<Digest>,
    pub decided: Decided,
    /// The outcome judge that found a reader equal in this image.
    pub equal_by: &'a dyn Fn(Digest) -> Option<&'static str>,
    pub table: &'a Physical,
    pub p: &'a Projection,
    pub basis: &'a Basis<'a>,
    pub root: Root,
    /// Every reader accepts the image. Only the image of a plan that looks past
    /// a collision is listed then.
    pub accepted: bool,
    /// Where the digest judges, the readers that are accepted for their texts
    /// ([`Self::in_core`]).
    pub for_texts: &'a [overrule::InCore],
    /// The digest is the judge of the readers (WP-1084).
    pub digest_judges: bool,
    /// The line `waive-class name-text` of the steps file. It is asked of each reader by
    /// itself, in every list (`spec/landed/migrate/WP-1146.md` §1).
    pub line: Option<&'a ClassWaiver>,
    /// What owned files open, once an error of a namespace asks for it (WP-997).
    pub spaces: OnceCell<Spaces>,
}

fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}

fn or_null(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| Value::Str(text.into()))
}

/// The id of an item's evidence, with the rows of the outcome digest if it has any.
fn with_digest(id: Value, rows: &[OutcomeRow]) -> Value {
    if rows.is_empty() {
        return id;
    }
    let rows = rows.iter().map(digest_row_json).collect();
    json_obj(vec![("id", id), ("digest", Value::Array(rows))])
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

/// The real path of `file`, which a command that runs in `directory` names so.
fn real_file(directory: &Path, file: &[u8]) -> Option<Vec<u8>> {
    let path = directory.join(OsStr::from_bytes(file));
    let path = slip_spelling::real_path(&path).ok().filter(|_| !file.is_empty())?;
    Some(path.into_os_string().into_vec())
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

    /// The pairs of declarations of one key that an error names, of which one
    /// moves, and whether each of them is a collision. It is one if the rule gives
    /// the mover the key that it has in the image, and the other one has its own
    /// key there. Else a name of the declaration was written wrong, or no record
    /// says that it was not.
    fn collisions(&self, about: &About) -> (Vec<Collision>, bool) {
        let mut of = BTreeMap::<Digest, Vec<&Declared>>::new();
        for row in &about.twice {
            of.entry(row.key).or_default().push(row);
        }
        of.retain(|_, rows| rows.len() > 1);
        let count = of.len();
        let two = of.into_iter().filter_map(|(key, rows)| self.collision(key, &rows));
        let mut two: Vec<_> = two.collect();
        let all = two.len() == count && count > 0;
        let beside = self.beside_namespace(about);
        let all = all || beside.is_some();
        two.extend(beside);
        (two, all)
    }

    fn collision(&self, key: Digest, rows: &[&Declared]) -> Option<Collision> {
        let (mut movers, mut met, mut first) = (BTreeSet::new(), BTreeMap::new(), None);
        for row in rows {
            let source = row.source.filter(|source| source.key == key)?;
            if self.image.1.contains(&source.unit) {
                movers.insert(source.unit);
                first.get_or_insert(&row.written);
            } else {
                let (name, kind) = (row.name.clone(), Some(row.kind));
                let read_only = !self.basis.request.1.ownership.is_owned(&row.expanded.0);
                met.insert(key, Met { name, kind, read_only, keyless: false });
            }
        }
        let (path, offset) = first.filter(|_| movers.len() + met.len() > 1)?;
        let before = blame::before(self.image.0, path, *offset);
        let at = self.at(path, before);
        Some(Collision { movers, met, at, image: Some((path.clone(), *offset)), other: None })
    }

    /// The first mover that an error names whose key in the image is not the one
    /// that the rule gives it: the two keys.
    fn other_key(&self, about: &About) -> Option<[Digest; 2]> {
        let mut moving = about.twice.iter().filter_map(|row| Some((row, row.source?)));
        let wrong = moving
            .find(|(row, source)| self.image.1.contains(&source.unit) && source.key != row.key);
        wrong.map(|(row, source)| [source.key, row.key])
    }

    /// The reasons that the judge recorded against one reader.
    /// `all` has every finding of the reader if a waiver is about it.
    fn rows(&self, reader: Digest, index: &Index<'_>, all: Option<&All>) -> Result<Vec<Row>> {
        let row = self.name_text(reader, index)?;
        Ok(row.map_or_else(|| self.own_rows(reader, index, all), |row| vec![row]))
    }

    /// The same without a look at the names' texts.
    fn own_rows(&self, reader: Digest, index: &Index<'_>, all: Option<&All>) -> Vec<Row> {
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
                let mut row = Row::new(Some(reader), class, DENOTES_OTHER);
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
                row.rivals = BTreeSet::from([f.before, f.after]);
                row.enclosing = self.enclosing(&f.path, lo);
                row.near.clone_from(&near);
                row.finding = Some(digest::Finding::new(&row.kind, &f.name));
                (f, site, row)
            })
            .collect();
        // What a digest refuses for is no row that a waiver can accept.
        let digest = m.verdict.emitted.get(&reader).and_then(|r| r.digest.as_ref());
        let by_digest = digest.is_some_and(|said| said.kind.is_some());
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
            if told {
                continue;
            }
            let mut row = self.row(reader, (reason, detail), (is, about), sites, &near, index);
            row.record = all.filter(|_| !by_digest).and_then(|all| all.record(about?));
            let error = about.filter(|_| reason == "diagnostic");
            let (two, whole) = error.map_or((Vec::new(), false), |about| self.collisions(about));
            row.keys = error.and_then(|about| self.other_key(about));
            for two in two {
                let mut row = Row { class: Class::Declaration, keys: None, ..row.clone() };
                (row.subjects, row.met) = (two.movers, two.met);
                row.rivals = row.subjects.iter().chain(row.met.keys()).copied().collect();
                (row.at, row.image) = (Some(two.at), two.image);
                row.declared = two.other.or(row.declared);
                row.declared = row.declared.filter(|at| Some(at) != row.at.as_ref());
                out.push(row);
            }
            if !whole {
                out.push(row);
            }
        }
        for (n, f) in all.into_iter().flat_map(|all| self.unlisted(reader, all)) {
            let is = RowId::finding(reader, "unverified", f, self.image.0);
            let about = About::finding(n, f, self.image.0);
            let detail = blame::finding_detail(f);
            let (is, about) = (Some(&is), Some(&about));
            let mut row = self.row(reader, ("unverified", &detail), (is, about), &[], &near, index);
            row.record = all.filter(|_| !by_digest).and_then(|all| all.record(about?));
            out.push(row);
        }
        out.extend(bound.into_iter().map(|(_, _, row)| row));
        out
    }

    /// The one row of a reader against which nothing speaks but that strings which the
    /// compiler makes from names differ (WP-963), alone or beside spelled texts (WP-982).
    fn name_text(&self, reader: Digest, index: &Index<'_>) -> Result<Option<Row>> {
        let texts = self.changed_texts(reader, index)?;
        let texts = texts.filter(|(rows, ..)| TextClass::of(rows) == Some(TextClass::Name));
        Ok(texts.and_then(|(rows, said, _)| self.of_name_text(reader, rows, said)))
    }

    /// The directory in which the command of `reader` runs. The front end names a file as the
    /// command does, and commands differ in that.
    fn directory(&self, reader: &Digest) -> Option<&Path> {
        let observer = self.basis.selected.iter().find(|o| o.id == *reader)?;
        Some(Path::new(OsStr::from_bytes(&observer.command.directory)))
    }

    /// The row that says so, of a reader with the texts `rows` and the digest `said`.
    fn of_name_text(&self, reader: Digest, rows: &TextRows, said: &Digested) -> Option<Row> {
        let refusal = self.m.verdict.emitted.get(&reader);
        // Beside a name's text a spelled one can differ, in the same row or in another.
        let of_name = || rows.iter().filter(|of| TextClass::Name.is_in(of));
        let spelled = rows.iter().filter(|of| TextClass::Spelled.is_in(of)).count();
        let mut row = Row::new(Some(reader), Class::NameText, "name_text");
        let directory = self.directory(&reader)?;
        let place = |of: &&OutcomeRow| Some((real_file(directory, &of.file)?, of.offset));
        row.digest.clone_from(&said.rows);
        for (path, lo) in said.rows.iter().filter_map(|of| place(&of)) {
            row.subjects.extend(self.enclosing(&path, lo));
        }
        let first = of_name().find_map(|of| place(&&**of));
        row.at = first.map(|(path, lo)| self.at(&path, lo));
        row.near.extend(refusal.iter().flat_map(|refusal| &refusal.movers));
        let names: Vec<_> = of_name().take(3).map(|of| format!("`{}`", of.name)).collect();
        let more = if of_name().count() > names.len() { ", ..." } else { "" };
        let beside = match spelled {
            0 => String::new(),
            n => format!(", and {n} by a text spelled in the source,"),
        };
        row.message = format!(
            "{} row(s) of the reader differ by a name's text{beside} alone: {}{more}",
            of_name().count(),
            names.join(", ")
        );
        if refusal.is_some_and(|refusal| refusal.over_records) {
            row.message.push_str(RECORDS_ACCEPT);
        }
        let mut evidence = Encoder::new();
        evidence.count(rows.len());
        for of in rows.iter() {
            evidence.str(&of.name).bytes(self.root.shown(&of.file)).uv(of.offset);
        }
        row.evidence = evidence.into_bytes();
        Some(row)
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
            row.equal = about.equal;
            let what = about.message.split_once(": ").map_or("", |(_, what)| what);
            let finding = Some(digest::Finding::new(&about.kind, what));
            row.finding = finding.filter(|_| reason != "diagnostic");
        }
        row.sites = sites.iter().copied().cloned().collect();
        let ladders = &self.p.ladders.sites;
        row.subjects = sites
            .iter()
            .filter_map(|at| ladders.get(at))
            .flat_map(|l| &*l.subjects)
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
        if let Some((name, nominees)) = place.as_ref().and_then(|at| self.turns(reason, at, sites))
        {
            // That the old nomination is gone and that the new one is there is one cause.
            row.kind = DIRECTIVE.into();
            row.nominees = nominees;
            place = place.map(|(path, _)| (path, name));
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
            let (name, kind) = (about.name.clone(), about.whole);
            let told = Told { name, kind, read_only, of, keyless: false };
            row.told = Some((key, told));
            row.enclosing.insert(key);
        }
        if reason == issues::SPLIT {
            row.subjects.append(&mut row.enclosing);
        }
        // Not what is around the reader: that is of the plan, and the class is in
        // the id.
        let nothing = row.at.is_none() && row.subjects.is_empty() && row.enclosing.is_empty();
        if nothing || matches!(reason, NO_VERDICT | "map_failed") {
            row.class = Class::Unattributed;
        }
        if reason == NO_VERDICT {
            row.message = self.root.without(&row.message);
            let track = self.basis.tracks.iter().find(|t| t.observer == reader);
            row.at = track.map(|t| At::File(self.root.shown(&t.main_path).to_vec()));
        }
        let refusal = self.m.verdict.emitted.get(&reader);
        if reason == "diagnostic" {
            row.error = about.map(|about| about.number);
            if let Some(notes) = row.error.and_then(|number| self.m.notes.get(&(reader, number))) {
                row.take_notes(notes);
            }
            if !nothing {
                row.class = Class::Spelling;
            }
        } else if let Some(refusal) = refusal.filter(|_| reason == "unverified" && about.is_none())
        {
            self.compiled(&mut row, refusal, index.mains.get(&reader).copied());
        }
        if let Some(said) =
            refusal.filter(|_| reason == "unverified").and_then(|r| r.digest.as_ref())
        {
            self.by_digest(&mut row, said);
        }
        // The first error alone has what is around its reader's errors.
        if row.error.is_none_or(|number| number == 0) {
            row.near.extend(near);
        }
        row
    }

    /// Where a finding at `at` is of a directive whose name is one of `sites`: the place of the
    /// name, and the namespaces that the readers find by it in the source.
    fn turns(
        &self,
        reason: &str,
        (path, lo): &(Vec<u8>, u64),
        sites: &[&Site],
    ) -> Option<(u64, BTreeSet<String>)> {
        let at = proposals::name_of_directive(self.table, path, *lo);
        let at = at.filter(|at| reason == "finding" && sites.contains(&at))?;
        let name = coordinates(&at).1;
        let paths = self.p.survey.directives.get(&(path.clone(), *lo));
        let nominees = paths.into_iter().flatten().map(|path| MigrateRule::format_path(path));
        Some((name, nominees.collect()))
    }

    /// The namespaces that have these entities, by their names.
    fn spaces_of(&self, subjects: &BTreeSet<Digest>) -> BTreeSet<String> {
        let names = subjects.iter().filter_map(|key| self.name(key));
        names
            .filter_map(|name| {
                let path = name.split(['(', '<']).next()?;
                Some(path.rsplit_once("::")?.0.to_owned())
            })
            .collect()
    }

    /// An entity that a reader finds in another way because a directive names another
    /// namespace is no cause of its own: its item comes after that of the directive. The
    /// readers, the file and the namespace of the entity say so.
    fn after_directives(&self, items: &mut [Item]) {
        let mut roots = Vec::new();
        for item in items.iter().filter(|item| item.row.kind == DIRECTIVE) {
            if let Some(At::Offset(path, lo)) = &item.row.at {
                let nominees = item.row.nominees.clone();
                roots.push((path.clone(), *lo, item.readers.clone(), nominees, item.id.clone()));
            }
        }
        for item in items.iter_mut() {
            let Some(At::Offset(file, at)) = &item.row.at else { continue };
            if item.row.class != Class::Proof || item.not_parsed || item.row.kind == DIRECTIVE {
                continue;
            }
            let spaces = self.spaces_of(&item.subjects);
            let root = roots.iter().find(|(path, lo, readers, nominees, _)| {
                path == file
                    && lo < at
                    && item.readers.is_subset(readers)
                    && !nominees.is_disjoint(&spaces)
            });
            if let Some((.., id)) = root {
                item.after = Some(id.clone());
            }
        }
        in_order(items);
    }

    /// What the outcome digest says of the reader of `row`: its rows are evidence,
    /// and their entities subjects. Where the digest is what refuses the reader, the
    /// item is of the first one.
    fn by_digest(&self, row: &mut Row, said: &Digested) {
        if let Some(refusal) = said.refused_move() {
            if let Some(kind) = said.kind {
                self.refused_move(row, said, (kind.name(), refusal));
            }
            return;
        }
        let place = |of| self.before(of);
        for (path, lo) in said.rows.iter().filter_map(place) {
            row.subjects.extend(self.enclosing(&path, lo));
        }
        row.digest.clone_from(&said.rows);
        let Some(kind) = said.kind else { return };
        row.class = Class::Proof;
        row.kind = kind.name().into();
        row.equal = false;
        if row.at.is_none() {
            row.at = said.rows.iter().find_map(place).map(|(path, lo)| self.at(&path, lo));
        }
        // The digest is the cause, not that the compiled code was not compared.
        row.said = None;
        if said.rows.is_empty() {
            row.no_digest = Some(self.root.without(&said.reason));
        }
    }

    /// The place of a row of the digest before the edits.
    fn before(&self, of: &OutcomeRow) -> Option<(Vec<u8>, u64)> {
        let added = of.verdict == RowVerdict::Added;
        let before = |lo| if added { blame::before(self.image.0, &of.file, lo) } else { lo };
        (!of.file.is_empty()).then(|| (of.file.clone(), before(of.offset)))
    }

    /// The key of an entity that no table has: of its name and its file.
    fn keyless(&self, of: &OutcomeRow) -> Digest {
        let mut row = Encoder::new();
        row.str(&of.name).bytes(self.root.shown(&of.file));
        tagged_digest("slip.control.keyless.v1", row.as_bytes())
    }

    /// The front end refuses the move of the source (WP-1047): the item is of the
    /// declaration that the refusal names. Two that collide are a conflict if the incoming
    /// one moves, as they are where an error of the image names both. What does not move has
    /// neither a rename nor a stay, so its collision is a gap.
    fn refused_move(&self, row: &mut Row, said: &Digested, (kind, refusal): (&str, &str)) {
        (row.class, row.kind, row.equal, row.said) = (Class::Proof, kind.into(), false, None);
        row.message = self.root.without(&row.message);
        row.no_digest = Some(self.root.without(&said.reason));
        row.digest.clone_from(&said.rows);
        // Only the comparison of the compiled code gives such a row a place before.
        row.at = None;
        let mut named = said.rows.iter().map(|of| self.of_refusal(of));
        let Some((first, at, told)) = named.next() else { return };
        (row.at, row.told) = (at, Some((first, told)));
        row.subjects.insert(first);
        let Some((other, at, beside)) = named.next().filter(|(other, ..)| *other != first) else {
            return;
        };
        row.declared = at;
        if refusal.starts_with("DestinationCollision") && self.image.1.contains(&first) {
            row.class = Class::Declaration;
            row.rivals = BTreeSet::from([first, other]);
        }
        let Told { name, kind, read_only, keyless, .. } = beside;
        row.met.insert(other, Met { name, kind, read_only, keyless });
    }

    /// The key and the place of a declaration that a refusal names, with what is known of
    /// it. The front end gives its name and its place, and the plan has the key of what it
    /// lists. Another one has none.
    fn of_refusal(&self, of: &OutcomeRow) -> (Digest, Option<At>, Told) {
        let at = (!of.file.is_empty()).then(|| self.at(&of.file, of.offset));
        let mut movers = self.enclosing(&of.file, of.offset);
        let mover = movers.pop_first().filter(|_| movers.is_empty());
        let known = mover.or_else(|| self.table.named(&of.name, &of.file));
        let key = known.unwrap_or_else(|| self.keyless(of));
        let told = Told {
            name: of.name.clone(),
            read_only: !self.basis.request.1.ownership.is_owned(&of.file),
            keyless: known.is_none(),
            ..Told::default()
        };
        (key, at, told)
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
            if refusal.digest.as_ref().is_some_and(|said| said.kind.is_some()) {
                // The item gets the kind of the digest, and lists units (WP-953).
                let named = refusal.movers.iter().filter_map(|key| self.name(key));
                let named: BTreeSet<_> = named.chain(refusal.nameless.iter().cloned()).collect();
                let first: Vec<_> = named.iter().take(SymbolList::MOST).cloned().collect();
                row.message.push_str(&symbols_text(named.len() as u64, "named", &first));
            } else {
                let SymbolList { differ, count, first } = &refusal.symbols;
                let what = if *differ { "differ" } else { "named" };
                row.message.push_str(&symbols_text(*count, what, first));
                row.symbols_differing = differ.then_some(*count);
            }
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

    /// A row for each refused reader whose outcome digest is not equal, or whose
    /// cross-check refuses it, and of which none of `rows` has the digest: verify
    /// has undecided rows of its own there, and they stay beside this one.
    fn digest_rows(&self, refused: &BTreeSet<Digest>, rows: &[Row]) -> Vec<Row> {
        let has = |row: &&Row| !row.digest.is_empty() || row.no_digest.is_some();
        let told: BTreeSet<_> = rows.iter().filter(has).filter_map(|row| row.reader).collect();
        let row = |reader: &Digest| {
            let said = self.m.verdict.emitted.get(reader)?.digest.as_ref()?.beside()?;
            let mut row = Row::new(Some(*reader), Class::Proof, "");
            row.message = said.words();
            self.by_digest(&mut row, &said);
            Some(row)
        };
        refused.difference(&told).filter_map(row).collect()
    }

    /// WP-992: a row for each unit that the plan was made without. A reader whose
    /// survey was refused has it instead of the row that says it has no plan.
    fn add_plan_gaps(&self, rows: &mut Vec<Row>) {
        for gap in self.basis.plan_gaps {
            let mut row = Row::new(None, Class::Plan, gap.word());
            row.at = match &gap.place {
                Some((path, offset)) => Some(self.at(path, *offset)),
                None => gap.file.as_ref().map(|path| At::File(self.root.shown(path).to_vec())),
            };
            row.message = self.root.without(&gap.words);
            if gap.kind.is_reader() {
                row.reader = self.refused().contains(&gap.what).then_some(gap.what);
                rows.retain(|row| row.reader != Some(gap.what) || row.kind != "map_failed");
            } else {
                row.subjects.insert(gap.what);
            }
            rows.push(row);
        }
    }

    /// How many readers are known to read the file of a unit without a plan.
    fn file_readers(&self, row: &Row) -> Option<(&'static str, Value)> {
        let at = row.at.as_ref().filter(|_| row.class == Class::Plan);
        let Some(At::File(path) | At::Offset(path, _)) = at else { return None };
        let path = self.root.whole(path);
        let readers = self.basis.tracks.iter().filter(|t| t.inputs.contains(&path));
        Some(("file_readers", json_u64(readers.count() as u64)))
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
        if let Some(space) = self.space(key) {
            return Some(space.name.clone());
        }
        let found = self.m.found.iter().filter(|f| f.after == *key && !f.name.is_empty());
        found.map(|f| f.name.clone()).min().or_else(|| {
            // Entities of several files with one key have one name.
            let all = self.table.locals(key).map(|unit| self.table.label(&unit));
            let names: BTreeSet<_> = all.collect();
            names.first().copied().flatten().filter(|_| names.len() == 1).map(Into::into)
        })
    }

    /// The fold of the owned lists found the key of a mover on an entity that no
    /// edit made.
    fn merged(&self, issue: &Issue) -> Option<Row> {
        let Source::Made { file, key } = &issue.source else { return None };
        let mover = self.unit_of(None, *key);
        if issue.cause != "ownership_merge" || !self.image.1.contains(&mover) {
            return None;
        }
        let word = |field| issue.evidence.get(field).and_then(Value::as_str);
        let other = word("key").and_then(Digest::from_hex)?;
        let mut row = Row::new(None, Class::Declaration, issue.cause);
        row.message = issue_text(issue);
        row.subjects.insert(mover);
        let name = word("name").unwrap_or_default().to_owned();
        let kind = self.table.kind(key);
        row.met.insert(other, Met { name, kind, read_only: true, keyless: false });
        row.rivals = BTreeSet::from([mover, other]);
        let declared = self.p.survey.declared(file).filter(|m| m.key == mover);
        row.at = declared.map(|m| m.lo).min().map(|lo| self.at(file, lo));
        // No reader is in the item, so nothing else says where the other one is (WP-1129).
        if let Some((file, line, column)) = place_of(issue.evidence.get("fixed")) {
            let file = self.root.shown(file.as_bytes());
            let (name, shown) = (word("name").unwrap_or_default(), String::from_utf8_lossy(file));
            row.message = format!("{}: `{name}` is declared in {shown} too", issue.cause);
            row.declared = Some(At::Line(file.to_vec(), line, column));
        }
        Some(row)
    }

    /// What holds back the image and no reader's item has. `accepted`: every reader
    /// accepts it.
    fn others(&self, items: &[&Item], unparsed: bool, accepted: bool) -> Vec<Row> {
        let mut out = self.reasons(items, unparsed, accepted);
        if accepted {
            return out;
        }
        out.extend(self.open_places(items, unparsed));
        // A reader without a survey refuses each image, and its item says so.
        if items.is_empty() && out.is_empty() && self.basis.refused_surveys.is_empty() {
            out.push(Row::new(None, Class::Unattributed, "not_publishable"));
        }
        out
    }

    /// The issues of the image among them.
    fn reasons(&self, items: &[&Item], unparsed: bool, accepted: bool) -> Vec<Row> {
        if accepted {
            return Vec::new();
        }
        let image = self.image.0;
        // A key that can be of several files is that of an item at the same place.
        let has = |key: Digest, at: Option<&At>| {
            let unit = self.unit_of(None, key);
            let all = self.candidates(key);
            let named = |i: &&Item| {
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
            if unseen && unparsed {
                continue;
            }
            // Two readers can see one declaration each, and both parse.
            if let Some(row) = self.merged(issue) {
                let same = |i: &&Item| {
                    i.row.class == Class::Declaration && !i.subjects.is_disjoint(&row.subjects)
                };
                out.extend((!items.iter().any(same)).then_some(row));
                continue;
            }
            let shown = place.as_ref().map(|(at, _)| at);
            if key.is_some_and(|key| has(key, shown)) {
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
        out
    }

    /// WP-980. The `stay` line of each mover that stays for an opening and that a line
    /// can name.
    fn kept(&self) -> BTreeMap<Digest, String> {
        let movers = self.p.trace.gaps.values().flat_map(|gap| &gap.movers);
        let movers = movers.chain(self.splits().flat_map(|split| &split.kept)).copied();
        resolutions::stay_lines(&movers.collect(), &self.plan.pin_names)
    }

    /// WP-980. The openings that are not written, each with the movers that stay for
    /// it and what the planner says of it. A mover that no line can name is no entity of
    /// the item.
    fn openings(&self) -> Vec<Row> {
        let lines = self.kept();
        let gaps = self.p.trace.gaps.iter().map(|((path, lo), gap)| {
            let mut row = Row::new(None, Class::Spelling, NOT_WRITTEN);
            row.at = Some(self.at(path, *lo));
            row.message = self.root.without(&gap.message());
            row.holders = Some((path.clone(), gap.holders.clone()));
            row.subjects.extend(gap.movers.iter().filter(|key| lines.contains_key(key)));
            if row.subjects.is_empty() {
                row.message.push_str("; no `stay` line can name what stays for it");
            }
            let mut said = Encoder::new();
            for reason in gap.reasons() {
                said.str(reason);
            }
            row.evidence = said.into_bytes();
            row
        });
        gaps.chain(self.splits().map(|split| self.split(split))).collect()
    }

    /// A row for each reader of `refused` that needs an edit at a place which keeps its
    /// text, because another reading of the place wants other text (WP-1055).
    fn clashes(&self, refused: &BTreeSet<Digest>) -> Vec<Row> {
        let mut texts = self.texts();
        let mut out = Vec::new();
        for (site, clash) in &self.p.clashes {
            let (path, lo, ..) = coordinates(site);
            let mut wants = Vec::new();
            for wanted in clash.keys() {
                let text = wanted.text.as_deref().map(|text| String::from_utf8_lossy(text).into());
                let text: Option<String> = text.or_else(|| texts.spelling(site, &Rung::Base));
                let text = text.as_deref().unwrap_or("?");
                wants.push(match wanted.part {
                    Part::Holds => {
                        format!(
                            "{} stays `{text}`, since a reader declares or pastes the name, or \
                             finds a local one",
                            wanted.name
                        )
                    }
                    Part::Compared | Part::Edits => format!("{} needs `{text}`", wanted.name),
                });
            }
            wants.sort();
            wants.dedup();
            let mut row = Row::new(None, Class::Spelling, READ_TWO_WAYS);
            row.at = Some(self.at(path, lo));
            row.message = format!(
                "one place of a macro is read as entities that need different text, so it keeps \
                 its own: {}",
                wants.join("; ")
            );
            row.subjects = clash.keys().map(|wanted| wanted.unit).collect();
            row.clash = Some(site.clone());
            let mut said = Encoder::new();
            for want in &wants {
                said.str(want);
            }
            row.evidence = said.into_bytes();
            let needs = clash.iter().filter(|(wanted, _)| wanted.edits);
            let needs: BTreeSet<_> = needs.flat_map(|(_, readers)| readers).collect();
            for reader in needs.into_iter().filter(|reader| refused.contains(reader)) {
                // One row can tell of one entity.
                for wanted in clash.keys() {
                    let told = Told { name: wanted.name.clone(), ..Told::default() };
                    let told = Some((wanted.unit, told));
                    out.push(Row { reader: Some(*reader), told, ..row.clone() });
                }
            }
        }
        out
    }

    /// The texts that the readings of an item's place want, and how many readers have each.
    fn texts_wanted(
        &self,
        item: &Item,
        texts: &mut Texts<'_>,
    ) -> Option<Vec<(&'static str, Value)>> {
        let site = item.row.clash.as_ref()?;
        let clash = self.p.clashes.get(site)?;
        let readers: BTreeSet<_> = clash.values().flatten().collect();
        let one = |(wanted, readers): (&Wanted, &BTreeSet<Digest>)| {
            let own = || texts.spelling(site, &Rung::Base);
            let written = wanted.text.as_deref();
            let written = written.map(|text| String::from_utf8_lossy(text).into_owned());
            json_obj(vec![
                ("entity", Value::Str(wanted.name.clone())),
                ("text", or_null(written.or_else(own).as_deref())),
                ("edit", Value::Bool(wanted.edits)),
                ("readers", json_u64(readers.len() as u64)),
            ])
        };
        let wanted = Value::Array(clash.iter().map(one).collect());
        Some(vec![("read_by", json_u64(readers.len() as u64)), ("texts", wanted)])
    }

    fn kind(&self, key: &Digest) -> Option<KeyKind> {
        let resident = || self.table.resident(key).map(|(kind, _)| kind);
        let space = || self.space(key).map(|_| KeyKind::Namespace);
        self.table.kind(key).or_else(resident).or_else(space)
    }

    /// The entities that the resolutions of an item are about: its subjects and
    /// what they collide with, and where none of them moves, the movers around the
    /// place too. Beside them are the movers that the notes of an error name (WP-1134).
    fn sides(
        &self,
        item: &Item,
        names: &Names,
        told: &BTreeMap<Digest, Told>,
    ) -> (Vec<Side>, Vec<Side>) {
        // What stays for an opening is to move, though not in this image.
        let kept = is_of_kept(&item.row.kind);
        let moves = |key: &&Digest| kept || self.image.1.contains(key) || self.space(key).is_some();
        let around = item.enclosing.iter().filter(moves);
        let around = around.filter(|_| !item.subjects.iter().any(|key| moves(&key)));
        let side = |key: &Digest| {
            let own = self.table.names.get(key).map(|(_, name)| resolutions::path_of(name));
            let met = item.met.get(key);
            let label = self.name(key).or_else(|| met.map(|met| met.name.clone()));
            let resident = || names.resident(key, label.as_deref()?);
            // No line of the steps file binds a namespace without a unit (WP-997).
            let empty = self.space(key).is_some_and(|space| space.units.is_empty());
            Side {
                key: *key,
                path: own.unwrap_or_else(resident),
                kind: self.kind(key).or_else(|| met?.kind),
                moves: moves(&key),
                rival: item.rivals.contains(key),
                owned: self.side(key, met, told.get(key)).1,
                label: label.filter(|_| !empty),
            }
        };
        let mut subjects: Vec<_> = item.subjects.iter().collect();
        if item.digest.is_some() {
            // The key of a file-local one depends on where the tree is.
            subjects.sort_by_cached_key(|key| self.subject_order(item, key));
        }
        let sides = subjects.into_iter().chain(item.met.keys()).chain(around).map(side).collect();
        (sides, item.noted.iter().map(side).collect())
    }

    /// In an item of the digest the subjects of the witness are first: the first step that is
    /// proposed is of one, if a step is proposed for any. Else it can be of another reader's.
    fn subject_order(&self, item: &Item, key: &Digest) -> (bool, Digest) {
        let of_other = item.digest.is_some() && !item.row.subjects.contains(key);
        (of_other, self.without_root(key))
    }

    /// Whether an item of no reader is about a place that only readers without a verdict
    /// read: nobody saw what is there, so no step comes from it (WP-1083).
    fn unheard(&self, item: &Item) -> bool {
        let at = item.row.at.as_ref();
        let at = at.filter(|_| item.readers.is_empty() && item.row.class == Class::Proof);
        let Some(At::Offset(path, _)) = at else { return false };
        let (path, verdict) = (self.root.whole(path), &self.m.verdict);
        let lost = |id| verdict.missing.contains(id) || verdict.no_pre_image.contains(id);
        let mut readers = self.basis.tracks.iter().filter(|t| t.inputs.contains(&path)).peekable();
        readers.peek().is_some() && readers.all(|t| lost(&t.observer))
    }

    /// Whether nothing is proposed for an item, and what the tool has no answer for if there
    /// is no step.
    fn stuck(&self, item: &Item) -> (bool, &'static str) {
        if self.unheard(item) {
            return (true, GAP_OF_NO_VERDICT);
        }
        (item.row.stuck(), item.row.gap())
    }

    /// What `of` has for the place of an item, or for the callee where the place is in the
    /// arguments of a dependent call (WP-1038).
    fn of_place<'o, T>(&self, item: &Item, of: &'o BTreeMap<Site, T>) -> BTreeMap<&'o Site, &'o T> {
        let at = item.row.at.as_ref().filter(|_| item.row.class != Class::Plan);
        // Those of the findings that an item of the digest has are of it too (WP-1084).
        let records = item.row.cause.iter().flat_map(|cause| &cause.records);
        let places: BTreeSet<_> =
            at.into_iter().chain(records.filter_map(|f| f.at.as_ref())).collect();
        let mut out = BTreeMap::new();
        for at in places {
            let At::Offset(path, lo) = at else { continue };
            let path = self.root.whole(path);
            let mut here: Vec<_> = of.iter().filter(|(at, _)| covers(at, &path, *lo)).collect();
            if here.is_empty() {
                let callee = self.p.survey.call_around(&path, *lo);
                here.extend(callee.and_then(|at| of.get_key_value(at)));
            }
            out.extend(here);
        }
        out
    }

    /// The spellings that no judgment has refused and the image does not have (WP-1122).
    fn untried(&self, item: &Item) -> Vec<String> {
        let mut out = Vec::new();
        for text in self.of_place(item, &self.untried.at).into_values().flatten() {
            let text = String::from_utf8_lossy(text).into_owned();
            if !out.contains(&text) {
                out.push(text);
            }
        }
        out
    }

    /// The steps of an item, and what of the tool has no answer if there is none.
    fn steps(
        &self,
        item: &Item,
        rules: &Rules<'_>,
        cause: &Cause<'_>,
        untried: &[String],
    ) -> (Vec<Resolution>, &'static str) {
        let (stuck, gap) = self.stuck(item);
        let goes_on = self.untried.goes_on && !untried.is_empty();
        let rerun = goes_on.then(|| resolutions::rerun(untried, self.untried.judges));
        let mut steps: Vec<_> = rerun.into_iter().collect();
        if !stuck {
            steps.extend(rules.of(cause));
            rules.add_noted(cause, &mut steps);
        }
        (steps, gap)
    }

    /// The spellings that the search judged.
    fn tried(&self, item: &Item, texts: &mut Texts<'_>) -> Vec<(String, Refuted)> {
        let mut out = Vec::new();
        for (at, forms) in self.of_place(item, self.tried) {
            for ((rung, companion), by) in forms {
                let mut text = texts.spelling(at, rung).unwrap_or_else(|| "?".into());
                if let Some(more) = companion.as_ref().and_then(|rung| texts.spelling(at, rung)) {
                    text = format!("{text}; {}", more.trim().trim_end_matches(';'));
                }
                out.push((text, by.clone()));
            }
        }
        out
    }

    /// What the front end says at the place of a `spelling` item in the last image that
    /// asked there.
    fn front_end_words(&self, item: &Item) -> Option<Vec<Value>> {
        let of = self.front_end.filter(|_| item.row.class == Class::Spelling)?;
        let row = &item.row;
        let place = match &row.at {
            Some(At::Offset(path, lo)) => Some((self.root.whole(path), *lo)),
            _ => None,
        };
        let here = |at: &Site| {
            row.sites.contains(at) || place.as_ref().is_some_and(|(path, lo)| covers(at, path, *lo))
        };
        let words = of.last_words(here, place.as_ref());
        Some(words.into_iter().map(|word| Value::Str(word.into())).collect())
    }

    /// Whether the plan or the image lists an entity, and on which side.
    fn listed(&self, key: &Digest) -> Option<&'static str> {
        let stays = || {
            let lines = self.plan.bindings.iter().filter(|b| b.entry.kind == PolicyKind::Stay);
            self.owned.contains(key) || lines.flat_map(|b| &b.units).any(|unit| unit == key)
        };
        if self.basis.plan_gaps.iter().any(|gap| gap.what == *key) {
            // The plan is made as if it stayed.
            Some("stays")
        } else if self.image.1.contains(key) || self.space(key).is_some() {
            Some("moves")
        } else if self.table.resident(key).is_some() {
            Some("destination")
        } else {
            stays().then_some("stays")
        }
    }

    /// The side of an entity, and whether it is known to be owned. What no list
    /// has is on the side of what it is made from, if a record says so.
    fn side(&self, key: &Digest, met: Option<&Met>, told: Option<&Told>) -> (&'static str, bool) {
        if let Some(side) = self.listed(key) {
            return (side, true);
        }
        if met.is_some_and(|met| met.read_only) {
            return ("read_only", false);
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

    fn entity(
        &self,
        key: &Digest,
        (role, met): (&str, Option<&Met>),
        told: &BTreeMap<Digest, Told>,
    ) -> Value {
        let told = told.get(key);
        let kind =
            self.kind(key).or(met.and_then(|met| met.kind)).or(told.and_then(|told| told.kind));
        let (side, owned) = self.side(key, met, told);
        let mut names = met.map(|met| &met.name).into_iter().chain(told.map(|told| &told.name));
        let own = move || names.find(|name| !name.is_empty()).cloned();
        // The key of the plan for an entity that is local to a file has the whole
        // path in it. That of verify is without it.
        let local = self.table.local(key);
        let name = self.name(key).or_else(own);
        let apart = self.is_apart(key);
        let keyless = met.map(|met| met.keyless).or(told.map(|told| told.keyless));
        let key = local.map_or(key, |(raw, _)| raw).to_string();
        let key = Some(key).filter(|_| keyless != Some(true));
        let mut fields = vec![
            ("name", or_null(name.as_deref())),
            ("kind", or_null(kind.map(KeyKind::name))),
            ("key", or_null(key.as_deref())),
            ("role", Value::Str(role.into())),
            ("side", Value::Str(side.into())),
            // No record says that an entity is not owned.
            ("owned", if owned { Value::Bool(true) } else { Value::Null }),
        ];
        fields.extend(local.map(|(_, file)| ("local_to", text(file))));
        fields.extend(apart.then_some(("local_to", Value::Null)));
        json_obj(fields)
    }

    /// How many uses `item` has, and where the first of them are.
    fn uses(&self, item: &Item, texts: &mut Texts<'_>) -> Vec<(&'static str, Value)> {
        if item.uses.is_empty() {
            return Vec::new();
        }
        let first = item.uses.iter().take(NAMED);
        let first = first.map(|at| place(Some(at), None, &self.root, texts)).collect();
        vec![("uses", json_u64(item.uses.len() as u64)), ("used_at", Value::Array(first))]
    }

    /// WP-1054. How many declarations hold the opening that `item` is of, and what is
    /// known of the first of them.
    fn held_by(&self, item: &Item, texts: &mut Texts<'_>) -> Vec<(&'static str, Value)> {
        let Some((path, holders)) = &item.row.holders else { return Vec::new() };
        let first = holders.iter().take(HOLDERS).map(|of| {
            let at = |path: &[u8], lo| At::Offset(self.root.shown(path).to_vec(), lo);
            let own = of.key.and_then(|key| self.table.declared(&key));
            let own = own.filter(|(file, lo)| (*file, *lo) != (path.as_slice(), of.lo));
            let mut fields = vec![
                ("name", Value::Str(of.name.clone())),
                ("place", place(Some(&at(path, of.lo)), None, &self.root, texts)),
                ("why", Value::Str(self.root.without(&of.why))),
                ("through", or_null(of.through.as_deref())),
            ];
            fields.extend(own.map(|(file, lo)| {
                ("declaration", place(Some(&at(file, lo)), None, &self.root, texts))
            }));
            json_obj(fields)
        });
        let first = first.collect();
        vec![("holders", json_u64(holders.len() as u64)), ("held_by", Value::Array(first))]
    }

    /// The readers of an item, with what each says where the item is of many errors.
    fn readers_of(&self, item: &Item, name: &dyn Fn(&Digest) -> String) -> Value {
        if let Some(open) = &item.row.open {
            return self.read_by(open);
        }
        let mut named: Vec<_> = item.readers.iter().map(|id| (name(id), *id)).collect();
        named.sort();
        let all = named.iter().map(|(main, _)| Value::Str(main.clone())).collect();
        named.truncate(NAMED);
        let witness = item.witness.as_ref().map(name);
        let first = named.iter().map(|(main, _)| Value::Str(main.clone())).collect();
        let mut readers = vec![
            ("count", json_u64(item.readers.len() as u64)),
            ("first", Value::Array(first)),
            ("witness", or_null(witness.as_deref())),
            ("all_readers", Value::Array(all)),
        ];
        if !item.said.is_empty() {
            let more = item.witness.filter(|id| named.iter().all(|(_, other)| other != id));
            named.extend(more.map(|id| (name(&id), id)));
            let said = named.into_iter().map(|(main, id)| {
                let line = item.said.get(&id).map(String::as_str);
                json_obj(vec![("reader", Value::Str(main)), ("first_error", or_null(line))])
            });
            readers.push(("named", Value::Array(said.collect())));
        }
        json_obj(readers)
    }

    /// The item, and what can be done about it.
    fn item(
        &self,
        (item, waived, left_out, unchecked): (&Item, bool, &LeftOut, bool),
        name: &dyn Fn(&Digest) -> String,
        told: &BTreeMap<Digest, Told>,
        texts: &mut Texts<'_>,
        rules: &Rules<'_>,
    ) -> (Value, Vec<Resolution>) {
        let at = place(item.row.at.as_ref(), item.row.image.as_ref(), &self.root, texts);
        let declared = item.row.declared.as_ref();
        let declared = declared.map(|at| place(Some(at), None, &self.root, texts));
        let witness = item.witness.as_ref().map(name);
        let in_order = |keys: &BTreeSet<Digest>, role: &'static str| {
            let mut keys: Vec<_> = keys.iter().copied().collect();
            keys.sort_by_cached_key(|key| self.subject_order(item, key));
            keys.into_iter().map(move |key| (key, (role, None)))
        };
        let around = in_order(&item.enclosing, "enclosing").chain(in_order(&item.near, "near"));
        let met = item.met.iter().map(|(key, met)| (*key, ("other", Some(met))));
        // One that is around the place too is told as that.
        let noted = item.noted.difference(&item.enclosing).copied().collect();
        let listed = in_order(&item.subjects, "subject").chain(met);
        let listed = listed.chain(in_order(&noted, "subject"));
        let entities = listed.chain(around.take(AROUND));
        let entities = entities.map(|(key, role)| self.entity(&key, role, told)).collect();
        let omitted = (item.enclosing.len() + item.near.len()).saturating_sub(AROUND);
        let evidence = item.evidence();
        // No spelling of one place ends an item of many (WP-1133).
        let (tried, untried) = match item.row.open {
            Some(_) => (Vec::new(), Vec::new()),
            None => (self.tried(item, texts), self.untried(item)),
        };
        let held = self.held_by(item, texts);
        let class = item.row.class.name();
        let (sides, noted) = self.sides(item, rules.names, told);
        let cause =
            Cause { id: &item.id, class, sides, noted, evidence: &evidence, equal: item.equal };
        let (resolutions, gap) = self.steps(item, rules, &cause, &untried);
        let evidence = with_digest(Value::Str(evidence), &item.row.digest);
        let mut fields = vec![
            ("id", Value::Str(item.id.clone())),
            ("class", Value::Str(class.into())),
            ("kind", Value::Str(item.row.kind.clone())),
            ("label", Value::Str(item.row.class.label().into())),
            ("state", Value::Str(if waived { "waived" } else { "open" }.into())),
            ("order", json_u64(if item.after.is_some() { 2 } else { 1 })),
        ];
        fields.extend(item.after.clone().map(|id| ("after", Value::Str(id))));
        let report = resolutions::to_file(class).then(|| {
            let at = item.row.at.is_some().then_some(&at);
            let unit = item.subjects.first().filter(|_| class == PLAN);
            let of = (at, unit.and_then(|key| self.name(key)));
            report(item, of, witness.as_deref(), (&tried, &untried), name)
        });
        let report = report.map(|text| text + &held_text(&held));
        let tried = tried.into_iter().map(|(text, by)| by.json(text, name));
        fields.extend([
            ("blocks", Value::Str(if item.not_parsed { "not_parsed" } else { "refused" }.into())),
            ("readers", self.readers_of(item, name)),
        ]);
        let uncertified = item.witness.and_then(|id| left_out.rows.get(&id));
        fields.extend(uncertified.map(|n| ("equal_uncertified_rows", json_u64(*n))));
        fields.push(("place", at));
        fields.extend(self.file_readers(&item.row));
        fields.extend(item.row.open.iter().flat_map(|open| slots::fields(open, texts)));
        fields.extend(declared.map(|at| ("declaration", at)));
        fields.extend(self.opened(item));
        fields.extend(self.texts_wanted(item, texts).into_iter().flatten());
        fields.extend(self.uses(item, texts));
        fields.extend(held);
        fields.extend(item.row.symbol_fields());
        fields.push(if item.said.is_empty() {
            ("message", Value::Str(item.row.message.clone()))
        } else {
            ("causes", Value::Str(NOT_APART.into()))
        });
        fields.extend(item.digest.iter().flat_map(|of| of.fields(&self.root, texts)));
        fields.extend(item.unchecked(unchecked));
        fields.extend([
            ("entities", Value::Array(entities)),
            ("entities_omitted", json_u64(omitted as u64)),
            ("evidence", evidence),
            ("tried", Value::Array(tried.collect())),
            (UNTRIED, Value::Array(untried.into_iter().map(Value::Str).collect())),
        ]);
        fields.extend(self.front_end_words(item).map(|words| ("front_end", Value::Array(words))));
        fields.extend(steps_of(&resolutions, gap));
        fields.extend(item.row.keys.map(|keys| {
            let [rule, image] = keys.map(|key| Value::Str(key.to_string()));
            ("keys", json_obj(vec![("rule", rule), ("image", image)]))
        }));
        fields.extend(report.map(|text| ("report", Value::Str(text))));
        (json_obj(fields), resolutions)
    }

    fn header(&self, Causes { refused, items, over, .. }: &Causes) -> Vec<(&'static str, Value)> {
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
        let mut fields = vec![
            ("version", json_u64(1)),
            ("owned", count(self.owned.len())),
            ("proposed", count(self.proposed.len())),
            ("declared_stays", count(Share::of(self.plan).declared)),
            ("readers", readers),
            // `count` has the numbers of these.
            ("classes", Value::Null),
            ("conflict", Value::Null),
            ("gap", Value::Null),
            (NO_STEPS, Value::Null),
            (ALL_ITEMS, Value::Null),
            (ITEMS_UNTRIED, Value::Null),
        ];
        // The comparison counted those that verify accepts.
        let named = |id: &&Digest| self.m.verdict.over.get(id).is_some_and(|by| !by.by_records);
        let named = over.accepted.keys().filter(named).count();
        fields.extend(
            self.decided
                .over_names(named)
                .overruled(over.accepted.len() - named)
                .counts()
                .into_iter()
                .map(|(name, n)| (name, count(n))),
        );
        fields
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

    fn main(&self, id: &Digest) -> String {
        let track = self.basis.tracks.iter().find(|t| t.observer == *id);
        track.map_or_else(|| id.to_string(), |t| String::from_utf8_lossy(&t.main_path).into())
    }

    /// The findings of a reader that no row of the judge has. For a reader that
    /// verify rejects the judge lists only what rejects it.
    fn unlisted<'f>(&self, reader: Digest, all: &'f All) -> Vec<(usize, &'f Finding)> {
        let mut listed = BTreeMap::<Digest, usize>::new();
        for row in self.m.rows.of(reader).filter_map(|(.., about)| about?.row) {
            *listed.entry(row).or_default() += 1;
        }
        let mut out = Vec::new();
        for (n, f) in all.findings.iter().enumerate() {
            match listed.get_mut(&rows::finding(f, self.image.0)) {
                Some(left) if *left > 0 => *left -= 1,
                _ => out.push((n, f)),
            }
        }
        out
    }

    /// The readers that the records or a judge refuse.
    fn refused(&self) -> BTreeSet<Digest> {
        let verdict = &self.m.verdict;
        let mut refused = self.refused.clone();
        refused.extend(verdict.missing.iter().chain(&verdict.no_pre_image));
        refused.extend(verdict.unaccepted.iter().chain(self.m.unread.keys()));
        refused
    }

    /// The causes, with the lines `waivers` that the steps file has for them, and
    /// without the readers that the digest accepts, equal or for their texts.
    fn causes(
        &self,
        waivers: &[WaiverStep],
        Spoken { over, by_texts, image_refused }: Spoken,
    ) -> Result<Causes> {
        let name = |id: &Digest| self.main(id);
        let mut refused = self.refused();
        let texts = by_texts.readers();
        refused.retain(|reader| !over.is(*reader) && !texts.contains(reader));
        let by_digest = !over.accepted.is_empty() || !by_texts.is_empty();
        // Without a refused reader the list still says what is wrong with the image.
        let accepted = self.accepted || refused.is_empty() && by_digest && !image_refused;
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        let group_all = |all: &BTreeMap<Digest, All>| -> Result<Causes> {
            let mut rows = Vec::new();
            for id in &refused {
                rows.extend(self.rows(*id, &index, all.get(id))?);
            }
            rows.extend(self.digest_rows(&refused, &rows));
            rows.extend(self.clashes(&refused));
            self.add_plan_gaps(&mut rows);
            add_silent(&mut rows, &refused, &|id| self.m.unread.contains_key(id));
            let told = all_told(&rows);
            let locals = |rows: &mut [Row]| rows.iter_mut().for_each(|row| self.name_locals(row));
            locals(&mut rows);
            // After the rows that say nothing of their reader, so that one without a row left
            // gets none of these.
            let mut under_equal = self.under_an_equal_digest(&mut rows, &over, accepted);
            // They still say what an open place is of.
            let is_joined = self.joined_names(&over);
            // The findings that are in an item of the digest are still known.
            let findings = self.under_digest(&refused, &mut rows).map(|rows| group(rows, &name));
            let grouped = |rows| {
                let mut items = group(rows, &name);
                self.after_directives(&mut items);
                items
            };
            let items = grouped(rows.clone());
            // The items, with the reasons against the image that none of `seen` names.
            let with_others = |seen: &[&Item]| {
                let unparsed = seen.iter().any(|item| item.not_parsed);
                // A unit without a plan hides no reason that names it.
                let seen: Vec<_> =
                    seen.iter().copied().filter(|item| item.row.class != Class::Plan).collect();
                // None of these is about the image, so they change no other item.
                let mut others = if under_equal.ids.is_empty() {
                    self.others(&seen, unparsed, accepted)
                } else {
                    // What is left says why the image is refused.
                    let mut said = self.reasons(&seen, unparsed, accepted);
                    if !accepted {
                        said.extend(self.open_places(&seen, unparsed));
                    }
                    said
                };
                others.extend(self.openings());
                locals(&mut others);
                if others.is_empty() {
                    return None;
                }
                others.retain(|row| !has_own_item(row, &rows));
                let mut rows = rows.clone();
                rows.retain(|row| !is_joined(row));
                rows.extend(others);
                Some(grouped(rows))
            };
            let seen = || findings.as_ref().unwrap_or(&items).iter();
            let left_out = LeftOut::of(&items);
            // An item that is left out says nothing, so it hides no such reason.
            let listed = (!left_out.items.is_empty()).then(|| {
                let seen: Vec<_> = seen().filter(|item| left_out.lists(item)).collect();
                with_others(&seen)
            });
            let all = with_others(&seen().collect::<Vec<_>>());
            if all.is_some() {
                under_equal.extend(rows.iter().filter(|row| is_joined(row)).cloned());
            }
            Ok(Causes {
                refused: refused.clone(),
                items: all.unwrap_or(items),
                listed: listed.flatten(),
                left_out,
                under_equal,
                told,
                all: BTreeMap::new(),
                over: Overruled::default(),
                by_texts: waive::Accepted::default(),
                image_refused,
                unchecked: false,
            })
        };
        let mut all = BTreeMap::new();
        let mut causes = group_all(&all)?;
        // A waiver accepts readers, so all that speaks against these has to be there.
        let named = causes.items.iter().filter(|item| waivers.iter().any(|w| w.id == item.id));
        let named: BTreeSet<_> = named.flat_map(|item| &item.readers).copied().collect();
        if !named.is_empty() {
            for id in named {
                all.insert(id, self.all(id)?);
            }
            causes = group_all(&all)?;
        }
        let told = self.can_be_told(waivers, &causes.items).count() == waivers.len();
        let unchecked = self.basis.steps_unchecked || !told;
        Ok(Causes { all, over, by_texts, unchecked, ..causes })
    }

    fn all(&self, id: Digest) -> Result<All> {
        let verdict = &self.m.verdict;
        let shard = self.basis.verified(verdict.verify_round, id)?;
        let found_differs = shard.as_ref().and_then(|s| {
            s.counters.iter().find(|c| c.name == FOUND_DIFFERS_COUNTER).map(|c| c.value)
        });
        let verdict = shard.and_then(|s| s.verdict);
        let total = verdict.as_ref().map(|v| v.total);
        let findings = verdict.map(|v| v.findings).unwrap_or_default();
        let undecided = self.m.verdict.undecided.get(&id).filter(|open| {
            let differs = |f: &&Finding| open.differing.iter().any(|row| Some(row.key) == f.key);
            let equal = findings.iter().filter(|f| is_open(f.kind) && !differs(f)).count();
            found_differs == Some(0) && open.equal == equal as u64
        });
        let equal = undecided.map(|open| open.differing.iter().map(|row| row.key).collect());
        Ok(All { whole: total == Some(findings.len() as u64), findings, differing: equal })
    }

    /// What the judge says of each refused reader, for the waivers.
    fn said(&self, causes: &Causes) -> BTreeMap<Digest, waive::Refused> {
        let listed = |id| causes.all.get(id).is_some_and(|all| all.whole);
        causes.refused.iter().map(|id| (*id, self.said_of(*id, listed(id)))).collect()
    }

    /// The same of one reader. `listed`: each of its findings is in a cause.
    fn said_of(&self, id: Digest, listed: bool) -> waive::Refused {
        let m = self.m;
        let lost = m.verdict.missing.contains(&id)
            || m.verdict.no_pre_image.contains(&id)
            || m.unread.contains_key(&id);
        let parsed = !m.rows.of(id).any(|(_, reason, ..)| reason == "diagnostic");
        let texts = m.verdict.emitted.get(&id).map(|refusal| &refusal.texts);
        let texts = texts.or_else(|| m.verdict.over.get(&id).map(|over| &over.texts));
        waive::Refused {
            judged: !lost && parsed,
            by_rows: m.by_rows.contains(&id),
            listed,
            equal_by: (self.equal_by)(id),
            texts: texts.cloned().unwrap_or_default(),
        }
    }

    /// The lines of `waivers` that are about `items` as they are. A line that is not is an
    /// error of the steps file, unless a refused reader has no record (WP-1007): what it was
    /// about can be of that reader.
    fn can_be_told<'w>(
        &self,
        waivers: &'w [WaiverStep],
        items: &[Item],
    ) -> impl Iterator<Item = &'w WaiverStep> {
        let is_of = |line: &WaiverStep, item: &Item| {
            line.id == item.id && item.evidence().starts_with(&line.evidence)
        };
        let whole = self.basis.refused_surveys.is_empty();
        waivers.iter().filter(move |line| whole || items.iter().any(|item| is_of(line, item)))
    }

    /// The items for the waivers.
    fn for_waivers(&self, causes: &Causes) -> Vec<waive::Cause> {
        let mut texts = self.texts();
        let one = |item: &Item| waive::Cause {
            id: item.id.clone(),
            evidence: item.evidence(),
            readers: item.readers.clone(),
            never: item.never(),
            rows: item.records.clone(),
            place: match place(item.row.at.as_ref(), None, &self.root, &mut texts) {
                Value::Null => "no known place".into(),
                at => at_text(&at),
            },
            message: item.row.message.clone(),
        };
        // A clash says why its readers are refused. What refuses them is in the others.
        causes.items.iter().filter(|item| item.row.clash.is_none()).map(one).collect()
    }

    fn texts(&self) -> Texts<'_> {
        Texts { basis: self.basis, image: self.image.0, read: BTreeMap::new() }
    }

    /// What stays in a plan that looks past `item`: its subjects, of a namespace all that
    /// is in it.
    fn to_stay(&self, item: &Item) -> BTreeSet<Digest> {
        let units = |key: &Digest| match self.space(key) {
            Some(space) => space.units.intersection(self.image.1).copied().collect(),
            None => BTreeSet::from([*key]),
        };
        item.subjects.iter().flat_map(units).collect()
    }

    /// The list of `causes`, of which the steps file waives the items `waived`.
    fn list(&self, causes: &Causes, waived: &BTreeSet<String>) -> Result<Listed> {
        let name = |id: &Digest| self.main(id);
        let Causes { items, left_out, told, unchecked, .. } = causes;
        let collisions = items.iter().filter(|item| item.row.class == Class::Declaration);
        let collisions = collisions.map(|item| (item.id.clone(), self.to_stay(item))).collect();
        let mut texts = self.texts();
        let names = Names::read(&self.p.survey, self.basis.store, &self.basis.request.1.ownership)?;
        let args = self.basis.args;
        let from = args.from.to_string_lossy();
        let cxx20 =
            |o: &slip_model::Observer| slip_kiln::cxx20_or_later(&o.command).unwrap_or(false);
        let rules = Rules {
            args,
            kept: self.kept(),
            names: &names,
            root: from.rsplit("::").next().unwrap_or_default().trim(),
            cxx20: self.basis.selected.iter().any(cxx20),
            names_waived: self.line.is_some(),
        };
        let mut fields = self.header(causes);
        if self.line.is_some() {
            // They are among the accepted ones.
            let readers = causes.by_texts.by_line().count();
            fields.push((BY_LINE, json_u64(readers as u64)));
        }
        fields.push(("equal_uncertified", left_out.json()));
        if self.digest_judges {
            fields.push((UNDER_EQUAL, causes.under_equal.json()));
        }
        let listed = causes.listed.as_ref().unwrap_or(items);
        let listed = listed.iter().filter(|item| left_out.lists(item));
        let one = |item: &Item| {
            let item = (item, waived.contains(&item.id), left_out, *unchecked);
            self.item(item, &name, told, &mut texts, &rules)
        };
        let (items, found): (Vec<_>, Vec<_>) = listed.map(one).unzip();
        let ids = items.iter().map(|item| own_text(item, "id").to_owned());
        let steps = Steps { of: ids.zip(found).collect(), cxx20: rules.cxx20 };
        // No reason against the image, so neither a waiver nor a step is about one.
        let items = [self.spreads(told, &mut texts), items].concat();
        // `LookPast` fills these.
        fields.push(("look_past", Value::Null));
        fields.push(("tool_gaps", Value::Null));
        fields.push(("items", Value::Array(items)));
        Ok((json_obj(fields), collisions, steps))
    }

    /// The list of a run that has no image.
    pub fn unjudged(&self) -> Result<Listed> {
        let causes = self.causes(&[], Spoken::default())?;
        self.list(&causes, &BTreeSet::new())
    }

    /// The list of this image, whoever accepts it (WP-1091). No `waive` line is asked, for
    /// each is about an item of the image that the run ends on.
    pub fn by_itself(&self) -> Result<Listed> {
        let mut causes = self.causes(&[], self.overruled(true)?)?;
        self.list_left(&mut causes, &BTreeSet::new())
    }

    fn list_left(&self, causes: &mut Causes, waived: &BTreeSet<String>) -> Result<Listed> {
        // Where the digest judges, each reader is told by itself (WP-984).
        let of = self.for_texts.iter().map(|(id, _, rows)| (*id, rows.clone()));
        self.list_overruled(&mut causes.over, of);
        self.list(causes, waived)
    }

    /// The end with a refused reader left, and the items `waived`.
    fn left(&self, mut causes: Causes, waived: &BTreeSet<String>) -> Result<Applied> {
        let list = self.list_left(&mut causes, waived)?;
        Ok(Applied::Refused(list, causes.over, causes.by_texts))
    }

    /// What the lines `waivers` of the steps file accept beside [`Self::line`]. If a
    /// refused reader is left, the answer has the list. A line that cannot be applied
    /// fails the run, and the list is there for the one who corrects it.
    pub fn apply(&self, waivers: &[WaiverStep], stop: protocol::Stop) -> Result<Applied> {
        // With such an end two answers for one reader disagree.
        let agree = !matches!(
            stop,
            protocol::Stop::ReaderRetryDisagreed | protocol::Stop::RegressionWithoutDifference
        );
        let causes = self.causes(waivers, self.overruled(agree)?)?;
        let by_digest = !causes.over.accepted.is_empty() || !causes.by_texts.is_empty();
        let accepted = causes.refused.is_empty() && by_digest && !causes.image_refused;
        // Nobody else refuses it. A line about it would have no item.
        if accepted && waivers.is_empty() {
            if !can_publish(self.p, self.basis, self.plan) {
                return self.left(causes, &BTreeSet::new());
            }
            return Ok(Applied::Accepted(causes.by_texts, causes.over));
        }
        let waivers: Vec<_> = self.can_be_told(waivers, &causes.items).cloned().collect();
        if waivers.is_empty() {
            return self.left(causes, &BTreeSet::new());
        }
        let items = self.for_waivers(&causes);
        let stale = |line: &&WaiverStep| {
            causes.under_equal.ids.contains(&line.id) && !items.iter().any(|i| i.id == line.id)
        };
        if let Some(line) = waivers.iter().find(stale) {
            let why = waive::under_an_equal_digest(line);
            let list = self.list(&causes, &BTreeSet::new())?;
            return Ok(Applied::Wrong(list, why, causes.refused));
        }
        let but_for = self.m.but_for.as_ref().filter(|_| agree).map(|readers| {
            let texts = causes.by_texts.readers();
            let left = readers.iter().filter(|id| !causes.over.is(**id) && !texts.contains(id));
            left.copied().collect::<BTreeSet<_>>()
        });
        let name = |id: &Digest| self.main(id);
        Ok(match waive::decide(&waivers, &items, &self.said(&causes), but_for.as_ref(), &name) {
            Ok(waive::Decision::All(accepted)) => {
                Applied::Accepted(accepted.beside(causes.by_texts), causes.over)
            }
            Ok(waive::Decision::Some(waived)) => self.left(causes, &waived)?,
            Err(why) => Applied::Wrong(self.list(&causes, &BTreeSet::new())?, why, causes.refused),
        })
    }
}

/// A list, what moves in each of its collisions of declarations, and what can be done
/// about each item.
pub(super) type Listed = (Value, past::Collisions, Steps);

/// What the steps file comes to for an image that was not accepted.
pub(super) enum Applied {
    /// By lines of the steps file or the texts that differ, and by digests that overrule
    /// the records.
    Accepted(waive::Accepted, Overruled),
    /// A refused reader is left. With those that the digest accepts all the same.
    Refused(Listed, Overruled, waive::Accepted),
    /// A line cannot be applied, and why. With the readers that are refused.
    Wrong(Listed, String, BTreeSet<Digest>),
}

/// How many items of a list have each word of the front end: one with two words is
/// counted for both, and one where no image asked as `not_asked`.
pub(super) fn front_end_words(list: &Value) -> BTreeMap<String, u64> {
    let items = list.get("items").and_then(Value::as_array).into_iter().flatten();
    let mut out = BTreeMap::new();
    for words in items.filter_map(|item| item.get("front_end")?.as_array()) {
        let none = words.is_empty().then_some("not_asked");
        for word in words.iter().filter_map(Value::as_str).chain(none) {
            *out.entry(word.to_owned()).or_default() += 1;
        }
    }
    out
}

/// The numbers of the items by class and by label.
pub(super) fn count(list: &mut Value, items: &[Value]) {
    let number = |key: &str, is: &str| {
        let has = |i: &&Value| i.get(key).and_then(Value::as_str) == Some(is);
        json_u64(items.iter().filter(has).count() as u64)
    };
    let mut classes = CLASSES.map(|c| (c.name(), number("class", c.name()))).to_vec();
    let more = [NAME_TEXT, PLAN, STAY].map(|class| (class, number("class", class)));
    classes.extend(more.into_iter().filter(|(_, n)| n.as_u64() != Some(0)));
    let numbers = [
        ("classes", json_obj(classes)),
        ("conflict", number("label", "conflict")),
        ("gap", number("label", "gap")),
        (NO_STEPS, json_u64(items.iter().filter(|item| item.get(STEP).is_some()).count() as u64)),
        (ALL_ITEMS, json_u64(items.len() as u64)),
        (
            ITEMS_UNTRIED,
            json_u64(items.iter().filter(|item| !left(item).is_empty()).count() as u64),
        ),
    ];
    let Value::Object(fields) = list else { return };
    for (key, value) in numbers {
        if let Some((_, old)) = fields.iter_mut().find(|(k, _)| k == key) {
            *old = value;
        }
    }
    fields.retain(|(key, _)| key != slots::OPEN);
    if let Some(open) = slots::count(items) {
        let at = fields.iter().position(|(key, _)| key == ITEMS_UNTRIED).map_or(0, |at| at + 1);
        fields.insert(at, (slots::OPEN.into(), open));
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

/// What can be done about each item, by its id.
#[derive(Clone, Default)]
pub(super) struct Steps {
    of: BTreeMap<String, Vec<Resolution>>,
    /// A reader is compiled as C++20 or later.
    cxx20: bool,
}

impl Steps {
    /// Take the steps of the items that a later plan of the run shows. An item that
    /// is listed already keeps its own.
    pub fn add(&mut self, more: Self) {
        self.cxx20 |= more.cxx20;
        for (id, steps) in more.of {
            self.of.entry(id).or_insert(steps);
        }
    }

    pub fn gaps(&self) -> Value {
        resolutions::gaps(self.of.values().flatten(), self.cxx20)
    }

    /// The lines that the items propose for the steps file, of which `given` has
    /// some already.
    fn proposed(&self, list: &Value, given: &str) -> String {
        let items = list.get("items").and_then(Value::as_array).unwrap_or_default();
        let roots = items.iter().filter(|item| item.get("after").is_none());
        // The stays for an opening are one step together. Of other steps each is a
        // way of its own to end the item.
        let of = roots.flat_map(|item| {
            let steps = self.of.get(own_text(item, "id")).map_or(&[][..], Vec::as_slice);
            let together = is_of_kept(own_text(item, "kind"));
            steps.chunks(if together { 1 } else { steps.len().max(1) })
        });
        let mut lines = resolutions::proposed(of, given);
        for line in &mut lines {
            line.push('\n');
        }
        lines.concat()
    }
}

fn own_text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The field that says in words why the search stopped (WP-1072): of the list, of the
/// control's report and of the summary.
pub(super) const WHY: &str = "why_stopped";

/// Say at the head of `list` why the search stopped.
pub(super) fn say_why(list: &mut Value, why: Vec<(String, Value)>) {
    let Value::Object(fields) = list else { return };
    let at = fields.iter().position(|(key, _)| key == "classes").unwrap_or(fields.len());
    fields.splice(at..at, why);
}

/// Write the list and the files of its steps, and say where the list is.
pub(super) fn write(dir: &Path, list: &Value, steps: &Steps, basis: &Basis<'_>) -> Result<Value> {
    let (given, policy) = (basis.given, basis.args.policy.as_deref());
    let proposed = steps.proposed(list, given);
    let next = resolutions::next(given, &proposed);
    for (name, lines) in [(resolutions::PROPOSED, &proposed), (resolutions::NEXT, &next)] {
        let path = dir.join(name);
        // The file that was given keeps its lines, whichever of the two it is.
        let lines = if is_file(&path, policy) { &next } else { lines };
        crate::migrate_run::write_file_atomic(&path, lines.as_bytes())?;
    }
    let (path, items) = write_list(dir, &[JSON, TEXT].map(str::to_owned), list)?;
    let mut fields = vec![
        ("file", Value::Str(path.display().to_string())),
        ("items", json_u64(items as u64)),
        (NO_STEPS, list.get(NO_STEPS).cloned().unwrap_or(Value::Null)),
        (ITEMS_UNTRIED, list.get(ITEMS_UNTRIED).cloned().unwrap_or(Value::Null)),
    ];
    fields.extend(list.get(UNDER_EQUAL).cloned().map(|under| (UNDER_EQUAL, under)));
    fields.extend(slots::summary(list).map(|open| (slots::OPEN, open)));
    Ok(json_obj(fields))
}

/// The names of the two files of the list of judgment `number`.
pub(super) fn of_judgment(number: u64) -> [String; 2] {
    ["json", "txt"].map(|end| format!("{JUDGMENT}{number}.{end}"))
}

/// The steps file `policy`, if it is one of the two files of the list of judgment `number`.
pub(super) fn given(dir: &Path, number: u64, policy: Option<&Path>) -> Option<PathBuf> {
    of_judgment(number).map(|name| dir.join(name)).into_iter().find(|path| is_file(path, policy))
}

/// Write the list as JSON and in words, and say where the JSON is and how many items it has.
pub(super) fn write_list(
    dir: &Path,
    [json, text]: &[String; 2],
    list: &Value,
) -> Result<(PathBuf, usize)> {
    let path = dir.join(json);
    let json = slip_model::json::write_pretty(list)
        .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
    crate::migrate_run::write_file_atomic(&dir.join(text), words(list).as_bytes())?;
    crate::migrate_run::write_file_atomic(&path, json.as_bytes())?;
    let items = list.get("items").and_then(Value::as_array).map_or(0, <[Value]>::len);
    Ok((path, items))
}

/// What the list is made of.
struct Causes {
    refused: BTreeSet<Digest>,
    /// Every cause. The waivers are decided on these.
    items: Vec<Item>,
    /// The same with the reasons against the image that only items of `left_out` name.
    /// None if nothing is left out, or if there is no reason against the image.
    listed: Option<Vec<Item>>,
    left_out: LeftOut,
    /// The rows that are no items, since the digest of their reader is equal (WP-1127).
    under_equal: UnderEqual,
    /// What the rows say of each entity.
    told: BTreeMap<Digest, Told>,
    /// Of the readers that a waiver is about.
    all: BTreeMap<Digest, All>,
    /// The readers that verify refuses and whose digest is equal (WP-979).
    over: Overruled,
    /// Those that are accepted for the texts that differ in them (WP-963, WP-982).
    by_texts: waive::Accepted,
    /// Nobody is refused, and the image is, for something else.
    image_refused: bool,
    /// Whether a line of the steps file is about something that only a refused reader may
    /// have (WP-1007).
    unchecked: bool,
}

/// WP-1127. How many rows of how many readers are no items, since their digest is equal. Only
/// a list under the digest has it.
const UNDER_EQUAL: &str = "rows_under_an_equal_digest";
/// WP-1084. The field of an item that no step is known for.
const STEP: &str = "step";
/// How many of the items of a list have it, and how many there are.
const NO_STEPS: &str = "items_without_a_step";
const ALL_ITEMS: &str = "items_total";

/// WP-1122. The field of an item with the spellings that were not tried, and how many of the
/// items of a list have one.
const UNTRIED: &str = "untried";
const ITEMS_UNTRIED: &str = "items_untried";

fn left(item: &Value) -> Vec<String> {
    let left = item.get(UNTRIED).and_then(Value::as_array).unwrap_or_default();
    left.iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn untried_line(left: &[String]) -> Option<String> {
    (!left.is_empty()).then(|| format!("not tried: {}", resolutions::quoted(left)))
}

/// What is missing for a step where a reader has no verdict.
const GAP_OF_NO_VERDICT: &str = "no verdict";

/// The kind of an item of a name that finds another entity in the image.
const DENOTES_OTHER: &str = "denotes_other";

/// What says that an item has no step, and what in the tool is missing for one.
fn no_step_of(gap: &str) -> (&'static str, Value) {
    (STEP, Value::Str(format!("none, a gap of the tool ({gap})")))
}

/// The steps of an item, or that it has none.
fn steps_of(steps: &[Resolution], gap: &str) -> impl Iterator<Item = (&'static str, Value)> {
    let none = steps.is_empty().then(|| no_step_of(gap));
    let steps = steps.iter().map(Resolution::json).collect();
    [("resolutions", Value::Array(steps))].into_iter().chain(none)
}

fn no_step_line(item: &Value) -> Option<String> {
    item.get(STEP).map(|_| format!("step: {}", word(item, STEP)))
}

/// What an item of the class `plan`, or of a reader without a verdict, says in place of a step.
fn no_step(kind: &str) -> &'static str {
    match kind {
        NO_VERDICT => NO_STEP_FOR_NO_VERDICT,
        "unit_not_parsed" => NO_STEP_FOR_UNPARSED,
        _ if kind.ends_with("lookup_unknown") => NO_STEP_FOR_LOOKUP,
        _ => NO_STEP,
    }
}

/// Every finding of one reader.
struct All {
    findings: Vec<Finding>,
    /// Verify wrote each finding that it counted.
    whole: bool,
    /// If verify decides that all undecided rows but these are equal in both
    /// images, and that no template found something else: the keys of these.
    differing: Option<BTreeSet<Digest>>,
}

impl All {
    fn record(&self, about: &About) -> Option<waive::Row> {
        let equal = about.open
            && self
                .differing
                .as_ref()
                .is_some_and(|differing| about.key.is_some_and(|key| !differing.contains(&key)));
        // Without a digest the evidence would not tell another change.
        about.digest.then_some(if equal { waive::Row::Equal } else { waive::Row::Differs })
    }
}

fn is_open(kind: FindingKind) -> bool {
    matches!(kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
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

/// The file, the line and the column of a place in the evidence of an issue, if it has one.
fn place_of(at: Option<&Value>) -> Option<(&str, u64, u64)> {
    let number = |key| at?.get(key)?.as_u64().filter(|n| *n != 0);
    let file = at?.get("file")?.as_str().filter(|file| !file.is_empty())?;
    Some((file, number("line")?, number("column")?))
}

fn issue_text(issue: &Issue) -> String {
    match issue.evidence.get("why").and_then(Value::as_str) {
        Some(why) => format!("{}: {why}", issue.cause),
        None => issue.cause.into(),
    }
}

/// How a message ends that is about `count` symbols, of which `first` are the first.
/// One alone is in the message already.
fn symbols_text(count: u64, what: &str, first: &[String]) -> String {
    if count < 2 {
        return String::new();
    }
    let names: Vec<_> = first.iter().map(|name| format!("`{name}`")).collect();
    let more = if count > first.len() as u64 { ", ..." } else { "" };
    format!("; {count} symbols {what}: {}{more}", names.join(", "))
}

/// What to file with the owner of the tool about an item.
fn report(
    item: &Item,
    (place, unit): (Option<&Value>, Option<String>),
    witness: Option<&str>,
    (tried, untried): (&[(String, Refuted)], &[String]),
    name: &dyn Fn(&Digest) -> String,
) -> String {
    let mut out = format!("class: {}\nkind: {}", item.row.class.name(), item.row.kind);
    if let Some(unit) = unit {
        let _ = write!(out, "\nunit: {unit}");
    }
    let at = |key: &str| place.and_then(|at| at.get(key));
    if let Some(file) = at("file").and_then(Value::as_str) {
        let _ = write!(out, "\nplace: {file}");
        for n in ["line", "column"].iter().filter_map(|key| at(key)?.as_u64()) {
            let _ = write!(out, ":{n}");
        }
    }
    let _ = write!(out, "\nwitness: {}", witness.unwrap_or("the image, no reader"));
    let _ = write!(out, "\nsaid: {}", item.row.message);
    if item.row.class == Class::Plan || item.row.kind == NO_VERDICT {
        let _ = write!(out, "\n{}", no_step(&item.row.kind));
        return out;
    }
    if let Some(open) = &item.row.open {
        return out + &slots::report(open);
    }
    for (text, by) in tried {
        let kinds: Vec<_> = by.kinds.iter().map(String::as_str).collect();
        let _ = write!(out, "\ntried: `{text}`, refuted by {}", kinds.join(", "));
        let first = by.first(name);
        if !first.is_empty() {
            let _ = write!(out, " in {}", first.join(", "));
        }
        if by.readers.len() > first.len() {
            let _ = write!(out, " and {} more", by.readers.len() - first.len());
        }
    }
    if let Some(line) = untried_line(untried) {
        let _ = write!(out, "\n{line}");
    } else if tried.is_empty() {
        out.push_str("\ntried: no spelling at this place");
    }
    out
}

/// WP-1054. A line for each declaration of [`Judged::held_by`], and how many more there
/// are.
fn held_text(held: &[(&'static str, Value)]) -> String {
    let [(_, all), (_, Value::Array(first))] = held else { return String::new() };
    let mut out = String::new();
    for of in first {
        let _ = write!(out, "\nheld by: `{}`", word(of, "name"));
        for (key, says) in [("place", "in the opening at"), ("declaration", "declared at")] {
            if let Some(at) = of.get(key) {
                let _ = write!(out, ", {says} {}", at_text(at));
            }
        }
        let _ = write!(out, ", stays: {}", word(of, "why"));
        if let Some(through) = of.get("through").and_then(Value::as_str) {
            let _ = write!(out, ", for `{through}`");
        }
    }
    let more = all.as_u64().unwrap_or_default().saturating_sub(first.len() as u64);
    if more > 0 {
        let _ = write!(out, "\nheld by {more} more");
    }
    out
}

fn word(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::Str(text)) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(other) => other.as_u64().map_or_else(|| "?".into(), |n| n.to_string()),
        None => "?".into(),
    }
}

fn at_text(at: &Value) -> String {
    format!("{}:{}:{}", word(at, "file"), word(at, "line"), word(at, "column"))
}

/// The list in words: the header, then each item in at most [`LINES`] lines.
#[allow(clippy::too_many_lines, reason = "one step for each line of the text")]
fn words(list: &Value) -> String {
    let none = Value::Null;
    let of = |v: &Value, key: &str| v.get(key).cloned().unwrap_or(Value::Null);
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
    if list.get(OF_JUDGMENT).is_some() {
        let number = word(list, OF_JUDGMENT);
        let _ = writeln!(out, "the list of judgment {number}, after which the search went on");
    }
    if let Some(head) = slots::head(list) {
        let _ = writeln!(out, "{head}");
    }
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
    if let Some(readers) = list.get(BY_LINE).and_then(Value::as_u64) {
        let _ = writeln!(out, "accepted by the line `waive-class name-text`: {readers} reader(s)");
    }
    let left_out = of(list, "equal_uncertified");
    if left_out.get("rows").and_then(Value::as_u64).is_some_and(|rows| rows > 0) {
        let _ = writeln!(
            out,
            "{} row(s) of {} reader(s) are equal on both sides and only not certified: the compiled comparison settles them once the reader's other causes are gone",
            word(&left_out, "rows"),
            word(&left_out, "readers")
        );
    }
    let under = of(list, UNDER_EQUAL);
    if under.get("rows").and_then(Value::as_u64).is_some_and(|rows| rows > 0) {
        let [rows, readers] = ["rows", "readers"].map(|key| word(&under, key));
        let _ = writeln!(
            out,
            "not listed: {rows} row(s) of {readers} reader(s) whose outcome digest is equal"
        );
    }
    if list.get(NO_STEPS).is_some() {
        let [none, all] = [NO_STEPS, ALL_ITEMS].map(|key| word(list, key));
        let _ = writeln!(out, "items without a step: {none} of {all}");
    }
    if let Some(n) = list.get(ITEMS_UNTRIED).and_then(Value::as_u64).filter(|n| *n > 0) {
        let items = list.get("items").and_then(Value::as_array).unwrap_or_default();
        let mut steps = items.iter().filter_map(|item| item.get("resolutions")?.as_array());
        let goes_on = steps.any(|all| all.first().is_some_and(|step| word(step, "step") == RERUN));
        let more = if goes_on { " (a run with more judgments goes on)" } else { "" };
        let _ = writeln!(out, "items with a spelling not tried: {n}{more}");
    }
    let look_past = of(list, "look_past");
    let strings = |v: &Value, key: &str| {
        let all = v.get(key).and_then(Value::as_array).unwrap_or_default();
        all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
    };
    if look_past.get("plans").and_then(Value::as_u64).is_some_and(|plans| plans > 0) {
        let _ = writeln!(
            out,
            "looked past in {} more plan(s), as if these stayed: {}",
            word(&look_past, "plans"),
            strings(&look_past, "stays")
        );
    }
    if list.get(WHY).is_some() {
        let _ = writeln!(out, "why the search stopped: {}", word(list, WHY));
    }
    if let Some(again) = list.get(JUDGED_AGAIN) {
        let [readers, attempts, without] =
            ["readers", "attempts", "without_a_verdict_after"].map(|key| word(again, key));
        let _ = writeln!(
            out,
            "judged again, as the source had other digests than the map's: {readers} reader(s), {attempts} more attempt(s), {without} without a verdict after them"
        );
    }
    for line in worse::lines(list) {
        let _ = writeln!(out, "{line}");
    }
    for item in list.get("items").and_then(Value::as_array).unwrap_or_default() {
        let state = if word(item, "state") == "looked_past" { ", looked past" } else { "" };
        let mut lines = vec![format!(
            "{} {} {} ({}){state}",
            word(item, "id"),
            word(item, "label"),
            word(item, "class"),
            word(item, "kind")
        )];
        if word(item, "class") == STAY {
            let at = item.get("place").filter(|at| at.get("file").is_some());
            lines.extend(at.map(|at| format!("at {}", at_text(at))));
            lines.extend(stays::lines(item));
            lines.extend(no_step_line(item));
            let _ = writeln!(out, "\n{}", lines.join("\n  "));
            continue;
        }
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
        if item.get("seen_past").is_some() {
            lines.push(format!("seen past {}", strings(item, "seen_past")));
        }
        let at = item.get("place").unwrap_or(&none);
        if at.get("file").is_some() {
            lines.push(format!("at {}", at_text(at)));
        }
        if let Some(count) = item.get("file_readers").and_then(Value::as_u64) {
            lines.push(format!("{count} reader(s) read the file"));
        }
        if let Some(image) = at.get("image") {
            lines.push(format!("in the image {}", at_text(image)));
        }
        if let Some(at) = item.get("declaration") {
            lines.push(format!("declared at {}", at_text(at)));
        }
        let opened = item.get("openings").is_some();
        if opened {
            let [openings, files] = ["openings", "opening_files"].map(|key| word(item, key));
            lines.push(format!("{openings} opening(s) in {files} file(s)"));
        }
        if let Some(count) = item.get("uses").and_then(Value::as_u64) {
            let first = item.get("used_at").and_then(Value::as_array).unwrap_or_default();
            let first: Vec<_> = first.iter().map(at_text).collect();
            let places = if count == 1 { "place" } else { "places" };
            lines.push(format!("used at {count} {places}: {}", first.join(", ")));
        }
        lines.extend(slots::lines(item));
        if item.get("causes").is_some() {
            lines.push(format!("causes {}", word(item, "causes")));
            let named = readers.get("named").and_then(Value::as_array).unwrap_or_default();
            let said = named.iter().map(|r| (word(r, "reader"), word(r, "first_error")));
            lines.extend(said.map(|(main, said)| format!("{main}: {said}")));
        } else {
            lines.push(word(item, "message"));
        }
        if item.get("steps_file").is_some() {
            lines.push(word(item, "steps_file"));
        }
        let entities = item.get("entities").and_then(Value::as_array).unwrap_or_default();
        let omitted = item.get("entities_omitted").and_then(Value::as_u64).unwrap_or_default();
        let room = LINES - lines.len();
        // What WP-1084 adds is beside the lines of the others.
        lines.extend(digest::lines(item));
        lines.extend(untried_line(&left(item)));
        // The steps come before what is only near, and leave two lines at least.
        let steps = if word(item, "class") == PLAN || word(item, "kind") == NO_VERDICT {
            vec![no_step(&word(item, "kind")).to_owned()]
        } else if item.get("helps").is_some() {
            vec![word(item, "helps")]
        } else {
            steps(item, room.saturating_sub(2))
        };
        let room = room - steps.len();
        let steps: Vec<_> = steps.into_iter().chain(no_step_line(item)).collect();
        let all = entities.len() <= room && omitted == 0;
        let shown = if all { entities.len() } else { entities.len().min(room - 1) };
        let near = |e: &&Value| e.get("role").and_then(Value::as_str) == Some("near");
        let first = entities[..shown].iter().take_while(|e| !near(e)).count();
        for (n, entity) in entities[..shown].iter().enumerate() {
            if n == first {
                lines.extend(steps.iter().cloned());
            }
            let name = entity.get("name").and_then(Value::as_str).map(|_| word(entity, "name"));
            let name = in_words(entity.get("local_to") == Some(&Value::Null), name.as_deref());
            let kind = if opened { format!(" ({})", word(entity, "kind")) } else { String::new() };
            lines.push(format!("{} {name}{kind}: {}", word(entity, "role"), word(entity, "side")));
        }
        if first == shown {
            lines.extend(steps);
        }
        if !all {
            lines.push(format!("and {} more", (entities.len() - shown) as u64 + omitted));
        }
        let _ = writeln!(out, "\n{}", lines.join("\n  "));
    }
    out
}

/// The resolutions of an item in at most `room` lines.
fn steps(item: &Value, room: usize) -> Vec<String> {
    let all = item.get("resolutions").and_then(Value::as_array).unwrap_or_default();
    if room == 0 {
        return Vec::new();
    }
    let shown = if all.len() > room { room - 1 } else { all.len() };
    let said = |step: &Value| {
        let text = |key: &str| step.get(key).and_then(Value::as_str);
        let what = text("line").or_else(|| text("effect")).unwrap_or("?");
        let mut line = format!("> {what}");
        if let Some(when) = text("when") {
            let _ = write!(line, " ({when})");
        }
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
/// is input: it stays, with the text `given` that the run read, if it could.
pub(in super::super::super) fn clear(
    dir: &Path,
    policy: Option<&Path>,
    given: Option<&str>,
) -> Result<()> {
    for name in [JSON, TEXT, resolutions::PROPOSED, resolutions::NEXT] {
        let path = dir.join(name);
        if is_file(&path, policy) {
            // A list of this run's earlier plan can have added lines to it.
            let given = given.map(str::as_bytes);
            if let Some(given) =
                given.filter(|given| std::fs::read(&path).is_ok_and(|t| t != *given))
            {
                crate::migrate_run::write_file_atomic(&path, given)?;
            }
            continue;
        }
        remove(&path)?;
    }
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(Failure::Input(format!("{}: {e}", path.display())))
        }
        _ => Ok(()),
    }
}

/// Remove the lists of single judgments (WP-1091). They are found by their names: an earlier
/// run can have had more judgments than this one may have.
pub(in super::super::super) fn clear_judgments(dir: &Path, policy: Option<&Path>) -> Result<()> {
    let failed = |e| Failure::Input(format!("{}: {e}", dir.display()));
    let files = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        files => files.map_err(failed)?,
    };
    for file in files {
        let name = file.map_err(failed)?.file_name();
        let number = name.to_str().and_then(|name| name.strip_prefix(JUDGMENT)?.split_once('.'));
        let number = number.and_then(|(number, _)| number.parse().ok());
        let ours = number.is_some_and(|number| of_judgment(number).iter().any(|of| name == **of));
        let path = dir.join(&name);
        if ours && !is_file(&path, policy) {
            remove(&path)?;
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
