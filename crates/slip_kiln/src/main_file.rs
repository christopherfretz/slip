//! Whether another translation unit can see the main file (`spec/verify.md`
//! §8, `pattern_accepted`, the main-file exemption; WP-189 fix round 4).
//!
//! The exemption rests on one premise: no other translation unit can
//! include or import the main file, so a site written there is instantiated
//! only in this unit. It is granted only when Kiln's facts say so, and
//! refused when they do not or cannot (fail closed):
//!
//! - the job compiles the input as a header or a header unit (Kiln's
//!   `Args::is_header_input`: `-x c-header`, `-x c++-header` in either
//!   spelling, a header extension without `-x`; `Args::header_unit_of`,
//!   `-fmodule-header`), precompiles it (`--precompile`), or emits a PCH
//!   (`-emit-pch`), or it writes a module file (`-fmodule-output`), or the
//!   input is `-x c++-module`;
//! - the main file is a module interface unit, a partition (interface or
//!   implementation) or a header unit, by the module declaration Kiln's sema
//!   recorded (`ModuleTable::units[0]`, `UnitKind`). A plain `module m;`
//!   implementation unit cannot be imported and keeps the exemption;
//! - the main file's path, as the command names it or as its real path
//!   (a symbolic link resolved), has no known source extension
//!   ([`SOURCE_EXTENSIONS`]): a header extension, a module-interface
//!   extension, no extension at all. Any path not known is refused.
//!
//! What remains (spec §8): a translation unit outside the compilation
//! database that `#include`s the `.cpp`.

use kiln_driver::args::{Action, Args, SourceType};

use crate::kiln::ast::modules::UnitKind;

/// The extensions of a main file the exemption is granted for: clang's C++
/// source extensions (case-sensitive: `.C` is C++, `.CPP` is not listed).
pub const SOURCE_EXTENSIONS: [&str; 6] = ["cpp", "cc", "cxx", "c++", "cp", "C"];

/// The module-interface extensions, named apart in the reason only (they are
/// not source extensions either).
const MODULE_EXTENSIONS: [&str; 4] = ["cppm", "ixx", "mpp", "cxxm"];

/// Why the job may make the main file visible to another unit, by its
/// driver options alone; `None` when they do not. Fails closed on a job that
/// is not one input.
pub(crate) fn compiled_as(args: &Args) -> Option<&'static str> {
    let [input] = args.inputs.as_slice() else {
        return Some("the job does not have exactly one input");
    };
    if args.header_unit_of(input).is_some()
        || args.header_unit_main.is_some()
        || args.module_header.is_some()
    {
        return Some("the main file is compiled as a header unit");
    }
    if args.is_header_input(input) {
        return Some("the main file is compiled as a header");
    }
    if args.precompile || args.action == Action::Precompile {
        return Some("the main file is precompiled (--precompile)");
    }
    if args.pch.emit || args.pch.header_main {
        return Some("the job emits a precompiled header");
    }
    if args.module_output.is_some() {
        return Some("the job writes a module file (-fmodule-output)");
    }
    if input.source_type == Some(SourceType::Module) {
        return Some("the main file is compiled as a module unit (-x c++-module)");
    }
    None
}

/// The main file's path as the job names it, when the job's options do not
/// expose it ([`compiled_as`]); else why they do.
pub(crate) fn given_main(args: &Args) -> Result<Vec<u8>, &'static str> {
    match (compiled_as(args), args.inputs.as_slice()) {
        (Some(why), _) => Err(why),
        (None, [input]) => Ok(input.path.as_bytes().to_vec()),
        (None, _) => Err("the job does not have exactly one input"),
    }
}

/// Why the main file may be seen by another unit, by its paths and its
/// module declaration; `None` when neither says so. `paths` are the main
/// file's names (as given, real); an empty list is unknown and refused.
pub(crate) fn exposed_by(paths: &[&[u8]], kind: UnitKind) -> Option<&'static str> {
    match kind {
        UnitKind::NonModule | UnitKind::Implementation => {}
        UnitKind::Interface | UnitKind::PartitionInterface => {
            return Some("the main file is a module interface unit");
        }
        UnitKind::PartitionImplementation => {
            return Some("the main file is a module partition");
        }
        UnitKind::Header => return Some("the main file is a header unit"),
    }
    if paths.is_empty() {
        return Some("the main file's path is not known");
    }
    for path in paths {
        match extension(path) {
            Some(e) if SOURCE_EXTENSIONS.iter().any(|s| s.as_bytes() == e) => {}
            Some(e) if MODULE_EXTENSIONS.iter().any(|s| s.as_bytes() == e) => {
                return Some("the main file has a module-interface extension");
            }
            _ => return Some("the main file has no source extension"),
        }
    }
    None
}

/// The unit's kind by its module declaration (unit 0): `NonModule` when
/// modules were never active (no module declaration could be seen).
pub(crate) fn main_kind(ast: &crate::kiln::ast::Ast) -> UnitKind {
    ast.modules.units.first().map_or(UnitKind::NonModule, |u| u.kind)
}

/// The extension of the last component of `path` (`/`-separated), as
/// `Path::extension`: `None` without a dot, or when the only dot starts
/// the name (`.cpp` has none).
fn extension(path: &[u8]) -> Option<&[u8]> {
    let base = path.rsplit(|&b| b == b'/').next()?;
    let dot = base.iter().rposition(|&b| b == b'.')?;
    (dot > 0).then(|| &base[dot + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    fn why(words: &[&str]) -> Option<&'static str> {
        compiled_as(&Args::parse_as("c++", &line(words)))
    }

    #[test]
    fn header_and_module_compiles_are_exposed() {
        assert_eq!(why(&["-std=c++20", "-fsyntax-only", "a.cpp"]), None);
        assert_eq!(why(&["-std=c++20", "-fsyntax-only", "-x", "c++", "a.cpp"]), None);
        assert_eq!(why(&["-std=c++20", "-fsyntax-only", "m.cppm"]), None, "by extension below");
        for words in [
            &["-x", "c++-header", "foo.h"][..],
            &["-xc++-header", "foo.h"],
            &["-x", "c-header", "foo.h"],
            &["-x", "c++-header", "foo.cpp"],
            &["-x", "c++-header", "foo.h", "-o", "foo.h.pch"],
            &["foo.h"],
            &["foo.hpp"],
            &["-Xclang", "-emit-pch", "foo.cpp"],
            &["--precompile", "m.cpp"],
            &["-x", "c++-module", "m.cpp"],
            &["-fmodule-header", "foo.h"],
            &["-x", "c++-user-header", "foo.h"],
            &["-fmodule-output", "m.cpp"],
            &["a.cpp", "b.cpp"],
        ] {
            let mut w = vec!["-std=c++20", "-fsyntax-only"];
            w.extend_from_slice(words);
            assert!(why(&w).is_some(), "{w:?} must be exposed");
        }
    }

    #[test]
    fn paths_and_kinds() {
        let ok = |p: &[&[u8]]| exposed_by(p, UnitKind::NonModule).is_none();
        for p in ["a.cpp", "d/a.cc", "a.cxx", "a.c++", "a.cp", "a.C", "x.y/a.cpp"] {
            assert!(ok(&[p.as_bytes()]), "{p}");
        }
        for p in [
            "a.h", "a.hh", "a.hpp", "a.hxx", "a.inc", "a.ipp", "a.tcc", "a", "d.cpp/a", "a.CPP",
            ".cpp", "a.", "m.cppm", "m.ixx", "m.mpp", "m.cxxm", "a.c", "a.ii",
        ] {
            assert!(!ok(&[p.as_bytes()]), "{p}");
        }
        assert!(!ok(&[b"a.cpp", b"/real/a.h"]), "a symlink to a header");
        assert!(!ok(&[]), "unknown path");
        assert!(exposed_by(&[b"a.cpp"], UnitKind::Implementation).is_none());
        for k in [
            UnitKind::Interface,
            UnitKind::PartitionInterface,
            UnitKind::PartitionImplementation,
            UnitKind::Header,
        ] {
            assert!(exposed_by(&[b"a.cpp"], k).is_some(), "{k:?}");
        }
    }
}
