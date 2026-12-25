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
    /// What this comparison takes on trust, the first of it. A reader that
    /// verify accepts may have it; one that verify cannot decide may not
    /// (`spec/landed/migrate/WP-794.md` §3).
    pub trusted: Option<String>,
    /// The changed texts of each entity, and how often it uses them.
    pub uses: Vec<(String, BTreeMap<Pair, u64>)>,
    /// TRIAL: the entities of the image.
    pub names: Vec<String>,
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
    /// Those that do not stand beside a text of that length.
    alone: Vec<Numbers>,
}

impl Rest {
    /// `false`: something else differs.
    fn add(&mut self, a: &[Part], b: &[Part]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| {
                a.section == b.section
                    && a.lines.len() == b.lines.len()
                    && self.lines(&a.lines, &b.lines)
            })
    }

    fn lines(&mut self, a: &[String], b: &[String]) -> bool {
        let before = self.numbers.len();
        if !a.iter().zip(b).all(|(a, b)| self.line(a, b)) {
            return false;
        }
        if self.numbers.len() > before {
            self.alone.extend(numbers_alone(a, b));
        }
        true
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

/// Whether control can leave or enter the code at `line`: a label, a call, a
/// jump or a return. What is not known to do neither counts too.
fn parts_a_stretch(line: &str) -> bool {
    let name = line.split_whitespace().next().unwrap_or("");
    line.ends_with(':')
        || ["call", "j", "ret", "b", "cb", "tb", "loop", "ud2", "hlt"]
            .iter()
            .any(|start| name.starts_with(start))
}

/// Whether the instruction `line` loads the address of a string constant and
/// nothing else of it, neither a part nor what it holds. The list of forms is
/// closed: those of g++ and clang on x86-64 and AArch64.
fn loads_text(line: &str) -> bool {
    let Some((name, rest)) = line.split_once(char::is_whitespace) else { return false };
    let Some((before, text)) = rest.split_once(asm::OPEN) else { return false };
    let Some((_, after)) = text.split_once(asm::CLOSE) else { return false };
    let whole = after
        .strip_prefix('>')
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(',') || rest.starts_with("(%rip)"));
    let Some((operand, section)) = before.trim_start().split_once('<') else { return false };
    let form = match name {
        "leaq" | "leal" => operand.is_empty(),
        "movl" | "movq" | "movabsq" => operand == "$",
        "add" => operand.ends_with(":lo12:"),
        _ => false,
    };
    form && whole && !section.contains('<')
}

/// The numbers that differ between two definitions with the same lines, apart
/// from those that are the length of a text whose address the same straight
/// stretch of code loads (WP-794). A length that stands elsewhere could as
/// well be a value.
fn numbers_alone(a: &[String], b: &[String]) -> Vec<Numbers> {
    let (mut out, mut from) = (Vec::new(), 0);
    let ends = (0..a.len()).filter(|&i| parts_a_stretch(&a[i])).chain([a.len()]);
    for end in ends {
        let pairs = || a[from..end].iter().zip(&b[from..end]).filter(|(a, b)| a != b);
        let texts: Vec<(&str, &str)> = pairs()
            .filter(|(a, b)| loads_text(a) && loads_text(b))
            .filter_map(|(a, b)| asm::string_differences(a, b))
            .flatten()
            .collect();
        let numbers = pairs().filter(|(a, b)| asm::string_differences(a, b).is_none());
        let numbers = numbers.filter_map(|(a, b)| number_differences(a, b)).flatten();
        out.extend(numbers.filter(|n| !texts.iter().any(|text| is_length(*text, *n))));
        from = end;
    }
    out
}

/// Whether `n` is the length of the text on both sides, with or without the
/// zero at its end.
fn is_length((x, y): (&str, &str), n: Numbers) -> bool {
    let (x, y) = (length(x), length(y));
    (x, y) == n || (x + 1, y + 1) == n
}

/// The first name by which the two sides could mean two different symbols. A
/// demangler gives some different symbols one text, and the comparison reads
/// texts. A name that the move leaves alone has the same symbols on both
/// sides, a changed one has one symbol on each.
fn doubtful_name(before: &Demangled, after: &Demangled, moved: &Moved) -> Option<String> {
    let by_text = |names: &'_ Demangled| {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (symbol, read) in &names.0 {
            out.entry(unnumbered(read).to_owned()).or_default().insert(symbol.clone());
        }
        out
    };
    let (before, after) = (by_text(before), by_text(after));
    before.into_iter().find_map(|(text, own)| {
        let mut unknown = BTreeSet::new();
        let mut now = vec![moved.rename(&text, &mut unknown)];
        if !unknown.is_empty() {
            now.push(moved.rename_doubtful(&text));
        }
        let there: Vec<_> = now.iter().filter_map(|now| Some((now, after.get(now)?))).collect();
        let same = if there.is_empty() {
            own.len() == 1 || unknown.is_empty()
        } else {
            there.iter().all(|&(now, there)| {
                if *now == text { *there == own } else { own.len() == 1 && there.len() == 1 }
            })
        };
        (!same).then_some(text)
    })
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
        trusted: None,
        uses: Vec::new(),
        names: q.entities.keys().cloned().collect(),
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
    if matches!(out.verdict, Verdict::Equal | Verdict::Strings)
        && let Some(name) = doubtful_name(&before, &after, moved)
    {
        out.trusted = Some(format!("`{name}` may be the text of two symbols"));
    }
    Ok(out)
}

/// PROBE: one row for each thing that speaks against the image.
#[cfg(test)]
pub(super) struct ProbeRow {
    pub function: String,
    pub reason: &'static str,
    pub detail: String,
    /// The function holds a text that changed.
    pub text: bool,
    /// How many functions that hold one refer to it.
    pub referred: usize,
}

/// PROBE: as [`compare`], but it goes on after each reason. A name that the
/// map does not decide is taken as the image has it.
#[cfg(test)]
pub(super) fn probe(
    source: &str,
    image: &str,
    moved: &Moved,
    mut demangle: impl FnMut(&[&str]) -> Result<Vec<String>, String>,
) -> (usize, BTreeSet<String>, Vec<ProbeRow>) {
    let before = Demangled::of(source, &mut demangle).unwrap();
    let after = Demangled::of(image, &mut demangle).unwrap();
    let there: BTreeSet<&String> = after.0.values().collect();
    let (mut names, mut unknown, mut two) = (Names::new(), Vec::new(), Vec::new());
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let (here_l, there_l) = (asm::locals(source), asm::locals(image));
    let mut of_image: Names =
        after.0.iter().map(|(symbol, read)| (symbol.clone(), Name::Kept(read.clone()))).collect();
    for (symbol, read) in &before.0 {
        let mut here = BTreeSet::new();
        let renamed = moved.rename(read, &mut here);
        if here.is_empty() {
            if !taken.insert(renamed.clone()) {
                two.push(renamed.clone());
            }
            let name = if renamed == *read { Name::Kept(renamed) } else { Name::Changed(renamed) };
            names.insert(symbol.clone(), name);
            continue;
        }
        let can_be = [renamed, moved.rename_doubtful(read)];
        let now: Vec<_> = after
            .0
            .iter()
            .filter(|(_, other)| can_be.iter().any(|n| unnumbered(n) == unnumbered(other)))
            .collect();
        if !read.starts_with("_Z")
            && here_l.contains(symbol.as_str())
            && now.iter().all(|(symbol, _)| there_l.contains(symbol.as_str()))
        {
            names.insert(symbol.clone(), Name::Local);
            of_image.extend(now.iter().map(|(symbol, _)| ((*symbol).clone(), Name::Local)));
            continue;
        }
        let guess = can_be.iter().find(|n| there.contains(n));
        // A symbol that the demangler does not read, by its place in the text.
        let guess = guess.cloned().unwrap_or_else(|| can_be[1].clone());
        let is_there = there.contains(&guess);
        names.insert(symbol.clone(), Name::Changed(guess.clone()));
        unknown.push((read.clone(), guess, is_there));
    }
    let p = asm::emitted(source, &names);
    let q = asm::emitted(image, &of_image);
    let texts = |parts: Parts<'_>| -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for line in parts.into_iter().flatten().flat_map(|part| &part.lines) {
            for piece in line.split(asm::OPEN).skip(1) {
                let text = piece.split(asm::CLOSE).next().unwrap_or("");
                *out.entry(text.to_owned()).or_default() += 1;
            }
        }
        out
    };
    let holders: BTreeSet<String> = entities(&p, &q)
        .filter(|(_, a, b)| a.is_some() && b.is_some() && texts(*a) != texts(*b))
        .map(|(name, _, _)| name.to_owned())
        .collect();
    let referred = |name: &str| {
        let refers = |h: &&String| {
            p.entities.get(*h).is_some_and(|parts| {
                parts.iter().any(|part| part.lines.iter().any(|l| refers(l, name)))
            })
        };
        holders.iter().filter(refers).count()
    };
    let mut rows = Vec::new();
    let mut row = |function: &str, reason, detail: String| {
        rows.push(ProbeRow {
            function: function.to_owned(),
            reason,
            detail,
            text: holders.contains(function),
            referred: referred(function),
        });
    };
    for (read, guess, is_there) in &unknown {
        let detail = format!("{read} (in the image: {})", if *is_there { "found" } else { "not found" });
        row(guess, "map cannot tell", detail);
    }
    for name in &two {
        row(name, "two entities, one name", String::new());
    }
    for (side, e) in [("source", &p), ("image", &q)] {
        for lost in &e.lost {
            row(lost, "lost label", side.to_owned());
        }
    }
    let mut rests: BTreeMap<&str, Rest> = BTreeMap::new();
    for (entity, a, b) in entities(&p, &q) {
        let mut rest = Rest::default();
        if a.zip(b).is_some_and(|(a, b)| rest.add(a, b)) {
            rests.insert(entity, rest);
        } else {
            row(entity, "code differs", difference(entity, a, b));
        }
    }
    for (entity, rest) in &rests {
        if let Err((a, b)) = lengths(&p, entity, rest, &rests) {
            row(entity, "operand", format!("{a} became {b}"));
        }
    }
    let mut start_up = Rest::default();
    if !start_up.add(&p.start_up, &q.start_up) || !start_up.numbers.is_empty() {
        row(START_UP, "start-up", difference(START_UP, Some(&p.start_up), Some(&q.start_up)));
    } else if !start_up.strings.is_empty() {
        row(START_UP, "start-up text", format!("{:?}", start_up.strings));
    }
    if p.attributes != q.attributes {
        row(ATTRIBUTES, "attributes", String::new());
    }
    if let Some((name, why)) = exchanged(&p, &q) {
        row(&name, "exchanged", why);
    }
    if let Some(name) = doubtful_name(&before, &after, moved) {
        row(&name, "text of two symbols", String::new());
    }
    (p.entities.len(), holders, rows)
}

/// The first entity that uses another local object or function than before,
/// where the texts show both by their equal contents. Each of the source has
/// to be one and the same of the image at every use.
fn exchanged(p: &Emitted, q: &Emitted) -> Option<(String, String)> {
    let (mut now, mut before) = (BTreeMap::new(), BTreeMap::new());
    let of = |e: &'_ Emitted, name: &str| -> Vec<String> {
        let parts = if name == START_UP { Some(&e.start_up) } else { e.entities.get(name) };
        parts.into_iter().flatten().flat_map(|part| part.locals.iter().cloned()).collect()
    };
    p.entities.keys().map(String::as_str).chain([START_UP]).find_map(|entity| {
        let (a, b) = (of(p, entity), of(q, entity));
        let same = a.len() == b.len()
            && a.into_iter().zip(b).all(|(a, b)| {
                *now.entry(a.clone()).or_insert_with(|| b.clone()) == b
                    && *before.entry(b).or_insert_with(|| a.clone()) == a
            });
        let why = "it uses another local object or function with the same contents";
        (!same).then(|| (entity.to_owned(), why.to_owned()))
    })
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
        let is = |(x, y): &&&Pair| is_length((x.as_str(), y.as_str()), (a, b));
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
    for (entity, rest) in rests.iter().filter(|(_, rest)| !rest.strings.is_empty()) {
        let mut pairs: BTreeMap<Pair, u64> = BTreeMap::new();
        for pair in &rest.strings {
            *pairs.entry(pair.clone()).or_default() += 1;
        }
        out.uses.push(((*entity).to_owned(), pairs));
    }
    if out.trusted.is_none()
        && let Some((a, b)) = rests.values().find_map(|rest| rest.alone.first())
    {
        out.trusted = Some(format!("the operand {a} became {b}, not beside a text of that length"));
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
