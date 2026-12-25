//! Whether verify accepted each changed text of a compiled function in that
//! same function (WP-799). The function is the outermost one on both sides: a
//! lambda's text is that of the function the lambda is written in.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::relaxed::text_digest;

use super::names::Moved;

/// A text before and now, as the assembler reads it.
type Pair = (String, String);

/// What verify's record of one command says of changed texts, with the names
/// of the source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// Of each unit with changed stringised arguments: what kind of unit, its
    /// name, and the texts before and now.
    pub units: Vec<(u8, String, Vec<(Digest, Digest)>)>,
    /// Its rows that differ and that it did not accept.
    pub open: Vec<Open>,
    /// Not all of those are known.
    pub more: bool,
}

/// A row that differs and that verify did not accept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Open {
    pub name: String,
    /// The functions, variables and classes in which a substitution was made.
    /// `None`: not all of them are known.
    pub sites: Option<Vec<String>>,
    /// There may be further ones that the front end does not list.
    pub further: bool,
}

/// The value of a text of the assembler.
fn value(text: &str) -> Vec<u8> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes().peekable());
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        out.push(match bytes.next() {
            Some(first @ b'0'..=b'7') => {
                let mut n = u32::from(first - b'0');
                for _ in 0..2 {
                    let Some(b) = bytes.next_if(|b| matches!(b, b'0'..=b'7')) else { break };
                    n = n * 8 + u32::from(b - b'0');
                }
                n.to_le_bytes()[0]
            }
            Some(b'x' | b'X') => {
                let mut n = 0u32;
                while let Some(b) = bytes.next_if(u8::is_ascii_hexdigit) {
                    n = n.wrapping_mul(16) + char::from(b).to_digit(16).unwrap_or(0);
                }
                n.to_le_bytes()[0]
            }
            Some(b'n') => b'\n',
            Some(b't') => b'\t',
            Some(b'r') => b'\r',
            Some(b'b') => 8,
            Some(b'f') => 12,
            Some(b'v') => 11,
            Some(b'a') => 7,
            Some(other) => other,
            None => b'\\',
        });
    }
    out
}

/// The length of the operator with an angle bracket that an expression in `s`
/// has at `at`, written between two spaces; else 0.
fn infix(s: &str, at: usize) -> usize {
    let spaced = [" << ", " >> ", " <= ", " >= ", " < ", " <=> ", " -> "];
    let before = at.checked_sub(1).filter(|at| s.is_char_boundary(*at));
    let op = before.and_then(|at| spaced.iter().find(|op| s[at..].starts_with(**op)));
    op.map_or(0, |op| op.len() - 2)
}

/// The end of the bracket that `s` begins with. In an expression, as in
/// `decltype(...)`, `<` and `>` are operators too: one written between two
/// spaces, and a `>` that no `<` of the same bracket opened.
fn group(s: &str) -> Option<usize> {
    let mut open = Vec::new();
    let mut at = 0;
    while let Some(c) = s[at..].chars().next() {
        let infix = infix(s, at);
        if infix > 0 {
            at += infix;
            continue;
        }
        match c {
            '(' | '<' | '[' | '{' => open.push(c),
            '>' if s[..at].ends_with('-') || (at > 0 && open.last() != Some(&'<')) => {}
            ')' | '>' | ']' | '}' => {
                let begun = match c {
                    ')' => '(',
                    '>' => '<',
                    ']' => '[',
                    _ => '{',
                };
                if open.pop() != Some(begun) {
                    return None;
                }
            }
            _ => {}
        }
        at += c.len_utf8();
        if open.is_empty() {
            return Some(at);
        }
    }
    None
}

const UNNAMED: &str = "(anonymous namespace)";
/// The same in [`spelled`]'s spelling.
const BARE_UNNAMED: &str = "(anonymousnamespace)";

/// One spelling of a list of types and values: `const T &` and `T const&`
/// are the same, at any depth.
fn spelled(list: &str) -> Option<String> {
    let (mut out, mut one, mut at) = (Vec::new(), String::new(), 0);
    while let Some(c) = list[at..].chars().next() {
        let rest = &list[at..];
        if rest.starts_with(UNNAMED) {
            one.push_str(UNNAMED);
            at += UNNAMED.len();
        } else if infix(list, at) > 0 {
            let end = at + infix(list, at);
            one.push_str(&list[at..end]);
            at = end;
        } else if matches!(c, '(' | '<' | '[' | '{') {
            let n = group(rest)?;
            one.push(c);
            one.push_str(&spelled(&rest[1..n - 1])?);
            one.push_str(&rest[n - 1..n]);
            at += n;
        } else if c == ',' {
            out.push(std::mem::take(&mut one));
            at += 1;
        } else {
            one.push(c);
            at += c.len_utf8();
        }
    }
    out.push(one);
    let east = |one: &String| {
        let one = one.trim();
        let Some(rest) = one.strip_prefix("const ") else { return one.to_owned() };
        let (mut end, mut depth) = (rest.len(), 0u32);
        for (at, c) in rest.char_indices() {
            match c {
                '*' | '&' | '(' | '[' if depth == 0 && !rest[at..].starts_with(UNNAMED) => {
                    end = at;
                    break;
                }
                '(' | '<' | '[' => depth += 1,
                ')' | '>' | ']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        format!("{} const{}", rest[..end].trim_end(), &rest[end..])
    };
    let all: Vec<String> = out.iter().map(east).collect();
    Some(all.join(",").split_whitespace().collect())
}

/// Those with a bracket in them, a longer one before what it begins with.
const OPERATORS: [&str; 13] =
    ["()", "[]", "<=>", "<<=", ">>=", "->*", "->", "<<", ">>", "<=", ">=", "<", ">"];

/// One spelling of the path of a function.
fn spelled_path(path: &str) -> Option<String> {
    let of_operator = path.match_indices("operator").find_map(|(at, word)| {
        let end = at + word.len();
        let op = OPERATORS.iter().find(|op| path[end..].starts_with(**op))?;
        Some((&path[..at], end + op.len()))
    });
    let Some((before, end)) = of_operator else { return spelled(path) };
    Some(format!("{}{}{}", spelled(before)?, &path[before.len()..end], spelled(&path[end..])?))
}

/// Where the path of an entity begins in its name, and where its parameters
/// do.
fn path_of(name: &str) -> Option<(usize, Option<usize>)> {
    let (mut start, mut at, mut operator, mut open) = (0, 0, false, None);
    while let Some(c) = name[at..].chars().next() {
        let rest = &name[at..];
        let begins = !name[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        if begins && !operator && rest.starts_with("operator") {
            operator = true;
            at += "operator".len();
            at += OPERATORS.iter().find(|op| name[at..].starts_with(**op)).map_or(0, |op| op.len());
        } else if rest.starts_with(UNNAMED) {
            at += UNNAMED.len();
        } else if c == '(' && !name[..at].ends_with("decltype") {
            open = Some(at);
            break;
        } else if matches!(c, '(' | '<' | '[' | '{') {
            at += group(rest)?;
        } else {
            if c == ' ' && !operator {
                start = at + 1;
            }
            at += c.len_utf8();
        }
    }
    Some((start, open))
}

/// The outermost function that a name of the compiler or of verify is in, in
/// one spelling, and whether the name is that function's own.
fn function(name: &str) -> Option<(String, bool)> {
    const NOT_CODE: [&str; 8] = [
        "template <",
        "guard variable for ",
        "vtable for ",
        "typeinfo ",
        "VTT for ",
        "construction vtable for ",
        "reference temporary ",
        "TLS ",
    ];
    if NOT_CODE.iter().any(|start| name.starts_with(start)) || name.starts_with("_Z") {
        return None;
    }
    let name = name.replace("{anonymous}", UNNAMED).replace("std::nullptr_t", "decltype(nullptr)");
    let name = name.strip_prefix("non-virtual thunk to ").unwrap_or(&name);
    let name = name.strip_prefix("virtual thunk to ").unwrap_or(name);
    let (start, open) = path_of(name)?;
    let path = &name[start..open.unwrap_or(name.len())];
    let path = path.trim_start_matches(['*', '&']);
    let path = path.split_once("[abi:").map_or(path, |(path, _)| path);
    // A demangler gives what is in `main` without its parameters.
    if path.starts_with("main::") {
        return Some(("main".to_owned(), false));
    }
    let Some(open) = open else { return Some((spelled_path(path)?, true)) };
    let mut end = open + group(&name[open..])?;
    let list = spelled(&name[open + 1..end - 1])?;
    let mut after = String::new();
    while let Some(q) =
        [" const", " volatile", " &&", " &"].iter().find(|q| name[end..].starts_with(**q))
    {
        after.push_str(q.trim_start());
        end += q.len();
    }
    Some((format!("{}({list}){after}", spelled_path(path)?), end == name.len()))
}

/// The template that a substitution's row names, without parameters and
/// arguments. The row is `bindings in the match of D for <...>`, for example.
/// `None` for the name of any other row, `Some(None)` if it cannot be read.
fn substituted(name: &str) -> Option<Option<String>> {
    let of = name.strip_prefix("bindings in ")?;
    let name = match of.strip_prefix("alias ") {
        Some(name) => name,
        None => of.split_once(" of ").map_or(of, |(_, name)| name),
    };
    Some(template(name))
}

/// The template that `name` names, in the same way. It may begin with the
/// parameters of the template.
fn template(name: &str) -> Option<String> {
    let head = name.strip_prefix("template ").filter(|rest| rest.starts_with('<'));
    let name = head.map_or(Some(name), |rest| Some(rest[group(rest)?..].trim_start()))?;
    let mut at = 0;
    while let Some(c) = name[at..].chars().next() {
        let rest = &name[at..];
        if rest.starts_with(" for ") {
            break;
        }
        let of_operator = OPERATORS.iter().find(|op| rest.starts_with(**op));
        at += match of_operator.filter(|_| name[..at].ends_with("operator")) {
            Some(op) => op.len(),
            None if matches!(c, '(' | '<' | '[' | '{') => group(rest)?,
            None => c.len_utf8(),
        };
    }
    let (start, open) = path_of(&name[..at])?;
    bare(name[start..open.unwrap_or(at)].trim_start_matches(['*', '&']))
}

/// The path of a function without parameters and without the arguments of any
/// template.
fn bare(name: &str) -> Option<String> {
    let (mut out, mut at) = (String::new(), 0);
    while let Some(c) = name[at..].chars().next() {
        let rest = &name[at..];
        if out.ends_with("operator")
            && let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op))
        {
            out.push_str(op);
            at += op.len();
        } else if let Some(unnamed) = [UNNAMED, BARE_UNNAMED, "{anonymous}"]
            .iter()
            .find(|unnamed| rest.starts_with(**unnamed))
        {
            out.push_str(BARE_UNNAMED);
            at += unnamed.len();
        } else if c == '<' {
            at += group(rest)?;
        } else if c == '(' {
            break;
        } else {
            out.push(c);
            at += c.len_utf8();
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The name of an entity without what [`super::asm::Demangled`] adds to it:
/// which of two constructors it is, for example. The second: it is one of
/// several symbols that nothing else tells apart.
fn one_of(name: &str) -> (&str, bool) {
    let (mut name, mut several) = (name, false);
    loop {
        name = name.strip_suffix("$local").unwrap_or(name);
        let mark = name.strip_suffix('}').and_then(|n| n.rsplit_once('{'));
        let Some((before, mark)) = mark else { break };
        let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'n');
        if let Some((i, n)) = mark.split_once(" of ")
            && number(i)
            && number(n)
        {
            several = true;
        } else if !(mark.starts_with(['C', 'D', 'h', 'v', 'c'])
            && mark.trim_start_matches(char::is_alphabetic).split('_').all(number))
        {
            break;
        }
        name = before;
    }
    (name.split_once(" [clone ").map_or(name, |(name, _)| name), several)
}

/// One changed text of one function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Text {
    pub function: String,
    pub before: String,
    pub after: String,
    /// How often one copy of the function's code uses it.
    pub emitted: u64,
    /// How many such changes verify accepted in the function.
    pub accepted: u64,
    /// Why this function's record cannot be used.
    pub doubt: Option<String>,
}

impl Text {
    pub(crate) fn proven(&self) -> bool {
        self.doubt.is_none() && self.emitted <= self.accepted
    }

    pub(crate) fn why(&self) -> String {
        let doubt = self.doubt.as_ref().map_or(String::new(), |doubt| format!(" ({doubt})"));
        format!(
            "the text \"{}\" became \"{}\" in `{}` {} time(s), and verify accepted {} such \
             change(s) there{doubt}",
            self.before, self.after, self.function, self.emitted, self.accepted
        )
    }
}

/// Where verify's open rows may change more than it accepted.
#[derive(Debug, Default)]
struct Doubts {
    /// By function, in the spelling of [`function`].
    functions: BTreeMap<String, String>,
    /// In every function with one of these paths, or in such a class: the
    /// path without parameters and arguments.
    within: Vec<(String, String)>,
    /// In every function.
    anywhere: Option<String>,
    /// The rows that may have further places.
    further: Vec<String>,
}

impl Doubts {
    fn of(recorded: &Recorded, moved: &Moved) -> Self {
        let mut out = Self::default();
        for row in &recorded.open {
            if out.add(row, moved).is_none() {
                let why = format!("it is not known where verify's open row is: {}", row.name);
                out.anywhere.get_or_insert(why);
            }
        }
        if recorded.more {
            out.anywhere.get_or_insert("verify does not list all of its open rows".to_owned());
        }
        out
    }

    /// `None`: it is not known where `row` is.
    fn add(&mut self, row: &Open, moved: &Moved) -> Option<()> {
        let renamed = |name: &str| {
            let mut unknown = BTreeSet::new();
            Some(moved.rename(name, &mut unknown)).filter(|_| unknown.is_empty())
        };
        // What a unit's name says after `::<` is which part of it is meant.
        let whole = |name: &str| name.split("::<").next().unwrap_or(name).to_owned();
        if !row.name.starts_with("bindings in ") {
            let (of, _) = function(&renamed(&whole(&row.name))?)?;
            let why = format!("verify has an open row there: {}", row.name);
            self.functions.entry(of).or_insert(why);
            return Some(());
        }
        // The template whose arguments are not decided, and every place that
        // uses the outcome.
        let named = substituted(&renamed(&row.name)?)??;
        let why = format!("verify has an open row of it: {}", row.name);
        self.within.push((named, why));
        for site in row.sites.as_ref().filter(|sites| !sites.is_empty())? {
            let site = renamed(&whole(site))?;
            let why = format!("verify has an open row made there: {}", row.name);
            match function(&site) {
                Some((of, _)) if of.contains('(') && !site.starts_with("template <") => {
                    self.functions.entry(of).or_insert(why);
                }
                _ => self.within.push((template(&site)?, why)),
            }
        }
        if row.further {
            self.further.push(row.name.clone());
        }
        Some(())
    }

    fn at(&self, function: &str) -> Option<String> {
        let own = self.functions.get(function);
        let name = bare(function);
        let of = |path: &str| {
            name.as_ref().is_none_or(|name| {
                name.strip_prefix(path).is_some_and(|m| m.is_empty() || m.starts_with("::"))
            })
        };
        let within = || self.within.iter().find(|(path, _)| of(path)).map(|(_, why)| why);
        own.or_else(within).or(self.anywhere.as_ref()).cloned()
    }
}

/// What [`held_against`] finds.
#[derive(Debug, Default)]
pub(super) struct Held {
    pub texts: Vec<Text>,
    /// The open rows that may have further places, which the front end does not
    /// list. No text speaks for them, only that the code is the same.
    pub further: Vec<String>,
}

/// Holds the changed texts of each entity against what verify accepted: `plain`
/// says which entity uses which without optimisation, and `uses` with that of
/// the command, which may have moved or dropped one but adds none.
pub(super) fn held_against(
    uses: &[(String, BTreeMap<Pair, u64>)],
    plain: &[(String, BTreeMap<Pair, u64>)],
    recorded: &Recorded,
    moved: &Moved,
) -> Held {
    type Pairs = BTreeMap<(Digest, Digest), u64>;
    // By function, then by unit in it. Verify may have one unit declared and
    // derived: that is one function, whose texts count once.
    let mut accepted: BTreeMap<String, BTreeMap<String, Pairs>> = BTreeMap::new();
    let (mut own, mut twice) = (BTreeSet::new(), BTreeSet::new());
    for (class, name, texts) in &recorded.units {
        let mut unknown = BTreeSet::new();
        let name = moved.rename(name.split("::<").next().unwrap_or(name), &mut unknown);
        let Some((of, whole)) = function(&name).filter(|_| unknown.is_empty()) else { continue };
        if whole && !own.insert((*class, of.clone())) {
            twice.insert(of.clone());
        }
        let mut own = Pairs::new();
        for pair in texts {
            *own.entry(*pair).or_default() += 1;
        }
        let pairs = accepted.entry(of).or_default().entry(name).or_default();
        for (pair, n) in own {
            let most = pairs.entry(pair).or_default();
            *most = (*most).max(n);
        }
    }
    let mut doubts = Doubts::of(recorded, moved);
    // By function, then by entity in it: of two constructors that are one in
    // the source, the one with more uses counts.
    let mut emitted: BTreeMap<String, BTreeMap<&str, BTreeMap<&Pair, u64>>> = BTreeMap::new();
    // A function with C linkage has no parameters in its symbol. It is the one
    // that verify has under that path, if there is one alone.
    let known: BTreeSet<String> = accepted.keys().chain(doubts.functions.keys()).cloned().collect();
    let linked = |of: String| {
        if of.contains([':', '(']) || known.contains(&of) {
            return of;
        }
        let mut same =
            known.iter().filter(|k| k.strip_prefix(&*of).is_some_and(|k| k.starts_with('(')));
        same.next().filter(|_| same.next().is_none()).cloned().unwrap_or(of)
    };
    for (entity, pairs) in plain {
        let (name, several) = one_of(entity);
        let (of, whole) = function(name).unwrap_or_else(|| {
            doubts.functions.insert(entity.clone(), "not the code of a function".to_owned());
            (entity.clone(), true)
        });
        let of = linked(of);
        if whole && several {
            doubts.functions.insert(of.clone(), "two functions have this name".to_owned());
        }
        let of = emitted.entry(of).or_default().entry(name).or_default();
        for (pair, n) in pairs {
            let most = of.entry(pair).or_default();
            *most = (*most).max(*n);
        }
    }
    for of in twice {
        let why = "verify has two functions of this name";
        doubts.functions.entry(of).or_insert_with(|| why.to_owned());
    }
    let mut out = Vec::new();
    for (function, entities) in emitted {
        let doubt = doubts.at(&function);
        let mut sums: BTreeMap<&Pair, u64> = BTreeMap::new();
        for (pair, n) in entities.values().flatten() {
            *sums.entry(pair).or_default() += n;
        }
        for (pair, emitted) in sums {
            let digests = (text_digest(&value(&pair.0)), text_digest(&value(&pair.1)));
            let units = accepted.get(&function).into_iter().flat_map(BTreeMap::values);
            let accepted = units.filter_map(|pairs| pairs.get(&digests)).sum();
            out.push(Text {
                function: function.clone(),
                before: pair.0.clone(),
                after: pair.1.clone(),
                emitted,
                accepted,
                doubt: doubt.clone(),
            });
        }
    }
    let known: BTreeSet<&Pair> = plain.iter().flat_map(|(_, pairs)| pairs.keys()).collect();
    for (entity, pairs) in uses {
        for (pair, n) in pairs.iter().filter(|(pair, _)| !known.contains(pair)) {
            out.push(Text {
                function: entity.clone(),
                before: pair.0.clone(),
                after: pair.1.clone(),
                emitted: *n,
                accepted: 0,
                doubt: Some("it is not there without optimisation".to_owned()),
            });
        }
    }
    Held { texts: out, further: doubts.further }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_name(name: &str) -> (String, bool) {
        function(one_of(name).0).unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn a_name_of_verify_and_one_of_the_compiler_lead_to_the_same_function() {
        let same = |a: &str, b: &str| assert_eq!(of_name(a).0, of_name(b).0, "{a} / {b}");
        same("(anonymous namespace)::T::TestBody()", "(anonymous namespace)::T::TestBody()");
        same(
            "{anonymous}::T::TestBody()",
            "(anonymous namespace)::T::TestBody()::$_0::operator()(int) const",
        );
        same(
            "n::O::m(const n::L &, unsigned long, const char *, char *const *, int (*)(int), const int (&)[3], bool *, ...) const volatile &&",
            "n::O::m(n::L const&, unsigned long, char const*, char* const*, int (*)(int), int const (&) [3], bool*, ...) const volatile &&",
        );
        same(
            "n::O::mk(int n::O::*, void (n::O::*)(), std::nullptr_t)",
            "n::O::mk(int n::O::*, void (n::O::*)(), decltype(nullptr))",
        );
        same(
            "n::O::tm<int *, -3, unsigned int, const char *>(int *&&, unsigned int, const char *)",
            "long n::O::tm<int*, -3, unsigned int, char const*>(int*&&, unsigned int, char const*)",
        );
        same("n::O::operator bool() const", "n::O::operator bool() const");
        same("n::O::operator<(int)", "n::O::operator<(int)");
        same("n::operator<<<int *>(int *)", "n::S& n::operator<< <int*>(int*)");
        same("n::A<n::B>::operator->() const", "n::A<n::B>::operator->() const");
        same("n::O::O()", "n::O::O(){C2}");
        same("n::f()::{lambda(int)#1}::operator()(int) const [clone .cold]", "n::f()");
        assert_ne!(of_name("n::f(char *)").0, of_name("n::f(char const*)").0);
        assert_ne!(of_name("n::f(int)").0, of_name("n::f(long)").0);
        assert_eq!(of_name("n::f(int)::x"), ("n::f(int)".into(), false));
        assert_eq!(one_of("n::f(int){1 of 2}"), ("n::f(int)", true));
        assert_eq!(function("guard variable for n::f()::x"), None);
    }

    #[test]
    fn a_substitution_s_row_names_its_template() {
        let of = |name: &str| substituted(name).unwrap();
        let switch =
            "g::S<type-parameter-0-0, decltype((void)(std::declval<n::O &>() << C<const T &>()))>";
        let row =
            format!("bindings in the match of {switch} for <n::(anonymous enum for E), void>");
        assert_eq!(of(&row).as_deref(), Some("g::S"));
        let print = "template <class, class> decltype((void)(*os << ::g::printable(value))) g::P::Print(const type-parameter-0-0 &, std::basic_ostream<char> *)";
        let row = format!("bindings in deduction of {print}<n::L, void>");
        assert_eq!(of(&row).as_deref(), Some("g::P::Print"));
        let shift = "template <class, class> typename enable_if<!std::is_reference_v<O> && std::is_base_of_v<n::O, O>, type-parameter-0-0 &&>::type n::operator<<(type-parameter-0-0 &&, const type-parameter-0-1 &)";
        let row = format!("bindings in deduction of {shift}<const n::D &, char[6]>");
        assert_eq!(of(&row).as_deref(), Some("n::operator<<"));
        assert_eq!(
            of("bindings in alias std::enable_if_t<false, n::D &&>").as_deref(),
            Some("std::enable_if_t")
        );
        assert_eq!(of("bindings in deduction of g::f<(a << b>(int)"), None);
        assert_eq!(
            of("bindings in deduction of template <class> int (anonymous namespace)::f(int)<int>")
                .as_deref(),
            Some("(anonymousnamespace)::f")
        );
        assert_eq!(substituted("n::f(int)"), None);
        assert_eq!(
            bare(&of_name("n::operator<< <int*>(int*)").0).as_deref(),
            Some("n::operator<<")
        );
        assert_eq!(
            bare(&of_name("(anonymous namespace)::A<int>::f<3>(int)").0).as_deref(),
            Some("(anonymousnamespace)::A::f")
        );
        assert_eq!(group("((N > 3) && a->b, x >= 2)"), Some(25));
        assert_eq!(group("<a<b>>"), Some(6));
        assert_eq!(group("<(a]>"), None);
        assert_eq!(group("(a << b"), None);
    }

    #[test]
    fn an_open_substitution_puts_its_template_and_every_place_in_doubt() {
        let map = Moved::new("old", "neu", std::iter::empty());
        let row = "bindings in the match of g::S<T, decltype(o << 1)> for <int, void>";
        let of = |sites: Option<&[&str]>| {
            let sites = sites.map(|sites| sites.iter().map(|s| (*s).to_owned()).collect());
            let open = vec![Open { name: row.to_owned(), sites, further: true }];
            Doubts::of(&Recorded { open, ..Recorded::default() }, &map)
        };
        let doubts = of(Some(&[
            "f()",
            "n::C<int>",
            "g::P::put<int>(const int &, long)::<definition>",
            "template <class T> int h(T)",
        ]));
        for (function, doubtful) in [
            ("f()", true),
            ("k()", false),
            ("f(int)", false),
            ("g::S<int,void>::print(int const&)", true),
            ("g::Switch<int>::print(int const&)", false),
            ("n::C<long>::m()", true),
            ("g::P::put<int>(int const&,long)", true),
            ("g::P::put<long>(long const&,long)", false),
            ("h<int>(int)", true),
        ] {
            let found = doubts.at(&of_name(function).0);
            assert_eq!(found.is_some(), doubtful, "{function}: {found:?}");
        }
        assert_eq!(doubts.further, [row]);
        // No place, or not all of them.
        for doubts in [of(None), of(Some(&[]))] {
            assert!(doubts.at("k()").is_some_and(|why| why.contains(row)));
        }
    }

    #[test]
    fn the_value_of_a_text_of_the_assembler() {
        assert_eq!(value(r#"a\"\\\001\3032\n"#), b"a\"\\\x01\xc32\n");
    }
}
