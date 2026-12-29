//! WP-938: the source's name at the place of an error (`spec/landed/migrate/WP-938.md`).
//! An error of the image where no edit is has a name that the source found and the
//! image does not. The source's own parse says what it was.
use std::path::{Path, PathBuf};

use slip_refactor::relocate::found::{self, Found, Place, Point};

use super::*;

/// An error of a reader, the same in each plan.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in super::super) struct Error {
    pub reader: Digest,
    /// In the files before the edits.
    pub place: Place,
    pub message: String,
}

/// An error at a place without an edit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in super::super) struct Diagnosed {
    pub error: Error,
    /// The movers that declare what the source was found to name there.
    pub units: BTreeSet<Digest>,
}

impl Diagnosed {
    /// For the report: the error, and what stays for it.
    pub fn json(&self, main: Value, units: &[Digest]) -> Value {
        let Place { written, invocation } = &self.error.place;
        let mut fields = vec![("main", main), ("message", Value::Str(self.error.message.clone()))];
        if let Some((path, offset)) = written.as_ref().or(invocation.as_ref()) {
            fields.push(("path", text(path)));
            fields.push(("offset", json_u64(*offset)));
            fields.push(("pasted", Value::Bool(written.is_none())));
        }
        fields.push(("keys", Value::Array(units.iter().map(digest).collect())));
        json_obj(fields)
    }
}

/// The rows of `reader` in `dir`.
pub(in super::super) fn path(dir: &Path, reader: Digest) -> PathBuf {
    dir.join(format!("{reader}.found"))
}

/// The errors of the `rejected` readers at places without an edit where the source
/// was found to name a mover, in the order of the readers and of their errors.
pub(in super::super) fn collect(
    survey: &Survey,
    image: &Overlay,
    ladders: &Ladders,
    movers: &BTreeSet<Digest>,
    rejected: impl Iterator<Item = Digest>,
    evidence: &Evidence,
) -> Result<Vec<Diagnosed>> {
    let mut out = Vec::new();
    let Some(dir) = &survey.found else { return Ok(out) };
    let mut index = None;
    for reader in rejected {
        let Some(unit) = evidence.get(&reader).filter(|unit| !unit.diagnostics.is_empty()) else {
            continue;
        };
        let index = index.get_or_insert_with(|| Index::new(survey, image, ladders, movers));
        let places = unit.diagnostics.iter().map(|d| (d, index.unedited(d)));
        let places: Vec<_> = places.filter(|(_, places)| !places.is_empty()).collect();
        if places.is_empty() {
            continue;
        }
        let path = path(dir, reader);
        let failed = |e: String| Failure::Input(format!("{}: {e}", path.display()));
        let rows = match std::fs::read(&path) {
            Ok(raw) => found::decode(&raw).map_err(|e| failed(e.to_string()))?,
            // A reader that the plan could not parse has none.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(failed(e.to_string())),
        };
        for (d, places) in places {
            let hit = places.into_iter().find_map(|place| {
                let units = named(&rows, &place, movers);
                (!units.is_empty()).then_some((place, units))
            });
            if let Some((place, units)) = hit {
                let error = Error { reader, place, message: d.message.clone() };
                out.push(Diagnosed { error, units });
            }
        }
    }
    Ok(out)
}

/// The movers that the source was found to name at `at`: a name can have several
/// declarations. All tokens that one invocation pastes are at one place, and an
/// error does not say which of them it is about, so all of theirs are taken.
pub(super) fn named(rows: &Found, at: &Place, movers: &BTreeSet<Digest>) -> BTreeSet<Digest> {
    let least = Place { written: at.written.clone(), invocation: None };
    let from = rows.range((least, Digest([0; 32]))..);
    let here = from.take_while(|(place, _)| place.written == at.written).filter(|(place, _)| {
        // The front end can leave out where an invocation is.
        let one = |a: &Option<Point>, b: &Option<Point>| a == b || a.is_none() || b.is_none();
        one(&place.invocation, &at.invocation)
    });
    here.map(|&(_, key)| key).filter(|key| movers.contains(key)).collect()
}

impl Index<'_> {
    /// The places of what an error is about, before the edits: its subjects, then
    /// its caret, and if no file has their characters then the invocation that made
    /// them. None that an edit touches.
    pub(super) fn unedited(&self, d: &Diagnostic) -> Vec<Place> {
        let known = |s: &&crate::verify_diagnostics::Site| {
            let judged = Content { size: s.file.size, content: s.file.content };
            self.content(&s.file.path, true) == Some(judged)
        };
        let source = |s: &crate::verify_diagnostics::Site| -> Point {
            (s.file.path.clone(), before(self.image, &s.file.path, s.lo.into()))
        };
        let mark = d.sites.iter().find(|s| s.kind == Kind::Expansion).filter(known);
        let of = |kind| d.sites.iter().filter(move |s| s.kind == kind);
        let mut written = of(Kind::Subject).chain(of(Kind::Caret)).peekable();
        if written.peek().is_none() {
            let mark = mark.filter(|s| !self.edited(&s.file.path, s.lo.into(), s.hi.into()));
            let place = mark.map(|s| Place { written: None, invocation: Some(source(s)) });
            return place.into_iter().collect();
        }
        let mut places = Vec::new();
        for s in written.filter(known) {
            if !self.edited(&s.file.path, s.lo.into(), s.lo.into()) {
                places.push(Place { written: Some(source(s)), invocation: mark.map(source) });
            }
        }
        places
    }

    /// Whether an edit is in `lo..=hi` of the image, or ends or begins there, or is
    /// in the body of a macro whose invocation is there.
    fn edited(&self, path: &[u8], lo: u64, hi: u64) -> bool {
        let meets = |a: u64, b: u64| a <= hi && lo <= b;
        let file = self.image.find(path).map(|i| &self.image.files[i]);
        let mut spans = file.into_iter().flat_map(|file| &file.spans);
        let mut rows = self.post.get(path).into_iter().flatten().filter(|row| row.edited);
        spans.any(|s| meets(s.post_lo, s.post_hi)) || rows.any(|row| meets(row.lo, row.hi))
    }
}
