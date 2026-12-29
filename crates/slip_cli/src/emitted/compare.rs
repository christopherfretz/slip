//! Whether an image emits what its source emits, entity by entity
//! (`spec/landed/migrate/WP-713.md` §3 and §4).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::symbols::Owners;
use slip_model::relaxed::text_digest;

use super::asm::{self, ChangedText, Emitted, Part, Place, Spot};
use super::identity::{Identity, Pairs, Sides, Symbols, Unplaced, identity};
use super::order::{Rule, blamed, owned, shows_only_its_name};
use super::{Nameless, Owned};

/// What the comparison of one command's two texts says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Equal,
    /// Equal apart from these texts of string constants, each pair once.
    /// `movers` are all entities with such a text, moved or not, and `symbols` the
    /// symbols that the source gives to the definitions with one.
    Strings {
        texts: Vec<Text>,
        movers: BTreeSet<Digest>,
        symbols: BTreeSet<String>,
    },
    /// The first entity that differs, and how; `movers` are all that differ by
    /// more than texts, moved or not, and `symbols` the symbols that differ, be it
    /// by a text, named like `first`.
    Differs {
        first: String,
        why: String,
        movers: BTreeSet<Digest>,
        symbols: BTreeSet<String>,
    },
    /// What the texts do not settle, and all `symbols` for which they do not.
    NoAnswer {
        first: String,
        why: String,
        movers: BTreeSet<Digest>,
        nameless: Nameless,
        symbols: BTreeSet<String>,
    },
}

/// A text of a string constant that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Text {
    /// The symbol that the source gives to what uses it first, if it has one.
    pub user: Option<String>,
    /// For a report, from a little before the first difference on.
    pub before: String,
    pub after: String,
    /// The [`text_digest`] of the constant's bytes before and after, without the
    /// zero that ends them. An error is why they are not known.
    pub digests: Result<(Digest, Digest), &'static str>,
}

impl Text {
    fn of(user: Option<&str>, text: ChangedText<'_>) -> Self {
        let digest = |text| {
            let bytes = asm::bytes_of(text).ok_or("its bytes cannot be read back")?;
            // clang writes a literal with a zero inside as one text.
            if bytes.contains(&0) { Err(NOT_WHOLE) } else { Ok(text_digest(&bytes)) }
        };
        let digests = if text.whole {
            digest(text.before).and_then(|before| Ok((before, digest(text.after)?)))
        } else {
            Err(NOT_WHOLE)
        };
        let user = user.map(str::to_owned);
        let (before, after) = from_difference(text.before, text.after);
        Self { user, before, after, digests }
    }
}

/// One string constant at one place, if its text changed. A place is a line that
/// names the constant: two such lines are two slots, for the image can have another
/// constant for each. A place in the source has one slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    /// Where the source uses it. It is the same whatever image the source is
    /// compared with.
    pub place: Place,
    /// Where the image uses what the comparison put beside it. Local definitions
    /// that nothing uses are paired by what they hold, so that a changed text can
    /// put another one there.
    pub image: Place,
    /// The whole texts, as the assembler reads them.
    pub before: String,
    pub after: String,
    /// See [`Text::digests`].
    pub digests: Result<(Digest, Digest), &'static str>,
}

impl Comparison {
    /// A changed text that no slot has: definitions that are met twice can be paired
    /// in two ways, and a place keeps one of them.
    pub(super) fn without_slot(&self) -> Option<&Text> {
        let Verdict::Strings { texts, .. } = &self.verdict else { return None };
        texts.iter().find(|text| !self.slots.iter().any(|slot| slot.digests == text.digests))
    }
}

const NOT_WHOLE: &str = "it is not all of a constant without a name";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Comparison {
    pub verdict: Verdict,
    /// Every place of the texts of [`Verdict::Strings`], by the places in the
    /// source; empty for any other verdict.
    pub slots: Vec<Slot>,
    /// Entities the source emits.
    pub entities: u64,
    /// How many of them hold a name that moved.
    pub moved: u64,
    /// The names of types that a program can read and that follow the rename.
    pub type_names: BTreeSet<(String, String)>,
    /// The symbols that changed and that other files see: before and now.
    pub pairs: Pairs,
    /// The rule about symbols without a name that gives no answer.
    pub rule: Option<Rule>,
}

/// The texts in which two definitions of an entity differ, each once, and those
/// seen so far.
#[derive(Default)]
struct Rest<'a> {
    texts: Vec<Text>,
    /// By the number in `texts`.
    seen: BTreeMap<(&'a str, &'a str, bool), usize>,
    /// Every place of a changed text in the source, with the place in the image, the
    /// two texts and their number in `texts`. What several entities show by its
    /// contents is met with each, and an object of a named section with the section
    /// too. The section comes last and is the one that is kept: it pairs by position,
    /// and local definitions are paired by what they hold.
    slots: BTreeMap<Spot, (Spot, &'a str, &'a str, usize)>,
}

impl<'a> Rest<'a> {
    /// `false`: something else differs. A number is no text, even where it is
    /// the length of one. The texts behind such a line are added too.
    fn add(&mut self, a: &'a [Part], b: &'a [Part]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).fold(true, |same, (a, b)| {
                let alike = a.section == b.section && a.lines.len() == b.lines.len();
                let lines = if alike { 0..a.lines.len() } else { 0..0 };
                lines.fold(same && alike, |same, at| self.line(a, b, at) && same)
            })
    }

    /// The same for the line number `at` of two parts that both have it.
    fn line(&mut self, p: &'a Part, q: &'a Part, at: usize) -> bool {
        let (a, b) = (&p.lines[at], &q.lines[at]);
        if a == b {
            return true;
        }
        // Lines that are not the same differ, also where no text shows it.
        let texts = asm::changed_texts(a, b).filter(|texts| !texts.is_empty());
        for text in texts.iter().flatten() {
            let number =
                *self.seen.entry((text.before, text.after, text.whole)).or_insert_with(|| {
                    self.texts.push(Text::of(p.symbol.as_deref(), *text));
                    self.texts.len() - 1
                });
            let image = q.spot(at, text.at);
            self.slots.insert(p.spot(at, text.at), (image, text.before, text.after, number));
        }
        texts.is_some()
    }

    /// The symbols that the source gives to the definitions with a changed text.
    fn symbols(&self, p: &Emitted) -> BTreeSet<String> {
        holders(p, |spot| self.slots.contains_key(spot))
    }

    /// The same definitions by the symbols of the image.
    fn symbols_now(&self, q: &Emitted) -> BTreeSet<String> {
        let changed: BTreeSet<Spot> = self.slots.values().map(|(image, ..)| *image).collect();
        holders(q, |spot| changed.contains(spot))
    }

    /// The slots with the names of their places.
    fn named(&self, p: &Emitted, q: &Emitted) -> Vec<Slot> {
        let slots = self.slots.iter().map(|(a, (b, before, after, number))| Slot {
            place: p.place(*a),
            image: q.place(*b),
            before: (*before).to_owned(),
            after: (*after).to_owned(),
            digests: self.texts[*number].digests,
        });
        let mut slots: Vec<Slot> = slots.collect();
        slots.sort_by(|a, b| a.place.cmp(&b.place));
        slots
    }
}

/// The symbols of the definitions that have a `changed` text themselves. What only
/// shows the contents of such a one is as it was. A definition without a symbol of
/// its own is of the one that shows it.
fn holders(side: &Emitted, changed: impl Fn(&Spot) -> bool) -> BTreeSet<String> {
    let is_symbol = |label: &String| !label.starts_with(['(', '.']) && !asm::is_made(label);
    let mut out = BTreeSet::new();
    for part in parts(side) {
        for (_, spot) in part.texts.iter().filter(|(_, spot)| changed(spot)) {
            let own = Some(side.place(*spot).entity).filter(is_symbol);
            out.extend(own.or_else(|| part.symbol.clone().filter(is_symbol)));
        }
    }
    out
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
        let only_texts =
            |a: &str, b: &str| asm::changed_texts(a, b).is_some_and(|texts| !texts.is_empty());
        let text = |l: &&String| others.iter().any(|o| only_texts(l, o));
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
pub(super) fn from_difference(a: &str, b: &str) -> (String, String) {
    const BEFORE: usize = 40;
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let from = |line: &str| {
        let Some(skip) = same.checked_sub(BEFORE).filter(|n| *n > 0) else { return shown(line) };
        format!("...{}", shown(&line.chars().skip(skip).collect::<String>()))
    };
    (from(a), from(b))
}

/// Compares what `source` and `image` emit, with the front end's symbols of
/// both.
#[cfg(test)]
pub(crate) fn compare(source: &str, image: &str, rows: Sides<'_>) -> Comparison {
    compare_owned([source, image], rows, &Owners::default())
}

/// The same with whose the symbols are.
#[cfg(test)]
fn compare_owned([source, image]: [&str; 2], rows: Sides<'_>, owners: &Owners) -> Comparison {
    let symbols = [&Symbols::of(source), &Symbols::of(image)];
    compare_symbols([source, image], symbols, rows, owners, false)
}

/// The same with the symbols of the two texts. A pair by order that the
/// comparison used is a guess still: [`super::order::unconfirmed`]. `owners` say
/// only what a refusal names. `given_objects` is that of [`super::Sides`].
pub(super) fn compare_symbols(
    [source, image]: [&str; 2],
    [before, after]: [&Symbols<'_>; 2],
    rows: Sides<'_>,
    owners: &Owners,
    given_objects: bool,
) -> Comparison {
    let mut names = identity(before, after, rows);
    let p = asm::emitted(source, &names.source, given_objects);
    let q = asm::emitted(image, &names.image, given_objects);
    let mut out = Comparison {
        verdict: Verdict::Equal,
        slots: Vec::new(),
        entities: p.entities.values().map(|parts| parts.len() as u64).sum(),
        moved: p.moved.len() as u64,
        type_names: BTreeSet::new(),
        pairs: described(&mut names, &p, &q, owners),
        rule: None,
    };
    let keys = |name: &str| names.keys.get(name).into_iter().flatten().copied();
    let mut rest = Rest::default();
    let shows_nothing = |(a, pair): &(&String, &super::identity::Pair)| {
        pair.by_order && (shows_only_its_name(a) || shows_only_its_name(&pair.now))
    };
    if let Some(why) = asm::marked(source, image) {
        let first = "(characters)".to_owned();
        out.verdict = no_answer(first, why);
    } else if let Some(first) = p.lost.first().or_else(|| q.lost.first()) {
        let why = "a label of the compiler that nothing defines".to_owned();
        out.verdict = no_answer(first.clone(), why);
    } else if names.only_gone()
        && let Some((first, why)) = differs(&p, &q, &mut rest)
    {
        let mut texts = Rest::default();
        let all = differing(&p, &q, &mut texts).into_iter().chain([first.as_str()]);
        let all: BTreeSet<&str> = all.collect();
        // What a guess names has no entity, and is of those that use it.
        let guessed = out.pairs.values().filter(|pair| pair.by_order && all.contains(&*pair.now));
        let users = guessed.flat_map(|pair| pair.users.iter().copied());
        let mut movers: BTreeSet<Digest> = users.collect();
        movers.extend(all.iter().flat_map(|name| of_entity(&names, [&p, &q], name)));
        // A definition without a label has a name in brackets, and a section can
        // show what stands in it by its contents.
        let is_symbol = |name: &&str| {
            let defined = [&p, &q].iter().any(|side| side.entities.contains_key(*name));
            defined && !name.starts_with('(')
        };
        // A text alone holds nothing back, but its symbol differs too.
        let mut symbols = texts.symbols_now(&q);
        symbols.extend(all.into_iter().filter(is_symbol).map(str::to_owned));
        out.verdict = Verdict::Differs { first, why, movers, symbols };
    } else if let Some((first, why)) = names.unplaced.iter().min_by_key(|(_, why)| **why) {
        // What has no entity is of those that use it.
        let (alone, known): (BTreeSet<&str>, BTreeSet<&str>) =
            names.unplaced.keys().map(String::as_str).partition(|s| keys(s).next().is_none());
        let mut movers = known.iter().copied().flat_map(keys).collect();
        let mut users = alone.iter().map(|symbol| (*symbol, BTreeSet::new())).collect();
        for side in [&p, &q] {
            side.add_users(&mut users);
        }
        let of = |(symbol, users): (&str, BTreeSet<&str>)| {
            let users = users.into_iter().flat_map(keys).collect();
            let units = owners.of_symbol(symbol).collect();
            (symbol.to_owned(), owned(&units, &users, &mut movers))
        };
        let mut nameless: Nameless = users.into_iter().map(of).collect();
        // All that the reader is refused for has to be new for one more try.
        if !nameless.is_empty() {
            nameless.extend(known.iter().map(|symbol| ((*symbol).to_owned(), Owned::default())));
        }
        out.rule = (*why == Unplaced::NoName).then_some(Rule::Numbers);
        let (first, why) = (first.clone(), why.why().to_owned());
        let symbols = names.unplaced.keys().cloned().collect();
        out.verdict = Verdict::NoAnswer { first, why, movers, nameless, symbols };
    } else if let Some((first, _)) = out.pairs.iter().find(shows_nothing) {
        let (first, why) = (first.clone(), Rule::TypeName.why().to_owned());
        let all = out.pairs.iter().filter(shows_nothing);
        let (movers, nameless) = blamed(all);
        out.rule = Some(Rule::TypeName);
        let symbols = nameless.keys().cloned().collect();
        out.verdict = Verdict::NoAnswer { first, why, movers, nameless, symbols };
    } else {
        if !rest.texts.is_empty() {
            let changed = entities(&p, &q).filter(|(_, a, b)| changes(*a, *b));
            let movers = changed.flat_map(|(name, ..)| of_entity(&names, [&p, &q], name));
            let movers = movers.collect();
            out.slots = rest.named(&p, &q);
            let symbols = rest.symbols(&p);
            out.verdict = Verdict::Strings { texts: rest.texts, movers, symbols };
        }
        let both = p.type_names.iter();
        let both = both.filter_map(|(entity, a)| Some((a, q.type_names.get(entity)?)));
        // The lines are equal, so each part of the one text has as many as that
        // of the other.
        let at_uses =
            parts(&p).zip(parts(&q)).flat_map(|(a, b)| a.type_names.iter().zip(&b.type_names));
        let changed = both.chain(at_uses).filter(|(a, b)| a != b);
        out.type_names = changed.map(|(a, b)| (a.clone(), b.clone())).collect();
    }
    out
}

/// Every part of a text: those of its entities, of the start-up and of the
/// sections with a name of the program's.
fn parts(side: &Emitted) -> impl Iterator<Item = &Part> {
    side.entities.values().flatten().chain(&side.start_up).chain(side.order.values())
}

/// The keys of an entity that differs, and of the local functions and objects
/// whose contents are among its lines, as those of a copy are that g++ makes of a
/// function for its callers.
fn of_entity(names: &Identity, sides: [&Emitted; 2], entity: &str) -> BTreeSet<Digest> {
    let parts = sides.into_iter().filter_map(|side| side.entities.get(entity)).flatten();
    let locals = parts.flat_map(|part| &part.locals).map(String::as_str);
    let keys = locals.chain([entity]).filter_map(|name| names.keys.get(name));
    keys.flatten().copied().collect()
}

/// No answer, for a reason that names no entity.
fn no_answer(first: String, why: String) -> Verdict {
    let (movers, nameless, symbols) = Default::default();
    Verdict::NoAnswer { first, why, movers, nameless, symbols }
}

/// The pairs of `names`, with whether both texts define the symbol and, for a
/// guess, the entities that use it and its owners.
fn described(names: &mut Identity, p: &Emitted, q: &Emitted, owners: &Owners) -> Pairs {
    let mut pairs = std::mem::take(&mut names.pairs);
    for pair in pairs.values_mut() {
        pair.defined = [p, q].iter().all(|e| e.entities.contains_key(&pair.now));
    }
    let guessed = pairs.values().filter(|pair| pair.by_order);
    let guessed: Vec<String> = guessed.map(|pair| pair.now.clone()).collect();
    if guessed.is_empty() {
        return pairs;
    }
    let mut users = guessed.iter().map(|now| (now.as_str(), BTreeSet::new())).collect();
    for side in [p, q] {
        side.add_users(&mut users);
    }
    let groups = [p.groups(), q.groups()];
    for (symbol, pair) in pairs.iter_mut().filter(|(_, pair)| pair.by_order) {
        // The name of a group that no line uses is defined by what it holds.
        pair.defined |= groups.iter().all(|groups| groups.contains(&*pair.now));
        let entities = users.get(pair.now.as_str()).into_iter().flatten();
        pair.users = entities.filter_map(|e| names.keys.get(*e)).flatten().copied().collect();
        pair.owners = owners.of_symbol(symbol).chain(owners.of_symbol(&pair.now)).collect();
    }
    pairs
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
        // Equal texts have equally many. `zip` alone would not see that.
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
fn misplaced<'a>(p: &'a Emitted, q: &'a Emitted, rest: &mut Rest<'a>) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let sections: BTreeSet<&String> = p.order.keys().chain(q.order.keys()).collect();
    for section in sections {
        let parts = [p, q].map(|e| e.order.get(section));
        let [a, b] = parts.map(|part| part.map_or(&[][..], |part| &part.lines));
        for at in 0..a.len().max(b.len()) {
            let both = parts[0].zip(parts[1]).filter(|_| at < a.len().min(b.len()));
            // The position decides: a place whose text it shows unchanged has no slot.
            if let Some((a, _)) = both {
                for (_, spot) in a.texts.iter().filter(|(line, _)| *line == at) {
                    rest.slots.remove(spot);
                }
            }
            if !both.is_some_and(|(a, b)| rest.line(a, b, at)) {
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

/// The names of all entities that differ by more than texts. Every changed text goes
/// to `rest`.
fn differing<'a>(p: &'a Emitted, q: &'a Emitted, rest: &mut Rest<'a>) -> BTreeSet<&'a str> {
    let differ = entities(p, q).filter(|(_, a, b)| !a.zip(*b).is_some_and(|(a, b)| rest.add(a, b)));
    let mut out: BTreeSet<&str> = differ.map(|(entity, ..)| entity).collect();
    rest.add(&p.start_up, &q.start_up);
    out.extend(misplaced(p, q, rest).into_iter().map(|(entity, _)| entity));
    out
}

/// Whether two definitions differ in a line, be it in a text.
fn changes(a: Parts<'_>, b: Parts<'_>) -> bool {
    let [a, b] = [a, b].map(|parts| parts.into_iter().flatten().map(|part| &part.lines));
    !a.eq(b)
}

/// The first entity that differs by more than texts. The first text goes to
/// `rest`.
fn differs<'a>(p: &'a Emitted, q: &'a Emitted, rest: &mut Rest<'a>) -> Option<(String, String)> {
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
    if let Some((entity, section)) = misplaced(p, q, rest).first() {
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
    exchanged(p, q)
}

#[cfg(test)]
mod tests;
