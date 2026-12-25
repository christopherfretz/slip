//! Commands whose source is no C, C++ or Objective-C(++) (`spec/cdb.md`
//! §6.3, WP-710). The front end refuses them, some by their extension, some
//! by a flag it does not know. Their sources hold no name that a change of
//! C++ code moves, so they are excluded under a reason of their own.
//!
//! The languages are a positive list: today Fortran. What is not on it (an
//! unknown extension, an unknown `-x`) may be C++ by another name and keeps
//! the reason it was refused for.

use std::path::Path;

use slip_model::{FORTRAN, FORTRAN_PREPROCESSED};

use crate::check::EXTENSIONS;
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

    let (mut name, mut preprocessed, mut named) = (None, false, false);
    for item in scan(rest).ok()? {
        match item {
            Item::OptionValue("-x" | "--language", value) => name = Some(value),
            Item::Option(option) => {
                let joined = option.strip_prefix("--language=");
                let joined = joined.or_else(|| option.strip_prefix("-x"));
                name = joined.or(name);
                preprocessed |= FORTRAN_PREPROCESS_OPTIONS.contains(&option);
            }
            Item::Input(input) => {
                let path = directory.join(input);
                let extension = Path::new(input).extension().and_then(|e| e.to_str());
                // The directory after `-J`, which the scan reads as an input.
                let source = input == "-" || extension.is_some() || path.is_file();
                if !source || path.is_dir() {
                    continue;
                }
                preprocessed |= fortran(name, extension)?;
                named |= same_file(directory, input, &entry.file);
            }
            Item::OptionValue(..) | Item::Removed | Item::Output(_) => {}
        }
    }
    named.then_some(if preprocessed { FORTRAN_PREPROCESSED } else { FORTRAN })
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
