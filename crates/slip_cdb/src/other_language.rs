//! Refused commands whose source is not C++ (`spec/cdb.md` §6.3, WP-710,
//! WP-453). The front end refuses them, some by their extension, some by a
//! flag it does not know. Their sources hold no name that a change of C++
//! code moves, so they are excluded under a reason of their own.
//!
//! The languages are a positive list: Fortran, C and assembler. What is not on
//! it (an unknown extension, an unknown `-x`, Objective-C) may hold C++ or be
//! C++ by another name, and keeps the reason it was refused for.

use std::path::Path;

use slip_model::{ASSEMBLER, C, FORTRAN, FORTRAN_PREPROCESSED, Language};

use crate::check::{EXTENSIONS, LANGUAGE_NAMES, is_cxx_driver};
use crate::database::Entry;
use crate::normalise::{Item, LAUNCHERS, UNSUPPORTED_COMPILERS, base_name, scan};
use crate::rsp;

/// §6.3: extensions of Fortran, compared exactly.
pub const FORTRAN_EXTENSIONS: &[&str] = &["f", "for", "ftn", "f77", "f90", "f95", "f03", "f08"];

/// §6.3: extensions of Fortran that the compiler preprocesses.
pub const FORTRAN_PREPROCESSED_EXTENSIONS: &[&str] =
    &["F", "FOR", "FTN", "fpp", "FPP", "F77", "F90", "F95", "F03", "F08"];

/// §6.3: `-x` values of Fortran, and those that the compiler preprocesses.
pub const FORTRAN_NAMES: &[&str] = &["f77", "f95"];
pub const FORTRAN_PREPROCESSED_NAMES: &[&str] = &["f77-cpp-input", "f95-cpp-input"];

/// §6.3: options that turn the preprocessor on.
pub const FORTRAN_PREPROCESS_OPTIONS: &[&str] = &["-cpp", "-fpp"];

/// §6.3: extensions of assembler, and its `-x` values. A command whose one
/// input is a `.s`, `.S` or `.asm` is `not_a_compile` before this is asked.
pub const ASSEMBLER_EXTENSIONS: &[&str] = &["s", "S", "sx", "asm"];
pub const ASSEMBLER_NAMES: &[&str] = &["assembler", "assembler-with-cpp"];

/// The `detail` of the exclusion when `entry`, which the front end refuses,
/// compiles a source of another language: every input is one, and `file`
/// names one of them.
pub(crate) fn of(entry: &Entry) -> Option<&'static str> {
    let directory = Path::new(&entry.directory);
    let arguments = rsp::expand(directory, &entry.arguments).ok()?;
    let launchers = arguments.iter().take_while(|a| LAUNCHERS.contains(&base_name(a))).count();
    let (argv0, rest) = arguments.get(launchers..)?.split_first()?;
    let compiler = base_name(argv0).to_lowercase();
    // Its options begin with `/`, so nothing here can be read off them.
    if UNSUPPORTED_COMPILERS.contains(&compiler.strip_suffix(".exe").unwrap_or(&compiler)) {
        return None;
    }

    let mut cxx_driver = is_cxx_driver(argv0);
    let (mut name, mut language, mut named) = (None, None, false);
    let mut preprocess = false;
    for item in scan(rest).ok()? {
        match item {
            Item::OptionValue("-x" | "--language", value) => name = Some(value),
            Item::Option(option) => {
                let joined = option.strip_prefix("--language=");
                let joined = joined.or_else(|| option.strip_prefix("-x"));
                name = joined.or(name);
                cxx_driver |= option == "--driver-mode=g++";
                preprocess |= FORTRAN_PREPROCESS_OPTIONS.contains(&option);
            }
            Item::Input(input) => {
                let path = directory.join(input);
                let extension = Path::new(input).extension().and_then(|e| e.to_str());
                // The directory after `-J`, which the scan reads as an input.
                let source = input == "-" || extension.is_some() || path.is_file();
                if !source || path.is_dir() {
                    continue;
                }
                let this = language_of(name, extension, cxx_driver)?;
                language = Some(match language {
                    None => this,
                    Some(before) if before == this => this,
                    Some(FORTRAN | FORTRAN_PREPROCESSED) if this.starts_with(FORTRAN) => {
                        FORTRAN_PREPROCESSED
                    }
                    Some(_) => return None,
                });
                named |= same_file(directory, input, &entry.file);
            }
            Item::OptionValue(..) | Item::Removed | Item::Output(_) => {}
        }
    }
    let language = language.filter(|_| named)?;
    Some(if language == FORTRAN && preprocess { FORTRAN_PREPROCESSED } else { language })
}

/// The language of one input, as its `detail`. `None`: it may hold C++.
fn language_of(
    name: Option<&str>,
    extension: Option<&str>,
    cxx_driver: bool,
) -> Option<&'static str> {
    if let Some(preprocessed) = fortran(name, extension) {
        return Some(if preprocessed { FORTRAN_PREPROCESSED } else { FORTRAN });
    }
    let (assembler, c) = match name {
        Some(name) => (
            ASSEMBLER_NAMES.contains(&name),
            LANGUAGE_NAMES.iter().any(|&(n, l)| n == name && l == Language::C),
        ),
        // A C++ driver compiles a `.c` as C++ (§6).
        None => (ASSEMBLER_EXTENSIONS.contains(&extension?), extension == Some("c") && !cxx_driver),
    };
    if c { Some(C) } else { assembler.then_some(ASSEMBLER) }
}

/// Is this input of Fortran preprocessed? `None`: it is not known to be
/// Fortran.
fn fortran(name: Option<&str>, extension: Option<&str>) -> Option<bool> {
    let (plain, preprocessed, word) = match name {
        Some(name) => (FORTRAN_NAMES, FORTRAN_PREPROCESSED_NAMES, name),
        None => (FORTRAN_EXTENSIONS, FORTRAN_PREPROCESSED_EXTENSIONS, extension?),
    };
    debug_assert!(!EXTENSIONS.iter().any(|(e, _)| plain.contains(e) || preprocessed.contains(e)));
    if plain.contains(&word) { Some(false) } else { preprocessed.contains(&word).then_some(true) }
}

/// The input and the entry's `file` are one file. The build may not have
/// made it yet, so equal spellings do too.
fn same_file(directory: &Path, input: &str, file: &str) -> bool {
    let (input, file) = (directory.join(input), directory.join(file));
    input == file
        || slip_spelling::real_path(&input)
            .is_ok_and(|i| slip_spelling::real_path(&file).is_ok_and(|f| f == i))
}
