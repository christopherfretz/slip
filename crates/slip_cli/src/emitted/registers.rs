//! Whether two bodies of one entity differ only by an exchange of registers that a
//! function saves for its caller (`spec/landed/migrate/WP-941.md`).
//!
//! No instruction is understood here. A line is cut into words, a closed table says
//! which words are registers, and a closed list of whole lines says where a register
//! may keep its name although it is exchanged. Whatever is not in them refuses.

use std::collections::{BTreeMap, BTreeSet};

use super::asm::MARKS;

/// A general register that a function saves for its caller.
struct Register {
    /// The number of the register in unwind directives.
    number: &'static str,
    /// Its names by width. The first is the whole register.
    views: &'static [&'static str],
    /// A register goes only with one of its own class.
    class: Class,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    AArch64,
    X86,
}

const fn arm(number: &'static str, views: &'static [&'static str]) -> Register {
    Register { number, views, class: Class::AArch64 }
}

const fn x86(number: &'static str, views: &'static [&'static str]) -> Register {
    Register { number, views, class: Class::X86 }
}

/// The compilers, by the major version of GCC and the machine, that have no calling
/// convention with an argument in a register of [`REGISTERS`]. For any other such a
/// register can be the argument of a call, and nothing in a body shows it: clang has
/// `__attribute__((preserve_none))`.
const COMPILERS: [(&str, Class); 4] =
    [("13", Class::AArch64), ("13", Class::X86), ("14", Class::AArch64), ("14", Class::X86)];

/// The major version of GCC in what the compiler of `text` says of itself there
/// (`.ident "GCC: (Debian 13.3.0-16) 13.3.0"`). `None` for another compiler, and where
/// nothing says it.
fn gcc(text: &str) -> Option<&str> {
    let mut stamps = stamps(text);
    let stamp = stamps.next()?;
    // A program can write a stamp of its own (`#ident`).
    if stamps.next().is_some() {
        return None;
    }
    let (package, version) = stamp.strip_prefix("\"GCC: (")?.split_once(") ")?;
    let (major, rest) = version.split_once('.')?;
    let known = COMPILERS.iter().any(|(known, _)| *known == major);
    (known && !package.contains('(') && rest.starts_with(|c: char| c.is_ascii_digit()))
        .then_some(major)
}

fn stamps(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| Some(line.trim_start().strip_prefix(".ident")?.trim()))
}

/// The major version of the GCC that wrote both texts, if it is one of [`COMPILERS`].
pub(super) fn one_gcc<'a>([source, image]: [&'a str; 2]) -> Option<&'a str> {
    gcc(source).filter(|_| stamps(source).eq(stamps(image)))
}

/// The front end has no such table. Which registers a function saves is from
/// "Procedure Call Standard for the Arm 64-bit Architecture", 6.1.1 (`x19` to `x28`),
/// and "System V ABI, AMD64 Supplement", figure 3.4 (`%rbx`, `%r12` to `%r15`; `%rbp`
/// can be the frame pointer and is left out). The numbers are from "DWARF for the Arm
/// 64-bit Architecture", 4.1, and figure 3.36 of the supplement.
const REGISTERS: [Register; 15] = [
    arm("19", &["x19", "w19"]),
    arm("20", &["x20", "w20"]),
    arm("21", &["x21", "w21"]),
    arm("22", &["x22", "w22"]),
    arm("23", &["x23", "w23"]),
    arm("24", &["x24", "w24"]),
    arm("25", &["x25", "w25"]),
    arm("26", &["x26", "w26"]),
    arm("27", &["x27", "w27"]),
    arm("28", &["x28", "w28"]),
    // Only this one has a name for its second byte.
    x86("3", &["%rbx", "%ebx", "%bx", "%bl", "%bh"]),
    x86("12", &["%r12", "%r12d", "%r12w", "%r12b"]),
    x86("13", &["%r13", "%r13d", "%r13w", "%r13b"]),
    x86("14", &["%r14", "%r14d", "%r14w", "%r14b"]),
    x86("15", &["%r15", "%r15d", "%r15w", "%r15b"]),
];

/// Instructions that use `%rbx` without naming it.
const USE_RBX: [&str; 11] = [
    "cpuid",
    "cmpxchg8b",
    "cmpxchg16b",
    "xlat",
    "xlatb",
    "mwaitx",
    "pconfig",
    "encls",
    "enclu",
    "enclv",
    "getsec",
];

/// Unwind directives that name no register.
const NO_REGISTER: [&str; 11] = [
    ".cfi_startproc",
    ".cfi_endproc",
    ".cfi_def_cfa_offset",
    ".cfi_adjust_cfa_offset",
    ".cfi_remember_state",
    ".cfi_restore_state",
    ".cfi_personality",
    ".cfi_lsda",
    ".cfi_sections",
    ".cfi_signal_frame",
    ".cfi_negate_ra_state",
];

/// A register, by its place in [`REGISTERS`].
type Index = usize;

/// The registers of the source that are others in the image, each with that one, by
/// the names of the whole registers.
pub(super) type Exchange = Vec<(&'static str, &'static str)>;

/// A piece of a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    /// What has to be the same.
    Text(&'a str),
    /// A register under one of its names.
    Register(Index, usize),
}

struct Line<'a> {
    pieces: Vec<Piece<'a>>,
    /// Registers that the line uses or names in a way that follows no exchange.
    pinned: BTreeSet<Index>,
    /// Registers that it names by their number in an unwind directive.
    numbered: Option<Index>,
}

impl Line<'_> {
    fn registers(&self) -> impl Iterator<Item = Index> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Register(index, _) => Some(*index),
            Piece::Text(_) => None,
        })
    }
}

/// The first word of a line.
fn head(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

fn is_label(line: &str) -> bool {
    line.ends_with(':') && !line.contains(char::is_whitespace)
}

/// Whether control can leave a line for another one than the next.
fn is_branch(line: &str) -> bool {
    const PREFIXES: [&str; 4] = ["notrack", "bnd", "rep", "lock"];
    let head = line.split_whitespace().find(|word| !PREFIXES.contains(word)).unwrap_or("");
    head.starts_with('j')
        || head.starts_with("call")
        || head.starts_with("ret")
        || head.starts_with("loop")
        || head == "xbegin"
        || ["b", "bl", "br", "blr", "cbz", "cbnz", "tbz", "tbnz"].contains(&head)
        || ["b.", "bra", "blra"].iter().any(|start| head.starts_with(start))
}

/// The words of a line, and what stands between them, in their order. What the
/// comparison writes for a label or a constant (`<...>`, or a text between its marks)
/// is one word with what touches it: it is of another definition.
fn words(line: &str) -> Vec<&str> {
    const BETWEEN: [char; 11] = [' ', '\t', ',', '[', ']', '(', ')', '!', '*', ';', '#'];
    let (mut out, mut from) = (Vec::new(), 0);
    let (mut depth, mut text) = (0_usize, false);
    let mut before = None;
    for (at, c) in line.char_indices() {
        if text {
            text = c != MARKS[1];
            continue;
        }
        match c {
            _ if c == MARKS[0] => text = true,
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let between = depth == 0 && BETWEEN.contains(&c);
        if between || before == Some(true) {
            out.push(&line[from..at]);
            from = at;
        }
        before = Some(between);
    }
    out.push(&line[from..]);
    out.retain(|word| !word.is_empty());
    out
}

/// The register that `word` is, and by which of its names.
fn register(word: &str) -> Option<(Index, usize)> {
    REGISTERS.iter().enumerate().find_map(|(index, register)| {
        Some((index, register.views.iter().position(|view| *view == word)?))
    })
}

/// The register with this number, as an unwind directive writes it.
fn numbered(number: &str) -> Option<Index> {
    REGISTERS.iter().position(|register| register.number == number)
}

/// A register that is part of the name of a symbol, as in `__call_indirect_x24` and
/// `__x86_indirect_thunk_rbx`: what stands behind such a name uses it.
fn in_symbol(word: &str) -> Option<Index> {
    let (_, tail) = word.split('@').next()?.rsplit_once('_')?;
    REGISTERS.iter().position(|register| register.views[0].trim_start_matches('%') == tail)
}

/// `None`: a line that can name a register in a way that is not known.
fn read(line: &str) -> Option<Line<'_>> {
    let mut out = Line { pieces: Vec::new(), pinned: BTreeSet::new(), numbered: None };
    let first = head(line);
    if first.starts_with('.') || is_label(line) {
        out.pieces.push(Piece::Text(line));
        if first.starts_with(".cfi_") && !NO_REGISTER.contains(&first) {
            let operands = line[first.len()..].split(',').map(str::trim);
            // The operands behind these are places.
            let registers = operands.take(if first == ".cfi_register" { 2 } else { 1 });
            let mut named =
                registers.map(|word| numbered(word).or_else(|| Some(register(word)?.0)));
            match first {
                ".cfi_offset" | ".cfi_restore" => out.numbered = named.next()?,
                ".cfi_def_cfa"
                | ".cfi_def_cfa_register"
                | ".cfi_register"
                | ".cfi_undefined"
                | ".cfi_same_value"
                | ".cfi_rel_offset"
                | ".cfi_val_offset" => {
                    out.pinned.extend(named.flatten());
                }
                _ => return None,
            }
        }
        return Some(out);
    }
    let words = words(line);
    // `x24` can be the name of a function or an object too, and here it is one.
    let place = ["b", "bl", "adr", "adrp", "cbz", "cbnz", "tbz", "tbnz"].contains(&first)
        || first.starts_with("b.");
    let count = words.len();
    for (at, word) in words.into_iter().enumerate() {
        let found = register(word).filter(|_| !(place && at + 1 == count));
        if let Some((index, view)) = found {
            out.pieces.push(Piece::Register(index, view));
            continue;
        }
        out.pinned.extend(in_symbol(word));
        if USE_RBX.contains(&word) {
            out.pinned.extend(register("%rbx").map(|(index, _)| index));
        }
        out.pieces.push(Piece::Text(word));
    }
    Some(out)
}

/// One mapping of registers for a whole body, in both directions.
#[derive(Default)]
struct Mapping {
    now: BTreeMap<Index, Index>,
    before: BTreeMap<Index, Index>,
}

impl Mapping {
    /// `false`: one of the two goes with another register already.
    fn add(&mut self, a: Index, b: Index) -> bool {
        REGISTERS[a].class == REGISTERS[b].class
            && *self.now.entry(a).or_insert(b) == b
            && *self.before.entry(b).or_insert(a) == a
    }

    /// Adds where the last register of each chain goes: to the first one. The source
    /// can hold a value in `x24` for which the image has `x25`, without a use of `x25`
    /// for another value.
    fn close(&mut self) {
        let ends: Vec<Index> =
            self.before.keys().copied().filter(|end| !self.now.contains_key(end)).collect();
        for end in ends {
            let mut first = end;
            while let Some(before) = self.before.get(&first) {
                first = *before;
            }
            self.now.insert(end, first);
            self.before.insert(first, end);
        }
    }

    fn of(&self, a: Index) -> Index {
        self.now.get(&a).copied().unwrap_or(a)
    }

    fn exchanges(&self, a: Index) -> bool {
        self.of(a) != a
    }

    /// Whether `a` says with the registers of the source what `b` says with those of
    /// the image.
    fn follows(&self, a: &Line<'_>, b: &Line<'_>) -> bool {
        let one = |(a, b): (&Piece<'_>, &Piece<'_>)| match (a, b) {
            (Piece::Text(a), Piece::Text(b)) => a == b,
            (Piece::Register(a, view), Piece::Register(b, other)) => {
                view == other && self.of(*a) == *b
            }
            _ => false,
        };
        a.pieces.len() == b.pieces.len() && a.pieces.iter().zip(&b.pieces).all(one)
    }
}

/// A line that saves registers for the caller, or that loads them again.
#[derive(Clone, PartialEq, Eq)]
struct Kept<'a> {
    /// The operands that are registers, as the line has them.
    registers: Vec<&'a str>,
    /// Where they are kept; empty for the end of the stack.
    place: &'a str,
}

/// The closed table of the lines that save: `stp A, B, [sp, n]`, `str A, [sp, n]`,
/// `pushq A` and `movq A, n(%rsp)`.
fn save(line: &str) -> Option<Kept<'_>> {
    let (head, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    match head {
        "stp" | "str" => arm_frame(rest, if head == "stp" { 2 } else { 1 }),
        "pushq" => Some(Kept { registers: vec![rest], place: "" }),
        "movq" => {
            let (register, place) = rest.split_once(',')?;
            x86_frame(register, place)
        }
        _ => None,
    }
}

/// The line that goes with each of [`save`]: `ldp A, B, [sp, n]`, `ldr A, [sp, n]`,
/// `popq A` and `movq n(%rsp), A`.
fn restore(line: &str) -> Option<Kept<'_>> {
    let (head, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    match head {
        "ldp" | "ldr" => arm_frame(rest, if head == "ldp" { 2 } else { 1 }),
        "popq" => Some(Kept { registers: vec![rest], place: "" }),
        "movq" => {
            let (place, register) = rest.rsplit_once(',')?;
            x86_frame(register, place)
        }
        _ => None,
    }
}

/// `n` registers and `[sp, <number>]` or `[sp]`. An address that changes `sp` is none.
fn arm_frame(operands: &str, n: usize) -> Option<Kept<'_>> {
    let (registers, place) = operands.split_at(operands.find('[')?);
    let registers: Vec<&str> =
        registers.trim_end().strip_suffix(',')?.split(',').map(str::trim).collect();
    let inside = place.strip_prefix("[sp")?.strip_suffix(']')?;
    let number = inside.strip_prefix(',').map(|n| n.trim_start().trim_start_matches('#'));
    let plain = inside.is_empty() || number.is_some_and(is_number);
    (plain && registers.len() == n).then_some(Kept { registers, place })
}

/// A register and `<number>(%rsp)` or `(%rsp)`.
fn x86_frame<'a>(register: &'a str, place: &'a str) -> Option<Kept<'a>> {
    let (register, place) = (register.trim(), place.trim());
    let number = place.strip_suffix("(%rsp)")?;
    let plain = number.is_empty() || is_number(number.strip_prefix('-').unwrap_or(number));
    plain.then_some(Kept { registers: vec![register], place })
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// The registers by which the body `b` differs from `a`, if it differs in nothing
/// else. `None` for equal bodies too. `gcc` wrote both ([`one_gcc`]).
pub(super) fn exchange(a: &[String], b: &[String], gcc: &str) -> Option<Exchange> {
    if a.len() != b.len() || a == b {
        return None;
    }
    // The first line that differs ends most comparisons, so not all are read first.
    let mut mapping = Mapping::default();
    let mut lines = Vec::with_capacity(a.len());
    for (a, b) in a.iter().zip(b) {
        let line = read(a)?;
        if a != b {
            let other = read(b)?;
            let alike = line.pieces.len() == other.pieces.len()
                && line.pieces.iter().zip(&other.pieces).all(|pair| match pair {
                    (Piece::Register(a, view), Piece::Register(b, other)) => {
                        view == other && mapping.add(*a, *b)
                    }
                    (a, b) => a == b,
                });
            if !alike {
                return None;
            }
        }
        lines.push(line);
    }
    mapping.close();
    let exchanged: BTreeSet<Index> =
        mapping.now.keys().copied().filter(|a| mapping.exchanges(*a)).collect();
    if exchanged.is_empty()
        || exchanged.iter().any(|r| !COMPILERS.contains(&(gcc, REGISTERS[*r].class)))
        || lines.iter().any(|line| !line.pinned.is_disjoint(&exchanged))
        || !frame_holds(a, b, &lines, &mapping, &exchanged)
    {
        return None;
    }
    let name = |index: Index| REGISTERS[index].views[0];
    Some(exchanged.into_iter().map(|a| (name(a), name(mapping.of(a)))).collect())
}

/// Whether each line follows `mapping`, apart from those that keep the registers for
/// the caller: they go by the register and not by what it holds.
fn frame_holds(
    a: &[String],
    b: &[String],
    lines: &[Line<'_>],
    mapping: &Mapping,
    exchanged: &BTreeSet<Index>,
) -> bool {
    let mut saved: BTreeMap<Index, Kept<'_>> = BTreeMap::new();
    let mut noted: BTreeSet<Index> = BTreeSet::new();
    // Those that are loaded again since the last `ret`.
    let mut restored: BTreeSet<Index> = BTreeSet::new();
    for (at, line) in lines.iter().enumerate() {
        // The image can have written to another of them than the source.
        if a[at] == "ret" {
            let restored = std::mem::take(&mut restored);
            if !restored.is_empty() && restored != *exchanged {
                return false;
            }
        }
        if let Some(register) = line.numbered.filter(|r| exchanged.contains(r)) {
            if a[at] != b[at] {
                return false;
            }
            if head(&a[at]) == ".cfi_offset" {
                noted.insert(register);
            }
            continue;
        }
        let here: Vec<Index> = line.registers().filter(|r| exchanged.contains(r)).collect();
        if here.is_empty() {
            continue;
        }
        if !here.iter().any(|r| saved.contains_key(r)) {
            // The first line that names one of them.
            let kept = save(&a[at]).filter(|_| a[at] == b[at] && runs_once(a, at));
            let whole = |kept: &Kept<'_>| {
                here.iter().all(|r| kept.registers.contains(&REGISTERS[*r].views[0]))
            };
            let Some(kept) = kept.filter(whole) else { return false };
            saved.extend(here.into_iter().map(|register| (register, kept.clone())));
        } else if !here.iter().all(|r| saved.contains_key(r)) {
            return false;
        } else if let Some(kept) = restore(&a[at]).filter(|_| a[at] == b[at]) {
            if !here.iter().all(|r| saved[r] == kept) || !returns(a, lines, at, &saved) {
                return false;
            }
            restored.extend(here);
        } else {
            // What is kept for the caller goes back where it was, whatever the mapping.
            let kept = [save(&a[at]), restore(&a[at])].into_iter().flatten();
            if saved.values().any(|save| kept.clone().any(|kept| kept.place == save.place))
                || !read(&b[at]).is_some_and(|other| mapping.follows(line, &other))
            {
                return false;
            }
        }
    }
    exchanged.iter().all(|r| saved.contains_key(r) && noted.contains(r))
}

/// Whether the line `at` runs on every path and once: no label and no branch stands
/// before it. The label with which g++ begins a function is none, where nothing in the
/// body names it.
fn runs_once(body: &[String], at: usize) -> bool {
    let mut instructions = false;
    body[..at].iter().all(|line| {
        if is_label(line) {
            let label = line.trim_end_matches(':');
            let mut others = body.iter().filter(|other| *other != line);
            return !instructions && !others.any(|other| names_label(other, label));
        }
        instructions |= !line.starts_with('.');
        !is_branch(line)
    })
}

/// Whether `label` stands in `line` as a whole word.
fn names_label(line: &str, label: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$');
    line.match_indices(label).any(|(at, _)| {
        !line[..at].ends_with(inside) && !line[at + label.len()..].starts_with(inside)
    })
}

/// Whether the function returns after the restore `at`: up to its `ret` stand no label
/// and no branch, and what names an exchanged register, each of which is in `saved` by
/// now, restores it.
fn returns(
    body: &[String],
    lines: &[Line<'_>],
    at: usize,
    saved: &BTreeMap<Index, Kept<'_>>,
) -> bool {
    for (line, read) in body.iter().zip(lines).skip(at + 1) {
        if line == "ret" {
            return true;
        }
        let kept = restore(line);
        let restores = |r: Index| saved.get(&r).is_none_or(|save| Some(save) == kept.as_ref());
        if is_label(line) || is_branch(line) || !read.registers().all(restores) {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests;
