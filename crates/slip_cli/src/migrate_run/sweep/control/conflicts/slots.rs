//! WP-1133. The open places of an image that is refused as a whole
//! (`spec/landed/migrate/WP-1133.md`): the places of names that no reader's record
//! confirms. Those of one file with one answer are one item, whatever else is listed.
use super::*;

/// The kind of such an item.
pub(in super::super) const SLOT: &str = "slot";
/// The field of a list, and of the summary, that counts the places and their files.
pub(super) const OPEN: &str = "open_places";
/// How many of the readers of the file an item names.
const READ_BY: usize = 3;
/// What can be done about such an item, which no line of the steps file ends.
const HELPS: &str = "give each reading of the place its own text by hand, or report the item \
                     with the smallest program that has it";

/// The open places of one file that have one answer.
#[derive(Clone, Debug)]
pub(super) struct Places {
    /// As [`Root::shown`] has it.
    file: Vec<u8>,
    answer: SiteAnswer,
    at: Vec<Site>,
}

impl Places {
    /// It names the file and the answer, and not how many places there are.
    pub fn id(&self, row: &Row) -> String {
        let mut id = Encoder::new();
        id.str(row.class.name()).str(&row.kind).bytes(&self.file).str(word_of(self.answer));
        id_of(&id)
    }

    #[cfg(test)]
    pub fn told(&self) -> (&'static str, usize) {
        (word_of(self.answer), self.at.len())
    }
}

fn word_of(answer: SiteAnswer) -> &'static str {
    match answer {
        SiteAnswer::Confirmed => "Confirmed",
        SiteAnswer::Refuted => "Refuted",
        SiteAnswer::Unobserved => "Unobserved",
        SiteAnswer::Blinded => "Blinded",
    }
}

fn says(answer: SiteAnswer) -> &'static str {
    match answer {
        SiteAnswer::Unobserved => {
            "no reader's record answers for these places; more judgments do not change that"
        }
        SiteAnswer::Blinded => {
            "a reader of these places does not parse, and another one that reads them was not \
             asked what they find"
        }
        _ => "a reader's record does not have the entity of the plan at these places",
    }
}

impl Judged<'_> {
    /// A row for the open places of each file and answer that `items` do not explain.
    pub(super) fn open_places(&self, items: &[&Item], unparsed: bool) -> Vec<Row> {
        let mut of = BTreeMap::<(&[u8], &str), (SiteAnswer, Vec<Site>)>::new();
        for (site, answer) in &self.p.checked_slots {
            let explained = || items.iter().any(|item| is_at(item, site, &self.root));
            // What waits for a reader without a verdict is that reader's item (WP-1072).
            let listed = !self.m.unheard.contains(site)
                && match answer {
                    SiteAnswer::Confirmed => false,
                    // The errors of the readers that were asked are the cause, unless
                    // another one reads the name. An item at the place has its cause.
                    SiteAnswer::Blinded => {
                        (!unparsed || self.m.open.get(site).is_some_and(|open| open.parsed))
                            && !explained()
                    }
                    // The name of a directive is open on purpose (WP-1045).
                    _ if directive(self.table, site) => false,
                    // What a reader says against the place is that reader's item.
                    SiteAnswer::Refuted => !explained(),
                    // An item that says what the name finds there is of the same cause.
                    SiteAnswer::Unobserved => {
                        let found = |item: &&&Item| item.row.kind == DENOTES_OTHER;
                        !items.iter().filter(found).any(|item| is_at(item, site, &self.root))
                    }
                };
            if listed {
                let key = (coordinates(site).0, word_of(*answer));
                of.entry(key).or_insert_with(|| (*answer, Vec::new())).1.push(site.clone());
            }
        }
        let mut rows = Vec::new();
        for ((path, word), (answer, at)) in of {
            let mut row = Row::new(None, Class::Proof, SLOT);
            row.at = at.first().map(|site| self.at(path, coordinates(site).1));
            row.message = says(answer).into();
            let mut evidence = Encoder::new();
            evidence.str(word).count(at.len());
            for site in &at {
                let (_, lo, hi, _) = coordinates(site);
                evidence.uv(lo).uv(hi);
            }
            row.evidence = evidence.into_bytes();
            row.open = Some(Places { file: self.root.shown(path).to_vec(), answer, at });
            rows.push(row);
        }
        rows
    }

    /// The readers of the places, in place of the readers that an item refuses.
    pub(super) fn read_by(&self, open: &Places) -> Value {
        let asked = open.at.iter().filter_map(|site| self.m.open.get(site));
        let asked: BTreeSet<_> =
            asked.flat_map(|open| open.asked.iter().chain(&open.others)).collect();
        let mut all: Vec<_> = asked.into_iter().map(|reader| self.main(reader)).collect();
        all.sort();
        let first = all.iter().take(READ_BY).cloned().map(Value::Str).collect();
        json_obj(vec![
            ("count", json_u64(all.len() as u64)),
            ("first", Value::Array(first)),
            ("witness", Value::Null),
            ("all_readers", Value::Array(all.into_iter().map(Value::Str).collect())),
        ])
    }
}

/// Whether the witness of `item` says something of the place `site`.
fn is_at(item: &Item, site: &Site, root: &Root) -> bool {
    let row = &item.row;
    let records = row.cause.iter().flat_map(|cause| &cause.records);
    let mut at = row.at.iter().chain(records.filter_map(|finding| finding.at.as_ref()));
    row.sites.contains(site)
        || at.any(|at| match at {
            At::Offset(path, lo) => covers(site, &root.whole(path), *lo),
            _ => false,
        })
}

/// How many places there are, the first of them, and the names at them.
pub(super) fn fields(open: &Places, texts: &mut Texts<'_>) -> Vec<(&'static str, Value)> {
    let mut names = BTreeMap::<String, u64>::new();
    let mut first = Vec::new();
    for (n, site) in open.at.iter().enumerate() {
        let (path, lo, ..) = coordinates(site);
        let name = match site {
            Site::Range(_) => texts.spelling(site, &Rung::Base).unwrap_or_else(|| "?".into()),
            Site::Insert(_) => "(an insertion)".into(),
        };
        if n < NAMED {
            let line = texts.line(path, lo, false).map(|(line, _)| json_u64(line));
            first.push(json_obj(vec![
                ("line", line.unwrap_or(Value::Null)),
                ("name", Value::Str(name.clone())),
            ]));
        }
        *names.entry(name).or_default() += 1;
    }
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|(_, count)| Reverse(*count));
    let names = names.into_iter().take(NAMED).map(|(name, count)| {
        json_obj(vec![("name", Value::Str(name)), ("places", json_u64(count))])
    });
    vec![
        ("answer", Value::Str(word_of(open.answer).into())),
        ("places", json_u64(open.at.len() as u64)),
        ("first", Value::Array(first)),
        ("names", Value::Array(names.collect())),
        ("helps", Value::Str(HELPS.into())),
    ]
}

/// What the report of such an item says in place of the spellings that were tried.
pub(super) fn report(open: &Places) -> String {
    format!("\nplaces: {}\n{HELPS}", open.at.len())
}

/// The items of `items` that are of open places of the image that was proposed: not those
/// that only a plan that looks past a collision shows.
fn of_image(items: &[Value]) -> impl Iterator<Item = &Value> {
    let is = |item: &&Value| own_text(item, "kind") == SLOT && item.get("places").is_some();
    items.iter().filter(is).filter(|item| item.get("seen_past").is_none())
}

fn file(item: &Value) -> Option<&str> {
    item.get("place")?.get("file")?.as_str()
}

/// The places and the files of `items`. None if there is no open place.
pub(super) fn count(items: &[Value]) -> Option<Value> {
    let places = of_image(items).filter_map(|item| item.get("places")?.as_u64()).sum();
    let files: BTreeSet<_> = of_image(items).filter_map(file).collect();
    let both = vec![("places", json_u64(places)), ("files", json_u64(files.len() as u64))];
    (places > 0).then(|| json_obj(both))
}

/// The same for the summary, with what each item says.
pub(super) fn summary(list: &Value) -> Option<Value> {
    let Value::Object(mut fields) = list.get(OPEN)?.clone() else { return None };
    let items = list.get("items").and_then(Value::as_array).unwrap_or_default();
    let one = |item: &Value| {
        let of = |key| (key, item.get(key).cloned().unwrap_or(Value::Null));
        let file = ("file", or_null(file(item)));
        json_obj(
            [vec![file], ["answer", "places", "first", "names", "readers"].map(of).to_vec()]
                .concat(),
        )
    };
    fields.push(("items".into(), Value::Array(of_image(items).map(one).collect())));
    Some(Value::Object(fields))
}

/// The line of the whole list, if there is an open place. Where no item is of a refused
/// reader, the places are why an image that each reader accepts is refused.
pub(super) fn head(list: &Value) -> Option<String> {
    let open = list.get(OPEN)?;
    let refuses = |item: &Value| {
        let count = item.get("readers").and_then(|readers| readers.get("count"));
        own_text(item, "kind") != SLOT
            && item.get("seen_past").is_none()
            && count.and_then(Value::as_u64) > Some(0)
    };
    let items = list.get("items").and_then(Value::as_array).unwrap_or_default();
    let why = if items.iter().any(refuses) {
        "places that hold the image back"
    } else {
        compare::AS_A_WHOLE
    };
    let [places, files] = ["places", "files"].map(|key| word(open, key));
    Some(format!("{why}: {places} open place(s) in {files} file(s)"))
}

/// The lines of such an item between its place and its message.
pub(super) fn lines(item: &Value) -> Vec<String> {
    if item.get("places").is_none() {
        return Vec::new();
    }
    let of = |key| item.get(key).and_then(Value::as_array).unwrap_or_default();
    let first = of("first").iter();
    let first: Vec<_> =
        first.map(|at| format!("line {} `{}`", word(at, "line"), word(at, "name"))).collect();
    let names = of("names").iter();
    let names: Vec<_> =
        names.map(|of| format!("`{}` {}", word(of, "name"), word(of, "places"))).collect();
    let readers = item.get("readers").cloned().unwrap_or(Value::Null);
    let read_by = readers.get("first").and_then(Value::as_array).unwrap_or_default();
    let read_by: Vec<_> = read_by.iter().filter_map(Value::as_str).collect();
    vec![
        format!(
            "{}: {} place(s), first {}",
            word(item, "answer"),
            word(item, "places"),
            first.join(", ")
        ),
        format!("names: {}", names.join(", ")),
        format!("read by {} reader(s): {}", word(&readers, "count"), read_by.join(", ")),
    ]
}
