//! WP-952. The lines `waive` and `accept-change` of the steps file: someone
//! looked at a cause of the list of WP-945 and decided that it is no reason
//! against its readers (`spec/landed/migrate/WP-952.md`).
//!
//! This is the one place where a reader is accepted that the judge refused. It
//! changes no row, no plan and no image.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::migrate::WaiverStep;

use super::{Value, json_obj, json_u64};

/// What a row of the front end's records says of the two images.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Row {
    /// All that is recorded is equal in both. It is only not certified.
    Equal,
    /// Something recorded differs, or verify does not say that nothing does.
    Differs,
}

/// One cause of the list.
#[derive(Clone, Debug)]
pub(super) struct Cause {
    pub id: String,
    pub evidence: String,
    pub readers: BTreeSet<Digest>,
    /// Why no line accepts it, whatever its rows say.
    pub never: Option<&'static str>,
    /// It is a refusal of the compiled comparison.
    pub compiled: bool,
    /// None is a reason that is no row of the records.
    pub rows: BTreeSet<Option<Row>>,
    pub place: String,
    pub message: String,
}

/// What the judge says of one refused reader besides its rows.
#[derive(Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Refused {
    /// It has a verdict, and its image parses.
    pub judged: bool,
    /// Verify has nothing against it but findings.
    pub by_rows: bool,
    /// Each of these findings is in a cause.
    pub listed: bool,
    /// The compiler of its command gives no answer for the image, for a reason
    /// that names nothing: the image may not compile.
    pub not_compiled: bool,
    /// The outcome judge that was asked for this reader in this run and found the
    /// image equal. Equal records are no such judge: another compiler than the front
    /// end can call another function where they say the same.
    pub equal_by: Option<&'static str>,
}

/// What it means to accept a cause. The directive says the first or one of the
/// other two.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    /// The rows are equal, and an outcome judge found each reader equal.
    Uncertified,
    /// The rows are equal, and for some reader no outcome was compared.
    Unjudged,
    /// A row differs.
    Differing,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Uncertified, Self::Unjudged, Self::Differing];

    fn count_name(self) -> &'static str {
        match self {
            Self::Uncertified => "waived_uncertified",
            Self::Unjudged => "waived_unjudged",
            Self::Differing => "waived_differing",
        }
    }

    fn directive(self) -> &'static str {
        if self == Self::Uncertified { "waive" } else { "accept-change" }
    }
}

impl Cause {
    fn kind(&self, refused: &BTreeMap<Digest, Refused>) -> Kind {
        let equal = |id| refused.get(id).is_some_and(|said| said.equal_by.is_some());
        if self.rows.contains(&Some(Row::Differs)) {
            Kind::Differing
        } else if self.readers.iter().all(equal) {
            Kind::Uncertified
        } else {
            Kind::Unjudged
        }
    }
}

/// A reader that the judge refuses and the steps file accepts. Only
/// [`Waived::of`] makes one: no option and no other rule accepts such a reader.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Waived {
    reader: Digest,
    /// The worst that is accepted of it.
    kind: Kind,
}

impl Waived {
    /// `causes` are all that the list has of the reader, each with the line for
    /// it. The error says what no line accepts.
    fn of(
        reader: Digest,
        refused: &BTreeMap<Digest, Refused>,
        causes: &[(&Cause, &WaiverStep)],
    ) -> Result<Self, String> {
        let said = refused.get(&reader).filter(|said| said.judged).ok_or("it has no verdict")?;
        if said.not_compiled {
            return Err("its compiler gives no answer for the image".into());
        }
        if !said.by_rows {
            return Err("verify has more against it than rows".into());
        }
        if !said.listed {
            return Err("not every row of it is in the list".into());
        }
        if causes.is_empty() {
            return Err("the list has no cause of it".into());
        }
        let own = if said.equal_by.is_some() { Kind::Uncertified } else { Kind::Unjudged };
        let mut kind = own;
        for (cause, line) in causes {
            if !cause.readers.contains(&reader) {
                return Err(format!("{} is no cause of it", cause.id));
            }
            if own == Kind::Unjudged && !line.differs {
                return Err(NOT_COMPARED.into());
            }
            if check(cause, line, refused)? == Kind::Differing {
                kind = Kind::Differing;
            }
        }
        Ok(Self { reader, kind })
    }

    pub fn reader(&self) -> Digest {
        self.reader
    }
}

const NOT_COMPARED: &str = "not waivable here: no outcome was compared";

/// What `line` accepts with `cause`. The error says why it cannot.
fn check(
    cause: &Cause,
    line: &WaiverStep,
    refused: &BTreeMap<Digest, Refused>,
) -> Result<Kind, String> {
    if line.id != cause.id {
        return Err(format!("stale: it is not about {}", cause.id));
    }
    if !cause.evidence.starts_with(&line.evidence) {
        let now = &cause.evidence[..WaiverStep::EVIDENCE_MIN];
        return Err(format!(
            "stale: the evidence of the item is `{now}` now, so it is not what was looked at"
        ));
    }
    if let Some(never) = cause.never {
        return Err(format!("not waivable: {never}"));
    }
    if cause.compiled {
        return Err("not waivable here: the compiled comparison refuses the item".into());
    }
    let has = |row| cause.rows.contains(&row);
    if cause.rows.is_empty() || has(None) {
        return Err("not waivable: the item is no row of the front end's records".into());
    }
    let kind = cause.kind(refused);
    match (line.differs, kind) {
        (false, Kind::Unjudged) => {
            Err(format!("{NOT_COMPARED}; `accept-change` accepts a change that nothing shows"))
        }
        (false, Kind::Differing) => {
            Err("not waivable with `waive`: a row of the item differs, or is not \
                              shown to be equal; `accept-change` accepts it"
                .into())
        }
        (true, Kind::Uncertified) => Err("not waivable with `accept-change`: all that is \
                                          recorded and all that is compared is equal; `waive` \
                                          accepts it"
            .into()),
        _ => Ok(kind),
    }
}

/// What the lines accept of one image.
#[derive(Clone, Debug, Default)]
pub(super) struct Accepted {
    readers: Vec<Waived>,
    items: Vec<Item>,
}

#[derive(Clone, Debug)]
struct Item {
    id: String,
    kind: Kind,
    /// The judges that found its readers equal.
    judges: BTreeSet<&'static str>,
    readers: usize,
    place: String,
    message: String,
    reason: String,
}

/// What the lines come to for the image that the run ends on.
#[derive(Debug)]
pub(super) enum Decision {
    /// Every refused reader is accepted.
    All(Accepted),
    /// Some reader has another reason. These items are waived.
    Some(BTreeSet<String>),
}

/// The error of a line that names nothing, since the judge refuses no reader.
pub(super) fn no_list(lines: &[WaiverStep]) -> Option<String> {
    let line = lines.first()?;
    Some(named(line, "stale: the judge accepts every reader, so there is no such item"))
}

fn named(line: &WaiverStep, why: &str) -> String {
    format!(
        "migrate run: `{} {}` in line {} of the steps file: {why}; nothing is published",
        line.directive(),
        line.id,
        line.line
    )
}

/// Applies `lines` to the list. `but_for` are the readers without which the image
/// could be published, None if something else is wrong with it. An error is about
/// a line that cannot be applied, and then nothing is published.
pub(super) fn decide(
    lines: &[WaiverStep],
    causes: &[Cause],
    refused: &BTreeMap<Digest, Refused>,
    but_for: Option<&BTreeSet<Digest>>,
    name: &dyn Fn(&Digest) -> String,
) -> Result<Decision, String> {
    let mut of = BTreeMap::new();
    for line in lines {
        let cause = causes.iter().find(|cause| cause.id == line.id);
        let cause = cause.ok_or_else(|| named(line, "stale: the list has no such item"))?;
        check(cause, line, refused).map_err(|why| named(line, &why))?;
        of.insert(&*cause.id, line);
    }
    let waived = || of.keys().map(|id| (*id).to_owned()).collect();
    let mut readers = Vec::new();
    for reader in refused.keys() {
        let own = || causes.iter().filter(|cause| cause.readers.contains(reader));
        let lines = own().filter_map(|cause| Some((cause, *of.get(&*cause.id)?)));
        let lines: Vec<_> = lines.collect();
        let Some((_, line)) = lines.first().filter(|_| lines.len() == own().count()) else {
            continue;
        };
        let accepted = Waived::of(*reader, refused, &lines);
        let why = |why| named(line, &format!("not waivable for {}: {why}", name(reader)));
        readers.push(accepted.map_err(why)?);
    }
    if readers.len() < refused.len() || causes.iter().any(|cause| !of.contains_key(&*cause.id)) {
        return Ok(Decision::Some(waived()));
    }
    let accepted: BTreeSet<_> = readers.iter().map(Waived::reader).collect();
    if readers.is_empty() || !but_for.is_some_and(|readers| readers.is_subset(&accepted)) {
        let why = "not waivable: the image is refused for more than its readers";
        return Err(lines.first().map_or_else(|| why.into(), |line| named(line, why)));
    }
    let items = causes.iter().map(|cause| {
        let line = of[&*cause.id];
        Item {
            id: cause.id.clone(),
            kind: cause.kind(refused),
            judges: cause.readers.iter().filter_map(|id| refused.get(id)?.equal_by).collect(),
            readers: cause.readers.len(),
            place: cause.place.clone(),
            message: cause.message.clone(),
            reason: line.reason.clone(),
        }
    });
    Ok(Decision::All(Accepted { readers, items: items.collect() }))
}

impl Accepted {
    pub fn each(&self) -> &[Waived] {
        &self.readers
    }

    pub fn readers(&self) -> BTreeSet<Digest> {
        self.readers.iter().map(Waived::reader).collect()
    }

    /// The readers of which `kind` is the worst, and the items of that kind.
    fn count(&self, kind: Kind) -> [usize; 2] {
        let readers = self.readers.iter().filter(|r| r.kind == kind).count();
        [readers, self.items.iter().filter(|i| i.kind == kind).count()]
    }

    /// What the first line of the output says after the number of the readers: all
    /// that may change what a program does, with each place.
    pub fn first_line(&self) -> String {
        let mut out = String::new();
        for kind in [Kind::Differing, Kind::Unjudged] {
            let [readers, items] = self.count(kind);
            if readers + items > 0 {
                let places = self.items.iter().filter(|i| i.kind == kind).map(|i| &*i.place);
                let places: Vec<_> = places.collect::<BTreeSet<_>>().into_iter().collect();
                let name = kind.count_name();
                let _ = write!(out, ", {name} {readers}: {}", places.join(", "));
            }
        }
        out
    }

    /// One line for each count that is not 0, and one for each item.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for kind in Kind::ALL {
            let [readers, items] = self.count(kind);
            if readers + items > 0 {
                out.push(format!("{} {readers} reader(s), {items} item(s)", kind.count_name()));
            }
            for item in self.items.iter().filter(|i| i.kind == kind) {
                let judged = match kind {
                    Kind::Uncertified => {
                        let judges: Vec<_> = item.judges.iter().copied().collect();
                        format!("equal by {}", judges.join(", "))
                    }
                    Kind::Unjudged => "no outcome was compared".into(),
                    Kind::Differing => "a row differs".into(),
                };
                out.push(format!(
                    "{} {} at {}: {}, {} reader(s), {judged}: \"{}\"",
                    kind.directive(),
                    item.id,
                    item.place,
                    item.message,
                    item.readers,
                    item.reason
                ));
            }
        }
        out
    }

    pub fn json(&self) -> Value {
        let count = |kind| {
            let [readers, items] = self.count(kind);
            let of = [("readers", readers), ("items", items)];
            json_obj(of.map(|(name, n)| (name, json_u64(n as u64))).to_vec())
        };
        let items = self.items.iter().map(|item| {
            let judges = item.judges.iter().map(|judge| Value::Str((*judge).into()));
            json_obj(vec![
                ("id", Value::Str(item.id.clone())),
                ("directive", Value::Str(item.kind.directive().into())),
                ("counted", Value::Str(item.kind.count_name().into())),
                ("equal_by", Value::Array(judges.collect())),
                ("place", Value::Str(item.place.clone())),
                ("message", Value::Str(item.message.clone())),
                ("readers", json_u64(item.readers as u64)),
                ("reason", Value::Str(item.reason.clone())),
            ])
        });
        let mut fields: Vec<_> =
            Kind::ALL.map(|kind| (kind.count_name(), count(kind))).into_iter().collect();
        fields.push(("items", Value::Array(items.collect())));
        json_obj(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef";
    const JUDGE: &str = "the compiled comparison";

    fn d(byte: u8) -> Digest {
        Digest([byte; 32])
    }

    fn cause(row: Option<Row>) -> Cause {
        Cause {
            id: ID.into(),
            evidence: "ab".repeat(32),
            readers: BTreeSet::from([d(1)]),
            never: None,
            compiled: false,
            rows: BTreeSet::from([row]),
            place: "a.h:1:2".into(),
            message: "a row".into(),
        }
    }

    fn line(differs: bool) -> WaiverStep {
        let [id, evidence, reason] = [ID, "abababab", "seen"].map(str::to_owned);
        WaiverStep { line: 1, differs, id, evidence, reason }
    }

    fn said(equal_by: Option<&'static str>) -> Refused {
        Refused { judged: true, by_rows: true, listed: true, not_compiled: false, equal_by }
    }

    fn of(said: Refused, cause: &Cause, differs: bool) -> Result<Kind, String> {
        let refused = BTreeMap::from([(d(1), said)]);
        Waived::of(d(1), &refused, &[(cause, &line(differs))]).map(|waived| waived.kind)
    }

    fn refuses(answer: Result<Kind, String>, why: &str) {
        let error = answer.unwrap_err();
        assert!(error.contains(why), "{error}");
    }

    /// §3: which line accepts a reader depends on its rows and on whether an outcome was
    /// compared for it.
    #[test]
    fn wp952_each_line_accepts_its_own_kind_of_reader() {
        let (equal, differs) = (cause(Some(Row::Equal)), cause(Some(Row::Differs)));
        assert_eq!(of(said(Some(JUDGE)), &equal, false), Ok(Kind::Uncertified));
        assert_eq!(of(said(None), &equal, true), Ok(Kind::Unjudged));
        assert_eq!(of(said(None), &differs, true), Ok(Kind::Differing));
        assert_eq!(of(said(Some(JUDGE)), &differs, true), Ok(Kind::Differing));
        refuses(of(said(None), &equal, false), NOT_COMPARED);
        refuses(of(said(None), &differs, false), "not waivable");
        refuses(of(said(Some(JUDGE)), &differs, false), "`accept-change` accepts it");
        refuses(of(said(Some(JUDGE)), &equal, true), "`waive` accepts it");
    }

    /// §3: what no line accepts, for a reader that the line would accept otherwise.
    #[test]
    fn wp952_nothing_but_rows_is_accepted() {
        let whole = said(None);
        let rows = cause(Some(Row::Differs));
        for (said, why) in [
            (Refused { judged: false, ..whole }, "no verdict"),
            (Refused { not_compiled: true, ..whole }, "no answer for the image"),
            (Refused { by_rows: false, ..whole }, "more against it than rows"),
            (Refused { listed: false, ..whole }, "not every row"),
        ] {
            refuses(of(said, &rows, true), why);
        }
        let mixed = BTreeSet::from([None, Some(Row::Differs)]);
        for (cause, why) in [
            (Cause { never: Some("for a reason"), ..rows.clone() }, "not waivable: for a reason"),
            (Cause { compiled: true, ..rows.clone() }, "not waivable here: the compiled"),
            (Cause { rows: mixed, ..rows.clone() }, "is no row of the front end's records"),
            (Cause { rows: BTreeSet::new(), ..rows.clone() }, "is no row of the front end's"),
            (Cause { evidence: "cd".repeat(32), ..rows.clone() }, "stale: the evidence"),
            (Cause { id: "f".repeat(16), ..rows.clone() }, "stale: it is not about"),
            (Cause { readers: BTreeSet::from([d(2)]), ..rows.clone() }, "is no cause of it"),
        ] {
            refuses(of(whole, &cause, true), why);
        }
        let refused = BTreeMap::from([(d(1), whole)]);
        assert!(Waived::of(d(1), &refused, &[]).is_err());
        assert!(Waived::of(d(2), &refused, &[(&rows, &line(true))]).is_err());
    }

    /// §3: the item is one decision about all its readers, so one of them that nobody
    /// compared is enough.
    #[test]
    fn wp952_one_reader_that_was_not_compared_takes_the_item_from_waive() {
        let both = BTreeSet::from([d(1), d(2)]);
        let cause = Cause { readers: both.clone(), ..cause(Some(Row::Equal)) };
        let refused = BTreeMap::from([(d(1), said(Some(JUDGE))), (d(2), said(None))]);
        let run = |differs, but_for: Option<&BTreeSet<Digest>>| {
            let lines = [line(differs)];
            decide(&lines, std::slice::from_ref(&cause), &refused, but_for, &|id| id.to_string())
        };
        assert!(run(false, Some(&both)).unwrap_err().contains(NOT_COMPARED));
        let Decision::All(accepted) = run(true, Some(&both)).unwrap() else { panic!() };
        assert_eq!(accepted.readers(), both);
        assert_eq!(accepted.count(Kind::Unjudged), [1, 1]);
        assert_eq!(accepted.first_line(), ", waived_unjudged 1: a.h:1:2");
        // Something else is wrong with the image.
        for but_for in [None, Some(&BTreeSet::from([d(1), d(3)]))] {
            assert!(run(true, but_for).unwrap_err().contains("more than its readers"));
        }
    }

    /// §3: a reader with a cause that no line is about stays refused.
    #[test]
    fn wp952_a_second_cause_keeps_the_reader_refused() {
        let first = cause(Some(Row::Differs));
        let second = Cause { id: "f".repeat(16), ..first.clone() };
        let refused = BTreeMap::from([(d(1), said(None))]);
        let readers = BTreeSet::from([d(1)]);
        let causes = [first, second];
        let name = |id: &Digest| id.to_string();
        let decision = decide(&[line(true)], &causes, &refused, Some(&readers), &name);
        let Decision::Some(waived) = decision.unwrap() else { panic!() };
        assert_eq!(waived, BTreeSet::from([ID.to_owned()]));
    }
}
