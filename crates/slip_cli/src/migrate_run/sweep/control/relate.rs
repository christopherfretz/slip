//! WP-821. What each row of a rejected reader refers to: the entities that the
//! program before the edits resolved at the place that was refuted. The planner
//! and the survey recorded them. This reads the record and reports it. What the
//! row itself names is kept apart: it can be what holds the place, or what only
//! the image's lookup finds. Nothing acts on either.
use super::holds::{RowId, path_text, sorted};
use super::{BTreeMap, BTreeSet, Digest, Physical, Site, Value, blame, coordinates, json_obj};
use super::{Shard, json_u64};
use crate::migrate_run::judge::Basis;
use crate::verify_diagnostics::{Diagnostic, Kind};
use slip_model::Phase;
use slip_model::edits::{Stance, tiers};
use slip_model::migrate::{HoldRow, RouteKind, UnitRef};
use slip_model::overlay::{Content, Overlay};
use slip_model::verdict::Finding;
use slip_reduce::ladder::Range;

/// How many rows of one plan the report lists.
const LISTED: usize = 200;

/// The mark of an instantiation frame.
const FRAME: &str = "frame";

/// A place in the files before the edits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Spot {
    pub path: Vec<u8>,
    pub offset: u64,
    /// What the row has there.
    pub mark: &'static str,
}

impl Spot {
    /// A frame is a call further out, through which a template was reached. What
    /// that call names is not referred to at the place that was refuted.
    fn answers(&self) -> bool {
        self.mark != FRAME
    }
}

/// What a row says of what it is about.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct About {
    /// The unit that the row names by itself. Not what is referred to there.
    pub named: Option<Digest>,
    /// Its places, in the order in which they are asked.
    pub places: Vec<Spot>,
}

impl About {
    pub fn unit(key: Digest) -> Self {
        Self { named: Some(key), places: Vec::new() }
    }

    /// A comparison site names the one mover that it has.
    pub fn slot(at: &Site, subjects: &BTreeSet<Digest>, movers: &BTreeSet<Digest>) -> Self {
        let mut moving = subjects.intersection(movers);
        let named = moving.next().filter(|_| moving.next().is_none()).copied();
        let (path, offset, ..) = coordinates(at);
        Self { named, places: vec![Spot { path: path.to_vec(), offset, mark: "slot" }] }
    }

    fn push(&mut self, path: &[u8], offset: u64, mark: &'static str) {
        if !self.places.iter().any(|p| p.path == path && p.offset == offset) {
            self.places.push(Spot { path: path.to_vec(), offset, mark });
        }
    }

    /// The places of an error, in the files that are those of the image.
    pub fn error(
        d: &Diagnostic,
        named: Option<Digest>,
        survey: &blame::Survey,
        image: &Overlay,
    ) -> Self {
        let mut about = Self { named, places: Vec::new() };
        let marks = [
            (Kind::Subject, "subject"),
            (Kind::Caret, "caret"),
            (Kind::Frame, FRAME),
            (Kind::Expansion, "expansion"),
        ];
        for (kind, mark) in marks {
            for site in d.sites.iter().filter(|site| site.kind == kind) {
                let path = &site.file.path;
                let read = Content { size: site.file.size, content: site.file.content };
                if survey.content(image, path, true) == Some(read) {
                    about.push(path, blame::before(image, path, site.lo.into()), mark);
                }
            }
        }
        about
    }

    /// The mark before the edits, then the one after them. In a macro, the token
    /// where it is written comes before the call.
    pub fn finding(
        f: &Finding,
        survey: &blame::Survey,
        image: &Overlay,
        movers: &BTreeSet<Digest>,
    ) -> Self {
        let named = f.key.and_then(|key| survey.unit(key)).filter(|key| movers.contains(key));
        let mut about = Self { named, places: Vec::new() };
        let marks = f.location.iter().flat_map(|at| [(&at.pre, false), (&at.post, true)]);
        for (mark, post) in marks {
            let Some(point) = mark.source else { continue };
            if survey.content(image, &mark.file, post) != Some(point.buffer) {
                continue;
            }
            let kinds = if post { ["post_token", "post"] } else { ["pre_token", "pre"] };
            for (offset, kind) in [point.spelled, Some(point.offset)].into_iter().zip(kinds) {
                let Some(offset) = offset else { continue };
                let offset = if post { blame::before(image, &mark.file, offset) } else { offset };
                about.push(&mark.file, offset, kind);
            }
        }
        about
    }
}

/// How the program before the edits came to what it found.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) enum Via {
    /// The planner's claim at the place, or a lookup by scope.
    Ordinary,
    /// A lookup through the arguments, whose classes and enums are `bringers`.
    Adl { bringers: BTreeSet<Digest> },
    #[default]
    Unknown,
}

const VIAS: [&str; 3] = ["ordinary", "adl", "unknown"];

impl Via {
    fn name(&self) -> &'static str {
        VIAS[match self {
            Self::Ordinary => 0,
            Self::Adl { .. } => 1,
            Self::Unknown => 2,
        }]
    }

    fn bringers(&self) -> impl Iterator<Item = &Digest> {
        let bringers = match self {
            Self::Adl { bringers } => Some(bringers),
            Self::Ordinary | Self::Unknown => None,
        };
        bringers.into_iter().flatten()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Flags {
    /// The reader's plan is in the store and could not be read.
    pub unreadable: bool,
    /// The reader has none.
    pub no_plan: bool,
    /// `found` is of every use of a macro body.
    pub uses_joined: bool,
}

/// What one row names, and what it refers to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Relation {
    pub row: RowId,
    pub at: Vec<Spot>,
    /// What the row names by itself. It can be the holder of the place, or an
    /// entity that only the lookup in the image finds.
    pub names: BTreeSet<Digest>,
    /// Which of the places gave the answer, and from what record.
    pub from: Option<(usize, &'static str)>,
    /// All of them, those that stay too.
    pub found: BTreeSet<Digest>,
    pub via: Via,
    /// The smallest movers around the first place that has any, which can be a
    /// frame. They only hold the place: the row does not refer to them.
    pub context: BTreeSet<Digest>,
    pub flags: Flags,
}

/// The names that one reader's plan writes, or could not write.
type Claims = BTreeMap<Vec<u8>, Vec<Claimed>>;

struct Claimed {
    lo: u64,
    hi: u64,
    subjects: Vec<Digest>,
    body: bool,
}

/// None if the reader has no plan. An error is not the same as no claims.
fn claims(
    basis: &Basis<'_>,
    survey: &blame::Survey,
    table: &Physical,
    reader: &Digest,
) -> Result<Option<Claims>, String> {
    let shard = basis.store.read_shard(&basis.plan_id, Phase::Map, basis.round, reader);
    let Some(bytes) = shard.map_err(|e| e.to_string())? else { return Ok(None) };
    let shard = Shard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    if shard.observer != *reader || shard.phase != Phase::Map || shard.round != basis.round {
        return Err("the plan of another reader or round".into());
    }
    let Some(edits) = shard.edits.filter(|edits| edits.failure.is_none()) else {
        return Ok(None);
    };
    let mut claims = Claims::new();
    for c in edits.claims {
        if !matches!(c.stance, Stance::Replace | Stance::Refuse) {
            continue;
        }
        let file = usize::try_from(c.file).ok().and_then(|file| edits.files.get(file));
        let path = &file.ok_or("a claim in no file")?.path;
        // The name of a namespace that is opened refers to nothing: its
        // subjects are what is declared there. It can be in a macro body too.
        let at = Range { path: path.clone(), lo: c.lo, hi: c.hi };
        let declares = table.bodies.sites.get(&at).is_some_and(|body| !body.subjects.is_empty());
        if declares || survey.openings.contains(&Site::Range(at)) {
            continue;
        }
        let body = c.tiers & tiers::T2 != 0;
        let claim = Claimed { lo: c.lo, hi: c.hi, subjects: c.subjects, body };
        claims.entry(path.clone()).or_default().push(claim);
    }
    Ok(Some(claims))
}

/// The subjects of the claims around a place, and whether they are those of
/// several uses of a macro body. Of nested claims the inner ones count.
fn claimed(claims: &Claims, survey: &blame::Survey, at: &Spot) -> (BTreeSet<Digest>, bool) {
    let around = claims.get(&at.path).into_iter().flatten();
    let around = around.filter(|c| (c.lo..c.hi).contains(&at.offset) && !c.subjects.is_empty());
    let around: Vec<_> = around.collect();
    let least = around.iter().map(|c| c.hi - c.lo).min();
    let (mut found, mut joined) = (BTreeSet::new(), false);
    for claim in around.iter().filter(|c| Some(c.hi - c.lo) == least) {
        let units: BTreeSet<_> =
            claim.subjects.iter().filter_map(|&key| survey.unit(key)).collect();
        joined |= claim.body && units.len() > 1;
        found.extend(units);
    }
    (found, joined)
}

/// What the lookups at a place found. All of them count, whether the plan
/// parted the two ends or not. The survey has no row for a name that a hidden
/// friend answers, so nothing is known of it here.
fn looked_up(rows: &[HoldRow], survey: &blame::Survey) -> (BTreeSet<Digest>, Via) {
    let unit = |of: &UnitRef| match of {
        UnitRef::Keyed(key) => survey.unit(*key),
        UnitRef::Pinned | UnitRef::Fixed => None,
    };
    let (mut found, mut bringers) = (BTreeSet::new(), BTreeSet::new());
    let mut by_argument = false;
    for route in rows.iter().flat_map(|row| &row.routes) {
        let Some(key) = unit(&route.found) else { continue };
        found.insert(key);
        if let RouteKind::AdlNs { bringers: by } = &route.kind {
            by_argument = true;
            bringers.extend(by.iter().filter_map(unit));
        }
    }
    let via = match (found.is_empty(), by_argument) {
        (true, _) => Via::Unknown,
        (_, false) => Via::Ordinary,
        (_, true) => Via::Adl { bringers },
    };
    (found, via)
}

/// One relation for each row of each reader. The first source that gives an
/// entity answers for the row: at each of its places in turn, the claims of the
/// reader's plan, then the lookups there. Neither a frame nor what the row names
/// is a source.
pub(super) fn relate(
    readers: impl Iterator<Item = (Digest, Vec<(RowId, About)>)>,
    survey: &blame::Survey,
    table: &Physical,
    basis: &Basis<'_>,
    movers: &BTreeSet<Digest>,
) -> Vec<Relation> {
    let mut relations = Vec::new();
    for (reader, rows) in readers {
        let claims = claims(basis, survey, table, &reader);
        let unreadable = claims.is_err();
        let claims = claims.ok().flatten();
        let no_plan = !unreadable && claims.is_none();
        for (row, about) in rows {
            let mut around =
                about.places.iter().map(|at| survey.enclosing(&at.path, at.offset, movers));
            let context = around.find(|units| !units.is_empty()).unwrap_or_default();
            let mut relation = Relation {
                row,
                names: about.named.into_iter().collect(),
                from: None,
                found: BTreeSet::new(),
                via: Via::Unknown,
                context,
                flags: Flags { unreadable, no_plan, uses_joined: false },
                at: about.places,
            };
            if !unreadable {
                relation.resolve(claims.as_ref(), survey, table);
            }
            relations.push(relation);
        }
    }
    relations
}

impl Relation {
    fn resolve(&mut self, claims: Option<&Claims>, survey: &blame::Survey, table: &Physical) {
        for (i, at) in self.at.iter().enumerate().filter(|(_, at)| at.answers()) {
            if let Some(claims) = claims {
                let (found, joined) = claimed(claims, survey, at);
                if !found.is_empty() {
                    (self.found, self.via, self.from) = (found, Via::Ordinary, Some((i, "claim")));
                    self.flags.uses_joined = joined;
                    return;
                }
            }
            let rows = table.lookups.get(&at.path).and_then(|file| file.get(&at.offset));
            let (found, via) = looked_up(rows.map_or(&[], Vec::as_slice), survey);
            if !found.is_empty() {
                (self.found, self.via, self.from) = (found, via, Some((i, "lookup")));
                return;
            }
        }
    }

    fn json(&self, main: Value, table: &Physical, movers: &BTreeSet<Digest>) -> Row {
        let entities = |keys: &mut dyn Iterator<Item = &Digest>| {
            sorted(keys.map(|key| {
                vec![
                    ("name", table.label(key).map_or(Value::Null, |name| Value::Str(name.into()))),
                    ("key", Value::Str(key.to_string())),
                    ("moves", Value::Bool(movers.contains(key))),
                ]
            }))
        };
        let places = self.at.iter().map(|at| {
            json_obj(vec![
                ("path", path_text(&at.path)),
                ("offset", json_u64(at.offset)),
                ("mark", Value::Str(at.mark.into())),
            ])
        });
        let (reason, finding) = &self.row.kind;
        let from = self.from;
        vec![
            ("reader", main),
            ("kind", Value::Str((*reason).into())),
            ("finding", finding.as_ref().map_or(Value::Null, |kind| Value::Str(kind.clone()))),
            ("places", Value::Array(places.collect())),
            ("names", entities(&mut self.names.iter())),
            ("via", Value::Str(self.via.name().into())),
            ("record", from.map_or(Value::Null, |(_, record)| Value::Str(record.into()))),
            ("place", from.map_or(Value::Null, |(i, _)| json_u64(i as u64))),
            ("found", entities(&mut self.found.iter())),
            ("bringers", entities(&mut self.via.bringers())),
            ("context", entities(&mut self.context.iter())),
            ("unreadable", Value::Bool(self.flags.unreadable)),
            ("no_plan", Value::Bool(self.flags.no_plan)),
            ("uses_joined", Value::Bool(self.flags.uses_joined)),
        ]
    }
}

type Row = Vec<(&'static str, Value)>;

/// The words of a value, without the keys: the directory of the tree is in them.
fn words(value: &Value, into: &mut Vec<(u8, String, i128)>) {
    match value {
        Value::Str(text) => into.push((2, text.clone(), 0)),
        Value::Int(n) => into.push((1, String::new(), *n)),
        Value::Bool(is) => into.push((1, String::new(), i128::from(*is))),
        Value::Array(all) => {
            into.push((3, String::new(), 0));
            for value in all {
                words(value, into);
            }
            into.push((0, String::new(), 0));
        }
        Value::Object(fields) => {
            for (_, value) in fields.iter().filter(|(name, _)| name != "key") {
                words(value, into);
            }
        }
        _ => into.push((0, String::new(), 0)),
    }
}

/// The relations of one plan, with how many there are of each kind.
pub(super) fn report(
    relations: &[Relation],
    basis: &Basis<'_>,
    table: &Physical,
    movers: &BTreeSet<Digest>,
) -> Value {
    let mut totals = BTreeMap::<&str, u64>::new();
    for relation in relations {
        *totals.entry(relation.via.name()).or_default() += 1;
    }
    let naming = relations.iter().filter(|relation| !relation.names.is_empty()).count();
    let mut rows: Vec<_> = relations
        .iter()
        .map(|relation| {
            let main = super::compare::main_of(basis.tracks, relation.row.reader);
            json_obj(relation.json(main, table, movers))
        })
        .collect();
    rows.sort_by_cached_key(|row| {
        let mut key = Vec::new();
        words(row, &mut key);
        key
    });
    let omitted = rows.len().saturating_sub(LISTED);
    rows.truncate(LISTED);
    let totals = VIAS.map(|via| (via, json_u64(totals.get(via).copied().unwrap_or(0))));
    json_obj(vec![
        ("plan", json_u64(basis.round)),
        ("totals", json_obj(totals.into())),
        ("naming", json_u64(naming as u64)),
        ("omitted", json_u64(omitted as u64)),
        ("rows", Value::Array(rows)),
    ])
}

#[cfg(test)]
mod tests;
