//! Whether an image emits what its source emits, entity by entity
//! (`spec/landed/migrate/WP-713.md` §3 and §4).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;

use super::asm::{self, Emitted, Part};
use super::identity::{Sides, Symbols, identity};
use super::names::Moved;

/// A string constant whose text changed, without its directive.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Text {
    pub before: String,
    pub after: String,
    /// The compiler made both of the name of a function that moved, and the
    /// entity map gives the second from the first.
    pub of_function: bool,
}

/// How often each changed text is used, by the symbol that the source gives
/// to what uses it. `None`: that has no name.
pub(crate) type Uses = BTreeMap<Option<String>, BTreeMap<Text, u64>>;

/// What the comparison of one command's two texts says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Equal,
    /// Equal apart from the texts of string constants, [`Comparison::texts`].
    Strings,
    /// The first entity that differs, and how; `movers` are all that differ,
    /// moved or not.
    Differs {
        first: String,
        why: String,
        movers: BTreeSet<Digest>,
    },
    /// What the texts do not settle.
    NoAnswer {
        first: String,
        why: String,
        movers: BTreeSet<Digest>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Comparison {
    pub verdict: Verdict,
    /// Entities the source emits.
    pub entities: u64,
    /// How many of them hold a name that moved.
    pub moved: u64,
    pub texts: Uses,
    /// The names of types that a program can read and that follow the rename.
    pub type_names: BTreeSet<(String, String)>,
    /// The symbols that changed and that other files see: before and now.
    pub pairs: BTreeMap<String, String>,
}

/// The texts in which two definitions of an entity differ, by the symbol that
/// the source gives it.
#[derive(Default)]
struct Rest(Vec<(Option<String>, Text)>);

impl Rest {
    /// `false`: something else differs. A number is no text, even where it is
    /// the length of one.
    fn add(&mut self, a: &[Part], b: &[Part]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| {
                a.section == b.section
                    && a.lines.len() == b.lines.len()
                    && a.lines
                        .iter()
                        .zip(&b.lines)
                        .all(|(x, y)| self.line(a.symbol.as_deref(), x, y))
            })
    }

    fn line(&mut self, symbol: Option<&str>, a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        let Some(texts) = asm::string_differences(a, b) else { return false };
        self.0.extend(texts.iter().map(|t| {
            let (before, after) = (t.before.to_owned(), t.after.to_owned());
            (symbol.map(str::to_owned), Text { before, after, of_function: t.of_function })
        }));
        true
    }
}

const START_UP: &str = "(start-up order)";
const ATTRIBUTES: &str = "(attributes)";

/// How two definitions of `entity` differ, for the reader.
fn difference(entity: &str, a: Option<&Vec<Part>>, b: Option<&Vec<Part>>) -> String {
    let (Some(a), Some(b)) = (a, b) else {
        return if b.is_none() { "only the source emits it" } else { "only the image emits it" }
            .to_owned();
    };
    let lines = |parts: &[Part]| {
        parts.iter().flat_map(|p| std::iter::once(&p.section).chain(&p.lines)).cloned().collect()
    };
    let (a, b): (Vec<String>, Vec<String>) = (lines(a), lines(b));
    let missing = |a: &[String], b: &[String]| -> Vec<String> {
        let mut left: BTreeMap<&str, i64> = BTreeMap::new();
        for line in b {
            *left.entry(line).or_default() += 1;
        }
        let gone = a.iter().filter(|l| {
            let n = left.entry(l).or_default();
            *n -= 1;
            *n < 0
        });
        gone.take(100).cloned().collect()
    };
    let (gone, new) = (missing(&a, &b), missing(&b, &a));
    // A line that only its text sets apart is named if there is no other.
    let first = |lines: &[String], others: &[String]| {
        let text = |l: &&String| others.iter().any(|o| asm::string_differences(l, o).is_some());
        lines.iter().find(|l| !text(l)).cloned()
    };
    let (a, b) = match (first(&gone, &new), first(&new, &gone)) {
        (None, None) => (gone.first().cloned(), new.first().cloned()),
        named => named,
    };
    match (a, b) {
        (Some(a), Some(b)) => {
            if let Some((a, b)) = one_number(&a, &b) {
                return format!("the operand {a} became {b}");
            }
            let (a, b) = from_difference(&a, &b);
            format!("`{a}` became `{b}`")
        }
        (None, None) if entity == START_UP => "the initialisers run in another order".to_owned(),
        (None, None) => "the same lines in another order".to_owned(),
        (Some(a), None) => format!("`{}` is gone", shown(&a)),
        (None, Some(b)) => format!("`{}` is new", shown(&b)),
    }
}

/// The operands of two instructions that differ in one number alone, which is
/// neither an address nor part of a name.
fn one_number<'a>(a: &'a str, b: &'a str) -> Option<(&'a str, &'a str)> {
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let digits = a.as_bytes()[..same].iter().rev().take_while(|c| c.is_ascii_digit()).count();
    let start = same - digits;
    // Not every assembler marks a number that stands for itself.
    let before = a.get(..start)?;
    let plain = !a.contains(['(', '[', '.']) && before.ends_with([' ', '\t', ',']);
    if !plain && !before.ends_with(['$', '#']) {
        return None;
    }
    let (a, b) = (a.get(start..)?, b.get(start..)?);
    let split = |s: &'a str| s.split_at(s.bytes().take_while(u8::is_ascii_digit).count());
    let ((n, rest), (m, other)) = (split(a), split(b));
    (rest == other && !n.is_empty() && !m.is_empty()).then_some((n, m))
}

/// A line for a report: one line of bounded length.
fn shown(line: &str) -> String {
    const LONGEST: usize = 160;
    let marks = |c: &char| !asm::MARKS.contains(c);
    let mut out: String = line
        .chars()
        .filter(marks)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .take(LONGEST + 1)
        .collect();
    if let Some((at, _)) = out.char_indices().nth(LONGEST) {
        out.truncate(at);
        out.push_str("...");
    }
    out
}

/// Two lines from a little before their first difference on.
fn from_difference(a: &str, b: &str) -> (String, String) {
    const BEFORE: usize = 40;
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let from = |line: &str| {
        let Some(skip) = same.checked_sub(BEFORE).filter(|n| *n > 0) else { return shown(line) };
        format!("...{}", shown(&line.chars().skip(skip).collect::<String>()))
    };
    (from(a), from(b))
}

/// Compares what `source` and `image` emit, with the front end's symbols of
/// both. `moved` is for the texts that a compiler makes of the names of
/// functions.
pub(crate) fn compare(source: &str, image: &str, rows: Sides<'_>, moved: &Moved) -> Comparison {
    let mut names = identity(&Symbols::of(source), &Symbols::of(image), rows);
    zz_log(source, image, rows, &names);
    let p = asm::emitted(source, &names.source);
    let q = asm::emitted(image, &names.image);
    let mut out = Comparison {
        verdict: Verdict::Equal,
        entities: p.entities.values().map(|parts| parts.len() as u64).sum(),
        moved: p.moved.len() as u64,
        texts: Uses::new(),
        type_names: BTreeSet::new(),
        pairs: std::mem::take(&mut names.pairs),
    };
    let keys = |name: &str| names.keys.get(name).into_iter().flatten().copied();
    if let Some(first) = p.lost.first().or_else(|| q.lost.first()) {
        let why = "a label of the compiler that nothing defines".to_owned();
        out.verdict = Verdict::NoAnswer { first: first.clone(), why, movers: BTreeSet::new() };
    } else if names.only_gone()
        && let Some((first, why)) = differs(&p, &q, moved, &mut out)
    {
        let all = differing(&p, &q).into_iter().chain([first.as_str()]);
        let movers = all.flat_map(keys).collect();
        out.verdict = Verdict::Differs { first, why, movers };
    } else if let Some((first, why)) = names.unplaced.iter().min_by_key(|(_, why)| **why) {
        // What has no entity is of those that use it.
        let (alone, named): (BTreeSet<&str>, BTreeSet<&str>) =
            names.unplaced.keys().map(String::as_str).partition(|s| keys(s).next().is_none());
        let users = [&p, &q].into_iter().flat_map(|e| e.users(&alone));
        let movers = named.iter().copied().chain(users).flat_map(keys).collect();
        let (first, why) = (first.clone(), why.why().to_owned());
        out.verdict = Verdict::NoAnswer { first, why, movers };
    } else if !out.texts.is_empty() {
        out.verdict = Verdict::Strings;
    }
    out
}

thread_local! { pub(crate) static ZZ: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) }; }
pub(crate) fn zz_write(text: &str) {
    use std::io::Write;
    static FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(path) = std::env::var("ZZ713_LOG") else { return };
    let _lock = FILE.lock();
    let mut f = std::fs::File::options().append(true).create(true).open(path).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}
fn zz_log(source: &str, image: &str, rows: Sides<'_>, names: &super::identity::Identity) {
    let who = ZZ.with(|z| z.borrow().clone());
    let mut out = format!("C\t{who}\t{}\t{}\t{}\t{}\n", rows.0.len(), rows.1.len(), names.pairs.len(), names.unplaced.len());
    let texts = [Symbols::of(source), Symbols::of(image)];
    let sets = [source, image].map(|t| {
        let shown: std::collections::HashSet<&str> = t.lines().filter_map(|l| l.trim().split_once(char::is_whitespace)).filter(|(n, _)| matches!(*n, ".globl" | ".global" | ".weak" | ".comm")).map(|(_, s)| s.split(',').next().unwrap().trim()).collect();
        let set: std::collections::HashSet<&str> = t.lines().filter_map(|l| l.trim().strip_prefix(".set")).filter_map(|l| l.split(',').next()).map(str::trim).collect();
        let labels: std::collections::HashSet<&str> = t.lines().filter_map(|l| l.strip_suffix(':')).collect();
        (shown, set, labels)
    });
    let head = |s: &str| s.split_once('I').map_or(s, |(h, _)| h).to_owned();
    let mut near: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if !names.unplaced.is_empty() {
        for row in rows.0.iter().chain(rows.1) {
            let Ok(s) = std::str::from_utf8(&row.symbol) else { continue };
            if texts.iter().any(|t| t.all.contains(s)) { continue }
            near.entry(head(s)).or_default().push(s.to_owned());
        }
    }
    for (symbol, why) in &names.unplaced {
        let mut at = String::new();
        for ((t, n), (shown, set, labels)) in texts.iter().zip(["s", "i"]).zip(&sets) {
            if t.all.contains(&**symbol) {
                at += n;
                if set.contains(&**symbol) { at += "A"; }
                if shown.contains(&**symbol) { at += "g"; }
                if labels.contains(&**symbol) { at += "d"; }
            }
        }
        let near = near.get(&head(symbol)).map(|all| all.iter().take(3).cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        out += &format!("S\t{who}\t{at}\t{symbol}\t{}\t{near}\n", why.why());
    }
    for ((all, (_, set, _)), n) in [&names.source, &names.image].into_iter().zip(&sets).zip(["s", "i"]) {
        for (symbol, name) in all {
            if *name == super::asm::Name::Local && set.contains(&**symbol) {
                out += &format!("L\t{who}\t{n}\t{symbol}\n");
            }
        }
    }
    zz_write(&out);
}

/// The first entity that uses another local object or function than before,
/// where the texts show both by their equal contents. Each of the source has
/// to be one and the same of the image at every use.
fn exchanged(p: &Emitted, q: &Emitted) -> Option<(String, String)> {
    let (mut now, mut before) = (BTreeMap::new(), BTreeMap::new());
    let of = |parts: Option<&Vec<Part>>| -> Vec<String> {
        parts.into_iter().flatten().flat_map(|part| part.locals.iter().cloned()).collect()
    };
    let in_section = |e: &Emitted, name| e.order.get(name).map_or(Vec::new(), |p| p.locals.clone());
    let entities = p
        .entities
        .keys()
        .map(|name| (name.as_str(), of(p.entities.get(name)), of(q.entities.get(name))));
    let start_up = (START_UP, of(Some(&p.start_up)), of(Some(&q.start_up)));
    let sections = p.order.keys().map(|n| (n.as_str(), in_section(p, n), in_section(q, n)));
    entities.chain([start_up]).chain(sections).find_map(|(entity, a, b)| {
        let same = a.len() == b.len()
            && a.into_iter().zip(b).all(|(a, b)| {
                *now.entry(a.clone()).or_insert_with(|| b.clone()) == b
                    && *before.entry(b).or_insert_with(|| a.clone()) == a
            });
        let why = "it uses another local object or function with the same contents";
        (!same).then(|| (entity.to_owned(), why.to_owned()))
    })
}

/// What stands at another place than before in a section with a name that the
/// program gave, each with its section. The texts that differ in what is
/// compared by its contents go to `rest`.
fn misplaced<'a>(p: &'a Emitted, q: &'a Emitted, rest: &mut Rest) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let sections: BTreeSet<&String> = p.order.keys().chain(q.order.keys()).collect();
    for section in sections {
        let lines = |e: &'a Emitted| e.order.get(section).map_or(&[][..], |part| &part.lines);
        let (a, b) = (lines(p), lines(q));
        for at in 0..a.len().max(b.len()) {
            if !a.get(at).zip(b.get(at)).is_some_and(|(a, b)| rest.line(None, a, b)) {
                out.extend([a, b].into_iter().filter_map(|l| Some((&**l.get(at)?, &**section))));
            }
        }
    }
    out
}

type Parts<'a> = Option<&'a Vec<Part>>;

/// Every entity of either side, with its parts in both.
fn entities<'a>(
    p: &'a Emitted,
    q: &'a Emitted,
) -> impl Iterator<Item = (&'a str, Parts<'a>, Parts<'a>)> {
    let names = p.entities.keys().chain(q.entities.keys().filter(|k| !p.entities.contains_key(*k)));
    names.map(|name| (name.as_str(), p.entities.get(name), q.entities.get(name)))
}

/// The names of all entities that differ by more than texts.
fn differing<'a>(p: &'a Emitted, q: &'a Emitted) -> BTreeSet<&'a str> {
    let differ = entities(p, q)
        .filter(|(_, a, b)| !a.zip(*b).is_some_and(|(a, b)| Rest::default().add(a, b)))
        .map(|(entity, ..)| entity);
    differ.chain(misplaced(p, q, &mut Rest::default()).into_iter().map(|(e, _)| e)).collect()
}

/// The first entity that differs by more than texts.
fn differs(
    p: &Emitted,
    q: &Emitted,
    moved: &Moved,
    out: &mut Comparison,
) -> Option<(String, String)> {
    let mut rest = Rest::default();
    // What both emit says more than what one of them lacks.
    let (both, alone): (Vec<_>, Vec<_>) =
        entities(p, q).partition(|(_, a, b)| a.is_some() && b.is_some());
    for (entity, a, b) in both.into_iter().chain(alone) {
        if !a.zip(b).is_some_and(|(a, b)| rest.add(a, b)) {
            return Some((entity.to_owned(), difference(entity, a, b)));
        }
    }
    if !rest.add(&p.start_up, &q.start_up) {
        let why = difference(START_UP, Some(&p.start_up), Some(&q.start_up));
        return Some((START_UP.to_owned(), why));
    }
    if let Some((entity, section)) = misplaced(p, q, &mut rest).first() {
        let why = format!("another place in the section `{section}`");
        return Some((shown(entity), why));
    }
    if p.attributes != q.attributes {
        let only = |a: &BTreeMap<String, u64>, b: &BTreeMap<String, u64>| {
            a.iter().find(|(line, n)| b.get(*line) != Some(n)).map(|(line, _)| shown(line))
        };
        let line =
            only(&p.attributes, &q.attributes).or_else(|| only(&q.attributes, &p.attributes));
        return Some((ATTRIBUTES.to_owned(), format!("`{}`", line.unwrap_or_default())));
    }
    if let Some(found) = exchanged(p, q) {
        return Some(found);
    }
    for (symbol, mut text) in rest.0 {
        let mut unknown = BTreeSet::new();
        text.of_function = text.of_function
            && moved.rename_text(&text.before, &mut unknown) == text.after
            && unknown.is_empty();
        *out.texts.entry(symbol).or_default().entry(text).or_default() += 1;
    }
    let both = p.type_names.iter().filter_map(|(entity, a)| Some((a, q.type_names.get(entity)?)));
    let changed = both.filter(|(a, b)| a != b);
    out.type_names = changed.map(|(a, b)| (a.clone(), b.clone())).collect();
    None
}

#[cfg(test)]
mod tests;
