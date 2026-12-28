//! The front end's list of a unit's symbols, asked for one compiler (Kiln
//! `spec/abi.md` "Unit symbols", WP-851): [`compiler_of`] says which compiler
//! a command names, and [`rows`] gives the list.
//!
//! Every name is the front end's. Nothing here makes, corrects or completes
//! one: where it gives none, the row keeps its [`Reason`].
//!
//! **For a caller.** Some rows need the start-up facts of the unit. Without
//! them the guard of an inline variable with external linkage is
//! [`Reason::NotComputed`], and other rows that depend on how a variable
//! starts can be. [`crate::ParseOptions::start_up`] records the facts; it is
//! off by default, and the digest of such a parse is not that of an ordinary
//! one.

use std::panic::{AssertUnwindSafe, catch_unwind};

use kiln_abi::unit_symbols::{AbiFlags, unit_symbols};
pub use kiln_abi::unit_symbols::{Compiler, Family, Reason, Role, Subject, SymbolName, UnitSymbol};
use kiln_ast::Ast;
use slip_model::Command;

/// The symbols of a unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    /// The front end's rows, in its order.
    pub rows: Vec<UnitSymbol>,
    /// The front end panicked while it made them, and there are none.
    pub panicked: bool,
}

/// The compiler of `command`, whose program is of `family` and of the major
/// version `major`: who asked the program says so, and `argv[0]` is not read.
///
/// The ABI flags are those of the words of the command: `-fabi-version=<n>`,
/// and `-fclang-abi-compat=` with `<n>`, `<n>.<m>` or `latest`, which is the
/// flag not given. Of two the last counts. Clang puts the words behind
/// `-Xclang` after its own, so the last of those counts before any other.
/// `None`: the value that counts is none of these.
///
/// `None` too if a word of the command can hold a flag in one of the other
/// written forms that `spec/landed/exec/WP-851.md` lists, as `--config=<file>`
/// can. No value is read from it, and no file is opened. The list does not
/// claim to be complete: pass only a command that [`crate::KilnCheck`]
/// accepted.
#[must_use]
pub fn compiler_of(command: &Command, family: Family, major: u32) -> Option<Compiler> {
    if command.argv.iter().skip(1).any(|word| holds_flags_unread(word)) {
        return None;
    }
    let fabi_version = match last(command, b"-fabi-version=") {
        None => None,
        Some(value) => Some(number(value)?),
    };
    let clang_abi_compat = match last(command, b"-fclang-abi-compat=") {
        None | Some(b"latest") => None,
        Some(value) => Some(release(value)?),
    };
    let abi = AbiFlags { fabi_version, clang_abi_compat };
    Some(Compiler { family, version: major, abi })
}

/// A word that can hold an ABI flag which [`last`] does not read: clang's
/// configuration files and `-Xclang=<flag>`, g++'s `--abi-version=<n>`, which
/// is `-fabi-version=<n>`, and a flag that `-Wp,` passes on, itself or in a
/// response file (`@<file>`), which is not opened.
fn holds_flags_unread(word: &[u8]) -> bool {
    let holds = |flag: &[u8]| word.windows(flag.len()).any(|part| part == flag);
    word == b"--config"
        || word.starts_with(b"--config=")
        || word.starts_with(b"--config-user-dir=")
        || word.starts_with(b"--config-system-dir=")
        || word.starts_with(b"-Xclang=")
        || word.starts_with(b"--abi-version")
        || word.starts_with(b"-Wp,")
            && (holds(b"-fabi-version")
                || holds(b"--abi-version")
                || holds(b"-fclang-abi-compat")
                || holds(b"@"))
}

/// The value of the option `name` that the compiler takes.
fn last<'a>(command: &'a Command, name: &[u8]) -> Option<&'a [u8]> {
    let (mut driver, mut front_end) = (None, None);
    let mut words = command.argv.iter().skip(1);
    while let Some(word) = words.next() {
        if word == b"-Xclang" {
            let word = words.next().and_then(|word| word.strip_prefix(name));
            front_end = word.or(front_end);
        } else {
            driver = word.strip_prefix(name).or(driver);
        }
    }
    front_end.or(driver)
}

/// A decimal number, digits only.
fn number(text: &[u8]) -> Option<u32> {
    let digits = text.iter().all(u8::is_ascii_digit);
    std::str::from_utf8(text).ok().filter(|_| digits)?.parse().ok()
}

/// The major number of `<n>` or `<n>.<m>`.
fn release(text: &[u8]) -> Option<u32> {
    let mut parts = text.splitn(2, |&byte| byte == b'.');
    let major = number(parts.next()?)?;
    parts.next().map_or(Some(major), |minor| number(minor).map(|_| major))
}

/// The symbols that `compiler` gives the finished unit `ast`.
///
/// `level` must be the Clang level the unit was parsed at: what
/// [`crate::clang_level`] gives for the same command that the parse got. The
/// unit does not record it, so nothing here checks it or guesses it.
///
/// Clang's names are asked of a unit at Clang's own level. At another level,
/// and without a compiler, the rows are the same and none has a name: each
/// that would have one is [`Reason::NotModelled`].
#[must_use]
pub fn rows(ast: &Ast, level: u32, compiler: Option<Compiler>) -> Rows {
    let named = compiler.is_some_and(|c| c.family != Family::Clang || c.version == level);
    // Without a compiler this one says which rows there are, and names none.
    let asked = compiler.unwrap_or_else(|| Compiler::clang(22));
    let mut made = caught(|| unit_symbols(ast, asked));
    if !named {
        for (_, _, name) in &mut made.rows {
            if name.is_ok() {
                *name = Err(Reason::NotModelled);
            }
        }
    }
    made
}

/// What `make` gives, or that it panicked.
fn caught(make: impl FnOnce() -> Vec<UnitSymbol>) -> Rows {
    match catch_unwind(AssertUnwindSafe(make)) {
        Ok(rows) => Rows { rows, panicked: false },
        Err(_) => Rows { rows: Vec::new(), panicked: true },
    }
}

/// The name of a reason in a report. It does not change.
#[must_use]
pub fn reason_name(reason: Reason) -> &'static str {
    // No wildcard: a new reason of the front end needs a name here.
    match reason {
        Reason::NotModelled => "not_modelled",
        Reason::KnownDivergence => "known_divergence",
        Reason::Unmangleable => "unmangleable",
        Reason::NoSymbol => "no_symbol",
        Reason::Dependent => "dependent",
        Reason::NotComputed => "not_computed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spec/landed/exec/WP-851.md`, "A panic".
    #[test]
    fn a_panic_of_the_front_end_gives_no_rows() {
        let made = caught(|| panic!("the front end"));
        assert_eq!(made, Rows { rows: Vec::new(), panicked: true });
        assert_eq!(caught(Vec::new), Rows::default());
    }

    /// `spec/landed/exec/WP-851.md`, "Reasons".
    #[test]
    fn each_reason_has_its_name() {
        let names = [
            (Reason::NotModelled, "not_modelled"),
            (Reason::KnownDivergence, "known_divergence"),
            (Reason::Unmangleable, "unmangleable"),
            (Reason::NoSymbol, "no_symbol"),
            (Reason::Dependent, "dependent"),
            (Reason::NotComputed, "not_computed"),
        ];
        for (reason, name) in names {
            assert_eq!(reason_name(reason), name);
        }
    }
}
