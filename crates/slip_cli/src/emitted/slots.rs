//! The places on the stack where g++ keeps a register for a while
//! (`spec/landed/migrate/WP-713.md` §3).
//!
//! In what order it hands them out depends on addresses and names, so two
//! texts of one program can hold two such slots exchanged. `-fverbose-asm`
//! names them: g++ writes `%sfp` for the memory of a register it spilled and
//! for nothing else that is on the stack. A slot is read only in a function
//! of which every line that touches the stack pointer is understood.
//!
//! This module reads what a compiler wrote, never source text.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::asm::{SLOT_CLOSE as CLOSE, SLOT_OPEN as OPEN};
use super::build::Compiler;
use super::compare::{self, Comparison, Verdict, operands};
use super::names::Moved;

/// The name g++ gives a slot.
const SPILLED: &str = "%sfp";
/// The versions of g++ that are known to write it so, whatever their last number
/// is. Tests hold them to it, and of any other a slot is not read.
const KNOWN: [&str; 2] = ["13.3", "14.2"];
/// What an access may reach whose width is not known.
const WIDEST: i64 = 64;
/// Why the names of a text are not read.
const OTHER_TEXT: &str = "the stack slots are not read: with their names the text is another";

/// The reason where a function without `.cfi_startproc` uses the stack. It can
/// be a part of one that is read, which would be compared without it.
const OUTSIDE: &str =
    "the stack slots are not read: a line outside of all functions names the stack pointer";

/// The names of the stack pointer.
const POINTER: [&str; 3] = ["%rsp", "%esp", "%sp"];

/// The version that `line` of a g++ names. In the parentheses before it is
/// what a distributor says, which can have numbers of its own.
fn release(line: &str) -> Option<&str> {
    let from = line.find('(')?;
    let mut depth = 0;
    let (end, _) = line[from..].char_indices().find(|(_, c)| {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth == 0
    })?;
    line[from + end + 1..].split_whitespace().next()
}

/// An error is the reason why no slot of `compiler` is read.
pub(super) fn known(compiler: &Compiler) -> Result<(), String> {
    let line = &compiler.version;
    let (name, version) = match line.split_once("clang version ") {
        Some((_, version)) => ("clang", version.split_whitespace().next()),
        None => ("g++", release(line)),
    };
    let patch = |patch: &str| !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit());
    let is = |(minor, last): (&str, &str)| KNOWN.contains(&minor) && patch(last);
    if name == "g++" && version.and_then(|v| v.rsplit_once('.')).is_some_and(is) {
        return Ok(());
    }
    let version = version.unwrap_or("of an unknown version");
    Err(format!("the stack slots of {name} {version} are not read"))
}

/// The lines of `plain`, each with the names that `verbose` gives its
/// operands; `None` if the two texts are not the same but for comments.
fn named<'a>(plain: &'a str, verbose: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut lines = plain.lines().map(str::trim_end).filter(|l| !l.is_empty()).peekable();
    let mut out = Vec::new();
    for line in verbose.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
        let comment = lines.peek().and_then(|l| line.strip_prefix(l)).map(str::trim_start);
        match comment {
            Some(names) if names.is_empty() || names.starts_with('#') => {
                out.push((lines.next()?, names.trim_start_matches('#')));
            }
            _ if line.starts_with('#') => {}
            _ => return None,
        }
    }
    lines.next().is_none().then_some(out)
}

/// The bytes that an instruction of g++ reads or writes in memory; `None`
/// for one that is not known.
fn width(name: &str, operands: &[&str]) -> Option<i64> {
    const WHOLE: [&str; 12] = [
        "movaps", "movups", "movapd", "movupd", "movdqa", "movdqu", "movdqa32", "movdqu32",
        "movdqa64", "movdqu64", "movntdq", "movntps",
    ];
    const SCALAR: [&str; 9] = ["mov", "add", "sub", "mul", "div", "min", "max", "comi", "ucomi"];
    const INTEGER: [&str; 17] = [
        "mov", "add", "sub", "and", "or", "xor", "cmp", "test", "inc", "dec", "neg", "not", "push",
        "sal", "shr", "sar", "imul",
    ];
    if name == "call" || name == "jmp" {
        return Some(8);
    }
    let vector = name.strip_prefix('v');
    let sse = vector.unwrap_or(name);
    if WHOLE.contains(&sse) {
        let holds = |register| operands.iter().any(|o| o.starts_with(register));
        return Some(if holds("%zmm") {
            64
        } else if holds("%ymm") {
            32
        } else {
            16
        });
    }
    let of_scalar = |ending| sse.strip_suffix(ending).is_some_and(|s| SCALAR.contains(&s));
    match sse {
        "movhps" | "movlps" | "movhpd" | "movlpd" | "movq" => return Some(8),
        "movd" | "movslq" => return Some(4),
        "movzbl" | "movzbw" | "movzbq" | "movsbl" | "movsbw" | "movsbq" => return Some(1),
        "movzwl" | "movzwq" | "movswl" | "movswq" => return Some(2),
        _ if of_scalar("sd") => return Some(8),
        _ if of_scalar("ss") => return Some(4),
        _ => {}
    }
    let (at, bytes) = [('b', 1), ('w', 2), ('l', 4), ('q', 8)]
        .into_iter()
        .find_map(|(ending, bytes)| Some((name.strip_suffix(ending)?, bytes)))?;
    INTEGER.contains(&at).then_some(bytes)
}

/// One use of the memory at the stack pointer.
#[derive(Clone, Copy, Debug)]
struct Access {
    line: usize,
    /// Where the number ends in the line.
    end: usize,
    /// From the address the frame begins at, which is the same everywhere in
    /// the function.
    at: i64,
    width: Option<i64>,
    spilled: bool,
}

/// The parts of one function: they share a frame.
#[derive(Debug, Default)]
struct Function {
    /// A line of it is not understood.
    unread: bool,
    accesses: Vec<Access>,
}

/// What the lines of a function say of the stack pointer so far.
#[derive(Debug)]
struct Frame {
    /// How far the stack pointer is below the frame's address.
    depth: i64,
    kept: Vec<i64>,
    /// What an instruction made of `depth`, until a directive says it too.
    due: Option<i64>,
}

/// A line that says something of the stack and is not understood.
struct Unread;

/// Where the stack pointer stands in an instruction.
enum Use {
    None,
    /// The memory at a number from it, in an operand of its own.
    Memory {
        operand: usize,
        end: usize,
        number: i64,
        indexed: bool,
    },
    /// It is moved by this much.
    Moved(i64),
    /// Its value is copied.
    Copied,
}

fn stack_pointer(line: &str, name: &str, of: &[&str]) -> Option<Use> {
    let mentions = POINTER.iter().map(|r| line.matches(r).count()).sum::<usize>();
    let memory = |operand: &str| {
        let (number, rest) = operand.trim_start_matches('*').split_once("(%rsp")?;
        let number = if number.is_empty() { 0 } else { number.parse::<i64>().ok()? };
        let indexed = match rest.chars().next()? {
            ')' if rest.len() == 1 => false,
            ',' if rest.ends_with(')') => true,
            _ => return None,
        };
        Some((number, indexed))
    };
    let number = |operand: &str| operand.strip_prefix('$')?.parse::<i64>().ok();
    if name == "leave" || name == "enter" || line.contains(';') {
        return None;
    }
    match (name, of, mentions) {
        ("popq", [_], 0) => return Some(Use::Moved(-8)),
        _ if name != "pushq" && ["push", "pop"].iter().any(|p| name.starts_with(p)) => return None,
        (_, _, 0) => return Some(Use::None),
        ("subq", [by, "%rsp"], 1) => return Some(Use::Moved(number(by)?)),
        ("addq", [by, "%rsp"], 1) => return Some(Use::Moved(-number(by)?)),
        ("movq", ["%rsp", _], 1) => return Some(Use::Copied),
        (_, _, 1) => {}
        _ => return None,
    }
    let (operand, text) = of.iter().enumerate().find(|(_, o)| o.contains("%rsp"))?;
    let (number, indexed) = memory(text)?;
    Some(Use::Memory { operand, end: line.find("(%rsp")?, number, indexed })
}

impl Frame {
    /// `None` if the directive is one that is not understood.
    fn directive(&mut self, line: &str) -> Option<()> {
        let (name, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let value = value.trim();
        match name {
            ".cfi_def_cfa_offset" => self.depth = value.parse().ok()?,
            ".cfi_adjust_cfa_offset" => self.depth += value.parse::<i64>().ok()?,
            ".cfi_remember_state" => self.kept.push(self.depth),
            ".cfi_restore_state" => self.depth = self.kept.pop()?,
            ".cfi_offset" | ".cfi_restore" | ".cfi_personality" | ".cfi_lsda"
            | ".cfi_undefined" => {}
            _ if name.starts_with(".cfi_") => return None,
            _ => {}
        }
        Some(())
    }

    /// The use of memory by the instruction `line`, if it is understood.
    fn instruction(&mut self, line: &str, names: &str) -> Result<Option<Access>, Unread> {
        if self.due.take().is_some_and(|due| due != self.depth) {
            return Err(Unread);
        }
        // One without operands touches the stack at most below its pointer.
        let Some((name, of)) = operands(line) else {
            return if line == "leave" || line.contains(';') { Err(Unread) } else { Ok(None) };
        };
        // They are what the flag adds, never a comment the plain text has.
        let names: Vec<&str> = names.split(',').map(str::trim).collect();
        let spilled = |operand: usize| names.len() == of.len() && names[operand] == SPILLED;
        let access = |number: i64, end, width, spilled| Access {
            line: 0,
            end,
            at: number - self.depth,
            width,
            spilled,
        };
        let found = match stack_pointer(line, name, &of).ok_or(Unread)? {
            Use::None => None,
            Use::Moved(by) => {
                self.due = Some(self.depth + by);
                None
            }
            Use::Copied => Some(access(0, 0, Some(1), false)),
            Use::Memory { end, number, indexed: true, .. } => {
                Some(access(number, end, Some(1), false))
            }
            Use::Memory { end, number, .. } if name == "leaq" => {
                Some(access(number, end, Some(1), false))
            }
            Use::Memory { operand, end, number, .. } => {
                Some(access(number, end, width(name, &of), spilled(operand)))
            }
        };
        if name == "pushq" {
            // It reads what it pushes before it moves the pointer.
            self.due = Some(self.depth + 8);
        }
        // A slot that is reached in another way.
        let elsewhere = names.iter().enumerate().any(|(i, name)| {
            let register = || names.len() == of.len() && of[i].starts_with('%');
            *name == SPILLED && !found.is_some_and(|a| a.spilled) && !register()
        });
        if elsewhere && line.contains('(') { Err(Unread) } else { Ok(found) }
    }
}

impl Function {
    /// The slots, each from its first byte to behind its last; `None` if one
    /// of them is not only that.
    fn slots(&self) -> Option<BTreeMap<i64, i64>> {
        let mut out = BTreeMap::new();
        let mut spilled: Vec<(i64, i64)> = Vec::new();
        for a in self.accesses.iter().filter(|a| a.spilled) {
            spilled.push((a.at, a.at + a.width?));
        }
        spilled.sort_unstable();
        let mut last: Option<(i64, i64)> = None;
        for (from, to) in spilled {
            last = match last {
                Some((start, end)) if from < end => Some((start, end.max(to))),
                _ => Some((from, to)),
            };
            out.extend(last);
        }
        let apart = self.accesses.iter().filter(|a| !a.spilled).all(|a| {
            let end = a.at + a.width.unwrap_or(WIDEST);
            out.iter().all(|(&from, &to)| end <= from || to <= a.at)
        });
        (apart && !self.unread).then_some(out)
    }
}

/// `plain` with what is known of each slot at every use of it, as `verbose`
/// says; `None` if it names no slot. An error is the reason why the names are
/// not read.
fn marked(plain: &str, verbose: &str) -> Result<Option<String>, String> {
    let lines = named(plain, verbose).ok_or(OTHER_TEXT)?;
    let mut functions: Vec<Function> = Vec::new();
    let mut of_symbol: HashMap<&str, usize> = HashMap::new();
    let mut symbol = "";
    let mut open: Option<(usize, Frame)> = None;
    for (n, &(line, names)) in lines.iter().enumerate() {
        let text = line.trim();
        if let Some(label) = line.strip_suffix(':') {
            if !label.starts_with(".L") {
                symbol = label;
            }
        } else if text == ".cfi_startproc" {
            // The cold part of a function is one of its own to the unwinder.
            let whole = symbol.split_once(".cold").map_or(symbol, |(whole, _)| whole);
            let next = functions.len();
            let function = *of_symbol.entry(whole).or_insert(next);
            if function == next {
                functions.push(Function::default());
            }
            open = Some((function, Frame { depth: 8, kept: Vec::new(), due: None }));
        } else if text == ".cfi_endproc" {
            open = None;
        } else if let Some((function, frame)) = &mut open {
            let function = &mut functions[*function];
            let read = if text.starts_with('#') {
                // Inline assembly: what it does is not known.
                Err(Unread)
            } else if text.starts_with('.') {
                frame.directive(text).map(|()| None).ok_or(Unread)
            } else {
                frame.instruction(text, names)
            };
            match read {
                Err(Unread) => function.unread = true,
                Ok(None) => {}
                Ok(Some(access)) => {
                    let end = access.end + (line.len() - text.len());
                    function.accesses.push(Access { line: n, end, ..access });
                }
            }
        } else if !text.starts_with('.') && POINTER.iter().any(|name| text.contains(name)) {
            return Err(OUTSIDE.to_owned());
        }
    }
    let mut marks: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for (id, function) in functions.iter().enumerate() {
        let Some(slots) = function.slots() else { continue };
        for a in function.accesses.iter().filter(|a| a.spilled) {
            let Some((from, _)) = slots.range(..=a.at).next_back() else { return Ok(None) };
            let mark = format!("{OPEN}{id},{from},{}{CLOSE}", a.at - from);
            marks.insert(a.line, (a.end, mark));
        }
    }
    if marks.is_empty() {
        return Ok(None);
    }
    let mut out = String::with_capacity(plain.len());
    for (n, (line, _)) in lines.iter().enumerate() {
        match marks.get(&n) {
            Some((end, mark)) => out.extend([&line[..*end], mark, &line[*end..]]),
            None => out.push_str(line),
        }
        out.push('\n');
    }
    Ok(Some(out))
}

fn of_number(c: char) -> bool {
    c.is_ascii_digit() || c == '-'
}

/// `line` without its marks.
pub(super) fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, behind)) = rest.split_once(OPEN) {
        out.push_str(before);
        rest = behind.split_once(CLOSE).map_or("", |(_, rest)| rest);
    }
    out + rest
}

/// `text` with the same number at every use of the stack: whether two texts
/// can be equal but for their slots.
fn masked(text: &str) -> String {
    const POINTER: &str = "(%rsp";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, behind)) = rest.split_once(POINTER) {
        out.push_str(before.trim_end_matches(of_number));
        out.push_str(POINTER);
        rest = behind;
    }
    out + rest
}

/// Compares what `source` and `image` emit. Where they differ in a place on
/// the stack, `verbose` is asked for the text of the source and of the image
/// (`true`) with the names of the operands, and the slots are compared by
/// their use. An error of it is the reason why there is no such text: the
/// numbers decide then, and the difference says so.
pub(super) fn compare(
    source: &str,
    image: &str,
    moved: &Moved,
    demangle: impl Fn(&[&str]) -> Result<Vec<String>, String> + Copy,
    verbose: impl Fn(bool) -> Result<String, String>,
) -> Result<Comparison, String> {
    let mut found = compare::compare(source, image, moved, demangle)?;
    if !matches!(found.verdict, Verdict::Differs { .. })
        || compare::compare(&masked(source), &masked(image), moved, demangle)?.verdict
            == found.verdict
    {
        return Ok(found);
    }
    let marked = |plain, of_image| marked(plain, &verbose(of_image)?);
    match marked(source, false).and_then(|p| Ok(p.zip(marked(image, true)?))) {
        Ok(Some((p, q))) => return compare::compared(&p, &q, moved, true, demangle),
        Ok(None) => {}
        Err(unread) => {
            if let Verdict::Differs { why, .. } = &mut found.verdict {
                why.extend(["; ", &unread]);
            }
        }
    }
    Ok(found)
}

/// A slot: the number of its function in the text and where it begins.
type Slot = (usize, i64);

/// The slots met where two texts are compared, each with the one in its
/// place.
#[derive(Debug, Default)]
pub(super) struct Exchanged {
    slots: Vec<(Slot, Slot)>,
    /// Functions of either side with a use that was compared as it is
    /// written.
    raw: [BTreeSet<usize>; 2],
}

/// The marks of a line: the slot, and the place used in it.
fn marks(line: &str) -> Vec<(Slot, &str)> {
    let pieces = line.split(OPEN).skip(1);
    let read = pieces.filter_map(|piece| {
        let (mark, _) = piece.split_once(CLOSE)?;
        let mut words = mark.splitn(3, ',');
        let slot = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        Some((slot, words.next()?))
    });
    read.collect()
}

/// `line` with nothing but its marks taken out where it has a slot.
fn without(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, behind)) = rest.split_once(OPEN) {
        out.push_str(before.trim_end_matches(of_number));
        out.push(OPEN);
        rest = behind.split_once(CLOSE).map_or("", |(_, rest)| rest);
    }
    out + rest
}

impl Exchanged {
    /// Two lines as they are to be compared further: with no number where
    /// both use the same place in a slot. Equal lines use equally many bytes,
    /// so slots that are the same at every use have one size.
    pub fn lines(&mut self, a: &str, b: &str) -> Option<(String, String)> {
        if !a.contains(OPEN) && !b.contains(OPEN) {
            return None;
        }
        let (of_a, of_b) = (marks(a), marks(b));
        if of_a.iter().map(|m| m.1).eq(of_b.iter().map(|m| m.1)) {
            self.slots.extend(of_a.iter().zip(&of_b).map(|(a, b)| (a.0, b.0)));
            return Some((without(a), without(b)));
        }
        for (raw, marks) in self.raw.iter_mut().zip([of_a, of_b]) {
            raw.extend(marks.iter().map(|((function, _), _)| *function));
        }
        Some((plain(a), plain(b)))
    }
}

/// Those of `all`, by entity, in which the slots are not the ones of the
/// source in another order, each one the same at every use.
///
/// A slot of the source has one in the image too, and the two have the same
/// places: each slot of the image has one of the source, and is at a place of
/// the source, so there are as many.
pub(super) fn mixed<'a>(all: &[(&'a str, Exchanged)]) -> Vec<&'a str> {
    let mut before = HashMap::new();
    let (mut here, mut there) = (HashMap::new(), HashMap::new());
    let mut own = HashSet::new();
    let mut wrong = BTreeSet::new();
    for (entity, found) in all {
        for &(a, b) in &found.slots {
            own.insert(a);
            if *before.entry(b).or_insert(a) != a
                || *here.entry(a.0).or_insert(b.0) != b.0
                || *there.entry(b.0).or_insert(a.0) != a.0
            {
                wrong.insert(*entity);
            }
        }
    }
    let raw = |side: usize, function| all.iter().any(|(_, f)| f.raw[side].contains(&function));
    let same = |(a, b): (Slot, Slot)| {
        a.1 == b.1 || own.contains(&(a.0, b.1)) && !raw(0, a.0) && !raw(1, b.0)
    };
    let other = all.iter().filter(|(_, found)| !found.slots.iter().all(|&pair| same(pair)));
    wrong.extend(other.map(|(entity, _)| *entity));
    wrong.into_iter().collect()
}

#[cfg(test)]
mod tests;
