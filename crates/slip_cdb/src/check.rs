//! The front-end check trait and `ByExtension` (`spec/cdb.md` §6). Work package WP-003.

use std::path::Path;

use slip_model::{Command, Language};

use crate::normalise::{
    Item, LAUNCHERS, UNSUPPORTED_COMPILERS, VERBOSE, base_name, is_action, scan,
};

/// Would the front end accept a command, and as what language
/// (`spec/cdb.md` §6)?
pub trait FrontEndCheck {
    /// `command` is a normalised command (§5); `main` is the real path of its
    /// main file.
    fn check(&self, command: &Command, main: &[u8]) -> Result<Language, Rejection>;
}

/// Why the front end refuses a command (`spec/cdb.md` §6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejection {
    /// Detail: the language.
    UnsupportedLanguage(String),
    /// Detail: the first flag refused.
    UnsupportedFlag(String),
}

/// The check used when no front end is linked, and in tests
/// (`spec/cdb.md` §6). It accepts every flag and determines the language
/// from the last `-x`/`--language` value before the input, otherwise from
/// the input's extension as spelled in the command. `main` is not read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ByExtension;

/// §6: `-x`/`--language` values and the language each means.
pub const LANGUAGE_NAMES: &[(&str, Language)] = &[
    ("c", Language::C),
    ("c-header", Language::C),
    ("cpp-output", Language::C),
    ("c++", Language::Cxx),
    ("c++-header", Language::Cxx),
    ("c++-cpp-output", Language::Cxx),
    ("objective-c", Language::ObjC),
    ("objective-c-header", Language::ObjC),
    ("objective-c-cpp-output", Language::ObjC),
    ("objective-c++", Language::ObjCxx),
    ("objective-c++-header", Language::ObjCxx),
    ("objective-c++-cpp-output", Language::ObjCxx),
];

/// §6: extensions, compared exactly, and the language each means. `.c` is
/// C++ when `argv[0]` is a C++ driver ([`is_cxx_driver`]).
pub const EXTENSIONS: &[(&str, Language)] = &[
    ("c", Language::C),
    ("cc", Language::Cxx),
    ("cp", Language::Cxx),
    ("cpp", Language::Cxx),
    ("cxx", Language::Cxx),
    ("c++", Language::Cxx),
    ("C", Language::Cxx),
    ("CPP", Language::Cxx),
    ("cppm", Language::Cxx),
    ("ixx", Language::Cxx),
    ("ii", Language::Cxx),
    ("m", Language::ObjC),
    ("mm", Language::ObjCxx),
    ("M", Language::ObjCxx),
];

impl FrontEndCheck for ByExtension {
    fn check(&self, command: &Command, _main: &[u8]) -> Result<Language, Rejection> {
        let argv: Vec<String> =
            command.argv.iter().map(|a| String::from_utf8_lossy(a).into_owned()).collect();
        let Some((argv0, rest)) = argv.split_first() else {
            return Err(Rejection::UnsupportedLanguage("empty command line".into()));
        };
        let items = scan(rest).map_err(|option| Rejection::UnsupportedFlag(option.to_owned()))?;

        let mut language_name: Option<&str> = None;
        let mut input = None;
        for item in &items {
            match *item {
                Item::Input(i) => {
                    if input.is_some() {
                        return Err(Rejection::UnsupportedLanguage(
                            "the command has several inputs".into(),
                        ));
                    }
                    input = Some(i);
                }
                _ if input.is_some() => {}
                Item::OptionValue("-x" | "--language", value) => language_name = Some(value),
                Item::Option(option) => {
                    if let Some(value) = option.strip_prefix("--language=") {
                        language_name = Some(value);
                    } else if let Some(value) = option.strip_prefix("-x")
                        && !value.is_empty()
                    {
                        language_name = Some(value);
                    }
                }
                Item::OptionValue(..) | Item::Removed => {}
            }
        }
        let Some(input) = input else {
            return Err(Rejection::UnsupportedLanguage("the command has no input".into()));
        };

        if let Some(name) = language_name {
            return LANGUAGE_NAMES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, language)| *language)
                .ok_or_else(|| Rejection::UnsupportedLanguage(name.to_owned()));
        }

        let extension = Path::new(input).extension().and_then(|e| e.to_str()).unwrap_or("");
        if extension == "c" && is_cxx_driver(argv0) {
            return Ok(Language::Cxx);
        }
        EXTENSIONS.iter().find(|(e, _)| *e == extension).map(|(_, language)| *language).ok_or_else(
            || {
                Rejection::UnsupportedLanguage(if extension.is_empty() {
                    format!("input `{input}` has no extension")
                } else {
                    format!(".{extension}")
                })
            },
        )
    }
}

/// §6: the base name of `argv0`, after removing a trailing
/// `-<digits and dots>`, ends in `++` (`g++`, `clang++-17`, `c++-12.2`).
pub fn is_cxx_driver(argv0: &str) -> bool {
    let name = base_name(argv0);
    let name = match name.rsplit_once('-') {
        Some((stem, version))
            if !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.') =>
        {
            stem
        }
        _ => name,
    };
    name.ends_with("++")
}

/// Returns `Some(language)` iff Slip's own compilation-database command-line
/// rules (`spec/cdb.md` §4–§6, [`crate::normalise::scan`] and [`ByExtension`])
/// classify `entry` as a single-input compile of an unsupported language (for
/// example `.S` or `-x assembler-with-cpp`).
///
/// Fails toward keeping (`None`): malformed entries, unreadable response files,
/// unsupported compilers (`cl`/`clang-cl`), non-compile actions (`-E`, `-M`),
/// multi-input or zero-input commands, mismatched `file`/input names,
/// extensionless inputs without `-x`, and every C, C++, Objective-C, or
/// Objective-C++ entry return `None`.
pub fn unsupported_language_of_entry(entry: &crate::database::Entry) -> Option<String> {
    let arguments = crate::rsp::expand(Path::new(&entry.directory), &entry.arguments).ok()?;
    let mut first = 0;
    while first + 1 < arguments.len() && LAUNCHERS.contains(&base_name(&arguments[first])) {
        first += 1;
    }
    let argv0 = arguments.get(first)?;
    let kind = base_name(argv0).to_lowercase();
    let kind = kind.strip_suffix(".exe").unwrap_or(&kind);
    if UNSUPPORTED_COMPILERS.contains(&kind) {
        return None;
    }
    let items = scan(&arguments[first + 1..]).ok()?;
    let inputs: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::Input(input) => Some(*input),
            _ => None,
        })
        .collect();
    for item in &items {
        if let Item::Option(option) = item
            && (is_action(option) || (*option == VERBOSE && inputs.is_empty()))
        {
            return None;
        }
    }
    let [input] = inputs.as_slice() else { return None };
    if Path::new(&entry.file).file_name() != Path::new(input).file_name() {
        return None;
    }
    let mut argv = Vec::with_capacity(items.len() + 1);
    argv.push(argv0.as_bytes().to_vec());
    for item in &items {
        match item {
            Item::Removed => {}
            Item::Option(arg) | Item::Input(arg) => argv.push(arg.as_bytes().to_vec()),
            Item::OptionValue(option, value) => {
                argv.push(option.as_bytes().to_vec());
                argv.push(value.as_bytes().to_vec());
            }
        }
    }
    let command = Command { directory: entry.directory.as_bytes().to_vec(), argv, env: Vec::new() };
    match ByExtension.check(&command, b"") {
        Ok(_) | Err(Rejection::UnsupportedFlag(_)) => None,
        Err(Rejection::UnsupportedLanguage(detail)) => {
            if detail.starts_with("input ") {
                None
            } else {
                Some(detail)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::unsupported_language_of_entry;
    use crate::database::Entry;

    fn make(args: &[&str], file: &str) -> Entry {
        Entry {
            directory: "/c/build".to_owned(),
            file: file.to_owned(),
            arguments: args.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn wp481_unsupported_language_follows_cdb_s6() {
        // `-x` after the input has no effect: a.cpp is C++.
        assert_eq!(
            unsupported_language_of_entry(&make(
                &["c++", "-c", "/c/src/a.cpp", "-x", "assembler-with-cpp"],
                "/c/src/a.cpp",
            )),
            None
        );
        // `-x` as the value of `-Xclang` is not a language flag: b.cpp is C++.
        assert_eq!(
            unsupported_language_of_entry(&make(
                &["c++", "-Xclang", "-x", "-Xclang", "c++", "-c", "/c/src/b.cpp"],
                "/c/src/b.cpp",
            )),
            None
        );
        // Genuine assembly entries are classified as unsupported languages.
        assert_eq!(
            unsupported_language_of_entry(&make(&["cc", "-c", "/c/src/a.S"], "/c/src/a.S")),
            Some(".S".to_owned())
        );
        assert_eq!(
            unsupported_language_of_entry(&make(
                &["cc", "-x", "assembler-with-cpp", "-c", "/c/src/a.c"],
                "/c/src/a.c",
            )),
            Some("assembler-with-cpp".to_owned())
        );
        // `-x c++` before a `.S` input overrides to C++ (kept).
        assert_eq!(
            unsupported_language_of_entry(&make(
                &["c++", "-x", "c++", "-c", "/c/src/override.S"],
                "/c/src/override.S",
            )),
            None
        );
        // Unsupported compiler, action flag, extensionless input: kept.
        assert_eq!(
            unsupported_language_of_entry(&make(&["cl.exe", "/c", "/c/src/a.S"], "/c/src/a.S")),
            None
        );
        assert_eq!(
            unsupported_language_of_entry(&make(&["cc", "-E", "/c/src/a.S"], "/c/src/a.S")),
            None
        );
        assert_eq!(
            unsupported_language_of_entry(&make(&["cc", "-c", "/c/src/no_ext"], "/c/src/no_ext")),
            None
        );
    }
}
