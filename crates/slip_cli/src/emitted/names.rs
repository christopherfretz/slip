//! Which of the names that a compiler printed have moved
//! (`spec/landed/migrate/WP-713.md` §2).
//!
//! For the text of `__PRETTY_FUNCTION__` alone, which holds the names of its
//! function as the compiler prints them. No symbol is read. Whatever the text
//! does not settle is no answer, never a guess.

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

impl Moved {
    pub(crate) fn new<'a>(
        from: &str,
        to: &str,
        entities: impl Iterator<Item = Entity<'a>>,
    ) -> Self {
        let root = format!("{from}::");
        let mut rows = Vec::new();
        let mut classes: BTreeMap<&str, Sides> = BTreeMap::new();
        for e in entities.filter(|e| e.path.starts_with(&root)) {
            if followed(e.kind) {
                classes.entry(e.path).or_default().add(e.moved);
                rows.push(e);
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
        Self { from: from.to_owned(), to: to.to_owned(), names, templates, overloads }
    }

    /// Whether the entity that `text` begins with moved; `None`: the map
    /// cannot tell.
    fn decide(&self, text: &str) -> Option<bool> {
        let parts = path(text);
        let own = self.from.split("::").count();
        let mut name = self.from.clone();
        for &(start, end) in parts.get(own..)? {
            name.push_str("::");
            name.push_str(&plain(&text[start..end]));
            let Some(sides) = self.names.get(&name) else { continue };
            if let Some(moved) = sides.only() {
                return Some(moved);
            }
            if text[end..].starts_with('<') {
                return self.templates.get(&name)?.only();
            }
            return self.overloads.get(&(name, parameters(&text[end..])?))?.only();
        }
        None
    }

    /// `text`, that of a string constant, as the image writes it. What does not
    /// move keeps its name; a name the map cannot tell goes to `unknown`.
    pub(crate) fn rename_text(&self, text: &str, unknown: &mut BTreeSet<String>) -> String {
        written(text, &self.from, &self.to, |name| {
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
        plainly(&now, &self.to) == plainly(after, &self.to)
    }
}

#[cfg(test)]
mod tests;
