//! The meter's boundary is a type (`spec/harness.md` §3.3, design 265r):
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
//! `ok.rs` is the positive control: the counted spellings compile with
//! `-D warnings`, and its assertions on the step counts hold.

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

// The positive control: the counted spellings compile against the real
// kernels with `-D warnings`, and every read is counted (N10's rescan
// through the view costs reads times undefs). The stand-in Kiln types
// offer every name the real kernel B uses, or this fails naming it.
#[test]
fn wp265_counted_spellings_compile_and_count() {
    let f = workdir("ok");
    let out = rustc(f.root()).args(["-D", "warnings", "ok.rs"]).output().expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.trim().is_empty(), "ok.rs builds clean:\n{stderr}");
    let run = Command::new(f.path("out/ok")).output().expect("ok runs");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "ok.rs's assertions hold: {stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(stdout.trim(), "ok: record steps 57");
}
