//! The meter's boundary is a type (`spec/harness.md` §3.3, designs 265r and
//! 265r2):
//! the uncounted reads found by WP-235 and WP-265's reviews, written outside
//! the two kernels, do not compile. Each model of `tests/metered/` is
//! compiled by `rustc` (`$RUSTC`, else `rustc` on `PATH`) beside the two
//! committed kernel files and stand-ins for the Kiln types (`stubs.rs`), and
//! rustc's errors, as `(file, line, code)`, must be exactly the model's
//! marks:
//! - `//~ E0616` at the end of a line: that line fails with that code;
//! - `//@ kernel-call E0308` in the header: kernel B's own call of
//!   `crate::inclusions::build(` fails with that code;
//! - `//@ self E0428`: one error with that code somewhere in the model
//!   (`E----`: an error without a code).
//!
//! `ok.rs` and `ok_digest.rs` are the positive controls: the counted
//! spellings compile with `-D warnings`, and their assertions on the step
//! counts hold. The last test asks cargo what manifests mean (§3.2,
//! clauses 6 and 7) for the workspace of `CARGO_FACTS`.

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use common::{Fixture, KERNEL_A, KERNEL_B};

/// The models, by name, as committed.
const MODELS: &[(&str, &str)] = &[
    ("stubs.rs", include_str!("metered/stubs.rs")),
    ("evil.rs", include_str!("metered/evil.rs")),
    ("refused_reads.rs", include_str!("metered/refused_reads.rs")),
    ("refused_patterns.rs", include_str!("metered/refused_patterns.rs")),
    ("refused_index.rs", include_str!("metered/refused_index.rs")),
    ("sig_alias.rs", include_str!("metered/sig_alias.rs")),
    ("sig_generic.rs", include_str!("metered/sig_generic.rs")),
    ("sig_generic_where.rs", include_str!("metered/sig_generic_where.rs")),
    ("sig_impl_trait.rs", include_str!("metered/sig_impl_trait.rs")),
    ("sig_extra_param.rs", include_str!("metered/sig_extra_param.rs")),
    ("mount_twice.rs", include_str!("metered/mount_twice.rs")),
    ("mount_both/lib.rs", include_str!("metered/mount_both/lib.rs")),
    ("mount_both/metered.rs", include_str!("metered/mount_both/metered.rs")),
    ("mount_both/metered/mod.rs", include_str!("metered/mount_both/metered/mod.rs")),
    ("extern_macro.rs", include_str!("metered/extern_macro.rs")),
    ("smuggle_borrow.rs", include_str!("metered/smuggle_borrow.rs")),
    ("ok.rs", include_str!("metered/ok.rs")),
    ("ok_digest.rs", include_str!("metered/ok_digest.rs")),
    ("refused_store.rs", include_str!("metered/refused_store.rs")),
    ("refused_store_names.rs", include_str!("metered/refused_store_names.rs")),
    ("refused_buffer.rs", include_str!("metered/refused_buffer.rs")),
    ("second_mount.rs", include_str!("metered/second_mount.rs")),
];

/// One error: file, line (`None`: anywhere in the file) and code (`E----`
/// for an error without one).
type Error = (String, Option<usize>, String);

/// A directory holding the models and the committed kernels under the
/// names the models mount them by.
fn workdir(tag: &str) -> Fixture {
    let f = Fixture::empty(&format!("metered-boundary-{tag}"));
    for (name, text) in MODELS {
        f.write(name, text);
    }
    f.write("kernel_digest.rs", KERNEL_A);
    f.write("kernel_record.rs", KERNEL_B);
    f
}

fn rustc(dir: &Path) -> Command {
    let mut c = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    c.current_dir(dir).args(["--edition", "2024", "--error-format=short", "--out-dir", "out"]);
    c
}

/// The line of kernel B's call of `crate::inclusions::build(`.
fn kernel_call_line() -> usize {
    let lines: Vec<usize> = KERNEL_B
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("crate::inclusions::build("))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(lines.len(), 1, "kernel B calls `build` once: {lines:?}");
    lines[0]
}

/// The marks of model `name` holding `text`.
fn marks(name: &str, text: &str) -> BTreeSet<Error> {
    let mut want = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        if !line.trim_start().starts_with("//")
            && let Some((_, code)) = line.rsplit_once("//~ ")
        {
            want.insert((name.to_owned(), Some(i + 1), code.trim().to_owned()));
        }
        if let Some(code) = line.strip_prefix("//@ kernel-call ") {
            want.insert((
                "kernel_record.rs".to_owned(),
                Some(kernel_call_line()),
                code.trim().to_owned(),
            ));
        }
        if let Some(code) = line.strip_prefix("//@ self ") {
            want.insert((name.to_owned(), None, code.trim().to_owned()));
        }
    }
    want
}

/// rustc's errors in `stderr` (short format), `(file, line, code)`.
fn errors(stderr: &str) -> BTreeSet<Error> {
    let mut got = BTreeSet::new();
    for line in stderr.lines() {
        let mut parts = line.splitn(4, ':');
        let (Some(file), Some(n), Some(_col), Some(rest)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else { continue };
        let Some(rest) = rest.trim_start().strip_prefix("error") else { continue };
        let code = rest
            .strip_prefix('[')
            .and_then(|r| r.split_once(']'))
            .map_or("E----", |(code, _)| code);
        got.insert((file.to_owned(), Some(n), code.to_owned()));
    }
    got
}

/// Whether rustc's errors are exactly the marks: `Err` names what differs.
/// A mark without a line matches any error of its file with its code.
fn verdict(want: &BTreeSet<Error>, got: &BTreeSet<Error>) -> Result<(), String> {
    let anywhere: BTreeSet<(&str, &str)> = want
        .iter()
        .filter(|(_, n, _)| n.is_none())
        .map(|(f, _, c)| (f.as_str(), c.as_str()))
        .collect();
    let got: BTreeSet<Error> = got
        .iter()
        .map(|(f, n, c)| {
            if anywhere.contains(&(f.as_str(), c.as_str())) {
                (f.clone(), None, c.clone())
            } else {
                (f.clone(), *n, c.clone())
            }
        })
        .collect();
    if want.is_empty() || &got != want {
        let only_rustc: Vec<_> = got.difference(want).collect();
        let only_marks: Vec<_> = want.difference(&got).collect();
        return Err(format!("only rustc: {only_rustc:?}; only marks: {only_marks:?}"));
    }
    Ok(())
}

/// The model that needs the stand-in crate `evil`.
const NEEDS_EVIL: &str = "extern_macro.rs";

/// Compiles model `name` to metadata and returns its errors and rustc's
/// stderr.
fn compile(dir: &Path, name: &str) -> (BTreeSet<Error>, String) {
    let mut c = rustc(dir);
    c.arg("--emit=metadata");
    if name == NEEDS_EVIL {
        let ok = rustc(dir)
            .args(["--crate-type", "rlib", "--crate-name", "evil", "evil.rs"])
            .status()
            .expect("rustc runs");
        assert!(ok.success(), "the stand-in crate `evil` builds");
        c.args(["--extern", "evil=out/libevil.rlib"]);
    }
    let out = c.arg(name).output().expect("rustc runs ($RUSTC, else `rustc` on PATH)");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "{name} compiles; it must be refused:\n{stderr}");
    (errors(&stderr), stderr)
}

/// Compiles each model and checks its errors against its marks.
fn refused_as_marked(tag: &str, models: &[&str]) {
    let f = workdir(tag);
    for &name in models {
        let text = MODELS.iter().find(|(n, _)| *n == name).expect("a model").1;
        let (got, stderr) = compile(f.root(), name);
        if let Err(e) = verdict(&marks(name, text), &got) {
            panic!("{name}: {e}\nrustc:\n{stderr}");
        }
    }
}

// WP-265 FR2 (design 265r closure table): every spelling found of an
// uncounted read written outside a kernel is a compile error at its line:
// fields (Y5, Z1, N12, E5b, E7, R2, N6), borrowing traits under any alias
// (Z5, R1, E1b, E6, v6a to v6c, WA-c), inherent impls (Y1, v13a), the
// iterators' slices (v7b), ranges by index (N4), derive-like reads (N7),
// destructuring and forged views (E5c, v8, v15 to v17).
#[test]
fn wp265_outside_reads_do_not_compile() {
    refused_as_marked("reads", &["refused_reads.rs", "refused_patterns.rs", "refused_index.rs"]);
}

// M-marks: the harness accepts no error the marks do not name. A model with
// one mark removed fails the comparison, naming the unmarked line; so does
// a mark rustc does not report, and a model with no marks at all.
#[test]
fn wp265_the_harness_holds_rustc_to_the_marks() {
    let text = MODELS.iter().find(|(n, _)| *n == "refused_index.rs").expect("a model").1;
    let f = workdir("marks");
    let (got, stderr) = compile(f.root(), "refused_index.rs");
    let want = marks("refused_index.rs", text);
    assert_eq!(verdict(&want, &got), Ok(()), "{stderr}");
    let unmarked = text.replace("a[0] //~ E0608", "a[0]");
    assert_ne!(unmarked, text, "the mark is removed");
    let e = verdict(&marks("refused_index.rs", &unmarked), &got).expect_err("an unmarked error");
    assert!(e.contains("only rustc: [(\"refused_index.rs\", Some(10), \"E0608\")]"), "{e}");
    let remarked = text.replace("a[0] //~ E0608", "a[0] //~ E0616");
    assert!(verdict(&marks("refused_index.rs", &remarked), &got).is_err(), "a wrong code");
    let extra = BTreeSet::from([("refused_index.rs".to_owned(), Some(3), "E0608".to_owned())]);
    let more: BTreeSet<Error> = want.union(&extra).cloned().collect();
    assert!(verdict(&more, &got).is_err(), "a mark rustc does not report");
    assert!(verdict(&BTreeSet::new(), &got).is_err(), "no marks");
}

// WA-use-as, wa-alias-other-file, WA-generic, wa-generic-where,
// wa-impl-trait-param (re-check 1) and N10 (review 0): whatever `build`
// asks for in place of the view, kernel B's call of it does not compile.
#[test]
fn wp265_build_cannot_take_the_raw_record() {
    refused_as_marked(
        "build",
        &[
            "sig_alias.rs",
            "sig_generic.rs",
            "sig_generic_where.rs",
            "sig_impl_trait.rs",
            "sig_extra_param.rs",
        ],
    );
}

// A decoy second module of a kernel's name (E0428, made by a macro so the
// lint's count stays 1), a mount with both `x.rs` and `x/mod.rs` (E0761),
// and N-a made by a macro (rustc refuses a macro-expanded `extern crate`
// that shadows an `--extern` name; written directly, the lint's third
// clause refuses it).
#[test]
fn wp265_a_kernel_cannot_be_mounted_twice_or_redirected() {
    refused_as_marked("mount", &["mount_twice.rs", "extern_macro.rs"]);
    let f = workdir("mount-both");
    let out = rustc(f.root())
        .args(["--crate-type", "lib", "--emit=metadata", "mount_both/lib.rs"])
        .output()
        .expect("rustc runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && stderr.contains("error[E0761]"), "{stderr}");
}

// R4: a caller cannot park its borrowed record where `build` could find it
// (a thread-local holds only `'static` data).
#[test]
fn wp265_a_borrowed_record_cannot_be_parked() {
    refused_as_marked("park", &["smuggle_borrow.rs"]);
}

// WA-1 and SF-3 of WP-265 re-check 2 (design 265r2): an outside store, a
// trait to implement, the store's field, a slice of it, the reused buffer
// kept by the caller, a count handed out to forward or discard, a counter
// lowered, set or replaced, and a list's own total or binding: none of it
// compiles outside kernel A.
#[test]
fn wp265_the_store_and_the_count_stay_in_kernel_a() {
    refused_as_marked(
        "store",
        &["refused_store.rs", "refused_store_names.rs", "refused_buffer.rs"],
    );
}

// N-2 of re-check 2: a second mount of kernel A is another module, whose
// types are not the kernel's and whose code does not reach its lists.
#[test]
fn wp265_a_copy_of_a_kernel_is_another_module() {
    refused_as_marked("copy", &["second_mount.rs"]);
}

/// Builds model `name` with `-D warnings`, runs it and returns its stdout.
fn build_and_run(f: &Fixture, name: &str) -> String {
    let out = rustc(f.root()).args(["-D", "warnings", name]).output().expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.trim().is_empty(), "{name} builds clean:\n{stderr}");
    let bin = f.path(&format!("out/{}", name.trim_end_matches(".rs")));
    let run = Command::new(bin).output().expect("the model runs");
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.status.success(),
        "{name}'s assertions hold: {stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    stdout
}

// The positive controls: the counted spellings compile against the real
// kernels with `-D warnings`, and every read is counted (N10's rescan
// through the view costs reads times undefs). The stand-in Kiln types
// offer every name the real kernel B uses, or this fails naming it.
// `ok_digest.rs` (design 265r2): WA-1's rescan through `iter` costs
// 124,750 at n = 500, `len` costs nothing, reads before `bind` arrive at
// `bind`, a second `bind` changes nothing, an iterator made before the
// binding counts into it, and `clear` keeps binding and count.
#[test]
fn wp265_counted_spellings_compile_and_count() {
    let f = workdir("ok");
    assert_eq!(build_and_run(&f, "ok.rs").trim(), "ok: record steps 57");
    assert_eq!(build_and_run(&f, "ok_digest.rs").trim(), "chain steps 124750 expr steps 18");
}

/// The workspace of design 265r2's `cargo_facts/`: the manifest shapes of
/// re-check 2 (SF-1: the crate root moved by `lib.path` in four spellings;
/// SF-2a: a dependency renamed `std`) and three more (a dependency whose
/// library is named `std`, an optional one, and one named `Vec`). Held here,
/// so no `Cargo.toml` is committed under `xtask/tests/`.
const CARGO_FACTS: &[(&str, &str)] = &[
    (
        "Cargo.lock",
        r#"# This file is automatically @generated by Cargo.
# It is not intended for manual editing.
version = 4

[[package]]
name = "dep_libname"
version = "0.0.0"
dependencies = [
 "evil_lib",
]

[[package]]
name = "dep_optional"
version = "0.0.0"
dependencies = [
 "evil",
]

[[package]]
name = "dep_prelude"
version = "0.0.0"
dependencies = [
 "helper",
]

[[package]]
name = "dep_rename"
version = "0.0.0"
dependencies = [
 "evil",
]

[[package]]
name = "evil"
version = "0.0.0"

[[package]]
name = "evil_lib"
version = "0.0.0"

[[package]]
name = "helper"
version = "0.0.0"

[[package]]
name = "ok"
version = "0.0.0"
dependencies = [
 "helper",
]

[[package]]
name = "root_dotted"
version = "0.0.0"

[[package]]
name = "root_inline"
version = "0.0.0"

[[package]]
name = "root_quoted"
version = "0.0.0"

[[package]]
name = "root_table"
version = "0.0.0"
"#,
    ),
    (
        "Cargo.toml",
        r#"# The manifest shapes of re-check 2 (SF-1, SF-2a) and one more (a
# dependency whose library is named `std`), for `check.py`: what cargo
# itself says about each.
[workspace]
resolver = "3"
members = [
    "ok",
    "root_table",
    "root_quoted",
    "root_inline",
    "root_dotted",
    "dep_rename",
    "dep_libname",
    "dep_prelude",
    "dep_optional",
    "evil",
    "evil_lib",
    "helper",
]
"#,
    ),
    (
        "dep_libname/Cargo.toml",
        r#"[package]
name = "dep_libname"
version = "0.0.0"
edition = "2024"

[dependencies]
evil_lib = { path = "../evil_lib" }
"#,
    ),
    (
        "dep_libname/src/lib.rs",
        r"// Compiles only if `::std` is not the standard library: `WHO` is the
// impostor's.
pub fn who() -> &'static str {
    ::std::cell::WHO
}
",
    ),
    (
        "dep_optional/Cargo.toml",
        r#"[package]
name = "dep_optional"
version = "0.0.0"
edition = "2024"

[dependencies]
std = { package = "evil", path = "../evil", optional = true }
"#,
    ),
    (
        "dep_optional/src/lib.rs",
        r#"// With the feature `std` on, `::std` is the impostor.
pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "dep_prelude/Cargo.toml",
        r#"[package]
name = "dep_prelude"
version = "0.0.0"
edition = "2024"

[dependencies]
Vec = { package = "helper", path = "../helper" }
"#,
    ),
    (
        "dep_prelude/src/lib.rs",
        r"// The extern prelude is searched before the std prelude: `Vec::new` is
// the dependency's function.
pub fn who() -> &'static str {
    Vec::new()
}
",
    ),
    (
        "dep_rename/Cargo.toml",
        r#"[package]
name = "dep_rename"
version = "0.0.0"
edition = "2024"

[dependencies]
std = { package = "evil", path = "../evil" }
"#,
    ),
    (
        "dep_rename/src/lib.rs",
        r"// Compiles only if `::std` is not the standard library: `WHO` is the
// impostor's.
pub fn who() -> &'static str {
    ::std::cell::WHO
}
",
    ),
    (
        "evil/Cargo.toml",
        r#"[package]
name = "evil"
version = "0.0.0"
edition = "2024"
"#,
    ),
    (
        "evil/src/lib.rs",
        r#"pub use ::std::*;

pub mod cell {
    pub use ::std::cell::*;
    pub const WHO: &str = "an impostor std";
}
"#,
    ),
    (
        "evil_lib/Cargo.toml",
        r#"[package]
name = "evil_lib"
version = "0.0.0"
edition = "2024"

[lib]
name = "std"
"#,
    ),
    (
        "evil_lib/src/lib.rs",
        r#"pub use ::std::*;

pub mod cell {
    pub use ::std::cell::*;
    pub const WHO: &str = "an impostor std";
}
"#,
    ),
    (
        "helper/Cargo.toml",
        r#"[package]
name = "helper"
version = "0.0.0"
edition = "2024"
"#,
    ),
    (
        "helper/src/lib.rs",
        r#"pub fn new() -> &'static str {
    "a dependency named Vec"
}
"#,
    ),
    (
        "ok/Cargo.toml",
        r#"[package]
name = "ok"
version = "0.0.0"
edition = "2024"

[dependencies]
helper = { path = "../helper" }
"#,
    ),
    (
        "ok/src/lib.rs",
        r#"pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "root_dotted/Cargo.toml",
        r#"lib.path = "src/zz_lib.rs"

[package]
name = "root_dotted"
version = "0.0.0"
edition = "2024"
"#,
    ),
    (
        "root_dotted/src/lib.rs",
        r#"pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "root_dotted/src/zz_lib.rs",
        r#"pub fn who() -> &'static str {
    "src/zz_lib.rs is the crate root"
}
"#,
    ),
    (
        "root_inline/Cargo.toml",
        r#"lib = { path = "src/zz_lib.rs" }

[package]
name = "root_inline"
version = "0.0.0"
edition = "2024"
"#,
    ),
    (
        "root_inline/src/lib.rs",
        r#"pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "root_inline/src/zz_lib.rs",
        r#"pub fn who() -> &'static str {
    "src/zz_lib.rs is the crate root"
}
"#,
    ),
    (
        "root_quoted/Cargo.toml",
        r#"[package]
name = "root_quoted"
version = "0.0.0"
edition = "2024"

["lib"]
path = "src/zz_lib.rs"
"#,
    ),
    (
        "root_quoted/src/lib.rs",
        r#"pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "root_quoted/src/zz_lib.rs",
        r#"pub fn who() -> &'static str {
    "src/zz_lib.rs is the crate root"
}
"#,
    ),
    (
        "root_table/Cargo.toml",
        r#"[package]
name = "root_table"
version = "0.0.0"
edition = "2024"

[lib]
path = "src/zz_lib.rs"
"#,
    ),
    (
        "root_table/src/lib.rs",
        r#"pub fn who() -> &'static str {
    "src/lib.rs"
}
"#,
    ),
    (
        "root_table/src/zz_lib.rs",
        r#"pub fn who() -> &'static str {
    "src/zz_lib.rs is the crate root"
}
"#,
    ),
];

// SF-1, SF-2a (re-check 2) and design 265r2's variants: what a manifest
// means is cargo's answer, not a reading of its text. Each member is taken
// as a kernel crate whose kernel is the committed kernel A (its tokens
// include `std`, `Vec` and `Cell`): the crate roots moved by `lib.path`
// (`[lib]`, `["lib"]`, inline, dotted) are clause 6; a dependency renamed
// `std`, a library named `std` and an optional `std` (with every feature)
// are clause 7 with `std`; a dependency named `Vec` is clause 7 with `Vec`.
#[test]
fn wp265_cargo_states_the_crate_root_and_the_extern_names() {
    use xtask::lint::metered::{BuildKernel, build_clauses, cargo_metadata, own_cargo};
    let f = Fixture::empty("metered-cargo-facts");
    for (path, text) in CARGO_FACTS {
        f.write(path, text);
    }
    let env: Vec<_> = std::env::vars_os().collect();
    let meta = cargo_metadata(f.root(), &own_cargo(), &env).expect("cargo answers");
    let root = |m: &str| {
        format!(
            "{m}/Cargo.toml: metered: cargo compiles `{m}/src/zz_lib.rs` as the crate root; \
             a kernel's crate root is `src/lib.rs`"
        )
    };
    let ext = |m: &str, name: &str| {
        format!(
            "{m}/Cargo.toml: metered: cargo gives the crate the extern name `{name}`, which the \
             kernel `metered.rs` uses"
        )
    };
    let want: &[(&str, Vec<String>)] = &[
        ("ok", vec![]),
        ("root_table", vec![root("root_table")]),
        ("root_quoted", vec![root("root_quoted")]),
        ("root_inline", vec![root("root_inline")]),
        ("root_dotted", vec![root("root_dotted")]),
        ("dep_rename", vec![ext("dep_rename", "std")]),
        ("dep_libname", vec![ext("dep_libname", "std")]),
        ("dep_optional", vec![ext("dep_optional", "std")]),
        ("dep_prelude", vec![ext("dep_prelude", "Vec")]),
    ];
    for (member, lines) in want {
        let kernel = BuildKernel { krate: member, name: "metered", text: KERNEL_A };
        let got: Vec<String> =
            build_clauses(f.root(), &meta, &[kernel]).iter().map(ToString::to_string).collect();
        assert_eq!(&got, lines, "{member}");
    }
}
