//! Which of the names a compiler wrote have moved
//! (`spec/landed/migrate/WP-713.md` §2).
//!
//! The names are read from demangled text, which is provisional: the front
//! end is to read a mangled name into its parts. Whatever the text does not
//! settle is no answer, never a guess.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::keys::KeyKind;

/// One entity of the source, as the command's own parse recorded it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entity<'a> {
    pub kind: KeyKind,
    /// With every enclosing namespace, without parameters.
    pub path: &'a str,
    /// The display name, which has the parameters.
    pub display: &'a str,
    pub moved: bool,
}

/// The kinds a path of the compiler's names can lead to.
fn followed(kind: KeyKind) -> bool {
    matches!(
        kind,
        KeyKind::Function
            | KeyKind::FunctionTemplate
            | KeyKind::Class
            | KeyKind::ClassTemplate
            | KeyKind::PartialSpecialisation
            | KeyKind::Enumeration
            | KeyKind::Variable
            | KeyKind::VariableTemplate
            | KeyKind::Alias
            | KeyKind::AliasTemplate
    )
}

fn is_template(kind: KeyKind) -> bool {
    matches!(
        kind,
        KeyKind::FunctionTemplate
            | KeyKind::ClassTemplate
            | KeyKind::PartialSpecialisation
            | KeyKind::VariableTemplate
            | KeyKind::AliasTemplate
    )
}

/// Whether the entities of one name moved: some did, some did not.
#[derive(Clone, Copy, Debug, Default)]
struct Sides {
    moved: bool,
    stayed: bool,
}

impl Sides {
    fn add(&mut self, moved: bool) {
        self.moved |= moved;
        self.stayed |= !moved;
    }

    fn only(self) -> Option<bool> {
        (self.moved != self.stayed).then_some(self.moved)
    }
}

/// The entity map of one command: the names under `from`, and what of them
/// is now under `to`.
#[derive(Debug)]
pub(crate) struct Moved {
    from: String,
    to: String,
    names: BTreeMap<String, Sides>,
    /// The templates of `names` alone: only one of them has arguments.
    templates: BTreeMap<String, Sides>,
    /// By path and parameters, for a name of which some overloads moved.
    overloads: BTreeMap<(String, String), Sides>,
    /// By last word, whatever the kind; empty for what has no name.
    words: BTreeMap<String, Sides>,
}

pub(super) fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn after_words(s: &str) -> usize {
    s.find(|c| !word(c)).unwrap_or(s.len())
}

/// The operators as a demangler writes them, the longer before its prefix.
const OPERATORS: [&str; 44] = [
    "()",
    "[]",
    " new[]",
    " new",
    " delete[]",
    " delete",
    "<=>",
    "<<=",
    ">>=",
    "->*",
    "->",
    "<<",
    ">>",
    "-=",
    "+=",
    "*=",
    "/=",
    "%=",
    "^=",
    "&=",
    "|=",
    "!=",
    "==",
    "<=",
    ">=",
    "&&",
    "||",
    "++",
    "--",
    "-",
    "+",
    "*",
    "/",
    "%",
    "^",
    "&",
    "|",
    "~",
    "!",
    "=",
    "<",
    ">",
    ",",
    " co_await",
];

/// The length of the part of a path that `s` begins with.
fn segment(s: &str) -> Option<usize> {
    for unnamed in ["(anonymous namespace)", "{anonymous}"] {
        if s.starts_with(unnamed) {
            return Some(unnamed.len());
        }
    }
    if let Some(rest) = s.strip_prefix("operator") {
        let done = s.len() - rest.len();
        let literal = rest.trim_start();
        if let Some(name) = literal.strip_prefix("\"\"").map(str::trim_start)
            && after_words(name) > 0
        {
            return Some(s.len() - name.len() + after_words(name));
        }
        if let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op)) {
            return Some(done + op.len());
        }
    }
    let mut end = after_words(s);
    if end == 0 {
        return None;
    }
    while let Some(tag) = s[end..].strip_prefix("[abi:") {
        let n = after_words(tag);
        if n == 0 || !tag[n..].starts_with(']') {
            break;
        }
        end += "[abi:".len() + n + 1;
    }
    Some(end)
}

/// The path `s` begins with: the end of each part.
pub(super) fn path(s: &str) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut at = 0;
    while let Some(n) = segment(&s[at..]) {
        parts.push((at, at + n));
        if !s[at + n..].starts_with("::") {
            break;
        }
        at += n + 2;
    }
    parts
}

/// A part of a path as the entity map spells it.
pub(super) fn plain(part: &str) -> String {
    if part == "{anonymous}" {
        return "(anonymous namespace)".to_owned();
    }
    part.split_once("[abi:").map_or(part, |(name, _)| name).to_owned()
}

/// The parameter list `s` begins with in one spelling: `const T &` and
/// `T const&` are the same.
pub(super) fn parameters(s: &str) -> Option<String> {
    if !s.starts_with('(') {
        return None;
    }
    let (mut depth, mut list, mut one) = (0u32, Vec::new(), String::new());
    for c in s.chars() {
        if matches!(c, '(' | '<' | '[') {
            depth += 1;
        }
        if depth > 1 || !matches!(c, '(' | ')') {
            if c == ',' && depth == 1 {
                list.push(std::mem::take(&mut one));
            } else {
                one.push(c);
            }
        }
        if matches!(c, ')' | '>' | ']') {
            depth = depth.saturating_sub(1);
        }
        if depth == 0 {
            break;
        }
    }
    list.push(one);
    let spelled = list.iter().map(|p| {
        let p = p.trim();
        let east = p.strip_prefix("const ").and_then(|rest| {
            let end = rest.find(['*', '&']).unwrap_or(rest.len());
            (end > 0).then(|| format!("{} const{}", &rest[..end], &rest[end..]))
        });
        east.unwrap_or_else(|| p.to_owned()).split_whitespace().collect::<String>()
    });
    Some(spelled.collect::<Vec<_>>().join(","))
}

/// `text` from each name on that is written under `root`.
fn roots<'a>(text: &'a str, root: &str) -> impl Iterator<Item = &'a str> {
    let root = format!("{root}::");
    let (mut done, mut from) = (0, 0);
    std::iter::from_fn(move || {
        while let Some(at) = text[from..].find(&root).map(|i| i + from) {
            from = at + text[at..].chars().next().map_or(1, char::len_utf8);
            let start = if text[..at].ends_with("::") { at - 2 } else { at };
            let inner = text[..start].ends_with(|c| word(c) || c == ':');
            if !inner && start >= done {
                done = at + root.len();
                from = done;
                return Some(&text[at..]);
            }
        }
        None
    })
}

/// `text` with the names under `from` that `moves` picks written under `to`;
/// it is given the text from that name on.
fn written(text: &str, from: &str, to: &str, mut moves: impl FnMut(&str) -> bool) -> String {
    let (mut out, mut done) = (String::new(), 0);
    for name in roots(text, from) {
        let at = text.len() - name.len();
        // `::` before the root counts as written with it.
        let start = if text[..at].ends_with("::") { at - 2 } else { at };
        out.push_str(&text[done..start]);
        out.push_str(if moves(name) { to } else { from });
        out.push_str("::");
        done = at + from.len() + 2;
    }
    out + &text[done..]
}

/// `text` without `::` before the names under `root`.
fn plainly(text: &str, root: &str) -> String {
    written(text, root, root, |_| true)
}

fn last_word(path: &str) -> &str {
    let path = &path[..path.find(['(', '<']).unwrap_or(path.len())];
    path.rsplit("::").next().unwrap_or(path)
}

/// A path as a mangled name writes it: each part after its length.
fn code(path: &str) -> String {
    path.split("::").flat_map(|part| [part.len().to_string(), part.to_owned()]).collect()
}

/// The inline namespace of the library's strings with its length. Its last
/// two digits and the length of the name behind it, `7__cxx1112basic_string`,
/// read like a length of 1112.
const LIBRARY: &str = "7__cxx11";

/// The number `s` begins with, and how many digits it has.
fn length_at(s: &str) -> Option<(usize, usize)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || s.starts_with('0') {
        return None;
    }
    Some((s[..digits].parse().ok()?, digits))
}

impl Moved {
    pub(crate) fn new<'a>(
        from: &str,
        to: &str,
        entities: impl Iterator<Item = Entity<'a>>,
    ) -> Self {
        let root = format!("{from}::");
        let (mut rows, mut words) = (Vec::new(), BTreeMap::<String, Sides>::new());
        let mut classes: BTreeMap<&str, Sides> = BTreeMap::new();
        for e in entities.filter(|e| e.path.starts_with(&root)) {
            if followed(e.kind) {
                classes.entry(e.path).or_default().add(e.moved);
                rows.push(e);
            } else {
                words.entry(last_word(e.path).to_owned()).or_default().add(e.moved);
            }
        }
        let mut names: BTreeMap<String, Sides> = BTreeMap::new();
        let mut templates: BTreeMap<String, Sides> = BTreeMap::new();
        let mut overloads: BTreeMap<(String, String), Sides> = BTreeMap::new();
        for e in &rows {
            let mut moved = e.moved;
            // A friend first declared in a class goes where the class goes.
            if !moved && let Some(at) = e.display.find("::friend ").filter(|&at| at > 0) {
                let class = &e.display[..at];
                let class = &class[..class.find('<').unwrap_or(class.len())];
                moved = classes.get(class).and_then(|c| c.only()) == Some(true);
            }
            names.entry(e.path.to_owned()).or_default().add(moved);
            if is_template(e.kind) {
                templates.entry(e.path.to_owned()).or_default().add(moved);
            }
            let last = e.path.rsplit("::").next().unwrap_or(e.path);
            if let Some(at) = e.display.rfind(&format!("{last}("))
                && let Some(params) = parameters(&e.display[at + last.len()..])
            {
                overloads.entry((e.path.to_owned(), params)).or_default().add(moved);
            }
        }
        for (name, sides) in &names {
            let word = words.entry(last_word(name).to_owned()).or_default();
            word.moved |= sides.moved;
            word.stayed |= sides.stayed;
        }
        Self { from: from.to_owned(), to: to.to_owned(), names, templates, overloads, words }
    }

    /// Whether the entity that `text` begins with moved; `None`: the map
    /// cannot tell.
    fn decide(&self, text: &str) -> Option<bool> {
        self.decided(text).map(|(_, moved)| moved)
    }

    /// The same with the path of the entity that settles it.
    fn decided(&self, text: &str) -> Option<(String, bool)> {
        let parts = path(text);
        let own = self.from.split("::").count();
        let mut name = self.from.clone();
        for &(start, end) in parts.get(own..)? {
            name.push_str("::");
            name.push_str(&plain(&text[start..end]));
            let Some(sides) = self.names.get(&name) else { continue };
            if let Some(moved) = sides.only() {
                return Some((name, moved));
            }
            if text[end..].starts_with('<') {
                let moved = self.templates.get(&name).and_then(|sides| sides.only())?;
                return Some((name, moved));
            }
            let list = parameters(&text[end..])?;
            let moved = self.overloads.get(&(name.clone(), list)).and_then(|s| s.only())?;
            return Some((name, moved));
        }
        None
    }

    /// `text` as the image writes it. What does not move keeps its name; a
    /// name the map cannot tell goes to `unknown`.
    pub(crate) fn rename(&self, text: &str, unknown: &mut BTreeSet<String>) -> String {
        if text.starts_with("_Z") {
            return self.mangled(text, unknown);
        }
        self.rename_text(text, unknown)
    }

    /// The same for a text that is no symbol: that of a string constant.
    pub(crate) fn rename_text(&self, text: &str, unknown: &mut BTreeSet<String>) -> String {
        self.replace(text, |name| {
            let moved = self.decide(name);
            if moved.is_none() {
                unknown.insert(text.to_owned());
            }
            moved == Some(true)
        })
    }

    /// Whether `after` is exactly what the map makes of the text `before`: a
    /// name that moves is under the new root, with or without `::` before it,
    /// and all else is the same byte for byte (WP-794).
    pub(crate) fn explains(&self, before: &str, after: &str) -> bool {
        let (mut now, mut done) = (String::new(), 0);
        for name in roots(before, &self.from) {
            match self.decide(name) {
                None => return false,
                Some(false) => {}
                Some(true) => {
                    let at = before.len() - name.len();
                    now.push_str(&before[done..at]);
                    now.push_str(&self.to);
                    done = at + self.from.len();
                }
            }
        }
        now.push_str(&before[done..]);
        let (now, after) = (plainly(&now, &self.to), plainly(after, &self.to));
        now == after || self.qualified(&now, &after)
    }

    /// TRIAL: whether `after` is `now` with the new root and what is below it
    /// written before names that had no such qualifier, each time that of an
    /// entity that moved: `Loc()` became `::neu::Loc()`.
    fn qualified(&self, now: &str, after: &str) -> bool {
        let root = format!("{}::", self.to);
        let (mut i, mut j) = (0, 0);
        loop {
            let (rest, new) = (&now[i..], &after[j..]);
            let start = |s: &str, at: usize| !s[..at].ends_with(|c| word(c) || c == ':');
            let same = rest.starts_with(&root);
            if new.starts_with(&root) && !same && start(now, i) && start(after, j) {
                let ends = new[root.len()..].match_indices("::").map(|(at, _)| root.len() + at + 2);
                let found = std::iter::once(root.len()).chain(ends).find(|&k| {
                    let path = &new[..k];
                    let len = new[k..].find(|c| !word(c)).unwrap_or(new.len() - k);
                    path.chars().all(|c| word(c) || c == ':')
                        && len > 0
                        && rest.starts_with(&new[k..k + len])
                        && !rest[len..].starts_with(word)
                        && self.decide(&format!("{}{}{rest}", self.from, &path[self.to.len()..]))
                            == Some(true)
                });
                let Some(k) = found else { return false };
                j += k;
                // The name itself, which is the same in both.
                let len = after[j..].find(|c| !word(c)).unwrap_or(after.len() - j);
                (i, j) = (i + len, j + len);
                continue;
            }
            match (rest.chars().next(), new.chars().next()) {
                (None, None) => return true,
                (Some(a), Some(b)) if a == b => (i, j) = (i + a.len_utf8(), j + b.len_utf8()),
                _ => return false,
            }
        }
    }

    /// The paths of the moved entities that `text`, a name of the source or
    /// of the image, is written with.
    pub(crate) fn named(&self, text: &str) -> BTreeSet<String> {
        let back = written(text, &self.to, &self.from, |_| true);
        let of = |text: &str| -> BTreeSet<String> {
            let decided = roots(text, &self.from).filter_map(|name| self.decided(name));
            decided.filter(|(_, moved)| *moved).map(|(path, _)| path).collect()
        };
        of(text).into_iter().chain(of(&back)).collect()
    }

    /// `text` with what the map cannot tell written as moved.
    pub(crate) fn rename_doubtful(&self, text: &str) -> String {
        self.replace(text, |name| self.decide(name) != Some(false))
    }

    /// `text` with each name under the root as `moves` says.
    fn replace(&self, text: &str, moves: impl FnMut(&str) -> bool) -> String {
        written(text, &self.from, &self.to, moves)
    }

    /// A symbol the demangler does not read. It is renamed in the mangled
    /// text, and only where that is exact; one that holds the last word of
    /// the root and is not exact goes to `unknown`.
    fn mangled(&self, symbol: &str, unknown: &mut BTreeSet<String>) -> String {
        let (from, to) = (code(&self.from), code(&self.to));
        let last = code(self.from.rsplit("::").next().unwrap_or(&self.from));
        if !symbol.contains(&last) {
            return symbol.to_owned();
        }
        let roots: Vec<usize> = symbol.match_indices(&from).map(|(at, _)| at).collect();
        // Every text that could be a name: one that covers a root makes the
        // root a part of a longer name. `known` are texts that are names, so
        // no length begins inside them.
        let covers = |known: &[usize], root: usize| {
            symbol.char_indices().take_while(|&(at, _)| at < root).any(|(at, _)| {
                let digits = symbol[at..].bytes().take_while(u8::is_ascii_digit).count().min(4);
                !symbol[at..].starts_with('0')
                    && !known.iter().any(|&name| name < at && at < name + LIBRARY.len())
                    && (1..=digits).any(|n| {
                        symbol[at..at + n].parse::<usize>().is_ok_and(|len| at + n + len > root)
                    })
            })
        };
        let mut known = Vec::new();
        for (at, _) in symbol.match_indices(LIBRARY) {
            if !covers(&known, at) {
                known.push(at);
            }
        }
        let covered = |root: usize| covers(&known, root);
        // The root begins a nested name (`N`, not the end of the operators
        // `aN` and `oN`) or an alias in a reflection.
        let begins = |root: usize| {
            let before = &symbol[..root];
            let nested = before.trim_end_matches(['r', 'V', 'K', 'R', 'O']);
            before.ends_with("LDmta")
                || (nested.ends_with('N') && !nested.ends_with("aN") && !nested.ends_with("oN"))
        };
        let mut exact = roots.len() == symbol.matches(&last).count();
        let mut said = BTreeSet::new();
        // The text without the names that the map decides from the root on.
        let (mut others, mut done) = (String::new(), 0);
        for &root in &roots {
            exact = exact && begins(root) && !covered(root);
            let (mut name, mut at) = (self.from.clone(), root + from.len());
            while let Some((len, digits)) = length_at(&symbol[at..]) {
                let Some(part) = symbol.get(at + digits..at + digits + len) else { break };
                name.push_str("::");
                name.push_str(part);
                at += digits + len;
            }
            said.insert(if exact { self.decide(&name) } else { None });
            others.push_str(symbol.get(done..root).unwrap_or_default());
            others.push(' ');
            done = at;
        }
        others.push_str(&symbol[done..]);
        // A name written before, shortened, can hide the root: then `others`
        // must not name anything that took the other side.
        let short = symbol.match_indices('S').any(|(at, _)| {
            let rest = symbol[at + 1..]
                .trim_start_matches(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase());
            rest.starts_with('_')
        });
        let names = |other: fn(&Sides) -> bool| {
            self.words.iter().filter(|(_, sides)| other(sides)).any(|(name, _)| {
                if name.is_empty() {
                    others.contains("Ut") || others.contains("Ul")
                } else {
                    others.contains(&code(name))
                }
            })
        };
        if said == BTreeSet::from([Some(false)]) && !(short && names(|s| s.moved)) {
            return symbol.to_owned();
        }
        let depth = |path: &str| path.split("::").count();
        let doubtful = others.contains(&code(self.to.rsplit("::").next().unwrap_or(&self.to)))
            || (short && depth(&self.from) != depth(&self.to))
            || names(|s| s.stayed);
        if said == BTreeSet::from([Some(true)]) && !doubtful {
            return symbol.replace(&from, &to);
        }
        unknown.insert(symbol.to_owned());
        symbol.to_owned()
    }
}

#[cfg(test)]
mod tests;
