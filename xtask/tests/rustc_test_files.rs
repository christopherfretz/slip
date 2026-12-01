//! The `kiln-emulation` lint's test modules against rustc's dep-info
//! (spec/harness.md §3.2; WP-219 fix round 3). One fixture workspace of
//! small crates, each a module shape, is built once with the `release`
//! step's own `cargo check` (`xtask::ci::RELEASE_CHECK`), and the gate's
//! cross-check (`xtask::lint::rustc_test_files::cross_check`) runs over
//! the dep-info it wrote. Each test reads its crate's part of that outcome.
//!
//! The shapes come from re-check c of WP-219 fix round 2 (repros (a) to (e),
//! MT-1 and OC-1's three over-checks; `.build/review-219/d/findings.md` in
//! the coordinator's workspace) and from this round's own variants (V1 to
//! V6). Where the lint's walk misses a shape, the test pins that the
//! cross-check names the file: rustc decides, and the walk does not chase it.

mod common;

use common::Fixture;
use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// A site line every fixture file that should be checked holds.
const SITE: &str = "// Decides [over.match.funcs] itself\n";

/// `(crate, Cargo.toml extra, [(path under the crate, text)])`.
type Krate = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CRATES: &[Krate] = &[
    // Control: a plain `#[cfg(test)] mod tests;`.
    (
        "control",
        "",
        &[
            ("src/lib.rs", "pub mod keys;\n#[cfg(test)]\nmod tests;\n"),
            ("src/keys.rs", SITE),
            ("src/tests.rs", SITE),
        ],
    ),
    // (a) An inline module in a function body: a block drops the file's
    // stem, so rustc loads `src/m/x.rs`.
    (
        "fnbody",
        "",
        &[
            ("src/lib.rs", "pub mod keys;\n#[cfg(test)]\n#[path = \"m/x.rs\"]\nmod t;\n"),
            (
                "src/keys.rs",
                "pub fn f() {\n    mod m {\n        #[path = \"x.rs\"]\n        pub mod y;\n    }\n}\n",
            ),
            ("src/m/x.rs", SITE),
        ],
    ),
    // (b) `cfg_attr(not(test), path)`: the production build loads `prod.rs`.
    (
        "cfgattr",
        "",
        &[
            (
                "src/lib.rs",
                "#[cfg_attr(not(test), path = \"prod.rs\")]\npub mod keys;\n#[cfg(test)]\n#[path = \"prod.rs\"]\nmod p;\n",
            ),
            ("src/prod.rs", SITE),
            ("src/keys.rs", "// the test build's `keys`\n"),
        ],
    ),
    // (c) `include!`.
    (
        "include",
        "",
        &[
            ("src/lib.rs", "include!(\"inc.rs\");\n#[cfg(test)]\nmod inc;\n"),
            ("src/inc.rs", "pub fn g() {}\n// Decides [over.match.funcs] itself\n"),
        ],
    ),
    // (d) A raw-identifier module.
    (
        "rawident",
        "",
        &[
            ("src/lib.rs", "pub mod r#async;\n#[cfg(test)]\n#[path = \"async.rs\"]\nmod a;\n"),
            ("src/async.rs", SITE),
        ],
    ),
    // (e) A module of the build script.
    (
        "buildrs",
        "",
        &[
            (
                "build.rs",
                "#[path = \"src/codegen.rs\"]\nmod generated;\nfn main() {\n    generated::g();\n}\n",
            ),
            ("src/lib.rs", "#[cfg(test)]\nmod codegen;\n"),
            ("src/codegen.rs", "pub fn g() {}\n// Decides [over.match.funcs] itself\n"),
        ],
    ),
    // MT-1: a file loaded by `#[path]` owns its directory.
    (
        "pathdir",
        "",
        &[
            (
                "src/lib.rs",
                "#[path = \"other/k.rs\"]\npub mod keys;\n#[cfg(test)]\n#[path = \"other/sub.rs\"]\nmod t;\n",
            ),
            ("src/other/k.rs", "pub mod sub;\n"),
            ("src/other/sub.rs", SITE),
        ],
    ),
    // OC-1: an inner `#![cfg(test)]`.
    (
        "innercfg",
        "",
        &[
            ("src/lib.rs", "mod helpers;\n"),
            ("src/helpers.rs", "#![cfg(test)]\nmod deep;\n// Decides [over.match.funcs] itself\n"),
            ("src/helpers/deep.rs", SITE),
        ],
    ),
    // OC-1: `cfg_attr(test, path)`.
    (
        "cfgattrtest",
        "",
        &[
            ("src/lib.rs", "#[cfg_attr(test, path = \"t.rs\")]\npub mod keys;\n"),
            ("src/keys.rs", "// production keys\n"),
            ("src/t.rs", SITE),
        ],
    ),
    // OC-1: `[lib] path`.
    (
        "libpath",
        "[lib]\npath = \"src/core.rs\"\n",
        &[("src/core.rs", "#[cfg(test)]\nmod t;\n"), ("src/t.rs", SITE)],
    ),
    // V1: a `mod` a macro expands to.
    (
        "macromod",
        "",
        &[
            (
                "src/lib.rs",
                "macro_rules! decl {\n    ($n:ident) => {\n        pub mod $n;\n    };\n}\ndecl!(made);\n\
                 #[cfg(test)]\n#[path = \"made.rs\"]\nmod g;\n",
            ),
            ("src/made.rs", SITE),
        ],
    ),
    // V2: an inline module in a `const _` block, as (a).
    (
        "constblock",
        "",
        &[
            ("src/lib.rs", "pub mod keys;\n#[cfg(test)]\n#[path = \"m/x.rs\"]\nmod t;\n"),
            (
                "src/keys.rs",
                "const _: () = {\n    mod m {\n        #[path = \"x.rs\"]\n        mod y;\n    }\n};\n",
            ),
            ("src/m/x.rs", SITE),
        ],
    ),
    // V3: a binary whose root `[[bin]] path` names.
    (
        "binpath",
        "[[bin]]\nname = \"tool\"\npath = \"src/tools/tool.rs\"\n",
        &[
            ("src/lib.rs", "#[cfg(test)]\n#[path = \"tools/helper.rs\"]\nmod h;\n"),
            ("src/tools/tool.rs", "mod helper;\nfn main() {\n    helper::h();\n}\n"),
            ("src/tools/helper.rs", "pub fn h() {}\n// Decides [over.match.funcs] itself\n"),
        ],
    ),
    // V4: an example that loads a file under `src/`.
    (
        "example",
        "",
        &[
            (
                "examples/e.rs",
                "#[path = \"../src/ex.rs\"]\nmod ex;\nfn main() {\n    ex::e();\n}\n",
            ),
            ("src/lib.rs", "#[cfg(test)]\nmod ex;\n"),
            ("src/ex.rs", "pub fn e() {}\n// Decides [over.match.funcs] itself\n"),
        ],
    ),
    // V5 (ruling (f)): a production module under a `tests/` directory.
    ("testsdir", "", &[("src/lib.rs", "pub mod tests;\n"), ("src/tests/mod.rs", SITE)]),
    // V6: a `#[path]` that climbs out of a nested module's directory.
    (
        "dotdot",
        "",
        &[
            ("src/lib.rs", "pub mod a;\n#[cfg(test)]\n#[path = \"c.rs\"]\nmod t;\n"),
            ("src/a.rs", "pub mod b;\n"),
            ("src/a/b.rs", "#[path = \"../c.rs\"]\npub mod c;\n"),
            ("src/c.rs", SITE),
        ],
    ),
];

/// What the build and the cross-check gave.
struct Outcome {
    /// The cross-check's violations, by file.
    violations: BTreeMap<String, String>,
    /// The test files by rustc.
    rustc: BTreeSet<String>,
    /// The test files by the lint's walk.
    lint: BTreeSet<String>,
    /// The files with a `kiln-emulation` site (the lint over the fixture,
    /// with no baseline).
    sites: BTreeSet<String>,
}

fn outcome() -> &'static Outcome {
    static OUTCOME: OnceLock<Outcome> = OnceLock::new();
    OUTCOME.get_or_init(|| {
        let f = Fixture::empty("rustc-test-files");
        let target = Fixture::empty("rustc-test-files-target");
        f.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n");
        for (name, extra, files) in CRATES {
            f.write(
                &format!("crates/{name}/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
                     publish = false\n{extra}"
                ),
            );
            for (path, text) in *files {
                f.write(&format!("crates/{name}/{path}"), text);
            }
        }
        let out = Command::new(xtask::ci::cargo())
            .args(xtask::ci::RELEASE_CHECK)
            .arg("--offline")
            .arg("--target-dir")
            .arg(target.root())
            .current_dir(f.root())
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET")
            .stdin(Stdio::null())
            .output()
            .expect("cargo runs");
        let stream = String::from_utf8(out.stdout).expect("UTF-8");
        assert!(out.status.success(), "{}\n{stream}", String::from_utf8_lossy(&out.stderr));
        let repo = xtask::repo::Repo::open(f.root()).expect("repo");
        let c = xtask::lint::rustc_test_files::cross_check(&repo, &stream).expect("cross-check");
        let violations = c.violations.iter().map(|v| (v.path.clone(), v.message.clone())).collect();
        let sites = xtask::lint::run(f.root())
            .expect("lint")
            .into_iter()
            .filter(|v| v.lint == "kiln-emulation" && v.line.is_some())
            .map(|v| v.path)
            .collect();
        Outcome { violations, rustc: c.rustc, lint: c.lint, sites }
    })
}

/// The cross-check's violation on `file`, if any.
fn violation(file: &str) -> Option<&'static str> {
    outcome().violations.get(file).map(String::as_str)
}

/// `file` is production code by rustc, the lint's walk leaves it out, and
/// the cross-check names it (a production file treated as test code), with
/// `unit` among the units it says compile it.
fn production_exempted(file: &str, unit: &str) {
    let o = outcome();
    assert!(!o.rustc.contains(file), "rustc: {file} is production code");
    assert!(
        o.lint.contains(file),
        "the walk leaves {file} out (if it now follows the shape, drop this pin)"
    );
    let v =
        violation(file).unwrap_or_else(|| panic!("no violation names {file}: {:#?}", o.violations));
    assert!(v.starts_with("the lint leaves this file out as a test module, but by rustc's dep-info it is not test code"), "{v}");
    assert!(v.contains(unit), "{v}");
}

/// `file` is test code by rustc, the lint's walk checks it, and the
/// cross-check names it (a test file treated as production code).
fn test_checked(file: &str) {
    let o = outcome();
    assert!(o.rustc.contains(file), "rustc: {file} is test code");
    assert!(!o.lint.contains(file), "the walk checks {file}");
    let v =
        violation(file).unwrap_or_else(|| panic!("no violation names {file}: {:#?}", o.violations));
    assert!(v.starts_with("by rustc's dep-info this file is test code (only "), "{v}");
}

/// The two answers agree on every file of `krate`.
fn agree(krate: &str) {
    let o = outcome();
    let prefix = format!("crates/{krate}/");
    let v: Vec<_> = o.violations.keys().filter(|f| f.starts_with(&prefix)).collect();
    assert!(v.is_empty(), "{v:?}: {:#?}", o.violations);
}

// The whole outcome: exactly these files disagree, and every crate root is
// compiled by some unit.
#[test]
fn the_cross_check_names_exactly_the_files_the_walk_gets_wrong() {
    let got: Vec<&str> = outcome().violations.keys().map(String::as_str).collect();
    assert_eq!(
        got,
        [
            "crates/binpath/src/tools/helper.rs",
            "crates/buildrs/src/codegen.rs",
            "crates/cfgattr/src/keys.rs",
            "crates/cfgattr/src/prod.rs",
            "crates/cfgattrtest/src/t.rs",
            "crates/constblock/src/m/x.rs",
            "crates/example/src/ex.rs",
            "crates/fnbody/src/m/x.rs",
            "crates/include/src/inc.rs",
            "crates/libpath/src/t.rs",
            "crates/macromod/src/made.rs",
            "crates/rawident/src/async.rs",
        ]
    );
}

#[test]
fn a_cfg_test_module_is_test_code_by_both() {
    agree("control");
    assert!(outcome().rustc.contains("crates/control/src/tests.rs"));
    assert!(outcome().lint.contains("crates/control/src/tests.rs"));
    assert!(outcome().sites.contains("crates/control/src/keys.rs"));
    assert!(!outcome().sites.contains("crates/control/src/tests.rs"));
}

// (a)
#[test]
fn inline_module_in_a_fn_body_skips_the_stem() {
    production_exempted("crates/fnbody/src/m/x.rs", "fnbody: lib `fnbody`");
}

// (b)
#[test]
fn cfg_attr_path_is_production() {
    production_exempted("crates/cfgattr/src/prod.rs", "cfgattr: lib `cfgattr`");
    // And the other way round: `keys.rs` is the test build's module only.
    test_checked("crates/cfgattr/src/keys.rs");
}

// (c)
#[test]
fn include_is_production() {
    production_exempted("crates/include/src/inc.rs", "include: lib `include`");
}

// (d)
#[test]
fn raw_identifier_module_is_production() {
    production_exempted("crates/rawident/src/async.rs", "rawident: lib `rawident`");
}

// (e)
#[test]
fn build_script_module_is_production() {
    production_exempted(
        "crates/buildrs/src/codegen.rs",
        "buildrs: custom-build `build-script-build`",
    );
}

// MT-1: kills mutant XS4 (a `#[path]`-loaded file no longer owns its
// directory, so the walk misses `other/sub.rs` and leaves it out).
#[test]
fn a_path_loaded_file_owns_its_directory() {
    agree("pathdir");
    assert!(!outcome().lint.contains("crates/pathdir/src/other/sub.rs"));
    assert!(outcome().sites.contains("crates/pathdir/src/other/sub.rs"));
}

// OC-1: rustc reads a file with an inner `#![cfg(test)]` in every build
// (its dep-info lists it), but compiles nothing of it outside `--test`. The
// lint checks the file and skips all of its lines, and the modules it
// declares are test code by both.
#[test]
fn inner_cfg_test_file_is_test_code() {
    agree("innercfg");
    assert!(!outcome().rustc.contains("crates/innercfg/src/helpers.rs"));
    assert!(outcome().rustc.contains("crates/innercfg/src/helpers/deep.rs"));
    assert!(
        !outcome().sites.iter().any(|s| s.starts_with("crates/innercfg/")),
        "{:?}",
        outcome().sites
    );
}

// OC-1: `cfg_attr(test, path)` (an over-check the walk does not follow).
#[test]
fn cfg_attr_test_path_is_a_test_module() {
    test_checked("crates/cfgattrtest/src/t.rs");
}

// OC-1: `[lib] path` (the walk starts only from the roots Cargo finds by
// itself).
#[test]
fn lib_path_root_is_followed_by_rustc() {
    test_checked("crates/libpath/src/t.rs");
}

// V1
#[test]
fn a_mod_a_macro_expands_to_is_production() {
    production_exempted("crates/macromod/src/made.rs", "macromod: lib `macromod`");
}

// V2
#[test]
fn inline_module_in_a_const_block_skips_the_stem() {
    production_exempted("crates/constblock/src/m/x.rs", "constblock: lib `constblock`");
}

// V3
#[test]
fn a_bin_path_root_is_production() {
    production_exempted("crates/binpath/src/tools/helper.rs", "binpath: bin `tool`");
}

// V4: an example is not test code, so what it compiles is checked.
#[test]
fn a_file_an_example_loads_is_not_test_code() {
    production_exempted("crates/example/src/ex.rs", "example: example `e`");
}

// V5, ruling (f): a production file under a `tests/` directory is checked;
// directory names never decide.
#[test]
fn a_production_file_under_a_tests_directory_is_checked() {
    agree("testsdir");
    assert!(outcome().sites.contains("crates/testsdir/src/tests/mod.rs"));
}

// V6
#[test]
fn a_path_that_climbs_out_of_a_nested_module_resolves() {
    agree("dotdot");
    assert!(outcome().sites.contains("crates/dotdot/src/c.rs"));
}
