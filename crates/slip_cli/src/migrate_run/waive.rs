//! WP-952. The line `waive` of the steps file: someone looked at a cause of the list
//! of WP-945 and decided that it is no reason against its readers
//! (`spec/landed/migrate/WP-952.md`).
//!
//! This is the one place where a reader is accepted that the judge refused, and only
//! one whose compiled code a judge found equal in this run. It changes no row, no
//! plan and no image.
use std::collections::{BTreeMap, BTreeSet};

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
    /// None is a reason that is no row of the records.
    pub rows: BTreeSet<Option<Row>>,
    pub place: String,
    pub message: String,
}

/// What the judge says of one refused reader besides its rows.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Refused {
    /// It has a verdict, and its image parses.
    pub judged: bool,
    /// Verify has nothing against it but findings.
    pub by_rows: bool,
    /// Each of these findings is in a cause.
    pub listed: bool,
    /// The outcome judge that ran on the image of this reader in this run and found
    /// its code equal. Equal records are no such judge: another compiler than the
    /// front end can call another function where they say the same.
    pub equal_by: Option<&'static str>,
}

/// A reader that the judge refuses and the steps file accepts. Only
/// [`Waived::of`] makes one: no option and no other rule accepts such a reader.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Waived {
    reader: Digest,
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
        found_equal(reader, refused)?;
        if !said.by_rows {
            return Err("verify has more against it than rows".into());
        }
        if !said.listed {
            return Err("not every row of it is in the list".into());
        }
        if causes.is_empty() {
            return Err("the list has no cause of it".into());
        }
        for (cause, line) in causes {
            if !cause.readers.contains(&reader) {
                return Err(format!("{} is no cause of it", cause.id));
            }
            check(cause, line, refused)?;
        }
        Ok(Self { reader })
    }

    pub fn reader(&self) -> Digest {
        self.reader
    }
}

const NOT_COMPARED: &str = "not compared: no judge of compiled code ran on it and found it equal";

/// The judge that found the compiled code of `reader` equal in this run. The one
/// condition under which a line accepts a reader: whatever else a judge says, and
/// that none was asked, is not that.
fn found_equal(
    reader: Digest,
    refused: &BTreeMap<Digest, Refused>,
) -> Result<&'static str, String> {
    refused.get(&reader).and_then(|said| said.equal_by).ok_or_else(|| NOT_COMPARED.into())
}

/// Whether `line` accepts `cause`. The error says why it does not.
fn check(
    cause: &Cause,
    line: &WaiverStep,
    refused: &BTreeMap<Digest, Refused>,
) -> Result<(), String> {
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
    if cause.rows.contains(&Some(Row::Differs)) {
        return Err("not waivable: a row of the item differs, or is not shown to be equal".into());
    }
    for reader in &cause.readers {
        found_equal(*reader, refused)?;
    }
    if cause.rows != BTreeSet::from([Some(Row::Equal)]) {
        return Err("not waivable: the item is no row of the front end's records".into());
    }
    Ok(())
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
    let items = causes.iter().map(|cause| Item {
        id: cause.id.clone(),
        judges: cause.readers.iter().filter_map(|id| found_equal(*id, refused).ok()).collect(),
        readers: cause.readers.len(),
        place: cause.place.clone(),
        message: cause.message.clone(),
        reason: of[&*cause.id].reason.clone(),
    });
    Ok(Decision::All(Accepted { readers, items: items.collect() }))
}

/// The count of the output and of the summary.
const COUNT: &str = "waived_uncertified";

impl Accepted {
    pub fn each(&self) -> &[Waived] {
        &self.readers
    }

    pub fn readers(&self) -> BTreeSet<Digest> {
        self.readers.iter().map(Waived::reader).collect()
    }

    /// One line for the count, and one for each item.
    pub fn lines(&self) -> Vec<String> {
        let (readers, items) = (self.readers.len(), self.items.len());
        let mut out = vec![format!("{COUNT} {readers} reader(s), {items} item(s)")];
        out.extend(self.items.iter().map(|item| {
            let judges: Vec<_> = item.judges.iter().copied().collect();
            format!(
                "waive {} at {}: {}, {} reader(s), equal by {}: \"{}\"",
                item.id,
                item.place,
                item.message,
                item.readers,
                judges.join(", "),
                item.reason
            )
        }));
        out
    }

    pub fn json(&self) -> Value {
        let items = self.items.iter().map(|item| {
            let judges = item.judges.iter().map(|judge| Value::Str((*judge).into()));
            json_obj(vec![
                ("id", Value::Str(item.id.clone())),
                ("equal_by", Value::Array(judges.collect())),
                ("place", Value::Str(item.place.clone())),
                ("message", Value::Str(item.message.clone())),
                ("readers", json_u64(item.readers as u64)),
                ("reason", Value::Str(item.reason.clone())),
            ])
        });
        let count = [("readers", self.readers.len()), ("items", self.items.len())];
        let count = count.map(|(name, n)| (name, json_u64(n as u64)));
        json_obj(vec![(COUNT, json_obj(count.to_vec())), ("items", Value::Array(items.collect()))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef";
    const JUDGE: &str = "the compiled comparison";
    const EQUAL: Refused =
        Refused { judged: true, by_rows: true, listed: true, equal_by: Some(JUDGE) };

    fn d(byte: u8) -> Digest {
        Digest([byte; 32])
    }

    fn cause(row: Option<Row>) -> Cause {
        Cause {
            id: ID.into(),
            evidence: "ab".repeat(32),
            readers: BTreeSet::from([d(1)]),
            never: None,
            rows: BTreeSet::from([row]),
            place: "a.h:1:2".into(),
            message: "a row".into(),
        }
    }

    fn line() -> WaiverStep {
        let [id, evidence, reason] = [ID, "abababab", "seen"].map(str::to_owned);
        WaiverStep { line: 1, differs: false, id, evidence, reason }
    }

    /// What the reader and the line for its one cause come to.
    fn of(said: Refused, cause: &Cause) -> Result<Waived, String> {
        Waived::of(d(1), &BTreeMap::from([(d(1), said)]), &[(cause, &line())])
    }

    fn refuses(answer: Result<Waived, String>, why: &str) {
        let error = answer.unwrap_err();
        assert!(error.contains(why), "{error}");
    }

    /// §3: one kind of reader is accepted.
    #[test]
    fn wp952_only_a_reader_that_a_judge_found_equal_is_accepted() {
        let [equal, differs] = [Row::Equal, Row::Differs].map(|row| cause(Some(row)));
        assert_eq!(of(EQUAL, &equal), Ok(Waived { reader: d(1) }));
        refuses(of(Refused { equal_by: None, ..EQUAL }, &equal), "not compared: ");
        refuses(of(EQUAL, &differs), "not waivable: a row of the item differs");
        // The refusal of the comparison itself is no row.
        refuses(of(Refused { equal_by: None, ..EQUAL }, &cause(None)), "not compared: ");
    }

    /// §3: what no line accepts, for a reader that the line would accept otherwise.
    #[test]
    fn wp952_nothing_but_equal_rows_is_accepted() {
        let rows = cause(Some(Row::Equal));
        for (said, why) in [
            (Refused { judged: false, ..EQUAL }, "no verdict"),
            (Refused { by_rows: false, ..EQUAL }, "more against it than rows"),
            (Refused { listed: false, ..EQUAL }, "not every row"),
        ] {
            refuses(of(said, &rows), why);
        }
        let mixed = |row| BTreeSet::from([row, Some(Row::Equal)]);
        for (cause, why) in [
            (Cause { never: Some("for a reason"), ..rows.clone() }, "not waivable: for a reason"),
            (Cause { rows: mixed(None), ..rows.clone() }, "is no row of the front end's records"),
            (Cause { rows: mixed(Some(Row::Differs)), ..rows.clone() }, "a row of the item"),
            (Cause { rows: BTreeSet::new(), ..rows.clone() }, "is no row of the front end's"),
            (Cause { evidence: "cd".repeat(32), ..rows.clone() }, "stale: the evidence"),
            (Cause { id: "f".repeat(16), ..rows.clone() }, "stale: it is not about"),
            (Cause { readers: BTreeSet::from([d(2)]), ..rows.clone() }, "is no cause of it"),
        ] {
            refuses(of(EQUAL, &cause), why);
        }
        let refused = BTreeMap::from([(d(1), EQUAL)]);
        assert!(Waived::of(d(1), &refused, &[]).is_err());
        assert!(Waived::of(d(2), &refused, &[(&rows, &line())]).is_err());
    }

    /// §4: the item is one decision about all its readers, and each of them needs its
    /// own judge.
    #[test]
    fn wp952_one_reader_that_was_not_compared_takes_the_item_from_waive() {
        let both = BTreeSet::from([d(1), d(2)]);
        let cause = Cause { readers: both.clone(), ..cause(Some(Row::Equal)) };
        let run = |second, but_for: Option<&BTreeSet<Digest>>| {
            let refused = BTreeMap::from([(d(1), EQUAL), (d(2), second)]);
            let causes = std::slice::from_ref(&cause);
            decide(&[line()], causes, &refused, but_for, &|id| id.to_string())
        };
        let error = run(Refused { equal_by: None, ..EQUAL }, Some(&both)).unwrap_err();
        assert!(error.contains(NOT_COMPARED), "{error}");
        let Decision::All(accepted) = run(EQUAL, Some(&both)).unwrap() else { panic!() };
        assert_eq!(accepted.readers(), both);
        assert_eq!(accepted.lines()[0], "waived_uncertified 2 reader(s), 1 item(s)");
        // Something else is wrong with the image.
        for but_for in [None, Some(&BTreeSet::from([d(1), d(3)]))] {
            assert!(run(EQUAL, but_for).unwrap_err().contains("more than its readers"));
        }
    }

    /// §3: a reader with a cause that no line is about stays refused.
    #[test]
    fn wp952_a_second_cause_keeps_the_reader_refused() {
        let first = cause(Some(Row::Equal));
        let second = Cause { id: "f".repeat(16), ..first.clone() };
        let refused = BTreeMap::from([(d(1), EQUAL)]);
        let readers = BTreeSet::from([d(1)]);
        let causes = [first, second];
        let name = |id: &Digest| id.to_string();
        let decision = decide(&[line()], &causes, &refused, Some(&readers), &name);
        let Decision::Some(waived) = decision.unwrap() else { panic!() };
        assert_eq!(waived, BTreeSet::from([ID.to_owned()]));
    }
}
