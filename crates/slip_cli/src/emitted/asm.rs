//! What an assembly text emits: per entity its sections, lines and strings
//! (`spec/landed/migrate/WP-713.md` §3).
//!
//! Two texts of one compiler with one set of flags are compared, so only
//! the form of the text has to be understood, not what it says. A
//! directive this module does not know is a line like any other: it can
//! cause a refusal and cannot hide a difference.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Directives that say something about a symbol: compared as a multiset.
const ATTRIBUTES: [&str; 11] = [
    ".globl",
    // g++ writes it so on AArch64.
    ".global",
    ".weak",
    ".local",
    ".hidden",
    ".protected",
    ".internal",
    ".type",
    ".comm",
    ".lcomm",
    ".addrsig_sym",
];
/// Directives that are left out: they say where the source text is, or what
/// the compared contents say too. The list is closed
/// (`spec/landed/migrate/WP-713.md` §3).
pub(super) const LEFT_OUT: [&str; 5] = [".file", ".ident", ".size", ".addrsig", ".loc"];
const ALIGNMENT: [&str; 3] = [".p2align", ".align", ".balign"];

/// Marks around the text of a string constant. A program can write them into
/// an assembly text itself: [`marked`].
const OPEN: char = '\u{1}';
const CLOSE: char = '\u{2}';
/// What no line for a report shows.
pub(super) const MARKS: [char; 2] = [OPEN, CLOSE];

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn label_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$')
}

fn symbol_char(c: char) -> bool {
    word(c) || matches!(c, '.' | '$')
}

/// The length of the label that the compiler made and `s` begins with.
/// Such a label is compared by what it stands for, never by its own name.
fn made(s: &str) -> Option<usize> {
    if let Some(rest) = s.strip_prefix(".L") {
        let n = rest.bytes().take_while(|b| label_byte(*b)).count();
        return (n > 0).then_some(n + 2);
    }
    let rest = s.strip_prefix("__cxx_global_")?;
    let mut end = s.len() - rest.len() + rest.find(|c| !word(c)).unwrap_or(rest.len());
    if end == s.len() - rest.len() {
        return None;
    }
    while let Some(number) = s[end..].strip_prefix('.') {
        let n = number.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            break;
        }
        end += n + 1;
    }
    Some(end)
}

pub(super) fn is_made(s: &str) -> bool {
    made(s) == Some(s.len())
}

/// The names in a line that is no string constant, each a whole word. `$` in
/// front of one is of the instruction.
fn names(s: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let at = from + s[from..].find(|c| symbol_char(c) && c != '$')?;
            let n = s[at..].find(|c| !symbol_char(c)).unwrap_or(s.len() - at);
            from = at + n;
            if s[at..from].contains("_Z") {
                return Some((at, &s[at..from]));
            }
        }
    })
}

/// The names in `text` that hold a symbol, apart from the labels of the
/// compiler.
pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines().map(|line| uncommented(line).trim());
    let read = lines.filter(|line| {
        !line.starts_with('#') && !is_string(line) && !LEFT_OUT.contains(&directive(line))
    });
    read.flat_map(names).map(|(_, name)| name).filter(|name| made(name).is_none())
}

/// Where in the made name `word` a symbol stands of which `known` says yes:
/// `.text._Zf`, or `.rodata._Zf.str1.1`, with what the compiler puts behind
/// it.
pub(super) fn inside(word: &str, known: impl Fn(&str) -> bool) -> Option<(usize, usize)> {
    let at = word.find("_Z")?;
    let mut end = word.len();
    loop {
        if known(&word[at..end]) {
            return Some((at, end));
        }
        end = at + word[at..end].rfind(['.', '$'])?;
    }
}

/// The symbols that `text` defines and does not show to other files, by a label
/// or as a second name of another. One without a value of its own has only
/// `.local` and `.comm`. What a directive shows it shows wherever it stands.
pub(super) fn locals(text: &str) -> BTreeSet<&str> {
    const SHOWN: [&str; 5] = [".globl", ".global", ".weak", ".symver", ".weakref"];
    let (mut defined, mut shown) = (BTreeSet::new(), BTreeSet::new());
    let (mut local, mut common) = (BTreeSet::new(), BTreeSet::new());
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(label) = line.strip_suffix(':') {
            defined.insert(label);
            continue;
        }
        let name = directive(line);
        // Inline assembly can put several statements into one line.
        if SHOWN.contains(&name) || line.contains(';') && SHOWN.iter().any(|s| line.contains(s)) {
            shown.extend(words(line));
        } else if name == ".comm" {
            common.extend(words(line));
        } else if matches!(name, ".local" | ".lcomm") {
            local.extend(words(line));
        } else if let Some((name, _)) = second_name(line.trim()).filter(|(_, v)| is_symbol(v)) {
            defined.insert(name);
        }
    }
    let own = defined.difference(&common).copied().chain(local);
    own.filter(|name| !shown.contains(name)).collect()
}

/// A symbol of a text as the image writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Name {
    Kept(String),
    /// Another name than the source has.
    Changed(String),
    /// A local symbol that has no place by its name: compared by what it
    /// points to, like a label of the compiler.
    Local,
}

pub(super) type Names = HashMap<String, Name>;

/// A symbol compared by what it points to, where its name is written.
const LOCAL: &str = "(local)";

#[derive(Debug)]
struct Block<'a> {
    /// What stands behind `.section`, or `.text` and the like as a whole.
    section: &'a str,
    /// `None`: lines before any label of their section.
    label: Option<&'a str>,
    /// An `asm` statement of the program defines the label.
    given: bool,
    lines: Vec<String>,
}

fn directive(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

/// Whether the value of a `.set` is one symbol, and no sum or place.
fn is_symbol(value: &str) -> bool {
    value != "."
        && value.chars().all(symbol_char)
        && !value.starts_with(|c: char| c.is_ascii_digit())
}

/// `<name> , <value>` of `.set`.
fn second_name(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(".set")?;
    let name = rest.trim_start();
    if name.len() == rest.len() {
        return None;
    }
    let n = name.find(|c| !symbol_char(c)).filter(|n| *n > 0)?;
    let value = name[n..].trim_start().strip_prefix(',')?.trim_start();
    (!value.is_empty()).then_some((&name[..n], value))
}

/// The value of a string directive and whether a zero follows it.
fn string(line: &str) -> Option<(&str, bool)> {
    let (name, rest) = line.split_once(char::is_whitespace)?;
    let ends = match name {
        ".ascii" => false,
        ".string" | ".asciz" => true,
        _ => return None,
    };
    Some((rest.trim_start().strip_prefix('"')?.strip_suffix('"')?, ends))
}

fn is_string(line: &str) -> bool {
    line.starts_with(".string") || line.starts_with(".ascii")
}

/// The lines with the pieces of one string constant as one.
fn joined(lines: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut open: Option<String> = None;
    for line in lines {
        if let Some((piece, ends)) = string(&line) {
            let value = open.get_or_insert_default();
            value.push_str(piece);
            if ends {
                out.push(format!(".string \"{value}\""));
                open = None;
            }
            continue;
        }
        if let Some(value) = open.take() {
            out.push(format!(".ascii \"{value}\""));
        }
        out.push(line);
    }
    if let Some(value) = open {
        out.push(format!(".ascii \"{value}\""));
    }
    out
}

fn is_code(section: &str) -> bool {
    section.trim_start_matches('"').starts_with(".text")
}

/// The name of a section and its flags with all that follows them, of what
/// stands behind `.section`.
fn named_section(section: &str) -> (&str, Option<&str>) {
    let (name, rest) = match section.split_once(',') {
        Some((name, rest)) => (name, Some(rest.trim_start()).filter(|r| r.starts_with('"'))),
        None => (section, None),
    };
    (name.trim().trim_matches('"'), rest)
}

/// Whether there may be other sections of the same name: those of a group,
/// and those that are kept or ordered by another. A compiler writes them in
/// full each time.
fn one_of_several(flags: &str) -> bool {
    let mut words = flags.split(',').map(str::trim);
    words.next().is_some_and(|f| f.contains(['G', '?', 'R', 'o'])) || words.any(|w| w == "unique")
}

/// The name of the group that a section is of: with `G` in its flags it stands
/// before `comdat`, the last word.
fn group(section: &str) -> Option<&str> {
    let flags = named_section(section).1?.strip_prefix('"')?;
    let (flags, rest) = flags.split_once('"')?;
    let mut last = rest.rsplit(',').map(str::trim);
    (flags.contains('G') && last.next() == Some("comdat")).then(|| last.next())?
}

fn is_start_up(section: &str) -> bool {
    ["init_array", "fini_array", "preinit_array", ".ctors", ".dtors"]
        .iter()
        .any(|s| section.contains(s))
}

/// Whether a compiler puts what it likes into the section `name`, so that no
/// program can rely on the order in it. The list is closed: any other name is
/// one that the program gave, and it may read such a section from its start.
fn is_of_compiler(name: &str) -> bool {
    const ALONE: [&str; 17] = [
        ".text",
        ".text.hot",
        ".text.unlikely",
        ".text.startup",
        ".text.exit",
        ".data",
        ".data.rel",
        ".data.rel.local",
        ".data.rel.ro",
        ".data.rel.ro.local",
        ".bss",
        ".tdata",
        ".tbss",
        ".rodata",
        ".gcc_except_table",
        ".eh_frame",
        ".comment",
    ];
    // `.rodata.str1.8` and `.rodata.cst16`, but not `.rodata.strings`.
    let pool = [".rodata.str", ".rodata.cst"].iter().find_map(|p| name.strip_prefix(p));
    ALONE.contains(&name.strip_suffix('.').unwrap_or(name))
        || pool.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        || name.starts_with(".debug_")
}

fn single_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

/// Whether `line` says where the `asm` statement behind it is written, as g++ has it
/// for `AArch64`: `// 8 "m.cpp" 1`. For x86-64 the line begins with `#`.
fn is_line_mark(line: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let parts = line.trim().strip_prefix("// ").and_then(|rest| rest.split_once(" \""));
    let parts = parts.and_then(|(at, rest)| Some((at, rest.rsplit_once("\" ")?.1)));
    parts.is_some_and(|(at, flag)| number(at) && number(flag))
}

/// The text without a comment at its end. A string constant is left alone.
fn uncommented(line: &str) -> &str {
    if is_line_mark(line) {
        return "";
    }
    if line.contains(".string") || line.contains(".asci") {
        return line;
    }
    let comment = line
        .match_indices("# ")
        .map(|(at, _)| at)
        .find(|&at| line[..at].ends_with(char::is_whitespace));
    comment.map_or(line, |at| line[..at].trim_end())
}

struct Reader<'a> {
    blocks: Vec<Block<'a>>,
    attributes: BTreeMap<String, u64>,
    current: Option<usize>,
    /// The last block of each section.
    last_of: HashMap<&'a str, usize>,
    /// Each section as it was first written with its flags, by its name.
    in_full: HashMap<&'a str, &'a str>,
    section: &'a str,
    before: &'a str,
    stack: Vec<&'a str>,
    padding: Vec<&'a str>,
    /// The lines are the text of an `asm` statement ([`region`]).
    given: bool,
}

/// Whether `line` begins the text of an `asm` statement or ends it. Clang
/// writes no such mark around an `asm` at the scope of the file, and the
/// comments of `AArch64` begin with `//`.
fn region(line: &str) -> Option<bool> {
    match line {
        "#APP" | "//APP" => Some(true),
        "#NO_APP" | "//NO_APP" => Some(false),
        _ => None,
    }
}

impl<'a> Reader<'a> {
    fn open(&mut self, section: &'a str, label: Option<&'a str>, lines: Vec<String>) {
        self.last_of.insert(section, self.blocks.len());
        self.current = Some(self.blocks.len());
        self.blocks.push(Block { section, label, given: self.given, lines });
    }

    /// Alignment before a line inside a block: padding in code, else data.
    fn push(&mut self, line: String) {
        let at = self.current.expect("a line has a block");
        let padding = std::mem::take(&mut self.padding);
        if !is_code(self.section) {
            self.blocks[at].lines.extend(padding.into_iter().map(str::to_owned));
        }
        self.blocks[at].lines.push(line);
    }

    fn label(&mut self, label: &'a str) {
        let here = self.current.filter(|&i| self.blocks[i].section == self.section);
        // A numbered label of inline assembly.
        if here.is_some() && label.bytes().all(|b| b.is_ascii_digit()) {
            self.push(format!("{label}:"));
            return;
        }
        // In code and in an exception table a label is a place; elsewhere
        // (constants, jump tables) it begins something of its own.
        let places = self.section.contains(".text") || self.section.contains(".gcc_except_table");
        let begins = !places
            || label.starts_with(".LC")
            || label.starts_with("__")
            || !is_made(label)
            || here.is_none_or(|i| self.blocks[i].label.is_none());
        if begins {
            let padding = std::mem::take(&mut self.padding);
            let lines = padding.into_iter().map(str::to_owned).collect();
            self.open(self.section, Some(label), lines);
        } else {
            self.push(format!("{label}:"));
        }
    }

    /// The section that `written` names. g++ gives its flags only the first
    /// time and the name alone when it comes back, as the assembler takes
    /// it. Which of the two an entity gets depends on what stands before it.
    fn named(&mut self, written: &'a str) -> &'a str {
        match named_section(written) {
            (name, Some(flags)) if !one_of_several(flags) => {
                self.in_full.entry(name).or_insert(written);
                written
            }
            (name, None) if !written.contains(',') => {
                self.in_full.get(name).copied().unwrap_or(written)
            }
            _ => written,
        }
    }

    fn enter(&mut self, line: &'a str, directive: &str) {
        if directive == ".pushsection" {
            self.stack.push(self.section);
        }
        if line.contains("note.GNU-stack") {
            *self.attributes.entry(single_spaces(&line.replace('"', " "))).or_default() += 1;
        }
        let next = match directive {
            ".popsection" => self.stack.pop().unwrap_or(line),
            ".previous" => self.before,
            ".section" | ".pushsection" => self.named(line[directive.len()..].trim_start()),
            _ => line,
        };
        self.before = std::mem::replace(&mut self.section, next);
        self.padding.clear();
        if is_start_up(next) {
            self.open(next, Some(".init_array"), Vec::new());
        } else {
            self.current = self.last_of.get(next).copied();
        }
    }

    fn line(&mut self, line: &'a str) {
        let line = uncommented(line);
        let text = line.trim();
        if let Some(given) = region(text) {
            self.given = given;
        }
        if text.is_empty() || text.starts_with('#') {
            return;
        }
        if let Some(label) = line.strip_suffix(':')
            && !label.is_empty()
            && !label.contains(|c: char| c.is_whitespace() || c == ':')
        {
            self.label(label);
            return;
        }
        let directive = directive(text);
        if matches!(
            directive,
            ".section" | ".text" | ".data" | ".bss" | ".pushsection" | ".popsection" | ".previous"
        ) {
            self.enter(text, directive);
        } else if let Some((name, value)) =
            second_name(text).filter(|(name, value)| is_made(name) || is_symbol(value))
        {
            // A second name for a function or a constant, compared by what it
            // names, or a label for a place in one or in this section (g++ on
            // AArch64: `.set .LANCHOR0, . + 0`). Any other value is a line where
            // it stands.
            self.blocks.push(Block {
                section: if value.starts_with(". ") { self.section } else { "" },
                label: Some(name),
                given: self.given,
                lines: vec![format!("= {value}")],
            });
        } else if ATTRIBUTES.contains(&directive) {
            *self.attributes.entry(text.to_owned()).or_default() += 1;
        } else if ALIGNMENT.contains(&directive) {
            self.padding.push(text);
        } else if !LEFT_OUT.contains(&directive) {
            if self.current.is_none() {
                self.open(self.section, None, Vec::new());
            }
            self.push(text.to_owned());
        }
    }
}

/// The place of the text of a string constant, by the text as the compiler wrote
/// it. How an entity is written here, and which of its definitions comes first,
/// depends on the names of the other side; this does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Spot {
    /// The definition that uses the constant: a block that is an entity, or a
    /// local symbol that stands among the lines of another one.
    block: usize,
    line: usize,
    ordinal: usize,
}

/// A [`Spot`] with the name of its definition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    /// The label that the text gives to the definition that uses the constant,
    /// or `(no label)` with the section.
    pub entity: String,
    /// Which of the definitions with this label it is, in the order of the text.
    pub part: usize,
    /// Which of its lines, without those that are left out.
    pub line: usize,
    /// Which of all string constants that this line stands for, also of those
    /// that did not change.
    pub ordinal: usize,
}

/// One definition of an entity: its section and its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Part {
    /// The symbol that the text gives it; `None` for what has no name.
    pub symbol: Option<String>,
    pub section: String,
    pub lines: Vec<String>,
    /// What the lines show by its contents only and can be written to, or is
    /// a local symbol: by its own label, in the order of use.
    pub locals: Vec<String>,
    /// The texts of string constants in the lines, in their order, each with the
    /// number of its line here.
    pub texts: Vec<(usize, Spot)>,
    /// The names of types whose objects the lines show by their contents, in
    /// the order of use. The lines have for each only that it is one.
    pub type_names: Vec<String>,
}

impl Part {
    /// The spot of the text number `at` of a line.
    pub(super) fn spot(&self, line: usize, at: usize) -> Spot {
        let first = self.texts.partition_point(|(of, _)| *of < line);
        self.texts[first + at].1
    }
}

/// What a text emits, by entity, with every name as `Names` gives it.
#[derive(Debug, Default)]
pub(super) struct Emitted {
    pub entities: BTreeMap<String, Vec<Part>>,
    pub attributes: BTreeMap<String, u64>,
    /// In the order the entries run in.
    pub start_up: Vec<Part>,
    /// What stands in each section with a name that the program gave, in the
    /// order of the text. A linker puts sections of one name together, also
    /// where each is of a group of its own.
    pub order: BTreeMap<String, Part>,
    /// Entities whose name or body has a name that `Names` changed.
    pub moved: BTreeSet<String>,
    /// The names of types that a program can read, by entity. Their contents
    /// are not among the lines.
    pub type_names: BTreeMap<String, String>,
    /// Labels of the compiler that nothing in the text defines.
    pub lost: BTreeSet<String>,
    /// The name and the number of each block that a [`Spot`] names.
    spots: BTreeMap<usize, (String, usize)>,
}

impl Emitted {
    pub(super) fn place(&self, Spot { block, line, ordinal }: Spot) -> Place {
        let (entity, part) = self.spots[&block].clone();
        Place { entity, part, line, ordinal }
    }

    /// The symbols that only name a group of sections with a definition of the
    /// text in it, as `C5` does for the variants of a constructor. What such a
    /// symbol stands for is what the group holds. The section of a table that is
    /// written where it is used is of a group too.
    pub(super) fn groups(&self) -> BTreeSet<&str> {
        let sections = self.entities.values().flatten().map(|part| part.section.as_str());
        let mut groups: BTreeSet<&str> = sections.filter_map(group).collect();
        if !groups.is_empty() {
            for line in self.entities.values().flatten().flat_map(|part| &part.lines) {
                for (at, name) in names(line) {
                    if !line[at + name.len()..].starts_with(",comdat") {
                        groups.remove(name);
                    }
                }
            }
        }
        groups
    }

    /// Adds to each of `symbols` the entities whose lines hold it.
    pub(super) fn add_users<'a>(&'a self, symbols: &mut BTreeMap<&str, BTreeSet<&'a str>>) {
        for (entity, parts) in &self.entities {
            for line in parts.iter().flat_map(|part| &part.lines) {
                for (_, name) in names(line) {
                    if let Some(users) = symbols.get_mut(name) {
                        users.insert(entity);
                    }
                }
            }
        }
    }
}

struct Writer<'t> {
    blocks: Vec<Block<'t>>,
    /// The block of a label of the compiler that begins one.
    own: HashMap<String, usize>,
    /// The place of a label inside a block.
    inside: HashMap<String, (usize, usize)>,
    names: &'t Names,
    changed: bool,
    lost: BTreeSet<String>,
    /// The blocks written where their label is used.
    used: HashSet<usize>,
    /// [`Part::locals`] of what is written.
    locals: Vec<String>,
    /// The spot of the next text of a constant.
    next: Spot,
    /// The spots of the texts in the line that is written.
    spots: Vec<Spot>,
    /// [`Part::type_names`] of what is written.
    type_names: Vec<String>,
    /// [`super::Sides::given_objects`].
    given_objects: bool,
}

/// The places met while one entity is written, and the blocks open in it.
struct Places {
    numbers: HashMap<String, usize>,
    open: Vec<usize>,
}

impl Writer<'_> {
    fn name(&mut self, s: &str) -> String {
        self.named(s, None)
    }

    /// `s` with its symbols as `names` gives them. A local one is written
    /// as what it points to, inside an entity (`places`).
    fn named(&mut self, s: &str, mut places: Option<&mut Places>) -> String {
        let known = self.names;
        let (mut out, mut done) = (String::with_capacity(s.len()), 0);
        for (from, word) in names(s) {
            let whole = (from, from + word.len());
            let (at, end) = if known.contains_key(word) || word.starts_with("_Z") {
                whole
            } else {
                inside(word, |s| known.contains_key(s)).map_or(whole, |(a, b)| (from + a, from + b))
            };
            let symbol = &s[at..end];
            out.push_str(&s[done..at]);
            match (known.get(symbol), &mut places) {
                (Some(Name::Kept(name)), _) => out.push_str(name),
                (Some(Name::Changed(name)), _) => {
                    self.changed = true;
                    out.push_str(name);
                }
                (Some(Name::Local), Some(places)) => out.push_str(&self.label(symbol, places)),
                (Some(Name::Local), None) => out.push_str(LOCAL),
                (None, _) => out.push_str(symbol),
            }
            done = end;
        }
        out + &s[done..]
    }

    fn section(&mut self, s: &str) -> String {
        pooled(self.name(&single_spaces(s)))
    }

    /// The lines of a string constant without a name of its own. Its
    /// alignment depends on its length, so it is left out.
    fn text(&self, block: usize) -> Option<Vec<String>> {
        let b = &self.blocks[block];
        let rest = || b.lines.iter().filter(|l| !ALIGNMENT.iter().any(|a| l.starts_with(a)));
        let constant =
            b.label.is_some_and(is_made) && rest().next().is_some() && rest().all(|l| is_string(l));
        constant.then(|| rest().cloned().collect())
    }

    fn contents(&self, block: usize) -> Vec<String> {
        self.text(block).unwrap_or_else(|| self.blocks[block].lines.clone())
    }

    /// Whether `line` says that such a constant is an object. Two uses of
    /// one text share the constant, so the count follows the texts.
    fn types_text(&self, line: &str) -> bool {
        let label = line.strip_prefix(".type").and_then(|l| l.strip_suffix(",@object"));
        let block = label.and_then(|l| self.own.get(l.trim()));
        block.is_some_and(|&block| self.text(block).is_some())
    }

    /// Whether what `block` defines is another thing than a second one with
    /// the same contents: one can be written to, or has a name.
    fn has_identity(&self, block: usize) -> bool {
        let Block { section, label, lines, .. } = &self.blocks[block];
        label.is_some_and(|l| self.names.get(l) == Some(&Name::Local))
            // It is in no section, and `section` is the one around it. What both
            // compilers write so has a name; the assembler asks for none.
            || lines.first().is_some_and(|l| l.starts_with(".comm") || l.starts_with(".lcomm"))
            || can_be_written(section)
    }

    /// The names of what stands behind the place that block `i` names, as
    /// far as the next such place in the section.
    fn behind(&mut self, i: usize, places: &mut Places) -> String {
        let section = self.blocks[i].section;
        let mut out = String::new();
        for next in i + 1..self.blocks.len() {
            let block = &self.blocks[next];
            if block.section != section {
                continue;
            }
            if is_place(block) {
                break;
            }
            out.push_str(" ; ");
            match block.label {
                Some(l) if self.own.contains_key(l) => out.push_str(&self.label(l, places)),
                Some(l) => out.push_str(&self.name(l)),
                None => {}
            }
        }
        out
    }

    fn label(&mut self, label: &str, places: &mut Places) -> String {
        if let Some(&block) = self.own.get(label) {
            if self.has_identity(block) {
                self.locals.push(label.to_owned());
            }
            if is_place(&self.blocks[block]) {
                let n = places.numbers.len();
                if let Some(n) = places.numbers.get(label) {
                    return format!(".L{n}");
                }
                places.numbers.insert(label.to_owned(), n);
                self.used.insert(block);
                let line = self.blocks[block].lines[0].clone();
                return format!("<.L{n} {line}{}>", self.behind(block, places));
            }
            if let Some(at) = places.open.iter().position(|&b| b == block) {
                return format!("<the one {} up>", places.open.len() - at);
            }
            // A local function is written once, so that functions that call
            // each other do not grow with each call.
            let mut text = "<".to_owned();
            let mut around = None;
            if self.names.get(label) == Some(&Name::Local) {
                if let Some(n) = places.numbers.get(label) {
                    return format!(".L{n}");
                }
                let n = places.numbers.len();
                places.numbers.insert(label.to_owned(), n);
                text = format!("<.L{n} ");
                // With other names of the image it is an entity.
                let own = Spot { block, line: 0, ordinal: 0 };
                around = Some(std::mem::replace(&mut self.next, own));
            }
            places.open.push(block);
            self.used.insert(block);
            text.push_str(&self.section(self.blocks[block].section));
            let mut lines = self.contents(block);
            // What has its name from the program can be called like the name of a
            // type, and its text is then the program's.
            if !self.given_objects
                && !self.blocks[block].given
                && let Some((name, line)) = type_name(label, &lines)
            {
                self.type_names.push(name.to_owned());
                lines = vec![line.to_owned()];
            }
            for (k, line) in lines.iter().enumerate() {
                if self.next.block == block {
                    (self.next.line, self.next.ordinal) = (k, 0);
                }
                text.push_str(" ; ");
                text.push_str(&self.line(line, places));
            }
            if let Some(around) = around {
                self.next = around;
            }
            places.open.pop();
            text.push('>');
            return text;
        }
        match self.inside.get(label) {
            None => {
                self.lost.insert(label.to_owned());
            }
            Some(&(block, line)) if !places.open.contains(&block) => {
                let owner = self.blocks[block].label.unwrap_or("(no label)");
                let owner = self.name(owner);
                return format!("<line {line} of {owner}>");
            }
            Some(_) => {}
        }
        let next = places.numbers.len();
        format!(".L{}", places.numbers.entry(label.to_owned()).or_insert(next))
    }

    fn line(&mut self, line: &str, places: &mut Places) -> String {
        if is_string(line) {
            self.spots.push(self.next);
            self.next.ordinal += 1;
            return format!("{OPEN}{line}{CLOSE}");
        }
        let (mut out, mut done, mut at) = (String::with_capacity(line.len()), 0, 0);
        while let Some(i) = line[at..].find(['.', '_']).map(|i| i + at) {
            let Some(n) = made(&line[i..]) else {
                at = i + 1;
                continue;
            };
            out.push_str(&self.named(&line[done..i], Some(places)));
            out.push_str(&self.label(&line[i..i + n], places));
            at = i + n;
            done = at;
        }
        out + &self.named(&line[done..], Some(places))
    }

    /// Writes `lines`, those of block `i`, with [`Part::texts`].
    fn lines(
        &mut self,
        i: usize,
        lines: &[String],
        places: &mut Places,
    ) -> (Vec<String>, Vec<(usize, Spot)>) {
        let (mut out, mut texts) = (Vec::with_capacity(lines.len()), Vec::new());
        for (k, line) in lines.iter().enumerate() {
            self.next = Spot { block: i, line: k, ordinal: 0 };
            out.push(self.line(line, places));
            texts.extend(self.spots.drain(..).map(|spot| (k, spot)));
        }
        (out, texts)
    }

    /// The name and the number of each block that `parts` have a spot of.
    fn named_spots<'p>(
        &self,
        parts: impl Iterator<Item = &'p Part>,
    ) -> BTreeMap<usize, (String, usize)> {
        let used: BTreeSet<usize> =
            parts.flat_map(|part| &part.texts).map(|(_, spot)| spot.block).collect();
        let mut out = BTreeMap::new();
        if used.is_empty() {
            return out;
        }
        let mut met: HashMap<Cow<'_, str>, usize> = HashMap::new();
        for (i, Block { section, label, .. }) in self.blocks.iter().enumerate() {
            let name = || Cow::Owned(format!("(no label) {}", single_spaces(section)));
            let name = label.map_or_else(name, Cow::Borrowed);
            // Two blocks with one name have two numbers.
            let number = met.entry(name.clone()).or_default();
            if used.contains(&i) {
                out.insert(i, (name.into_owned(), *number));
            }
            *number += 1;
        }
        out
    }

    /// Writes the entity that block `i` defines.
    fn entity(&mut self, i: usize, out: &mut Emitted) {
        self.changed = false;
        self.locals.clear();
        self.type_names.clear();
        let label = self.blocks[i].label;
        let section = self.section(self.blocks[i].section);
        let mut places = Places { numbers: HashMap::new(), open: vec![i] };
        let mut lines = self.contents(i);
        if label == Some(".init_array") {
            let (lines, texts) = self.lines(i, &lines, &mut places);
            let locals = std::mem::take(&mut self.locals);
            let type_names = std::mem::take(&mut self.type_names);
            out.start_up.push(Part { symbol: None, section, lines, locals, texts, type_names });
            return;
        }
        let key = match label {
            None => format!("(no label) {section}"),
            Some(l) if self.names.get(l) == Some(&Name::Local) => LOCAL.to_owned(),
            Some(l) if is_made(l) => "(made by the compiler)".to_owned(),
            Some(l) => self.name(l),
        };
        if let Some((text, line)) = label.and_then(|l| type_name(l, &lines)) {
            out.type_names.insert(key.clone(), text.to_owned());
            lines = vec![line.to_owned()];
        }
        let (lines, texts) = self.lines(i, &lines, &mut places);
        if self.changed {
            out.moved.insert(key.clone());
        }
        let locals = std::mem::take(&mut self.locals);
        let type_names = std::mem::take(&mut self.type_names);
        // A label of the compiler says nothing of what it stands for.
        let symbol = label.filter(|l| !is_made(l)).map(str::to_owned);
        let part = Part { symbol, section, lines, locals, texts, type_names };
        out.entities.entry(key).or_default().push(part);
    }

    /// See [`Emitted::order`]. An entity stands there by its name, and one
    /// that is compared by what it points to by that.
    fn order(&mut self) -> BTreeMap<String, Part> {
        let mut out: BTreeMap<String, Part> = BTreeMap::new();
        for i in 0..self.blocks.len() {
            let block = &self.blocks[i];
            let (name, _) = named_section(block.section);
            if name.is_empty() || is_of_compiler(name) || is_start_up(name) || is_place(block) {
                continue;
            }
            let (name, label) = (name.to_owned(), block.label);
            self.next = Spot { block: i, line: 0, ordinal: 0 };
            let line = match label {
                None => "(no label)".to_owned(),
                // A constant of the code stands where the code uses it.
                Some(l) if l.starts_with(".LC") => continue,
                Some(l) if self.own.contains_key(l) => {
                    self.label(l, &mut Places { numbers: HashMap::new(), open: Vec::new() })
                }
                Some(l) => self.name(l),
            };
            let section = self.name(&name);
            let locals = std::mem::take(&mut self.locals);
            let type_names = std::mem::take(&mut self.type_names);
            let part = out.entry(section.clone()).or_insert_with(|| Part {
                symbol: None,
                section,
                lines: Vec::new(),
                locals: Vec::new(),
                texts: Vec::new(),
                type_names: Vec::new(),
            });
            let at = part.lines.len();
            part.texts.extend(self.spots.drain(..).map(|spot| (at, spot)));
            part.lines.push(line);
            part.locals.extend(locals);
            part.type_names.extend(type_names);
        }
        out.retain(|_, part| part.lines.len() > 1);
        out
    }

    /// An attribute, where a label of the compiler is only that.
    fn attribute(&mut self, line: &str) -> String {
        let (mut out, mut done, mut at) = (String::new(), 0, 0);
        while let Some(i) = line[at..].find(['.', '_']).map(|i| i + at) {
            let Some(n) = made(&line[i..]) else {
                at = i + 1;
                continue;
            };
            out.push_str(&line[done..i]);
            out.push_str(".L");
            at = i + n;
            done = at;
        }
        out.push_str(&line[done..]);
        self.name(&out)
    }
}

/// The text of the name of a type, which `label` and `lines` define, and what
/// to compare for it: the text says the same as the symbol. A `*` before it,
/// for a type of one file only, is no part of the name. Its alignment depends
/// on its length.
fn type_name<'a>(label: &str, lines: &'a [String]) -> Option<(&'a str, &'static str)> {
    let name = label.strip_prefix("_ZTS")?;
    let name = name.strip_suffix("$local").unwrap_or(name);
    let mut lines = lines.iter().filter(|l| !ALIGNMENT.iter().any(|a| l.starts_with(a)));
    let (Some(line), None) = (lines.next(), lines.next()) else { return None };
    let (text, true) = string(line)? else { return None };
    match text.strip_prefix('*') {
        Some(own) if own == name => Some((text, "(`*` and the name of the type in the symbol)")),
        None if text == name => Some((text, "(the name of the type in the symbol)")),
        _ => None,
    }
}

/// A section without the pool of its string constants, which depends on
/// the length of a string: `.rodata.str1.8,"aMS",@progbits,1`.
fn pooled(section: String) -> String {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    if !section.trim_start_matches('"').starts_with(".rodata.") {
        return section;
    }
    for (at, _) in section.match_indices("str") {
        let width = at + 3 + digits(&section[at + 3..]);
        let Some(pool) = section[width..].strip_prefix('.') else { continue };
        let n = digits(pool);
        if width == at + 3 || n == 0 {
            continue;
        }
        let flags = &pool[n..];
        let rest = flags.strip_prefix(']').unwrap_or(flags);
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        let mut words = rest.split(',');
        let known = words.next() == Some("")
            && words.next().is_some_and(|w| w.len() > 1 && w.starts_with('"') && w.ends_with('"'))
            && words.next().is_some_and(|w| w.starts_with('@'))
            && words.next().is_some_and(|w| !w.is_empty() && digits(w) == w.len())
            && words.next().is_none();
        if known && let Some((flags, _)) = flags.rsplit_once(',') {
            return format!("{}{flags}", &section[..width]);
        }
    }
    section
}

/// Whether `block` names a place in its section and nothing it defines.
fn is_place(block: &Block<'_>) -> bool {
    block.lines.first().is_some_and(|l| l.starts_with("= . "))
}

fn can_be_written(section: &str) -> bool {
    let (name, flags) = named_section(section);
    let flags = flags.and_then(|f| f.split('"').nth(1)).unwrap_or("");
    // What `.data.rel.ro` holds is written by the loader only.
    matches!(directive(name), ".data" | ".bss")
        || !name.starts_with(".data.rel.ro") && flags.contains('w')
}

/// The object that `.comm` or `.lcomm` makes, as a block of its own, if its
/// symbol is compared by what it points to.
fn common<'t>(line: &'t str, names: &Names) -> Option<Block<'t>> {
    let (directive, rest) = line.split_once(char::is_whitespace)?;
    let (symbol, size) = rest.split_once(',')?;
    let label = symbol.trim();
    let found = matches!(directive, ".comm" | ".lcomm")
        && (is_made(label) || names.get(label) == Some(&Name::Local));
    let lines = vec![format!("{directive} {size}")];
    found.then_some(Block { section: "", label: Some(label), given: false, lines })
}

/// What `text` emits, with every name as `names` gives it. `given_objects` is
/// that of [`super::Sides`].
pub(super) fn emitted(text: &str, names: &Names, given_objects: bool) -> Emitted {
    let mut read = Reader {
        blocks: Vec::new(),
        attributes: BTreeMap::new(),
        current: None,
        last_of: HashMap::new(),
        in_full: HashMap::new(),
        section: "",
        before: "",
        stack: Vec::new(),
        padding: Vec::new(),
        given: false,
    };
    for line in text.lines() {
        read.line(line);
    }
    let Reader { mut blocks, mut attributes, .. } = read;
    attributes.retain(|line, _| common(line, names).is_none());
    blocks.extend(text.lines().filter_map(|line| common(uncommented(line).trim(), names)));
    let (mut own, mut inside) = (HashMap::new(), HashMap::new());
    for (i, block) in blocks.iter_mut().enumerate() {
        block.lines = joined(std::mem::take(&mut block.lines));
        let points = |l: &&str| is_made(l) || names.get(*l) == Some(&Name::Local);
        if let Some(label) = block.label.filter(points) {
            own.insert(label.to_owned(), i);
        }
        for (k, line) in block.lines.iter().enumerate() {
            if let Some(label) =
                line.strip_suffix(':').filter(|l| l.starts_with(".L") && is_made(l))
            {
                inside.insert(label.to_owned(), (i, k));
            }
        }
    }
    let mut w = Writer {
        blocks,
        own,
        inside,
        names,
        changed: false,
        lost: BTreeSet::new(),
        used: HashSet::new(),
        locals: Vec::new(),
        next: Spot { block: 0, line: 0, ordinal: 0 },
        spots: Vec::new(),
        type_names: Vec::new(),
        given_objects,
    };
    let mut out = Emitted::default();
    // Last what is compared by what it points to: such a block is written
    // where it is used, and on its own only if nothing uses it.
    let (last, first): (Vec<_>, Vec<_>) = (0..w.blocks.len())
        .partition(|&i| w.blocks[i].label.is_some_and(|l| w.own.contains_key(l)));
    for i in first {
        w.entity(i, &mut out);
    }
    for i in last {
        let constant = w.blocks[i].label.is_some_and(|l| l.starts_with(".LC"));
        if !constant && !w.used.contains(&i) {
            w.entity(i, &mut out);
        }
    }
    for parts in out.entities.values_mut() {
        // Parts that are equal so far stay in the order of the text.
        parts.sort_by(|a, b| (&a.section, &a.lines).cmp(&(&b.section, &b.lines)));
    }
    for (line, count) in attributes {
        if w.types_text(&line) {
            continue;
        }
        let line = w.attribute(&line);
        // What is said of a constant's own label is said by its use.
        if line.split_whitespace().next_back() != Some(".L") || line.contains(',') {
            *out.attributes.entry(line).or_default() += count;
        }
    }
    w.locals.clear();
    w.type_names.clear();
    out.order = w.order();
    let parts = out.entities.values().flatten().chain(&out.start_up).chain(out.order.values());
    out.spots = w.named_spots(parts);
    out.lost = w.lost;
    out
}

/// Why two texts cannot be compared: they differ, and one has a character that
/// [`emitted`] writes around the text of a constant. What stands there would
/// read as such a text.
pub(super) fn marked(source: &str, image: &str) -> Option<String> {
    if source == image {
        return None;
    }
    let mark = [source, image].iter().find_map(|text| text.chars().find(|c| MARKS.contains(c)))?;
    Some(format!("a text has the character U+{:04X}, a mark of the comparison", u32::from(mark)))
}

/// A text of a string constant that differs between two lines, as the assembler
/// reads it, without its directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChangedText<'a> {
    pub before: &'a str,
    pub after: &'a str,
    /// Which of all the texts of its line it is.
    pub at: usize,
    /// It is all of a constant without a name, with the zero that ends it. A
    /// literal with a zero inside is several texts with g++.
    pub whole: bool,
}

/// The texts of string constants that differ between two lines, in their order,
/// if the lines differ in such texts alone. Equal lines have none.
pub(super) fn changed_texts<'a>(a: &'a str, b: &'a str) -> Option<Vec<ChangedText<'a>>> {
    let (mut a, mut b) = (a, b);
    let (mut out, mut at) = (Vec::new(), 0);
    loop {
        match (a.split_once(OPEN), b.split_once(OPEN)) {
            (None, None) => return (a == b).then_some(out),
            (Some((left, in_a)), Some((right, in_b))) if left == right => {
                let (x, rest_a) = in_a.split_once(CLOSE)?;
                let (y, rest_b) = in_b.split_once(CLOSE)?;
                if x != y {
                    let ((x, ends_x), (y, ends_y)) = (string(x)?, string(y)?);
                    if x == y || ends_x != ends_y {
                        return None;
                    }
                    // `<section ; text>`: see `Writer::label`.
                    let begins = left.rsplit_once('<').is_some_and(|(_, section)| {
                        section.strip_suffix(" ; ").is_some_and(|s| !s.contains(" ; "))
                    });
                    let closed = [rest_a, rest_b].iter().all(|rest| rest.starts_with('>'));
                    let whole = ends_x && begins && closed;
                    out.push(ChangedText { before: x, after: y, at, whole });
                }
                (a, b) = (rest_a, rest_b);
                at += 1;
            }
            _ => return None,
        }
    }
}

/// The bytes that the assembler makes of the text of a string directive, without
/// the zero that may follow. `None` for whatever the compilers do not write: they
/// escape a byte by a letter or by three octal digits, and write no byte outside
/// ASCII as it is.
pub(super) fn bytes_of(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes().iter().copied();
    while let Some(byte) = rest.next() {
        out.push(match byte {
            b'\\' => match rest.next()? {
                b'b' => 8,
                b't' => b'\t',
                b'n' => b'\n',
                b'f' => 12,
                b'r' => b'\r',
                same @ (b'"' | b'\\') => same,
                high @ b'0'..=b'3' => {
                    let mut digit = || rest.next().filter(|d| matches!(d, b'0'..=b'7'));
                    let (middle, low) = (digit()?, digit()?);
                    (high - b'0') * 64 + (middle - b'0') * 8 + (low - b'0')
                }
                _ => return None,
            },
            b' '..=b'~' if byte != b'"' => byte,
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests;
