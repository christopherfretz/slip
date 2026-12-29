//! WP-952. The lines `waive` and `accept-change` of the steps file: someone
//! looked at a cause of the list of WP-945 and decided that it is no reason
//! against its readers (`spec/landed/migrate/WP-952.md`).
//!
//! This is the one place where a reader is accepted that the judge refused. It
//! changes no row, no plan and no image.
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
    /// It is a refusal of the compiled comparison.
    pub compiled: bool,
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
    /// The compiler of its command gives no answer for the image, for a reason
    /// that names nothing: the image may not compile.
    pub not_compiled: bool,
}

/// A reader that the judge refuses and the steps file accepts. Only
/// [`Waived::of`] makes one: no option and no other rule accepts such a reader.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Waived {
    reader: Digest,
    /// Whether a row of it differs.
    differs: bool,
}

impl Waived {
    /// `causes` are all that the list has of the reader, each with the line for
    /// it. The error says what no line accepts.
    fn of(
        reader: Digest,
        said: Option<Refused>,
        causes: &[(&Cause, &WaiverStep)],
    ) -> Result<Self, String> {
        let said = said.filter(|said| said.judged).ok_or("it has no verdict")?;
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
        let mut differs = false;
        for (cause, line) in causes {
            if !cause.readers.contains(&reader) {
                return Err(format!("{} is no cause of it", cause.id));
            }
            check(cause, line)?;
            differs |= line.differs;
        }
        Ok(Self { reader, differs })
    }

    pub fn reader(&self) -> Digest {
        self.reader
    }
}

/// Whether `line` can accept `cause`. The error says why not.
fn check(cause: &Cause, line: &WaiverStep) -> Result<(), String> {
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
    match (line.differs, has(Some(Row::Differs))) {
        (false, true) => Err("not waivable with `waive`: a row of the item differs, or is not \
                              shown to be equal; `accept-change` accepts it"
            .into()),
        (true, false) => Err("not waivable with `accept-change`: all that is recorded of the \
                              item is equal; `waive` accepts it"
            .into()),
        _ => Ok(()),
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
    differs: bool,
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
        check(cause, line).map_err(|why| named(line, &why))?;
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
        let accepted = Waived::of(*reader, refused.get(reader).copied(), &lines);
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
            differs: line.differs,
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

    /// The readers with a row that differs, or the others, and the items.
    fn count(&self, differs: bool) -> [usize; 2] {
        let readers = self.readers.iter().filter(|r| r.differs == differs).count();
        [readers, self.items.iter().filter(|i| i.differs == differs).count()]
    }

    /// What the first line of the output says after the number of the readers.
    /// The places of what differs are all in it.
    pub fn first_line(&self) -> String {
        let [readers, _] = self.count(true);
        if readers == 0 {
            return String::new();
        }
        let places: Vec<_> = self.items.iter().filter(|i| i.differs).map(|i| &*i.place).collect();
        format!(", waived_differing {readers}: {}", places.join(", "))
    }

    /// One line for each count that is not 0, and one for each item.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (differs, name) in [(false, "waived_uncertified"), (true, "waived_differing")] {
            let [readers, items] = self.count(differs);
            if items > 0 {
                out.push(format!("{name} {readers} reader(s), {items} item(s)"));
            }
            for item in self.items.iter().filter(|i| i.differs == differs) {
                let directive = if differs { "accept-change" } else { "waive" };
                out.push(format!(
                    "{directive} {} at {}: {}, {} reader(s): \"{}\"",
                    item.id, item.place, item.message, item.readers, item.reason
                ));
            }
        }
        out
    }

    pub fn json(&self) -> Value {
        let count = |differs| {
            let [readers, items] = self.count(differs);
            let of = [("readers", readers), ("items", items)];
            json_obj(of.map(|(name, n)| (name, json_u64(n as u64))).to_vec())
        };
        let items = self.items.iter().map(|item| {
            let directive = if item.differs { "accept-change" } else { "waive" };
            json_obj(vec![
                ("id", Value::Str(item.id.clone())),
                ("directive", Value::Str(directive.into())),
                ("place", Value::Str(item.place.clone())),
                ("message", Value::Str(item.message.clone())),
                ("readers", json_u64(item.readers as u64)),
                ("reason", Value::Str(item.reason.clone())),
            ])
        });
        json_obj(vec![
            ("waived_uncertified", count(false)),
            ("waived_differing", count(true)),
            ("items", Value::Array(items.collect())),
        ])
    }
}
