//! Whether an image emits what its source emits, entity by entity
//! (`spec/landed/migrate/WP-713.md` §3 and §4).

use std::collections::{BTreeMap, BTreeSet};

use super::asm::{self, Demangled, Emitted, Name, Names, Part, unnumbered};
use super::names::{Moved, word};

/// A string constant that differs, without its directive.
type Pair = (String, String);
/// A number of the source and the one in its place.
type Numbers = (u64, u64);

/// What the comparison of one command's two texts says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Equal,
    /// Equal apart from the texts of string constants, of which the entity
    /// map does not explain those in [`Comparison::unexplained`].
    Strings,
    /// The first entity that differs, and how; `movers` are the paths of
    /// the moved entities that the names of all that differ are written with.
    Differs {
        first: String,
        why: String,
        movers: BTreeSet<String>,
    },
    /// What the texts do not settle.
    NoAnswer {
        first: String,
        why: String,
    },
}

/// A string constant whose text changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// How often it is used.
    pub uses: u64,
    /// Operands that held its length: before and now.
    pub lengths: BTreeSet<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Comparison {
    pub verdict: Verdict,
    /// Entities the source emits.
    pub entities: u64,
    /// How many of them hold a name that moved.
    pub moved: u64,
    /// String constants whose new text is the old one with the entity map
    /// applied.
    pub texts: BTreeMap<Pair, Changed>,
    /// Those the entity map does not explain.
    pub unexplained: BTreeMap<Pair, Changed>,
}

/// The length of a string constant as the program sees it.
fn length(text: &str) -> u64 {
    let mut bytes = text.bytes().peekable();
    let mut n = 0;
    while let Some(b) = bytes.next() {
        n += 1;
        if b != b'\\' {
            continue;
        }
        match bytes.next() {
            Some(b'0'..=b'7') => {
                for _ in 0..2 {
                    if bytes.next_if(|b| matches!(b, b'0'..=b'7')).is_none() {
                        break;
                    }
                }
            }
            Some(b'x' | b'X') => while bytes.next_if(u8::is_ascii_hexdigit).is_some() {},
            _ => {}
        }
    }
    n
}

/// The operands of an instruction, or `None` for a directive or a label.
fn operands(line: &str) -> Option<(&str, Vec<&str>)> {
    if line.starts_with('.') || line.ends_with(':') {
        return None;
    }
    let (name, rest) = line.split_once(char::is_whitespace)?;
    let (mut depth, mut from, mut out) = (0i32, 0, Vec::new());
    for (at, c) in rest.char_indices() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(rest[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    out.push(rest[from..].trim());
    Some((name, out))
}

/// The number an operand is, if it is nothing else. A bare number is one
/// only where registers have no `%`: elsewhere it is an address.
fn immediate(operand: &str, line: &str) -> Option<u64> {
    match operand.strip_prefix(['$', '#']) {
        Some(number) => number.parse().ok(),
        None if !line.contains('%') => operand.parse().ok(),
        None => None,
    }
}

/// The immediate operands in which two instructions differ, if nothing
/// else does.
fn number_differences(a: &str, b: &str) -> Option<Vec<(u64, u64)>> {
    let ((name_a, of_a), (name_b, of_b)) = (operands(a)?, operands(b)?);
    if name_a != name_b || of_a.len() != of_b.len() {
        return None;
    }
    let differ = of_a.iter().zip(&of_b).filter(|(x, y)| x != y);
    differ.map(|(x, y)| Some((immediate(x, a)?, immediate(y, b)?))).collect()
}

/// What is left to explain where two definitions of an entity are equal
/// apart from texts and numbers.
#[derive(Default)]
struct Rest {
    strings: Vec<Pair>,
    numbers: Vec<Numbers>,
}

impl Rest {
    /// `false`: something else differs.
    fn add(&mut self, a: &[Part], b: &[Part]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| {
                a.section == b.section
                    && a.lines.len() == b.lines.len()
                    && a.lines.iter().zip(&b.lines).all(|(a, b)| self.line(a, b))
            })
    }

    fn line(&mut self, a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        if let Some(pairs) = asm::string_differences(a, b) {
            self.strings.extend(pairs.iter().map(|&(x, y)| (x.to_owned(), y.to_owned())));
            return true;
        }
        number_differences(a, b).map(|n| self.numbers.extend(n)).is_some()
    }
}

/// Whether `line` holds `name` as a whole name.
fn refers(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(at, _)| {
        let part = |c: char| word(c) || matches!(c, ':' | '{' | '(' | '[' | '<');
        !line[..at].ends_with(|c| word(c) || c == ':') && !line[at + name.len()..].starts_with(part)
    })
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
            let (a, b) = from_difference(&a, &b);
            format!("`{a}` became `{b}`")
        }
        (None, None) if entity == START_UP => "the initialisers run in another order".to_owned(),
        (None, None) => "the same lines in another order".to_owned(),
        (Some(a), None) => format!("`{}` is gone", shown(&a)),
        (None, Some(b)) => format!("`{}` is new", shown(&b)),
    }
}

/// A line for a report: one line of bounded length.
fn shown(line: &str) -> String {
    const LONGEST: usize = 160;
    let marks = |c: &char| !matches!(c, '\u{1}' | '\u{2}');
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

/// Compares what `source` and `image` emit. `demangle` is asked once for
/// each text.
pub(crate) fn compare(
    source: &str,
    image: &str,
    moved: &Moved,
    mut demangle: impl FnMut(&[&str]) -> Result<Vec<String>, String>,
) -> Result<Comparison, String> {
    let before = Demangled::of(source, &mut demangle)?;
    let after = Demangled::of(image, &mut demangle)?;
    let mut unknown = BTreeSet::new();
    let mut names = Names::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let (mut two, mut doubtful) = (None, Vec::new());
    for (symbol, read) in &before.0 {
        let mut here = BTreeSet::new();
        let renamed = moved.rename(read, &mut here);
        if !here.is_empty() {
            doubtful.push((symbol, read, renamed));
            continue;
        }
        if !taken.insert(renamed.clone()) {
            two.get_or_insert_with(|| renamed.clone());
        }
        let name = if renamed == *read { Name::Kept(renamed) } else { Name::Changed(renamed) };
        names.insert(symbol.clone(), name);
    }
    let mut of_image: Names =
        after.0.iter().map(|(symbol, read)| (symbol.clone(), Name::Kept(read.clone()))).collect();
    if !doubtful.is_empty() {
        let (here, there) = (asm::locals(source), asm::locals(image));
        for (symbol, read, stayed) in doubtful {
            // What the image calls it, if what the map cannot tell stayed and
            // if it moved. What the map knows is as it says in both.
            let can_be = [stayed, moved.rename_doubtful(read)];
            let mut now = after.0.iter().filter(|(_, other)| {
                can_be.iter().any(|name| unnumbered(name) == unnumbered(other))
            });
            if read.starts_with("_Z")
                || !here.contains(symbol.as_str())
                || !now.clone().all(|(symbol, _)| there.contains(symbol.as_str()))
            {
                unknown.insert(read.clone());
                continue;
            }
            names.insert(symbol.clone(), Name::Local);
            of_image.extend(now.by_ref().map(|(symbol, _)| (symbol.clone(), Name::Local)));
        }
    }
    let p = asm::emitted(source, &names);
    let q = asm::emitted(image, &of_image);
    let mut out = Comparison {
        verdict: Verdict::Equal,
        entities: p.entities.values().map(|parts| parts.len() as u64).sum(),
        moved: p.moved.len() as u64,
        texts: BTreeMap::new(),
        unexplained: BTreeMap::new(),
    };
    let first = |set: &BTreeSet<String>| set.first().cloned();
    if let Some(first) = first(&p.lost).or_else(|| first(&q.lost)) {
        let why = "a label of the compiler that nothing defines".to_owned();
        out.verdict = Verdict::NoAnswer { first, why };
    } else if let Some(first) = first(&unknown) {
        let why = "the entity map does not tell whether it moved".to_owned();
        out.verdict = Verdict::NoAnswer { first, why };
    } else if let Some(first) = two {
        let why = "two entities of the source have this name in the image".to_owned();
        let movers = moved.named(&first);
        out.verdict = Verdict::Differs { first, why, movers };
    } else if let Some((first, why)) = differs(&p, &q, moved, &mut out) {
        let mut movers = moved.named(&first);
        movers.extend(differing(&p, &q).into_iter().flat_map(|name| moved.named(name)));
        out.verdict = Verdict::Differs { first, why, movers };
    } else if !out.unexplained.is_empty() {
        out.verdict = Verdict::Strings;
    }
    Ok(out)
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
/// compared by its contents go to `strings`.
fn misplaced<'a>(
    p: &'a Emitted,
    q: &'a Emitted,
    strings: &mut Vec<Pair>,
) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let sections: BTreeSet<&String> = p.order.keys().chain(q.order.keys()).collect();
    for section in sections {
        let lines = |e: &'a Emitted| e.order.get(section).map_or(&[][..], |part| &part.lines);
        let (a, b) = (lines(p), lines(q));
        for at in 0..a.len().max(b.len()) {
            let mut rest = Rest::default();
            let pair = a.get(at).zip(b.get(at));
            if pair.is_some_and(|(a, b)| rest.line(a, b)) && rest.numbers.is_empty() {
                strings.append(&mut rest.strings);
            } else {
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

/// The changed text whose length each number of `rest` is, or the first number
/// that is none. The texts are those of `entity` and of the named constants it
/// refers to.
fn lengths(
    p: &Emitted,
    entity: &str,
    rest: &Rest,
    rests: &BTreeMap<&str, Rest>,
) -> Result<Vec<(Pair, Numbers)>, Numbers> {
    if rest.numbers.is_empty() {
        return Ok(Vec::new());
    }
    let refers = |name: &str| {
        p.entities[entity].iter().any(|part| part.lines.iter().any(|l| refers(l, name)))
    };
    let near: Vec<&Pair> = rests
        .iter()
        .filter(|(name, other)| !other.strings.is_empty() && (**name == entity || refers(name)))
        .flat_map(|(_, other)| &other.strings)
        .collect();
    let of = |&(a, b): &Numbers| {
        let is = |(x, y): &&&Pair| {
            let (x, y) = (length(x), length(y));
            (x, y) == (a, b) || (x + 1, y + 1) == (a, b)
        };
        near.iter().find(is).map(|pair| ((*pair).clone(), (a, b))).ok_or((a, b))
    };
    rest.numbers.iter().map(of).collect()
}

/// The names of all entities that differ by more than texts and their
/// lengths.
fn differing<'a>(p: &'a Emitted, q: &'a Emitted) -> BTreeSet<&'a str> {
    let (mut names, mut rests) = (BTreeSet::new(), BTreeMap::new());
    for (entity, a, b) in entities(p, q) {
        let mut rest = Rest::default();
        if a.zip(b).is_some_and(|(a, b)| rest.add(a, b)) {
            rests.insert(entity, rest);
        } else {
            names.insert(entity);
        }
    }
    let other = rests.iter().filter(|(entity, rest)| lengths(p, entity, rest, &rests).is_err());
    names.extend(other.map(|(entity, _)| *entity));
    names.extend(misplaced(p, q, &mut Vec::new()).into_iter().map(|(entity, _)| entity));
    names
}

/// The first entity that differs by more than texts and their lengths.
fn differs(
    p: &Emitted,
    q: &Emitted,
    moved: &Moved,
    out: &mut Comparison,
) -> Option<(String, String)> {
    let mut rests: BTreeMap<&str, Rest> = BTreeMap::new();
    for (entity, a, b) in entities(p, q) {
        let mut rest = Rest::default();
        if !a.zip(b).is_some_and(|(a, b)| rest.add(a, b)) {
            return Some((entity.to_owned(), difference(entity, a, b)));
        }
        if !rest.strings.is_empty() || !rest.numbers.is_empty() {
            rests.insert(entity, rest);
        }
    }
    let mut start_up = Rest::default();
    if !start_up.add(&p.start_up, &q.start_up) || !start_up.numbers.is_empty() {
        let why = difference(START_UP, Some(&p.start_up), Some(&q.start_up));
        return Some((START_UP.to_owned(), why));
    }
    if let Some((entity, section)) = misplaced(p, q, &mut start_up.strings).first() {
        let why = format!("another place in the section `{section}`");
        return Some((shown(entity), why));
    }
    if !start_up.strings.is_empty() {
        rests.insert(START_UP, start_up);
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
    let mut found = Vec::new();
    for (entity, rest) in &rests {
        match lengths(p, entity, rest, &rests) {
            Ok(pairs) => found.extend(pairs),
            Err((a, b)) => {
                return Some(((*entity).to_owned(), format!("the operand {a} became {b}")));
            }
        }
    }
    for pair in rests.values().flat_map(|rest| &rest.strings) {
        let mut unknown = BTreeSet::new();
        let explained = moved.rename_text(&pair.0, &mut unknown) == pair.1 && unknown.is_empty();
        let list = if explained { &mut out.texts } else { &mut out.unexplained };
        list.entry(pair.clone()).or_default().uses += 1;
    }
    for (pair, numbers) in found {
        for list in [&mut out.texts, &mut out.unexplained] {
            if let Some(changed) = list.get_mut(&pair) {
                changed.lengths.insert(numbers);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
