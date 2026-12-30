//! WP-952. The line `waive` of the steps file: someone looked at a cause of the list
//! of WP-945 and decided that it is no reason against its readers
//! (`spec/landed/migrate/WP-952.md`).
//!
//! This is the one place where a reader is accepted that the judge refused, and only
//! one whose compiled code a judge found equal in this run, or one in which nothing
//! but the text of names differs, if the line `waive-class name-text` is there
//! (`spec/landed/migrate/WP-963.md`). It changes no row, no plan and no image.
use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{ClassWaiver, WaiverStep};
use slip_model::outcome_digest::OutcomeRow;

use super::second::NameText;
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
    /// Why no `waive` accepts it, whatever its rows say.
    pub never: Option<&'static str>,
    /// It is that the text of names differs in its readers, which only the line
    /// `waive-class name-text` accepts.
    pub name_text: bool,
    /// None is a reason that is no row of the records.
    pub rows: BTreeSet<Option<Row>>,
    pub place: String,
    pub message: String,
}

/// What the judge says of one refused reader besides its rows.
#[derive(Clone, Debug, Default)]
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
    /// Its rows that differ by a name's text, if nothing else speaks against it: the
    /// judge asks that, and not this module.
    pub name_text: NameText,
}

/// A reader that the judge refuses and the steps file accepts. Only
/// [`Waived::of`] and [`Waived::by_class`] make one: no option and no other rule
/// accepts such a reader.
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

    /// The same by the line `waive-class name-text`, with the rows that it accepts.
    /// `causes` are all that the list has of the reader. `None`: the line does not
    /// accept it.
    fn by_class<'a>(
        reader: Digest,
        refused: &BTreeMap<Digest, Refused>,
        mut causes: impl Iterator<Item = &'a Cause>,
    ) -> Option<(Self, NameText)> {
        let said = refused.get(&reader).filter(|said| said.judged)?;
        let own = causes.next()?;
        let alone = own.name_text && own.readers.contains(&reader) && causes.next().is_none();
        let rows = Some(&said.name_text).filter(|rows| alone && !rows.is_empty())?;
        Some((Self { reader }, rows.clone()))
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
    /// By a `waive` line each.
    readers: Vec<Waived>,
    items: Vec<Item>,
    /// By the line `waive-class name-text`: each with its name and its rows.
    name_text: Vec<(Waived, String, NameText)>,
}

impl Accepted {
    /// The ids of the items that a line accepts.
    pub fn items(&self) -> BTreeSet<String> {
        self.items.iter().map(|item| item.id.clone()).collect()
    }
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

/// Applies `lines`, and the line `class`, to the list. `but_for` are the readers without which the image
/// could be published, None if something else is wrong with it. An error is about
/// a line that cannot be applied, and then nothing is published.
pub(super) fn decide(
    (lines, class): (&[WaiverStep], Option<&ClassWaiver>),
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
    let (mut readers, mut name_text) = (Vec::new(), Vec::new());
    for reader in refused.keys() {
        let own = || causes.iter().filter(|cause| cause.readers.contains(reader));
        if let Some((waived, rows)) = class.and_then(|_| Waived::by_class(*reader, refused, own()))
        {
            name_text.push((waived, name(reader), rows));
            continue;
        }
        let lines = own().filter_map(|cause| Some((cause, *of.get(&*cause.id)?)));
        let lines: Vec<_> = lines.collect();
        let Some((_, line)) = lines.first().filter(|_| lines.len() == own().count()) else {
            continue;
        };
        let accepted = Waived::of(*reader, refused, &lines);
        let why = |why| named(line, &format!("not waivable for {}: {why}", name(reader)));
        readers.push(accepted.map_err(why)?);
    }
    let of_class: BTreeSet<_> = name_text.iter().map(|(waived, ..)| waived.reader()).collect();
    let covered = |cause: &&Cause| {
        let by_class = cause.name_text && cause.readers.is_subset(&of_class);
        of.contains_key(&*cause.id) || by_class && !cause.readers.is_empty()
    };
    let all =
        readers.len() + name_text.len() == refused.len() && causes.iter().all(|c| covered(&c));
    if !all || lines.is_empty() && name_text.is_empty() {
        let waived = causes.iter().filter(covered).map(|cause| cause.id.clone()).collect();
        return Ok(Decision::Some(waived));
    }
    let mut accepted = of_class;
    accepted.extend(readers.iter().map(Waived::reader));
    if accepted.is_empty() || !but_for.is_some_and(|readers| readers.is_subset(&accepted)) {
        let why = "not waivable: the image is refused for more than its readers";
        let of_class = |line: &ClassWaiver| {
            format!(
                "migrate run: `{} {}` in line {} of the steps file: {why}; nothing is published",
                ClassWaiver::DIRECTIVE,
                ClassWaiver::CLASS,
                line.line
            )
        };
        let line = lines.first().map(|line| named(line, why)).or(class.map(of_class));
        return Err(line.unwrap_or_else(|| why.into()));
    }
    let items = causes.iter().filter(|cause| of.contains_key(&*cause.id)).map(|cause| Item {
        id: cause.id.clone(),
        judges: cause.readers.iter().filter_map(|id| found_equal(*id, refused).ok()).collect(),
        readers: cause.readers.len(),
        place: cause.place.clone(),
        message: cause.message.clone(),
        reason: of[&*cause.id].reason.clone(),
    });
    Ok(Decision::All(Accepted { readers, items: items.collect(), name_text }))
}

/// The count of the output and of the summary.
const COUNT: &str = "waived_uncertified";

impl Accepted {
    pub fn each(&self) -> impl Iterator<Item = &Waived> {
        self.readers.iter().chain(self.name_text.iter().map(|(waived, ..)| waived))
    }

    pub fn readers(&self) -> BTreeSet<Digest> {
        self.each().map(Waived::reader).collect()
    }

    /// How many readers a `waive` line accepts.
    pub fn by_item(&self) -> usize {
        self.readers.len()
    }

    /// The readers that the line `waive-class name-text` accepts.
    pub fn by_name_text(&self) -> impl Iterator<Item = Digest> + Clone {
        self.name_text.iter().map(|(waived, ..)| waived.reader())
    }

    /// One line for the count, and one for each item. None if there is no `waive`.
    pub fn lines(&self) -> Vec<String> {
        let (readers, items) = (self.readers.len(), self.items.len());
        if items == 0 {
            return Vec::new();
        }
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

    /// `None` if there is no `waive`.
    pub fn json(&self) -> Option<Value> {
        if self.items.is_empty() {
            return None;
        }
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
        let count = (COUNT, json_obj(count.to_vec()));
        Some(json_obj(vec![count, ("items", Value::Array(items.collect()))]))
    }
}

/// What the line `waive-class name-text` accepts of the published image, for the
/// report of a run that has it: nothing too.
#[derive(Clone, Copy)]
pub(super) struct ByNameText<'a> {
    line: &'a ClassWaiver,
    accepted: &'a [(Waived, String, NameText)],
}

impl<'a> ByNameText<'a> {
    pub const FIELD: &'static str = "waived_name_text";

    pub fn of(line: &'a ClassWaiver, accepted: Option<&'a Accepted>) -> Self {
        Self { line, accepted: accepted.map_or(&[], |accepted| &accepted.name_text) }
    }

    fn rows(self) -> impl Iterator<Item = (&'a str, &'a OutcomeRow)> {
        let of = |(_, name, rows): &'a (Waived, String, NameText)| {
            rows.iter().map(move |row| (&**name, &**row))
        };
        self.accepted.iter().flat_map(of)
    }

    /// The counts, as the first line of the output has them.
    pub fn count(self) -> String {
        format!("{} {} readers / {} rows", Self::FIELD, self.accepted.len(), self.rows().count())
    }

    /// The counts with the reason, and a line for each row.
    pub fn lines(self) -> impl Iterator<Item = String> {
        let row = |(reader, row): (&str, &OutcomeRow)| {
            let file = String::from_utf8_lossy(&row.file);
            let at =
                if file.is_empty() { "no file".into() } else { format!("{file}:{}", row.offset) };
            format!("name text of {} at {at}, read by {reader}", row.name)
        };
        let count = format!("{}: \"{}\"", self.count(), self.line.reason);
        std::iter::once(count).chain(self.rows().map(row))
    }

    pub fn json(self) -> Value {
        let item = |(reader, row): (&str, &OutcomeRow)| {
            let file = String::from_utf8_lossy(&row.file).into_owned();
            let [file, offset] = if file.is_empty() {
                [Value::Null, Value::Null]
            } else {
                [Value::Str(file), json_u64(row.offset)]
            };
            json_obj(vec![
                ("reader", Value::Str(reader.into())),
                ("name", Value::Str(row.name.clone())),
                ("file", file),
                ("offset", offset),
            ])
        };
        let items: Vec<_> = self.rows().map(item).collect();
        json_obj(vec![
            ("readers", json_u64(self.accepted.len() as u64)),
            ("rows", json_u64(items.len() as u64)),
            ("items", Value::Array(items)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef";
    const JUDGE: &str = "the compiled comparison";

    fn equal_code() -> Refused {
        let equal_by = Some(JUDGE);
        Refused { judged: true, by_rows: true, listed: true, equal_by, ..Refused::default() }
    }

    fn d(byte: u8) -> Digest {
        Digest([byte; 32])
    }

    fn cause(row: Option<Row>) -> Cause {
        Cause {
            id: ID.into(),
            evidence: "ab".repeat(32),
            readers: BTreeSet::from([d(1)]),
            never: None,
            name_text: false,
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
        assert_eq!(of(equal_code(), &equal), Ok(Waived { reader: d(1) }));
        refuses(of(Refused { equal_by: None, ..equal_code() }, &equal), "not compared: ");
        refuses(of(equal_code(), &differs), "not waivable: a row of the item differs");
        // The refusal of the comparison itself is no row.
        refuses(of(Refused { equal_by: None, ..equal_code() }, &cause(None)), "not compared: ");
    }

    /// §3: what no line accepts, for a reader that the line would accept otherwise.
    #[test]
    fn wp952_nothing_but_equal_rows_is_accepted() {
        let rows = cause(Some(Row::Equal));
        for (said, why) in [
            (Refused { judged: false, ..equal_code() }, "no verdict"),
            (Refused { by_rows: false, ..equal_code() }, "more against it than rows"),
            (Refused { listed: false, ..equal_code() }, "not every row"),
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
            refuses(of(equal_code(), &cause), why);
        }
        let refused = BTreeMap::from([(d(1), equal_code())]);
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
            let refused = BTreeMap::from([(d(1), equal_code()), (d(2), second)]);
            let causes = std::slice::from_ref(&cause);
            decide((&[line()], None), causes, &refused, but_for, &|id| id.to_string())
        };
        let error = run(Refused { equal_by: None, ..equal_code() }, Some(&both)).unwrap_err();
        assert!(error.contains(NOT_COMPARED), "{error}");
        let Decision::All(accepted) = run(equal_code(), Some(&both)).unwrap() else { panic!() };
        assert_eq!(accepted.readers(), both);
        assert_eq!(accepted.lines()[0], "waived_uncertified 2 reader(s), 1 item(s)");
        // Something else is wrong with the image.
        for but_for in [None, Some(&BTreeSet::from([d(1), d(3)]))] {
            assert!(run(equal_code(), but_for).unwrap_err().contains("more than its readers"));
        }
    }

    /// §3: a reader with a cause that no line is about stays refused.
    #[test]
    fn wp952_a_second_cause_keeps_the_reader_refused() {
        let first = cause(Some(Row::Equal));
        let second = Cause { id: "f".repeat(16), ..first.clone() };
        let refused = BTreeMap::from([(d(1), equal_code())]);
        let readers = BTreeSet::from([d(1)]);
        let causes = [first, second];
        let name = |id: &Digest| id.to_string();
        let decision = decide((&[line()], None), &causes, &refused, Some(&readers), &name);
        let Decision::Some(waived) = decision.unwrap() else { panic!() };
        assert_eq!(waived, BTreeSet::from([ID.to_owned()]));
    }

    fn class_line() -> ClassWaiver {
        ClassWaiver { line: 4, reason: "names in the log".into() }
    }

    /// Two rows of a header and one that has no file.
    fn name_text() -> NameText {
        let row = |name: &str, file: &[u8]| {
            std::sync::Arc::new(OutcomeRow {
                kind: slip_model::outcome_digest::RowKind::Function,
                verdict: slip_model::outcome_digest::RowVerdict::EqualInCore,
                components: slip_model::outcome_digest::Components::NAME_TEXT,
                reason: String::new(),
                name: name.into(),
                file: file.into(),
                offset: 7,
                key: Some(1),
            })
        };
        [row("a::f()", b"a.h"), row("a::g()", b"a.h"), row("a::h()", b"")].into()
    }

    /// `spec/landed/migrate/WP-963.md` §2: the line accepts a reader of the class and
    /// no other, and the report has each of its rows.
    #[test]
    fn wp963_the_line_accepts_a_reader_of_the_class_alone() {
        let own = Cause { name_text: true, never: Some("its line"), ..cause(None) };
        let of_class = || Refused { judged: true, name_text: name_text(), ..Refused::default() };
        let readers = BTreeSet::from([d(1)]);
        let line = class_line();
        let run = |line: Option<&ClassWaiver>, causes: &[Cause], said: Refused, but_for| {
            let refused = BTreeMap::from([(d(1), said)]);
            decide((&[], line), causes, &refused, but_for, &|_| "m.cpp".into())
        };
        let own = std::slice::from_ref(&own);
        let decided = run(Some(&line), own, of_class(), Some(&readers)).unwrap();
        let Decision::All(accepted) = decided else { panic!() };
        assert_eq!((accepted.readers(), accepted.by_item()), (readers.clone(), 0));
        assert!(accepted.lines().is_empty() && accepted.json().is_none());
        let said = ByNameText::of(&line, Some(&accepted));
        assert_eq!(said.count(), "waived_name_text 1 readers / 3 rows");
        let want = [
            "waived_name_text 1 readers / 3 rows: \"names in the log\"",
            "name text of a::f() at a.h:7, read by m.cpp",
            "name text of a::g() at a.h:7, read by m.cpp",
            "name text of a::h() at no file, read by m.cpp",
        ];
        assert_eq!(said.lines().collect::<Vec<_>>(), want);

        let some = |decided: Result<Decision, String>, waived: &[&str]| {
            let Ok(Decision::Some(of)) = decided else { panic!("published, or an error") };
            assert_eq!(of.iter().map(|id| &**id).collect::<Vec<_>>(), waived);
        };
        some(run(None, own, of_class(), Some(&readers)), &[]);
        let not_of_class = Refused { name_text: NameText::default(), ..of_class() };
        some(run(Some(&line), own, not_of_class, Some(&readers)), &[]);
        some(run(Some(&line), own, Refused { judged: false, ..of_class() }, Some(&readers)), &[]);
        // Another cause of the reader, and a cause of another class.
        let second = Cause { id: "f".repeat(16), ..cause(Some(Row::Equal)) };
        some(run(Some(&line), &[own[0].clone(), second.clone()], of_class(), Some(&readers)), &[]);
        some(run(Some(&line), &[second], of_class(), Some(&readers)), &[]);
        // Something else is wrong with the image.
        let error = run(Some(&line), own, of_class(), None).unwrap_err();
        assert!(error.contains("`waive-class name-text` in line 4") && error.contains("more than"));
    }

    /// §2: a reader that is refused for something else keeps the image from being
    /// published, and the item of the first has the state `waived`.
    #[test]
    fn wp963_each_reader_needs_what_accepts_it() {
        let own = Cause { name_text: true, never: Some("its line"), ..cause(None) };
        let other = Cause { id: "f".repeat(16), readers: BTreeSet::from([d(2)]), ..own.clone() };
        let open = Cause { name_text: false, rows: BTreeSet::from([Some(Row::Equal)]), ..other };
        let open = Cause { never: None, ..open };
        let of_class = Refused { judged: true, name_text: name_text(), ..Refused::default() };
        let refused = BTreeMap::from([(d(1), of_class), (d(2), equal_code())]);
        let both = BTreeSet::from([d(1), d(2)]);
        let causes = [own, open.clone()];
        let class = class_line();
        let run = |lines: &[WaiverStep]| {
            decide((lines, Some(&class)), &causes, &refused, Some(&both), &|_| "m.cpp".into())
        };
        let Decision::Some(waived) = run(&[]).unwrap() else { panic!() };
        assert_eq!(waived, BTreeSet::from([ID.to_owned()]));
        // With a `waive` for the other both are accepted, and each is told in its place.
        let waive = WaiverStep { id: open.id, ..line() };
        let Decision::All(accepted) = run(&[waive]).unwrap() else { panic!() };
        assert_eq!((accepted.readers(), accepted.by_item()), (both.clone(), 1));
        assert_eq!(accepted.lines()[0], "waived_uncertified 1 reader(s), 1 item(s)");
        assert_eq!(accepted.by_name_text().collect::<Vec<_>>(), [d(1)]);
    }
}
